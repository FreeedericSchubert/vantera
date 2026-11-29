import marimo

__generated_with = "0.10.0"
app = marimo.App(width="medium", app_title="Vantera")


@app.cell(hide_code=True)
def _():
    import marimo as mo
    import numpy as np
    import matplotlib.pyplot as plt

    # one place to set the GitHub repository
    REPO = "OWNER/vantera"
    VERSION = "0.3.0"
    # Okabe–Ito, the palette Vantera uses by default (colour-blind safe)
    OI = ["#000000", "#0072B2", "#D55E00", "#009E73", "#CC79A7", "#E69F00", "#56B4E9", "#F0E442"]
    HC_EV_NM = 1239.841984
    CM1_PER_EV = 8065.54394

    def img(name, caption):
        src = str(mo.notebook_location() / "public" / name)
        return mo.vstack([mo.image(src=src, alt=caption, rounded=True), mo.md(f"*{caption}*")])

    return CM1_PER_EV, HC_EV_NM, OI, REPO, VERSION, img, mo, np, plt


@app.cell(hide_code=True)
def _(REPO, VERSION, img, mo):
    mo.vstack(
        [
            mo.md(
                f"""
# Vantera
### Analysis software for 2D materials

Vantera brings Raman, photoluminescence, XPS and AFM analysis into one desktop app.
Open a folder of spectra or a height image, run the analysis, and get the fits, tables and
figures ready for a paper.

[Download for Linux](https://github.com/{REPO}/releases/latest) ·
[Source code](https://github.com/{REPO})
· Version {VERSION} · Linux, Windows and macOS

This page is a [marimo](https://marimo.io) notebook running in your browser: the two
calculators further down are live.
"""
            ),
            img("hero3d.png", "AFM height map of hBN flakes, rendered in 3D."),
        ]
    )
    return


@app.cell(hide_code=True)
def _(mo):
    def card(title, items):
        return mo.md(f"**{title}**\n\n" + "\n".join(f"- {i}" for i in items))

    mo.vstack(
        [
            mo.md(
                """
## What it does
The analyses are built around the questions you ask of TMD, graphene and hBN samples:
layer number, strain, doping, thickness and composition.
"""
            ),
            mo.hstack(
                [
                    card("Raman", [
                        "Two-mode Voigt fits (E2g/A1g, E′/A1′, G/2D) with presets for MoS₂, WS₂, MoSe₂, WSe₂, graphene and hBN",
                        "Galleries, overlays and stacked plots against a reference",
                        "Strain and doping from peak shifts",
                        "Raman maps with ratio and position images",
                    ]),
                    card("Photoluminescence", [
                        "Trion / A / B exciton deconvolution with Lorentzians",
                        "Wavelength files converted to energy with the λ²/hc Jacobian",
                        "Trion/A ratios and bound checks on every parameter",
                        "X axis in eV, nm, cm⁻¹ or meV",
                    ]),
                    card("Advanced fitting", [
                        "Gaussian, Lorentzian, Voigt, pseudo-Voigt, Fano and asymmetric shapes",
                        "Polynomial, ALS, airPLS, spline and Shirley baselines",
                        "Shared, fixed and linked parameters, global fits",
                        "Standard errors, confidence intervals, AIC/BIC and bootstrap",
                    ]),
                ],
                widths="equal",
                wrap=True,
            ),
            mo.hstack(
                [
                    card("XPS", [
                        "Reads VAMAS (.vms) files block by block",
                        "Shirley background and doublet fits",
                        "Atomic % from your own sensitivity-factor table",
                        "Charge correction to a reference line",
                    ]),
                    card("AFM and optical", [
                        "Plane and line levelling, grain detection and flake thickness",
                        "Height profiles with automatic step height",
                        "Smooth 3D surfaces, exported from the view you set",
                        "Optical contrast with a fitted background for vignetting",
                    ]),
                    card("Graphs and data", [
                        "Workbooks with formulas, statistics and linear fits",
                        "Line, scatter, column, contour and map plots",
                        "Colour-blind-safe colours by default (Okabe–Ito lines, Cividis maps)",
                        "Export as PNG or SVG at any size",
                    ]),
                ],
                widths="equal",
                wrap=True,
            ),
        ]
    )
    return (card,)


