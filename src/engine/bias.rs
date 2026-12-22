//! Bias series of current maps (C-AFM): drift alignment, current-voltage curves of picked spots
//! against their surroundings, and the constant-factor test. UI-independent.
//!
//! The constant-factor test: a part of the current can be the same everywhere (a plateau limited
//! outside the tip-sample junction). It dilutes the ratio I_spot / I_background, which then grows
//! with bias even if the spot only multiplies the local current by a constant k. Regressing I_spot
//! on I_background scan by scan, with a free offset per sweep, removes it (as long as the plateau does
//! not change with bias inside the tested range):
//!     I_spot = a + k · I_bg             constant factor
//!     I_spot = a + k · I_bg + c · I_bg²   curvature: an onset (+) or a levelling-off (−) of its own

use super::afm::median;
use super::afm_files::{ibw_note, read_scans};
use super::stats::{mean_sd, percentile, t_cdf, t_quantile};

/// Smoothing for the alignment, nm; wider than an atomic lattice (0.3 nm).
const SMOOTH_NM: f64 = 0.8;
/// Lowest normalised cross-correlation of an accepted match.
const NCC_MIN: f64 = 0.30;
/// Search windows around the current estimate, and assumed 1σ of a match, nm.
const WIN_ABS_NM: f64 = 1.5;
const WIN_REL_NM: f64 = 0.4;
const SIG_ABS_NM: f64 = 0.15;
const SIG_REL_NM: f64 = 0.10;
/// Default in-plane lattice constant (MoS2), nm: scans that resolve it are also matched on it.
pub const LATTICE_NM: f64 = 0.316;
const SIG_LAT_NM: f64 = 0.02;
/// Prior on the drift acceleration, nm/min².
const SMOOTH_PRIOR: f64 = 0.1;
/// Background annulus, in spot radii.
pub const ANNULUS: (f64, f64) = (1.5, 2.5);
/// Empty test positions keep this distance (in radii) from every spot.
const FAR_R: f64 = 6.0;
const N_NULL: usize = 80;

/// One scan: the current channels (trace and retrace) in ampere.
#[derive(Clone)]
pub struct Frame {
    pub name: String,
    pub bias: f64,
    /// Start of the scan in minutes, if the file says.
    pub time: Option<f64>,
    pub nx: usize,
    pub ny: usize,
    pub px_nm: f64,
    pub cur: Vec<Vec<f32>>,
}

/// Reads one Asylum .ibw scan: every channel in ampere, the bias from `SurfaceVoltage`.
pub fn read_frame(name: &str, bytes: &[u8]) -> Result<Frame, String> {
    let note = ibw_note(bytes)?;
    let get = |k: &str| {
        note.split(['\r', '\n']).find_map(|l| {
            let (a, b) = l.split_once(':')?;
            (a.trim() == k).then(|| b.trim().to_string())
        })
    };
    let bias = get("SurfaceVoltage").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).ok_or("the file note has no SurfaceVoltage")?;
    let scans: Vec<_> = read_scans(bytes)?.into_iter().filter(|s| s.field.z_unit == "A").collect();
    let f = &scans.first().ok_or("the file has no current channel (unit A)")?.field;
    let px_nm = match f.xy_unit.as_str() {
        "µm" | "um" => f.dx * 1e3,
        "nm" => f.dx,
        u => return Err(format!("unknown length unit {u:?}")),
    };
    if !(px_nm.is_finite() && px_nm > 0.0) {
        return Err("the file gives no scan size".into());
    }
    if scans.iter().any(|s| s.field.z.iter().any(|v| !v.is_finite())) {
        return Err("the current map has missing values".into());
    }
    let time = get("Date").zip(get("Time")).and_then(|(d, t)| minutes(&d, &t));
    Ok(Frame { name: name.into(), bias: (bias * 1e4).round() / 1e4, time, nx: f.nx, ny: f.ny, px_nm, cur: scans.iter().map(|s| s.field.z.iter().map(|&v| v as f32).collect()).collect() })
}

/// "2026-10-13", "3:25:38 PM" (or 24 h) → minutes since a fixed day.
fn minutes(date: &str, time: &str) -> Option<f64> {
    let d: Vec<i64> = date.split('-').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
    let [y, m, day] = d[..] else { return None };
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || !(1900..3000).contains(&y) {
        return None;
    }
    // days since 0000-03-01 (Gregorian calendar)
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day;
    let up = time.trim().to_uppercase();
    let (pm, am) = (up.ends_with("PM"), up.ends_with("AM"));
    let t: Vec<f64> = up.trim_end_matches(['A', 'P', 'M', ' ']).split(':').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
    let [mut h, mi, s] = t[..] else { return None };
    if pm && h < 12.0 {
        h += 12.0;
    } else if am && h == 12.0 {
        h = 0.0;
    }
    Some(days as f64 * 1440.0 + h * 60.0 + mi + s / 60.0)
}

/// An aligned bias series.
#[derive(Clone)]
pub struct Series {
    pub frames: Vec<Frame>,
    /// Sweep number per frame, from 0: a new sweep starts where the bias turns round.
    pub sweep: Vec<usize>,
    /// Current at 0 V subtracted per sweep, A; None: the sweep has no 0 V scan.
    pub offset: Vec<Option<f64>>,
    /// (x, y) in px: position in a frame + shift = position on the common grid.
    pub shift: Vec<(f64, f64)>,
    /// Accepted matches that hold each frame; 0 = position only interpolated from its neighbours.
    pub support: Vec<usize>,
    pub px_nm: f64,
}

impl Series {
    /// Builds the series from frames in acquisition order. `lattice_nm`: in-plane lattice constant of a
    /// hexagonal layer; its atomic pattern is used for the alignment where the pixels resolve it (0: never).
    pub fn new(mut frames: Vec<Frame>, lattice_nm: f64) -> Result<Series, String> {
        let f0 = frames.first().ok_or("no scans")?;
        let (nx, ny, px) = (f0.nx, f0.ny, f0.px_nm);
        if frames.len() < 5 {
            return Err(format!("{} scans; a bias series needs at least 5", frames.len()));
        }
        if let Some(b) = frames.iter().find(|f| f.nx != nx || f.ny != ny || (f.px_nm / px - 1.0).abs() > 1e-3) {
            return Err(format!("{} has another size or resolution than {}; open one series at a time", b.name, f0.name));
        }
        if nx < 16 || ny < 16 {
            return Err("the maps are too small (16 × 16 px is the minimum)".into());
        }
        let bias: Vec<f64> = frames.iter().map(|f| f.bias).collect();
        let t = times(&frames);
        let sweep = sweeps(&bias, &t);
        let mut offset = vec![];
        for s in 0..=*sweep.iter().max().unwrap_or(&0) {
            let zero: Vec<f64> = frames.iter().zip(&sweep).filter(|(f, q)| **q == s && f.bias.abs() < 1e-3).flat_map(|(f, _)| f.cur.iter().flatten().map(|&v| v as f64)).collect();
            let o = (!zero.is_empty()).then(|| median(&zero));
            for (f, _) in frames.iter_mut().zip(&sweep).filter(|(_, q)| **q == s) {
                f.cur.iter_mut().flatten().for_each(|v| *v -= o.unwrap_or(0.0) as f32);
            }
            offset.push(o);
        }
        let (shift, support) = align(&frames, &t, lattice_nm);
        Ok(Series { frames, sweep, offset, shift, support, px_nm: px })
    }

