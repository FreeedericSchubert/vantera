//! XPS helpers of the Advanced Spectral Fitting Engine.
//!
//! - Binding-energy axis: BE = hν − KE − φ (hν and φ entered by the user) and a charge
//!   correction that shifts the axis so a chosen peak sits at a reference value entered by the
//!   user. Nothing is assumed: no default reference line and no default work function.
//! - Tougaard background with the two-parameter universal cross-section
//!   K(T) = B·T/(C + T²)², C = 1643 eV² (S. Tougaard, Surf. Sci. 216 (1989) 343; Surf. Interface
//!   Anal. 25 (1997) 137). B is not taken from the literature: it is scaled so the background meets
//!   the data at the high-binding-energy end of the window, which is the usual practice.
//! - Spin–orbit doublets: the area ratio of the j = l − ½ to the j = l + ½ component follows the
//!   degeneracies (2j + 1): p 1:2, d 2:3, f 3:4. The splitting is a property of the element and
//!   chemical state and is always entered by hand.
//! - Quantification: atomic % = (Aᵢ/Sᵢ) / Σ(Aⱼ/Sⱼ) with relative sensitivity factors Sᵢ read
//!   from a file the user supplies. There is no built-in sensitivity-factor table.

use std::collections::BTreeMap;

/// Universal Tougaard C parameter in eV² (Tougaard 1989).
pub const TOUGAARD_C: f64 = 1643.0;

/// Binding energy from kinetic energy: BE = hν − KE − φ.
pub fn ke_to_be(ke: &[f64], hv: f64, phi: f64) -> Vec<f64> {
    ke.iter().map(|&k| hv - k - phi).collect()
}

/// Tougaard background on the x grid (binding energy, either order). The inelastic background at
/// BE E comes from the signal at lower BE: Bg(E) = y_low + B·∫_{E' < E} K(E − E')·(y(E') − y_low) dE'
/// with K(T) = T/(C + T²)². y_low is the mean of the 5 lowest-BE points; B is chosen so the
/// background equals the mean of the 5 highest-BE points.
pub fn tougaard(x: &[f64], y: &[f64], c: f64) -> Vec<f64> {
    let n = y.len();
    if n < 3 {
        return y.to_vec();
    }
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&a, &b| x[a].total_cmp(&x[b]));
    let k = 5.min(n / 2).max(1);
    let y_low = idx[..k].iter().map(|&i| y[i]).sum::<f64>() / k as f64;
    let y_high = idx[n - k..].iter().map(|&i| y[i]).sum::<f64>() / k as f64;
    let kern = |t: f64| t / (c + t * t).powi(2);
    // s[m] = ∫ over lower-BE points (sorted order), trapezoid weights
    let mut s = vec![0.0; n];
    for m in 1..n {
        let e = x[idx[m]];
        let mut acc = 0.0;
        for q in 0..m {
            let (a, b) = (idx[q], idx[q + 1]);
            let fa = kern(e - x[a]) * (y[a] - y_low);
            let fb = kern(e - x[b]) * (y[b] - y_low);
            acc += 0.5 * (fa + fb) * (x[b] - x[a]);
        }
        s[m] = acc;
    }
    let s_high = s[n - k..].iter().sum::<f64>() / k as f64;
    let scale = if s_high.abs() > 1e-300 { (y_high - y_low) / s_high } else { 0.0 };
    let mut out = vec![0.0; n];
    for (m, &i) in idx.iter().enumerate() {
        out[i] = y_low + scale * s[m];
    }
    out
}

/// Orbital of a spin–orbit doublet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orbital {
    P,
    D,
    F,
}

impl Orbital {
    pub const ALL: [Orbital; 3] = [Orbital::P, Orbital::D, Orbital::F];

    pub fn name(self) -> &'static str {
        match self {
            Orbital::P => "p",
            Orbital::D => "d",
            Orbital::F => "f",
        }
    }

    fn l(self) -> usize {
        match self {
            Orbital::P => 1,
            Orbital::D => 2,
            Orbital::F => 3,
        }
    }

    /// (j = l + ½, j = l − ½) as text, e.g. ("5/2", "3/2").
    pub fn j_labels(self) -> (String, String) {
        let l = self.l();
        (format!("{}/2", 2 * l + 1), format!("{}/2", 2 * l - 1))
    }

    /// Area of the j = l − ½ line relative to the j = l + ½ line: 2l / (2l + 2).
    pub fn area_ratio(self) -> f64 {
        let l = self.l() as f64;
        2.0 * l / (2.0 * l + 2.0)
    }
}

/// Removes a trailing spin–orbit suffix ("5/2", "3/2", ...) and a chemical-state part after " · "
/// from a peak label: "Mo 3d5/2 · MoS2" → "Mo 3d".
pub fn line_key(label: &str) -> String {
    let base = label.split(" · ").next().unwrap_or(label).trim();
    for j in ["1/2", "3/2", "5/2", "7/2"] {
        if let Some(s) = base.strip_suffix(j) {
            return s.trim().to_string();
        }
    }
    base.to_string()
}

