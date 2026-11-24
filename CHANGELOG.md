# Changelog

## Unreleased
### Changed
- Colour-blind-safe defaults: curves use the Okabe–Ito palette, maps, contours and AFM images use
  Cividis. The rainbow palettes (Turbo, Jet) are still available and are labelled as not
  colour-blind safe.
- The website is a marimo notebook with live unit and peak-shape calculators.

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
