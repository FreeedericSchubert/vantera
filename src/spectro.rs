//! Raman / PL spectroscopy tools based on established analysis scripts
//! (pipeline.py, la_maps.py, pl_bounds_check.py, ptcdi_series.py). Constants carry the
//! script line they come from; see MECHANICS.md, "Spectroscopy tools".

use crate::fit::{self, Bounded, Param};
use std::sync::OnceLock;

/// pipeline.py:154
pub const CM1_PER_EV: f64 = 8065.543937;

// ── Raman (pipeline.py:84-102, 506-536) ──────────────────────────────────────
pub const RAMAN_PROMINENCE: f64 = 15.0;
pub const RAMAN_DISTANCE: usize = 5;
pub const RAMAN_FULL_XLIM: (f64, f64) = (100.0, 900.0);
pub const RAMAN_OVERLAY_XLIM: (f64, f64) = (350.0, 450.0);
pub const RAMAN_BG_PERCENTILE: f64 = 10.0;
pub const RAMAN_AMP_SEED: f64 = 3.0;
pub const RAMAN_AMP_MIN: f64 = 10.0;
/// Defect-activated LA(M) mode marked in the Raman gallery (pipeline.py:1817).
pub const RAMAN_LA_LINE: f64 = 227.0;
/// Si band used to scale raw spectra (pipeline.py:1851).
pub const SI_BAND: (f64, f64) = (510.0, 530.0);

pub struct VoigtWindow {
    pub name: &'static str,
    pub lo: f64,
    pub hi: f64,
    pub center: f64,
    pub sigma: (f64, f64, f64),
    pub gamma: (f64, f64, f64),
}

/// (start, min, max) of sigma and gamma per mode.
pub const RAMAN_WINDOWS: [VoigtWindow; 2] = [
    VoigtWindow { name: "E2g", lo: 379.0, hi: 392.0, center: 384.0, sigma: (0.8, 0.2, 6.0), gamma: (1.0, 0.2, 6.0) },
    VoigtWindow { name: "A1g", lo: 398.0, hi: 412.0, center: 404.0, sigma: (1.2, 0.2, 8.0), gamma: (1.5, 0.2, 8.0) },
];

// ── PL (pipeline.py:105-142, 709-807) ────────────────────────────────────────
pub const PL_FIT_RANGE: (f64, f64) = (1.75, 2.15);
pub const PL_PLOT_RANGE: (f64, f64) = (1.65, 2.20);
pub const PL_CENTER_TOL: f64 = 0.015;
/// Widened bounds of the check script (pl_bounds_check.py: PL_CENTER_TOL = 0.030).
pub const PL_CENTER_TOL_WIDE: f64 = 0.030;
pub const PL_R2_TARGET: f64 = 0.995;
pub const PL_MAX_RETRY: usize = 8;
pub const PL_PERTURB: f64 = 0.15;
pub const PL_AMP_MIN: f64 = 1.0;
/// The area floor is min(PL_AMP_MIN, this × the background-corrected maximum).
pub const PL_AMP_MIN_REL: f64 = 1e-6;
/// An area within this fraction of its floor is "at limit".
pub const AT_LIMIT_AREA: f64 = 1e-3;
/// A centre this close to its bound (eV) or a FWHM this close to its limit (eV) is "at limit"
/// (pl_bounds_check.py: 2e-4 eV and 0.5 meV).
pub const AT_LIMIT_CENTER: f64 = 2e-4;
pub const AT_LIMIT_FWHM: f64 = 5e-4;

pub struct PlPeak {
    pub label: &'static str,
    pub center: f64,
    /// Start amplitude as a fraction of the corrected maximum (the trion uses the maximum itself,
    /// pipeline.py:735, although its config lists 0.5).
    pub amp_fraction: f64,
    pub sigma: (f64, f64, f64),
    pub color: u32,
}

pub const PL_PEAKS: [PlPeak; 3] = [
    PlPeak { label: "A- trion", center: 1.84, amp_fraction: 1.0, sigma: (0.035, 0.010, 0.07), color: 0x0072B2 },
    PlPeak { label: "A exciton", center: 1.89, amp_fraction: 1.0, sigma: (0.025, 0.010, 0.06), color: 0x009E73 },
    PlPeak { label: "B exciton", center: 2.02, amp_fraction: 0.05, sigma: (0.020, 0.008, 0.06), color: 0xE69F00 },
];
/// Start value of the template scale (ptcdi_series.py: 0.05 * max).
pub const TEMPLATE_SCALE_SEED: f64 = 0.05;
/// Template offset: mean below this energy is removed (ptcdi_series.py: fx < 1.8).
pub const TEMPLATE_OFFSET_BELOW: f64 = 1.8;
/// Material presets for the Raman and PL fits. MoS2 uses the values of the original scripts
/// (pipeline.py); the WS2, MoSe2 and WSe2 positions, windows and widths are typical monolayer
/// values (estimated, see MECHANICS.md) to be adjusted to the user's own samples.
pub struct Material {
    pub name: &'static str,
    pub raman_xlim: (f64, f64),
    pub raman: [VoigtWindow; 2],
    /// Defect-activated LA(M) line marked in the gallery, when known.
    pub la_line: Option<f64>,
    pub stacked_xlim: (f64, f64),
    pub pl_fit: (f64, f64),
    pub pl_plot: (f64, f64),
    /// Trion first, neutral A exciton second (the trion/A ratio uses these two).
    pub pl: &'static [PlPeak],
    pub lines_ev: (f64, f64),
    pub note: &'static str,
}

const WIDE_V: (f64, f64, f64) = (1.2, 0.2, 8.0);
const WIDE_G: (f64, f64, f64) = (1.5, 0.2, 8.0);
const TRION_S: (f64, f64, f64) = (0.030, 0.008, 0.07);
const EXC_S: (f64, f64, f64) = (0.022, 0.008, 0.06);

