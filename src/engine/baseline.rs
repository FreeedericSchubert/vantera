//! Baseline estimation. Every method returns the baseline on the input x grid; the caller keeps
//! raw, baseline and corrected data side by side (nothing is overwritten).
//!
//! Sources: asymmetric least squares — Eilers & Boelens, "Baseline Correction with Asymmetric
//! Least Squares Smoothing" (2005); airPLS — Zhang, Chen & Liang, Analyst 135 (2010) 1138;
//! Shirley — D. A. Shirley, Phys. Rev. B 5 (1972) 4709 (iterative form).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Baseline {
    None,
    /// Polynomial of the given order through the points inside `regions` (x ranges with no
    /// peaks); with no regions, through every point with iterative clipping of points above the
    /// fit ("modified polyfit", which follows the lower envelope).
    Polynomial { order: usize, regions: Vec<(f64, f64)> },
    /// Asymmetric least squares: smoothness λ, asymmetry p (0.001…0.1), iterations.
    Als { lambda: f64, p: f64, iterations: usize },
    /// Adaptive iteratively reweighted penalized least squares: smoothness λ, iterations.
    AirPls { lambda: f64, iterations: usize },
    /// Natural cubic spline through anchor points; each anchor takes the mean of the data within
    /// ±`half_width` of its x.
    Spline { anchors: Vec<f64>, half_width: f64 },
    /// Straight line segments between anchor points (same averaging as Spline).
    Anchors { anchors: Vec<f64>, half_width: f64 },
    /// Iterative Shirley step background between the first and last point (XPS).
    Shirley { iterations: usize },
    /// Tougaard background, universal cross-section with parameter C in eV² (XPS; see xps.rs).
    Tougaard { c: f64 },
}

impl Baseline {
    pub fn name(&self) -> &'static str {
        match self {
            Baseline::None => "none",
            Baseline::Polynomial { .. } => "polynomial",
            Baseline::Als { .. } => "ALS",
            Baseline::AirPls { .. } => "airPLS",
            Baseline::Spline { .. } => "spline",
            Baseline::Anchors { .. } => "anchor points",
            Baseline::Shirley { .. } => "Shirley",
            Baseline::Tougaard { .. } => "Tougaard",
        }
    }

    pub fn compute(&self, x: &[f64], y: &[f64]) -> Result<Vec<f64>, String> {
        let n = y.len();
        if x.len() != n {
            return Err("x and y have different lengths".into());
        }
        if n == 0 {
            return Ok(vec![]);
        }
        match self {
            Baseline::None => Ok(vec![0.0; n]),
            Baseline::Polynomial { order, regions } => polynomial(x, y, *order, regions),
            Baseline::Als { lambda, p, iterations } => als(y, *lambda, *p, *iterations),
            Baseline::AirPls { lambda, iterations } => airpls(y, *lambda, *iterations),
            Baseline::Spline { anchors, half_width } => {
                let pts = anchor_points(x, y, anchors, *half_width)?;
                Ok(natural_spline(&pts, x))
            }
            Baseline::Anchors { anchors, half_width } => {
                let pts = anchor_points(x, y, anchors, *half_width)?;
                Ok(x.iter().map(|&xi| linear_interp(&pts, xi)).collect())
            }
            Baseline::Shirley { iterations } => Ok(shirley(x, y, *iterations)),
            Baseline::Tougaard { c } => {
                if !(*c > 0.0) {
                    return Err("Tougaard background: C must be positive".into());
                }
                Ok(super::xps::tougaard(x, y, *c))
            }
        }
    }
}

fn polynomial(x: &[f64], y: &[f64], order: usize, regions: &[(f64, f64)]) -> Result<Vec<f64>, String> {
    let eval = |c: &[f64], xi: f64| c.iter().rev().fold(0.0, |acc, &k| acc * xi + k);
    let coef = if regions.is_empty() {
        let mut target = y.to_vec();
        let mut c = vec![];
        for _ in 0..100 {
            c = crate::fit::polyfit(x, &target, order).ok_or("polynomial baseline: singular fit")?;
            let mut changed = 0.0;
            for i in 0..y.len() {
                let b = eval(&c, x[i]);
                if target[i] > b {
                    changed += target[i] - b;
                    target[i] = b;
                }
            }
            if changed <= 1e-9 * y.iter().map(|v| v.abs()).sum::<f64>().max(1e-300) {
                break;
            }
        }
        c
    } else {
        let (mut xs, mut ys) = (vec![], vec![]);
        for i in 0..x.len() {
            if regions.iter().any(|&(a, b)| x[i] >= a.min(b) && x[i] <= a.max(b)) {
                xs.push(x[i]);
                ys.push(y[i]);
            }
        }
        if xs.len() <= order {
            return Err(format!("polynomial baseline: {} points in the regions for order {order}", xs.len()));
        }
        crate::fit::polyfit(&xs, &ys, order).ok_or("polynomial baseline: singular fit")?
    };
    Ok(x.iter().map(|&xi| eval(&coef, xi)).collect())
}

