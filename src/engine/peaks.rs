//! Peak line shapes of the Advanced Spectral Fitting Engine.
//!
//! Every shape uses the same first three parameters so they can be shared or linked across peaks
//! and spectra: `p[0]` = integrated area (or, for Fano, the height scale), `p[1]` = centre,
//! `p[2]` = FWHM (Voigt: Gaussian FWHM). Extra parameters follow. Height and area are always
//! reported separately (see `PeakShape::height` / `PeakShape::area`); units follow the data
//! (x in cm⁻¹, eV or nm; area in counts·x-unit).

use serde::{Deserialize, Serialize};
use std::f64::consts::{LN_2, PI};

/// FWHM = 2√(2 ln 2) σ for a Gaussian.
pub const GAUSS_FWHM_PER_SIGMA: f64 = 2.354_820_045_030_949_3;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PeakShape {
    Gaussian,
    Lorentzian,
    /// Convolution of a Gaussian and a Lorentzian (Faddeeva function); p[2] = Gaussian FWHM,
    /// p[3] = Lorentzian FWHM.
    Voigt,
    /// η·Lorentzian + (1−η)·Gaussian of the same FWHM; p[3] = η (0…1).
    PseudoVoigt,
    /// Gaussian with different half-widths left and right of the centre; p[3] = asymmetry a
    /// (−0.9…0.9): σ_left = σ(1+a), σ_right = σ(1−a), FWHM = 2√(2ln2)·σ.
    AsymGaussian,
    /// Fano resonance H·(1 + a·ε)²/(1 + ε²), ε = 2(x−c)/Γ, with a = 1/q so that a = 0 is a
    /// Lorentzian and no division by q is needed (stable as q → ∞). p[0] = H, p[2] = Γ, p[3] = a.
    Fano,
}

impl PeakShape {
    pub const ALL: [PeakShape; 6] =
        [PeakShape::Gaussian, PeakShape::Lorentzian, PeakShape::Voigt, PeakShape::PseudoVoigt, PeakShape::AsymGaussian, PeakShape::Fano];

    pub fn name(self) -> &'static str {
        match self {
            PeakShape::Gaussian => "Gaussian",
            PeakShape::Lorentzian => "Lorentzian",
            PeakShape::Voigt => "Voigt",
            PeakShape::PseudoVoigt => "Pseudo-Voigt",
            PeakShape::AsymGaussian => "Asymmetric Gaussian",
            PeakShape::Fano => "Fano",
        }
    }

    /// Parameter names, in order.
    pub fn params(self) -> &'static [&'static str] {
        match self {
            PeakShape::Gaussian | PeakShape::Lorentzian => &["area", "centre", "fwhm"],
            PeakShape::Voigt => &["area", "centre", "fwhm_g", "fwhm_l"],
            PeakShape::PseudoVoigt => &["area", "centre", "fwhm", "eta"],
            PeakShape::AsymGaussian => &["area", "centre", "fwhm", "asym"],
            PeakShape::Fano => &["height", "centre", "gamma", "inv_q"],
        }
    }

    pub fn n_params(self) -> usize {
        self.params().len()
    }

    /// Default lower/upper bounds of the extra parameters (index 3).
    pub fn extra_bounds(self) -> (f64, f64) {
        match self {
            PeakShape::Voigt => (0.0, f64::INFINITY),
            PeakShape::PseudoVoigt => (0.0, 1.0),
            PeakShape::AsymGaussian => (-0.9, 0.9),
            PeakShape::Fano => (-10.0, 10.0),
            _ => (0.0, 0.0),
        }
    }

    /// Starting value of the extra parameter from the FWHM guess.
    pub fn extra_guess(self, fwhm: f64) -> f64 {
        match self {
            PeakShape::Voigt => 0.5 * fwhm,
            PeakShape::PseudoVoigt => 0.5,
            _ => 0.0,
        }
    }

    pub fn eval(self, p: &[f64], x: f64) -> f64 {
        let (a, c, w) = (p[0], p[1], p[2].abs().max(1e-300));
        match self {
            PeakShape::Gaussian => a * gauss_norm(x - c, w),
            PeakShape::Lorentzian => a * lorentz_norm(x - c, w),
            PeakShape::Voigt => {
                let sigma = w / GAUSS_FWHM_PER_SIGMA;
                let gamma = p[3].abs() / 2.0;
                crate::spectro::voigt(x, a, c, sigma, gamma)
            }
            PeakShape::PseudoVoigt => {
                let eta = p[3].clamp(0.0, 1.0);
                a * (eta * lorentz_norm(x - c, w) + (1.0 - eta) * gauss_norm(x - c, w))
            }
            PeakShape::AsymGaussian => {
                let sigma = w / GAUSS_FWHM_PER_SIGMA;
                let asym = p[3].clamp(-0.99, 0.99);
                let (sl, sr) = (sigma * (1.0 + asym), sigma * (1.0 - asym));
                let h = a / ((PI / 2.0).sqrt() * (sl + sr));
                let s = if x < c { sl } else { sr };
                h * (-(x - c).powi(2) / (2.0 * s * s)).exp()
            }
            PeakShape::Fano => {
                let e = 2.0 * (x - c) / w;
                a * (1.0 + p[3] * e).powi(2) / (1.0 + e * e)
            }
        }
    }

    /// Full width at half maximum. Voigt: Olivero–Longbothum approximation (0.02 % accuracy).
    /// Fano: the nominal Γ (the line is asymmetric, so this is not the measured width).
    pub fn fwhm(self, p: &[f64]) -> f64 {
        match self {
            PeakShape::Voigt => {
                let (fg, fl) = (p[2].abs(), p[3].abs());
                0.5346 * fl + (0.2166 * fl * fl + fg * fg).sqrt()
            }
            _ => p[2].abs(),
        }
    }

    /// Maximum of the line (counts).
    pub fn height(self, p: &[f64]) -> f64 {
        match self {
            PeakShape::Fano => p[0] * (1.0 + p[3] * p[3]),
            PeakShape::AsymGaussian => self.eval(p, p[1]),
            _ => self.eval(p, p[1]),
        }
    }

    /// Integrated area (counts·x-unit). Fano lines with a ≠ 0 do not have a finite area (NaN).
    pub fn area(self, p: &[f64]) -> f64 {
        match self {
            PeakShape::Fano => {
                if p[3] == 0.0 {
                    p[0] * PI * p[2].abs() / 2.0
                } else {
                    f64::NAN
                }
            }
            _ => p[0],
        }
    }

    /// Area parameter for a given height and FWHM (used for starting values).
    pub fn area_from_height(self, h: f64, fwhm: f64) -> f64 {
        match self {
            PeakShape::Gaussian | PeakShape::AsymGaussian => h * fwhm * (PI / (4.0 * LN_2)).sqrt(),
            PeakShape::Lorentzian => h * PI * fwhm / 2.0,
            PeakShape::Voigt | PeakShape::PseudoVoigt => h * fwhm * 0.5 * ((PI / (4.0 * LN_2)).sqrt() + PI / 2.0),
            PeakShape::Fano => h,
        }
    }
}

