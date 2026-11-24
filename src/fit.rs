//! Curve fitting and descriptive statistics. Every constant comes from MECHANICS.md.

use crate::expr::{self, Env};

// Levenberg–Marquardt damping: start value and the factors for a failed / accepted step
pub const LAMBDA_START: f64 = 0.001;
pub const LAMBDA_UP: f64 = 10.0;
pub const LAMBDA_DOWN: f64 = 0.1;
pub const LAMBDA_LIMIT: f64 = 1e40;
pub const MAX_FAILED_STEPS: usize = 40;
pub const TOLERANCE: f64 = 1e-9;
pub const MAX_ITERATIONS: usize = 100;
pub const DERIV_STEP: f64 = 0.005;
pub const MIN_DERIV_STEP: f64 = 5e-30;
pub const MAX_DERIV_STEP: f64 = 5e30;
pub const FIT_CURVE_POINTS: usize = 60;
// FDF "Parameters Initialization" factors
pub const GAUSS_WIDTH_GUESS: f64 = 0.85;
pub const LORENTZ_AREA_GUESS: f64 = 1.57;
pub const LINE_SLOPE_GUESS: f64 = 0.99;
/// Most peaks in one multi-peak fit (a dialog limit).
pub const MAX_PEAKS: usize = 12;
/// Neighbours on each side for a local maximum (default 2).
pub const PEAK_LOCAL_POINTS: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FuncKind {
    Line,
    Parabola,
    Poly3,
    Gauss,
    Lorentz,
    ExpDec1,
    ExpDec2,
    ExpGro1,
    Boltzmann,
    Allometric1,
    Hill,
    Logistic,
    Sine,
    MultiGauss,
    MultiLorentz,
    User,
}

impl FuncKind {
    pub const ALL: [FuncKind; 16] = [
        FuncKind::Line,
        FuncKind::Parabola,
        FuncKind::Poly3,
        FuncKind::Gauss,
        FuncKind::Lorentz,
        FuncKind::ExpDec1,
        FuncKind::ExpDec2,
        FuncKind::ExpGro1,
        FuncKind::Boltzmann,
        FuncKind::Allometric1,
        FuncKind::Hill,
        FuncKind::Logistic,
        FuncKind::Sine,
        FuncKind::MultiGauss,
        FuncKind::MultiLorentz,
        FuncKind::User,
    ];
    pub fn name(self) -> &'static str {
        match self {
            FuncKind::Line => "Line",
            FuncKind::Parabola => "Parabola",
            FuncKind::Poly3 => "Poly (order 3)",
            FuncKind::Gauss => "Gauss",
            FuncKind::Lorentz => "Lorentz",
            FuncKind::ExpDec1 => "ExpDec1",
            FuncKind::ExpDec2 => "ExpDec2",
            FuncKind::ExpGro1 => "ExpGro1",
            FuncKind::Boltzmann => "Boltzmann",
            FuncKind::Allometric1 => "Allometric1",
            FuncKind::Hill => "Hill",
            FuncKind::Logistic => "Logistic",
            FuncKind::Sine => "Sine",
            FuncKind::MultiGauss => "Gauss (several peaks)",
            FuncKind::MultiLorentz => "Lorentz (several peaks)",
            FuncKind::User => "User formula",
        }
    }
    pub fn formula(self) -> &'static str {
        match self {
            FuncKind::Line => "y = A + B*x",
            FuncKind::Parabola => "y = A + B*x + C*x^2",
            FuncKind::Poly3 => "y = a0 + a1*x + a2*x^2 + a3*x^3",
            FuncKind::Gauss => "y = y0 + (A/(w*sqrt(pi/2)))*exp(-2*((x-xc)/w)^2)",
            FuncKind::Lorentz => "y = y0 + (2*A/pi)*(w/(4*(x-xc)^2 + w^2))",
            FuncKind::ExpDec1 => "y = A1*exp(-x/t1) + y0",
            FuncKind::ExpDec2 => "y = A1*exp(-x/t1) + A2*exp(-x/t2) + y0",
            FuncKind::ExpGro1 => "y = A1*exp(x/t1) + y0",
            FuncKind::Boltzmann => "y = A2 + (A1-A2)/(1 + exp((x-x0)/dx))",
            FuncKind::Allometric1 => "y = a*x^b",
            FuncKind::Hill => "y = Vmax*x^n/(k^n + x^n)",
            FuncKind::Logistic => "y = A2 + (A1-A2)/(1 + (x/x0)^p)",
            FuncKind::Sine => "y = y0 + A*sin(pi*(x-xc)/w)",
            FuncKind::MultiGauss => "y = y0 + Σ (A_i/(w_i*sqrt(pi/2)))*exp(-2*((x-xc_i)/w_i)^2)",
            FuncKind::MultiLorentz => "y = y0 + Σ (2*A_i/pi)*(w_i/(4*(x-xc_i)^2 + w_i^2))",
            FuncKind::User => "",
        }
    }
    pub fn params(self) -> &'static [&'static str] {
        match self {
            FuncKind::Line => &["A", "B"],
            FuncKind::Parabola => &["A", "B", "C"],
            FuncKind::Poly3 => &["a0", "a1", "a2", "a3"],
            FuncKind::Gauss | FuncKind::Lorentz | FuncKind::Sine => &["y0", "xc", "w", "A"],
            FuncKind::ExpDec1 | FuncKind::ExpGro1 => &["y0", "A1", "t1"],
            FuncKind::ExpDec2 => &["y0", "A1", "t1", "A2", "t2"],
            FuncKind::Boltzmann => &["A1", "A2", "x0", "dx"],
            FuncKind::Allometric1 => &["a", "b"],
            FuncKind::Hill => &["Vmax", "k", "n"],
            FuncKind::Logistic => &["A1", "A2", "x0", "p"],
            FuncKind::MultiGauss | FuncKind::MultiLorentz | FuncKind::User => &[],
        }
    }
    pub fn multi_peak(self) -> bool {
        matches!(self, FuncKind::MultiGauss | FuncKind::MultiLorentz)
    }
    fn linear(self) -> Option<usize> {
        match self {
            FuncKind::Line => Some(1),
            FuncKind::Parabola => Some(2),
            FuncKind::Poly3 => Some(3),
            _ => None,
        }
    }
}

