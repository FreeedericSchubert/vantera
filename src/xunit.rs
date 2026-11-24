//! Display units of spectral X axes (Raman shift, energy, wavelength).
//!
//! A graph keeps its data in the unit it was made in (`XConv::native`); `XConv::show` is only how
//! the X axis is drawn. Every conversion goes through the absolute photon energy in eV.

use crate::graph::{Graph, Series};
use crate::spectro::{CM1_PER_EV, HC_EV_NM};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum SpecUnit {
    /// Stokes Raman shift, relative to the laser line (cm⁻¹).
    RamanShift,
    /// The same shift in meV (no laser line needed between the two shift units).
    RamanShiftMeV,
    /// Photon energy (eV).
    Ev,
    /// Wavelength in air-free vacuum terms, λ = hc/E (nm).
    Nm,
    /// Absolute wavenumber 1/λ (cm⁻¹).
    Wavenumber,
}

impl SpecUnit {
    pub const ALL: [SpecUnit; 5] = [SpecUnit::RamanShift, SpecUnit::RamanShiftMeV, SpecUnit::Ev, SpecUnit::Nm, SpecUnit::Wavenumber];

    pub fn name(self) -> &'static str {
        match self {
            SpecUnit::RamanShift => "Raman shift (cm⁻¹)",
            SpecUnit::RamanShiftMeV => "Raman shift (meV)",
            SpecUnit::Ev => "Energy (eV)",
            SpecUnit::Nm => "Wavelength (nm)",
            SpecUnit::Wavenumber => "Wavenumber (cm⁻¹)",
        }
    }

    fn relative(self) -> bool {
        matches!(self, SpecUnit::RamanShift | SpecUnit::RamanShiftMeV)
    }
}

/// How a spectral graph's X axis is shown.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub struct XConv {
    /// Unit the graph's data, fits, labels, markers and X range are stored in.
    pub native: SpecUnit,
    /// Unit the X axis is drawn in.
    pub show: SpecUnit,
    /// Laser line for conversions between a Raman shift and an absolute unit.
    pub laser_nm: Option<f64>,
    /// Rescale Y by |d native / d shown| so the curves stay densities per shown unit
    /// (e.g. counts per eV → counts per nm). Normalised to 1 in the middle of the X range.
    #[serde(default)]
    pub jacobian: bool,
}

impl XConv {
    /// Can `show` be reached from `native`?
    pub fn possible(&self, show: SpecUnit) -> bool {
        show == self.native || (self.native.relative() && show.relative()) || self.laser_ok() || (!self.native.relative() && !show.relative())
    }

    fn laser_ok(&self) -> bool {
        self.laser_nm.is_some_and(|l| l.is_finite() && l > 0.0)
    }

    fn laser_ev(&self) -> f64 {
        HC_EV_NM / self.laser_nm.unwrap_or(f64::NAN)
    }

    fn to_ev(&self, u: SpecUnit, x: f64) -> f64 {
        match u {
            SpecUnit::Ev => x,
            SpecUnit::Nm => HC_EV_NM / x,
            SpecUnit::Wavenumber => x / CM1_PER_EV,
            SpecUnit::RamanShift => self.laser_ev() - x / CM1_PER_EV,
            SpecUnit::RamanShiftMeV => self.laser_ev() - x / 1000.0,
        }
    }

    fn from_ev(&self, u: SpecUnit, e: f64) -> f64 {
        match u {
            SpecUnit::Ev => e,
            SpecUnit::Nm => HC_EV_NM / e,
            SpecUnit::Wavenumber => e * CM1_PER_EV,
            SpecUnit::RamanShift => (self.laser_ev() - e) * CM1_PER_EV,
            SpecUnit::RamanShiftMeV => (self.laser_ev() - e) * 1000.0,
        }
    }

    fn conv(&self, from: SpecUnit, to: SpecUnit, x: f64) -> f64 {
        if from == to {
            return x;
        }
        if from.relative() && to.relative() {
            // shift ↔ shift needs no laser line
            return match to {
                SpecUnit::RamanShiftMeV => x / CM1_PER_EV * 1000.0,
                _ => x / 1000.0 * CM1_PER_EV,
            };
        }
        self.from_ev(to, self.to_ev(from, x))
    }

    /// Native → shown.
    pub fn fwd(&self, x: f64) -> f64 {
        self.conv(self.native, self.show, x)
    }

    /// Shown → native.
    pub fn back(&self, x: f64) -> f64 {
        self.conv(self.show, self.native, x)
    }

    /// |d native / d shown| at native x.
    fn jac(&self, x: f64) -> f64 {
        let s = self.fwd(x);
        let h = (s.abs() * 1e-6).max(1e-9);
        ((self.back(s + h) - self.back(s - h)) / (2.0 * h)).abs()
    }
}

fn sorted(a: f64, b: f64) -> (f64, f64) {
    if a <= b { (a, b) } else { (b, a) }
}

