# Vantera

Analysis software for 2D materials. Vantera brings Raman, photoluminescence, XPS and AFM analysis
into one desktop app: open a folder of spectra or a height image, run the analysis, and get the
fits, tables and figures ready for a paper.

**Website:** https://freeedericschubert.github.io/vantera · **Downloads:** [releases](https://github.com/FreeedericSchubert/vantera/releases/latest)

![Raman fits of a MoS₂ monolayer and pyramid](site/public/raman.png)

## What it does
- **Raman:** two-mode Voigt fits (E2g/A1g, E′/A1′, G/2D) with presets for MoS₂, WS₂, MoSe₂, WSe₂,
  graphene and hBN; galleries and overlays; strain and doping from peak shifts; Raman maps.
  Opens Renishaw WiRE, GRAMS SPC, JCAMP-DX and Princeton SPE files directly.
- **Photoluminescence:** trion / A / B exciton deconvolution; wavelength files converted to energy
  with the λ²/hc Jacobian; X axis in eV, nm, cm⁻¹ or meV; reads the same instrument files as Raman.
- **Advanced fitting:** Gaussian, Lorentzian, Voigt, pseudo-Voigt, Fano and asymmetric shapes;
  polynomial, ALS, airPLS, spline and Shirley baselines; shared and linked parameters; standard
  errors, confidence intervals, AIC/BIC and bootstrap.
- **XPS:** VAMAS, PHI MultiPak (.spe), SPECS Prodigy (.xy) and Scienta SES (.txt) import; Shirley
  background, doublet fits, atomic % and charge correction.
- **AFM and optical:** Gwyddion, Asylum, Bruker, JPK and Nanonis files; levelling, grains, flake
  thickness, step heights and 3D views; optical contrast.
- **Conductive AFM:** bias series of current maps (Asylum .ibw): drift alignment, current-voltage
  curves of picked spots against their surroundings, and a test whether a spot only multiplies the
  local current by a constant factor.
- **Graphs and data:** workbooks with formulas and statistics; line, scatter, column, contour and
  map plots; colour-blind-safe colours by default (Okabe–Ito lines, Cividis maps).
- **Figures for publication:** presets for Nature, Science, ACS, RSC, Elsevier, Wiley, APS, AIP and
  IOP set the page size in mm, text and line widths in pt and the panel letter, with a warning
  below the journal's minimum text size; export as vector PDF or SVG, or TIFF or PNG at 300, 600
  or 1200 dpi.

The numerical methods and every default value are listed in [MECHANICS.md](MECHANICS.md).

## File formats
| Data | Formats |
|---|---|
| Spectra and tables | `.txt` `.csv` `.tsv` `.dat` `.asc` `.prn` `.xyz`, two- or multi-column, with or without headers |
| Raman / PL | Renishaw WiRE `.wdf` (spectra, maps, series), GRAMS `.spc`, JCAMP-DX `.jdx` `.dx`, Princeton `.spe`, LabSpec text exports |
| XPS | VAMAS `.vms`, PHI MultiPak `.spe`, SPECS Prodigy `.xy`, Scienta SES `.txt` |
| AFM / SPM | Gwyddion `.gwy` `.gsf`, Asylum `.ibw` `.h5`, Bruker `.spm` `.001`…, JPK `.jpk`, Nanonis `.sxm` |
| Images | `.tif` `.png` `.jpg` `.bmp` |
| Export | PDF, SVG, TIFF and PNG figures, CSV tables, Vantera projects |

The readers are tested on the public test files of rosettasciio, spc, jcamp and pynxtools-xps;
the Renishaw WDF values match rosettasciio's reference values.

## Install
**Debian / Ubuntu:** download `vantera_<version>_amd64.deb` from the releases page, then
```bash
sudo apt install ./vantera_<version>_amd64.deb
```

**Any Linux (x86_64):** download `vantera-<version>-linux-x86_64.tar.gz`, then
```bash
tar xzf vantera-<version>-linux-x86_64.tar.gz
cd vantera-<version>-linux-x86_64
./install.sh
```
`./install.sh` installs for your user only and needs no password; `./uninstall.sh` removes it.

**Windows:** download `vantera-<version>-windows-x86_64.zip`, unzip it and run `vantera.exe`.
The program is not code-signed, so SmartScreen may ask once (More info ▸ Run anyway).

**macOS (Apple silicon and Intel, macOS 11 or newer):** open `vantera-<version>-macos-universal.dmg`
and drag Vantera to Applications. The app is not notarized: open it the first time with
right-click ▸ Open (or Open Anyway in System Settings ▸ Privacy & Security).

**From source:** needs Rust 1.95 or newer.
```bash
git clone https://github.com/FreeedericSchubert/vantera
cd vantera
cargo build --release
./target/release/vantera
```
Linux packages are built with `packaging/linux/build.sh`, the macOS app with
`packaging/macos/build.sh` (on a Mac). See [docs/PACKAGING.md](docs/PACKAGING.md).

## Development
```bash
cargo test --release
cargo clippy --release
```
The GitHub Actions workflows run the tests, clippy and `cargo audit` on every push
(`.github/workflows/ci.yml`), build the Windows and macOS packages (`windows.yml`, `macos.yml`, also
runnable by hand), build all release files when a `v*` tag is pushed (`release.yml`)
and publish the website (`site/index.html`) and a [marimo](https://marimo.io) notebook
(`site/notebook.py`, under `/notebook/`) to GitHub Pages (`pages.yml`).

To contribute, see [CONTRIBUTING.md](CONTRIBUTING.md). For help, support and how decisions are
made, see [SUPPORT.md](SUPPORT.md).

## Citing
If you use Vantera in published work, please cite it; see [CITATION.cff](CITATION.cff)
(GitHub shows it under "Cite this repository").

## Screenshot data
The screenshots use public datasets: Zenodo records
[10.5281/zenodo.5866629](https://doi.org/10.5281/zenodo.5866629) (MoS₂ Raman),
[10.5281/zenodo.1312844](https://doi.org/10.5281/zenodo.1312844) (hBN AFM) and
[10.5281/zenodo.10389596](https://doi.org/10.5281/zenodo.10389596) (MoS₂ XPS), all CC BY 4.0.

## License
MIT, see [LICENSE](LICENSE).

Vantera is research software. Check fitted values against your own judgement before you publish them.