    pub fn size(&self) -> (usize, usize) {
        (self.frames[0].nx, self.frames[0].ny)
    }

    /// Bias values, ascending, without repeats.
    pub fn biases(&self) -> Vec<f64> {
        let mut b: Vec<f64> = self.frames.iter().map(|f| f.bias).collect();
        b.sort_by(f64::total_cmp);
        b.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        b
    }

    /// Mean aligned current map of all scans at one bias, A; NaN where no scan reaches.
    pub fn mean_map(&self, bias: f64) -> Vec<f64> {
        let (nx, ny) = self.size();
        let (mut sum, mut n) = (vec![0.0; nx * ny], vec![0u32; nx * ny]);
        for (f, s) in self.frames.iter().zip(&self.shift).filter(|(f, _)| (f.bias - bias).abs() < 1e-6) {
            let m = mean_channel(f);
            for y in 0..ny {
                for x in 0..nx {
                    if let Some(v) = bilinear(&m, nx, ny, x as f64 - s.0, y as f64 - s.1) {
                        sum[y * nx + x] += v;
                        n[y * nx + x] += 1;
                    }
                }
            }
        }
        sum.iter().zip(&n).map(|(s, &n)| if n > 0 { s / n as f64 } else { f64::NAN }).collect()
    }

    /// Largest drift between two scans, nm (x, y).
    pub fn drift_range(&self) -> (f64, f64) {
        let r = |f: fn(&(f64, f64)) -> f64| {
            let v = self.shift.iter().map(f);
            (v.clone().fold(f64::MIN, f64::max) - v.fold(f64::MAX, f64::min)) * self.px_nm
        };
        (r(|s| s.0), r(|s| s.1))
    }
}

/// Scan start in minutes; without complete, increasing times the scans count as evenly spaced (20 s).
fn times(frames: &[Frame]) -> Vec<f64> {
    let t: Option<Vec<f64>> = frames.iter().map(|f| f.time).collect();
    match t {
        Some(t) if t.windows(2).all(|w| w[1] > w[0]) => t.iter().map(|v| v - t[0]).collect(),
        _ => (0..frames.len()).map(|i| i as f64 / 3.0).collect(),
    }
}

/// Splits a series into sweeps where the bias turns round. The scans at the turning bias are divided
/// at the longest pause (if it stands out), else in the middle.
fn sweeps(bias: &[f64], t: &[f64]) -> Vec<usize> {
    let n = bias.len();
    let gap: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).collect();
    let usual = median(&gap);
    let mut cuts = vec![]; // first frame of each later sweep
    let (mut dir, mut last_change) = (0.0, 0);
    for i in 1..n {
        let d = bias[i] - bias[i - 1];
        if d.abs() < 1e-6 {
            continue;
        }
        if dir != 0.0 && d.signum() != dir {
            // frames last_change..i share the turning bias
            let inner = last_change + 1..i;
            let cut = inner.clone().max_by(|&a, &b| gap[a - 1].total_cmp(&gap[b - 1])).filter(|&k| gap[k - 1] > 1.5 * usual);
            cuts.push(cut.unwrap_or(last_change + (i - last_change).div_ceil(2)));
        }
        dir = d.signum();
        last_change = i;
    }
    (0..n).map(|i| cuts.iter().filter(|&&c| c <= i).count()).collect()
}

fn mean_channel(f: &Frame) -> Vec<f32> {
    let k = 1.0 / f.cur.len() as f32;
    (0..f.nx * f.ny).map(|i| f.cur.iter().map(|c| c[i]).sum::<f32>() * k).collect()
}

fn bilinear(z: &[f32], nx: usize, ny: usize, x: f64, y: f64) -> Option<f64> {
    if !(x >= 0.0 && y >= 0.0 && x <= (nx - 1) as f64 && y <= (ny - 1) as f64) {
        return None;
    }
    let (x0, y0) = ((x as usize).min(nx - 2), (y as usize).min(ny - 2));
    let (fx, fy) = (x - x0 as f64, y - y0 as f64);
    let at = |x: usize, y: usize| z[y * nx + x] as f64;
    Some((at(x0, y0) * (1.0 - fx) + at(x0 + 1, y0) * fx) * (1.0 - fy) + (at(x0, y0 + 1) * (1.0 - fx) + at(x0 + 1, y0 + 1) * fx) * fy)
}

// ---------------------------------------------------------------- drift

/// Gaussian smoothing, mirrored at the edges.
fn gauss(z: &[f32], nx: usize, ny: usize, sigma: f64) -> Vec<f32> {
    let r = (4.0 * sigma).ceil() as isize;
    let mut k: Vec<f32> = (-r..=r).map(|i| (-0.5 * (i as f64 / sigma).powi(2)).exp() as f32).collect();
    let s: f32 = k.iter().sum();
    k.iter_mut().for_each(|v| *v /= s);
    let mirror = |i: isize, n: usize| {
        let p = 2 * n as isize;
        let i = i.rem_euclid(p);
        (if i < n as isize { i } else { p - 1 - i }) as usize
    };
    let mut h = vec![0f32; nx * ny];
    for y in 0..ny {
        for x in 0..nx {
            h[y * nx + x] = k.iter().enumerate().map(|(j, w)| w * z[y * nx + mirror(x as isize + j as isize - r, nx)]).sum();
        }
    }
    let mut out = vec![0f32; nx * ny];
    for y in 0..ny {
        for (j, w) in k.iter().enumerate() {
            let src = mirror(y as isize + j as isize - r, ny) * nx;
            for x in 0..nx {
                out[y * nx + x] += w * h[src + x];
            }
        }
    }
    out
}