/// Solve (diag(w) + λ·DᵀD) z = w·y, D the `d`-th order difference matrix, by banded Cholesky.
pub fn whittaker(y: &[f64], w: &[f64], lambda: f64, d: usize) -> Result<Vec<f64>, String> {
    let n = y.len();
    if n <= d {
        return Ok(y.to_vec());
    }
    // difference stencil
    let mut st = vec![1.0];
    for _ in 0..d {
        let mut nx = vec![0.0; st.len() + 1];
        for (i, &s) in st.iter().enumerate() {
            nx[i] -= s;
            nx[i + 1] += s;
        }
        st = nx;
    }
    // band storage: a[i][k] = A[i][i+k], k = 0..=d
    let mut a = vec![vec![0.0; d + 1]; n];
    for r in 0..n - d {
        for p in 0..=d {
            for q in p..=d {
                a[r + p][q - p] += lambda * st[p] * st[q];
            }
        }
    }
    for i in 0..n {
        a[i][0] += w[i];
    }
    // Cholesky A = LLᵀ stored as Uᵀ in the same band (u[i][k] = U[i][i+k])
    for i in 0..n {
        for k in 0..=d.min(n - 1 - i) {
            let mut s = a[i][k];
            for m in 1..=d.min(i) {
                if k + m <= d {
                    s -= a[i - m][m] * a[i - m][m + k];
                }
            }
            if k == 0 {
                if s <= 0.0 {
                    return Err("baseline: matrix not positive definite (λ or weights too small)".into());
                }
                a[i][0] = s.sqrt();
            } else {
                a[i][k] = s / a[i][0];
            }
        }
    }
    // Uᵀ z' = w y ; U z = z'
    let mut z: Vec<f64> = (0..n).map(|i| w[i] * y[i]).collect();
    for i in 0..n {
        let mut s = z[i];
        for m in 1..=d.min(i) {
            s -= a[i - m][m] * z[i - m];
        }
        z[i] = s / a[i][0];
    }
    for i in (0..n).rev() {
        let mut s = z[i];
        for k in 1..=d.min(n - 1 - i) {
            s -= a[i][k] * z[i + k];
        }
        z[i] = s / a[i][0];
    }
    Ok(z)
}

fn als(y: &[f64], lambda: f64, p: f64, iterations: usize) -> Result<Vec<f64>, String> {
    if !(0.0..1.0).contains(&p) || lambda <= 0.0 {
        return Err("ALS: need λ > 0 and 0 ≤ p < 1".into());
    }
    let mut w = vec![1.0; y.len()];
    let mut z = y.to_vec();
    for _ in 0..iterations.max(1) {
        z = whittaker(y, &w, lambda, 2)?;
        let nw: Vec<f64> = y.iter().zip(&z).map(|(&yi, &zi)| if yi > zi { p } else { 1.0 - p }).collect();
        if nw == w {
            break;
        }
        w = nw;
    }
    Ok(z)
}

fn airpls(y: &[f64], lambda: f64, iterations: usize) -> Result<Vec<f64>, String> {
    let n = y.len();
    let mut w = vec![1.0; n];
    let total: f64 = y.iter().map(|v| v.abs()).sum();
    let mut z = y.to_vec();
    for t in 1..=iterations.max(1) {
        z = whittaker(y, &w, lambda, 2)?; // 2nd-order penalty (as pybaselines); 1st order flattens curved backgrounds
        let d: Vec<f64> = y.iter().zip(&z).map(|(a, b)| a - b).collect();
        let dssn: f64 = d.iter().filter(|&&v| v < 0.0).map(|v| v.abs()).sum();
        if dssn < 0.001 * total || dssn == 0.0 {
            break;
        }
        let mut maxneg = 0.0f64;
        for i in 0..n {
            if d[i] >= 0.0 {
                w[i] = 0.0;
            } else {
                w[i] = (t as f64 * d[i].abs() / dssn).exp();
                maxneg = maxneg.max(d[i].abs());
            }
        }
        let edge = (t as f64 * maxneg / dssn).exp();
        w[0] = edge;
        w[n - 1] = edge;
    }
    Ok(z)
}