pub struct Model {
    pub kind: FuncKind,
    pub names: Vec<String>,
    pub formula: String,
    pub peaks: usize,
    user: Option<expr::Expr>,
}

impl Model {
    pub fn builtin(kind: FuncKind) -> Self {
        if kind.multi_peak() {
            return Model::multi(kind, 2);
        }
        Model {
            kind,
            names: kind.params().iter().map(|s| s.to_string()).collect(),
            formula: kind.formula().into(),
            peaks: 1,
            user: None,
        }
    }
    /// Several peaks sharing one baseline y0: the FDF duplicates parameters 2-4
    /// (`Peak Center=2`, `Peak Width=3`, `Peak Amplitude=4` in GAUSS.FDF/LORENTZ.FDF [CONTROLS]).
    pub fn multi(kind: FuncKind, peaks: usize) -> Self {
        let peaks = peaks.clamp(1, MAX_PEAKS);
        let mut names = vec!["y0".to_string()];
        for i in 1..=peaks {
            names.extend([format!("xc_{i}"), format!("w_{i}"), format!("A_{i}")]);
        }
        Model { kind, names, formula: kind.formula().into(), peaks, user: None }
    }
    /// Parameters with a lower bound of 0 (`0.0(X,ON)` in the FDF files).
    fn positive(&self) -> Vec<usize> {
        match self.kind {
            FuncKind::Gauss | FuncKind::Lorentz => vec![2],
            FuncKind::Hill => vec![0, 1, 2],
            FuncKind::Logistic => vec![3],
            FuncKind::Sine => vec![2, 3],
            FuncKind::MultiGauss | FuncKind::MultiLorentz => (0..self.peaks).map(|i| 2 + 3 * i).collect(),
            _ => vec![],
        }
    }
    pub fn user(formula: &str, params: &str) -> Result<Self, String> {
        let rhs = formula.split_once('=').map(|(_, r)| r).unwrap_or(formula);
        let e = expr::parse(rhs)?;
        let names: Vec<String> =
            params.split([',', ' ', ';']).filter(|s| !s.is_empty()).map(|s| s.to_string()).collect();
        if names.is_empty() {
            return Err("Name at least one parameter, e.g. a, b".into());
        }
        let m = Model { kind: FuncKind::User, names, formula: format!("y = {}", rhs.trim()), peaks: 1, user: Some(e) };
        m.eval(&vec![1.0; m.names.len()], 1.0).map(|_| ()).map_err(|e| e.to_string())?;
        Ok(m)
    }
    pub fn eval(&self, p: &[f64], x: f64) -> Result<f64, String> {
        use std::f64::consts::PI;
        Ok(match self.kind {
            FuncKind::Line => p[0] + p[1] * x,
            FuncKind::Parabola => p[0] + p[1] * x + p[2] * x * x,
            FuncKind::Poly3 => p[0] + p[1] * x + p[2] * x * x + p[3] * x * x * x,
            FuncKind::Gauss => {
                p[0] + (p[3] / (p[2] * (PI / 2.0).sqrt())) * (-2.0 * ((x - p[1]) / p[2]).powi(2)).exp()
            }
            FuncKind::Lorentz => p[0] + (2.0 * p[3] / PI) * (p[2] / (4.0 * (x - p[1]).powi(2) + p[2] * p[2])),
            FuncKind::ExpDec1 => p[1] * (-x / p[2]).exp() + p[0],
            FuncKind::ExpDec2 => p[1] * (-x / p[2]).exp() + p[3] * (-x / p[4]).exp() + p[0],
            FuncKind::ExpGro1 => p[1] * (x / p[2]).exp() + p[0],
            FuncKind::Boltzmann => p[1] + (p[0] - p[1]) / (1.0 + ((x - p[2]) / p[3]).exp()),
            FuncKind::Allometric1 => p[0] * x.powf(p[1]),
            FuncKind::Hill => p[0] * x.powf(p[2]) / (p[1].powf(p[2]) + x.powf(p[2])),
            FuncKind::Logistic => p[1] + (p[0] - p[1]) / (1.0 + (x / p[2]).powf(p[3])),
            FuncKind::Sine => p[0] + p[3] * (PI * (x - p[1]) / p[2]).sin(),
            FuncKind::MultiGauss => {
                let peak = |q: &[f64]| (q[2] / (q[1] * (PI / 2.0).sqrt())) * (-2.0 * ((x - q[0]) / q[1]).powi(2)).exp();
                p[0] + p[1..].chunks(3).map(peak).sum::<f64>()
            }
            FuncKind::MultiLorentz => {
                let peak = |q: &[f64]| (2.0 * q[2] / PI) * (q[1] / (4.0 * (x - q[0]).powi(2) + q[1] * q[1]));
                p[0] + p[1..].chunks(3).map(peak).sum::<f64>()
            }
            FuncKind::User => {
                let env = ParamEnv { names: &self.names, p, x };
                expr::eval(self.user.as_ref().unwrap(), &env)?
            }
        })
    }
    fn f(&self, p: &[f64], x: f64) -> f64 {
        self.eval(p, x).unwrap_or(f64::NAN)
    }
}

