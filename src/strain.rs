//! Strain analysis of graphene and monolayer TMDs from Raman and PL peak shifts, with one
//! preset per material. Every coefficient carries its literature source; a coefficient the
//! literature summary here isn't sure of is left empty, to be filled from one's own
//! reference. Peak windows and reference positions without a source are typical monolayer
//! values, marked "estimated" (see MECHANICS.md, "Strain analysis").

use crate::fit::{self, Param};
use crate::spectro as sp;
use serde::{Deserialize, Serialize};

/// Raman shift (cm⁻¹) or photon energy (eV).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    Raman,
    Pl,
}

impl Axis {
    pub fn unit(self) -> &'static str {
        match self {
            Axis::Raman => "cm⁻¹",
            Axis::Pl => "eV",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Uniaxial,
    Biaxial,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Uniaxial => "uniaxial",
            Mode::Biaxial => "biaxial",
        }
    }
}

/// One mode (Raman) or exciton (PL): its fit window, unstrained position and shift rates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Peak {
    pub name: String,
    pub lo: f64,
    pub hi: f64,
    /// Unstrained position (cm⁻¹ or eV); replaced by the mean of the untreated spectra when
    /// those are ticked.
    pub ref_pos: f64,
    /// Shift per % uniaxial strain (cm⁻¹/% or eV/%); None = not known; the user can enter one.
    pub uni: Option<f64>,
    /// Shift per % biaxial strain.
    pub bi: Option<f64>,
    /// Where the coefficients and positions come from.
    pub source: String,
}

/// Lee et al. strain/doping vector model for graphene: the G–2D plane is split along the
/// strain line and the hole-doping line through the unstrained, undoped point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vector {
    pub g0: f64,
    pub d0: f64,
    /// Δω2D/ΔωG for pure strain.
    pub strain_slope: f64,
    /// Δω2D/ΔωG for pure hole doping.
    pub doping_slope: f64,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub raman: Vec<Peak>,
    pub pl: Vec<Peak>,
    pub vector: Option<Vector>,
    pub note: String,
}

const EST: &str = "estimated (typical monolayer value; set your own)";
const LEE: &str = "Lee et al., Nat. Commun. 3, 1024 (2012), 514.5 nm";
const MOHIUDDIN: &str = "Mohiuddin et al., Phys. Rev. B 79, 205433 (2009)";
const CONLEY: &str = "Conley et al., Nano Lett. 13, 3626 (2013)";
const LLOYD: &str = "Lloyd et al., Nano Lett. 16, 5836 (2016)";
const FRISENDA: &str = "Frisenda et al., npj 2D Mater. Appl. 1, 10 (2017), Table 2, per % PP substrate strain (transfer ~0.75, so the flake rate is larger)";

fn pk(name: &str, lo: f64, hi: f64, ref_pos: f64, uni: Option<f64>, bi: Option<f64>, source: &str) -> Peak {
    Peak { name: name.into(), lo, hi, ref_pos, uni, bi, source: source.into() }
}

