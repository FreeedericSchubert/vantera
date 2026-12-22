# Vantera: numerical methods and defaults

This file lists the methods, constants and defaults Vantera uses, with where each comes from.
Values marked **estimated** are reasonable choices without a specific reference; change them
if your data need it. The same values are listed in machine-readable form in `mechanics.json`.

## Nonlinear curve fitter

| Item | Value |
|---|---|
| Algorithm | Levenberg–Marquardt (damped normal equations) |
| Initial damping λ | 0.001 |
| λ after a worse step | λ × 10 |
| λ after a better step | λ × 0.1 |
| Give up when λ ≥ | 1e40 |
| Max consecutive failed steps | 40 |
| Convergence test | \|SSR_new − SSR_old\| / (SSR_new + SSR_old) < tolerance |
| Step accepted when | SSR_new **strictly** < SSR_old; equal SSR counts as a failed step |
| λ after giving up | reset to 0.001 for the next fit |
| Tolerance | 1e-9 |
| Max iterations | 100 |
| Numeric derivative step | 0.005 (relative), limited to 5e-30 … 5e30 |
| Errors scaled with χ² | yes |
| Fit curve | 60 points, uniform on the X axis |

Reported numbers: parameter values, standard errors = sqrt(diag(cov) · χ²_red),
reduced χ² = SSR/(n−p), R² (COD) = 1 − SSR/SST, Adj. R² = 1 − (1−R²)(n−1)/(n−p) (standard formulas).

## Fit functions

| Name | Formula | Params | Bounds |
|---|---|---|---|
| Line | y = A + B·x | A, B | — |
| Parabola | y = A + B·x + C·x² | A, B, C | — |
| Poly (order 3) | y = a0+a1·x+a2·x²+a3·x³ | a0..a3 | — |
| Gauss | y = y0 + (A/(w·√(π/2)))·exp(−2((x−xc)/w)²) | y0, xc, w, A | w > 0 |
| Lorentz | y = y0 + (2A/π)·(w/(4(x−xc)² + w²)) | y0, xc, w, A | w > 0 |
| ExpDec1 | y = A1·exp(−x/t1) + y0 | y0, A1, t1 | — |
| ExpDec2 | y = A1·exp(−x/t1) + A2·exp(−x/t2) + y0 | y0, A1, t1, A2, t2 | — |
| ExpGro1 | y = A1·exp(x/t1) + y0 | y0, A1, t1 | — |
| Boltzmann | y = A2 + (A1−A2)/(1 + exp((x−x0)/dx)) | A1, A2, x0, dx | — |
| Allometric1 | y = a·x^b | a, b | — |
| Hill | y = Vmax·xⁿ/(kⁿ + xⁿ) | Vmax, k, n | all > 0 |
| Logistic | y = A2 + (A1−A2)/(1 + (x/x0)^p) | A1, A2, x0, p | p > 0 |
| Sine | y = y0 + A·sin(π(x−xc)/w) | y0, xc, w, A | w > 0, A > 0 |

Derived parameters: Gauss FWHM = √(2 ln2)·w, sigma = w/2, Height = A/(w√(π/2));
Lorentz Height = 2A/(πw); Line x-intercept = −A/B.

Initial guesses: Gauss/Lorentz take the peak as max |y − baseline| and the width at half height,
then Gauss w = 0.85·FWHM and Lorentz A = 1.57·w·h; Line uses a polynomial fit with slope × 0.99;
ExpDec uses a log-linear fit (baseline = min y, **estimated**).

## Linear / polynomial fit
Ordinary least squares (closed form). Linear fit reports Intercept, Slope, their standard
errors, Pearson's r, R², Adj. R² (standard formulas).

## Statistics on columns
Outputs: N total, Mean, Standard Deviation, SE of Mean, Sum, Minimum, Median, Maximum.
- SD uses the n − 1 denominator; SE of Mean = SD / √N.
- With one value, SD and variance are missing (shown as "--").
- Median: the middle value, or the mean of the two middle values.
- Coefficient of variation = SD / Mean, missing when the mean is 0 or missing.