struct ParamEnv<'a> {
    names: &'a [String],
    p: &'a [f64],
    x: f64,
}
impl Env for ParamEnv<'_> {
    fn var(&self, name: &str) -> Option<f64> {
        if name == "x" {
            return Some(self.x);
        }
        self.names.iter().position(|n| n == name).map(|i| self.p[i])
    }
}

pub struct FitResult {
    pub names: Vec<String>,
    pub values: Vec<f64>,
    pub errors: Vec<f64>,
    pub n: usize,
    pub ssr: f64,
    pub reduced_chisq: f64,
    pub r2: f64,
    pub adj_r2: f64,
    pub iterations: usize,
    pub status: String,
    pub derived: Vec<(String, f64)>,
    pub curve: Vec<(f64, f64)>,
    pub formula: String,
    pub func_name: String,
}

/// Initial parameter values, re-implemented from the FDF "Parameters Initialization" notes.
pub fn initial_guess(kind: FuncKind, pts: &[(f64, f64)]) -> Vec<f64> {
    let mut s = pts.to_vec();
    s.sort_by(|a, b| a.0.total_cmp(&b.0));
    let xs: Vec<f64> = s.iter().map(|p| p.0).collect();
    let ys: Vec<f64> = s.iter().map(|p| p.1).collect();
    let n = s.len();
    let (xmin, xmax) = (xs[0], xs[n - 1]);
    let (ymin, ymax) = ys.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let xr = (xmax - xmin).max(1e-12);
    match kind {
        FuncKind::Line => {
            let c = polyfit(&xs, &ys, 1).unwrap_or(vec![0.0, 1.0]);
            vec![c[0], c[1] * LINE_SLOPE_GUESS]
        }
        FuncKind::Parabola => polyfit(&xs, &ys, 2).unwrap_or(vec![0.0; 3]),
        FuncKind::Poly3 => polyfit(&xs, &ys, 3).unwrap_or(vec![0.0; 4]),
        FuncKind::Gauss | FuncKind::Lorentz => {
            let pk = peak_pos(&xs, &ys);
            if kind == FuncKind::Gauss {
                vec![pk.y0, pk.xc, pk.width * GAUSS_WIDTH_GUESS, pk.area]
            } else {
                vec![pk.y0, pk.xc, pk.width, pk.height * LORENTZ_AREA_GUESS * pk.width]
            }
        }
        FuncKind::ExpDec1 | FuncKind::ExpGro1 | FuncKind::ExpDec2 => {
            let (y0, k, a) = exponent_guess(&xs, &ys);
            let t = if kind == FuncKind::ExpGro1 { 1.0 / k } else { -1.0 / k };
            let t = if t.is_finite() && t != 0.0 { t } else { xr / 3.0 };
            if kind == FuncKind::ExpDec2 {
                vec![y0, a * 0.5, t * 0.5, a * 0.5, t * 2.0]
            } else {
                vec![y0, a, t]
            }
        }
        FuncKind::Boltzmann => {
            let (a1, a2) = (ys[0], ys[n - 1]);
            let x0 = crossing(&xs, &ys, (a1 + a2) / 2.0).unwrap_or((xmin + xmax) / 2.0);
            vec![a1, a2, x0, xr / 10.0]
        }
        FuncKind::Allometric1 => {
            let (lx, ly): (Vec<f64>, Vec<f64>) =
                s.iter().filter(|p| p.0 > 0.0 && p.1 > 0.0).map(|p| (p.0.ln(), p.1.ln())).unzip();
            match polyfit(&lx, &ly, 1) {
                Some(c) if lx.len() >= 2 => vec![c[0].exp(), c[1]],
                _ => vec![1.0, 1.0],
            }
        }
        FuncKind::Hill => {
            let vmax = ymax * 1.1;
            let k = crossing(&xs, &ys, ymax / 2.0).filter(|v| *v > 0.0).unwrap_or((xmin + xmax) / 2.0).abs();
            vec![vmax.abs().max(1e-12), k.max(1e-12), 1.0]
        }
        FuncKind::Logistic => {
            let (a1, a2) = (ys[0], ys[n - 1]);
            let x0 = crossing(&xs, &ys, (a1 + a2) / 2.0).unwrap_or((xmin + xmax) / 2.0);
            vec![a1, a2, if x0 == 0.0 { xr / 2.0 } else { x0 }, 1.5]
        }
        FuncKind::Sine => {
            let mean = ys.iter().sum::<f64>() / n as f64;
            let ups: Vec<f64> = (1..n)
                .filter(|&i| ys[i - 1] < mean && ys[i] >= mean)
                .map(|i| xs[i - 1] + (mean - ys[i - 1]) / (ys[i] - ys[i - 1]) * (xs[i] - xs[i - 1]))
                .collect();
            let w = if ups.len() >= 2 { (ups[ups.len() - 1] - ups[0]) / (ups.len() - 1) as f64 / 2.0 } else { xr / 2.0 };
            vec![mean, ups.first().copied().unwrap_or(xmin), w, ((ymax - ymin) / 2.0).max(1e-12)]
        }
        FuncKind::MultiGauss | FuncKind::MultiLorentz => multi_peak_guess(kind, &xs, &ys, 2),
        FuncKind::User => vec![],
    }
}

