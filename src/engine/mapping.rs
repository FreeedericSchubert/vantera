//! Spectral mapping. Every map point is fitted with the same pipeline (one fit per
//! point, in parallel); this module turns the fits into parameter maps, derived maps (ratios and
//! differences between peaks the user picks), quality masks, rectangular regions of interest,
//! summary statistics and histograms. UI-independent; no material constants are used.

use super::pipeline::RunOutput;
use super::stats::{mean_sd, percentile};

/// One mapped quantity: a value per map point (NaN where the fit failed).
#[derive(Clone, Debug)]
pub struct Quantity {
    pub name: String,
    pub values: Vec<f64>,
}

/// Peak parameters the maps can show.
pub const PEAK_PARAMS: [&str; 4] = ["Centre", "FWHM", "Height", "Area"];

/// Per point: the four peak parameters of every peak, then R², reduced χ² and converged (1/0).
/// `run` must be a per-point (not global) run, one fit per map point in order.
pub fn quantities(run: &RunOutput, n_points: usize) -> Vec<Quantity> {
    let labels: Vec<String> = run
        .fits
        .iter()
        .find_map(|f| f.as_ref().ok())
        .map(|f| f.peaks.iter().filter(|p| p.spectrum == 0).map(|p| p.label.clone()).collect())
        .unwrap_or_default();
    let mut out: Vec<Quantity> = vec![];
    for (j, l) in labels.iter().enumerate() {
        for (k, what) in PEAK_PARAMS.iter().enumerate() {
            let values = (0..n_points)
                .map(|i| {
                    run.fits.get(i).and_then(|f| f.as_ref().ok()).and_then(|f| f.peaks.iter().find(|p| p.spectrum == 0 && p.peak == j)).map_or(f64::NAN, |p| match k {
                        0 => p.centre.value,
                        1 => p.fwhm.value,
                        2 => p.height.value,
                        _ => p.area.value,
                    })
                })
                .collect();
            out.push(Quantity { name: format!("{what} {l}"), values });
        }
    }
    let per = |g: &dyn Fn(&super::fitting::FitOutcome) -> f64| -> Vec<f64> {
        (0..n_points).map(|i| run.fits.get(i).and_then(|f| f.as_ref().ok()).map_or(f64::NAN, g)).collect()
    };
    out.push(Quantity { name: "R²".into(), values: per(&|f| f.r2) });
    out.push(Quantity { name: "Reduced χ²".into(), values: per(&|f| f.redchi) });
    out.push(Quantity { name: "Converged".into(), values: per(&|f| if f.converged { 1.0 } else { 0.0 }) });
    out
}

/// A map computed from two peaks (indices into the peak list, 0-based).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DerivedKind {
    /// Area of peak a / area of peak b.
    AreaRatio,
    /// Height of peak a / height of peak b.
    HeightRatio,
    /// Centre of peak a − centre of peak b (e.g. a peak separation).
    CentreDifference,
}

impl DerivedKind {
    pub const ALL: [DerivedKind; 3] = [DerivedKind::AreaRatio, DerivedKind::HeightRatio, DerivedKind::CentreDifference];
    pub fn name(self) -> &'static str {
        match self {
            DerivedKind::AreaRatio => "Area ratio",
            DerivedKind::HeightRatio => "Height ratio",
            DerivedKind::CentreDifference => "Centre difference",
        }
    }
}

/// Derived map from the quantity list of [`quantities`]; peak labels are taken from it.
pub fn derived(q: &[Quantity], kind: DerivedKind, a: usize, b: usize) -> Result<Quantity, String> {
    let n_peaks = q.iter().filter(|x| x.name.starts_with("Centre ")).count();
    if a >= n_peaks || b >= n_peaks || a == b {
        return Err(format!("pick two different peaks out of {n_peaks}"));
    }
    let k = match kind {
        DerivedKind::AreaRatio => 3,
        DerivedKind::HeightRatio => 2,
        DerivedKind::CentreDifference => 0,
    };
    let (qa, qb) = (&q[a * 4 + k], &q[b * 4 + k]);
    let label = |s: &str| s.split_once(' ').map_or(s.to_string(), |p| p.1.to_string());
    let values = qa
        .values
        .iter()
        .zip(&qb.values)
        .map(|(&x, &y)| match kind {
            DerivedKind::CentreDifference => x - y,
            _ if y != 0.0 => x / y,
            _ => f64::NAN,
        })
        .collect();
    let op = if kind == DerivedKind::CentreDifference { "−" } else { "/" };
    Ok(Quantity { name: format!("{} {}{op}{}", kind.name(), label(&qa.name), label(&qb.name)), values })
}