/// The built-in presets: graphene, MoS2, WS2, MoSe2, WSe2.
pub fn builtin() -> Vec<Preset> {
    vec![
        Preset {
            name: "Graphene".into(),
            raman: vec![
                pk(
                    "G",
                    1540.0,
                    1630.0,
                    1581.6,
                    None,
                    Some(-69.1),
                    &format!(
                        "ω0 {LEE}; biaxial −69.1 cm⁻¹/% as cited with {LEE} (verify). Uniaxial strain splits G into \
                         G⁺ −10.8 and G⁻ −31.7 cm⁻¹/% ({MOHIUDDIN}); one peak can't use either, so it is left empty"
                    ),
                ),
                pk(
                    "2D",
                    2600.0,
                    2760.0,
                    2676.9,
                    Some(-64.0),
                    None,
                    &format!("ω0 {LEE}; uniaxial −64 cm⁻¹/% {MOHIUDDIN}. 2D moves with the laser line: use your own untreated reference"),
                ),
            ],
            pl: vec![],
            vector: Some(Vector {
                g0: 1581.6,
                d0: 2676.9,
                strain_slope: 2.2,
                doping_slope: 0.70,
                source: format!("{LEE}: strain line slope 2.2, hole-doping line slope 0.70"),
            }),
            note: "G window includes the split G⁺/G⁻; D (~1350 cm⁻¹) is not used for strain.".into(),
        },
        Preset {
            name: "MoS2 (1L)".into(),
            raman: vec![
                pk("E′ (E2g)", 375.0, 395.0, 385.0, Some(-2.1), None, &format!("window, ω0 {EST}; uniaxial −2.1 cm⁻¹/% {CONLEY} (verify)")),
                pk("A1′ (A1g)", 398.0, 412.0, 405.0, None, None, &format!("window, ω0 {EST}; A1′ is hardly strain sensitive and doping sensitive")),
            ],
            pl: vec![pk(
                "A exciton",
                1.80,
                1.95,
                1.88,
                Some(-0.045),
                Some(-0.099),
                &format!("window, E0 {EST}; uniaxial −45 meV/% {CONLEY}; biaxial −99 meV/% {LLOYD}"),
            )],
            vector: None,
            note: "A single Lorentzian per window; the A⁻ trion sits inside the A window.".into(),
        },
        Preset {
            name: "WS2 (1L)".into(),
            raman: vec![
                pk("E′ / 2LA(M)", 345.0, 362.0, 356.0, None, None, &format!("window, ω0 {EST}; E′ overlaps 2LA(M) at ~352 cm⁻¹; coefficients: not set")),
                pk("A1′", 410.0, 425.0, 418.0, None, None, &format!("window, ω0 {EST}; coefficients: not set")),
            ],
            pl: vec![pk("A exciton", 1.93, 2.07, 2.0, None, Some(-0.094), &format!("window, E0 {EST}; biaxial −94 meV/% {FRISENDA}; uniaxial: not set"))],
            vector: None,
            note: String::new(),
        },
        Preset {
            name: "MoSe2 (1L)".into(),
            raman: vec![
                pk("A1′", 235.0, 247.0, 241.0, None, None, &format!("window, ω0 {EST}; coefficients: not set")),
                pk("E′", 280.0, 293.0, 287.0, None, None, &format!("window, ω0 {EST}; weak in 1L; coefficients: not set")),
            ],
            pl: vec![pk("A exciton", 1.50, 1.64, 1.57, None, Some(-0.033), &format!("window, E0 {EST}; biaxial −33 meV/% {FRISENDA}; uniaxial: not set"))],
            vector: None,
            note: String::new(),
        },
        Preset {
            name: "WSe2 (1L)".into(),
            raman: vec![pk(
                "E′ / A1′",
                242.0,
                258.0,
                250.0,
                None,
                None,
                &format!("window, ω0 {EST}; E′ and A1′ are nearly degenerate in 1L; coefficients: not set"),
            )],
            pl: vec![pk("A exciton", 1.58, 1.72, 1.65, None, Some(-0.063), &format!("window, E0 {EST}; biaxial −63 meV/% {FRISENDA}; uniaxial: not set"))],
            vector: None,
            note: String::new(),
        },
    ]
}

/// Custom presets kept beside the theme and key files.
pub fn custom_file(dir_of: &std::path::Path) -> std::path::PathBuf {
    dir_of.with_file_name("strain_presets.json")
}

pub fn load_custom(path: &std::path::Path) -> Vec<Preset> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save_custom(path: &std::path::Path, list: &[Preset]) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    // a file this version cannot read is kept as .bak instead of being overwritten
    if let Ok(old) = std::fs::read_to_string(path) {
        if serde_json::from_str::<Vec<Preset>>(&old).is_err() {
            std::fs::write(path.with_extension("json.bak"), old).map_err(|e| e.to_string())?;
        }
    }
    let t = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    std::fs::write(path, t).map_err(|e| e.to_string())
}

// ── peak fit ─────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct PeakFit {
    pub pos: f64,
    pub pos_err: f64,
    pub fwhm: f64,
    pub r2: f64,
    /// Fit + linear background over the window.
    pub curve: Vec<(f64, f64)>,
    /// The measured points of the window.
    pub data: Vec<(f64, f64)>,
}

fn lorentz_line(p: &[f64], x: f64) -> f64 {
    sp::lorentz(x, p[0], p[1], p[2]) + p[3] + p[4] * x
}

/// One Lorentzian over a straight background inside [lo, hi].
/// Minimum points for the Lorentzian-plus-line fit (5 parameters).
pub const FIT_MIN_POINTS: usize = 8;
const FIT_WIDEN_STEPS: usize = 4;

