# Advanced 2D Materials Characterization Suite — implementation plan

Status: 2026-11-24. Phases A–F are implemented (version 0.2.1). The list below is kept as the
design record; open points are under "Next steps".

## Phase A — architecture (done)

- `src/engine/` is UI-independent. Every function takes plain arrays and returns results or a
  readable error. It is unit-tested with `cargo test`.
  - `peaks.rs`: line shapes.
  - `baseline.rs`: baselines.
  - `preprocess.rs`: crop, spikes, Savitzky–Golay, normalisation, calibration shift, resampling.
  - `fitting.rs`: Levenberg–Marquardt with ties, statistics and bootstrap.
  - `stats.rs`: Student t, percentiles.
  - `pipeline.rs`: one reproducible run.
- `src/app/advfit_ui.rs` is the dialog. It starts the run on a background thread, shows progress
  and Cancel, and turns the result into workbooks, a graph and a report.
- Reused from the existing app: workbooks/columns (`data.rs`), graphs with gallery panels, labels
  and filled components (`graph.rs`), reports, the folder import of spectra, and `--screenshot`.
- Reproducibility: the report holds the full settings as JSON and the engine version. The same
  settings and the same seed give the same bootstrap.

## Phase B — Advanced Spectral Fitting Engine (done)

| Area | What exists |
|---|---|
| Peak shapes | Gaussian, Lorentzian, Voigt (Faddeeva), pseudo-Voigt, asymmetric Gaussian, Fano. Area-parameterised. Derived centre, height, area and FWHM with propagated SE. |
| Baselines | none, polynomial (in chosen regions or lower envelope), ALS, airPLS (2nd-order penalty, as pybaselines), natural spline and linear anchors, Shirley. |
| Preprocessing | crop, spike removal (modified z-score, Whitaker–Hayes), Savitzky–Golay, normalisation (max, area, min–max, at x), x-shift calibration from user-entered values, resampling, missing-value removal with a log. |
| Ties | free, fixed, shared (global), link (factor × another peak's parameter + offset), bounds. |
| Fitting | per spectrum (in parallel) or global; uniform or Poisson weights; an optional constant offset. |
| Statistics | χ², reduced χ², R², adj. R², RMSE, AIC, BIC, covariance and correlation, SE, t-based CI, at-bound flags, residual bootstrap (SD and percentile CI). |
| Jobs | std threads, progress counter, cancel. |
| Tests | 22 engine tests: known-answer data for each shape, baseline, tie and the pipeline; t-quantile tables; Savitzky–Golay table. |

UI: Spectroscopy ▸ *Advanced spectral fitting…*. The menu offers peak detection, a peak table
with ties, the baseline choice and the fit options.

The run produces:
- the *Adv fit curves* workbook: processed, baseline, corrected, fit, residual and components;
- the *Adv fit peaks* workbook: one row per peak per spectrum, for plots against T, power, etc.;
- the *Advanced fit* graph: fit and residual panels;
- an *AdvFit* report.

## Phase C — spectral mapping (done)

- Engine: `src/engine/mapping.rs`. It turns the per-point results of `pipeline::run` into
  quantities (Centre, FWHM, Height and Area per peak, plus R², reduced χ² and converged). Ratio
  and difference maps are derived from them. It also provides the quality mask (minimum R²,
  converged only, optional value range), the rectangular region of interest, the summary
  (n, mean, SD, median, min, max), histograms (Freedman–Diaconis bins, at most 200) and the
  mean spectrum. Unit tests use a synthetic 6×5 map with a known centre gradient and one
  dead point.
- UI: Spectroscopy ▸ "Fit a spectral map…" opens the Advanced fitting dialog with a map as the
  source. Every point is fitted on its own, and peaks are detected on the mean spectrum.
  Section "5 · Map outputs" chooses the maps, the mask, the derived map, the ROI and the bins.
- Results:
  - a "fit map" workbook: X, Y, one Z column per quantity and a "Kept by mask" column;
  - map graphs of the chosen parameters, the derived map and R²;
  - a histogram workbook with a gallery graph;
  - a MapFit report with fit counts, mask, warnings, the first failures and summary
    statistics for the kept points and the ROI.
- Command line: `--mapfit <file>` opens the dialog; `--mapfit-run <file>` runs it with the
  detected peaks.
- Tested on a synthetic 15×12 map (two Lorentzians with gradients and 9 dead points, made
  only for testing and not shipped):
  - the centre gradient is recovered;
  - the 9 dead points are masked by R² ≥ 0.9.

## Phases still to do

| Phase | Content | Status |
|---|---|---|
| C | Spectral mapping: per-pixel batch fit with the Phase B engine, parameter maps, masks, ROI statistics, histograms | done (see above and the limits below) |
| D | Variable-condition series (T, power, strain, gate): series import with condition metadata, trend fits (linear, Arrhenius, …), with derived coefficients only from user-supplied models | not started |
| E | XPS: binding-energy axis, spin–orbit doublet ties, Tougaard background, sensitivity-factor tables **only from user-supplied files** | done (see the limits below) |
| F | AFM / optical: height maps, step heights, layer counting from contrast, with no built-in calibration constants | done (see below) |

## Known limitations (Phase B)

- The baseline is subtracted before fitting. Only a constant offset can be fitted together with
  the peaks. Under broad Lorentzian wings, ALS/airPLS take part of the tails into the baseline,
  so areas come out low. Use polynomial regions or anchors for such spectra.
- σ weighting is in the engine, but the dialog does not offer it yet: the run does not yet carry
  a σ column through preprocessing. The dialog offers uniform and Poisson weighting.
- Tougaard background: added in Phase E (Baseline menu, "Tougaard (XPS)").
- The Jacobian uses forward differences. Bounds are enforced by projection. A parameter that
  sits at a bound is flagged, and its SE is not meaningful.
- The bootstrap resamples residuals, so it assumes independent, identically distributed noise.
- No material constants, reference peak positions or calibration coefficients are built in. All
  such values are entered by the user.

## Known limitations (Phase E, XPS)

- Spectroscopy → XPS analysis opens the fitting dialog in XPS mode. It offers a binding-energy
  axis (as recorded, or BE = hν − KE − φ), an optional charge correction (reference measured vs.
  reference value), Shirley or Tougaard background, spin–orbit doublets and quantification.
- hν, φ, the charge reference and the doublet splitting ΔE are entered by the user. There are no
  photon-energy presets and no built-in splittings or binding energies.
- Doublet area ratios come from the degeneracies 2j+1 (p 1/2, d 2/3, f 3/4). They are tied
  exactly; if a measured ratio deviates, untie the area by hand.
- Tougaard uses the universal cross section with C = 1643 eV². B is scaled so the background
  meets the data at the high-BE end (5-point mean). C is editable; B is not fitted.
- The background is subtracted before fitting, as in Phase B; it is not fitted with the peaks.
- Atomic % = (A/S)/Σ(A/S) with S only from a user file (CSV/TSV: name, factor). No transmission,
  IMFP or angular corrections are applied beyond those factors. Atomic % SE is first order and
  ignores covariances between peak areas.
- Tested only on a synthetic spectrum with arbitrary test factors (marked TEST ONLY).

## Known limitations (Phase C)

- Only the LabSpec tab-separated map export is read: the first row holds the axis and each
  further row is X, Y, spectrum. Other vendor formats (WiRE .wdf, Witec, HDF5) are not read.
- The fitted curves of the single points are not stored. Only their parameters are kept.
- Derived maps (ratios, differences) carry no standard errors.
- The region of interest is a rectangle only; there are no polygons or drawn masks.
- The mask is applied after fitting; it does not change which points are fitted.
- On the synthetic test map, the default ALS baseline made Lorentzian FWHMs come out about
  6–10 % narrow (3.29 vs 3.5 cm⁻¹). This is the Phase B wing limitation. Use polynomial
  regions or anchors when absolute widths matter.

## Phase F — AFM and optical microscopy (done)

- Microscopy menu, toolbar group and an IMAGES section in the sidebar. Each image opens in its own
  window: tools on the left, the image (2D or 3D) on the right, a height profile below.
- AFM import: Gwyddion .gsf (metres become µm / nm), text matrices, X Y Z tables, and images
  (gray 0–1, to be calibrated by the user).
- AFM tools: plane / polynomial background (order 1–3, optionally fitted outside found grains),
  line levelling (median or linear per row), grain and particle detection (Otsu or typed
  threshold, minimum size), roughness Ra, Rq, Rp, Rv, Rz = Rp + Rv, Rsk, Rku (whole image,
  substrate, each grain), drag-to-draw height profiles with automatic step height (two levels split
  by Otsu, SE from both spreads), flake thickness (flake median − substrate median, substrate taken
  more than a gap away from every grain), layer count only from a layer thickness the user enters,
  2D view with colour bar and scale bar, 3D surface (drag to turn).
- Optical tools: red / green / blue / gray channels, contrast C = (I_sub − I)/I_sub (substrate
  typed or the most frequent value), Sobel edges, flake segmentation and boundaries, a per-channel
  table, layer classes only from contrast ranges the user enters.
- Overlay: any workbook with X, Y and value columns (LA(M) maps, map fits, imported tables) is
  drawn over the image with its own palette and opacity; offset, scale, rotation and Y direction
  are typed or fitted to typed control points (least squares). "Correlate" samples the image under
  each map point and gives Pearson r, Spearman ρ, a line, a pairs workbook and a scatter graph.
- Multi-channel scan files (.gwy, .jpk, .sxm) open a channel picker; each ticked channel becomes its
  own image. The first forward height / topography / Z channel is ticked by default.
- Command line: `--afm-auto`, `--optical-auto`, `--3d`, `--overlay`, `--correlate`.
- Tested on synthetic data only (made for testing, not shipped): a tilted 20 µm scan with a
  3.4 nm flake gave 3.40 nm; a 21 × 21 map over it correlated with r = 0.93.

## Known limitations (Phase F)

- Control points are typed, not clicked on the image.
- Scan files read, in this priority order: Bruker / Veeco NanoScope (.spm, .001 …) binary
  image files, Gwyddion .gwy / .gsf, Asylum Research Igor .ibw (version 5 images), JPK .jpk /
  .jpk-qi-image image channels, text matrices / X Y Z text (.txt, .csv, .dat), Nanonis .sxm, and
  TIFF / PNG as image only (raw or gray values, 1 px/px, with a warning that quantitative heights
  may be unavailable until calibrated). Not read: NanoScope force curves and text-mode files,
  Igor waves other than version 5, Park, NT-MDT, BigTIFF, compressed or tiled TIFF as raw data
  (these fall back to the picture's gray levels), JPK force curves and QI curve data, old Gwyddion 1
  (GWYO) files; these must be saved as .gwy or .gsf in Gwyddion first.
- Heights can be shifted so the lowest point or the substrate is 0, and the profile trace can be
  shown with its lowest point at 0.
- The NanoScope, .ibw, plain TIFF, JPK, .gwy and .sxm readers were tested on synthetic files only,
  not on real instrument files.
- Rz is the peak-to-valley height of the region, not the five-point ISO 4287 Rz.
- The overlay and the correlation ignore the laser spot size; each map point is one sample.
- Images are stored inside the project file, so large images make it large.
- Not yet validated on real instrument data.

## Undo, Delete and keyboard shortcuts

- Undo / redo (Edit menu, Ctrl+Z / Ctrl+Shift+Z) keeps whole-project snapshots (50 steps, ~400 MB cap).
  Text being typed in a field uses that field's own undo until the field is left.
- Del deletes the selected workbook, graph, image or result table after it was clicked in the
  project panel; right-click → Delete does the same. Ctrl+Z brings it back.
- Keys can be changed in Edit / Help → Keyboard Shortcuts…; one key does one command.
- Undo restores worksheet selection and image view settings to their defaults.

## Version 0.2.0 — strain analysis and material presets
- Spectroscopy ▸ Strain analysis: presets for graphene, MoS2, WS2, MoSe2, WSe2 (Raman and PL),
  editable windows, references and rates, custom presets saved to the config folder.
- Graphene G–2D strain/doping split (Lee 2012) with a G vs 2D graph; TMD strain from E′ or PL A.
- Open: verify the cited rates against the papers and your own reference flakes; WS2, MoSe2 and
  WSe2 rates are empty on purpose.

## Version 0.2.0 — AFM speed and HDF5
- Undo checked for changes after every click or key by writing the whole project out as text;
  with large AFM images that cost a noticeable pause. It now hashes the numbers directly
  (app/fasthash.rs): 4 M values ≈ 22 ms instead of ≈ 160 ms (synthetic benchmark).
- .h5: Asylum (ARFormat) files tested with h5py-made files (float32/float64, gzip, fixed and
  variable-length strings). Other HDF5 files now open every 2-D dataset as a channel (pixels,
  unit from a `unit` attribute) instead of being refused.

## Next steps (proposed after 0.2.0, priority order)

1. **Validate on real data (needs real instrument files).** Open one real file of each kind and
   compare with a reference tool: AFM readers (.spm, .ibw, .h5, .jpk, .gwy, .sxm) against
   Gwyddion, XPS fits against CasaXPS or similar, strain rates against the cited papers and an
   unstrained reference flake. Report any mismatch with a synthetic or public example file.
2. **Phase D — condition series** (T, laser power, strain, gate): import a series with its
   condition values, fit trends (linear, Arrhenius, …), plot peak position / width / ratio vs.
   condition. Fits naturally onto the strain tool (shift vs. applied strain gives the rate).
3. **More map formats:** Renishaw WiRE .wdf, WITec and HDF5 Raman/PL maps (today only the LabSpec
   text export is read), so strain and peak maps can come straight from the instrument file.
4. **Strain maps:** run the strain tool on every pixel of a map and show ε and doping as images,
   overlayable on AFM / optical images with the existing overlay.
5. **AFM usability:** click control points on the image instead of typing them; ISO 4287 Rz;
   keep large images outside the project file (smaller saves, faster undo).
6. **Fitting:** σ weighting in the dialog; Tougaard/Shirley fitted together with the peaks.
7. **macOS build:** test on a real Mac.

## AFM scale bar and picture export (after 0.2.0)
- Scale bar settings in the AFM panel: on/off, length (empty = automatic round 1/2/5 × 10ⁿ), corner, white or black. Used in the 2D view, in 3D (along the front edge of the base, correct because the 3D view is an orthographic projection) and in exports.
- "Export … as PNG": the 2D map or the 3D surface drawn again in software at 1920×1080 up to 6000×4000 (or a custom size up to 12000 px), white, black or transparent background, optional colour bar. 3D uses up to 1024 points a side, depth buffer, smooth shading and 2× supersampling up to about 6 Mpx.
- The 3D picture is a shape view: its heights are exaggerated by "height ×" as on screen; numbers come from the colour bar, 2D, profiles and tables. Map overlays and profile lines are not part of the export.
- Command line for checks: `--export-afm FILE.png` (after `--3d` for the surface).