## Graph style
| Item | Value |
|---|---|
| Line colour order | Okabe–Ito (colour-blind safe): #000000, #0072B2, #D55E00, #009E73, #CC79A7, #E69F00, #56B4E9, #F0E442 |
| Bar fill colour order | Okabe–Ito mixed 1:1 with white: #F3CF80, #AAD9F4, #80CEB9, #F7F1A0, #80B8D8, #EAAE80, #E5BCD3, #CCCCCC |
| Symbol order | circle, square, up/down triangle, diamond (**estimated**) |
| Auto-scale padding | 5 % of the data range (**estimated**) |
| Graph templates | Line, Scatter, Line+Symbol, Column (black frame, filled circles) |
| Axis title | "Long Name (Units)" |

## Window look
A light theme (dark on request) with tabs, a sidebar and an accent blue.

## Data import
ASCII/CSV import: separator auto-detected (tab, comma, semicolon, spaces). Leading text lines
become Long Name (line 1), Units (line 2) and Comments (lines 3–15, joined by line breaks).
Header lines are all leading lines that are not mostly numbers (**estimated** rule).

## Worksheet
New workbook "Book1": columns A(X), B(Y), 32 rows visible (**estimated**). Column formulas
("Set Column Values") use col(A)/A, i (row number, 1-based), + − * / ^, sin cos tan exp ln
log sqrt abs, pi. Project files are saved as JSON (`.oljson`); closed third-party project formats are not read.

## Spectra: folder import, multi-peak and batch fitting, contour
- **Multi-peak fit** (Gauss / Lorentz, 1–12 peaks): y0 is shared, xc_i, w_i, A_i are repeated per
  peak. Same fitter settings as above. Starting values: the n tallest local maxima (a local maximum is
  the highest point of a 5-point window, on a 5-point moving average; data with ≤ 5 points have none),
  then the single-peak rules above. Derived per peak: FWHM_i, Height_i.
- **X range**: optional fit window (from/to) in both fit dialogs.
- **Folder import**: every .csv/.txt/.dat/.tsv/.asc/.prn/.xy file, natural name order
  (scan_2 before scan_10), one workbook each; then an overlay graph and a contour map.
- **Batch fit**: same function on one column of many workbooks → results table (CSV export) and a
  parameter workbook (X = number in the file name or the index, Y = parameter, yEr = its error).
- **Contour**: each curve is one row, resampled linearly onto a shared X grid (≤ 400 columns);
  row positions = numbers in the names when all distinct, else 1, 2, 3 …; 10 nice colour levels
  spaced like an axis scale (**estimated**), a 256-entry Cividis colour table (colour-blind safe), contour lines by marching squares.

## Spectroscopy tools (from established analysis scripts)
Values in `src/spectro.rs`, each with the script line it comes from.