fn anchor_points(x: &[f64], y: &[f64], anchors: &[f64], half: f64) -> Result<Vec<(f64, f64)>, String> {
    let mut pts = vec![];
    for &a in anchors {
        let near: Vec<f64> = x.iter().zip(y).filter(|(xi, _)| (**xi - a).abs() <= half.max(0.0)).map(|(_, &yi)| yi).collect();
        let v = if near.is_empty() {
            // nearest point
            let i = (0..x.len()).min_by(|&i, &j| (x[i] - a).abs().total_cmp(&(x[j] - a).abs())).unwrap();
            y[i]
        } else {
            near.iter().sum::<f64>() / near.len() as f64
        };
        pts.push((a, v));
    }
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    pts.dedup_by(|a, b| a.0 == b.0);
    if pts.len() < 2 {
        return Err("anchor baseline: need at least two anchor points".into());
    }
    Ok(pts)
}

pub fn linear_interp(pts: &[(f64, f64)], x: f64) -> f64 {
    let n = pts.len();
    let k = if x <= pts[0].0 {
        0
    } else if x >= pts[n - 1].0 {
        n - 2
    } else {
        pts.partition_point(|p| p.0 <= x).saturating_sub(1).min(n - 2)
    };
    let ((x0, y0), (x1, y1)) = (pts[k], pts[k + 1]);
    y0 + (y1 - y0) * (x - x0) / (x1 - x0)
}

/// Natural cubic spline through sorted points, evaluated at `xs` (linear outside the range).
pub fn natural_spline(pts: &[(f64, f64)], xs: &[f64]) -> Vec<f64> {
    let n = pts.len();
    if n < 3 {
        return xs.iter().map(|&x| linear_interp(pts, x)).collect();
    }
    let h: Vec<f64> = (0..n - 1).map(|i| pts[i + 1].0 - pts[i].0).collect();
    // tridiagonal system for second derivatives m (m0 = m_{n-1} = 0)
    let mut diag = vec![0.0; n];
    let mut rhs = vec![0.0; n];
    let mut up = vec![0.0; n];
    for i in 1..n - 1 {
        diag[i] = 2.0 * (h[i - 1] + h[i]);
        up[i] = h[i];
        rhs[i] = 6.0 * ((pts[i + 1].1 - pts[i].1) / h[i] - (pts[i].1 - pts[i - 1].1) / h[i - 1]);
    }
    let mut m = vec![0.0; n];
    // Thomas algorithm on rows 1..n-2
    let mut c = vec![0.0; n];
    let mut d = vec![0.0; n];
    for i in 1..n - 1 {
        let lower = if i > 1 { h[i - 1] } else { 0.0 };
        let den = diag[i] - lower * c[i - 1];
        c[i] = up[i] / den;
        d[i] = (rhs[i] - lower * d[i - 1]) / den;
    }
    for i in (1..n - 1).rev() {
        m[i] = d[i] - if i + 1 < n - 1 { c[i] * m[i + 1] } else { 0.0 };
    }
    xs.iter()
        .map(|&x| {
            if x <= pts[0].0 || x >= pts[n - 1].0 {
                return linear_interp(pts, x);
            }
            let k = pts.partition_point(|p| p.0 <= x).saturating_sub(1).min(n - 2);
            let (x0, x1) = (pts[k].0, pts[k + 1].0);
            let (a, b) = ((x1 - x) / h[k], (x - x0) / h[k]);
            a * pts[k].1 + b * pts[k + 1].1 + ((a * a * a - a) * m[k] + (b * b * b - b) * m[k + 1]) * h[k] * h[k] / 6.0
        })
        .collect()
}