/// Reads relative sensitivity factors: one line per entry, "name<sep>value" with tab, comma or
/// semicolon as the separator; lines starting with # and a header without a number are skipped.
pub fn parse_rsf(text: &str) -> Result<BTreeMap<String, f64>, String> {
    let mut m = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = t.split(['\t', ',', ';']).map(str::trim).collect();
        if parts.len() < 2 {
            return Err(format!("line {}: expected a name and a sensitivity factor", n + 1));
        }
        match parts[1].parse::<f64>() {
            Ok(v) if v > 0.0 && v.is_finite() => {
                m.insert(parts[0].to_string(), v);
            }
            Ok(_) => return Err(format!("line {}: the sensitivity factor must be positive", n + 1)),
            Err(_) if m.is_empty() => continue, // header
            Err(_) => return Err(format!("line {}: '{}' is not a number", n + 1, parts[1])),
        }
    }
    if m.is_empty() {
        return Err("No sensitivity factors found (lines of name and value)".into());
    }
    Ok(m)
}

/// One line of the quantification table.
#[derive(Clone, Debug, PartialEq)]
pub struct QuantRow {
    /// The RSF entry used (a peak label or a line key such as "Mo 3d").
    pub name: String,
    /// Peaks summed into it.
    pub peaks: Vec<String>,
    pub area: f64,
    pub area_se: f64,
    pub rsf: f64,
    pub atomic_pct: f64,
    pub atomic_pct_se: f64,
}