pub const MATERIALS: [Material; 4] = [
    Material {
        name: "MoS2 (1L)",
        raman_xlim: RAMAN_OVERLAY_XLIM,
        raman: RAMAN_WINDOWS,
        la_line: Some(RAMAN_LA_LINE),
        stacked_xlim: (370.0, 420.0),
        pl_fit: PL_FIT_RANGE,
        pl_plot: PL_PLOT_RANGE,
        pl: &PL_PEAKS,
        lines_ev: LINES_EV_WINDOW,
        note: "values from your analysis scripts (pipeline.py)",
    },
    Material {
        name: "WS2 (1L)",
        raman_xlim: (300.0, 450.0),
        raman: [
            VoigtWindow { name: "E′/2LA(M)", lo: 340.0, hi: 364.0, center: 354.0, sigma: WIDE_V, gamma: WIDE_G },
            VoigtWindow { name: "A1′", lo: 410.0, hi: 425.0, center: 418.0, sigma: WIDE_V, gamma: WIDE_G },
        ],
        la_line: None,
        stacked_xlim: (335.0, 430.0),
        pl_fit: (1.80, 2.20),
        pl_plot: (1.75, 2.25),
        pl: &[
            PlPeak { label: "A- trion", center: 1.98, amp_fraction: 0.5, sigma: TRION_S, color: 0x0072B2 },
            PlPeak { label: "A exciton", center: 2.01, amp_fraction: 1.0, sigma: EXC_S, color: 0x009E73 },
        ],
        lines_ev: (2.12, 2.28),
        note: "typical monolayer values (estimated); B exciton (~2.4 eV) is above a 532 nm laser and left out",
    },
    Material {
        name: "MoSe2 (1L)",
        raman_xlim: (200.0, 320.0),
        raman: [
            VoigtWindow { name: "A1′", lo: 235.0, hi: 247.0, center: 241.0, sigma: (0.8, 0.2, 6.0), gamma: (1.0, 0.2, 6.0) },
            VoigtWindow { name: "E′", lo: 280.0, hi: 293.0, center: 287.0, sigma: WIDE_V, gamma: WIDE_G },
        ],
        la_line: None,
        stacked_xlim: (225.0, 300.0),
        pl_fit: (1.45, 1.90),
        pl_plot: (1.40, 1.95),
        pl: &[
            PlPeak { label: "A- trion", center: 1.54, amp_fraction: 0.5, sigma: TRION_S, color: 0x0072B2 },
            PlPeak { label: "A exciton", center: 1.57, amp_fraction: 1.0, sigma: EXC_S, color: 0x009E73 },
            PlPeak { label: "B exciton", center: 1.78, amp_fraction: 0.05, sigma: EXC_S, color: 0xE69F00 },
        ],
        lines_ev: (1.95, 2.25),
        note: "typical monolayer values (estimated)",
    },
    Material {
        name: "WSe2 (1L)",
        raman_xlim: (200.0, 300.0),
        raman: [
            VoigtWindow { name: "E′/A1′", lo: 244.0, hi: 254.0, center: 250.0, sigma: (0.8, 0.2, 6.0), gamma: (1.0, 0.2, 6.0) },
            VoigtWindow { name: "2LA(M)", lo: 255.0, hi: 266.0, center: 260.0, sigma: WIDE_V, gamma: WIDE_G },
        ],
        la_line: None,
        stacked_xlim: (235.0, 275.0),
        pl_fit: (1.50, 1.80),
        pl_plot: (1.45, 1.85),
        pl: &[
            PlPeak { label: "A- trion", center: 1.62, amp_fraction: 0.5, sigma: TRION_S, color: 0x0072B2 },
            PlPeak { label: "A exciton", center: 1.65, amp_fraction: 1.0, sigma: EXC_S, color: 0x009E73 },
        ],
        lines_ev: (1.85, 2.25),
        note: "typical monolayer values (estimated); weak B exciton (~2.1 eV) left out",
    },
];

/// Okabe-Ito overlay colours (pipeline.py:91).
pub const OVERLAY_COLORS: [u32; 6] = [0x000000, 0x0072B2, 0xD55E00, 0x009E73, 0xCC79A7, 0xE69F00];
/// Iteration cap for these fits (estimated; lmfit's leastsq allows 2000·(n+1) evaluations).
pub const SPECTRO_MAX_ITER: usize = 1000;

// ── Sharp lines on the PL background (pipeline.py:1001-1017) ─────────────────
pub const LINES_EV_WINDOW: (f64, f64) = (2.03, 2.20);
pub const LINES_MEDIAN_CM1: f64 = 100.0;
pub const DEFAULT_LASER_NM: f64 = 532.0;

// ── Raman maps (la_maps.py) ───────────────────────────────────────────────────
pub const LA_WINDOW: (f64, f64) = (210.0, 230.0);
pub const SI_WINDOW: (f64, f64) = (510.0, 530.0);
pub const MAP_LEVELS: usize = 40;
pub const MAP_MAX_TICKS: usize = 7;

// ── small numeric helpers ─────────────────────────────────────────────────────

/// numpy.percentile with linear interpolation.
pub fn percentile(v: &[f64], q: f64) -> f64 {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if s.is_empty() {
        return f64::NAN;
    }
    s.sort_by(|a, b| a.total_cmp(b));
    let pos = q / 100.0 * (s.len() - 1) as f64;
    let (i, f) = (pos.floor() as usize, pos - pos.floor());
    if i + 1 < s.len() { s[i] + (s[i + 1] - s[i]) * f } else { s[i] }
}

pub fn trapezoid(pts: &[(f64, f64)]) -> f64 {
    pts.windows(2).map(|w| (w[1].0 - w[0].0) * (w[0].1 + w[1].1) / 2.0).sum()
}

pub fn window(pts: &[(f64, f64)], r: (f64, f64)) -> Vec<(f64, f64)> {
    pts.iter().copied().filter(|p| p.0 >= r.0 && p.0 <= r.1).collect()
}

pub fn sorted(mut pts: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    pts
}

/// Linear interpolation, 0 outside (numpy.interp with left/right = 0).
pub fn interp0(pts: &[(f64, f64)], x: f64) -> f64 {
    if pts.is_empty() || x < pts[0].0 || x > pts[pts.len() - 1].0 {
        return 0.0;
    }
    let k = pts.partition_point(|p| p.0 < x).clamp(1, pts.len() - 1);
    let (a, b) = (pts[k - 1], pts[k]);
    if b.0 == a.0 { a.1 } else { a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0) }
}

/// Photon energy (eV) from a Raman shift (cm⁻¹) and the laser line (pipeline.py:302).
pub fn shift_to_ev(shift: f64, laser_nm: f64) -> f64 {
    (1e7 / laser_nm - shift) / CM1_PER_EV
}

pub fn ev_to_shift(ev: f64, laser_nm: f64) -> f64 {
    1e7 / laser_nm - ev * CM1_PER_EV
}

/// Wavelength range (nm) taken as a PL wavelength axis when the file names no laser line.
pub const PL_NM_RANGE: (f64, f64) = (200.0, 2500.0);
/// hc in eV·nm.
pub const HC_EV_NM: f64 = 1239.841_98;

