//! One reproducible analysis run: preprocessing → baseline → fit, for one or many spectra.
//! Raw, processed, baseline and corrected data are all kept; the settings serialise to JSON so a
//! run can be repeated exactly (same seed → same bootstrap).

use super::baseline::Baseline;
use super::fitting::{Ctl, FitOptions, FitOutcome, ModelSpec, SpectrumData, Weighting, fit_batch, fit_global};
use super::preprocess::{Normalize, Preprocess};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub preprocess: Preprocess,
    pub baseline: Baseline,
    pub model: ModelSpec,
    pub options: FitOptions,
    /// One fit over all spectra (shared parameters common) instead of one fit per spectrum.
    pub global: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Prepared {
    pub name: String,
    pub x: Vec<f64>,
    /// After preprocessing, before baseline subtraction.
    pub y: Vec<f64>,
    pub baseline: Vec<f64>,
    pub corrected: Vec<f64>,
    pub spikes: usize,
    pub log: Vec<String>,
}

pub struct RunOutput {
    pub prepared: Vec<Prepared>,
    /// Global: one entry. Per spectrum: one entry per spectrum, in order.
    pub fits: Vec<Result<FitOutcome, String>>,
    pub warnings: Vec<String>,
    pub settings_json: String,
    pub engine_version: &'static str,
}

pub const ENGINE_VERSION: &str = concat!("Vantera fitting engine ", env!("CARGO_PKG_VERSION"));

pub fn prepare(name: &str, x: &[f64], y: &[f64], s: &Settings) -> Result<Prepared, String> {
    let p = s.preprocess.apply(x, y).map_err(|e| format!("{name}: {e}"))?;
    if p.x.len() < 3 {
        return Err(format!("{name}: fewer than 3 points left after preprocessing"));
    }
    let b = s.baseline.compute(&p.x, &p.y).map_err(|e| format!("{name}: {e}"))?;
    let corrected = p.y.iter().zip(&b).map(|(a, c)| a - c).collect();
    Ok(Prepared { name: name.into(), corrected, baseline: b, spikes: p.spikes.len(), log: p.log, x: p.x, y: p.y })
}

/// Run the whole analysis. `raw` = (name, x, y) per spectrum. Progress counts spectra (per-spectrum
/// mode) or 1 (global mode); cancel through `ctl`.
pub fn run(raw: &[(String, Vec<f64>, Vec<f64>)], s: &Settings, ctl: &Ctl) -> Result<RunOutput, String> {
    let mut warnings = vec![];
    if s.options.weighting == Weighting::Poisson && s.preprocess.normalize != Normalize::None {
        warnings.push("Poisson weights assume raw counts; the data are normalised, so the weights are not counting statistics".into());
    }
    let mut prepared = vec![];
    for (n, x, y) in raw {
        prepared.push(prepare(n, x, y, s)?);
        if ctl.cancelled() {
            return Err("cancelled".into());
        }
    }
    let data: Vec<SpectrumData> = prepared
        .iter()
        .map(|p| SpectrumData {
            name: p.name.clone(),
            x: p.x.clone(),
            y: p.corrected.clone(),
            // counts before baseline subtraction for Poisson weights
            sigma: (s.options.weighting == Weighting::Poisson).then(|| p.y.clone()),
        })
        .collect();
    let fits = if s.global || data.len() == 1 {
        ctl.total.store(1, Ordering::Relaxed);
        let r = fit_global(&s.model, &data, &s.options, Some(ctl));
        ctl.step();
        vec![r]
    } else {
        ctl.total.store(data.len(), Ordering::Relaxed);
        fit_batch(&s.model, &data, &s.options, ctl)
    };
    if ctl.cancelled() {
        return Err("cancelled".into());
    }
    Ok(RunOutput {
        prepared,
        fits,
        warnings,
        settings_json: serde_json::to_string_pretty(s).unwrap_or_default(),
        engine_version: ENGINE_VERSION,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::fitting::PeakSpec;
    use crate::engine::peaks::PeakShape;
    use crate::engine::preprocess::Rng;

    #[test]
    fn pipeline_with_spike_missing_values_and_sloped_background() {
        let mut rng = Rng::new(7);
        let x: Vec<f64> = (0..1200).map(|i| 300.0 + i as f64 * 0.2).collect();
        let mut y: Vec<f64> = x
            .iter()
            .map(|&v| 200.0 + 0.3 * (v - 300.0) + PeakShape::Lorentzian.eval(&[4000.0, 385.0, 3.0], v) + PeakShape::Lorentzian.eval(&[6000.0, 405.0, 4.0], v) + 3.0 * rng.normal())
            .collect();
        y[100] += 5000.0; // cosmic ray
        y[700] = f64::NAN; // missing point
        let s = Settings {
            preprocess: Preprocess { crop: Some((330.0, 480.0)), spikes: Some((6.0, 3)), ..Default::default() },
            baseline: Baseline::Polynomial { order: 1, regions: vec![(330.0, 350.0), (450.0, 480.0)] },
            model: ModelSpec {
                peaks: vec![PeakSpec::guess(PeakShape::Lorentzian, "E", 384.0, 800.0, 4.0), PeakSpec::guess(PeakShape::Lorentzian, "A", 406.0, 900.0, 5.0)],
                offset: None,
            },
            options: FitOptions::default(),
            global: false,
        };
        let raw = vec![("t".to_string(), x, y)];
        let out = run(&raw, &s, &Ctl::default()).unwrap();
        let f = out.fits[0].as_ref().unwrap();
        assert!((f.peaks[0].centre.value - 385.0).abs() < 0.05 && (f.peaks[1].centre.value - 405.0).abs() < 0.05, "{:?}", f.peaks);
        assert!((f.peaks[1].area.value / 6000.0 - 1.0).abs() < 0.03);
        assert!(out.prepared[0].log.iter().any(|l| l.contains("missing") || l.contains("non-finite")) || out.prepared[0].x.len() < 751);
        let back: Settings = serde_json::from_str(&out.settings_json).unwrap();
        assert_eq!(back, s);
    }
}
