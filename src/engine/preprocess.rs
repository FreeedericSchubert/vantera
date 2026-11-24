//! Spectrum preprocessing. Each step returns new data and a log line; raw data are never changed.
//!
//! Cosmic-ray removal follows Whitaker & Hayes, Chemom. Intell. Lab. Syst. 179 (2018) 82
//! (modified z-score of the first differences). Savitzky–Golay: Savitzky & Golay, Anal. Chem. 36
//! (1964) 1627, coefficients by least squares.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Normalize {
    None,
    /// Divide by the maximum.
    Max,
    /// Divide by the trapezoid area.
    Area,
    /// Scale to 0…1.
    MinMax,
    /// Divide by the value at a reference x (nearest point).
    AtX,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preprocess {
    /// Keep only x inside this range (either order); None keeps all.
    pub crop: Option<(f64, f64)>,
    /// Remove cosmic-ray spikes: modified z-score threshold (Whitaker–Hayes suggest ≈ 3.5…6)
    /// and the half-width (points) of the neighbourhood used for replacement.
    pub spikes: Option<(f64, usize)>,
    /// Savitzky–Golay smoothing (odd window, polynomial order).
    pub smooth: Option<(usize, usize)>,
    pub normalize: Normalize,
    /// Reference x for Normalize::AtX.
    pub norm_x: f64,
    /// x-axis calibration: shift so that `measured` lands on `reference` (both entered by the
    /// user, e.g. a reference line they measured; no value is assumed).
    pub calibrate: Option<(f64, f64)>,
    /// Resample onto a uniform grid of this step (linear interpolation).
    pub resample: Option<f64>,
}