/// Quantification. Each peak is matched to the RSF table by its full label first, else by its line
/// key (all components of that line, e.g. both doublet partners and all chemical states, are
/// summed). Peaks with no entry are returned in the second list and left out of the sum. The SE
/// propagates the area SEs to first order assuming independent areas.
pub fn quantify(peaks: &[(String, f64, f64)], rsf: &BTreeMap<String, f64>) -> (Vec<QuantRow>, Vec<String>) {
    let mut rows: Vec<QuantRow> = vec![];
    let mut missing = vec![];
    for (label, area, se) in peaks {
        let name = if rsf.contains_key(label) {
            label.clone()
        } else {
            let k = line_key(label);
            if rsf.contains_key(&k) {
                k
            } else {
                missing.push(label.clone());
                continue;
            }
        };
        match rows.iter_mut().find(|r| r.name == name) {
            Some(r) => {
                r.peaks.push(label.clone());
                r.area += area;
                r.area_se = (r.area_se.powi(2) + se.powi(2)).sqrt();
            }
            None => rows.push(QuantRow {
                rsf: rsf[&name],
                name,
                peaks: vec![label.clone()],
                area: *area,
                area_se: *se,
                atomic_pct: f64::NAN,
                atomic_pct_se: f64::NAN,
            }),
        }
    }
    let n: Vec<f64> = rows.iter().map(|r| r.area / r.rsf).collect();
    let s: Vec<f64> = rows.iter().map(|r| r.area_se / r.rsf).collect();
    let total: f64 = n.iter().sum();
    if total > 0.0 {
        for i in 0..rows.len() {
            let xi = n[i] / total;
            let mut var = (1.0 - xi).powi(2) * s[i].powi(2);
            for j in 0..rows.len() {
                if j != i {
                    var += xi * xi * s[j].powi(2);
                }
            }
            rows[i].atomic_pct = 100.0 * xi;
            rows[i].atomic_pct_se = 100.0 * var.sqrt() / total;
        }
    }
    (rows, missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::peaks::PeakShape;

    #[test]
    fn orbitals() {
        assert_eq!(Orbital::P.area_ratio(), 0.5);
        assert!((Orbital::D.area_ratio() - 2.0 / 3.0).abs() < 1e-15);
        assert_eq!(Orbital::F.area_ratio(), 0.75);
        assert_eq!(Orbital::D.j_labels(), ("5/2".into(), "3/2".into()));
        assert_eq!(line_key("Mo 3d5/2 · MoS2"), "Mo 3d");
        assert_eq!(line_key("S 2p3/2"), "S 2p");
        assert_eq!(line_key("C 1s"), "C 1s");
        assert!((ke_to_be(&[1000.0], 1500.0, 4.5)[0] - 495.5).abs() < 1e-12);
    }

    #[test]
    fn tougaard_meets_both_ends_and_rises() {
        // a peak at 230 eV on a flat level, with a step built from the Tougaard kernel itself
        let x: Vec<f64> = (0..400).map(|i| 220.0 + i as f64 * 0.05).collect();
        let peak: Vec<f64> = x.iter().map(|&v| PeakShape::Gaussian.eval(&[1000.0, 230.0, 1.2], v)).collect();
        let y: Vec<f64> = peak.iter().map(|p| 100.0 + p).collect();
        let b = tougaard(&x, &y, TOUGAARD_C);
        assert!((b[0] - 100.0).abs() < 1.0);
        let hi = y[395..].iter().sum::<f64>() / 5.0;
        let bh = b[395..].iter().sum::<f64>() / 5.0;
        assert!((hi - bh).abs() < 1e-6 * hi);
        assert!(b.windows(2).all(|w| w[1] >= w[0] - 1e-9), "monotone in BE");
        // reversed order gives the same background
        let (xr, yr): (Vec<f64>, Vec<f64>) = (x.iter().rev().copied().collect(), y.iter().rev().copied().collect());
        let br = tougaard(&xr, &yr, TOUGAARD_C);
        assert!((br[0] - b[399]).abs() < 1e-9);
    }

    /// A synthetic d doublet (test values only) on a Shirley-like step: the tied fit recovers the
    /// 2:3 area ratio exactly and the centres and area of the main line.
    #[test]
    fn tied_doublet_fit() {
        use crate::engine::baseline::Baseline;
        use crate::engine::fitting::{Ctl, FitOptions, ModelSpec, PeakSpec, Tie};
        use crate::engine::pipeline::{self, Settings};
        use crate::engine::preprocess::{Normalize, Preprocess};
        let (c1, split, a1, w) = (229.0, 3.0, 900.0, 1.0);
        let x: Vec<f64> = (0..600).map(|i| 240.0 - i as f64 * 0.03).collect();
        let sig = |v: f64| PeakShape::Gaussian.eval(&[a1, c1, w], v) + PeakShape::Gaussian.eval(&[a1 * 2.0 / 3.0, c1 + split, w], v);
        // step rising to higher BE in proportion to the signal at lower BE
        let total: f64 = x.iter().map(|&v| sig(v)).sum();
        let y: Vec<f64> = x.iter().map(|&e| 50.0 + 40.0 * x.iter().filter(|&&q| q < e).map(|&q| sig(q)).sum::<f64>() / total + sig(e)).collect();
        let mut p1 = PeakSpec::guess(PeakShape::Gaussian, "Mo 3d5/2", 228.8, 300.0, 1.2);
        let mut p2 = PeakSpec::guess(PeakShape::Gaussian, "Mo 3d3/2", 231.8, 200.0, 1.2);
        p2.params[0].tie = Tie::Link { peak: 0, param: 0, factor: Orbital::D.area_ratio(), offset: 0.0 };
        p2.params[1].tie = Tie::Link { peak: 0, param: 1, factor: 1.0, offset: split };
        p2.params[2].tie = Tie::Link { peak: 0, param: 2, factor: 1.0, offset: 0.0 };
        p1.params[0].tie = Tie::Free;
        let s = Settings {
            preprocess: Preprocess { crop: None, spikes: None, smooth: None, normalize: Normalize::None, norm_x: 0.0, calibrate: None, resample: None },
            baseline: Baseline::Shirley { iterations: 20 },
            model: ModelSpec { peaks: vec![p1, p2], offset: None },
            options: FitOptions::default(),
            global: false,
        };
        let out = pipeline::run(&[("syn".into(), x, y)], &s, &Ctl::default()).unwrap();
        let f = out.fits[0].as_ref().unwrap();
        let (r1, r2) = (&f.peaks[0], &f.peaks[1]);
        assert!((r2.area.value / r1.area.value - 2.0 / 3.0).abs() < 1e-9);
        assert!((r2.centre.value - r1.centre.value - split).abs() < 1e-9);
        assert!((r1.centre.value - c1).abs() < 0.02, "centre {}", r1.centre.value);
        assert!((r1.area.value - a1).abs() / a1 < 0.05, "area {}", r1.area.value);
        // the Tougaard background on the same data also gives a usable fit
        let s2 = Settings { baseline: Baseline::Tougaard { c: TOUGAARD_C }, ..s };
        let x2: Vec<f64> = out.prepared[0].x.clone();
        let y2: Vec<f64> = out.prepared[0].y.clone();
        let out2 = pipeline::run(&[("syn".into(), x2, y2)], &s2, &Ctl::default()).unwrap();
        let f2 = out2.fits[0].as_ref().unwrap();
        assert!((f2.peaks[0].centre.value - c1).abs() < 0.05);
    }

    #[test]
    fn rsf_and_quant() {
        let t = "# test values\nname,rsf\nMo 3d,2.0\nS 2p,1.0\n";
        let m = parse_rsf(t).unwrap();
        assert_eq!(m.len(), 2);
        let peaks = vec![
            ("Mo 3d5/2".to_string(), 300.0, 3.0),
            ("Mo 3d3/2".to_string(), 200.0, 4.0),
            ("S 2p3/2".to_string(), 333.0, 0.0),
            ("S 2p1/2".to_string(), 167.0, 0.0),
            ("C 1s".to_string(), 50.0, 1.0),
        ];
        let (rows, missing) = quantify(&peaks, &m);
        assert_eq!(missing, vec!["C 1s".to_string()]);
        assert_eq!(rows.len(), 2);
        // Mo: 500/2 = 250, S: 500/1 = 500 → 33.3 % and 66.7 %
        assert!((rows[0].atomic_pct - 100.0 / 3.0).abs() < 1e-9);
        assert!((rows[1].atomic_pct - 200.0 / 3.0).abs() < 1e-9);
        assert!((rows[0].area_se - 5.0).abs() < 1e-12);
        assert!(rows[0].atomic_pct_se > 0.0);
        assert!(parse_rsf("a,-1").is_err());
    }
}