/// |d/dx| of the smoothed current, each line divided by its own spread: line offsets and gain jumps
/// cancel, the outlines of features stay whatever their sign. Mean 0, sd 1.
fn feature(f: &Frame) -> Vec<f32> {
    let (nx, ny) = (f.nx, f.ny);
    let m = mean_channel(f);
    let big = m.iter().fold(0f32, |a, v| a.max(v.abs())).max(1e-30);
    let s = gauss(&m.iter().map(|v| v / big).collect::<Vec<_>>(), nx, ny, SMOOTH_NM / f.px_nm);
    let mut g = vec![0f32; nx * ny];
    for y in 0..ny {
        let l = &s[y * nx..(y + 1) * nx];
        let o = &mut g[y * nx..(y + 1) * nx];
        for x in 0..nx {
            let (a, b) = (x.saturating_sub(1), (x + 1).min(nx - 1));
            o[x] = ((l[b] - l[a]) / (b - a) as f32).abs();
        }
        let med = median(&o.iter().map(|&v| v as f64).collect::<Vec<_>>()) as f32 * 1.4826 + 1e-12;
        o.iter_mut().for_each(|v| *v /= med);
    }
    standardise(&mut g);
    g
}

/// Keeps the first-order ring of a hexagonal lattice (planes at a·√3/2): a Gaussian of relative
/// width 0.12 around it in frequency. Direct sums over the few frequencies needed, any image size.
fn lattice_image(f: &Frame, a_nm: f64) -> Vec<f32> {
    let (nx, ny) = (f.nx, f.ny);
    let k0 = 2.0 / (3f64.sqrt() * a_nm);
    let big = f.cur[0].iter().fold(0f32, |a, v| a.max(v.abs())).max(1e-30);
    let mut z: Vec<f32> = f.cur[0].iter().map(|v| v / big).collect();
    for l in z.chunks_mut(nx) {
        let m = median(&l.iter().map(|&v| v as f64).collect::<Vec<_>>()) as f32;
        l.iter_mut().for_each(|v| *v -= m);
    }
    // cos/sin table: frequency u (cycles per image) × position
    let table = |n: usize, us: std::ops::RangeInclusive<isize>| -> Vec<Vec<(f32, f32)>> {
        us.map(|u| (0..n).map(|x| (std::f64::consts::TAU * ((u * x as isize).rem_euclid(n as isize)) as f64 / n as f64).sin_cos()).map(|(s, c)| (c as f32, s as f32)).collect()).collect()
    };
    let lim = |n: usize| ((1.48 * k0 * f.px_nm * n as f64).ceil() as isize).min((n as isize - 1) / 2);
    let (ux, uy) = (lim(nx), lim(ny));
    let (tx, ty) = (table(nx, 0..=ux), table(ny, -uy..=uy)); // real image: u ≥ 0 is enough
    let mut out = vec![0f32; nx * ny];
    for (u, cx) in tx.iter().enumerate() {
        let col: Vec<(f32, f32)> = z.chunks(nx).map(|l| l.iter().zip(cx).fold((0.0, 0.0), |a, (v, c)| (a.0 + v * c.0, a.1 - v * c.1))).collect();
        let mut back = vec![(0f32, 0f32); ny];
        for (v, cy) in ty.iter().enumerate() {
            let k = (u as f64 / nx as f64).hypot((v as isize - uy) as f64 / ny as f64) / f.px_nm;
            let w = ((-0.5 * ((k - k0) / (0.12 * k0)).powi(2)).exp() * if u == 0 { 1.0 } else { 2.0 }) as f32;
            if w < 1e-4 {
                continue;
            }
            let c = col.iter().zip(cy).fold((0.0, 0.0), |a, (p, c)| (a.0 + p.0 * c.0 + p.1 * c.1, a.1 + p.1 * c.0 - p.0 * c.1));
            for (b, e) in back.iter_mut().zip(cy) {
                b.0 += w * (c.0 * e.0 - c.1 * e.1);
                b.1 += w * (c.1 * e.0 + c.0 * e.1);
            }
        }
        for (l, b) in out.chunks_mut(nx).zip(&back) {
            l.iter_mut().zip(cx).for_each(|(o, c)| *o += b.0 * c.0 - b.1 * c.1);
        }
    }
    standardise(&mut out);
    out
}

fn standardise(g: &mut [f32]) {
    let n = g.len() as f64;
    let m = g.iter().map(|&v| v as f64).sum::<f64>() / n;
    let sd = (g.iter().map(|&v| (v as f64 - m).powi(2)).sum::<f64>() / n).sqrt() + 1e-12;
    g.iter_mut().for_each(|v| *v = ((*v as f64 - m) / sd) as f32);
}

/// Correlation of `a` with `b` moved by whole pixels (dx, dy): (sum of products over the overlap per
/// image pixel, normalised cross-correlation of the overlap). The first finds the peak: it does not
/// reward a small overlap, as the second does where one feature is larger than the frame.
fn ncc(a: &[f32], b: &[f32], nx: usize, ny: usize, dx: isize, dy: isize) -> (f64, f64) {
    let (x0, x1) = (dx.max(0), (nx as isize + dx).min(nx as isize));
    let (y0, y1) = (dy.max(0), (ny as isize + dy).min(ny as isize));
    if x1 <= x0 || y1 <= y0 || ((x1 - x0) * (y1 - y0)) as usize * 5 < nx * ny {
        return (f64::NEG_INFINITY, -1.0);
    }
    let mut s = [0f64; 5];
    for y in y0..y1 {
        let la = &a[(y * nx as isize + x0) as usize..(y * nx as isize + x1) as usize];
        let lb = &b[((y - dy) * nx as isize + x0 - dx) as usize..((y - dy) * nx as isize + x1 - dx) as usize];
        let mut l = [[0f32; 8]; 5];
        for (ca, cb) in la.chunks(8).zip(lb.chunks(8)) {
            for (i, (&p, &q)) in ca.iter().zip(cb).enumerate() {
                l[0][i] += p;
                l[1][i] += q;
                l[2][i] += p * p;
                l[3][i] += q * q;
                l[4][i] += p * q;
            }
        }
        for (t, v) in s.iter_mut().zip(&l) {
            *t += v.iter().sum::<f32>() as f64;
        }
    }
    let n = ((x1 - x0) * (y1 - y0)) as f64;
    let (va, vb) = (s[2] - s[0] * s[0] / n, s[3] - s[1] * s[1] / n);
    (s[4] / (nx * ny) as f64, if va <= 0.0 || vb <= 0.0 { 0.0 } else { (s[4] - s[0] * s[1] / n) / (va * vb).sqrt() })
}