/// Starting values for n peaks: the n tallest local maxima, each with the single-peak rules
/// (Gauss w = 0.85·FWHM, Lorentz A = 1.57·w·h). A local maximum is the highest point of a window of
/// 2·PEAK_LOCAL_POINTS+1 points, with a default
/// half-window of 2 points. Widths are read on a 5-point average.
fn multi_peak_guess(kind: FuncKind, xs: &[f64], ys: &[f64], n: usize) -> Vec<f64> {
    let len = ys.len();
    let sm: Vec<f64> = (0..len)
        .map(|i| {
            let (a, b) = (i.saturating_sub(2), (i + 3).min(len));
            ys[a..b].iter().sum::<f64>() / (b - a) as f64
        })
        .collect();
    let y0 = sm.iter().copied().fold(f64::MAX, f64::min);
    let xr = (xs[len - 1] - xs[0]).abs().max(1e-12);
    let k = PEAK_LOCAL_POINTS;
    let mut maxima: Vec<usize> = (0..len)
        // data with no more than one window of points has no local maximum to find
        .filter(|_| len > 2 * k + 1)
        .filter(|&i| {
            let (a, b) = (i.saturating_sub(k), (i + k + 1).min(len));
            ys[a..b].iter().all(|&v| v <= ys[i]) && ys[a..b].iter().any(|&v| v < ys[i])
        })
        .collect();
    maxima.sort_by(|&a, &b| ys[b].total_cmp(&ys[a]));
    let mut picked: Vec<usize> = vec![];
    let min_gap = (len / (4 * n.max(1))).max(2);
    for i in maxima {
        if picked.iter().all(|&p| p.abs_diff(i) >= min_gap) {
            picked.push(i);
        }
        if picked.len() == n {
            break;
        }
    }
    picked.sort_by(|&a, &b| xs[a].total_cmp(&xs[b]));
    let mut p = vec![y0];
    for k in 0..n {
        let (xc, h, fwhm) = match picked.get(k) {
            Some(&i) => {
                let h = (sm[i] - y0).max(1e-12);
                let half = y0 + h / 2.0;
                let left = (0..i).rev().find(|&j| sm[j] <= half).map(|j| xs[j]);
                let right = (i + 1..len).find(|&j| sm[j] <= half).map(|j| xs[j]);
                let fwhm = match (left, right) {
                    (Some(l), Some(r)) => r - l,
                    (Some(l), None) => 2.0 * (xs[i] - l),
                    (None, Some(r)) => 2.0 * (r - xs[i]),
                    _ => xr / (4 * n) as f64,
                };
                (xs[i], h, fwhm.abs().max(xr * 1e-4))
            }
            // fewer maxima than peaks: spread the rest over the range
            None => (xs[0] + xr * (k as f64 + 0.5) / n as f64, (sm[len / 2] - y0).abs().max(1e-12) * 0.1, xr / (4 * n) as f64),
        };
        if kind == FuncKind::MultiGauss {
            let w = fwhm * GAUSS_WIDTH_GUESS;
            p.extend([xc, w, h * w * (std::f64::consts::PI / 2.0).sqrt()]);
        } else {
            p.extend([xc, fwhm, h * LORENTZ_AREA_GUESS * fwhm]);
        }
    }
    p
}

/// Starting values for any model, including multi-peak models with their peak count.
pub fn model_guess(m: &Model, pts: &[(f64, f64)]) -> Vec<f64> {
    if !m.kind.multi_peak() {
        return initial_guess(m.kind, pts);
    }
    let mut s = pts.to_vec();
    s.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (xs, ys): (Vec<f64>, Vec<f64>) = s.into_iter().unzip();
    multi_peak_guess(m.kind, &xs, &ys, m.peaks)
}

struct Peak {
    y0: f64,
    xc: f64,
    width: f64,
    height: f64,
    area: f64,
}

fn peak_pos(xs: &[f64], ys: &[f64]) -> Peak {
    let n = ys.len();
    let mut sorted = ys.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let median = sorted[n / 2];
    let (imax, imin) = (argmax(ys, 1.0), argmax(ys, -1.0));
    let up = (ys[imax] - median).abs() >= (median - ys[imin]).abs();
    let (ip, y0) = if up { (imax, sorted[0]) } else { (imin, sorted[n - 1]) };
    let h = ys[ip] - y0;
    let half = y0 + h / 2.0;
    let side = |range: &mut dyn Iterator<Item = usize>| -> f64 {
        for i in range {
            if (ys[i] - half) * h.signum() <= 0.0 {
                return xs[i];
            }
        }
        f64::NAN
    };
    let left = side(&mut (0..ip).rev());
    let right = side(&mut (ip + 1..n));
    let xr = xs[n - 1] - xs[0];
    let width = match (left.is_nan(), right.is_nan()) {
        (false, false) => right - left,
        (false, true) => 2.0 * (xs[ip] - left),
        (true, false) => 2.0 * (right - xs[ip]),
        _ => xr / 4.0,
    }
    .abs()
    .max(xr * 1e-4);
    let area: f64 = (1..n).map(|i| (xs[i] - xs[i - 1]) * ((ys[i] + ys[i - 1]) / 2.0 - y0)).sum();
    Peak { y0, xc: xs[ip], width, height: h, area }
}

fn argmax(v: &[f64], sign: f64) -> usize {
    (0..v.len()).max_by(|&a, &b| (v[a] * sign).total_cmp(&(v[b] * sign))).unwrap_or(0)
}

fn crossing(xs: &[f64], ys: &[f64], level: f64) -> Option<f64> {
    (1..xs.len()).find_map(|i| {
        let (a, b) = (ys[i - 1] - level, ys[i] - level);
        (a * b <= 0.0 && a != b).then(|| xs[i - 1] + a / (a - b) * (xs[i] - xs[i - 1]))
    })
}