/// The graph and series as drawn: X values (and with the Jacobian, Y values) in the shown unit.
/// Returns the graph unchanged when it has no conversion or the conversion is not possible.
pub fn apply(g: &Graph, series: &mut [Series]) -> Option<Graph> {
    let c = g.x_conv?;
    if c.show == c.native || !c.possible(c.show) {
        return None;
    }
    let mut out = g.clone();
    // Jacobian normalisation at the middle of the native X range
    let mid = g.x_range.map(|(a, b)| 0.5 * (a + b)).or_else(|| {
        let xs: Vec<f64> = series.iter().flat_map(|s| s.pts.iter().map(|p| p.0)).chain(g.fits.iter().flat_map(|f| f.pts.iter().map(|p| p.0))).collect();
        let (lo, hi) = xs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &x| (a.min(x), b.max(x)));
        lo.is_finite().then_some(0.5 * (lo + hi))
    });
    let j0 = mid.map(|m| c.jac(m)).filter(|j| j.is_finite() && *j > 0.0);
    let scale = |x: f64| -> f64 {
        match (c.jacobian, j0) {
            (true, Some(j0)) => c.jac(x) / j0,
            _ => 1.0,
        }
    };
    let map = |pts: &mut Vec<(f64, f64)>| {
        for p in pts.iter_mut() {
            *p = (c.fwd(p.0), p.1 * scale(p.0));
        }
        pts.retain(|p| p.0.is_finite() && p.1.is_finite());
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    };
    for s in series.iter_mut() {
        if !s.yerr.is_empty() && s.yerr.len() == s.pts.len() {
            // keep error bars with their points through the sort
            let mut both: Vec<((f64, f64), Option<f64>)> =
                s.pts.iter().zip(&s.yerr).map(|(&p, &e)| ((c.fwd(p.0), p.1 * scale(p.0)), e.map(|e| e * scale(p.0)))).collect();
            both.retain(|(p, _)| p.0.is_finite() && p.1.is_finite());
            both.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
            s.pts = both.iter().map(|b| b.0).collect();
            s.yerr = both.iter().map(|b| b.1).collect();
        } else {
            map(&mut s.pts);
        }
    }
    for f in out.fits.iter_mut() {
        map(&mut f.pts);
        for k in f.components.iter_mut() {
            map(&mut k.pts);
        }
    }
    for l in out.labels.iter_mut() {
        l.y *= scale(l.x);
        l.x = c.fwd(l.x);
    }
    for m in out.markers.iter_mut() {
        *m = c.fwd(*m);
    }
    out.x_range = g.x_range.map(|(a, b)| sorted(c.fwd(a), c.fwd(b)));
    out.x_title = c.show.name().into();
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_round_trip() {
        let c = |native, show| XConv { native, show, laser_nm: Some(532.0), jacobian: false };
        // 532 nm laser, 400 cm⁻¹ shift → 543.57 nm, 2.2809 eV
        let r = c(SpecUnit::RamanShift, SpecUnit::Nm);
        assert!((r.fwd(400.0) - 543.57).abs() < 0.01, "{}", r.fwd(400.0));
        assert!((r.back(r.fwd(400.0)) - 400.0).abs() < 1e-6);
        let e = c(SpecUnit::RamanShift, SpecUnit::Ev);
        assert!((e.fwd(400.0) - 2.28093).abs() < 1e-4, "{}", e.fwd(400.0));
        // shift ↔ meV without a laser
        let m = XConv { native: SpecUnit::RamanShift, show: SpecUnit::RamanShiftMeV, laser_nm: None, jacobian: false };
        assert!(m.possible(SpecUnit::RamanShiftMeV) && !m.possible(SpecUnit::Nm));
        assert!((m.fwd(806.5544) - 100.0).abs() < 1e-3);
        // eV → nm, absolute wavenumber
        let p = c(SpecUnit::Ev, SpecUnit::Nm);
        assert!((p.fwd(2.0) - 619.921).abs() < 1e-3);
        assert!((c(SpecUnit::Ev, SpecUnit::Wavenumber).fwd(1.0) - CM1_PER_EV).abs() < 1e-6);
        // Jacobian eV → nm is hc/λ² (relative)
        let j = XConv { jacobian: true, ..p };
        assert!((j.jac(2.0) / j.jac(1.0) - 4.0).abs() < 1e-3);
    }

    #[test]
    fn apply_converts_graph() {
        let mut g = Graph::new("t");
        g.x_title = "Energy (eV)".into();
        g.x_range = Some((1.8, 2.1));
        g.markers = vec![2.0];
        g.labels.push(crate::graph::Label { x: 2.0, y: 1.0, text: "A".into(), panel: 0 });
        g.x_conv = Some(XConv { native: SpecUnit::Ev, show: SpecUnit::Nm, laser_nm: None, jacobian: false });
        let mut s = vec![];
        let d = apply(&g, &mut s).unwrap();
        assert_eq!(d.x_title, "Wavelength (nm)");
        let (a, b) = d.x_range.unwrap();
        assert!(a < b && (a - HC_EV_NM / 2.1).abs() < 1e-9);
        assert!((d.markers[0] - 619.921).abs() < 1e-3 && (d.labels[0].x - 619.921).abs() < 1e-3);
        assert_eq!(d.labels[0].text, "A");
    }
}