fn bin(z: &[f32], nx: usize, ny: usize, k: usize) -> (Vec<f32>, usize, usize) {
    let (bx, by) = (nx / k, ny / k);
    let mut o = vec![0f32; bx * by];
    for y in 0..by * k {
        for x in 0..bx * k {
            o[y / k * bx + x / k] += z[y * nx + x];
        }
    }
    (o, bx, by)
}

/// Shift that puts `b` on `a`, searched within `win` px of `pred`; None if the match is poor or at
/// the edge of the window. Wide windows are searched on binned images first.
fn find_shift(a: &[f32], b: &[f32], nx: usize, ny: usize, pred: (f64, f64), win: f64) -> Option<(f64, f64)> {
    let win = win.max(1.5);
    let k = ((win / 5.0) as usize).clamp(1, (nx.min(ny) / 16).max(1));
    let best = |a: &[f32], b: &[f32], nx: usize, ny: usize, p: (f64, f64), w: f64| {
        let r = w.ceil() as isize + 1;
        let (cx, cy) = (p.0.round() as isize, p.1.round() as isize);
        let mut m = (f64::NEG_INFINITY, cx, cy);
        for dy in cy - r..=cy + r {
            for dx in cx - r..=cx + r {
                if (dx as f64 - p.0).powi(2) + (dy as f64 - p.1).powi(2) <= w * w {
                    let c = ncc(a, b, nx, ny, dx, dy).0;
                    if c > m.0 {
                        m = (c, dx, dy);
                    }
                }
            }
        }
        m
    };
    let (c, dx, dy) = if k > 1 {
        let ((ba, bx, by), (bb, _, _)) = (bin(a, nx, ny, k), bin(b, nx, ny, k));
        let kf = k as f64;
        let m = best(&ba, &bb, bx, by, (pred.0 / kf, pred.1 / kf), win / kf);
        best(a, b, nx, ny, (m.1 as f64 * kf, m.2 as f64 * kf), kf + 1.0)
    } else {
        best(a, b, nx, ny, pred, win)
    };
    if ncc(a, b, nx, ny, dx, dy).1 < NCC_MIN {
        return None;
    }
    let sub = |l: f64, h: f64| {
        let d = l - 2.0 * c + h;
        if d < 0.0 { (0.5 * (l - h) / d).clamp(-1.0, 1.0) } else { 0.0 }
    };
    let at = |x, y| ncc(a, b, nx, ny, x, y).0;
    Some((dx as f64 + sub(at(dx - 1, dy), at(dx + 1, dy)), dy as f64 + sub(at(dx, dy - 1), at(dx, dy + 1))))
}

/// Runs `f` for 0..n on up to 4 threads, results in order.
fn par<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let k = std::thread::available_parallelism().map_or(1, |v| v.get()).clamp(1, 4);
    let f = &f;
    let mut parts: Vec<(usize, T)> = std::thread::scope(|s| {
        let h: Vec<_> = (0..k).map(|j| s.spawn(move || (j..n).step_by(k).map(|i| (i, f(i))).collect::<Vec<_>>())).collect();
        h.into_iter().flat_map(|h| h.join().expect("alignment thread")).collect()
    });
    parts.sort_by_key(|p| p.0);
    parts.into_iter().map(|p| p.1).collect()
}

struct Obs {
    /// None: against the reference image.
    i: Option<usize>,
    j: usize,
    d: (f64, f64),
    sig: f64,
}

/// Drift as a least-squares problem over all frames: matches against a reference built from the
/// clearest frames, matches between neighbours (up to 2 apart; on the atomic
/// lattice, where resolved, up to 3 apart and within half a lattice constant), and a weak prior for smooth drift
/// that carries frames without visible features. Matches off by more than 4σ are dropped.
fn align(frames: &[Frame], t: &[f64], lattice_nm: f64) -> (Vec<(f64, f64)>, Vec<usize>) {
    let n = frames.len();
    let (nx, ny, px) = (frames[0].nx, frames[0].ny, frames[0].px_nm);
    let feat = par(n, |i| feature(&frames[i]));
    let lattice = (lattice_nm > 0.0 && px < lattice_nm / 4.0).then(|| par(n, |i| lattice_image(&frames[i], lattice_nm)));
    let contrast = par(n, |i| percentile(&feat[i].iter().map(|&v| v as f64).collect::<Vec<_>>(), 0.999));
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| contrast[b].total_cmp(&contrast[a]));
    let r0 = order[0];
    let mut reference = feat[r0].clone();
    let mut p = vec![(0.0, 0.0); n];
    let mut support = vec![0; n];
    for pass in 0..3 {
        let found = par(n, |j| {
            let mut o = vec![];
            if let Some(d) = find_shift(&reference, &feat[j], nx, ny, p[j], WIN_ABS_NM / px) {
                o.push(Obs { i: None, j, d, sig: SIG_ABS_NM / px });
            }
            for i in (1..=2).filter_map(|l| j.checked_sub(l)) {
                if let Some(d) = find_shift(&feat[i], &feat[j], nx, ny, (p[j].0 - p[i].0, p[j].1 - p[i].1), WIN_REL_NM / px) {
                    o.push(Obs { i: Some(i), j, d, sig: SIG_REL_NM / px });
                }
            }
            for (lat, l) in lattice.iter().flat_map(|q| (1..=3).map(move |l| (q, l))) {
                let Some(i) = j.checked_sub(l) else { continue };
                if let Some(d) = find_shift(&lat[i], &lat[j], nx, ny, (p[j].0 - p[i].0, p[j].1 - p[i].1), 0.45 * lattice_nm / px) {
                    o.push(Obs { i: Some(i), j, d, sig: SIG_LAT_NM / px * (l as f64).sqrt() });
                }
            }
            o
        });
        let obs: Vec<Obs> = found.into_iter().flatten().collect();
        let mut keep = vec![true; obs.len()];
        for _ in 0..4 {
            p = solve(n, t, &obs, &keep, SMOOTH_PRIOR / px, r0);
            let new: Vec<bool> = obs
                .iter()
                .map(|o| {
                    let q = o.i.map_or((0.0, 0.0), |i| p[i]);
                    (o.d.0 - p[o.j].0 + q.0).hypot(o.d.1 - p[o.j].1 + q.1) < 4.0 * o.sig
                })
                .collect();
            if new == keep {
                break;
            }
            keep = new;
        }
        support = vec![0; n];
        for (o, _) in obs.iter().zip(&keep).filter(|(_, k)| **k) {
            support[o.j] += 1;
            if let Some(i) = o.i {
                support[i] += 1;
            }
        }
        if pass < 2 {
            // reference from the clearest quarter of the frames
            let sel = &order[..(n / 4).max(10).min(n)];
            reference = vec![0f32; nx * ny];
            for &i in sel {
                for y in 0..ny {
                    for x in 0..nx {
                        let (sx, sy) = ((x as f64 - p[i].0).clamp(0.0, (nx - 1) as f64), (y as f64 - p[i].1).clamp(0.0, (ny - 1) as f64));
                        reference[y * nx + x] += bilinear(&feat[i], nx, ny, sx, sy).unwrap_or(0.0) as f32;
                    }
                }
            }
            standardise(&mut reference);
        }
    }
    let o = p[r0];
    (p.iter().map(|s| (s.0 - o.0, s.1 - o.1)).collect(), support)
}