/// `get_exponent_cuv`: offset from the tail, then a log-linear fit. Returns (y0, k, A).
fn exponent_guess(xs: &[f64], ys: &[f64]) -> (f64, f64, f64) {
    let n = ys.len();
    let rising_tail = (ys[n - 1] - ys[0]).abs();
    // offset slightly beyond the flattest end
    let decays = (ys[0] - ys[n - 1]).abs() > 0.0 && (ys[n - 1] - ys[n / 2]).abs() < (ys[n / 2] - ys[0]).abs();
    let end = if decays { ys[n - 1] } else { ys[0] };
    let sign = if ys.iter().map(|y| y - end).sum::<f64>() >= 0.0 { 1.0 } else { -1.0 };
    let y0 = end - sign * rising_tail * 0.01;
    let (lx, ly): (Vec<f64>, Vec<f64>) =
        xs.iter().zip(ys).filter(|(_, y)| (*y - y0) * sign > 0.0).map(|(x, y)| (*x, ((y - y0) * sign).ln())).unzip();
    match polyfit(&lx, &ly, 1) {
        Some(c) if lx.len() >= 2 && c[1] != 0.0 => (y0, c[1], sign * c[0].exp()),
        _ => (y0, -1.0, sign),
    }
}

/// Least-squares polynomial coefficients (lowest order first).
pub fn polyfit(xs: &[f64], ys: &[f64], order: usize) -> Option<Vec<f64>> {
    let m = order + 1;
    if xs.len() < m {
        return None;
    }
    let mut a = vec![vec![0.0; m]; m];
    let mut b = vec![0.0; m];
    for (&x, &y) in xs.iter().zip(ys) {
        let pw: Vec<f64> = (0..m).map(|k| x.powi(k as i32)).collect();
        for i in 0..m {
            b[i] += pw[i] * y;
            for j in 0..m {
                a[i][j] += pw[i] * pw[j];
            }
        }
    }
    solve(a, b)
}

pub(crate) fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() < 1e-300 {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in c + 1..n {
            let f = a[r][c] / a[c][c];
            for k in c..n {
                a[r][k] -= f * a[c][k];
            }
            b[r] -= f * b[c];
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let s: f64 = (r + 1..n).map(|k| a[r][k] * x[k]).sum();
        x[r] = (b[r] - s) / a[r][r];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

pub(crate) fn invert(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    let mut cols = Vec::with_capacity(n);
    for i in 0..n {
        let mut e = vec![0.0; n];
        e[i] = 1.0;
        cols.push(solve(a.to_vec(), e)?);
    }
    Some((0..n).map(|r| (0..n).map(|c| cols[c][r]).collect()).collect())
}

/// A model curve y = f(p, x).
pub type CurveFn<'a> = &'a dyn Fn(&[f64], f64) -> f64;

fn ssr(m: &Model, p: &[f64], pts: &[(f64, f64)]) -> f64 {
    ssr_fn(&|p, x| m.f(p, x), p, pts)
}

fn ssr_fn(f: CurveFn, p: &[f64], pts: &[(f64, f64)]) -> f64 {
    pts.iter().map(|&(x, y)| (y - f(p, x)).powi(2)).sum()
}

fn jacobian(m: &Model, p: &[f64], pts: &[(f64, f64)]) -> Vec<Vec<f64>> {
    jacobian_fn(&|p, x| m.f(p, x), p, pts)
}

fn jacobian_fn(f: CurveFn, p: &[f64], pts: &[(f64, f64)]) -> Vec<Vec<f64>> {
    let mut j = vec![vec![0.0; p.len()]; pts.len()];
    for k in 0..p.len() {
        let h = (p[k].abs() * DERIV_STEP).clamp(MIN_DERIV_STEP, MAX_DERIV_STEP);
        let h = if p[k] == 0.0 { DERIV_STEP * DERIV_STEP } else { h };
        let mut hi = p.to_vec();
        let mut lo = p.to_vec();
        hi[k] += h;
        lo[k] -= h;
        for (i, &(x, _)) in pts.iter().enumerate() {
            j[i][k] = (f(&hi, x) - f(&lo, x)) / (2.0 * h);
        }
    }
    j
}

fn normal(j: &[Vec<f64>], r: &[f64], np: usize) -> (Vec<Vec<f64>>, Vec<f64>) {
    let mut a = vec![vec![0.0; np]; np];
    let mut g = vec![0.0; np];
    for (row, &ri) in j.iter().zip(r) {
        for i in 0..np {
            g[i] += row[i] * ri;
            for k in 0..np {
                a[i][k] += row[i] * row[k];
            }
        }
    }
    (a, g)
}

/// Levenberg–Marquardt least squares.
pub fn fit(m: &Model, pts: &[(f64, f64)], start: Option<Vec<f64>>) -> Result<FitResult, String> {
    let np = m.names.len();
    let pts: Vec<(f64, f64)> = pts.iter().copied().filter(|(x, y)| x.is_finite() && y.is_finite()).collect();
    if pts.len() < np.max(1) {
        return Err(format!("Need at least {} data points, have {}", np.max(1), pts.len()));
    }
    let mut p = start.unwrap_or_else(|| model_guess(m, &pts));
    if p.len() != np {
        p = vec![1.0; np];
    }
    let positive = m.positive();
    let clamp = |p: &mut Vec<f64>| {
        for &i in &positive {
            if p[i] <= 0.0 {
                p[i] = 1e-12_f64.max(p[i].abs());
            }
        }
    };
    clamp(&mut p);
    let (p, s, iter, status) = lm_core(&|p, x| m.f(p, x), p, &clamp, &pts, MAX_ITERATIONS)?;
    Ok(finish(m, &pts, p, s, iter, status))
}

/// The Levenberg–Marquardt loop for any curve; `clamp` keeps the
/// parameters inside their bounds after every step. Returns (parameters, SSR, iterations, status).
pub fn lm_core(
    f: CurveFn,
    mut p: Vec<f64>,
    clamp: &dyn Fn(&mut Vec<f64>),
    pts: &[(f64, f64)],
    max_iter: usize,
) -> Result<(Vec<f64>, f64, usize, String), String> {
    let np = p.len();
    let mut s = ssr_fn(f, &p, pts);
    if !s.is_finite() {
        return Err("The function can't be evaluated at the starting values".into());
    }
    let mut lambda = LAMBDA_START;
    let mut status = "Fit did not converge - reason unknown.".to_string();
    let mut iter = 0;
    let mut converged = false;
    'outer: while iter < max_iter {
        iter += 1;
        let j = jacobian_fn(f, &p, pts);
        let r: Vec<f64> = pts.iter().map(|&(x, y)| y - f(&p, x)).collect();
        let (a, g) = normal(&j, &r, np);
        let mut failed = 0;
        loop {
            let mut damped = a.clone();
            for i in 0..np {
                damped[i][i] *= 1.0 + lambda;
                if damped[i][i] == 0.0 {
                    damped[i][i] = lambda;
                }
            }
            let step = solve(damped, g.clone());
            let mut trial = p.clone();
            if let Some(d) = &step {
                for i in 0..np {
                    trial[i] += d[i];
                }
            }
            clamp(&mut trial);
            let s_new = if step.is_some() { ssr_fn(f, &trial, pts) } else { f64::INFINITY };
            // a step is accepted only when chi² strictly drops
            if s_new.is_finite() && s_new < s {
                lambda *= LAMBDA_DOWN;
                let total = s + s_new;
                let rel = if total == 0.0 { 0.0 } else { (s_new - s).abs() / total };
                p = trial;
                s = s_new;
                if rel < TOLERANCE {
                    converged = true;
                    status = "Fit converged. Chi-Sqr tolerance value of 1E-9 was reached.".into();
                    break 'outer;
                }
                break;
            }
            lambda *= LAMBDA_UP;
            failed += 1;
            if failed >= MAX_FAILED_STEPS || lambda >= LAMBDA_LIMIT {
                converged = true;
                status = "Fit converged. Chi-Sqr could not be reduced further.".into();
                break 'outer;
            }
        }
    }
    if !converged {
        status = format!("Maximum number of iterations ({max_iter}) reached.");
    }
    Ok((p, s, iter, status))
}

/// One parameter of a bounded fit; `lo == hi` keeps it fixed.
#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub value: f64,
    pub lo: f64,
    pub hi: f64,
}