| Item | Value | Source |
|---|---|---|
| cm⁻¹ per eV | 8065.543937 | pipeline.py:154 |
| Raman peak prominence / distance | 15 / 5 points | pipeline.py:84-102 |
| Raman full / overlay range | 100–900 / 350–450 cm⁻¹ | pipeline.py:84-102 |
| Raman background | 10th percentile of the window | pipeline.py:506-536 |
| E2g window, centre, σ (start,min,max), γ | 379–392, 384, (0.8,0.2,6), (1,0.2,6) | pipeline.py:84-102 |
| A1g window, centre, σ, γ | 398–412, 404, (1.2,0.2,8), (1.5,0.2,8) | pipeline.py:84-102 |
| Raman line shape | Voigt (Faddeeva, Weideman N=32), lmfit FWHM formula | pipeline.py (lmfit VoigtModel) |
| LA(M) marker | 227 cm⁻¹ | pipeline.py:1817 |
| Si band for raw scaling | 510–530 cm⁻¹ | pipeline.py:1851 |
| PL fit / plot range | 1.75–2.15 / 1.65–2.20 eV | pipeline.py:105-142 |
| PL centre tolerance | ±0.015 eV (wide check ±0.030) | pipeline.py; pl_bounds_check.py |
| PL R² target, retries, perturbation | 0.995, 8, ±15 % | pipeline.py:709-807 |
| PL peaks (trion, A, B) | 1.84, 1.89, 2.02 eV, Lorentzian | pipeline.py:105-142 |
| At-limit flags | centre 2e-4 eV, FWHM 0.5 meV | pl_bounds_check.py |
| Template scale seed / offset cut | 0.05·max / below 1.8 eV | ptcdi_series.py |
| Overlay colours | Okabe–Ito (#000000, #0072B2, #D55E00, #009E73, #CC79A7, #E69F00) | pipeline.py:91 |
| Sharp-line window / median | 2.03–2.20 eV / 100 cm⁻¹ | pipeline.py:1001-1017 |
| Map LA / Si windows | 210–230 / 510–530 cm⁻¹ | la_maps.py |
| Map contour levels / ticks | 40 / 7 | la_maps.py |
| LA(M) map tool | one or several LabSpec map files; filled contour and/or pixel maps of LA(M) counts (not normalised) and/or LA(M)/Si, each switchable (stats follow LA(M)/Si, or the counts when Si normalisation is off), optional spectra check and stats table | user request; la_maps.py |
| Samples / experiments | samples saved in the project: name, material, notes; linked documents grouped by technique (Raman, PL, AFM / optical, XPS, Electrical, Other) and condition (room temperature, temperature / power series, 2D mapping or any text); key numbers typed or ticked from a results table (column means or single cells); comparison workbook + bar chart per parameter (mean when a sample has several values); scatter of two parameters with Pearson r (n ≥ 3) | user request (Phase 4 "build around experiments") |
| Map colour scale | log, one shared scale per quantity across all maps: global minimum to the next doubling tick above the maximum | la_maps.py |
| Map colours | Cividis (colour-blind safe) by default; presets Viridis, Turbo, Plasma, Inferno, Magma, Cividis, Greys, Coolwarm, Jet, reversible (tables approximate matplotlib, **estimated**) | la_maps.py / — |
| Map colour limits, levels, style | editable per graph in Graph properties (auto or from/to, log10, levels, contour/pixels, contour lines) | user request |
| Map aspect | equal (same µm per unit length on X and Y) | la_maps.py |
| Map contour lines | off by default (contourf only); when on, about 10 lines (**estimated**) | la_maps.py / — |
| Map contour smoothing | bilinear fill, 6×6 sub-cells per grid cell (**estimated**) | — |
| Map spectra check | mean spectrum of the top 10 % vs. bottom 50 % of the LA(M) sums | la_maps.py |
| Map stats | points nx×ny, max LA(M)/Si, written = mean above half the maximum, outside = mean of the lower half | la_maps.py write_stats |
| Iteration cap for these fits | 1000 (**estimated**) | lmfit allows 2000·(n+1) evaluations |
| Default laser | 532 nm (**estimated** when the file has no laser line) | — |
| Material presets (Raman and PL dialogs) | MoS2 (1L) = the script values above (fallback when no material is recognised); WS2, MoSe2, WSe2 below | user request |
| WS2 1L Raman | range 300–450; E′/2LA(M) 340–364 c354; A1′ 410–425 c418 cm⁻¹; no LA marker; stacked 335–430 (**estimated**, typical monolayer values) | — |
| MoSe2 1L Raman | range 200–320; A1′ 235–247 c241 (σ,γ as E2g); E′ 280–293 c287 cm⁻¹; stacked 225–300 (**estimated**) | — |
| WSe2 1L Raman | range 200–300; E′/A1′ 244–254 c250; 2LA(M) 255–266 c260 cm⁻¹; stacked 235–275 (**estimated**) | — |
| WS2 1L PL | fit 1.80–2.20, plot 1.75–2.25 eV; trion 1.98, A 2.01 eV; B (~2.4 eV, above a 532 nm laser) left out; sharp lines 2.12–2.28 eV (**estimated**) | — |
| MoSe2 1L PL | fit 1.45–1.90, plot 1.40–1.95 eV; trion 1.54, A 1.57, B 1.78 eV (B amp 0.05); sharp lines 1.95–2.25 eV (**estimated**) | — |
| WSe2 1L PL | fit 1.50–1.80, plot 1.45–1.85 eV; trion 1.62, A 1.65 eV; weak B left out; sharp lines 1.85–2.25 eV (**estimated**) | — |
| Non-MoS2 PL seeds | trion amplitude 0.5 × A; σ trion (0.030,0.008,0.07), exciton (0.022,0.008,0.06) eV; Raman σ (1.2,0.2,8), γ (1.5,0.2,8) unless noted (**estimated**) | — |
| Material auto-detection (Raman, PL, strain dialogs and `--raman`/`--pl`/`--strain`) | 1. first word of a preset name in the workbook names; 2. strongest point in 200–450 cm⁻¹ (3-point median) inside a preset's Raman window, majority over spectra; 3. PL: maximum in 1.4–2.2 eV (15-point median) within 0.1 eV of a preset centre (MoSe2 and WSe2 overlap); else first preset / graphene | estimated (user request) |
| Peak at window edge warning | fitted centre within 0.1 % of the window width from a bound; dialog when more than half of the spectra are affected (Raman windows, PL centre bounds) | estimated |
| `--afm-auto` levelling | median line levelling → plane → grains → median line levelling (grains excluded) → plane → grains | estimated |
| VAMAS block count | reading stops at "end of experiment" when fewer blocks are present than the header declares (seen: 39 declared, 16 present); a file cut off without that line is still an error | estimated |
| `--xps-run` with several blocks | each VAMAS block fitted on its own full range with its own detected peaks (no shared crop window); a failing block is named in the error | estimated |
| PL area floor | lower bound of each Lorentzian area = min(1.0, 1e-6 × background-corrected maximum); an area within 0.1 % of it is flagged "area" at limit | estimated |
| PL X axis | column units/long name first ("nm"/"wavelength" → nm, "eV"/"energy" → eV, "cm-1"/"shift" → Raman shift); else x ≤ 50 → eV; laser line → Raman shift; no laser and 200–2500 → nm | estimated |
| Display X unit (Raman/PL graphs) | data stay in cm⁻¹ / eV; drawn in cm⁻¹, meV (shift), eV, nm or absolute cm⁻¹ via E = hc/λ = 1239.84198/λ, 1 eV = 8065.544 cm⁻¹, Stokes shift = E_laser − E; shift → absolute needs the laser line (book metadata or typed); optional Jacobian |d native/d shown| normalised to 1 at the middle of the X range | standard physics; normalisation estimated |
| PL nm → eV | E = hc/λ with hc = 1239.84198 eV·nm; intensity × λ²/hc (per nm → per eV) | definition |
| Strain peak window | widened symmetrically in 4 steps up to twice its width until it holds ≥ 8 points (5-parameter fit); the centre stays bounded to the preset window | estimated |

## Advanced spectral fitting

Spectroscopy ▸ Advanced spectral fitting. The plan and its limitations are in `docs/PLAN.md`.

- Levenberg–Marquardt with Marquardt diagonal scaling:
  - λ starts at 1e-3, is multiplied by 10 after a rejected step and by 0.1 after an accepted one;
  - the fit has converged when the relative change of χ² falls below 1e-10;
  - at most 200 iterations (*estimated*);
  - forward-difference Jacobian with a step of 1e-7 × the parameter's scale (*estimated*).
- Covariance = (JᵀJ)⁻¹ × reduced χ², as in lmfit's default. CI uses the Student t quantile with
  N − k degrees of freedom. AIC = N ln(χ²/N) + 2k, BIC = N ln(χ²/N) + k ln N.
- Residual bootstrap: resample residuals, refit, report the SD and the percentile CI. Seeded,
  default seed 1.
- Default baseline in the dialog: ALS with λ 1e7 and p 0.01 (*estimated*; Eilers & Boelens 2005
  give p 0.001–0.1). airPLS uses a 2nd-order penalty and stops when |d| < 0.001·|y|
  (Zhang et al. 2010).
- Spike removal: modified z-score of the first differences. The default threshold of 6 lies in
  the 3.5–6 range of Whitaker & Hayes 2018.
- No material constants or calibration values are built in.

## Spectral mapping

- Every map point is fitted on its own with the Advanced fitting engine (no global fit).
  Peaks are detected on the mean spectrum of the map.
- Default mask: R² ≥ 0.9 and converged fits only (estimated). Failed fits are never kept.
  Peak-parameter cells outside the mask are left empty. R², χ² and the converged flag are always
  filled in.
- Default maps: centre, FWHM and area per peak, plus R² (estimated choice).
- Histograms use the Freedman–Diaconis rule, bin width 2·IQR·n^(−1/3) (Freedman & Diaconis 1981).
  The bin count is clamped to 1–200 (estimated).
- Summaries give n, mean, sample SD, median, min and max for the kept points and the rectangular ROI.

## XPS analysis

| Value | Setting | Source |
|---|---|---|
| Tougaard C | 1643 eV² (editable) | Tougaard universal cross section, K(T)=T/(C+T²)² |
| Tougaard B | scaled to meet the data at the high-BE end | own choice (estimated) |
| End-average points | 5 | estimated |
| Doublet area ratio p / d / f | 0.5 / 0.6667 / 0.75 | degeneracy 2j+1 |
| Doublet ΔE | entered by the user | none built in |
| KE → BE | BE = hν − KE − φ, hν and φ entered by the user | definition |
| Charge correction | shift = reference value − measured | definition |
| Atomic % | (A/S)/Σ(A/S), S only from the user's file | standard first-principles ratio |
| Atomic % SE | first order, areas independent | estimated (covariances ignored) |
| Default background / shape | Shirley / pseudo-Voigt | estimated |
| VAMAS (.vms) import | ISO 14976 field order, REGULAR scans only, no inclusion lists; one workbook per block, Y = first corresponding variable | source: VAMAS 1988 format (Dench, Hazell & Seah, Surf. Interface Anal. 13, 63) |
| VAMAS KE → BE | BE = hν − KE, no φ subtracted, for XPS/UPS kinetic-energy blocks | CasaXPS convention; checked: gives the instrument's round region limits |

## Microscopy

| Value | Setting | Source |
|---|---|---|
| Roughness | Ra, Rq, Rp, Rv, Rz = Rp + Rv, Rsk, Rku over the region | definition (Rz not ISO five-point) |
| Flake thickness | median(flake) − median(substrate > 3 px from grains) | estimated |
| Step height | two levels split by Otsu on the p1–p99 values, 10 % trimmed; no step when a level holds < 5 % of the points (spikes) | estimated |
| Automatic threshold (grains, Substrate = 0) | Otsu on the values between the 1st and 99th percentile | estimated |
| Stitched tile | grain on the image edge filling ≥ 95 % of its bounding box and ≥ 1 % of the image; left out of the flake thickness, with a note | estimated |
| Optical contrast | (I_sub − I) / I_sub with the entered substrate value; empty: (B − I) / B with B a 2-D polynomial (order 3) fitted to the substrate, flakes rejected at 2.5 MAD, 3 passes (vignetting) | definition / estimated |
| `--optical-auto` flake side | the Otsu class whose median contrast is further from 0 | estimated |
| Layer count / classes | only from thickness or contrast ranges the user enters | specification: user-entered |
| Minimum grain size | 20 px | estimated |
| Profile points / 3D mesh | 300 / 96 per side (faceted), 160 per side bicubic (smooth) | estimated |
| 3D export | current turn/tilt/height ×; smooth: Catmull-Rom bicubic heights on a grid of ~1 cell per 1.5 px (≥ data, ≤ 1200 a side), per-vertex shading; faceted: measured points (≤ 1024 a side), one colour per triangle | estimated |
| Overlay opacity | 0.6 | estimated |
| Scan file units | lateral m → µm, height m → nm, other units kept | definition (SI prefixes) |
| JPK value | raw × Multiply + Offset of the default slot; rows flipped unless Grid_Reflect | source: Gwyddion jpkscan.c |
| NanoScope value | raw / 256^(Bytes/pixel) × Z scale × soft-scale sensitivity; 16-bit, 32-bit from version 0x09200000; rows flipped | source: Gwyddion nanoscope.c |
| Igor .ibw value | wave v5 samples; size = sfA × points; units from the note "<name>Unit", else Height/ZSensor/Deflection/Amplitude m, Phase deg; rows flipped | source: Gwyddion igorfile.c |
| Asylum .h5 value | `/DataSet/Resolution 0/Frame 0/<channel>/Image`; units `DataUnits`, width from `DimScaling` [y0, y1, x0, x1], else `ScanSizeX`; first frame only; rows flipped | own reading of the file; checked against Gwyddion .gwy exports of the same scans (Phase, Amplitude r = 1.000) |
| Plain TIFF | single-sample grayscale pages as stored values ("raw"), 1 px/px; opened as AFM when ≥ 16 bit | estimated |
| Lowest point = 0 | z − min(z) over the image | definition |
| Substrate = 0 | z − median(substrate): pixels outside found grains, else pixels ≤ Otsu threshold | estimated |
| Trace: lowest point = 0 | profile z − min(profile z), before the step height | definition |
| Default channel ticked | first forward height / topography / Z channel | estimated |

## Bias series of current maps (C-AFM)

Microscopy ▸ Bias series of current maps, or `--bias FOLDER… [--bias-spot X,Y,R]…` (nm from the top left
corner of the map). Code: `src/engine/bias.rs`.

| Value | Setting | Source |
|---|---|---|
| Files and order | every current channel (unit A) of Asylum `.ibw` scans, bias = `SurfaceVoltage` of the file note; sorted by the time in the note, else by file name | estimated |
| Sweeps | a new sweep starts where the bias turns round; scans at the turning bias are split at a pause > 1.5 × the median step, else in the middle | estimated |
| Current offset | median current of the 0 V scans of the sweep, subtracted | estimated |
| Alignment feature | \|d/dx\| of the mean current smoothed with σ 0.8 nm, each line divided by 1.4826 × its median | estimated |
| Alignment matches | cross-correlation peak within 1.5 nm (reference image) or 0.4 nm (scans 1 and 2 apart) of the current estimate, kept if the normalised cross-correlation of the overlap ≥ 0.30; assumed errors 0.15 and 0.10 nm | estimated |
| Atomic lattice | used when a pixel is < 1/4 lattice constant (default 0.316 nm, MoS₂): ring at 2/(√3 a) with relative σ 0.12, scans 1–3 apart, within 0.45 a, error 0.02 nm × √distance | estimated |
| Drift solution | least squares over all scans, prior on the drift acceleration 0.1 nm/min², matches off by > 4σ dropped, 3 passes with a reference from the clearest quarter of the scans | estimated |
| Background of a spot | mean over the ring 1.5–2.5 radii, without pixels closer than 1.5 radii to other spots; needs ≥ 3 spot and ≥ 10 ring pixels | estimated |
| Spot at the edge | left out of a scan when its centre is closer to the edge than its radius or 10 % of the frame, whichever is smaller | estimated |
| ln ratio | ln(I spot / I background) per scan, then averaged; empty where a current is < 5 pA or the signs differ | estimated |
| Constant-factor test | I spot = a + k · I background per sweep, −2.0 … −1.5 V by default; weights from 0.5 pA and 5 % of the current above the lowest, errors scaled by the scatter; curvature = quadratic term over its error, t test with n − 3 degrees of freedom, sweeps combined with Stouffer's z | standard statistics; range and weights estimated |
| Limits of the test | a plateau that changes with bias inside the range changes k; a feature narrower than the bias step or at the last bias is easily missed | own simulations |
| Empty positions | up to 80 random disks (fixed seed) ≥ 6 radii from every spot; the curvature counts as found above 1.96 or their 95 % limit, whichever is larger | estimated |

## Editing, undo and keys

| Value | Setting | Source |
|---|---|---|
| Undo steps kept | 50, at most ~400 MB of saved-project size in total | estimated |
| When a step is recorded | after a click, key, drop, scroll or finished fit, once no mouse button is held and no text field is being edited, if the project changed | estimated |
| Common keys | Undo Ctrl+Z, Redo Ctrl+Shift+Z, Delete Del (project panel), New Workbook Ctrl+N, New Project Ctrl+Shift+N, Open Ctrl+O, Save Ctrl+S, Save As Ctrl+Shift+S, Close tab Ctrl+W, Next/Previous tab Ctrl+Tab / Ctrl+Shift+Tab, Full screen F11, shortcuts list F1 | common desktop convention (⌘ on macOS) |
| Plotting-program keys | Import Ctrl+3, Set Column Values Ctrl+Q (Control+Q on macOS), Nonlinear Fit Ctrl+Y | common plotting-program shortcuts |
| Other keys | Rescale Ctrl+R, Export PNG Ctrl+E; light/dark, AFM open, graph axes, exit unbound | estimated |
| Custom keys | Edit / Help → Keyboard Shortcuts…, saved in the settings folder next to the theme | definition |

## Strain analysis (version 0.2.0)

Spectroscopy ▸ Strain analysis. One Lorentzian over a straight background per peak window
(own definition); strain (%) = (position − unstrained position) ÷ shift rate. The unstrained
position is the mean of the spectra ticked "untreated", otherwise the preset value.
Windows and TMD peak positions are typical monolayer values (estimated). Rates left empty are
not known to this preset: enter your own. All rates are to be checked against the papers.

| Preset | Peak | Window | Unstrained | Uniaxial /% | Biaxial /% | Source |
|---|---|---|---|---|---|---|
| Graphene | G | 1540–1630 cm⁻¹ (est.) | 1581.6 cm⁻¹ | — (G⁺ −10.8, G⁻ −31.7) | −69.1 (verify) | Lee 2012; Mohiuddin 2009 |
| Graphene | 2D | 2600–2760 cm⁻¹ (est.) | 2676.9 cm⁻¹ | −64 | — | Lee 2012; Mohiuddin 2009 |
| MoS2 1L | E′ | 375–395 cm⁻¹ | 385 (est.) | −2.1 (verify) | — | Conley 2013 |
| MoS2 1L | A1′ | 398–412 cm⁻¹ | 405 (est.) | — | — | estimated |
| MoS2 1L | PL A | 1.80–1.95 eV | 1.88 (est.) | −0.045 eV | −0.099 eV | Conley 2013; Lloyd 2016 |
| WS2 1L | E′/2LA, A1′ | est. | 356, 418 cm⁻¹ (est.) | — | — | estimated |
| WS2 1L | PL A | 1.93–2.07 eV (est.) | 2.0 eV (est.) | — | −0.094 eV | Frisenda 2017 |
| MoSe2 1L | A1′, E′ | est. | 241, 287 cm⁻¹ (est.) | — | — | estimated |
| MoSe2 1L | PL A | 1.50–1.64 eV (est.) | 1.57 eV (est.) | — | −0.033 eV | Frisenda 2017 |
| WSe2 1L | E′/A1′ | est. | 250 cm⁻¹ (est.) | — | — | estimated |
| WSe2 1L | PL A | 1.58–1.72 eV (est.) | 1.65 eV (est.) | — | −0.063 eV | Frisenda 2017 |

Frisenda rates are A-exciton shifts per % of polypropylene substrate strain (thermal expansion,
reflectance); the paper estimates ~75 % strain transfer, so strain computed with them is the
substrate-equivalent strain and the flake strain may be lower. No literature Raman rates are
built in for WS2, MoSe2, WSe2: enter your own.

Graphene vector model (Lee et al., Nat. Commun. 3, 1024 (2012)): (ΔωG, Δω2D) is split along
the strain line (slope 2.2) and the hole-doping line (slope 0.70) through the reference point;
ε = ΔωG(strain) ÷ G rate. No carrier density is computed.
Custom presets are saved to strain_presets.json beside the theme file.
References: Mohiuddin et al., PRB 79, 205433 (2009); Conley et al., Nano Lett. 13, 3626 (2013);
Lloyd et al., Nano Lett. 16, 5836 (2016); Frisenda et al., npj 2D Mater. Appl. 1, 10 (2017).