/// Weighted least squares for the frame positions. The normal matrix has bandwidth 3, so a banded
/// Cholesky factorisation solves it in O(n).
fn solve(n: usize, t: &[f64], obs: &[Obs], keep: &[bool], s_smooth: f64, r0: usize) -> Vec<(f64, f64)> {
    let mut a = vec![[0.0f64; 4]; n]; // a[i][k] = A(i, i − k)
    let mut b = vec![[0.0f64; 2]; n];
    for (o, _) in obs.iter().zip(keep).filter(|(_, k)| **k) {
        let w = 1.0 / (o.sig * o.sig);
        a[o.j][0] += w;
        b[o.j][0] += w * o.d.0;
        b[o.j][1] += w * o.d.1;
        if let Some(i) = o.i {
            a[i][0] += w;
            a[o.j][o.j - i] -= w;
            b[i][0] -= w * o.d.0;
            b[i][1] -= w * o.d.1;
        }
    }
    let w = 1.0 / (s_smooth * s_smooth);
    for i in 1..n - 1 {
        let (h1, h2) = (t[i] - t[i - 1], t[i + 1] - t[i]);
        let c = [2.0 / (h1 * (h1 + h2)), -2.0 / (h1 * h2), 2.0 / (h2 * (h1 + h2))];
        for p in 0..3 {
            for q in 0..=p {
                a[i - 1 + p][p - q] += w * c[p] * c[q];
            }
        }
    }
    a[r0][0] += 1e-6; // pins the overall position when no reference match does
    for i in 0..n {
        for k in (0..=3.min(i)).rev() {
            let j = i - k;
            let mut s = a[i][k];
            for m in i.saturating_sub(3)..j {
                s -= a[i][i - m] * a[j][j - m];
            }
            a[i][k] = if k == 0 { s.max(1e-12).sqrt() } else { s / a[j][0] };
        }
        for c in 0..2 {
            let s: f64 = (1..=3.min(i)).map(|k| a[i][k] * b[i - k][c]).sum();
            b[i][c] = (b[i][c] - s) / a[i][0];
        }
    }
    for i in (0..n).rev() {
        for c in 0..2 {
            let s: f64 = (1..=3).filter(|k| i + k < n).map(|k| a[i + k][k] * b[i + k][c]).sum();
            b[i][c] = (b[i][c] - s) / a[i][0];
        }
    }
    b.iter().map(|v| (v[0], v[1])).collect()
}

// ---------------------------------------------------------------- spots

/// A picked spot on the common grid, px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

/// Mean current in the disk and in the annulus (without the pixels near other spots); None if
/// too few pixels are left or the disk is cut off by the edge of the frame. Only a spot larger than a
/// tenth of the frame may be cut: its centre has to stay that far inside.
fn disk_annulus(z: &[f32], nx: usize, ny: usize, c: Spot, others: &[Spot]) -> Option<(f64, f64)> {
    let m = c.r.min(0.1 * nx.min(ny) as f64);
    if !(c.x >= m && c.y >= m && c.x <= (nx - 1) as f64 - m && c.y <= (ny - 1) as f64 - m) {
        return None;
    }
    let (lo, hi) = (ANNULUS.0 * c.r, ANNULUS.1 * c.r);
    let span = |v: f64, n: usize| ((v - hi).floor().max(0.0) as usize, ((v + hi).ceil() as usize).min(n - 1));
    let ((x0, x1), (y0, y1)) = (span(c.x, nx), span(c.y, ny));
    let (mut d, mut b) = ((0.0, 0), (0.0, 0));
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (fx, fy, v) = (x as f64, y as f64, z[y * nx + x] as f64);
            let rr = (fx - c.x).hypot(fy - c.y);
            if rr < c.r {
                d = (d.0 + v, d.1 + 1);
            } else if rr >= lo && rr < hi && others.iter().all(|o| (fx - o.x).hypot(fy - o.y) >= ANNULUS.0 * o.r) {
                b = (b.0 + v, b.1 + 1);
            }
        }
    }
    (d.1 >= 3 && b.1 >= 10).then(|| (d.0 / d.1 as f64, b.0 / b.1 as f64))
}

/// Current of a spot and of its background in every scan (mean of trace and retrace), A.
pub fn spot_currents(s: &Series, spot: Spot, others: &[Spot]) -> Vec<Option<(f64, f64)>> {
    let (nx, ny) = s.size();
    s.frames
        .iter()
        .zip(&s.shift)
        .map(|(f, d)| {
            let mv = |p: &Spot| Spot { x: p.x - d.0, y: p.y - d.1, r: p.r };
            let o: Vec<Spot> = others.iter().map(mv).collect();
            let v: Vec<(f64, f64)> = f.cur.iter().map(|z| disk_annulus(z, nx, ny, mv(&spot), &o)).collect::<Option<_>>()?;
            let k = v.len() as f64;
            Some((v.iter().map(|p| p.0).sum::<f64>() / k, v.iter().map(|p| p.1).sum::<f64>() / k))
        })
        .collect()
}

/// One bias of the I–V curves: means over the scans, with standard errors (NaN for one scan).
#[derive(Clone, Debug)]
pub struct IvPoint {
    pub bias: f64,
    pub n: usize,
    pub spot: (f64, f64),
    pub background: (f64, f64),
    /// ln(I_spot / I_background), formed per scan; None where a current is below 5 pA or changes sign.
    pub ln_ratio: Option<(f64, f64)>,
}