impl Param {
    pub fn within(value: f64, lo: f64, hi: f64) -> Self {
        Param { value: value.clamp(lo, hi), lo, hi }
    }
    pub fn fixed(value: f64) -> Self {
        Param { value, lo: value, hi: value }
    }
    fn varies(&self) -> bool {
        self.hi > self.lo
    }
}

/// Result of a bounded fit, with the numbers lmfit reports (R², reduced χ², AIC, BIC).
#[derive(Clone, Debug)]
pub struct Bounded {
    pub values: Vec<f64>,
    /// Standard errors (NaN for fixed parameters), scaled with the reduced χ².
    pub errors: Vec<f64>,
    /// Covariance between parameters i and j (0 for fixed ones), scaled with the reduced χ².
    pub covar: Vec<Vec<f64>>,
    pub n: usize,
    pub nvary: usize,
    pub r2: f64,
    pub redchi: f64,
    pub aic: f64,
    pub bic: f64,
    pub iterations: usize,
    pub status: String,
}

/// Fits f to the points with box bounds; fixed parameters are left out of the fit.
pub fn fit_bounded(f: CurveFn, params: &[Param], pts: &[(f64, f64)], max_iter: usize) -> Result<Bounded, String> {
    let pts: Vec<(f64, f64)> = pts.iter().copied().filter(|(x, y)| x.is_finite() && y.is_finite()).collect();
    let free: Vec<usize> = (0..params.len()).filter(|&i| params[i].varies()).collect();
    if pts.len() <= free.len() {
        return Err(format!("Need more than {} data points, have {}", free.len(), pts.len()));
    }
    let full = |q: &[f64]| -> Vec<f64> {
        let mut p: Vec<f64> = params.iter().map(|p| p.value).collect();
        for (k, &i) in free.iter().enumerate() {
            p[i] = q[k];
        }
        p
    };
    let g = |q: &[f64], x: f64| f(&full(q), x);
    let clamp = |q: &mut Vec<f64>| {
        for (k, &i) in free.iter().enumerate() {
            q[k] = q[k].clamp(params[i].lo, params[i].hi);
        }
    };
    let q0: Vec<f64> = free.iter().map(|&i| params[i].value).collect();
    let (q, s, iterations, status) = lm_core(&g, q0, &clamp, &pts, max_iter)?;
    let (n, nv) = (pts.len(), free.len());
    let redchi = s / (n - nv) as f64;
    let j = jacobian_fn(&g, &q, &pts);
    let (a, _) = normal(&j, &vec![0.0; n], nv);
    let cov_free = invert(&a);
    let mut covar = vec![vec![0.0; params.len()]; params.len()];
    let mut errors = vec![f64::NAN; params.len()];
    if let Some(c) = cov_free {
        for (a_, &i) in free.iter().enumerate() {
            for (b_, &k) in free.iter().enumerate() {
                covar[i][k] = c[a_][b_] * redchi;
            }
            errors[i] = covar[i][i].abs().sqrt();
        }
    }
    let ymean = pts.iter().map(|p| p.1).sum::<f64>() / n as f64;
    let sst: f64 = pts.iter().map(|p| (p.1 - ymean).powi(2)).sum();
    let nf = n as f64;
    Ok(Bounded {
        values: full(&q),
        errors,
        covar,
        n,
        nvary: nv,
        r2: if sst > 0.0 { 1.0 - s / sst } else { f64::NAN },
        redchi,
        aic: nf * (s / nf).ln() + 2.0 * nv as f64,
        bic: nf * (s / nf).ln() + nf.ln() * nv as f64,
        iterations,
        status,
    })
}