/// Which points count: a failed fit never counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mask {
    /// Keep points with R² at or above this.
    pub min_r2: Option<f64>,
    /// Keep only converged fits.
    pub converged_only: bool,
    /// Keep points whose quantity (index into the list) lies in lo…hi.
    pub range: Option<(usize, f64, f64)>,
}

impl Mask {
    pub fn apply(&self, q: &[Quantity]) -> Vec<bool> {
        let find = |name: &str| q.iter().find(|x| x.name == name);
        let n = q.first().map_or(0, |x| x.values.len());
        let r2 = find("R²");
        let conv = find("Converged");
        (0..n)
            .map(|i| {
                let fitted = r2.is_some_and(|r| r.values[i].is_finite());
                fitted
                    && self.min_r2.is_none_or(|m| r2.is_some_and(|r| r.values[i] >= m))
                    && (!self.converged_only || conv.is_some_and(|c| c.values[i] == 1.0))
                    && self.range.is_none_or(|(k, lo, hi)| q.get(k).is_some_and(|x| x.values[i] >= lo && x.values[i] <= hi))
            })
            .collect()
    }
}

/// Rectangular region of interest in map coordinates (either corner order).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
}

impl Rect {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x0.min(self.x1) && x <= self.x0.max(self.x1) && y >= self.y0.min(self.y1) && y <= self.y0.max(self.y1)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub n: usize,
    pub mean: f64,
    pub sd: f64,
    pub median: f64,
    pub min: f64,
    pub max: f64,
}

/// Statistics of the finite values where `keep` is true.
pub fn summary(values: &[f64], keep: &[bool]) -> Summary {
    let v: Vec<f64> = values.iter().zip(keep).filter(|(x, k)| **k && x.is_finite()).map(|(x, _)| *x).collect();
    let (mean, sd) = mean_sd(&v);
    Summary {
        n: v.len(),
        mean,
        sd,
        median: percentile(&v, 0.5),
        min: v.iter().copied().fold(f64::NAN, f64::min),
        max: v.iter().copied().fold(f64::NAN, f64::max),
    }
}

/// Histogram of the kept finite values: (bin centre, count), equal-width bins. `bins` None picks
/// the Freedman–Diaconis width 2·IQR·n^(−1/3) (Freedman & Diaconis 1981), at most 200 bins.
pub fn histogram(values: &[f64], keep: &[bool], bins: Option<usize>) -> Vec<(f64, usize)> {
    let v: Vec<f64> = values.iter().zip(keep).filter(|(x, k)| **k && x.is_finite()).map(|(x, _)| *x).collect();
    if v.is_empty() {
        return vec![];
    }
    let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !(hi > lo) {
        return vec![(lo, v.len())];
    }
    let nb = bins.unwrap_or_else(|| {
        let iqr = percentile(&v, 0.75) - percentile(&v, 0.25);
        let w = 2.0 * iqr * (v.len() as f64).powf(-1.0 / 3.0);
        if w > 0.0 { ((hi - lo) / w).ceil() as usize } else { (v.len() as f64).sqrt().ceil() as usize }
    });
    let nb = nb.clamp(1, 200);
    let w = (hi - lo) / nb as f64;
    let mut c = vec![0usize; nb];
    for x in &v {
        c[(((x - lo) / w) as usize).min(nb - 1)] += 1;
    }
    c.into_iter().enumerate().map(|(i, n)| (lo + (i as f64 + 0.5) * w, n)).collect()
}