pub fn iv_curve(s: &Series, cur: &[Option<(f64, f64)>]) -> Vec<IvPoint> {
    const I_MIN: f64 = 5e-12;
    s.biases()
        .into_iter()
        .filter_map(|b| {
            let v: Vec<(f64, f64)> = s.frames.iter().zip(cur).filter(|(f, _)| (f.bias - b).abs() < 1e-6).filter_map(|(_, c)| *c).collect();
            if v.is_empty() {
                return None;
            }
            let sem = |x: Vec<f64>| {
                let (m, sd) = mean_sd(&x);
                (m, sd / (x.len() as f64).sqrt())
            };
            let ok = v.iter().all(|c| c.0.abs() > I_MIN && c.1.abs() > I_MIN && c.0 * c.1 > 0.0);
            Some(IvPoint {
                bias: b,
                n: v.len(),
                spot: sem(v.iter().map(|c| c.0).collect()),
                background: sem(v.iter().map(|c| c.1).collect()),
                ln_ratio: ok.then(|| sem(v.iter().map(|c| (c.0 / c.1).ln()).collect())),
            })
        })
        .collect()
}

// ---------------------------------------------------------------- constant-factor test

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FactorOpts {
    /// Bias range, V.
    pub from: f64,
    pub to: f64,
    /// Scan-to-scan error of a current: `floor` (A) and `rel` × (current above the lowest) in quadrature.
    /// Sets the weights only; the errors are scaled by the scatter.
    pub floor: f64,
    pub rel: f64,
}

impl Default for FactorOpts {
    fn default() -> Self {
        FactorOpts { from: -2.0, to: -1.5, floor: 0.5e-12, rel: 0.05 }
    }
}

/// Constant-factor fit of one sweep.
#[derive(Clone, Debug)]
pub struct SweepFit {
    pub sweep: usize,
    pub n: usize,
    pub k: f64,
    pub k_err: f64,
    pub offset: f64,
    /// Curvature over its error, with n − 3 degrees of freedom.
    pub curv_t: f64,
    pub curv_p: f64,
    /// (|I| background, |I| spot), A.
    pub points: Vec<(f64, f64)>,
}

#[derive(Clone, Debug)]
pub struct FactorTest {
    pub sweeps: Vec<SweepFit>,
    /// Curvature of all sweeps together (Stouffer), as a normal z score.
    pub curv_z: f64,
}

/// The same test at empty positions of the same map.
#[derive(Clone, Debug)]
pub struct NullTest {
    pub n: usize,
    /// Mean and sd of k, all sweeps.
    pub k: (f64, f64),
    /// 95 % of the empty positions have |curvature z| below this.
    pub z95: f64,
}

/// Weighted polynomial fit y(u), u = (x − min x) / span; errors scaled by the residual scatter.
fn wfit(p: &[(f64, f64)], deg: usize, o: &FactorOpts) -> Option<(Vec<f64>, Vec<f64>, f64)> {
    let m = deg + 1;
    if p.len() <= m {
        return None;
    }
    let lo = |f: fn(&(f64, f64)) -> f64| p.iter().map(f).fold(f64::INFINITY, f64::min);
    let (x0, y0) = (lo(|v| v.0), lo(|v| v.1));
    let span = p.iter().map(|v| v.0).fold(f64::NEG_INFINITY, f64::max) - x0;
    if span <= 0.0 {
        return None;
    }
    let rows: Vec<(Vec<f64>, f64, f64)> = p
        .iter()
        .map(|&(x, y)| {
            let u = (x - x0) / span;
            ((0..m).map(|k| u.powi(k as i32)).collect(), y, 1.0 / (o.floor.powi(2) + (o.rel * (y - y0)).powi(2)))
        })
        .collect();
    // Gauss–Jordan on [AᵀWA | I]
    let mut a = vec![vec![0.0; 2 * m]; m];
    let mut b = vec![0.0; m];
    let wmax = rows.iter().map(|r| r.2).fold(0.0, f64::max);
    if !(wmax.is_finite() && wmax > 0.0) {
        return None;
    }
    for (r, y, w) in &rows {
        for i in 0..m {
            b[i] += w / wmax * r[i] * y;
            for j in 0..m {
                a[i][j] += w / wmax * r[i] * r[j];
            }
        }
    }
    for (i, r) in a.iter_mut().enumerate() {
        r[m + i] = 1.0;
    }
    for c in 0..m {
        let piv = (c..m).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[piv][c].abs() < 1e-14 {
            return None;
        }
        a.swap(c, piv);
        let d = a[c][c];
        a[c].iter_mut().for_each(|v| *v /= d);
        for i in (0..m).filter(|&i| i != c) {
            let f = a[i][c];
            let src = a[c].clone();
            a[i].iter_mut().zip(&src).for_each(|(v, s)| *v -= f * s);
        }
    }
    let inv = |i: usize, j: usize| a[i][m + j];
    let q: Vec<f64> = (0..m).map(|i| (0..m).map(|j| inv(i, j) * b[j]).sum()).collect();
    let s2 = rows.iter().map(|(r, y, w)| w / wmax * (y - r.iter().zip(&q).map(|(a, b)| a * b).sum::<f64>()).powi(2)).sum::<f64>() / (p.len() - m) as f64;
    let e = (0..m).map(|i| (inv(i, i) * s2).max(0.0).sqrt()).collect();
    Some((q.iter().enumerate().map(|(i, v)| if i == 0 { v - q[1] * x0 / span } else { *v }).collect(), e, span))
}

pub fn factor_test(s: &Series, cur: &[Option<(f64, f64)>], o: &FactorOpts) -> Result<FactorTest, String> {
    let (lo, hi) = (o.from.min(o.to) - 1e-6, o.from.max(o.to) + 1e-6);
    if lo < -1e-3 && hi > 1e-3 {
        return Err("choose a bias range on one side of 0 V".into());
    }
    let sign = if lo + hi < 0.0 { -1.0 } else { 1.0 };
    let mut fits = vec![];
    for q in 0..s.offset.len() {
        let points: Vec<(f64, f64)> =
            s.frames.iter().zip(cur).zip(&s.sweep).filter(|((f, _), w)| **w == q && f.bias >= lo && f.bias <= hi).filter_map(|((_, c), _)| c.map(|c| (sign * c.1, sign * c.0))).collect();
        let (Some((p, e, span)), Some((p2, e2, _))) = (wfit(&points, 1, o), wfit(&points, 2, o)) else { continue };
        let nu = (points.len() - 3) as f64;
        let t = if e2[2] > 0.0 { p2[2] / e2[2] } else { 0.0 };
        fits.push(SweepFit { sweep: q, n: points.len(), k: p[1] / span, k_err: e[1] / span, offset: p[0], curv_t: t, curv_p: 2.0 * t_cdf(-t.abs(), nu), points });
    }
    if fits.is_empty() {
        return Err("too few scans in this bias range (at least 4 per sweep are needed)".into());
    }
    let z = fits.iter().map(|f| -f.curv_t.signum() * t_quantile((0.5 * f.curv_p).clamp(1e-12, 0.5), 1e7)).sum::<f64>() / (fits.len() as f64).sqrt();
    Ok(FactorTest { sweeps: fits, curv_z: z })
}

