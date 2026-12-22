# Changelog

## Unreleased
### Added
- Bias series of current maps (Microscopy menu, `--bias`): opens folders of Asylum `.ibw` scans of
  one area at different bias, aligns the drift, and gives the I–V curve of each picked spot and of
  its background, with the constant-factor test (factor k and curvature per sweep, checked at empty
  positions of the same map). Results go to workbooks, graphs and a result table.

## 0.3.0
### Added
- Figure for Publication (File ▸ Export, Graph menu): journal presets (Nature, Science, ACS, RSC,
  Elsevier, Wiley, APS, AIP, IOP, thesis A4), size in mm, text and lines in pt, box or open
  frame, ticks in or out, panel letters, and export to vector PDF and SVG or to TIFF and PNG at
  300–1200 dpi. Text uses the bundled Liberation Sans (Helvetica metrics, SIL OFL).
- Raman/PL files: Renishaw WiRE `.wdf` (spectra, maps, series), GRAMS `.spc` (new and old
  format), JCAMP-DX `.jdx`/`.dx`, Princeton Instruments `.spe`.
- XPS files: PHI MultiPak `.spe`, SPECS Prodigy `.xy` (separate scans averaged, loop cycles as
  columns), Scienta SES `.txt` (sequence iterations as columns).

### Changed
- Colour-blind-safe defaults: curves use the Okabe–Ito palette, maps, contours and AFM images use
  Cividis. The rainbow palettes (Turbo, Jet) are still available and are labelled as not
  colour-blind safe.
- The website is a static page (site/index.html); the marimo notebook moves to /notebook/.

### Fixed
- Malformed or hostile files (AFM/SPM, TIFF, VAMAS, projects) fail with an error instead of
  crashing or allocating huge amounts of memory: grid sizes, TIFF directories and sample counts
  are checked before reading.
- ASCII import takes the column count from the data rows.
- Raman sharp-line detection and the Raman amplitude floor are robust to repeated X values and
  very weak spectra.
- Resampling rejects an invalid step or more than 10⁷ points.
- An unreadable custom strain-parameter file is backed up before it is overwritten.
- `cargo audit`: `url` updated to 2.5.9.

## 0.2.1
- Raman and PL X axis in Raman shift (cm⁻¹ or meV), eV, nm or absolute cm⁻¹, with optional
  Jacobian intensity scaling.
- AFM 3D export of the current view, as a smooth or faceted surface.
- VAMAS (.vms) and Asylum .h5 import; blue–gold palette.
- Fixes found by testing with public CC-BY datasets (PL wavelength files, PL area floor,
  truncated VAMAS files, AFM step detection, stitched-tile grains, optical vignetting).

## Earlier versions
Not recorded.