@app.cell(hide_code=True)
def _(img, mo):
    mo.vstack(
        [
            mo.md("## A short tour\nAll screenshots use public datasets (credited at the end)."),
            mo.ui.tabs(
                {
                    "Raman in one click": mo.vstack([
                        mo.md(
                            "Choose your spectra, and Vantera picks the material from the file names or from the "
                            "strongest Raman line. It fits both modes and reports the positions, widths and their "
                            "uncertainties. A peak that ends up at the edge of its window is flagged, so a wrong "
                            "preset can't go unnoticed."
                        ),
                        img("raman.png", "MoS₂ monolayer and pyramid: E2g and A1g fitted, peak positions and widths labelled."),
                    ]),
                    "Galleries and tables": mo.vstack([
                        mo.md(
                            "Every run writes its numbers to a workbook and its figures to graphs you can restyle. "
                            "Results stay with the project, so you can repeat an analysis months later."
                        ),
                        img("gallery.png", "One panel per spectrum, normalised for comparison."),
                    ]),
                    "AFM thickness": mo.vstack([
                        mo.md(
                            "Gwyddion, Asylum, Bruker, JPK and Nanonis files open directly. Vantera levels the map, "
                            "finds the flakes and measures their height against the substrate."
                        ),
                        img("afm2d.png", "hBN flakes: grains outlined, profile with an automatic step height."),
                    ]),
                    "3D views": mo.vstack([
                        mo.md(
                            "Drag the surface to the angle you want and export it at up to 12000 px. You can choose a "
                            "smooth surface, interpolated between the measured points, or the raw triangle mesh."
                        ),
                        img("afm3d.png", "Turn, tilt and height scale set by hand or by dragging."),
                    ]),
                }
            ),
        ]
    )
    return


@app.cell(hide_code=True)
def _(mo):
    laser = mo.ui.number(start=200, stop=2000, step=0.01, value=532.0, label="Laser line (nm)")
    shift = mo.ui.number(start=-5000, stop=5000, step=0.1, value=403.0, label="Raman shift (cm⁻¹)")
    mo.vstack(
        [
            mo.md(
                """
## Try it: spectral units
Vantera can draw a Raman or PL axis in cm⁻¹, meV, eV or nm. All conversions go through the
photon energy, *E* = *hc*/λ. Enter a laser line and a Stokes shift:
"""
            ),
            mo.hstack([laser, shift], justify="start"),
        ]
    )
    return laser, shift


@app.cell(hide_code=True)
def _(CM1_PER_EV, HC_EV_NM, laser, mo, shift):
    e_laser = HC_EV_NM / laser.value
    e_scat = e_laser - shift.value / CM1_PER_EV
    if e_scat > 0:
        lam = HC_EV_NM / e_scat
        out = mo.md(
            f"""
| quantity | value |
|---|---|
| Shift | {shift.value:.2f} cm⁻¹ = {shift.value / CM1_PER_EV * 1000:.3f} meV |
| Laser photon energy | {e_laser:.5f} eV |
| Scattered photon energy | {e_scat:.5f} eV |
| Scattered wavelength | {lam:.3f} nm |
| Absolute wavenumber | {e_scat * CM1_PER_EV:.1f} cm⁻¹ |
"""
        )
    else:
        out = mo.callout(mo.md("The shift is larger than the laser photon energy."), kind="warn")
    out
    return


@app.cell(hide_code=True)
def _(mo):
    fwhm_g = mo.ui.slider(0.0, 10.0, step=0.1, value=3.0, label="Gaussian FWHM (cm⁻¹)", show_value=True)
    fwhm_l = mo.ui.slider(0.0, 10.0, step=0.1, value=3.0, label="Lorentzian FWHM (cm⁻¹)", show_value=True)
    mo.vstack(
        [
            mo.md(
                """
## Try it: Voigt peak shape
A Raman line is a Lorentzian (the phonon lifetime) blurred by the spectrometer, which is close
to a Gaussian. Their convolution is the Voigt profile Vantera fits. Move the two widths and
compare the shapes at equal area:
"""
            ),
            mo.hstack([fwhm_g, fwhm_l], justify="start"),
        ]
    )
    return fwhm_g, fwhm_l


