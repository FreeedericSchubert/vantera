//! Multi-peak, multi-spectrum (global) least-squares fitting with bounds, fixed, shared and linked
//! parameters, weights, full statistics, warnings and residual bootstrap.
//!
//! Algorithm: Levenberg–Marquardt on the weighted residual vector r = w·(y − f) with Marquardt's
//! diagonal scaling, a forward-difference Jacobian (step 1e-7 of the parameter's scale) and bounds
//! enforced by projection after each step. The covariance is (JᵀJ)⁻¹, scaled by the reduced χ²
//! when `scale_covariance` is on (the usual choice when the noise level is not known absolutely).
//! AIC/BIC use the χ² form n·ln(χ²/n) + 2k and n·ln(χ²/n) + k·ln n.

use super::peaks::PeakShape;
use super::preprocess::Rng;
use super::stats::{mean_sd, percentile, t_quantile};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// How a parameter is treated.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Tie {
    /// Fitted, one value per spectrum, inside [lo, hi].
    Free,
    /// Held at its start value.
    Fixed,
    /// Fitted, one value common to every spectrum of a global fit.
    Shared,
    /// value = factor · (parameter `param` of peak `peak`, same spectrum) + offset.
    Link { peak: usize, param: usize, factor: f64, offset: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParamSpec {
    #[serde(with = "ext_f64")]
    pub value: f64,
    #[serde(with = "ext_f64")]
    pub lo: f64,
    #[serde(with = "ext_f64")]
    pub hi: f64,
    pub tie: Tie,
}

/// JSON has no ±∞: unbounded limits are written as the strings "inf" / "-inf".
mod ext_f64 {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
        if v.is_finite() {
            s.serialize_f64(*v)
        } else if v.is_nan() {
            s.serialize_str("nan")
        } else {
            s.serialize_str(if *v > 0.0 { "inf" } else { "-inf" })
        }
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum F {
        N(f64),
        S(String),
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        match F::deserialize(d)? {
            F::N(v) => Ok(v),
            F::S(t) => match t.as_str() {
                "inf" => Ok(f64::INFINITY),
                "-inf" => Ok(f64::NEG_INFINITY),
                "nan" => Ok(f64::NAN),
                _ => Err(serde::de::Error::custom(format!("not a number: {t}"))),
            },
        }
    }
}

impl ParamSpec {
    pub fn free(value: f64, lo: f64, hi: f64) -> Self {
        ParamSpec { value, lo, hi, tie: Tie::Free }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PeakSpec {
    pub label: String,
    pub shape: PeakShape,
    pub params: Vec<ParamSpec>,
}

impl PeakSpec {
    /// A peak with starting values from a centre, height and FWHM guess and default bounds:
    /// area ≥ 0, centre within ±1.5 FWHM, FWHM between 1/10 and 5 times the guess.
    pub fn guess(shape: PeakShape, label: &str, centre: f64, height: f64, fwhm: f64) -> Self {
        let fwhm = fwhm.abs().max(1e-12);
        let mut params = vec![
            ParamSpec::free(shape.area_from_height(height.max(0.0), fwhm), 0.0, f64::INFINITY),
            ParamSpec::free(centre, centre - 1.5 * fwhm, centre + 1.5 * fwhm),
            ParamSpec::free(fwhm, fwhm / 10.0, fwhm * 5.0),
        ];
        if shape == PeakShape::Voigt {
            params[2].value = fwhm * 0.6;
            params[2].lo = 0.0;
        }
        if shape.n_params() > 3 {
            let (lo, hi) = shape.extra_bounds();
            let v = shape.extra_guess(fwhm);
            params.push(ParamSpec::free(v, lo, if shape == PeakShape::Voigt { fwhm * 5.0 } else { hi }));
        }
        PeakSpec { label: label.to_string(), shape, params }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelSpec {
    pub peaks: Vec<PeakSpec>,
    /// Constant added to every peak (residual background after baseline correction).
    pub offset: Option<ParamSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Weighting {
    /// Every point counts the same.
    Uniform,
    /// Counting noise: σ² = max(y, 1) from the counts before baseline subtraction.
    Poisson,
    /// σ given per point with the data.
    Sigma,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FitOptions {
    pub weighting: Weighting,
    pub max_iterations: usize,
    pub scale_covariance: bool,
    /// Confidence level of the intervals (e.g. 0.95).
    pub ci_level: f64,
    /// Residual-bootstrap resamples (0 = off).
    pub bootstrap: usize,
    pub seed: u64,
}

impl Default for FitOptions {
    fn default() -> Self {
        FitOptions { weighting: Weighting::Uniform, max_iterations: 200, scale_covariance: true, ci_level: 0.95, bootstrap: 0, seed: 1 }
    }
}

/// One spectrum to fit (already preprocessed and baseline-corrected).
#[derive(Clone, Debug, Default)]
pub struct SpectrumData {
    pub name: String,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    /// Per-point σ (Weighting::Sigma) or the counts used for Poisson weights.
    pub sigma: Option<Vec<f64>>,
}

/// Progress and cancel flags shared with the UI thread.
#[derive(Default)]
pub struct Ctl {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
}

impl Ctl {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub fn step(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct VarResult {
    pub name: String,
    /// None for a shared parameter.
    pub spectrum: Option<usize>,
    pub value: f64,
    pub se: f64,
    pub ci: (f64, f64),
    pub at_bound: bool,
    pub boot_sd: Option<f64>,
    pub boot_ci: Option<(f64, f64)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Derived {
    pub value: f64,
    pub se: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PeakResult {
    pub spectrum: usize,
    pub peak: usize,
    pub label: String,
    pub shape: PeakShape,
    pub params: Vec<f64>,
    pub params_se: Vec<f64>,
    pub centre: Derived,
    pub height: Derived,
    pub area: Derived,
    pub fwhm: Derived,
}

#[derive(Clone, Debug, Serialize)]
pub struct SpectrumFit {
    pub name: String,
    pub n: usize,
    pub rss: f64,
    pub r2: f64,
    pub rmse: f64,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub fit: Vec<f64>,
    pub components: Vec<Vec<f64>>,
    pub offset: f64,
    pub residual: Vec<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FitOutcome {
    pub vars: Vec<VarResult>,
    pub peaks: Vec<PeakResult>,
    pub spectra: Vec<SpectrumFit>,
    pub n: usize,
    pub k: usize,
    pub dof: i64,
    pub chi2: f64,
    pub redchi: f64,
    pub r2: f64,
    pub adj_r2: f64,
    pub rmse: f64,
    pub aic: f64,
    pub bic: f64,
    pub covariance: Vec<Vec<f64>>,
    pub correlation: Vec<Vec<f64>>,
    pub iterations: usize,
    pub converged: bool,
    pub message: String,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
enum Src {
    Var(usize),
    Const(f64),
    Link(usize, f64, f64),
}

#[derive(Clone, Debug)]
struct Var {
    name: String,
    spectrum: Option<usize>,
    lo: f64,
    hi: f64,
    typ: f64,
    start: f64,
}

/// A prepared fitting problem.
#[derive(Clone)]
struct Problem {
    model: ModelSpec,
    offs: Vec<usize>,
    nslots: usize,
    map: Vec<Vec<Src>>,
    vars: Vec<Var>,
    /// For each spectrum, the variables its residuals depend on.
    rel: Vec<Vec<usize>>,
    data: Vec<(Vec<f64>, Vec<f64>, Vec<f64>)>,
}

impl Problem {
    fn new(model: &ModelSpec, spectra: &[SpectrumData], weighting: Weighting) -> Result<Problem, String> {
        if spectra.is_empty() {
            return Err("no spectra to fit".into());
        }
        if model.peaks.is_empty() && model.offset.is_none() {
            return Err("the model has no peaks".into());
        }
        let mut offs = vec![];
        let mut nslots = 0;
        for (i, p) in model.peaks.iter().enumerate() {
            if p.params.len() != p.shape.n_params() {
                return Err(format!("peak {} ({}) needs {} parameters", i + 1, p.shape.name(), p.shape.n_params()));
            }
            offs.push(nslots);
            nslots += p.params.len();
        }
        let total = nslots + model.offset.is_some() as usize;
        let spec = |k: usize| -> (&ParamSpec, String) {
            if k == nslots {
                (model.offset.as_ref().unwrap(), "offset".to_string())
            } else {
                let i = offs.iter().rposition(|&o| o <= k).unwrap();
                let p = &model.peaks[i];
                let lab = if p.label.is_empty() { format!("peak{}", i + 1) } else { p.label.clone() };
                (&p.params[k - offs[i]], format!("{lab}.{}", p.shape.params()[k - offs[i]]))
            }
        };
        // validate links and detect cycles
        for k in 0..total {
            let (ps, name) = spec(k);
            if !(ps.lo <= ps.hi) {
                return Err(format!("{name}: lower bound above upper bound"));
            }
            let mut cur = k;
            let mut depth = 0;
            while let Tie::Link { peak, param, .. } = spec(cur).0.tie {
                if peak >= model.peaks.len() || param >= model.peaks[peak].params.len() {
                    return Err(format!("{name}: link to a parameter that does not exist"));
                }
                cur = offs[peak] + param;
                depth += 1;
                if depth > total {
                    return Err(format!("{name}: links form a cycle"));
                }
            }
        }
        let mut vars: Vec<Var> = vec![];
        let mut shared: Vec<Option<usize>> = vec![None; total];
        let mut map = vec![];
        for (s, sp) in spectra.iter().enumerate() {
            let mut row = vec![];
            for k in 0..total {
                let (ps, name) = spec(k);
                let mut mk = |spectrum: Option<usize>, name: String| {
                    let v = if ps.value.is_finite() { ps.value.clamp(ps.lo, ps.hi) } else { 0.0 };
                    vars.push(Var { name, spectrum, lo: ps.lo, hi: ps.hi, typ: if v != 0.0 { v.abs() } else { 1.0 }, start: v });
                    vars.len() - 1
                };
                let src = match ps.tie {
                    Tie::Fixed => Src::Const(ps.value),
                    Tie::Link { peak, param, factor, offset } => Src::Link(offs[peak] + param, factor, offset),
                    Tie::Shared if spectra.len() > 1 => {
                        if shared[k].is_none() {
                            shared[k] = Some(mk(None, format!("{name} (shared)")));
                        }
                        Src::Var(shared[k].unwrap())
                    }
                    Tie::Shared | Tie::Free => {
                        let nm = if spectra.len() > 1 { format!("{name} [{}]", sp.name) } else { name };
                        Src::Var(mk(Some(s), nm))
                    }
                };
                row.push(src);
            }
            map.push(row);
        }
        let rel = (0..spectra.len()).map(|s| (0..vars.len()).filter(|&v| vars[v].spectrum.is_none_or(|t| t == s)).collect()).collect();
        let mut data = vec![];
        for sp in spectra {
            let mut x = vec![];
            let mut y = vec![];
            let mut w = vec![];
            for i in 0..sp.x.len().min(sp.y.len()) {
                if !(sp.x[i].is_finite() && sp.y[i].is_finite()) {
                    continue;
                }
                let wi = match weighting {
                    Weighting::Uniform => 1.0,
                    Weighting::Poisson => {
                        let c = sp.sigma.as_ref().and_then(|v| v.get(i)).copied().unwrap_or(sp.y[i]);
                        1.0 / c.max(1.0).sqrt()
                    }
                    Weighting::Sigma => {
                        let sg = sp.sigma.as_ref().and_then(|v| v.get(i)).copied().ok_or(format!("{}: no σ column for σ weighting", sp.name))?;
                        if !(sg > 0.0) {
                            return Err(format!("{}: σ must be positive (point {})", sp.name, i + 1));
                        }
                        1.0 / sg
                    }
                };
                x.push(sp.x[i]);
                y.push(sp.y[i]);
                w.push(wi);
            }
            data.push((x, y, w));
        }
        Ok(Problem { model: model.clone(), offs, nslots, map, vars, rel, data })
    }

    fn slot_values(&self, s: usize, p: &[f64]) -> Vec<f64> {
        let row = &self.map[s];
        let mut out = vec![f64::NAN; row.len()];
        fn get(row: &[Src], p: &[f64], out: &mut Vec<f64>, k: usize) -> f64 {
            if !out[k].is_nan() {
                return out[k];
            }
            let v = match row[k] {
                Src::Var(i) => p[i],
                Src::Const(c) => c,
                Src::Link(t, f, o) => f * get(row, p, out, t) + o,
            };
            out[k] = v;
            v
        }
        for k in 0..row.len() {
            get(row, p, &mut out, k);
        }
        out
    }

    fn eval(&self, sv: &[f64], x: f64) -> f64 {
        let mut f = if self.model.offset.is_some() { sv[self.nslots] } else { 0.0 };
        for (i, pk) in self.model.peaks.iter().enumerate() {
            f += pk.shape.eval(&sv[self.offs[i]..self.offs[i] + pk.params.len()], x);
        }
        f
    }

    fn chi2(&self, p: &[f64]) -> f64 {
        let mut c = 0.0;
        for s in 0..self.data.len() {
            let sv = self.slot_values(s, p);
            let (x, y, w) = &self.data[s];
            for i in 0..x.len() {
                c += (w[i] * (y[i] - self.eval(&sv, x[i]))).powi(2);
            }
        }
        if c.is_finite() { c } else { f64::INFINITY }
    }

    fn step(&self, p: &[f64], v: usize) -> f64 {
        let h = 1e-7 * p[v].abs().max(self.vars[v].typ);
        if p[v] + h > self.vars[v].hi { -h } else { h }
    }

    /// JᵀJ and Jᵀr (J = model Jacobian times weights) and χ².
    fn normal(&self, p: &[f64]) -> (Vec<Vec<f64>>, Vec<f64>, f64) {
        let m = self.vars.len();
        let mut jtj = vec![vec![0.0; m]; m];
        let mut jtr = vec![0.0; m];
        let mut chi2 = 0.0;
        for s in 0..self.data.len() {
            let (x, y, w) = &self.data[s];
            let sv = self.slot_values(s, p);
            let f0: Vec<f64> = x.iter().map(|&xi| self.eval(&sv, xi)).collect();
            let r: Vec<f64> = (0..x.len()).map(|i| w[i] * (y[i] - f0[i])).collect();
            chi2 += r.iter().map(|v| v * v).sum::<f64>();
            let rel = &self.rel[s];
            let cols: Vec<Vec<f64>> = rel
                .iter()
                .map(|&v| {
                    let h = self.step(p, v);
                    let mut q = p.to_vec();
                    q[v] += h;
                    let sq = self.slot_values(s, &q);
                    (0..x.len()).map(|i| w[i] * (self.eval(&sq, x[i]) - f0[i]) / h).collect()
                })
                .collect();
            for (a, &va) in rel.iter().enumerate() {
                jtr[va] += cols[a].iter().zip(&r).map(|(j, ri)| j * ri).sum::<f64>();
                for (b, &vb) in rel.iter().enumerate().skip(a) {
                    let d: f64 = cols[a].iter().zip(&cols[b]).map(|(i, j)| i * j).sum();
                    jtj[va][vb] += d;
                    if a != b {
                        jtj[vb][va] += d;
                    }
                }
            }
        }
        (jtj, jtr, chi2)
    }

    fn clamp(&self, p: &mut [f64]) {
        for (v, x) in p.iter_mut().enumerate() {
            *x = x.clamp(self.vars[v].lo, self.vars[v].hi);
        }
    }

    /// Levenberg–Marquardt. Returns (parameters, χ², iterations, converged, message).
    fn lm(&self, start: &[f64], max_iter: usize, ctl: Option<&Ctl>) -> (Vec<f64>, f64, usize, bool, String) {
        let mut p = start.to_vec();
        self.clamp(&mut p);
        if p.is_empty() {
            let c = self.chi2(&p);
            return (p, c, 0, true, "nothing to fit (all parameters fixed)".into());
        }
        let mut lambda = 1e-3;
        let (mut jtj, mut jtr, mut chi2) = self.normal(&p);
        for it in 1..=max_iter {
            if ctl.is_some_and(|c| c.cancelled()) {
                return (p, chi2, it, false, "cancelled".into());
            }
            let mut improved = false;
            while lambda < 1e16 {
                let mut a = jtj.clone();
                for (i, row) in a.iter_mut().enumerate() {
                    let d = if row[i] > 0.0 { row[i] } else { 1e-12 };
                    row[i] = d * (1.0 + lambda);
                }
                let Some(delta) = crate::fit::solve(a, jtr.clone()) else {
                    lambda *= 10.0;
                    continue;
                };
                let mut q: Vec<f64> = p.iter().zip(&delta).map(|(a, b)| a + b).collect();
                self.clamp(&mut q);
                let c = self.chi2(&q);
                if c < chi2 {
                    let rel_drop = (chi2 - c) / chi2.max(1e-300);
                    let small_step = p.iter().zip(&q).enumerate().all(|(v, (a, b))| (a - b).abs() <= 1e-10 * a.abs().max(self.vars[v].typ));
                    p = q;
                    lambda = (lambda * 0.1).max(1e-12);
                    improved = true;
                    let n = self.normal(&p);
                    (jtj, jtr, chi2) = n;
                    if rel_drop < 1e-10 || small_step {
                        return (p, chi2, it, true, "converged (χ² change below 1e-10)".into());
                    }
                    break;
                }
                lambda *= 10.0;
            }
            if !improved {
                return (p, chi2, it, true, "converged (no step lowers χ²)".into());
            }
        }
        (p, chi2, max_iter, false, format!("stopped after {max_iter} iterations without converging"))
    }
}

/// Fit one model to one or more spectra at once (global fit when several spectra are given;
/// `Tie::Shared` parameters then take one value for all of them).
pub fn fit_global(model: &ModelSpec, spectra: &[SpectrumData], opt: &FitOptions, ctl: Option<&Ctl>) -> Result<FitOutcome, String> {
    let prob = Problem::new(model, spectra, opt.weighting)?;
    let start: Vec<f64> = prob.vars.iter().map(|v| v.start).collect();
    let (p, chi2, iterations, converged, message) = prob.lm(&start, opt.max_iterations, ctl);
    if ctl.is_some_and(|c| c.cancelled()) {
        return Err("cancelled".into());
    }
    let m = prob.vars.len();
    let n: usize = prob.data.iter().map(|d| d.0.len()).sum();
    let dof = n as i64 - m as i64;
    let redchi = if dof > 0 { chi2 / dof as f64 } else { f64::NAN };
    let mut warnings = vec![];
    if !converged {
        warnings.push(message.clone());
    }
    if dof <= 0 {
        warnings.push(format!("{n} points for {m} free parameters: no degrees of freedom left, uncertainties undefined"));
    } else if n < 3 * m {
        warnings.push(format!("only {n} points for {m} free parameters (fewer than 3 per parameter)"));
    }
    let (jtj, _, _) = prob.normal(&p);
    let mut cov = crate::fit::invert(&jtj);
    if cov.is_none() && m > 0 {
        warnings.push("covariance matrix is singular: some parameters are not determined by the data (try fixing or linking them)".into());
    }
    let scale = if opt.scale_covariance && redchi.is_finite() { redchi } else { 1.0 };
    if let Some(c) = cov.as_mut() {
        for row in c.iter_mut() {
            for v in row.iter_mut() {
                *v *= scale;
            }
        }
        if (0..m).any(|i| !(c[i][i] >= 0.0)) {
            warnings.push("covariance has negative variances (ill-conditioned fit); standard errors are not reliable".into());
        }
    }
    let covariance = cov.clone().unwrap_or_else(|| vec![vec![f64::NAN; m]; m]);
    let se: Vec<f64> = (0..m).map(|i| if covariance[i][i] >= 0.0 { covariance[i][i].sqrt() } else { f64::NAN }).collect();
    let correlation: Vec<Vec<f64>> = (0..m).map(|i| (0..m).map(|j| covariance[i][j] / (se[i] * se[j])).collect()).collect();
    for i in 0..m {
        for j in i + 1..m {
            if correlation[i][j].abs() > 0.95 {
                warnings.push(format!("{} and {} are strongly correlated (r = {:.3})", prob.vars[i].name, prob.vars[j].name, correlation[i][j]));
            }
        }
    }
    let tq = if dof > 0 { t_quantile(0.5 + opt.ci_level / 2.0, dof as f64) } else { f64::NAN };
    let mut vars: Vec<VarResult> = prob
        .vars
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let tol = 1e-6 * p[i].abs().max(v.typ);
            let at_bound = (p[i] - v.lo).abs() <= tol || (v.hi - p[i]).abs() <= tol;
            VarResult { name: v.name.clone(), spectrum: v.spectrum, value: p[i], se: se[i], ci: (p[i] - tq * se[i], p[i] + tq * se[i]), at_bound, boot_sd: None, boot_ci: None }
        })
        .collect();
    for v in &vars {
        if v.at_bound {
            warnings.push(format!("{} ended at a bound ({}) — its uncertainty is not reliable; widen the bound or fix it", v.name, v.value));
        }
    }

    // derived per-peak quantities with propagated errors
    let prop = |s: usize, q: &dyn Fn(&[f64]) -> f64| -> Derived {
        let v0 = q(&prob.slot_values(s, &p));
        let mut var = 0.0;
        let rel = &prob.rel[s];
        let g: Vec<f64> = rel
            .iter()
            .map(|&v| {
                let h = prob.step(&p, v);
                let mut pp = p.clone();
                pp[v] += h;
                (q(&prob.slot_values(s, &pp)) - v0) / h
            })
            .collect();
        for (a, &va) in rel.iter().enumerate() {
            for (b, &vb) in rel.iter().enumerate() {
                var += g[a] * g[b] * covariance[va][vb];
            }
        }
        Derived { value: v0, se: if var >= 0.0 { var.sqrt() } else { f64::NAN } }
    };
    let mut peaks = vec![];
    let mut spectra_out = vec![];
    let (mut rss_all, mut tss_all) = (0.0, 0.0);
    for s in 0..prob.data.len() {
        let sv = prob.slot_values(s, &p);
        let (x, y, _) = &prob.data[s];
        for (j, pk) in prob.model.peaks.iter().enumerate() {
            let o = prob.offs[j];
            let np = pk.params.len();
            let sh = pk.shape;
            let params_se = (0..np).map(|k| prop(s, &|v: &[f64]| v[o + k]).se).collect();
            let r = PeakResult {
                spectrum: s,
                peak: j,
                label: if pk.label.is_empty() { format!("peak{}", j + 1) } else { pk.label.clone() },
                shape: sh,
                params: sv[o..o + np].to_vec(),
                params_se,
                centre: prop(s, &|v: &[f64]| v[o + 1]),
                height: prop(s, &|v: &[f64]| sh.height(&v[o..o + np])),
                area: prop(s, &|v: &[f64]| sh.area(&v[o..o + np])),
                fwhm: prop(s, &|v: &[f64]| sh.fwhm(&v[o..o + np])),
            };
            let (xmin, xmax) = (x.iter().copied().fold(f64::MAX, f64::min), x.iter().copied().fold(f64::MIN, f64::max));
            if r.centre.value < xmin || r.centre.value > xmax {
                warnings.push(format!("{} [{}]: centre {:.4} lies outside the data range", r.label, spectra[s].name, r.centre.value));
            }
            let dx = if x.len() > 1 { (xmax - xmin) / (x.len() - 1) as f64 } else { 0.0 };
            if r.fwhm.value < dx {
                warnings.push(format!("{} [{}]: FWHM {:.4} is below the point spacing {:.4} (not resolved)", r.label, spectra[s].name, r.fwhm.value, dx));
            }
            if sh == PeakShape::Fano && r.area.value.is_nan() && s == 0 {
                warnings.push(format!("{}: a Fano line with 1/q ≠ 0 has no finite area; compare heights instead", r.label));
            }
            peaks.push(r);
        }
        let components: Vec<Vec<f64>> = prob
            .model
            .peaks
            .iter()
            .enumerate()
            .map(|(j, pk)| x.iter().map(|&xi| pk.shape.eval(&sv[prob.offs[j]..prob.offs[j] + pk.params.len()], xi)).collect())
            .collect();
        let fit: Vec<f64> = x.iter().map(|&xi| prob.eval(&sv, xi)).collect();
        let residual: Vec<f64> = y.iter().zip(&fit).map(|(a, b)| a - b).collect();
        let rss: f64 = residual.iter().map(|r| r * r).sum();
        let mean = y.iter().sum::<f64>() / y.len().max(1) as f64;
        let tss: f64 = y.iter().map(|v| (v - mean).powi(2)).sum();
        rss_all += rss;
        tss_all += tss;
        spectra_out.push(SpectrumFit {
            name: spectra[s].name.clone(),
            n: x.len(),
            rss,
            r2: 1.0 - rss / tss,
            rmse: (rss / x.len().max(1) as f64).sqrt(),
            x: x.clone(),
            y: y.clone(),
            fit,
            components,
            offset: if prob.model.offset.is_some() { sv[prob.nslots] } else { 0.0 },
            residual,
        });
    }
    let r2 = 1.0 - rss_all / tss_all;
    let nf = n as f64;
    let adj_r2 = if n as i64 - m as i64 - 1 > 0 { 1.0 - (1.0 - r2) * (nf - 1.0) / (nf - m as f64 - 1.0) } else { f64::NAN };
    let lnl = nf * (chi2.max(1e-300) / nf).ln();
    let mut out = FitOutcome {
        vars: vec![],
        peaks,
        spectra: spectra_out,
        n,
        k: m,
        dof,
        chi2,
        redchi,
        r2,
        adj_r2,
        rmse: (rss_all / nf).sqrt(),
        aic: lnl + 2.0 * m as f64,
        bic: lnl + m as f64 * nf.ln(),
        covariance,
        correlation,
        iterations,
        converged,
        message,
        warnings,
    };

    if opt.bootstrap > 0 && m > 0 {
        let boots = bootstrap(&prob, &p, opt, ctl);
        if ctl.is_some_and(|c| c.cancelled()) {
            return Err("cancelled".into());
        }
        let a = (1.0 - opt.ci_level) / 2.0;
        for (i, v) in vars.iter_mut().enumerate() {
            let col: Vec<f64> = boots.iter().map(|b| b[i]).collect();
            v.boot_sd = Some(mean_sd(&col).1);
            v.boot_ci = Some((percentile(&col, a), percentile(&col, 1.0 - a)));
        }
        out.message += &format!("; bootstrap: {} resamples", boots.len());
    }
    out.vars = vars;
    Ok(out)
}

/// Residual bootstrap: refit to fit + resampled residuals (within each spectrum), in parallel.
fn bootstrap(prob: &Problem, best: &[f64], opt: &FitOptions, ctl: Option<&Ctl>) -> Vec<Vec<f64>> {
    let mut base = prob.clone();
    let fits: Vec<(Vec<f64>, Vec<f64>)> = (0..prob.data.len())
        .map(|s| {
            let sv = prob.slot_values(s, best);
            let (x, y, _) = &prob.data[s];
            let f: Vec<f64> = x.iter().map(|&xi| prob.eval(&sv, xi)).collect();
            let r = y.iter().zip(&f).map(|(a, b)| a - b).collect();
            (f, r)
        })
        .collect();
    for v in base.vars.iter_mut().enumerate() {
        v.1.start = best[v.0];
    }
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).min(opt.bootstrap);
    let results = std::sync::Mutex::new(vec![]);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                let mut local = base.clone();
                loop {
                    let b = next.fetch_add(1, Ordering::Relaxed);
                    if b >= opt.bootstrap || ctl.is_some_and(|c| c.cancelled()) {
                        break;
                    }
                    let mut rng = Rng::new(opt.seed.wrapping_add(b as u64 * 7919));
                    for (s, (f, r)) in fits.iter().enumerate() {
                        let y = &mut local.data[s].1;
                        for i in 0..y.len() {
                            y[i] = f[i] + r[rng.below(r.len())];
                        }
                    }
                    let (p, _, _, _, _) = local.lm(best, opt.max_iterations, ctl);
                    results.lock().unwrap().push((b, p));
                }
            });
        }
    });
    let mut r = results.into_inner().unwrap();
    r.sort_by_key(|a| a.0);
    r.into_iter().map(|a| a.1).collect()
}

/// Fit each spectrum on its own, in parallel. Results keep the input order.
pub fn fit_batch(model: &ModelSpec, spectra: &[SpectrumData], opt: &FitOptions, ctl: &Ctl) -> Vec<Result<FitOutcome, String>> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).min(spectra.len()).max(1);
    let results = std::sync::Mutex::new(vec![]);
    // bootstrap inside a batch runs on the worker thread only
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= spectra.len() || ctl.cancelled() {
                    break;
                }
                let r = fit_global(model, std::slice::from_ref(&spectra[i]), opt, Some(ctl));
                results.lock().unwrap().push((i, r));
                ctl.step();
            });
        }
    });
    let mut r = results.into_inner().unwrap();
    r.sort_by_key(|a| a.0);
    r.into_iter().map(|a| a.1).collect()
}