impl Default for Preprocess {
    fn default() -> Self {
        Preprocess { crop: None, spikes: None, smooth: None, normalize: Normalize::None, norm_x: 0.0, calibrate: None, resample: None }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Processed {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    /// Indices (into the processed arrays) that were replaced as spikes.
    pub spikes: Vec<usize>,
    pub dropped_missing: usize,
    pub log: Vec<String>,
}

impl Preprocess {
    pub fn apply(&self, x: &[f64], y: &[f64]) -> Result<Processed, String> {
        let mut out = Processed::default();
        // missing values (NaN / ±∞) are dropped, and counted
        let mut pts: Vec<(f64, f64)> = x.iter().zip(y).filter(|(a, b)| a.is_finite() && b.is_finite()).map(|(&a, &b)| (a, b)).collect();
        out.dropped_missing = x.len().min(y.len()) - pts.len();
        if out.dropped_missing > 0 {
            out.log.push(format!("dropped {} missing / non-finite points", out.dropped_missing));
        }
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((m, r)) = self.calibrate {
            let d = r - m;
            for p in &mut pts {
                p.0 += d;
            }
            out.log.push(format!("x calibration: shifted by {d:+.6} (measured {m} → reference {r})"));
        }
        let span = (pts.first().map_or(f64::NAN, |p| p.0), pts.last().map_or(f64::NAN, |p| p.0));
        if let Some((a, b)) = self.crop {
            let (lo, hi) = (a.min(b), a.max(b));
            pts.retain(|p| p.0 >= lo && p.0 <= hi);
            out.log.push(format!("cropped to {lo} … {hi} ({} points)", pts.len()));
            if pts.len() < 3 {
                return Err(format!("only {} usable points after cropping to {lo} … {hi}; the spectrum covers {} … {}", pts.len(), span.0, span.1));
            }
        }
        if pts.len() < 3 {
            return Err(format!("only {} usable points after cropping", pts.len()));
        }
        let (mut xs, mut ys): (Vec<f64>, Vec<f64>) = pts.into_iter().unzip();
        if let Some((thr, half)) = self.spikes {
            let (ny, idx) = remove_spikes(&ys, thr, half);
            out.log.push(format!("cosmic-ray removal (z > {thr}, ±{half} points): {} points replaced", idx.len()));
            ys = ny;
            out.spikes = idx;
        }
        if let Some((w, o)) = self.smooth {
            ys = savgol(&ys, w, o).ok_or(format!("Savitzky–Golay: window {w} / order {o} not valid (odd window > order)"))?;
            out.log.push(format!("Savitzky–Golay smoothing: window {w}, order {o}"));
        }
        if let Some(step) = self.resample {
            let span = xs.last().zip(xs.first()).map_or(0.0, |(b, a)| (b - a).abs());
            if !(step > 0.0) || span / step > 1e7 {
                return Err("resampling step must be positive and give at most 10 million points".into());
            }
            let (nx, ny) = resample(&xs, &ys, step);
            out.log.push(format!("resampled to step {step} ({} → {} points)", xs.len(), nx.len()));
            xs = nx;
            ys = ny;
            out.spikes.clear();
        }
        let scale = match self.normalize {
            Normalize::None => None,
            Normalize::Max => Some((0.0, ys.iter().copied().fold(f64::MIN, f64::max))),
            Normalize::Area => Some((0.0, trapz(&xs, &ys).abs())),
            Normalize::MinMax => {
                let lo = ys.iter().copied().fold(f64::MAX, f64::min);
                Some((lo, ys.iter().copied().fold(f64::MIN, f64::max) - lo))
            }
            Normalize::AtX => {
                let i = (0..xs.len()).min_by(|&i, &j| (xs[i] - self.norm_x).abs().total_cmp(&(xs[j] - self.norm_x).abs())).unwrap();
                Some((0.0, ys[i]))
            }
        };
        if let Some((off, s)) = scale {
            if s == 0.0 || !s.is_finite() {
                return Err("normalisation: the reference value is zero".into());
            }
            for v in &mut ys {
                *v = (*v - off) / s;
            }
            out.log.push(format!("normalised ({:?}): (y − {off}) / {s}", self.normalize));
        }
        out.x = xs;
        out.y = ys;
        Ok(out)
    }
}

pub fn trapz(x: &[f64], y: &[f64]) -> f64 {
    x.windows(2).zip(y.windows(2)).map(|(a, b)| (a[1] - a[0]) * (b[0] + b[1]) / 2.0).sum()
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n == 0 {
        return 0.0;
    }
    if n % 2 == 1 { v[n / 2] } else { 0.5 * (v[n / 2 - 1] + v[n / 2]) }
}

/// Whitaker–Hayes spike removal. Returns the cleaned data and the replaced indices.
pub fn remove_spikes(y: &[f64], threshold: f64, half: usize) -> (Vec<f64>, Vec<usize>) {
    let n = y.len();
    if n < 3 {
        return (y.to_vec(), vec![]);
    }
    let d: Vec<f64> = y.windows(2).map(|w| w[1] - w[0]).collect();
    let med = median(&mut d.clone());
    let mut dev: Vec<f64> = d.iter().map(|v| (v - med).abs()).collect();
    let mad = median(&mut dev);
    if mad == 0.0 {
        return (y.to_vec(), vec![]);
    }
    let mut spike = vec![false; n];
    for (i, &di) in d.iter().enumerate() {
        if (0.6745 * (di - med) / mad).abs() > threshold {
            // a difference spans points i and i+1; mark the one further from its neighbours' level
            spike[i + 1] = true;
            spike[i] |= i > 0 && (0.6745 * (d[i - 1] - med) / mad).abs() > threshold;
        }
    }
    let mut out = y.to_vec();
    let mut idx = vec![];
    let h = half.max(1);
    for i in 0..n {
        if !spike[i] {
            continue;
        }
        let lo = i.saturating_sub(h);
        let hi = (i + h).min(n - 1);
        let good: Vec<f64> = (lo..=hi).filter(|&j| !spike[j]).map(|j| y[j]).collect();
        if !good.is_empty() {
            out[i] = good.iter().sum::<f64>() / good.len() as f64;
            idx.push(i);
        }
    }
    (out, idx)
}

/// Linear interpolation onto a uniform grid from the first x with the given step.
pub fn resample(x: &[f64], y: &[f64], step: f64) -> (Vec<f64>, Vec<f64>) {
    let pts: Vec<(f64, f64)> = x.iter().copied().zip(y.iter().copied()).collect();
    let n = ((x[x.len() - 1] - x[0]) / step).floor() as usize + 1;
    let nx: Vec<f64> = (0..n).map(|i| x[0] + i as f64 * step).collect();
    let ny = nx.iter().map(|&v| crate::engine::baseline::linear_interp(&pts, v)).collect();
    (nx, ny)
}

/// Savitzky–Golay smoothing coefficients for an odd window and polynomial order < window.
pub fn savgol_coeffs(window: usize, order: usize) -> Option<Vec<f64>> {
    if window < 3 || window % 2 == 0 || order >= window {
        return None;
    }
    let m = (window / 2) as i64;
    // (AᵀA) c = e0, coefficients h_k = Σ_j c_j k^j
    let p = order + 1;
    let mut ata = vec![vec![0.0; p]; p];
    for k in -m..=m {
        for i in 0..p {
            for j in 0..p {
                ata[i][j] += (k as f64).powi((i + j) as i32);
            }
        }
    }
    let mut e0 = vec![0.0; p];
    e0[0] = 1.0;
    let c = crate::fit::solve(ata, e0)?;
    Some((-m..=m).map(|k| (0..p).map(|j| c[j] * (k as f64).powi(j as i32)).sum()).collect())
}

/// Savitzky–Golay smoothing. Edges use a polynomial fit to the first/last window
/// (evaluated at each edge point), so the length is kept.
pub fn savgol(y: &[f64], window: usize, order: usize) -> Option<Vec<f64>> {
    let h = savgol_coeffs(window, order)?;
    let n = y.len();
    if n < window {
        return None;
    }
    let m = window / 2;
    let mut out = y.to_vec();
    for i in m..n - m {
        out[i] = (0..window).map(|k| h[k] * y[i + k - m]).sum();
    }
    let xs: Vec<f64> = (0..window).map(|k| k as f64).collect();
    let left = crate::fit::polyfit(&xs, &y[..window], order)?;
    let right = crate::fit::polyfit(&xs, &y[n - window..], order)?;
    let ev = |c: &[f64], x: f64| c.iter().rev().fold(0.0, |a, &k| a * x + k);
    for i in 0..m {
        out[i] = ev(&left, i as f64);
        out[n - m + i] = ev(&right, (window - m + i) as f64);
    }
    Some(out)
}

/// Seeded pseudo-random numbers (xorshift64*) for reproducible synthetic data and bootstraps.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.uniform() * n as f64) as usize % n.max(1)
    }
    /// Standard normal (Box–Muller).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn normal(&mut self) -> f64 {
        let u1 = self.uniform().max(1e-300);
        let u2 = self.uniform();
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn savgol_5_2_matches_the_published_table() {
        let h = savgol_coeffs(5, 2).unwrap();
        for (a, b) in h.iter().zip([-3.0, 12.0, 17.0, 12.0, -3.0]) {
            assert!((a - b / 35.0).abs() < 1e-12);
        }
        assert!(savgol_coeffs(4, 2).is_none() && savgol_coeffs(5, 5).is_none());
    }