/// What the X axis of a PL spectrum is, decided from the column's units / long name
/// ("nm", "wavelength", "cm-1", "shift", "eV"), else from the values (pipeline.py:298 plus the nm case).
pub fn pl_axis(pts: &[(f64, f64)], laser_nm: Option<f64>, x_label: &str) -> Result<PlAxis, String> {
    let l = x_label.to_lowercase();
    let has = |w: &str| l.split(|c: char| !c.is_alphanumeric() && c != '-' && c != '⁻' && c != '¹').any(|t| t == w);
    if has("nm") || l.contains("wavelength") {
        return Ok(PlAxis::Nm);
    }
    if has("ev") || l.contains("energy") {
        return Ok(PlAxis::Ev);
    }
    let shift_named = has("cm-1") || has("cm⁻¹") || has("1/cm") || l.contains("shift") || l.contains("raman");
    let (xmin, xmax) = pts.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
    if xmax <= 50.0 && !shift_named {
        return Ok(PlAxis::Ev);
    }
    match laser_nm {
        Some(nm) => Ok(PlAxis::Shift(nm)),
        None if shift_named => Err("The X axis is a Raman shift (cm⁻¹) but the file names no laser line ('#Laser=').".into()),
        None if xmin >= PL_NM_RANGE.0 && xmax <= PL_NM_RANGE.1 => Ok(PlAxis::Nm),
        None => Err(format!(
            "The X axis ({} to {}) is neither eV nor a wavelength in {}–{} nm, and the file names no laser line ('#Laser=') \
             for a Raman shift. Set the X column's units to eV, nm or cm⁻¹.",
            xmin, xmax, PL_NM_RANGE.0, PL_NM_RANGE.1
        )),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlAxis {
    Ev,
    Nm,
    Shift(f64),
}

/// PL on an eV axis. A wavelength axis is converted with E = hc/λ and the intensity per nm is turned
/// into intensity per eV with the Jacobian |dλ/dE| = λ²/hc. A Raman shift uses the laser line.
pub fn pl_to_ev(pts: &[(f64, f64)], laser_nm: Option<f64>, x_label: &str) -> Result<Vec<(f64, f64)>, String> {
    Ok(match pl_axis(pts, laser_nm, x_label)? {
        PlAxis::Ev => sorted(pts.to_vec()),
        PlAxis::Nm => sorted(pts.iter().filter(|p| p.0 > 0.0).map(|&(x, y)| (HC_EV_NM / x, y * x * x / HC_EV_NM)).collect()),
        PlAxis::Shift(nm) => sorted(pts.iter().map(|&(x, y)| (shift_to_ev(x, nm), y)).collect()),
    })
}

/// Raman on a shift axis: x below 50 is a photon energy and is converted (ptcdi_series.py:42).
pub fn raman_to_shift(pts: &[(f64, f64)], laser_nm: Option<f64>) -> Vec<(f64, f64)> {
    let xmax = pts.iter().map(|p| p.0).fold(f64::MIN, f64::max);
    if xmax >= 50.0 {
        return sorted(pts.to_vec());
    }
    let nm = laser_nm.unwrap_or(DEFAULT_LASER_NM);
    sorted(pts.iter().map(|&(x, y)| (ev_to_shift(x, nm), y)).collect())
}

// ── line shapes (lmfit definitions) ───────────────────────────────────────────

#[derive(Clone, Copy, Debug)]
pub struct C(pub f64, pub f64);
impl C {
    fn add(self, o: C) -> C {
        C(self.0 + o.0, self.1 + o.1)
    }
    fn sub(self, o: C) -> C {
        C(self.0 - o.0, self.1 - o.1)
    }
    fn mul(self, o: C) -> C {
        C(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn div(self, o: C) -> C {
        let d = o.0 * o.0 + o.1 * o.1;
        C((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d)
    }
}

const WEIDEMAN_N: usize = 32;

/// Coefficients of Weideman's rational approximation (SIAM J. Numer. Anal. 31, 1497, 1994).
fn weideman() -> &'static [f64; WEIDEMAN_N] {
    static A: OnceLock<[f64; WEIDEMAN_N]> = OnceLock::new();
    A.get_or_init(|| {
        let n = WEIDEMAN_N;
        let m = 2 * n;
        let m2 = 2 * m;
        let l = (n as f64 / 2f64.sqrt()).sqrt();
        // f(k) for k = -M+1 .. M-1, plus a leading 0 → length 2M
        let mut f = vec![0.0; m2];
        for (idx, k) in (-(m as i64) + 1..m as i64).enumerate() {
            let theta = k as f64 * std::f64::consts::PI / m as f64;
            let t = l * (theta / 2.0).tan();
            f[idx + 1] = (-t * t).exp() * (l * l + t * t);
        }
        // fftshift, then the real part of the DFT divided by 2M
        let shifted: Vec<f64> = (0..m2).map(|i| f[(i + m) % m2]).collect();
        let mut a = [0.0; WEIDEMAN_N];
        for (j, slot) in a.iter_mut().enumerate() {
            // MATLAB: a = flipud(a(2:N+1)) → a[j] = Re(F[N - j])
            let k = n - j;
            let re: f64 = (0..m2)
                .map(|t| shifted[t] * (2.0 * std::f64::consts::PI * (k * t) as f64 / m2 as f64).cos())
                .sum();
            *slot = re / m2 as f64;
        }
        a
    })
}

/// Faddeeva function w(z) for Im z ≥ 0 (what scipy.special.wofz gives there).
pub fn faddeeva(z: C) -> C {
    let a = weideman();
    let l = (WEIDEMAN_N as f64 / 2f64.sqrt()).sqrt();
    let iz = C(-z.1, z.0);
    let lp = C(l, 0.0).add(iz);
    let lm = C(l, 0.0).sub(iz);
    let zz = lp.div(lm);
    let mut p = C(0.0, 0.0);
    for &c in a.iter() {
        p = p.mul(zz).add(C(c, 0.0));
    }
    let inv = C(1.0, 0.0).div(lm);
    let two_p = C(2.0 * p.0, 2.0 * p.1);
    two_p.mul(inv).mul(inv).add(C(1.0 / std::f64::consts::PI.sqrt(), 0.0).mul(inv))
}

/// lmfit voigt(x, amplitude, center, sigma, gamma).
pub fn voigt(x: f64, amp: f64, c: f64, sigma: f64, gamma: f64) -> f64 {
    let s2 = sigma * std::f64::consts::SQRT_2;
    let w = faddeeva(C((x - c) / s2, gamma / s2));
    amp * w.0 / (sigma * (2.0 * std::f64::consts::PI).sqrt())
}

/// lmfit VoigtModel fwhm expression.
pub fn voigt_fwhm(sigma: f64, gamma: f64) -> f64 {
    1.0692 * gamma + (0.8664 * gamma * gamma + 5.545083 * sigma * sigma).sqrt()
}

pub fn voigt_height(amp: f64, sigma: f64, gamma: f64) -> f64 {
    voigt(0.0, amp, 0.0, sigma, gamma)
}

/// lmfit lorentzian(x, amplitude, center, sigma): amplitude is the area, FWHM = 2σ.
pub fn lorentz(x: f64, amp: f64, c: f64, sigma: f64) -> f64 {
    amp / std::f64::consts::PI * sigma / ((x - c).powi(2) + sigma * sigma)
}

/// Standard error of g(p) from the fit covariance (first-order propagation, like lmfit's
/// derived parameters).
fn propagate(g: &dyn Fn(&[f64]) -> f64, b: &Bounded) -> f64 {
    let p = &b.values;
    let n = p.len();
    let grad: Vec<f64> = (0..n)
        .map(|i| {
            let h = (p[i].abs() * 1e-6).max(1e-12);
            let mut a = p.clone();
            let mut c = p.clone();
            a[i] += h;
            c[i] -= h;
            (g(&a) - g(&c)) / (2.0 * h)
        })
        .collect();
    let mut v = 0.0;
    for i in 0..n {
        for k in 0..n {
            v += grad[i] * b.covar[i][k] * grad[k];
        }
    }
    if v >= 0.0 { v.sqrt() } else { f64::NAN }
}

/// Sample points of a curve over [lo, hi].
pub fn sample(f: &dyn Fn(f64) -> f64, lo: f64, hi: f64, n: usize) -> Vec<(f64, f64)> {
    (0..n).map(|i| lo + (hi - lo) * i as f64 / (n - 1) as f64).map(|x| (x, f(x))).collect()
}

// ── Raman: two Voigt modes ────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct RamanPeak {
    pub name: &'static str,
    pub pos: f64,
    pub pos_err: f64,
    pub fwhm: f64,
    pub fwhm_err: f64,
    pub sigma: f64,
    pub gamma: f64,
    /// Peak height including the background (pipeline.py:562).
    pub height: f64,
}

#[derive(Clone, Debug)]
pub struct RamanFit {
    pub peaks: Vec<RamanPeak>,
    pub bg: f64,
    pub fit: Bounded,
    /// Total fit + background on a fine grid of the window (1000 points, pipeline.py:653).
    pub curve: Vec<(f64, f64)>,
    pub components: Vec<Vec<(f64, f64)>>,
    pub window: Vec<(f64, f64)>,
}

fn raman_model(p: &[f64], x: f64) -> f64 {
    p.chunks(4).map(|q| voigt(x, q[0], q[1], q[2], q[3])).sum()
}

/// E2g + A1g Voigt fit in the overlay window over a 10th-percentile background (pipeline.py:506).
pub fn raman_fit(spec: &[(f64, f64)], m: &Material) -> Result<RamanFit, String> {
    let win = window(&sorted(spec.to_vec()), m.raman_xlim);
    if win.len() < 10 {
        return Err(format!(
            "Too few points between {} and {} cm⁻¹ for the {} Raman fit",
            m.raman_xlim.0, m.raman_xlim.1, m.name
        ));
    }
    let ys: Vec<f64> = win.iter().map(|p| p.1).collect();
    let bg = percentile(&ys, RAMAN_BG_PERCENTILE);
    let corr: Vec<(f64, f64)> = win.iter().map(|&(x, y)| (x, y - bg)).collect();
    let ymax = corr.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    let mut params = vec![];
    for w in &m.raman {
        let cen = corr
            .iter()
            .filter(|p| p.0 >= w.lo && p.0 <= w.hi)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|p| p.0)
            .unwrap_or(w.center);
        params.push(Param::within(ymax * RAMAN_AMP_SEED, RAMAN_AMP_MIN.min(ymax.abs() * PL_AMP_MIN_REL), f64::INFINITY));
        params.push(Param::within(cen, w.lo, w.hi));
        params.push(Param::within(w.sigma.0, w.sigma.1, w.sigma.2));
        params.push(Param::within(w.gamma.0, w.gamma.1, w.gamma.2));
    }
    let b = fit::fit_bounded(&raman_model, &params, &corr, SPECTRO_MAX_ITER)?;
    let mut peaks = vec![];
    for (k, w) in m.raman.iter().enumerate() {
        let o = 4 * k;
        let q = &b.values[o..o + 4];
        let fw = |p: &[f64]| voigt_fwhm(p[o + 2], p[o + 3]);
        peaks.push(RamanPeak {
            name: w.name,
            pos: q[1],
            pos_err: b.errors[o + 1],
            fwhm: voigt_fwhm(q[2], q[3]),
            fwhm_err: propagate(&fw, &b),
            sigma: q[2],
            gamma: q[3],
            height: voigt_height(q[0], q[2], q[3]) + bg,
        });
    }
    let (lo, hi) = m.raman_xlim;
    let v = b.values.clone();
    let curve = sample(&|x| raman_model(&v, x) + bg, lo, hi, 1000);
    let components = (0..m.raman.len())
        .map(|k| {
            let q = v[4 * k..4 * k + 4].to_vec();
            sample(&|x| voigt(x, q[0], q[1], q[2], q[3]) + bg, lo, hi, 1000)
        })
        .collect();
    Ok(RamanFit { peaks, bg, fit: b, curve, components, window: win })
}

/// scipy.signal.find_peaks(y, prominence=…, distance=…) for plain local maxima.
pub fn find_peaks(y: &[f64], prominence: f64, distance: usize) -> Vec<usize> {
    let n = y.len();
    let mut cands: Vec<usize> = vec![];
    let mut i = 1;
    while i + 1 < n {
        if y[i] > y[i - 1] {
            // plateau: take its middle
            let mut j = i;
            while j + 1 < n && y[j + 1] == y[i] {
                j += 1;
            }
            if j + 1 < n && y[j + 1] < y[i] {
                cands.push((i + j) / 2);
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    // distance: keep the higher peaks first
    let mut order = cands.clone();
    order.sort_by(|&a, &b| y[b].total_cmp(&y[a]));
    let mut keep = vec![true; n];
    let mut kept: Vec<usize> = vec![];
    for &p in &order {
        if !keep[p] {
            continue;
        }
        kept.push(p);
        let (a, b) = (p.saturating_sub(distance - 1), (p + distance).min(n));
        for (k, slot) in keep.iter_mut().enumerate().take(b).skip(a) {
            if k != p {
                *slot = false;
            }
        }
    }
    let mut out: Vec<usize> = cands.into_iter().filter(|p| kept.contains(p)).collect();
    // prominence: height above the higher of the two lowest points before a higher peak
    out.retain(|&p| {
        let mut lmin = y[p];
        for k in (0..p).rev() {
            if y[k] > y[p] {
                break;
            }
            lmin = lmin.min(y[k]);
        }
        let mut rmin = y[p];
        for &v in &y[p + 1..] {
            if v > y[p] {
                break;
            }
            rmin = rmin.min(v);
        }
        y[p] - lmin.max(rmin) >= prominence
    });
    out
}

/// Raman with the 10th-percentile baseline of the fit window removed and the E2g/A1g maximum
/// set to 1 (pipeline.py:434); returns (normalised, peak, baseline).
pub fn raman_norm(spec: &[(f64, f64)], m: &Material) -> Option<(Vec<(f64, f64)>, f64, f64)> {
    let ys: Vec<f64> = window(spec, m.raman_xlim).iter().map(|p| p.1).collect();
    let base = percentile(&ys, RAMAN_BG_PERCENTILE);
    let peak = window(spec, (m.raman[0].lo.min(m.raman[1].lo), m.raman[0].hi.max(m.raman[1].hi))).iter().map(|p| p.1 - base).fold(f64::MIN, f64::max);
    (base.is_finite() && peak > 0.0).then(|| (spec.iter().map(|&(x, y)| (x, (y - base) / peak)).collect(), peak, base))
}

/// PL over the plot range, minimum subtracted and area-normalised (pipeline.py:424);
/// returns (normalised, area, offset).
pub fn pl_norm(spec: &[(f64, f64)], m: &Material) -> Option<(Vec<(f64, f64)>, f64, f64)> {
    let w = window(spec, m.pl_plot);
    let off = w.iter().map(|p| p.1).fold(f64::MAX, f64::min);
    let shifted: Vec<(f64, f64)> = w.iter().map(|&(x, y)| (x, y - off)).collect();
    let area = trapezoid(&shifted);
    (area > 0.0).then(|| (shifted.iter().map(|&(x, y)| (x, y / area)).collect(), area, off))
}

/// Largest value in the Si band (pipeline.py:1850).
pub fn si_band(spec: &[(f64, f64)]) -> Option<f64> {
    window(spec, SI_BAND).iter().map(|p| p.1).fold(None, |m, v| Some(m.map_or(v, |m: f64| m.max(v))))
}

// ── PL: trion, A and B Lorentzians ────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct PlPeakResult {
    pub label: &'static str,
    pub center: f64,
    pub center_err: f64,
    pub fwhm_mev: f64,
    pub fwhm_err_mev: f64,
    pub height: f64,
    pub height_err: f64,
    pub area: f64,
    pub area_err: f64,
    pub at_limit: Vec<&'static str>,
}

#[derive(Clone, Debug)]
pub struct PlFit {
    pub peaks: Vec<PlPeakResult>,
    pub ratio: f64,
    pub ratio_err: f64,
    pub corr: f64,
    pub bg: f64,
    pub fit: Bounded,
    pub attempts: usize,
    pub warning: Option<String>,
    pub template_scale: Option<f64>,
    pub curve: Vec<(f64, f64)>,
    /// (label, colour, curve + background) of each component.
    pub components: Vec<(String, u32, Vec<(f64, f64)>)>,
}

/// Small deterministic generator for the seed perturbations.
struct Rng(u64);
impl Rng {
    fn uniform(&mut self, a: f64, b: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        a + (b - a) * ((self.0 >> 11) as f64 / (1u64 << 53) as f64)
    }
}

/// Template prepared like ptcdi_series.py: flat offset below 1.8 eV removed, clipped at 0,
/// scaled to a maximum of 1.
pub fn prepare_template(t: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let t = sorted(t.to_vec());
    let low: Vec<f64> = t.iter().filter(|p| p.0 < TEMPLATE_OFFSET_BELOW).map(|p| p.1).collect();
    let off = if low.is_empty() { 0.0 } else { low.iter().sum::<f64>() / low.len() as f64 };
    let c: Vec<(f64, f64)> = t.iter().map(|&(x, y)| (x, (y - off).max(0.0))).collect();
    let m = c.iter().map(|p| p.1).fold(0.0, f64::max);
    c.into_iter().map(|(x, y)| (x, if m > 0.0 { y / m } else { 0.0 })).collect()
}

/// Trion/A/B deconvolution (pipeline.py:753): minimum of the fit window as background,
/// centres within ±tol of 1.84/1.89/2.02 eV, retries with ±15 % perturbed seeds until
/// R² ≥ 0.995 (best of 8 kept). With a template (ptcdi_series.py) a fourth, freely scaled
/// component is added.
pub fn pl_fit(spec_ev: &[(f64, f64)], tol: f64, template: Option<&[(f64, f64)]>, m: &Material) -> Result<PlFit, String> {
    let win = window(&sorted(spec_ev.to_vec()), m.pl_fit);
    if win.len() < 12 {
        return Err(format!("Too few points between {} and {} eV for the {} PL fit", m.pl_fit.0, m.pl_fit.1, m.name));
    }
    let np = 3 * m.pl.len();
    let bg = win.iter().map(|p| p.1).fold(f64::MAX, f64::min);
    let corr: Vec<(f64, f64)> = win.iter().map(|&(x, y)| (x, y - bg)).collect();
    let ymax = corr.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    // area floor relative to the data: an absolute 1.0 sits inside the range of low-count or normalised spectra
    let amp_min = PL_AMP_MIN.min(ymax.abs() * PL_AMP_MIN_REL);
    let tpl: Option<Vec<(f64, f64)>> = template.map(prepare_template);
    let tpl_ref = tpl.clone();
    let model = move |p: &[f64], x: f64| -> f64 {
        let mut s: f64 = p[..np].chunks(3).map(|q| lorentz(x, q[0], q[1], q[2])).sum();
        if let Some(t) = &tpl_ref {
            s += p[np] * interp0(t, x);
        }
        s
    };
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut best: Option<Bounded> = None;
    let mut attempts = 0;
    for attempt in 0..PL_MAX_RETRY {
        attempts = attempt + 1;
        let mut pert = |v: f64| if attempt == 0 { v } else { v * (1.0 + rng.uniform(-PL_PERTURB, PL_PERTURB)) };
        let mut params = vec![];
        for pk in m.pl {
            params.push(Param::within(pert(ymax * pk.amp_fraction).max(2.0 * amp_min), amp_min, f64::INFINITY));
            params.push(if tol > 0.0 {
                Param::within(pk.center, pk.center - tol, pk.center + tol)
            } else {
                Param::fixed(pk.center)
            });
            params.push(Param::within(pert(pk.sigma.0).clamp(pk.sigma.1, pk.sigma.2), pk.sigma.1, pk.sigma.2));
        }
        if tpl.is_some() {
            params.push(Param::within(TEMPLATE_SCALE_SEED * ymax, 0.0, f64::INFINITY));
        }
        if let Ok(b) = fit::fit_bounded(&model, &params, &corr, SPECTRO_MAX_ITER) {
            let r2 = b.r2;
            if best.as_ref().is_none_or(|bb| r2 > bb.r2) {
                best = Some(b);
            }
            if r2 >= PL_R2_TARGET {
                break;
            }
        }
    }
    let b = best.ok_or("The PL fit failed for every start")?;
    let warning = (b.r2 < PL_R2_TARGET).then(|| {
        format!("R² = {:.5} after {PL_MAX_RETRY} attempts (target {PL_R2_TARGET}) — check the fit", b.r2)
    });
    let mut peaks = vec![];
    for (k, pk) in m.pl.iter().enumerate() {
        let o = 3 * k;
        let (amp, c, s) = (b.values[o], b.values[o + 1], b.values[o + 2]);
        let h = |p: &[f64]| p[o] / (std::f64::consts::PI * p[o + 2]);
        let mut at_limit = vec![];
        if amp <= amp_min * (1.0 + AT_LIMIT_AREA) {
            at_limit.push("area");
        }
        if tol > 0.0 && (tol - (c - pk.center).abs()).abs() < AT_LIMIT_CENTER {
            at_limit.push("centre");
        }
        let fw = 2.0 * s;
        if (fw - 2.0 * pk.sigma.1).abs() < AT_LIMIT_FWHM || (fw - 2.0 * pk.sigma.2).abs() < AT_LIMIT_FWHM {
            at_limit.push("width");
        }
        peaks.push(PlPeakResult {
            label: pk.label,
            center: c,
            center_err: b.errors[o + 1],
            fwhm_mev: fw * 1000.0,
            fwhm_err_mev: 2.0 * b.errors[o + 2] * 1000.0,
            height: amp / (std::f64::consts::PI * s),
            height_err: propagate(&h, &b),
            area: amp,
            area_err: b.errors[o],
            at_limit,
        });
    }
    // trion/A area ratio with the trion–A covariance (pipeline.py:827-843)
    let (at, aa) = (b.values[0], b.values[3]);
    let (et, ea) = (b.errors[0], b.errors[3]);
    let cov = b.covar[0][3];
    let ratio = if aa > 0.0 { at / aa } else { f64::NAN };
    let rel_var = (et / at).powi(2) + (ea / aa).powi(2) - 2.0 * cov / (at * aa);
    let ratio_err = if aa > 0.0 && et.is_finite() && ea.is_finite() { ratio * rel_var.sqrt() } else { f64::NAN };
    let corr_ta = if et.is_finite() && ea.is_finite() && et * ea > 0.0 { cov / (et * ea) } else { f64::NAN };
    let (lo, hi) = (win[0].0, win[win.len() - 1].0);
    let v = b.values.clone();
    let m2 = model.clone();
    let curve = sample(&|x| m2(&v, x) + bg, lo, hi, 2000);
    let mut components: Vec<(String, u32, Vec<(f64, f64)>)> = m
        .pl
        .iter()
        .enumerate()
        .map(|(k, pk)| {
            let q = v[3 * k..3 * k + 3].to_vec();
            (pk.label.to_string(), pk.color, sample(&|x| lorentz(x, q[0], q[1], q[2]) + bg, lo, hi, 800))
        })
        .collect();
    if let Some(t) = &tpl {
        let s = v[np];
        components.push(("template".into(), 0x7F7F7F, sample(&|x| s * interp0(t, x) + bg, lo, hi, 800)));
    }
    Ok(PlFit {
        peaks,
        ratio,
        ratio_err,
        corr: corr_ta,
        bg,
        template_scale: tpl.as_ref().map(|_| v[np]),
        fit: b,
        attempts,
        warning,
        curve,
        components,
    })
}

// ── sharp lines on top of the PL (pipeline.py:1001) ───────────────────────────

/// scipy.ndimage.median_filter(y, size, mode="nearest").
pub fn median_filter(y: &[f64], size: usize) -> Vec<f64> {
    let n = y.len();
    let h = size / 2;
    (0..n)
        .map(|i| {
            let mut w: Vec<f64> = (0..size)
                .map(|k| {
                    let j = i as i64 + k as i64 - h as i64;
                    y[j.clamp(0, n as i64 - 1) as usize]
                })
                .collect();
            w.sort_by(|a, b| a.total_cmp(b));
            w[w.len() / 2]
        })
        .collect()
}

/// Lines above the broad PL: the 2.03–2.20 eV part on a Raman-shift axis minus a running median
/// about 100 cm⁻¹ wide.
pub fn sharp_lines(spec_ev: &[(f64, f64)], laser_nm: f64, m: &Material) -> Vec<(f64, f64)> {
    let w = window(&sorted(spec_ev.to_vec()), m.lines_ev);
    if w.len() < 5 {
        return vec![];
    }
    let shift: Vec<f64> = w.iter().map(|p| ev_to_shift(p.0, laser_nm)).collect();
    let mut steps: Vec<f64> = shift.windows(2).map(|s| (s[1] - s[0]).abs()).collect();
    steps.sort_by(|a, b| a.total_cmp(b));
    // median of the nonzero steps (repeated x values would otherwise give a huge window)
    steps.retain(|s| *s > 0.0);
    let Some(&med) = steps.get(steps.len() / 2) else { return vec![] };
    let npts = ((LINES_MEDIAN_CM1 / med).round().min(w.len() as f64) as usize).max(5) | 1;
    let y: Vec<f64> = w.iter().map(|p| p.1).collect();
    let base = median_filter(&y, npts);
    sorted(shift.into_iter().zip(y.iter().zip(base)).map(|(s, (y, b))| (s, y - b)).collect())
}

// ── Raman maps (la_maps.py) ───────────────────────────────────────────────────

pub struct RamanMap {
    pub shift: Vec<f64>,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub spectra: Vec<Vec<f64>>,
}

/// LabSpec map export: first row = Raman shifts (after two empty cells), then X, Y (µm) and
/// the spectrum of every point; '#' lines are skipped (la_maps.py load_map).
pub fn load_map(text: &str) -> Result<RamanMap, String> {
    let rows: Vec<Vec<&str>> =
        text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
    let first = rows.first().ok_or("The map file is empty")?;
    let shift: Vec<f64> = first.iter().skip(2).filter_map(|s| s.trim().parse().ok()).collect();
    if shift.len() < 2 {
        return Err("The first row should hold the Raman shifts (tab-separated, after two empty cells).".into());
    }
    let mut m = RamanMap { shift: shift.clone(), x: vec![], y: vec![], spectra: vec![] };
    for r in &rows[1..] {
        let v: Vec<f64> = r.iter().take(2 + shift.len()).filter_map(|s| s.trim().parse().ok()).collect();
        if v.len() == 2 + shift.len() {
            m.x.push(v[0]);
            m.y.push(v[1]);
            m.spectra.push(v[2..].to_vec());
        }
    }
    if m.x.is_empty() {
        return Err("No map points found (rows of X, Y and the spectrum)".into());
    }
    Ok(m)
}

impl RamanMap {
    pub fn window_sum(&self, w: (f64, f64)) -> Vec<f64> {
        let idx: Vec<usize> = (0..self.shift.len()).filter(|&i| self.shift[i] >= w.0 && self.shift[i] <= w.1).collect();
        self.spectra.iter().map(|s| idx.iter().map(|&i| s[i]).sum()).collect()
    }

    /// Mean spectra of the brightest `hot` share and the dimmest `cold` share of the points,
    /// ranked by `score` (la_maps.py spectra check: top 10 % vs bottom 50 % of the LA sums).
    pub fn split_means(&self, score: &[f64], hot: f64, cold: f64) -> (Vec<f64>, Vec<f64>) {
        let mut order: Vec<usize> = (0..score.len()).filter(|&i| score[i].is_finite()).collect();
        order.sort_by(|&a, &b| score[b].total_cmp(&score[a]));
        let n = order.len();
        let nh = ((n as f64 * hot).round() as usize).clamp(1.min(n), n);
        let nc = ((n as f64 * cold).round() as usize).clamp(1.min(n), n);
        let mean = |ids: &[usize]| -> Vec<f64> {
            let mut m = vec![0.0; self.shift.len()];
            for &i in ids {
                for (k, v) in self.spectra[i].iter().enumerate() {
                    m[k] += v;
                }
            }
            let c = ids.len().max(1) as f64;
            m.iter().map(|v| v / c).collect()
        };
        (mean(&order[..nh]), mean(&order[n - nc..]))
    }
}

/// Share of the points with the highest LA sum in the spectra check (la_maps.py: top 10 %).
pub const MAP_HOT_SHARE: f64 = 0.10;
/// Share of the points with the lowest LA sum in the spectra check (la_maps.py: bottom 50 %).
pub const MAP_COLD_SHARE: f64 = 0.50;

#[derive(Debug, Clone, PartialEq)]
pub struct LaStats {
    pub nx: usize,
    pub ny: usize,
    pub max: f64,
    pub written: f64,
    pub outside: f64,
}

/// LA/Si per map (la_maps.py write_stats): grid size, maximum, mean of the points above half
/// the maximum ("written") and mean of the lower half of the points ("outside").
/// Drafted by the local Qwen2.5-Coder model; reviewed (mean of the written points fixed).
pub fn la_stats(x: &[f64], y: &[f64], ratio: &[f64]) -> LaStats {
    let mut x_values = x.iter().map(|&v| (v * 1000.0).round() as i64).collect::<Vec<_>>();
    let mut y_values = y.iter().map(|&v| (v * 1000.0).round() as i64).collect::<Vec<_>>();

    x_values.sort_unstable();
    x_values.dedup();
    y_values.sort_unstable();
    y_values.dedup();

    let nx = x_values.len();
    let ny = y_values.len();

    let mut r: Vec<f64> = ratio.iter().filter(|&&v| v.is_finite()).cloned().collect();
    r.sort_by(|a, b| a.total_cmp(b));

    let max = if !r.is_empty() { *r.last().unwrap() } else { f64::NAN };

    let hot: Vec<f64> = r.iter().copied().filter(|&v| v > 0.5 * max).collect();
    let written = if hot.is_empty() { f64::NAN } else { hot.iter().sum::<f64>() / hot.len() as f64 };

    let outside = if !r.is_empty() && r.len() > 1 {
        let mid = r.len() / 2;
        let sum: f64 = r[..mid].iter().sum();
        sum / mid as f64
    } else {
        f64::NAN
    };

    LaStats { nx, ny, max, written, outside }
}

#[cfg(test)]
mod la_stats_tests {
    use super::*;

    #[test]
    fn test_la_stats() {
        let x = vec![0.0, 1.0, 0.0, 1.0];
        let y = vec![0.0, 0.0, 1.0, 1.0];
        let ratio = vec![0.1, 0.2, 0.3, 1.0];

        let result = la_stats(&x, &y, &ratio);

        assert_eq!(result.nx, 2);
        assert_eq!(result.ny, 2);
        assert_eq!(result.max, 1.0);
        assert_eq!(result.written, 1.0);
        assert!((result.outside - 0.15).abs() < 1e-6);
    }

    #[test]
    fn test_la_stats_with_nan_ratio() {
        let x = vec![0.0, 1.0, 0.0, 1.0];
        let y = vec![0.0, 0.0, 1.0, 1.0];
        let ratio = vec![0.1, f64::NAN, 0.3, 1.0, 0.8];

        let result = la_stats(&x, &y, &ratio);

        assert_eq!(result.max, 1.0);
        // reviewed: the NaN is skipped, 0.8 and 1.0 lie above half the maximum
        assert!((result.written - 0.9).abs() < 1e-9);
        assert!((result.outside - 0.2).abs() < 1e-9);
    }

    #[test]
    fn test_la_stats_with_empty_ratio() {
        let x = vec![0.0, 1.0, 0.0, 1.0];
        let y = vec![0.0, 0.0, 1.0, 1.0];
        let ratio: Vec<f64> = vec![];

        let result = la_stats(&x, &y, &ratio);

        assert_eq!(result.nx, 2);
        assert_eq!(result.ny, 2);
        assert!(result.max.is_nan());
        assert!(result.written.is_nan());
        assert!(result.outside.is_nan());
    }
}


/// Colour-bar ticks that double from one to the next, starting at a round number (1, 2 or 5·10ⁿ)
/// at or above lo; the first tick beyond hi is included (la_maps.py log_ticks).
pub fn log_ticks(lo: f64, hi: f64, max_ticks: usize) -> Vec<f64> {
    if !(lo > 0.0) || !(hi > lo) {
        return vec![lo.max(1e-12), hi.max(lo * 2.0)];
    }
    let e = 10f64.powf(lo.log10().floor());
    let start = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * e).find(|v| *v >= lo * (1.0 - 1e-9)).unwrap_or(10.0 * e);
    let mut factor = 2.0f64;
    loop {
        let n = ((hi / start).ln() / factor.ln() - 1e-9).ceil().max(0.0) as usize;
        if n + 1 <= max_ticks {
            return (0..=n).map(|k| start * factor.powi(k as i32)).collect();
        }
        factor *= 2.0;
    }
}

// ── material guess for the default choices ───────────────────────────────────

/// Index into MATERIALS of a material named in the text ("WSe2", "mos2", ...), the first that
/// appears.
pub fn material_from_name(text: &str) -> Option<usize> {
    let t = text.to_lowercase();
    MATERIALS
        .iter()
        .enumerate()
        .filter_map(|(i, m)| t.find(&m.name.split(' ').next().unwrap_or("").to_lowercase()).map(|p| (p, i)))
        .min()
        .map(|(_, i)| i)
}

/// Raman: the material whose fit windows hold the strongest line between 200 and 450 cm⁻¹
/// (background = 10th percentile, 3-point median against spikes), by majority over the spectra.
pub fn guess_raman_material(specs: &[Vec<(f64, f64)>]) -> Option<usize> {
    let mut votes = [0usize; MATERIALS.len()];
    for s in specs {
        let w = window(&sorted(s.clone()), (200.0, 450.0));
        if w.len() < 10 {
            continue;
        }
        let y = median_filter(&w.iter().map(|p| p.1).collect::<Vec<_>>(), 3);
        let Some(k) = (0..y.len()).max_by(|&a, &b| y[a].total_cmp(&y[b])) else { continue };
        let x = w[k].0;
        if let Some(i) = MATERIALS.iter().position(|m| m.raman.iter().any(|v| x >= v.lo && x <= v.hi)) {
            votes[i] += 1;
        }
    }
    let best = (0..votes.len()).max_by_key(|&i| (votes[i], usize::MAX - i))?;
    (votes[best] > 0).then_some(best)
}

/// PL (eV axis): the material whose neutral A exciton start value is nearest to the PL maximum
/// between 1.4 and 2.2 eV (a 15-point running median removes sharp lines such as the sapphire
/// Cr³⁺ line), within 0.1 eV, by majority. MoSe2 and WSe2 lie close; a Raman guess is better.
pub fn guess_pl_material(specs_ev: &[Vec<(f64, f64)>]) -> Option<usize> {
    let mut votes = [0usize; MATERIALS.len()];
    for s in specs_ev {
        let w = window(&sorted(s.clone()), (1.4, 2.2));
        if w.len() < 20 {
            continue;
        }
        let y = median_filter(&w.iter().map(|p| p.1).collect::<Vec<_>>(), 15);
        let Some(k) = (0..y.len()).max_by(|&a, &b| y[a].total_cmp(&y[b])) else { continue };
        let x = w[k].0;
        let near = MATERIALS
            .iter()
            .enumerate()
            .map(|(i, m)| (i, (m.pl.get(1).unwrap_or(&m.pl[0]).center - x).abs()))
            .filter(|p| p.1 <= 0.1)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = near {
            votes[i] += 1;
        }
    }
    let best = (0..votes.len()).max_by_key(|&i| (votes[i], usize::MAX - i))?;
    (votes[best] > 0).then_some(best)
}

/// True when a fitted position sits on the edge of its window (within 0.1 % of the width).
pub fn at_window_edge(pos: f64, lo: f64, hi: f64) -> bool {
    let tol = 1e-3 * (hi - lo);
    pos <= lo + tol || pos >= hi - tol
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faddeeva_matches_scipy() {
        // scipy.special.wofz values
        let w = faddeeva(C(0.0, 1.0));
        assert!((w.0 - 0.427_583_576_155_807).abs() < 1e-10, "{w:?}");
        let w = faddeeva(C(1.0, 1.0));
        assert!((w.0 - 0.304_744_205_256_913).abs() < 1e-10 && (w.1 - 0.208_218_938_202_832).abs() < 1e-10, "{w:?}");
        let w = faddeeva(C(3.0, 0.1));
        assert!((w.0 - 0.007_942_680_998_777).abs() < 1e-10 && (w.1 - 0.200_742_343_098_664).abs() < 1e-10, "{w:?}");
    }

    #[test]
    fn voigt_fwhm_is_consistent() {
        // numeric FWHM of the profile vs lmfit's formula (good to ~0.02 %)
        let (s, g) = (1.0, 1.5);
        let h = voigt_height(1.0, s, g);
        let mut x = 0.0;
        while voigt(x, 1.0, 0.0, s, g) > h / 2.0 {
            x += 1e-4;
        }
        assert!((2.0 * x - voigt_fwhm(s, g)).abs() / voigt_fwhm(s, g) < 2e-3);
    }

    #[test]
    fn raman_fit_recovers_modes() {
        let truth = [(800.0, 383.5, 1.0, 1.2), (1200.0, 403.2, 1.4, 1.8)];
        let spec: Vec<(f64, f64)> = (0..600)
            .map(|i| 300.0 + i as f64 * 0.5)
            .map(|x| (x, 20.0 + truth.iter().map(|t| voigt(x, t.0, t.1, t.2, t.3)).sum::<f64>()))
            .collect();
        let r = raman_fit(&spec, &MATERIALS[0]).unwrap();
        assert!((r.peaks[0].pos - 383.5).abs() < 0.05 && (r.peaks[1].pos - 403.2).abs() < 0.05, "{:?}", r.peaks);
        assert!(r.fit.r2 > 0.999);
    }

    #[test]
    /// Drafted by the local Qwen model, fixed and reviewed: the WS2/MoSe2/WSe2 presets recover
    /// synthetic modes and a 0.5 trion/A ratio.
    fn presets_fit_other_tmds() {
        let raman_cases = [(&MATERIALS[1], 354.0, 418.0), (&MATERIALS[2], 241.0, 287.0), (&MATERIALS[3], 250.0, 260.0)];
        for (m, p0, p1) in raman_cases {
            let (lo, hi) = (m.raman_xlim.0 - 50.0, m.raman_xlim.1 + 50.0);
            let spec: Vec<(f64, f64)> = (0..=((hi - lo) / 0.5) as usize)
                .map(|i| lo + i as f64 * 0.5)
                .map(|x| (x, 20.0 + voigt(x, 800.0, p0, 1.0, 1.2) + voigt(x, 1200.0, p1, 1.4, 1.8)))
                .collect();
            let r = raman_fit(&spec, m).unwrap();
            assert!((r.peaks[0].pos - p0).abs() < 0.1 && (r.peaks[1].pos - p1).abs() < 0.1, "{} {:?}", m.name, r.peaks);
            assert!(r.fit.r2 > 0.999, "{}", m.name);
        }
        let pl_cases = [(&MATERIALS[1], 1.98, 2.01), (&MATERIALS[3], 1.62, 1.65)];
        for (m, tr, a) in pl_cases {
            let (lo, hi) = m.pl_plot;
            let spec: Vec<(f64, f64)> = (0..=((hi - lo) / 0.0011) as usize)
                .map(|i| lo + i as f64 * 0.0011)
                .map(|x| (x, 100.0 + 1e4 * (lorentz(x, 0.03, tr, 0.03) + lorentz(x, 0.06, a, 0.022))))
                .collect();
            let r = pl_fit(&spec, PL_CENTER_TOL, None, m).unwrap();
            assert_eq!(r.peaks.len(), 2);
            // trion and A are only ~30 meV apart and the window minimum still holds both tails, so
            // the trion area comes out low (WS2 ≈ 0.39 instead of 0.5), as with pipeline.py's method
            assert!((r.ratio - 0.5).abs() < 0.15, "{} ratio {} {:?}", m.name, r.ratio, r.fit.values);
            assert!((r.peaks[0].center - tr).abs() < 0.005 && (r.peaks[1].center - a).abs() < 0.005, "{} {:?}", m.name, r.fit.values);
            assert!(r.fit.r2 > PL_R2_TARGET, "{} R² {}", m.name, r.fit.r2);
        }
    }
    #[test]
    fn pl_fit_recovers_ratio() {
        // trion area 0.03, A area 0.06 → ratio 0.5
        let spec: Vec<(f64, f64)> = (0..500)
            .map(|i| 1.65 + i as f64 * 0.0011)
            .map(|x| (x, 100.0 + 1e4 * (lorentz(x, 0.03, 1.845, 0.03) + lorentz(x, 0.06, 1.885, 0.022) + lorentz(x, 0.004, 2.02, 0.02))))
            .collect();
        let r = pl_fit(&spec, PL_CENTER_TOL, None, &MATERIALS[0]).unwrap();
        // the window minimum still holds Lorentzian tails, so areas come out a bit low (as in pipeline.py)
        assert!((r.ratio - 0.5).abs() < 0.08, "ratio {} {:?}", r.ratio, r.fit.values);
        assert!(r.fit.r2 > 0.999);
    }

    #[test]
    fn peaks_and_ticks() {
        let y = [0.0, 1.0, 0.0, 0.0, 30.0, 0.0, 0.0, 0.0, 20.0, 10.0, 0.0];
        assert_eq!(find_peaks(&y, 15.0, 1), vec![4, 8]);
        assert_eq!(log_ticks(0.03, 0.5, 7), vec![0.05, 0.1, 0.2, 0.4, 0.8]);
    }
}

// Drafted by the local Qwen2.5-Coder model (LM Studio), reviewed and corrected
// (its window test expected interpolation; window only keeps points in range).
#[cfg(test)]
mod helper_tests {
    use super::*;

    #[test]
    fn test_percentile() {
        assert!((percentile(&[1.0, 2.0, 3.0, 4.0], 50.0) - 2.5).abs() < 1e-9);
        assert!((percentile(&[5.0], 10.0) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn test_trapezoid() {
        assert!((trapezoid(&[(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)]) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn test_window() {
        let pts = vec![(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)];
        assert_eq!(window(&pts, (0.5, 1.5)), vec![(1.0, 1.0)]);
    }

    #[test]
    fn test_sorted() {
        let pts = vec![(2.0, 3.0), (1.0, 2.0), (3.0, 4.0)];
        assert_eq!(sorted(pts), vec![(1.0, 2.0), (2.0, 3.0), (3.0, 4.0)]);
    }

    #[test]
    fn test_interp0() {
        let pts = vec![(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)];
        assert!((interp0(&pts, 0.5) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn test_ev_to_shift_and_shift_to_ev() {
        let ev = shift_to_ev(400.0, 532.0);
        assert!((ev_to_shift(ev, 532.0) - 400.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod guess_tests {
    use super::*;

    fn lor(x0: f64, w: f64, a: f64, xs: impl Iterator<Item = f64>) -> Vec<(f64, f64)> {
        xs.map(|x| (x, 10.0 + a / (1.0 + ((x - x0) / w).powi(2)))).collect()
    }

    #[test]
    fn names_and_lines() {
        assert_eq!(material_from_name("250310C WSe2 R 5mm").map(|i| MATERIALS[i].name), Some("WSe2 (1L)"));
        assert_eq!(material_from_name("sample 7"), None);
        let ws = lor(250.0, 3.0, 1000.0, (0..1000).map(|i| 150.0 + i as f64 * 0.4));
        assert_eq!(guess_raman_material(&[ws]).map(|i| MATERIALS[i].name), Some("WSe2 (1L)"));
        let mo = lor(404.0, 3.0, 1000.0, (0..1000).map(|i| 150.0 + i as f64 * 0.4));
        assert_eq!(guess_raman_material(&[mo]).map(|i| MATERIALS[i].name), Some("MoS2 (1L)"));
        let pl = lor(1.88, 0.03, 500.0, (0..800).map(|i| 1.3 + i as f64 * 0.001));
        assert_eq!(guess_pl_material(&[pl]).map(|i| MATERIALS[i].name), Some("MoS2 (1L)"));
        assert!(at_window_edge(379.0, 379.0, 392.0) && !at_window_edge(384.0, 379.0, 392.0));
    }

    #[test]
    fn pl_axis_units_and_values() {
        let nm: Vec<(f64, f64)> = (0..400).map(|i| (550.0 + i as f64 * 0.5, 1.0)).collect();
        assert_eq!(pl_axis(&nm, None, "").unwrap(), PlAxis::Nm);
        assert_eq!(pl_axis(&nm, Some(532.0), "").unwrap(), PlAxis::Shift(532.0));
        assert_eq!(pl_axis(&nm, Some(532.0), "nm Wavelength").unwrap(), PlAxis::Nm);
        assert!(pl_axis(&nm, None, "cm-1").is_err());
        let ev = pl_to_ev(&nm, None, "").unwrap();
        // 620 nm -> 1.99977 eV, flat 1/nm -> λ²/hc per eV
        let p = ev.iter().min_by(|a, b| (a.0 - HC_EV_NM / 620.0).abs().total_cmp(&(b.0 - HC_EV_NM / 620.0).abs())).unwrap();
        assert!((p.1 - 620.0 * 620.0 / HC_EV_NM).abs() < 1e-9);
        let far: Vec<(f64, f64)> = (0..10).map(|i| (3000.0 + i as f64, 1.0)).collect();
        assert!(pl_axis(&far, None, "").is_err());
    }

    #[test]
    fn low_count_pl_is_not_pinned() {
        let m = MATERIALS.iter().find(|m| m.name.starts_with("WS2")).unwrap();
        let l = |x: f64, c: f64, g: f64, h: f64| h / (1.0 + ((x - c) / g).powi(2));
        let spec: Vec<(f64, f64)> =
            (0..500).map(|i| 1.85 + i as f64 * 0.0006).map(|x| (x, l(x, 1.99, 0.015, 0.02) + l(x, 2.015, 0.014, 0.05))).collect();
        let f = pl_fit(&spec, PL_CENTER_TOL, None, m).unwrap();
        assert!(f.peaks.iter().all(|p| !p.at_limit.contains(&"area")), "{:?}", f.peaks.iter().map(|p| p.area).collect::<Vec<_>>());
        let truth = (0.02 * 0.015) / (0.05 * 0.014);
        assert!((f.ratio - truth).abs() < 0.05 * truth, "ratio {} vs {truth}", f.ratio);
    }
}