@app.cell(hide_code=True)
def _(OI, fwhm_g, fwhm_l, mo, np, plt):
    x = np.linspace(-20, 20, 2001)
    dx = x[1] - x[0]
    fg, fl = max(fwhm_g.value, 1e-3), max(fwhm_l.value, 1e-3)
    sigma = fg / (2 * np.sqrt(2 * np.log(2)))
    gam = fl / 2
    gauss = np.exp(-0.5 * (x / sigma) ** 2) / (sigma * np.sqrt(2 * np.pi))
    lor = gam / np.pi / (x**2 + gam**2)
    voigt = np.convolve(gauss, lor, mode="same") * dx
    # Olivero & Longbothum approximation of the Voigt FWHM
    fv = 0.5346 * fl + np.sqrt(0.2166 * fl**2 + fg**2)

    fig, ax = plt.subplots(figsize=(7, 3.6))
    ax.plot(x, gauss, color=OI[1], lw=1.5, label=f"Gaussian ({fg:.1f} cm⁻¹)")
    ax.plot(x, lor, color=OI[2], lw=1.5, ls="--", label=f"Lorentzian ({fl:.1f} cm⁻¹)")
    ax.plot(x, voigt, color=OI[0], lw=2.2, label=f"Voigt ({fv:.2f} cm⁻¹)")
    ax.set_xlabel("Raman shift from the line centre (cm⁻¹)")
    ax.set_ylabel("Intensity (equal area)")
    ax.set_xlim(-20, 20)
    ax.set_ylim(bottom=0)
    ax.legend(frameon=False)
    ax.spines[["top", "right"]].set_visible(False)
    fig.tight_layout()
    mo.vstack([fig, mo.md(f"Voigt FWHM ≈ {fv:.2f} cm⁻¹ (Olivero–Longbothum). Line colours: Okabe–Ito, colour-blind safe.")])
    return


@app.cell(hide_code=True)
def _(mo):
    mo.md(
        """
## File formats
Open a single file or a whole folder. Instrument metadata such as the laser line is read when the file has it.

| Data | Formats |
|---|---|
| Spectra and tables | `.txt` `.csv` `.tsv` `.dat` `.asc` `.prn` `.xyz`, two-column and multi-column, with or without headers |
| XPS | VAMAS `.vms` |
| AFM / SPM | Gwyddion `.gwy` `.gsf`, Asylum `.ibw` `.h5`, Bruker `.spm` `.001`…, JPK `.jpk`, Nanonis `.sxm` |
| Images | `.tif` `.png` `.jpg` `.bmp` |
| Export | PNG and SVG figures, CSV tables, Vantera projects |
"""
    )
    return


@app.cell(hide_code=True)
def _(REPO, VERSION, mo):
    mo.md(
        f"""
## Download
Vantera is a single program that needs no other installation. All files are on the
[releases page](https://github.com/{REPO}/releases/latest).

**Debian / Ubuntu**: package `vantera_{VERSION}_amd64.deb`
```bash
sudo apt install ./vantera_{VERSION}_amd64.deb
```

**Any Linux**: archive `vantera-{VERSION}-linux-x86_64.tar.gz`. Run it from the folder, or install it for your user without a password:
```bash
tar xzf vantera-{VERSION}-linux-x86_64.tar.gz
cd vantera-{VERSION}-linux-x86_64
./install.sh
```

**Windows**: archive `vantera-{VERSION}-windows-x86_64.zip`. Unzip it and run `vantera.exe`; SmartScreen may ask once (More info ▸ Run anyway).

**macOS** (Apple silicon and Intel, macOS 11+): disk image `vantera-{VERSION}-macos-universal.dmg`. Drag Vantera to Applications and open it the first time with right-click ▸ Open.

**From source**: needs Rust 1.95 or newer.
```bash
git clone https://github.com/{REPO}
cd vantera
cargo build --release
```

---
Screenshot data: Zenodo records [10.5281/zenodo.5866629](https://doi.org/10.5281/zenodo.5866629) (MoS₂ Raman)
and [10.5281/zenodo.1312844](https://doi.org/10.5281/zenodo.1312844) (hBN AFM), both CC BY 4.0.
Vantera is research software. Check fitted values against your own judgement before you publish them.
License: [MIT](https://github.com/{REPO}/blob/main/LICENSE)
"""
    )
    return


if __name__ == "__main__":
    app.run()