/// Iterative Shirley background: B_i = y_end + (y_start − y_end)·Q_i/Q_0 with Q_i the area of
/// (y − B) from x_i to the last point. Works for either x direction.
pub fn shirley(x: &[f64], y: &[f64], iterations: usize) -> Vec<f64> {
    let n = y.len();
    if n < 3 {
        return y.to_vec();
    }
    let (ys, ye) = (y[0], y[n - 1]);
    let mut b: Vec<f64> = vec![ye; n];
    for _ in 0..iterations.max(1) {
        let mut q = vec![0.0; n];
        for i in (0..n - 1).rev() {
            let s = 0.5 * ((y[i] - b[i]) + (y[i + 1] - b[i + 1])) * (x[i + 1] - x[i]).abs();
            q[i] = q[i + 1] + s;
        }
        if q[0].abs() < 1e-300 {
            break;
        }
        let nb: Vec<f64> = (0..n).map(|i| ye + (ys - ye) * q[i] / q[0]).collect();
        let change = nb.iter().zip(&b).map(|(a, c)| (a - c).abs()).fold(0.0, f64::max);
        b = nb;
        if change < 1e-9 * (ys - ye).abs().max(1e-300) {
            break;
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::peaks::PeakShape;

    fn synthetic() -> (Vec<f64>, Vec<f64>, Vec<f64>) {
        let x: Vec<f64> = (0..600).map(|i| 300.0 + i as f64 * 0.5).collect();
        let base: Vec<f64> = x.iter().map(|&v| 50.0 + 0.05 * (v - 300.0) + 2e-4 * (v - 450.0).powi(2)).collect();
        let y: Vec<f64> = x
            .iter()
            .zip(&base)
            .map(|(&v, &b)| b + PeakShape::Gaussian.eval(&[3000.0, 385.0, 4.0], v) + PeakShape::Gaussian.eval(&[5000.0, 405.0, 5.0], v))
            .collect();
        (x, y, base)
    }

    fn max_err_away_from_peaks(x: &[f64], b: &[f64], truth: &[f64]) -> f64 {
        (0..x.len()).filter(|&i| (x[i] - 395.0).abs() > 40.0).map(|i| (b[i] - truth[i]).abs()).fold(0.0, f64::max)
    }

    #[test]
    fn polynomial_regions_recover_quadratic() {
        let (x, y, truth) = synthetic();
        let b = Baseline::Polynomial { order: 2, regions: vec![(300.0, 350.0), (450.0, 600.0)] }.compute(&x, &y).unwrap();
        assert!(max_err_away_from_peaks(&x, &b, &truth) < 1.0);
    }

    #[test]
    fn als_and_airpls_follow_the_background() {
        let (x, y, truth) = synthetic();
        for m in [Baseline::Als { lambda: 1e5, p: 0.01, iterations: 20 }, Baseline::AirPls { lambda: 1e4, iterations: 15 }] {
            let b = m.compute(&x, &y).unwrap();
            let e = max_err_away_from_peaks(&x, &b, &truth);
            assert!(e < 3.0, "{}: {e}", m.name());
            // under the peaks the baseline must stay well below the peak tops
            let i = x.iter().position(|&v| v >= 405.0).unwrap();
            assert!(b[i] < truth[i] + 60.0, "{}: {}", m.name(), b[i]);
        }
    }

    #[test]
    fn whittaker_with_unit_weights_and_zero_lambda_is_identity() {
        let y = [1.0, 3.0, 2.0, 5.0, 4.0];
        let z = whittaker(&y, &[1.0; 5], 1e-12, 2).unwrap();
        for (a, b) in y.iter().zip(&z) {
            assert!((a - b).abs() < 1e-9);
        }
    }

    #[test]
    fn spline_reproduces_a_line_and_anchors_interpolate() {
        let x: Vec<f64> = (0..100).map(|i| i as f64).collect();
        let y: Vec<f64> = x.iter().map(|v| 3.0 + 0.5 * v).collect();
        let b = Baseline::Spline { anchors: vec![0.0, 30.0, 60.0, 99.0], half_width: 0.0 }.compute(&x, &y).unwrap();
        for i in 0..100 {
            assert!((b[i] - y[i]).abs() < 1e-9);
        }
        let l = Baseline::Anchors { anchors: vec![10.0, 90.0], half_width: 0.0 }.compute(&x, &y).unwrap();
        assert!((l[50] - y[50]).abs() < 1e-9);
    }

    #[test]
    fn shirley_steps_between_end_levels() {
        let x: Vec<f64> = (0..400).map(|i| 225.0 + i as f64 * 0.05).collect();
        // a Gaussian on a step that rises in proportion to the peak area above each x
        let g: Vec<f64> = x.iter().map(|&v| 1000.0 * (-(v - 235.0).powi(2) / 0.5).exp()).collect();
        let mut above = vec![0.0; g.len()];
        for i in (0..g.len() - 1).rev() {
            above[i] = above[i + 1] + 0.5 * (g[i] + g[i + 1]) * 0.05;
        }
        let truth: Vec<f64> = above.iter().map(|a| 160.0 - 60.0 * a / above[0]).collect();
        let y: Vec<f64> = g.iter().zip(&truth).map(|(a, b)| a + b).collect();
        let b = shirley(&x, &y, 50);
        assert!((b[0] - y[0]).abs() < 1e-9 && (b[399] - y[399]).abs() < 1e-9);
        assert!(b.windows(2).all(|w| w[1] >= w[0] - 1e-9), "monotonic step");
        assert!(b.iter().zip(&truth).all(|(a, t)| (a - t).abs() < 0.5), "Shirley fixed point");
    }
}