/// Mean of the spectra (for peak detection on a map): spectra must share one axis.
pub fn mean_spectrum(spectra: &[Vec<f64>]) -> Vec<f64> {
    let n = spectra.first().map_or(0, |s| s.len());
    let mut m = vec![0.0; n];
    let mut c = vec![0usize; n];
    for s in spectra {
        for (k, v) in s.iter().enumerate().take(n) {
            if v.is_finite() {
                m[k] += v;
                c[k] += 1;
            }
        }
    }
    m.iter().zip(&c).map(|(s, &k)| if k > 0 { s / k as f64 } else { f64::NAN }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::baseline::Baseline;
    use crate::engine::fitting::{Ctl, FitOptions, ModelSpec, PeakSpec};
    use crate::engine::peaks::PeakShape;
    use crate::engine::pipeline::{Settings, run};
    use crate::engine::preprocess::{Preprocess, Rng};

    /// 6 × 5 map: the first peak moves 0.2 per column, the second stays; one dead (flat) point.
    fn synthetic() -> (Vec<f64>, Vec<f64>, Vec<(String, Vec<f64>, Vec<f64>)>) {
        let mut rng = Rng::new(3);
        let axis: Vec<f64> = (0..400).map(|i| 360.0 + i as f64 * 0.15).collect();
        let (mut xs, mut ys, mut raw) = (vec![], vec![], vec![]);
        for r in 0..5 {
            for c in 0..6 {
                let (x, y) = (c as f64 * 0.5, r as f64 * 0.5);
                let c1 = 383.0 + 0.2 * c as f64;
                let sp: Vec<f64> = axis
                    .iter()
                    .map(|&v| {
                        if r == 4 && c == 5 {
                            10.0 + rng.normal()
                        } else {
                            10.0 + PeakShape::Lorentzian.eval(&[3000.0, c1, 3.0], v) + PeakShape::Lorentzian.eval(&[4000.0, 405.0, 4.0], v) + 2.0 * rng.normal()
                        }
                    })
                    .collect();
                xs.push(x);
                ys.push(y);
                raw.push((format!("{x},{y}"), axis.clone(), sp));
            }
        }
        (xs, ys, raw)
    }

    #[test]
    fn map_fit_recovers_gradient_and_masks_dead_point() {
        let (xs, ys, raw) = synthetic();
        let s = Settings {
            preprocess: Preprocess::default(),
            baseline: Baseline::Polynomial { order: 0, regions: vec![(360.0, 365.0), (414.0, 420.0)] },
            model: ModelSpec {
                peaks: vec![PeakSpec::guess(PeakShape::Lorentzian, "E", 384.0, 600.0, 3.5), PeakSpec::guess(PeakShape::Lorentzian, "A", 405.0, 600.0, 4.0)],
                offset: None,
            },
            options: FitOptions::default(),
            global: false,
        };
        let out = run(&raw, &s, &Ctl::default()).unwrap();
        let q = quantities(&out, xs.len());
        assert_eq!(q.len(), 2 * 4 + 3);
        assert_eq!(q[0].name, "Centre E");
        for c in 0..5 {
            let v = q[0].values[c];
            assert!((v - (383.0 + 0.2 * c as f64)).abs() < 0.05, "column {c}: {v}");
        }
        let mask = Mask { min_r2: Some(0.9), ..Default::default() }.apply(&q);
        assert!(!mask[29], "the flat point must be masked (R² {})", q[8].values[29]);
        assert_eq!(mask.iter().filter(|k| **k).count(), 29);
        let d = derived(&q, DerivedKind::CentreDifference, 1, 0).unwrap();
        assert!((d.values[0] - 22.0).abs() < 0.05 && (d.values[4] - 21.2).abs() < 0.05);
        let roi = Rect { x0: 0.0, x1: 0.6, y0: 0.0, y1: 2.0 };
        let keep: Vec<bool> = (0..xs.len()).map(|i| mask[i] && roi.contains(xs[i], ys[i])).collect();
        let st = summary(&q[0].values, &keep);
        assert_eq!(st.n, 10);
        assert!((st.mean - 383.1).abs() < 0.05);
    }

    #[test]
    fn histogram_and_summary() {
        let v: Vec<f64> = (0..100).map(|i| i as f64).collect();
        let keep = vec![true; 100];
        let h = histogram(&v, &keep, Some(10));
        assert_eq!(h.len(), 10);
        assert!(h.iter().all(|b| b.1 == 10));
        assert!((h[0].0 - 4.95).abs() < 1e-9);
        let fd = histogram(&v, &keep, None);
        // IQR 49.5, n 100 → width 21.33 → 5 bins
        assert_eq!(fd.len(), 5);
        assert_eq!(fd.iter().map(|b| b.1).sum::<usize>(), 100);
        let s = summary(&[1.0, 2.0, f64::NAN, 4.0], &[true, true, true, false]);
        assert_eq!((s.n, s.mean, s.median, s.min, s.max), (2, 1.5, 1.5, 1.0, 2.0));
        assert_eq!(mean_spectrum(&[vec![1.0, 2.0], vec![3.0, f64::NAN]]), vec![2.0, 2.0]);
    }
}