/// Unit-area Gaussian with the given FWHM.
pub fn gauss_norm(dx: f64, fwhm: f64) -> f64 {
    let s = fwhm / GAUSS_FWHM_PER_SIGMA;
    (-dx * dx / (2.0 * s * s)).exp() / (s * (2.0 * PI).sqrt())
}

/// Unit-area Lorentzian with the given FWHM.
pub fn lorentz_norm(dx: f64, fwhm: f64) -> f64 {
    let g = fwhm / 2.0;
    g / (PI * (dx * dx + g * g))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn integrate(s: PeakShape, p: &[f64]) -> f64 {
        let (lo, hi, n) = (p[1] - 4000.0, p[1] + 4000.0, 800_000);
        let h = (hi - lo) / n as f64;
        (0..n).map(|i| s.eval(p, lo + (i as f64 + 0.5) * h)).sum::<f64>() * h
    }

    #[test]
    fn area_parameter_is_the_integral() {
        // Lorentzian tails beyond ±4000 hold 2·(w/2)/(π·4000) of the area
        for (s, p, tol) in [
            (PeakShape::Gaussian, vec![50.0, 400.0, 6.0], 1e-6),
            (PeakShape::AsymGaussian, vec![50.0, 400.0, 6.0, 0.4], 1e-6),
            (PeakShape::Lorentzian, vec![50.0, 400.0, 6.0], 2e-3),
            (PeakShape::PseudoVoigt, vec![50.0, 400.0, 6.0, 0.3], 2e-3),
            (PeakShape::Voigt, vec![50.0, 400.0, 4.0, 3.0], 2e-3),
        ] {
            let got = integrate(s, &p);
            assert!((got / 50.0 - 1.0).abs() < tol, "{s:?}: {got}");
            assert_eq!(s.area(&p), 50.0);
        }
    }

    #[test]
    fn fwhm_is_width_at_half_height() {
        for (s, p) in [
            (PeakShape::Gaussian, vec![10.0, 0.0, 5.0]),
            (PeakShape::Lorentzian, vec![10.0, 0.0, 5.0]),
            (PeakShape::PseudoVoigt, vec![10.0, 0.0, 5.0, 0.7]),
            (PeakShape::AsymGaussian, vec![10.0, 0.0, 5.0, -0.3]),
            (PeakShape::Voigt, vec![10.0, 0.0, 3.0, 2.0]),
        ] {
            let h = s.height(&p);
            // scan for the half-height crossings
            let xs: Vec<f64> = (-200_000..=200_000).map(|i| i as f64 * 1e-4).collect();
            let above: Vec<f64> = xs.iter().copied().filter(|&x| s.eval(&p, x) >= h / 2.0).collect();
            let w = above.last().unwrap() - above.first().unwrap();
            let tol = if s == PeakShape::Voigt { 2e-3 * w } else { 1e-3 };
            assert!((w - s.fwhm(&p)).abs() < tol, "{s:?}: {w} vs {}", s.fwhm(&p));
        }
    }

    #[test]
    fn fano_reduces_to_lorentzian_and_has_its_maximum_at_eps_a() {
        let l = PeakShape::Lorentzian;
        let f = PeakShape::Fano;
        let pl = [PI * 2.0, 10.0, 4.0]; // area π·H·Γ/2 with H = 1, Γ = 4
        let pf = [1.0, 10.0, 4.0, 0.0];
        for x in [0.0, 8.0, 10.0, 13.0] {
            assert!((f.eval(&pf, x) - l.eval(&pl, x) / l.eval(&pl, 10.0)).abs() < 1e-12);
        }
        assert!((f.area(&pf) - 2.0 * PI).abs() < 1e-12);
        let pa = [1.0, 10.0, 4.0, 0.5];
        // maximum at ε = a → x = c + aΓ/2 = 11, value H(1+a²)
        assert!((f.eval(&pa, 11.0) - 1.25).abs() < 1e-12);
        assert!((f.height(&pa) - 1.25).abs() < 1e-12);
        assert!(f.area(&pa).is_nan());
    }
}