/// Find peaks for starting values: local maxima of the (lightly smoothed) data whose prominence
/// exceeds `min_snr` times the noise (robust σ of the point-to-point differences / √2).
/// Returns (centre, height, fwhm), sorted by x, at most `max_peaks` (the most prominent).
pub fn detect_peaks(x: &[f64], y: &[f64], max_peaks: usize, min_snr: f64) -> Vec<(f64, f64, f64)> {
    let n = y.len();
    if n < 5 {
        return vec![];
    }
    let win = ((n / 150) * 2 + 5).min(if n % 2 == 1 { n } else { n - 1 });
    let ys = super::preprocess::savgol(y, win, 2).unwrap_or_else(|| y.to_vec());
    let mut d: Vec<f64> = y.windows(2).map(|w| w[1] - w[0]).collect();
    d.sort_by(|a, b| a.total_cmp(b));
    let med = d[d.len() / 2];
    let mut dev: Vec<f64> = d.iter().map(|v| (v - med).abs()).collect();
    dev.sort_by(|a, b| a.total_cmp(b));
    let noise = (1.4826 * dev[dev.len() / 2] / 2f64.sqrt()).max(1e-12 * ys.iter().map(|v| v.abs()).fold(0.0, f64::max));
    let mut found = vec![];
    for i in 1..n - 1 {
        if !(ys[i] >= ys[i - 1] && ys[i] > ys[i + 1]) {
            continue;
        }
        let mut lmin = ys[i];
        let mut j = i;
        while j > 0 && ys[j - 1] <= ys[i] {
            j -= 1;
            lmin = lmin.min(ys[j]);
        }
        let mut rmin = ys[i];
        let mut k = i;
        while k + 1 < n && ys[k + 1] <= ys[i] {
            k += 1;
            rmin = rmin.min(ys[k]);
        }
        let prom = ys[i] - lmin.max(rmin);
        if prom < min_snr * noise {
            continue;
        }
        let half = ys[i] - prom / 2.0;
        let mut l = i;
        while l > 0 && ys[l] > half {
            l -= 1;
        }
        let mut r = i;
        while r + 1 < n && ys[r] > half {
            r += 1;
        }
        let xl = if ys[l + 1] != ys[l] { x[l] + (half - ys[l]) * (x[l + 1] - x[l]) / (ys[l + 1] - ys[l]) } else { x[l] };
        let xr = if ys[r - 1] != ys[r] { x[r - 1] + (half - ys[r - 1]) * (x[r] - x[r - 1]) / (ys[r] - ys[r - 1]) } else { x[r] };
        let dx = (x[n - 1] - x[0]).abs() / (n - 1) as f64;
        found.push((prom, x[i], ys[i], (xr - xl).abs().max(2.0 * dx)));
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(max_peaks);
    let mut out: Vec<(f64, f64, f64)> = found.into_iter().map(|f| (f.1, f.2, f.3)).collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth(shape: PeakShape, peaks: &[Vec<f64>], noise: f64, seed: u64, offset: f64) -> SpectrumData {
        let mut rng = Rng::new(seed);
        let x: Vec<f64> = (0..801).map(|i| 350.0 + i as f64 * 0.1).collect();
        let y = x.iter().map(|&v| offset + peaks.iter().map(|p| shape.eval(p, v)).sum::<f64>() + noise * rng.normal()).collect();
        SpectrumData { name: format!("s{seed}"), x, y, sigma: None }
    }

    fn model(shape: PeakShape, guesses: &[(f64, f64, f64)]) -> ModelSpec {
        ModelSpec { peaks: guesses.iter().enumerate().map(|(i, g)| PeakSpec::guess(shape, &format!("p{i}"), g.0, g.1, g.2)).collect(), offset: None }
    }

    #[test]
    fn recovers_two_overlapping_lorentzians_with_noise() {
        // MoS2-like E¹₂g / A₁g pair, 20 cm⁻¹ apart, overlapping tails
        let truth = [vec![2000.0, 385.0, 3.0], vec![3500.0, 405.0, 4.5]];
        let s = synth(PeakShape::Lorentzian, &truth, 5.0, 11, 0.0);
        let m = model(PeakShape::Lorentzian, &[(383.0, 300.0, 5.0), (407.0, 400.0, 6.0)]);
        let r = fit_global(&m, &[s], &FitOptions::default(), None).unwrap();
        assert!(r.converged, "{}", r.message);
        for (pk, t) in r.peaks.iter().zip(&truth) {
            assert!((pk.centre.value - t[1]).abs() < 4.0 * pk.centre.se + 0.02, "{pk:?}");
            assert!((pk.area.value - t[0]).abs() < 4.0 * pk.area.se, "{pk:?}");
            assert!(pk.centre.se > 0.0 && pk.centre.se < 0.05);
        }
        assert!(r.r2 > 0.99 && r.redchi > 0.7 * 25.0 && r.redchi < 1.3 * 25.0, "redchi {}", r.redchi);
        assert!(r.aic < r.bic);
        // 95 % CI contains the true centre
        let c = &r.vars[1];
        assert!(c.ci.0 < 385.0 && c.ci.1 > 385.0, "{c:?}");
    }

    #[test]
    fn every_shape_recovers_its_parameters() {
        for (shape, truth) in [
            (PeakShape::Gaussian, vec![800.0, 400.0, 6.0]),
            (PeakShape::Voigt, vec![800.0, 400.0, 3.0, 2.5]),
            (PeakShape::PseudoVoigt, vec![800.0, 400.0, 6.0, 0.4]),
            (PeakShape::AsymGaussian, vec![800.0, 400.0, 6.0, 0.3]),
            (PeakShape::Fano, vec![100.0, 400.0, 6.0, -0.2]),
        ] {
            let s = synth(shape, std::slice::from_ref(&truth), 0.5, 5, 0.0);
            let h = shape.height(&truth);
            let m = model(shape, &[(401.0, h * 0.8, 7.0)]);
            let r = fit_global(&m, &[s], &FitOptions::default(), None).unwrap();
            let p = &r.peaks[0].params;
            for k in 0..truth.len() {
                let tol = 0.03 * truth[k].abs().max(0.1);
                assert!((p[k] - truth[k]).abs() < tol, "{shape:?} param {k}: {} vs {}", p[k], truth[k]);
            }
        }
    }

    #[test]
    fn fixed_and_linked_parameters_are_respected() {
        let truth = [vec![1000.0, 385.0, 4.0], vec![2000.0, 405.0, 4.0]];
        let s = synth(PeakShape::Gaussian, &truth, 1.0, 9, 0.0);
        let mut m = model(PeakShape::Gaussian, &[(386.0, 100.0, 5.0), (404.0, 200.0, 5.0)]);
        // second width linked to the first; second centre linked at +20 from the first
        m.peaks[1].params[2].tie = Tie::Link { peak: 0, param: 2, factor: 1.0, offset: 0.0 };
        m.peaks[1].params[1].tie = Tie::Link { peak: 0, param: 1, factor: 1.0, offset: 20.0 };
        m.peaks[0].params[0] = ParamSpec { value: 1000.0, lo: 0.0, hi: f64::INFINITY, tie: Tie::Fixed };
        let r = fit_global(&m, &[s], &FitOptions::default(), None).unwrap();
        assert_eq!(r.k, 3); // centre0, fwhm0, area1 (area0 fixed, centre1/fwhm1 linked)
        let (a, b) = (&r.peaks[0], &r.peaks[1]);
        assert_eq!(a.params[0], 1000.0);
        assert!((b.params[1] - a.params[1] - 20.0).abs() < 1e-12);
        assert!((b.params[2] - a.params[2]).abs() < 1e-12);
        assert!((a.params[1] - 385.0).abs() < 0.02 && (a.params[2] - 4.0).abs() < 0.02);
    }

    #[test]
    fn global_fit_shares_a_width_across_spectra() {
        // three spectra, different positions/areas, same width 3.6
        let sp: Vec<SpectrumData> = [(384.0, 1500.0), (385.0, 1800.0), (386.5, 1200.0)]
            .iter()
            .enumerate()
            .map(|(i, &(c, a))| synth(PeakShape::Lorentzian, &[vec![a, c, 3.6]], 3.0, 100 + i as u64, 0.0))
            .collect();
        let mut m = model(PeakShape::Lorentzian, &[(385.0, 250.0, 5.0)]);
        m.peaks[0].params[1].lo = 380.0;
        m.peaks[0].params[1].hi = 390.0;
        m.peaks[0].params[2].tie = Tie::Shared;
        let r = fit_global(&m, &sp, &FitOptions::default(), None).unwrap();
        assert_eq!(r.k, 3 * 2 + 1);
        let w: Vec<f64> = r.peaks.iter().map(|p| p.params[2]).collect();
        assert!(w.iter().all(|&v| (v - w[0]).abs() < 1e-12));
        assert!((w[0] - 3.6).abs() < 0.05, "{w:?}");
        for (pk, c) in r.peaks.iter().zip([384.0, 385.0, 386.5]) {
            assert!((pk.centre.value - c).abs() < 0.05);
        }
    }

    #[test]
    fn warnings_for_bounds_and_undetermined_parameters() {
        let s = synth(PeakShape::Gaussian, &[vec![1000.0, 400.0, 4.0]], 1.0, 1, 0.0);
        let mut m = model(PeakShape::Gaussian, &[(400.0, 100.0, 5.0)]);
        m.peaks[0].params[2].hi = 3.0; // true width 4 is outside
        let r = fit_global(&m, &[s.clone()], &FitOptions::default(), None).unwrap();
        assert!(r.warnings.iter().any(|w| w.contains("bound")), "{:?}", r.warnings);
        // two identical peaks at the same place: areas cannot be told apart
        let mut m2 = model(PeakShape::Gaussian, &[(400.0, 50.0, 4.0), (400.0, 50.0, 4.0)]);
        for pk in &mut m2.peaks {
            pk.params[1].tie = Tie::Fixed;
            pk.params[2].tie = Tie::Fixed;
        }
        let r2 = fit_global(&m2, &[s], &FitOptions::default(), None).unwrap();
        assert!(r2.warnings.iter().any(|w| w.contains("singular") || w.contains("correlated")), "{:?}", r2.warnings);
    }

    #[test]
    fn weighting_and_bootstrap_are_consistent() {
        let s = synth(PeakShape::Lorentzian, &[vec![3000.0, 400.0, 4.0]], 4.0, 21, 100.0);
        let mut m = model(PeakShape::Lorentzian, &[(400.5, 400.0, 5.0)]);
        m.offset = Some(ParamSpec::free(90.0, f64::NEG_INFINITY, f64::INFINITY));
        let opt = FitOptions { bootstrap: 60, seed: 3, ..Default::default() };
        let r = fit_global(&m, &[s.clone()], &opt, None).unwrap();
        for v in &r.vars {
            let b = v.boot_sd.unwrap();
            assert!(b > 0.4 * v.se && b < 2.5 * v.se, "{}: boot {b} vs se {}", v.name, v.se);
        }
        assert!((r.spectra[0].offset - 100.0).abs() < 1.0);
        // same seed → same bootstrap
        let r2 = fit_global(&m, &[s.clone()], &opt, None).unwrap();
        assert_eq!(r.vars[0].boot_sd, r2.vars[0].boot_sd);
        let pw = fit_global(&m, &[s], &FitOptions { weighting: Weighting::Poisson, ..Default::default() }, None).unwrap();
        assert!((pw.peaks[0].centre.value - 400.0).abs() < 0.05);
    }

    #[test]
    fn detection_and_batch_with_cancel() {
        let truth = [vec![2000.0, 385.0, 3.0], vec![3500.0, 405.0, 4.5]];
        let s = synth(PeakShape::Lorentzian, &truth, 5.0, 2, 0.0);
        let found = detect_peaks(&s.x, &s.y, 5, 8.0);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!((found[0].0 - 385.0).abs() < 0.5 && (found[1].0 - 405.0).abs() < 0.5);
        assert!((found[1].2 - 4.5).abs() < 1.5, "{found:?}");
        let m = model(PeakShape::Lorentzian, &found);
        let batch: Vec<SpectrumData> = (0..6).map(|i| synth(PeakShape::Lorentzian, &truth, 5.0, 40 + i, 0.0)).collect();
        let ctl = Ctl::default();
        let out = fit_batch(&m, &batch, &FitOptions::default(), &ctl);
        assert_eq!(out.len(), 6);
        assert_eq!(ctl.done.load(Ordering::Relaxed), 6);
        assert!(out.iter().all(|r| r.as_ref().is_ok_and(|f| (f.peaks[1].centre.value - 405.0).abs() < 0.05)));
        let ctl = Ctl::default();
        ctl.cancel.store(true, Ordering::Relaxed);
        assert!(fit_batch(&m, &batch, &FitOptions::default(), &ctl).is_empty());
    }

    #[test]
    fn link_cycles_and_missing_targets_are_refused() {
        let s = synth(PeakShape::Gaussian, &[vec![100.0, 400.0, 4.0]], 1.0, 1, 0.0);
        let mut m = model(PeakShape::Gaussian, &[(400.0, 10.0, 4.0), (410.0, 10.0, 4.0)]);
        m.peaks[0].params[2].tie = Tie::Link { peak: 1, param: 2, factor: 1.0, offset: 0.0 };
        m.peaks[1].params[2].tie = Tie::Link { peak: 0, param: 2, factor: 1.0, offset: 0.0 };
        assert!(fit_global(&m, &[s.clone()], &FitOptions::default(), None).unwrap_err().contains("cycle"));
        m.peaks[0].params[2].tie = Tie::Link { peak: 5, param: 0, factor: 1.0, offset: 0.0 };
        assert!(fit_global(&m, &[s], &FitOptions::default(), None).is_err());
    }
}