fn finish(m: &Model, pts: &[(f64, f64)], p: Vec<f64>, s: f64, iter: usize, status: String) -> FitResult {
    let n = pts.len();
    let np = p.len();
    let dof = n.saturating_sub(np).max(1) as f64;
    let red = s / dof;
    let j = jacobian(m, &p, pts);
    let r = vec![0.0; n];
    let (a, _) = normal(&j, &r, np);
    let errors = match invert(&a) {
        Some(c) => (0..np).map(|i| (c[i][i].abs() * red).sqrt()).collect(),
        None => vec![f64::NAN; np],
    };
    let ymean = pts.iter().map(|q| q.1).sum::<f64>() / n as f64;
    let sst: f64 = pts.iter().map(|q| (q.1 - ymean).powi(2)).sum();
    let r2 = if sst > 0.0 { 1.0 - s / sst } else { f64::NAN };
    let adj = if n > np { 1.0 - (1.0 - r2) * (n as f64 - 1.0) / dof } else { f64::NAN };
    let (xmin, xmax) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.0), b.max(q.0)));
    let curve = (0..FIT_CURVE_POINTS)
        .map(|i| {
            let x = xmin + (xmax - xmin) * i as f64 / (FIT_CURVE_POINTS - 1) as f64;
            (x, m.f(&p, x))
        })
        .collect();
    let derived = derived(m.kind, &p);
    FitResult {
        names: m.names.clone(),
        values: p,
        errors,
        n,
        ssr: s,
        reduced_chisq: red,
        r2,
        adj_r2: adj,
        iterations: iter,
        status,
        derived,
        curve,
        formula: m.formula.clone(),
        func_name: m.kind.name().into(),
    }
}

/// `[Derived Parameters]` sections of the FDF files.
fn derived(kind: FuncKind, p: &[f64]) -> Vec<(String, f64)> {
    use std::f64::consts::{LN_2, PI};
    match kind {
        FuncKind::Line => vec![("xintercept".into(), -p[0] / p[1])],
        FuncKind::Gauss => vec![
            ("sigma".into(), p[2] / 2.0),
            ("FWHM".into(), (2.0 * LN_2).sqrt() * p[2]),
            ("Height".into(), p[3] / (p[2] * (PI / 2.0).sqrt())),
        ],
        FuncKind::Lorentz => vec![("H".into(), 2.0 * p[3] / (PI * p[2]))],
        FuncKind::ExpDec1 => vec![("k".into(), 1.0 / p[2]), ("tau".into(), p[2] * LN_2)],
        FuncKind::ExpGro1 => vec![("k".into(), 1.0 / p[2]), ("Td".into(), p[2] * LN_2)],
        FuncKind::MultiGauss => p[1..]
            .chunks(3)
            .enumerate()
            .flat_map(|(i, q)| {
                [
                    (format!("FWHM_{}", i + 1), (2.0 * LN_2).sqrt() * q[1]),
                    (format!("Height_{}", i + 1), q[2] / (q[1] * (PI / 2.0).sqrt())),
                ]
            })
            .collect(),
        FuncKind::MultiLorentz => {
            p[1..].chunks(3).enumerate().map(|(i, q)| (format!("Height_{}", i + 1), 2.0 * q[2] / (PI * q[1]))).collect()
        }
        _ => vec![],
    }
}

/// Closed-form fit for linear/polynomial functions (Analysis > Fitting > Linear / Polynomial Fit).
pub fn linear_fit(kind: FuncKind, pts: &[(f64, f64)]) -> Result<FitResult, String> {
    let order = kind.linear().ok_or("not a linear model")?;
    let (xs, ys): (Vec<f64>, Vec<f64>) = pts.iter().copied().unzip();
    let c = polyfit(&xs, &ys, order).ok_or(format!("Need at least {} distinct points", order + 1))?;
    let m = Model::builtin(kind);
    let s = ssr(&m, &c, pts);
    let mut res = finish(&m, pts, c, s, 1, "Linear least squares (exact solution).".into());
    if kind == FuncKind::Line {
        res.names = vec!["Intercept".into(), "Slope".into()];
        let n = xs.len() as f64;
        let (mx, my) = (xs.iter().sum::<f64>() / n, ys.iter().sum::<f64>() / n);
        let sxy: f64 = xs.iter().zip(&ys).map(|(x, y)| (x - mx) * (y - my)).sum();
        let sxx: f64 = xs.iter().map(|x| (x - mx).powi(2)).sum();
        let syy: f64 = ys.iter().map(|y| (y - my).powi(2)).sum();
        res.derived.insert(0, ("Pearson's r".into(), sxy / (sxx * syy).sqrt()));
    }
    Ok(res)
}