/// The factor test at up to 80 random disks at least 6 radii away from every spot. None if the map
/// has no room for at least 20 of them (one feature fills it).
pub fn null_test(s: &Series, spots: &[Spot], r: f64, o: &FactorOpts) -> Option<NullTest> {
    let (nx, ny) = s.size();
    let reach = s.shift.iter().fold(0.0f64, |a, d| a.max(d.0.abs()).max(d.1.abs()));
    let m = ANNULUS.1 * r + reach + 1.0;
    if 2.0 * m >= nx.min(ny) as f64 {
        return None;
    }
    let mut state = 0x9E37_79B9_7F4A_7C15u64; // fixed seed: the same result every time
    let mut rnd = |lo: f64, hi: f64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        lo + (hi - lo) * (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let pos: Vec<Spot> = (0..8000)
        .map(|_| Spot { x: rnd(m, nx as f64 - m), y: rnd(m, ny as f64 - m), r })
        .filter(|p| spots.iter().all(|q| (p.x - q.x).hypot(p.y - q.y) >= FAR_R * q.r + ANNULUS.1 * r))
        .take(N_NULL)
        .collect();
    let tests: Vec<FactorTest> = par(pos.len(), |i| factor_test(s, &spot_currents(s, pos[i], &[]), o).ok()).into_iter().flatten().collect();
    if tests.len() < 20 {
        return None;
    }
    let k: Vec<f64> = tests.iter().flat_map(|t| t.sweeps.iter().map(|f| f.k)).collect();
    let z: Vec<f64> = tests.iter().map(|t| t.curv_z.abs()).collect();
    Some(NullTest { n: tests.len(), k: mean_sd(&k), z95: percentile(&z, 0.95) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 64 × 64 px, 0.5 nm; two features; drift; plateau 30 pA + local current; two sweeps with a
    /// pause; the first feature multiplies the local current by `k(bias)`.
    fn synthetic(k: impl Fn(f64) -> f64) -> (Series, Vec<(f64, f64)>) {
        let mut st = 1u64;
        let mut noise = || {
            let mut s = 0.0;
            for _ in 0..12 {
                st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                s += (st >> 33) as f64 / (1u64 << 31) as f64;
            }
            s - 6.0
        };
        let steps: Vec<f64> = (0..=20).map(|i| -(i as f64) / 10.0).collect();
        let bias: Vec<f64> = steps.iter().chain(steps.iter().rev()).flat_map(|&b| [b, b]).collect();
        let mut frames = vec![];
        let mut truth = vec![];
        for (i, &b) in bias.iter().enumerate() {
            let t = i as f64 * 0.3 + if i >= 42 { 1.2 } else { 0.0 };
            let d = (0.12 * t, -0.08 * t);
            truth.push(d);
            let gain = if i >= 42 { 2.0 } else { 1.0 };
            let local = 60.0 * gain * ((-b - 2.0) / 0.15).exp();
            let plateau = 30.0 * (-b / 0.2).tanh();
            let mut img = || {
                (0..64 * 64)
                    .map(|j| {
                        let (x, y) = ((j % 64) as f64 + d.0, (j / 64) as f64 + d.1);
                        let blob = |cx: f64, cy: f64| 1.0 / (1.0 + (((x - cx).hypot(y - cy) - 5.0) / 0.4).exp());
                        let shade = 8.0 * (-b / 0.2).tanh() * blob(48.0, 16.0); // visible at every bias
                        let l = local * (1.0 + (k(b) - 1.0) * blob(20.0, 40.0));
                        ((-(plateau + l + shade) + 7.0 + 0.3 * noise()) * 1e-12) as f32
                    })
                    .collect::<Vec<f32>>()
            };
            frames.push(Frame { name: format!("f{i}"), bias: b, time: Some(t), nx: 64, ny: 64, px_nm: 0.5, cur: vec![img(), img()] });
        }
        (Series::new(frames, LATTICE_NM).unwrap(), truth)
    }

    const SPOT: Spot = Spot { x: 20.0, y: 40.0, r: 4.0 };
    const OTHER: Spot = Spot { x: 48.0, y: 16.0, r: 5.0 };

    /// The common grid is the grid of the reference frame, so a spot moves by that frame's drift.
    fn on_grid(s: &Series, truth: &[(f64, f64)], p: Spot) -> Spot {
        let n = truth.len() as f64;
        let dx = s.shift.iter().zip(truth).map(|(a, b)| a.0 - b.0).sum::<f64>() / n;
        let dy = s.shift.iter().zip(truth).map(|(a, b)| a.1 - b.1).sum::<f64>() / n;
        Spot { x: p.x + dx, y: p.y + dy, r: p.r }
    }

    #[test]
    fn drift_sweeps_and_offset() {
        let (s, truth) = synthetic(|_| 1.6);
        assert_eq!(s.sweep.iter().filter(|&&q| q == 0).count(), 42);
        assert_eq!(s.offset.len(), 2);
        assert!((s.offset[0].unwrap() - 7e-12).abs() < 0.1e-12, "{:?}", s.offset);
        let g = on_grid(&s, &truth, SPOT);
        let worst = s.shift.iter().zip(&truth).map(|(a, b)| (a.0 - b.0 - g.x + SPOT.x).hypot(a.1 - b.1 - g.y + SPOT.y)).fold(0.0, f64::max);
        assert!(worst < 0.8, "largest drift error {worst} px");
    }

    #[test]
    fn constant_factor_is_recovered_through_the_plateau() {
        let (s, truth) = synthetic(|_| 1.6);
        let (a, b) = (on_grid(&s, &truth, SPOT), on_grid(&s, &truth, OTHER));
        let cur = spot_currents(&s, a, &[b]);
        let t = factor_test(&s, &cur, &FactorOpts::default()).unwrap();
        assert_eq!(t.sweeps.len(), 2);
        for f in &t.sweeps {
            assert!((f.k - 1.6).abs() < 0.06, "{f:?}");
        }
        assert!(t.curv_z.abs() < 2.5, "{}", t.curv_z);
        // the plain ratio is diluted by the plateau: it changes strongly over the same range
        let iv = iv_curve(&s, &cur);
        let r = |v: f64| iv.iter().find(|p| (p.bias - v).abs() < 1e-6).unwrap().ln_ratio.unwrap().0;
        assert!(r(-2.0) > 2.0 * r(-1.7)); // 0.364 / 0.156 = 2.3 without noise
    }

    #[test]
    fn own_onset_shows_as_curvature() {
        let (s, truth) = synthetic(|b| 1.0 + 0.6 / (1.0 + ((b + 1.9) / 0.03).exp()));
        let cur = spot_currents(&s, on_grid(&s, &truth, SPOT), &[]);
        assert!(factor_test(&s, &cur, &FactorOpts::default()).unwrap().curv_z > 3.0);
    }

    #[test]
    fn bad_input_is_refused() {
        let (s, _) = synthetic(|_| 1.6);
        let cur = spot_currents(&s, SPOT, &[]);
        assert!(factor_test(&s, &cur, &FactorOpts { from: -0.5, to: 0.5, ..Default::default() }).is_err());
        assert!(factor_test(&s, &cur, &FactorOpts { from: 1.0, to: 2.0, ..Default::default() }).is_err());
        assert!(spot_currents(&s, Spot { x: 1.0, y: 1.0, r: 4.0 }, &[]).iter().any(Option::is_none));
        assert!(Series::new(s.frames[..3].to_vec(), 0.0).is_err());
        let mut f = s.frames.clone();
        f[3].px_nm = 1.0;
        assert!(Series::new(f, 0.0).is_err());
        assert!(read_frame("x", b"not a wave").is_err());
    }

    #[test]
    fn lattice_filter_and_solver() {
        // a hexagonal pattern on a slope and an offset: only the pattern is left
        let (n, px, a) = (90, 0.05, 0.316);
        let k = std::f64::consts::TAU * 2.0 / (3f64.sqrt() * a);
        let wave = |x: f64, y: f64| (0..3).map(|i| (k * px * (x * (i as f64 * std::f64::consts::FRAC_PI_3 + 0.2).cos() + y * (i as f64 * std::f64::consts::FRAC_PI_3 + 0.2).sin())).cos()).sum::<f64>();
        let img = |dx: f64, dy: f64| (0..n * n).map(|j| ((j % n) as f64 + dx, (j / n) as f64 + dy)).map(|(x, y)| (wave(x, y) + 0.05 * y + 3.0) as f32 * 1e-12).collect::<Vec<_>>();
        let f = |z| Frame { name: String::new(), bias: 0.0, time: None, nx: n, ny: n, px_nm: px, cur: vec![z] };
        let (p, q) = (lattice_image(&f(img(0.0, 0.0)), a), lattice_image(&f(img(1.3, -0.8)), a));
        let d = find_shift(&p, &q, n, n, (0.0, 0.0), 0.45 * a / px).unwrap();
        assert!((d.0 - 1.3).abs() < 0.15 && (d.1 + 0.8).abs() < 0.15, "{d:?}");
        // steps of (2, -1) px measured 1 and 3 apart
        let t: Vec<f64> = (0..12).map(f64::from).collect();
        let obs: Vec<Obs> = (0..12).flat_map(|j| [1, 3].into_iter().filter(move |l| j >= *l).map(move |l| Obs { i: Some(j - l), j, d: (2.0 * l as f64, -(l as f64)), sig: 0.1 })).collect();
        let s = solve(12, &t, &obs, &vec![true; obs.len()], 1.0, 4);
        assert!(s.iter().enumerate().all(|(i, v)| (v.0 - 2.0 * (i as f64 - 4.0)).abs() < 1e-3 && (v.1 + i as f64 - 4.0).abs() < 1e-3), "{s:?}");
    }

    #[test]
    fn time_and_sweeps() {
        let a = minutes("2026-10-13", "12:59:30 PM").unwrap();
        assert!((minutes("2026-10-13", "1:00:00 PM").unwrap() - a - 0.5).abs() < 1e-6);
        assert!((minutes("2026-11-01", "00:00:00").unwrap() - minutes("2026-10-31", "11:59:00 PM").unwrap() - 1.0).abs() < 1e-6);
        assert!(minutes("today", "1:00").is_none());
        let t: Vec<f64> = (0..6).map(f64::from).collect();
        assert_eq!(sweeps(&[0.0, -1.0, -2.0, -2.0, -1.0, 0.0], &t), [0, 0, 0, 1, 1, 1]);
        assert_eq!(sweeps(&[0.0, 1.0, 2.0, 3.0, 4.0, 5.0], &t), [0; 6]);
    }

    /// Prints the whole analysis of real files as JSON lines: VANTERA_BIAS_DIRS = folders separated by ':',
    /// VANTERA_BIAS_SPOTS = "x,y,r;x,y,r" in px. For comparison with an independent program.
    #[test]
    fn real_series() {
        let (Ok(dirs), Ok(spots)) = (std::env::var("VANTERA_BIAS_DIRS"), std::env::var("VANTERA_BIAS_SPOTS")) else { return };
        let mut files: Vec<_> = dirs.split(':').flat_map(|d| std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path())).filter(|p| p.extension().is_some_and(|e| e == "ibw")).collect();
        files.sort_by_key(|p| p.file_name().unwrap().to_owned());
        let frames = files.iter().map(|p| read_frame(&p.file_name().unwrap().to_string_lossy(), &std::fs::read(p).unwrap()).unwrap()).collect();
        let t0 = std::time::Instant::now();
        let s = Series::new(frames, LATTICE_NM).unwrap();
        println!("#align {:.1} s, offsets {:?}, sweeps {}", t0.elapsed().as_secs_f64(), s.offset, s.offset.len());
        println!("SHIFT {}", serde_json::to_string(&s.shift).unwrap());
        println!("SUPPORT {}", serde_json::to_string(&s.support).unwrap());
        let spots: Vec<Spot> = spots
            .split(';')
            .map(|q| {
                let v: Vec<f64> = q.split(',').map(|v| v.parse().unwrap()).collect();
                Spot { x: v[0], y: v[1], r: v[2] }
            })
            .collect();
        for (i, p) in spots.iter().enumerate() {
            let others: Vec<Spot> = spots.iter().filter(|q| *q != p).copied().collect();
            let cur = spot_currents(&s, *p, &others);
            println!("CUR {}", serde_json::to_string(&cur).unwrap());
            let o = FactorOpts::default();
            let t = factor_test(&s, &cur, &o).unwrap();
            for f in &t.sweeps {
                println!("#spot {i} sweep {} k {:.3} ± {:.3} curv t {:+.2} n {}", f.sweep, f.k, f.k_err, f.curv_t, f.n);
            }
            println!("#  z {:+.2}  null {:?}", t.curv_z, null_test(&s, &spots, p.r, &o));
        }
    }
}