pub fn fit_peak(spec: &[(f64, f64)], lo: f64, hi: f64) -> Result<PeakFit, String> {
    let sorted = sp::sorted(spec.to_vec());
    // Coarse gratings put too few points in a narrow window: widen it on both sides, up to twice its
    // width, until it holds FIT_MIN_POINTS. The centre stays bounded to the preset window.
    let span = hi - lo;
    let mut w = sp::window(&sorted, (lo, hi));
    for k in 1..=FIT_WIDEN_STEPS {
        if w.len() >= FIT_MIN_POINTS {
            break;
        }
        let pad = span * 0.5 * k as f64 / FIT_WIDEN_STEPS as f64;
        w = sp::window(&sorted, (lo - pad, hi + pad));
    }
    if w.len() < FIT_MIN_POINTS {
        return Err(format!("too few points in {lo}–{hi} (only {} even with the window widened to twice its width)", w.len()));
    }
    let (x0, y0) = w[0];
    let (x1, y1) = w[w.len() - 1];
    let slope = if x1 > x0 { (y1 - y0) / (x1 - x0) } else { 0.0 };
    let base = |x: f64| y0 + slope * (x - x0);
    let (cx, h) = w.iter().map(|&(x, y)| (x, y - base(x))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    if h <= 0.0 {
        return Err(format!("no peak in {lo}–{hi}"));
    }
    let s0 = span / 10.0;
    let ymax = w.iter().map(|p| p.1.abs()).fold(0.0, f64::max).max(1e-12);
    let params = [
        Param::within(h * std::f64::consts::PI * s0, 0.0, f64::INFINITY),
        Param::within(cx, lo, hi),
        Param::within(s0, span / 500.0, span),
        Param::within(y0 - slope * x0, -1e3 * ymax - (slope * x0).abs(), 1e3 * ymax + (slope * x0).abs()),
        Param::within(slope, -f64::INFINITY, f64::INFINITY),
    ];
    let b = fit::fit_bounded(&lorentz_line, &params, &w, 400)?;
    let v = b.values.clone();
    let curve = sp::sample(&|x| lorentz_line(&v, x), w[0].0.min(lo), w[w.len() - 1].0.max(hi), 300);
    Ok(PeakFit { pos: v[1], pos_err: b.errors[1], fwhm: 2.0 * v[2], r2: b.r2, curve, data: w })
}

// ── strain ───────────────────────────────────────────────────────────────────

/// Strain (%) from a shift and a shift rate per %; NaN without a rate.
pub fn strain_from_shift(delta: f64, rate: Option<f64>) -> f64 {
    match rate {
        Some(r) if r != 0.0 && r.is_finite() => delta / r,
        _ => f64::NAN,
    }
}

/// Split (ΔωG, Δω2D) into a strain part and a doping part along the two lines of the vector
/// model. Returns (ΔωG from strain, ΔωG from doping).
pub fn decompose(v: &Vector, g: f64, d: f64) -> (f64, f64) {
    let (dg, dd) = (g - v.g0, d - v.d0);
    let den = v.strain_slope - v.doping_slope;
    if den.abs() < 1e-12 {
        return (f64::NAN, f64::NAN);
    }
    let a = (dd - v.doping_slope * dg) / den;
    (a, dg - a)
}

/// Points of the strain and doping lines through the reference, for the G–2D plot.
pub fn vector_lines(v: &Vector, g_range: (f64, f64)) -> (Vec<(f64, f64)>, Vec<(f64, f64)>) {
    let line = |k: f64| vec![(g_range.0, v.d0 + k * (g_range.0 - v.g0)), (g_range.1, v.d0 + k * (g_range.1 - v.g0))];
    (line(v.strain_slope), line(v.doping_slope))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decompose_pure_strain_and_doping() {
        let v = builtin()[0].vector.clone().unwrap();
        let (s, d) = decompose(&v, v.g0 - 10.0, v.d0 - 22.0);
        assert!((s + 10.0).abs() < 1e-9 && d.abs() < 1e-9);
        let (s, d) = decompose(&v, v.g0 + 5.0, v.d0 + 3.5);
        assert!(s.abs() < 1e-9 && (d - 5.0).abs() < 1e-9);
    }

    #[test]
    fn strain_needs_a_rate() {
        assert!(strain_from_shift(1.0, None).is_nan());
        assert!((strain_from_shift(-0.045, Some(-0.045)) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn lorentz_fit_finds_centre() {
        let spec: Vec<(f64, f64)> = (0..400)
            .map(|i| {
                let x = 370.0 + i as f64 * 0.1;
                (x, sp::lorentz(x, 300.0, 384.3, 1.5) + 20.0 + 0.1 * (x - 370.0))
            })
            .collect();
        let f = fit_peak(&spec, 375.0, 395.0).unwrap();
        assert!((f.pos - 384.3).abs() < 0.01, "{}", f.pos);
        assert!((f.fwhm - 3.0).abs() < 0.02);
    }

    #[test]
    fn presets_round_trip() {
        let list = builtin();
        let t = serde_json::to_string(&list).unwrap();
        let back: Vec<Preset> = serde_json::from_str(&t).unwrap();
        assert_eq!(list, back);
        assert!(list.iter().all(|p| p.raman.iter().chain(&p.pl).all(|k| k.lo < k.ref_pos && k.ref_pos < k.hi)));
    }

    #[test]
    fn coarse_grid_widens_window() {
        let spec: Vec<(f64, f64)> = (0..100).map(|i| 331.0 + i as f64 * 2.0).map(|x| (x, 5.0 + 100.0 / (1.0 + ((x - 404.0) / 2.5).powi(2)))).collect();
        assert!(sp::window(&spec, (398.0, 412.0)).len() < FIT_MIN_POINTS);
        let f = fit_peak(&spec, 398.0, 412.0).unwrap();
        assert!((f.pos - 404.0).abs() < 0.2, "{}", f.pos);
    }
}