pub struct Stats {
    pub n: usize,
    pub mean: f64,
    pub sd: f64,
    pub sem: f64,
    pub sum: f64,
    pub min: f64,
    pub median: f64,
    pub max: f64,
}

/// colstats.OXF outputs (MECHANICS.md, Statistics on columns).
pub fn stats(v: &[f64]) -> Stats {
    let n = v.len();
    let sum: f64 = v.iter().sum();
    let mean = if n > 0 { sum / n as f64 } else { f64::NAN };
    let var = if n > 1 { v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64 } else { f64::NAN };
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let median = if n == 0 {
        f64::NAN
    } else if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) / 2.0
    };
    Stats {
        n,
        mean,
        sd: var.sqrt(),
        sem: var.sqrt() / (n as f64).sqrt(),
        sum,
        min: s.first().copied().unwrap_or(f64::NAN),
        median,
        max: s.last().copied().unwrap_or(f64::NAN),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauss_recovers_parameters() {
        let truth = [1.0, 5.0, 2.0, 10.0];
        let m = Model::builtin(FuncKind::Gauss);
        let pts: Vec<(f64, f64)> = (0..60).map(|i| i as f64 * 0.2).map(|x| (x, m.f(&truth, x))).collect();
        let r = fit(&m, &pts, None).unwrap();
        for (a, b) in r.values.iter().zip(truth) {
            assert!((a - b).abs() < 1e-4, "{:?}", r.values);
        }
    }

    #[test]
    fn expdec_recovers_parameters() {
        let truth = [2.0, 100.0, 0.5];
        let m = Model::builtin(FuncKind::ExpDec1);
        let pts: Vec<(f64, f64)> = (0..50).map(|i| i as f64 * 0.05).map(|x| (x, m.f(&truth, x))).collect();
        let r = fit(&m, &pts, None).unwrap();
        for (a, b) in r.values.iter().zip(truth) {
            assert!((a - b).abs() < 1e-3, "{:?}", r.values);
        }
    }

    #[test]
    fn line_fit() {
        let pts = vec![(1.0, 3.0), (2.0, 5.0), (3.0, 7.0)];
        let r = linear_fit(FuncKind::Line, &pts).unwrap();
        assert!((r.values[0] - 1.0).abs() < 1e-9 && (r.values[1] - 2.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod sample_tests {
    use super::*;

    /// Fits sample files when PLOTWERK_SAMPLES points at a folder with them (skipped otherwise).
    #[test]
    fn sample_files() {
        let Ok(dir) = std::env::var("PLOTWERK_SAMPLES") else { return };
        for (file, col, kind) in [
            ("Gaussian.dat", 1, FuncKind::Gauss),
            ("Lorentzian.dat", 1, FuncKind::Lorentz),
            ("Exponential Decay.dat", 1, FuncKind::ExpDec1),
            ("Exponential Decay.dat", 3, FuncKind::ExpDec2),
            ("Exponential Growth.dat", 1, FuncKind::ExpGro1),
            ("Linear Fit.dat", 1, FuncKind::Line),
        ] {
            let Ok(text) = std::fs::read_to_string(format!("{dir}/{file}")) else { continue };
            let wb = crate::data::import_ascii("t", &text).unwrap();
            let pts = wb.xy(col);
            let r = fit(&Model::builtin(kind), &pts, None).unwrap();
            println!(
                "{file} [{col}] {}: {:?} ± {:?} R2={:.5} iter={} {}",
                kind.name(),
                r.values,
                r.errors,
                r.r2,
                r.iterations,
                r.status
            );
            assert!(r.r2 > 0.8, "{file}: poor fit");
        }
    }
}

#[cfg(test)]
mod multi_tests {
    use super::*;

    #[test]
    fn two_gauss_peaks() {
        let truth = [0.5, 3.0, 0.8, 4.0, 7.0, 1.2, 9.0];
        let m = Model::multi(FuncKind::MultiGauss, 2);
        let pts: Vec<(f64, f64)> = (0..200).map(|i| i as f64 * 0.05).map(|x| (x, m.f(&truth, x))).collect();
        let r = fit(&m, &pts, None).unwrap();
        for (a, b) in r.values.iter().zip(truth) {
            assert!((a - b).abs() < 1e-3, "{:?}", r.values);
        }
    }

    #[test]
    fn three_lorentz_peaks() {
        let truth = [1.0, 2.0, 0.5, 3.0, 5.0, 0.8, 6.0, 8.0, 0.4, 2.0];
        let m = Model::multi(FuncKind::MultiLorentz, 3);
        let pts: Vec<(f64, f64)> = (0..300).map(|i| i as f64 * 0.033).map(|x| (x, m.f(&truth, x))).collect();
        let r = fit(&m, &pts, None).unwrap();
        assert!(r.r2 > 0.9999, "{:?} r2={}", r.values, r.r2);
    }
}

#[cfg(test)]
mod spectra_tests {
    use super::*;

    /// Two-peak fit of every file in PLOTWERK_SPECTRA (skipped when not set).
    #[test]
    fn folder_two_peaks() {
        let Ok(dir) = std::env::var("PLOTWERK_SPECTRA") else { return };
        let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).collect();
        files.sort();
        let m = Model::multi(FuncKind::MultiGauss, 2);
        for f in files {
            let wb = crate::data::import_ascii("t", &std::fs::read_to_string(&f).unwrap()).unwrap();
            let r = fit(&m, &wb.xy(1), None).unwrap();
            println!("{:?}: xc1={:.2} xc2={:.2} R2={:.5}", f.file_name().unwrap(), r.values[1], r.values[4], r.r2);
            assert!(r.r2 > 0.99);
        }
    }
}