    #[test]
    fn savgol_keeps_a_quadratic_and_reduces_noise() {
        let y: Vec<f64> = (0..50).map(|i| 2.0 + 0.3 * i as f64 - 0.01 * (i * i) as f64).collect();
        let s = savgol(&y, 7, 2).unwrap();
        for (a, b) in y.iter().zip(&s) {
            assert!((a - b).abs() < 1e-9);
        }
        let mut r = Rng::new(7);
        let noisy: Vec<f64> = (0..500).map(|_| r.normal()).collect();
        let sm = savgol(&noisy, 11, 2).unwrap();
        let var = |v: &[f64]| v.iter().map(|a| a * a).sum::<f64>() / v.len() as f64;
        assert!(var(&sm) < 0.5 * var(&noisy));
    }

    #[test]
    fn spikes_are_found_and_replaced() {
        let mut r = Rng::new(3);
        let mut y: Vec<f64> = (0..300).map(|i| 100.0 + 50.0 * (-(i as f64 - 150.0).powi(2) / 200.0).exp() + r.normal()).collect();
        y[40] += 500.0;
        y[220] += 800.0;
        let (c, idx) = remove_spikes(&y, 6.0, 3);
        assert!(idx.contains(&40) && idx.contains(&220), "{idx:?}");
        assert!((c[40] - 100.0).abs() < 5.0 && (c[220] - 100.0).abs() < 5.0);
        // the real peak (smooth, 50 counts over ~20 points) is kept
        assert!(!idx.iter().any(|&i| (140..160).contains(&i)), "{idx:?}");
    }

    #[test]
    fn pipeline_drops_missing_crops_and_normalises() {
        let x: Vec<f64> = (0..100).map(|i| i as f64).collect();
        let mut y: Vec<f64> = x.iter().map(|v| 10.0 + v).collect();
        y[5] = f64::NAN;
        let p = Preprocess { crop: Some((80.0, 10.0)), normalize: Normalize::Max, calibrate: Some((50.0, 52.0)), ..Default::default() };
        let o = p.apply(&x, &y).unwrap();
        assert_eq!(o.dropped_missing, 1);
        assert_eq!(o.x.first().copied(), Some(10.0));
        assert_eq!(o.x.last().copied(), Some(80.0));
        assert!((o.y.iter().copied().fold(f64::MIN, f64::max) - 1.0).abs() < 1e-12);
        let (_, ry) = resample(&[0.0, 1.0, 2.0], &[0.0, 2.0, 4.0], 0.5);
        assert_eq!(ry, vec![0.0, 1.0, 2.0, 3.0, 4.0]);
    }
}
