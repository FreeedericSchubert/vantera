//! AFM height maps and optical microscope images: import, levelling, roughness,
//! grains, profiles, step heights, flake thickness, optical contrast, segmentation, edges and
//! correlation with Raman / PL maps. UI-independent and unit-tested on synthetic data.
//!
//! No material constants live here: layer thickness, contrast ranges and pixel size are
//! always entered by the user.

use serde::{Deserialize, Serialize};

/// A regular 2-D field (row-major, row 0 at the top). `dx` is the pixel size in `xy_unit`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Field {
    pub nx: usize,
    pub ny: usize,
    pub dx: f64,
    pub xy_unit: String,
    pub z_unit: String,
    pub z: Vec<f64>,
}

/// Largest grid a file may declare (2^28 points, 2 GB of f64).
pub const MAX_CELLS: usize = 1 << 28;

/// Grid size read from a file header: whole numbers, each side 2..=2^20, at most `MAX_CELLS` points.
pub fn grid_dims(nx: f64, ny: f64) -> Result<(usize, usize), String> {
    let ok = |v: f64| v.is_finite() && v.fract() == 0.0 && (2.0..=1048576.0).contains(&v);
    if !ok(nx) || !ok(ny) || nx * ny > MAX_CELLS as f64 {
        return Err(format!("the file declares an image of {nx} × {ny} points, which is not a valid size"));
    }
    Ok((nx as usize, ny as usize))
}

impl Field {
    /// Size invariants, checked on fields loaded from project files.
    pub fn check(&self) -> Result<(), String> {
        grid_dims(self.nx as f64, self.ny as f64)?;
        if self.z.len() != self.nx * self.ny {
            return Err(format!("a {} × {} field holds {} values", self.nx, self.ny, self.z.len()));
        }
        Ok(())
    }
    pub fn new(nx: usize, ny: usize, z: Vec<f64>) -> Self {
        Field { nx, ny, dx: 1.0, xy_unit: "px".into(), z_unit: String::new(), z }
    }
    pub fn at(&self, x: usize, y: usize) -> f64 {
        self.z[y * self.nx + x]
    }
    /// Smallest and largest finite value.
    pub fn range(&self) -> (f64, f64) {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &v in &self.z {
            if v.is_finite() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        if lo > hi { (0.0, 1.0) } else { (lo, hi) }
    }
    /// Bilinear value at a fractional pixel position (pixel centres at integers).
    pub fn sample(&self, x: f64, y: f64) -> Option<f64> {
        if self.nx == 0 || self.ny == 0 || !(x >= -0.5 && y >= -0.5 && x <= self.nx as f64 - 0.5 && y <= self.ny as f64 - 0.5) {
            return None;
        }
        let x = x.clamp(0.0, (self.nx - 1) as f64);
        let y = y.clamp(0.0, (self.ny - 1) as f64);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.nx - 1), (y0 + 1).min(self.ny - 1));
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        let a = self.at(x0, y0) * (1.0 - fx) + self.at(x1, y0) * fx;
        let b = self.at(x0, y1) * (1.0 - fx) + self.at(x1, y1) * fx;
        Some(a * (1.0 - fy) + b * fy)
    }
}

/// An RGB image (8 bit per channel, row-major).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Rgb {
    pub nx: usize,
    pub ny: usize,
    pub px: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Channel {
    Red,
    Green,
    Blue,
    #[default]
    Gray,
}

impl Channel {
    pub const ALL: [Channel; 4] = [Channel::Red, Channel::Green, Channel::Blue, Channel::Gray];
    pub fn name(self) -> &'static str {
        match self {
            Channel::Red => "Red",
            Channel::Green => "Green",
            Channel::Blue => "Blue",
            Channel::Gray => "Gray",
        }
    }
}

impl Rgb {
    /// One channel as a field of intensities 0..255. Gray = ITU-R BT.601 luma (0.299 R + 0.587 G + 0.114 B).
    pub fn channel(&self, c: Channel) -> Field {
        let z = self
            .px
            .chunks_exact(3)
            .map(|p| match c {
                Channel::Red => p[0] as f64,
                Channel::Green => p[1] as f64,
                Channel::Blue => p[2] as f64,
                Channel::Gray => 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64,
            })
            .collect();
        let mut f = Field::new(self.nx, self.ny, z);
        f.z_unit = "intensity".into();
        f
    }
}

// ---------------------------------------------------------------- import

/// Gwyddion Simple Field (.gsf): "Gwyddion Simple Field 1.0" header of key = value lines,
/// NUL padding to a multiple of 4 bytes, then XRes*YRes little-endian float32.
/// Lengths in metres become µm, heights in metres become nm.
pub fn parse_gsf(bytes: &[u8]) -> Result<Field, String> {
    let magic = b"Gwyddion Simple Field 1.0";
    if !bytes.starts_with(magic) {
        return Err("not a Gwyddion Simple Field file".into());
    }
    let nul = bytes.iter().position(|&b| b == 0).ok_or("the .gsf header has no end")?;
    let head = String::from_utf8_lossy(&bytes[..nul]);
    let mut xres = 0usize;
    let mut yres = 0usize;
    let mut xreal = None;
    let mut xy_units = String::from("m");
    let mut z_units = String::from("m");
    for line in head.lines().skip(1) {
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "XRes" => xres = v.parse().map_err(|_| "bad XRes")?,
            "YRes" => yres = v.parse().map_err(|_| "bad YRes")?,
            "XReal" => xreal = v.parse::<f64>().ok(),
            "XYUnits" => xy_units = v.to_string(),
            "ZUnits" => z_units = v.to_string(),
            _ => {}
        }
    }
    if xres == 0 || yres == 0 {
        return Err("the .gsf header has no XRes / YRes".into());
    }
    let (xres, yres) = grid_dims(xres as f64, yres as f64)?;
    let start = (nul / 4 + 1) * 4;
    let need = xres * yres * 4;
    if bytes.len() < start + need {
        return Err(format!("the .gsf file is too short: {xres}×{yres} points need {need} bytes of data"));
    }
    let mut z: Vec<f64> = bytes[start..start + need]
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64)
        .collect();
    let mut f = Field::new(xres, yres, vec![]);
    if z_units == "m" {
        z.iter_mut().for_each(|v| *v *= 1e9);
        f.z_unit = "nm".into();
    } else {
        f.z_unit = z_units;
    }
    f.z = z;
    if let Some(xr) = xreal {
        if xy_units == "m" {
            f.dx = xr * 1e6 / xres as f64;
            f.xy_unit = "µm".into();
        } else {
            f.dx = xr / xres as f64;
            f.xy_unit = xy_units;
        }
    }
    Ok(f)
}

fn numbers(line: &str) -> Vec<f64> {
    line.split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok())
        .collect()
}

/// A text matrix (one row of heights per line) or three-column X Y Z text on a regular grid.
/// Lines starting with `#` and lines without numbers are skipped. Units stay as given.
pub fn parse_text(text: &str) -> Result<Field, String> {
    let rows: Vec<Vec<f64>> = text
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .map(numbers)
        .filter(|r| !r.is_empty())
        .collect();
    if rows.is_empty() {
        return Err("no numbers in the file".into());
    }
    let w = rows[0].len();
    if w == 3 && rows.len() > 3 && rows.iter().all(|r| r.len() == 3) {
        return xyz_grid(&rows);
    }
    if w < 2 || rows.len() < 2 {
        return Err("a height map needs at least 2×2 values".into());
    }
    if rows.iter().any(|r| r.len() != w) {
        return Err("the rows of the matrix have different lengths".into());
    }
    let ny = rows.len();
    Ok(Field::new(w, ny, rows.into_iter().flatten().collect()))
}

fn xyz_grid(rows: &[Vec<f64>]) -> Result<Field, String> {
    let uniq = |k: usize| {
        let mut v: Vec<f64> = rows.iter().map(|r| r[k]).collect();
        v.sort_by(|a, b| a.total_cmp(b));
        v.dedup_by(|a, b| (*a - *b).abs() <= 1e-9 * (1.0 + b.abs()));
        v
    };
    let (xs, ys) = (uniq(0), uniq(1));
    if xs.len() * ys.len() != rows.len() || xs.len() < 2 || ys.len() < 2 {
        return Err("the X Y Z points are not a complete regular grid".into());
    }
    let idx = |v: &[f64], t: f64| v.iter().position(|a| (a - t).abs() <= 1e-9 * (1.0 + t.abs())).unwrap_or(0);
    let mut z = vec![f64::NAN; rows.len()];
    for r in rows {
        z[idx(&ys, r[1]) * xs.len() + idx(&xs, r[0])] = r[2];
    }
    let mut f = Field::new(xs.len(), ys.len(), z);
    f.dx = (xs[xs.len() - 1] - xs[0]) / (xs.len() - 1) as f64;
    f.xy_unit = String::new();
    Ok(f)
}

// ---------------------------------------------------------------- levelling

/// Solves the normal equations A·c = b (small, dense) by Gaussian elimination.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for i in 0..n {
        let p = (i..n).max_by(|&r, &s| a[r][i].abs().total_cmp(&a[s][i].abs()))?;
        if a[p][i].abs() < 1e-300 {
            return None;
        }
        a.swap(i, p);
        b.swap(i, p);
        for r in i + 1..n {
            let f = a[r][i] / a[i][i];
            for c in i..n {
                a[r][c] -= f * a[i][c];
            }
            b[r] -= f * b[i];
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        x[i] = (b[i] - (i + 1..n).map(|c| a[i][c] * x[c]).sum::<f64>()) / a[i][i];
    }
    Some(x)
}

fn poly_terms(order: usize, u: f64, v: f64) -> Vec<f64> {
    let mut t = vec![];
    for d in 0..=order {
        for i in 0..=d {
            t.push(u.powi((d - i) as i32) * v.powi(i as i32));
        }
    }
    t
}

/// Fits and subtracts a 2-D polynomial background of total order 1 (plane) to 3.
/// Only pixels where `mask` is true (all when None) take part in the fit; every pixel is corrected.
pub fn subtract_poly(f: &mut Field, order: usize, mask: Option<&[bool]>) -> Result<(), String> {
    let order = order.clamp(1, 3);
    let (sx, sy) = (2.0 / (f.nx.max(2) - 1) as f64, 2.0 / (f.ny.max(2) - 1) as f64);
    let uv = |x: usize, y: usize| (x as f64 * sx - 1.0, y as f64 * sy - 1.0);
    let nt = poly_terms(order, 0.0, 0.0).len();
    let mut a = vec![vec![0.0; nt]; nt];
    let mut b = vec![0.0; nt];
    let mut n = 0usize;
    for y in 0..f.ny {
        for x in 0..f.nx {
            let i = y * f.nx + x;
            if !f.z[i].is_finite() || mask.is_some_and(|m| !m[i]) {
                continue;
            }
            let (u, v) = uv(x, y);
            let t = poly_terms(order, u, v);
            for r in 0..nt {
                for c in 0..nt {
                    a[r][c] += t[r] * t[c];
                }
                b[r] += t[r] * f.z[i];
            }
            n += 1;
        }
    }
    if n < nt {
        return Err("too few points for this background".into());
    }
    let c = solve(a, b).ok_or("the background fit is singular")?;
    for y in 0..f.ny {
        for x in 0..f.nx {
            let (u, v) = uv(x, y);
            let bg: f64 = poly_terms(order, u, v).iter().zip(&c).map(|(t, c)| t * c).sum();
            f.z[y * f.nx + x] -= bg;
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineLevel {
    /// Subtract each row's median (removes offsets between scan lines).
    Median,
    /// Subtract a straight line fitted to each row (removes offset and tilt per line).
    Linear,
}

/// Scan-line levelling, row by row. Masked-out pixels (false) are ignored in the per-row estimate.
pub fn level_lines(f: &mut Field, how: LineLevel, mask: Option<&[bool]>) {
    for y in 0..f.ny {
        let row: Vec<(f64, f64)> = (0..f.nx)
            .filter(|&x| mask.is_none_or(|m| m[y * f.nx + x]))
            .map(|x| (x as f64, f.at(x, y)))
            .filter(|p| p.1.is_finite())
            .collect();
        if row.is_empty() {
            continue;
        }
        let (a, b) = match how {
            LineLevel::Median => (median(&row.iter().map(|p| p.1).collect::<Vec<_>>()), 0.0),
            LineLevel::Linear => linfit(&row),
        };
        for x in 0..f.nx {
            f.z[y * f.nx + x] -= a + b * x as f64;
        }
    }
}

/// Shifts the field so the median of the masked pixels (all when None) is zero.
pub fn zero_to(f: &mut Field, mask: Option<&[bool]>) {
    let v: Vec<f64> = f.z.iter().enumerate().filter(|(i, v)| v.is_finite() && mask.is_none_or(|m| m[*i])).map(|(_, v)| *v).collect();
    if v.is_empty() {
        return;
    }
    let m = median(&v);
    f.z.iter_mut().for_each(|z| *z -= m);
}

/// Shifts the field so its lowest finite value is zero (Gwyddion's "Fix Zero").
pub fn zero_lowest(f: &mut Field) {
    let m = f.z.iter().copied().filter(|v| v.is_finite()).fold(f64::INFINITY, f64::min);
    if m.is_finite() {
        f.z.iter_mut().for_each(|z| *z -= m);
    }
}

// ---------------------------------------------------------------- statistics

pub fn median(v: &[f64]) -> f64 {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if s.is_empty() {
        return f64::NAN;
    }
    s.sort_by(|a, b| a.total_cmp(b));
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { 0.5 * (s[n / 2 - 1] + s[n / 2]) }
}

/// Least-squares line through points: (intercept, slope).
pub fn linfit(p: &[(f64, f64)]) -> (f64, f64) {
    let n = p.len() as f64;
    if p.len() < 2 {
        return (p.first().map_or(0.0, |q| q.1), 0.0);
    }
    let (mx, my) = (p.iter().map(|q| q.0).sum::<f64>() / n, p.iter().map(|q| q.1).sum::<f64>() / n);
    let sxx: f64 = p.iter().map(|q| (q.0 - mx).powi(2)).sum();
    let sxy: f64 = p.iter().map(|q| (q.0 - mx) * (q.1 - my)).sum();
    let b = if sxx > 0.0 { sxy / sxx } else { 0.0 };
    (my - b * mx, b)
}

/// Surface roughness of the selected pixels, about their mean line (ISO 4287 / 25178 style
/// definitions applied to the area): Ra = mean |z − z̄|, Rq = RMS, Rp = max height above the
/// mean, Rv = max depth below it, Rz = Rp + Rv (peak to valley over the whole selection),
/// Rsk = skewness, Rku = kurtosis (3 for a Gaussian surface).
#[derive(Clone, Debug, PartialEq)]
pub struct Roughness {
    pub n: usize,
    pub mean: f64,
    pub ra: f64,
    pub rq: f64,
    pub rp: f64,
    pub rv: f64,
    pub rz: f64,
    pub rsk: f64,
    pub rku: f64,
}

pub fn roughness(f: &Field, mask: Option<&[bool]>) -> Option<Roughness> {
    let v: Vec<f64> = f.z.iter().enumerate().filter(|(i, v)| v.is_finite() && mask.is_none_or(|m| m[*i])).map(|(_, v)| *v).collect();
    roughness_of(&v)
}

pub fn roughness_of(v: &[f64]) -> Option<Roughness> {
    if v.len() < 2 {
        return None;
    }
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let ra = v.iter().map(|z| (z - mean).abs()).sum::<f64>() / n;
    let rq = (v.iter().map(|z| (z - mean).powi(2)).sum::<f64>() / n).sqrt();
    let rp = v.iter().map(|z| z - mean).fold(f64::NEG_INFINITY, f64::max);
    let rv = -v.iter().map(|z| z - mean).fold(f64::INFINITY, f64::min);
    let (rsk, rku) = if rq > 0.0 {
        (v.iter().map(|z| (z - mean).powi(3)).sum::<f64>() / n / rq.powi(3), v.iter().map(|z| (z - mean).powi(4)).sum::<f64>() / n / rq.powi(4))
    } else {
        (0.0, 0.0)
    };
    Some(Roughness { n: v.len(), mean, ra, rq, rp, rv, rz: rp + rv, rsk, rku })
}

/// Percentiles kept for an automatic threshold: a few tall particles otherwise stretch the
/// histogram so that the flake and the substrate fall into the same bins.
pub const OTSU_CLIP: (f64, f64) = (1.0, 99.0);

/// Otsu's threshold on the values between the OTSU_CLIP percentiles.
pub fn otsu_robust(v: &[f64]) -> f64 {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if s.len() < 20 {
        return otsu(&s);
    }
    s.sort_by(|a, b| a.total_cmp(b));
    let at = |q: f64| s[((q / 100.0) * (s.len() - 1) as f64).round() as usize];
    let (lo, hi) = (at(OTSU_CLIP.0), at(OTSU_CLIP.1));
    let c: Vec<f64> = s.iter().copied().filter(|x| *x >= lo && *x <= hi).collect();
    otsu(&c)
}

/// Otsu's threshold (maximum between-class variance) on a 256-bin histogram.
pub fn otsu(v: &[f64]) -> f64 {
    let v: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return 0.0;
    }
    let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if hi <= lo {
        return lo;
    }
    const B: usize = 256;
    let w = (hi - lo) / B as f64;
    let mut h = [0f64; B];
    for x in &v {
        h[(((x - lo) / w) as usize).min(B - 1)] += 1.0;
    }
    let total = v.len() as f64;
    let sum_all: f64 = (0..B).map(|i| i as f64 * h[i]).sum();
    let (mut wb, mut sb, mut best, mut at) = (0.0, 0.0, -1.0, 0usize);
    for i in 0..B {
        wb += h[i];
        if wb == 0.0 {
            continue;
        }
        let wf = total - wb;
        if wf == 0.0 {
            break;
        }
        sb += i as f64 * h[i];
        let (mb, mf) = (sb / wb, (sum_all - sb) / wf);
        let between = wb * wf * (mb - mf).powi(2);
        if between > best {
            best = between;
            at = i;
        }
    }
    lo + (at as f64 + 1.0) * w
}

/// Most frequent value (centre of the fullest of 256 histogram bins), e.g. the bare substrate
/// in an optical image that is mostly substrate.
pub fn histogram_mode(v: &[f64]) -> f64 {
    let v: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return f64::NAN;
    }
    let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if hi <= lo {
        return lo;
    }
    const B: usize = 256;
    let w = (hi - lo) / B as f64;
    let mut h = [0usize; B];
    for x in &v {
        h[(((x - lo) / w) as usize).min(B - 1)] += 1;
    }
    let i = (0..B).max_by_key(|&i| h[i]).unwrap_or(0);
    lo + (i as f64 + 0.5) * w
}

// ---------------------------------------------------------------- grains / segmentation

#[derive(Clone, Debug)]
pub struct Grain {
    pub id: usize,
    pub pixels: usize,
    /// Area in xy_unit².
    pub area: f64,
    /// Diameter of the circle with the same area.
    pub eq_diameter: f64,
    pub mean: f64,
    pub max: f64,
    pub cx: f64,
    pub cy: f64,
    pub touches_edge: bool,
    /// Pixels / bounding-box pixels: 1.0 for a filled rectangle.
    pub rect_fill: f64,
}

impl Grain {
    /// A filled rectangle on the image edge covering at least 1 % of the image: in a stitched map this is
    /// a tile with its own height offset, not a flake.
    pub fn looks_like_tile(&self, image_px: usize) -> bool {
        self.touches_edge && self.rect_fill >= TILE_FILL && self.pixels * 100 >= image_px
    }
}

pub const TILE_FILL: f64 = 0.95;

/// Connected regions (4-neighbour) of `mask`, smaller ones than `min_px` dropped.
/// Returns a label map (0 = none, k = grain k) and the grains sorted by size, largest first.
pub fn label(f: &Field, mask: &[bool], min_px: usize) -> (Vec<usize>, Vec<Grain>) {
    let (nx, ny) = (f.nx, f.ny);
    let mut lab = vec![0usize; nx * ny];
    let mut regions: Vec<Vec<usize>> = vec![];
    for s in 0..nx * ny {
        if !mask[s] || lab[s] != 0 {
            continue;
        }
        let id = regions.len() + 1;
        let mut stack = vec![s];
        let mut px = vec![];
        lab[s] = id;
        while let Some(i) = stack.pop() {
            px.push(i);
            let (x, y) = (i % nx, i / nx);
            let mut push = |j: usize| {
                if mask[j] && lab[j] == 0 {
                    lab[j] = id;
                    stack.push(j);
                }
            };
            if x > 0 {
                push(i - 1);
            }
            if x + 1 < nx {
                push(i + 1);
            }
            if y > 0 {
                push(i - nx);
            }
            if y + 1 < ny {
                push(i + nx);
            }
        }
        regions.push(px);
    }
    let mut keep: Vec<Vec<usize>> = regions.into_iter().filter(|r| r.len() >= min_px.max(1)).collect();
    keep.sort_by_key(|r| std::cmp::Reverse(r.len()));
    let mut out = vec![0usize; nx * ny];
    let a1 = f.dx * f.dx;
    let grains = keep
        .iter()
        .enumerate()
        .map(|(k, px)| {
            let zs: Vec<f64> = px.iter().map(|&i| f.z[i]).filter(|v| v.is_finite()).collect();
            let (mut sx, mut sy, mut edge) = (0.0, 0.0, false);
            let (mut x0, mut x1, mut y0, mut y1) = (nx, 0, ny, 0);
            for &i in px {
                out[i] = k + 1;
                let (x, y) = (i % nx, i / nx);
                (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
                sx += x as f64;
                sy += y as f64;
                edge |= x == 0 || y == 0 || x + 1 == nx || y + 1 == ny;
            }
            let n = px.len() as f64;
            let area = n * a1;
            Grain {
                id: k + 1,
                pixels: px.len(),
                area,
                eq_diameter: 2.0 * (area / std::f64::consts::PI).sqrt(),
                mean: if zs.is_empty() { f64::NAN } else { zs.iter().sum::<f64>() / zs.len() as f64 },
                max: zs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                cx: sx / n * f.dx,
                cy: sy / n * f.dx,
                touches_edge: edge,
                rect_fill: n / ((x1 + 1 - x0) * (y1 + 1 - y0)) as f64,
            }
        })
        .collect();
    (out, grains)
}

/// Pixels of a labelled region that have a 4-neighbour outside it (region outlines).
pub fn boundary(lab: &[usize], nx: usize, ny: usize) -> Vec<bool> {
    let mut b = vec![false; nx * ny];
    for y in 0..ny {
        for x in 0..nx {
            let i = y * nx + x;
            let l = lab[i];
            if l == 0 {
                continue;
            }
            let other = |j: usize| lab[j] != l;
            b[i] = x == 0 || y == 0 || x + 1 == nx || y + 1 == ny || other(i - 1) || other(i + 1) || other(i - nx) || other(i + nx);
        }
    }
    b
}

/// Sobel gradient magnitude (edges of flakes in optical or AFM images).
pub fn sobel(f: &Field) -> Field {
    let (nx, ny) = (f.nx, f.ny);
    let g = |x: isize, y: isize| f.at(x.clamp(0, nx as isize - 1) as usize, y.clamp(0, ny as isize - 1) as usize);
    let mut z = vec![0.0; nx * ny];
    for y in 0..ny as isize {
        for x in 0..nx as isize {
            let gx = g(x + 1, y - 1) + 2.0 * g(x + 1, y) + g(x + 1, y + 1) - g(x - 1, y - 1) - 2.0 * g(x - 1, y) - g(x - 1, y + 1);
            let gy = g(x - 1, y + 1) + 2.0 * g(x, y + 1) + g(x + 1, y + 1) - g(x - 1, y - 1) - 2.0 * g(x, y - 1) - g(x + 1, y - 1);
            z[y as usize * nx + x as usize] = (gx * gx + gy * gy).sqrt() / 8.0;
        }
    }
    Field { z, z_unit: format!("|∇| ({}/px)", f.z_unit), ..f.clone() }
}

// ---------------------------------------------------------------- profiles and steps

/// Heights along the straight line p0 → p1 (pixel coordinates), `n` points, bilinear.
/// Returns (distance in xy_unit, height).
pub fn profile(f: &Field, p0: (f64, f64), p1: (f64, f64), n: usize) -> Vec<(f64, f64)> {
    let n = n.max(2);
    let len = ((p1.0 - p0.0).powi(2) + (p1.1 - p0.1).powi(2)).sqrt();
    (0..n)
        .filter_map(|k| {
            let t = k as f64 / (n - 1) as f64;
            let (x, y) = (p0.0 + t * (p1.0 - p0.0), p0.1 + t * (p1.1 - p0.1));
            f.sample(x, y).map(|z| (t * len * f.dx, z))
        })
        .collect()
}

/// A step between two height levels, split by Otsu's threshold.
#[derive(Clone, Debug)]
pub struct Step {
    pub threshold: f64,
    pub low: f64,
    pub high: f64,
    /// high − low (medians of the two levels).
    pub height: f64,
    /// Standard error of the difference of the two level means: sqrt(s_low²/n_low + s_high²/n_high).
    pub se: f64,
    pub n_low: usize,
    pub n_high: usize,
}

/// Each level of a step must hold at least this fraction of the points.
pub const STEP_MIN_FRACTION: f64 = 0.05;

/// Step height from a set of heights (a profile or a region) containing two levels.
/// `edge_trim` drops that fraction of each level closest to the threshold (the slope of the step).
pub fn step_height(v: &[f64], edge_trim: f64) -> Option<Step> {
    let v: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if v.len() < 4 {
        return None;
    }
    let t = otsu_robust(&v);
    let mut lo: Vec<f64> = v.iter().copied().filter(|&x| x < t).collect();
    let mut hi: Vec<f64> = v.iter().copied().filter(|&x| x >= t).collect();
    // narrow spikes (particles, folds) are not a second level
    let need = (v.len() as f64 * STEP_MIN_FRACTION).ceil() as usize;
    if lo.len() < need || hi.len() < need {
        return None;
    }
    let trim = edge_trim.clamp(0.0, 0.45);
    lo.sort_by(|a, b| a.total_cmp(b));
    hi.sort_by(|a, b| a.total_cmp(b));
    let kl = (lo.len() as f64 * trim) as usize;
    let kh = (hi.len() as f64 * trim) as usize;
    lo.truncate(lo.len() - kl);
    hi.drain(..kh);
    if lo.len() < 2 || hi.len() < 2 {
        return None;
    }
    let var = |s: &[f64]| {
        let m = s.iter().sum::<f64>() / s.len() as f64;
        s.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (s.len() - 1) as f64
    };
    let (low, high) = (median(&lo), median(&hi));
    Some(Step {
        threshold: t,
        low,
        high,
        height: high - low,
        se: (var(&lo) / lo.len() as f64 + var(&hi) / hi.len() as f64).sqrt(),
        n_low: lo.len(),
        n_high: hi.len(),
    })
}

/// Flake thickness: median of the flake pixels minus the median of the substrate pixels.
/// The substrate is every pixel outside all grains that is at least `gap` pixels from a grain
/// (to skip the edge slopes). The layer count is only given when a layer thickness is entered.
#[derive(Clone, Debug)]
pub struct Thickness {
    pub flake: f64,
    pub substrate: f64,
    pub thickness: f64,
    pub se: f64,
    pub n_flake: usize,
    pub n_substrate: usize,
    pub layers: Option<f64>,
}

pub fn flake_thickness(f: &Field, lab: &[usize], grain: usize, gap: usize, layer: Option<f64>) -> Option<Thickness> {
    let (nx, ny) = (f.nx, f.ny);
    // distance (in pixels, chessboard) to the nearest grain pixel, capped at gap+1
    let any: Vec<bool> = lab.iter().map(|&l| l != 0).collect();
    let mut near = any.clone();
    for _ in 0..gap {
        let prev = near.clone();
        for y in 0..ny {
            for x in 0..nx {
                if prev[y * nx + x] {
                    continue;
                }
                let mut hit = false;
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                    let (xx, yy) = (x as i32 + dx, y as i32 + dy);
                    if xx >= 0 && yy >= 0 && (xx as usize) < nx && (yy as usize) < ny && prev[yy as usize * nx + xx as usize] {
                        hit = true;
                    }
                }
                near[y * nx + x] = hit;
            }
        }
    }
    let flake: Vec<f64> = (0..nx * ny).filter(|&i| lab[i] == grain).map(|i| f.z[i]).filter(|v| v.is_finite()).collect();
    let sub: Vec<f64> = (0..nx * ny).filter(|&i| !near[i]).map(|i| f.z[i]).filter(|v| v.is_finite()).collect();
    if flake.len() < 2 || sub.len() < 2 {
        return None;
    }
    let sd = |s: &[f64]| {
        let m = s.iter().sum::<f64>() / s.len() as f64;
        (s.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (s.len() - 1) as f64).sqrt()
    };
    let (a, b) = (median(&flake), median(&sub));
    let se = (sd(&flake).powi(2) / flake.len() as f64 + sd(&sub).powi(2) / sub.len() as f64).sqrt();
    Some(Thickness {
        flake: a,
        substrate: b,
        thickness: a - b,
        se,
        n_flake: flake.len(),
        n_substrate: sub.len(),
        layers: layer.filter(|l| *l > 0.0).map(|l| (a - b) / l),
    })
}

// ---------------------------------------------------------------- optical

/// Optical contrast C = (I_substrate − I) / I_substrate for every pixel.
/// Flakes that look darker than the substrate get positive contrast.
pub fn contrast(f: &Field, substrate: f64) -> Field {
    let z = f.z.iter().map(|&i| if substrate != 0.0 { (substrate - i) / substrate } else { f64::NAN }).collect();
    Field { z, z_unit: "contrast".into(), ..f.clone() }
}

/// Polynomial order of the substrate background for `contrast_flat` (vignetting is smooth and radial).
pub const FLAT_ORDER: usize = 3;
/// Pixels more than this many MADs from the background take no part in the next background fit.
pub const FLAT_REJECT_MAD: f64 = 2.5;

/// Optical contrast against a smooth substrate background B(x, y) instead of one substrate value:
/// C = (B − I) / B. B is a polynomial (FLAT_ORDER) fitted to the substrate pixels; flakes are
/// rejected iteratively as outliers. Corrects vignetting and uneven illumination.
/// Returns the contrast field and the median of B.
pub fn contrast_flat(f: &Field) -> Result<(Field, f64), String> {
    let mut mask: Option<Vec<bool>> = None;
    let mut bg = f.z.clone();
    for _ in 0..3 {
        let mut r = f.clone();
        subtract_poly(&mut r, FLAT_ORDER, mask.as_deref())?;
        bg = f.z.iter().zip(&r.z).map(|(z, d)| z - d).collect();
        let res: Vec<f64> = r.z.iter().copied().filter(|v| v.is_finite()).collect();
        let m = median(&res);
        let mad = median(&res.iter().map(|v| (v - m).abs()).collect::<Vec<_>>()).max(1e-12);
        mask = Some(r.z.iter().map(|v| v.is_finite() && (v - m).abs() <= FLAT_REJECT_MAD * mad).collect());
    }
    let z = f.z.iter().zip(&bg).map(|(&i, &b)| if b > 0.0 { (b - i) / b } else { f64::NAN }).collect();
    let bgs: Vec<f64> = bg.iter().copied().filter(|v| v.is_finite()).collect();
    Ok((Field { z, z_unit: "contrast".into(), ..f.clone() }, median(&bgs)))
}

/// A contrast range entered by the user, with its label (e.g. "1L" for 0.05–0.12 in their setup).
#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub label: String,
    pub lo: f64,
    pub hi: f64,
}

/// Parses "0.05-0.12: 1L; 0.12-0.20: 2L" (also "0.05..0.12=1L", one per line).
pub fn parse_classes(s: &str) -> Result<Vec<Class>, String> {
    let mut out = vec![];
    for part in s.split([';', '\n']).map(str::trim).filter(|p| !p.is_empty()) {
        let (range, label) = part.split_once([':', '=']).ok_or_else(|| format!("“{part}”: write range: label, e.g. 0.05-0.12: 1L"))?;
        let range = range.trim().replace("..", " ").replace(" to ", " ");
        // a minus sign right after a number separates the two ends
        let mut cut = None;
        let b = range.as_bytes();
        for i in 1..b.len() {
            if (b[i] == b'-' || b[i] == b' ') && (b[i - 1].is_ascii_digit() || b[i - 1] == b'.') {
                cut = Some(i);
                break;
            }
        }
        let i = cut.ok_or_else(|| format!("“{part}”: the range needs two numbers"))?;
        let lo: f64 = range[..i].trim().parse().map_err(|_| format!("“{part}”: bad lower end"))?;
        let hi: f64 = range[i + 1..].trim().trim_start_matches('-').trim().parse().map_err(|_| format!("“{part}”: bad upper end"))?;
        let hi = if range[i + 1..].trim().starts_with('-') && range.as_bytes()[i] == b'-' { -hi } else { hi };
        out.push(Class { label: label.trim().to_string(), lo: lo.min(hi), hi: lo.max(hi) });
    }
    Ok(out)
}

// ---------------------------------------------------------------- correlation with spectral maps

/// Places a Raman / PL map on an image: image position (in xy_unit) =
/// offset + scale · R(rotation) · (map position). Entered by the user.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub ox: f64,
    pub oy: f64,
    pub scale: f64,
    pub rot_deg: f64,
    /// The map's Y axis points up (stage coordinates) while image rows go down.
    pub flip_y: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Placement { ox: 0.0, oy: 0.0, scale: 1.0, rot_deg: 0.0, flip_y: false }
    }
}

impl Placement {
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let y = if self.flip_y { -y } else { y };
        let (s, c) = self.rot_deg.to_radians().sin_cos();
        (self.ox + self.scale * (c * x - s * y), self.oy + self.scale * (s * x + c * y))
    }
    /// The placement that maps three or more control points (map → image) best in the
    /// least-squares sense, as a similarity (offset, scale, rotation; no shear).
    pub fn from_points(pairs: &[((f64, f64), (f64, f64))], flip_y: bool) -> Option<Placement> {
        if pairs.len() < 2 {
            return None;
        }
        let n = pairs.len() as f64;
        let m: Vec<((f64, f64), (f64, f64))> = pairs.iter().map(|&((x, y), q)| ((x, if flip_y { -y } else { y }), q)).collect();
        let (mx, my) = (m.iter().map(|p| p.0.0).sum::<f64>() / n, m.iter().map(|p| p.0.1).sum::<f64>() / n);
        let (ix, iy) = (m.iter().map(|p| p.1.0).sum::<f64>() / n, m.iter().map(|p| p.1.1).sum::<f64>() / n);
        let (mut a, mut b, mut d) = (0.0, 0.0, 0.0);
        for &((x, y), (u, v)) in &m {
            let (x, y, u, v) = (x - mx, y - my, u - ix, v - iy);
            a += x * u + y * v;
            b += x * v - y * u;
            d += x * x + y * y;
        }
        if d <= 0.0 {
            return None;
        }
        let (a, b) = (a / d, b / d);
        let scale = (a * a + b * b).sqrt();
        let rot = b.atan2(a);
        let (s, c) = rot.sin_cos();
        Some(Placement { ox: ix - scale * (c * mx - s * my), oy: iy - scale * (s * mx + c * my), scale, rot_deg: rot.to_degrees(), flip_y })
    }
}

/// Pearson and Spearman correlation and a straight line y = a + b·x.
#[derive(Clone, Debug)]
pub struct Correlation {
    pub n: usize,
    pub pearson: f64,
    pub spearman: f64,
    pub intercept: f64,
    pub slope: f64,
}

fn ranks(v: &[f64]) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by(|&a, &b| v[a].total_cmp(&v[b]));
    let mut r = vec![0.0; v.len()];
    let mut i = 0;
    while i < idx.len() {
        let mut j = i;
        while j + 1 < idx.len() && v[idx[j + 1]] == v[idx[i]] {
            j += 1;
        }
        let avg = (i + j) as f64 / 2.0 + 1.0;
        for k in i..=j {
            r[idx[k]] = avg;
        }
        i = j + 1;
    }
    r
}

fn pearson(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len() as f64;
    let (mx, my) = (x.iter().sum::<f64>() / n, y.iter().sum::<f64>() / n);
    let sxy: f64 = x.iter().zip(y).map(|(a, b)| (a - mx) * (b - my)).sum();
    let sxx: f64 = x.iter().map(|a| (a - mx).powi(2)).sum();
    let syy: f64 = y.iter().map(|b| (b - my).powi(2)).sum();
    if sxx > 0.0 && syy > 0.0 { sxy / (sxx * syy).sqrt() } else { f64::NAN }
}

pub fn correlate(p: &[(f64, f64)]) -> Option<Correlation> {
    let p: Vec<(f64, f64)> = p.iter().copied().filter(|q| q.0.is_finite() && q.1.is_finite()).collect();
    if p.len() < 3 {
        return None;
    }
    let x: Vec<f64> = p.iter().map(|q| q.0).collect();
    let y: Vec<f64> = p.iter().map(|q| q.1).collect();
    let (a, b) = linfit(&p);
    Some(Correlation { n: p.len(), pearson: pearson(&x, &y), spearman: pearson(&ranks(&x), &ranks(&y)), intercept: a, slope: b })
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    fn tilted_step(nx: usize, ny: usize, step: f64) -> Field {
        let z = (0..nx * ny)
            .map(|i| {
                let (x, y) = ((i % nx) as f64, (i / nx) as f64);
                0.02 * x - 0.01 * y + 3.0 + if (20..40).contains(&(i % nx)) && (20..40).contains(&(i / nx)) { step } else { 0.0 }
            })
            .collect();
        Field::new(nx, ny, z)
    }

    #[test]
    fn gsf_round_trip() {
        let mut head = b"Gwyddion Simple Field 1.0\nXRes = 3\nYRes = 2\nXReal = 3e-06\nYReal = 2e-06\nXYUnits = m\nZUnits = m\n".to_vec();
        head.push(0);
        while head.len() % 4 != 0 {
            head.push(0);
        }
        for v in [1e-9f32, 2e-9, 3e-9, 4e-9, 5e-9, 6e-9] {
            head.extend(v.to_le_bytes());
        }
        let f = parse_gsf(&head).unwrap();
        assert_eq!((f.nx, f.ny), (3, 2));
        assert!((f.dx - 1.0).abs() < 1e-9 && f.xy_unit == "µm" && f.z_unit == "nm");
        assert!((f.at(2, 1) - 6.0).abs() < 1e-5);
    }

    #[test]
    fn text_matrix_and_xyz() {
        let f = parse_text("# h\n1 2 3\n4 5 6\n").unwrap();
        assert_eq!((f.nx, f.ny), (3, 2));
        let g = parse_text("0 0 1\n1 0 2\n0 1 3\n1 1 4\n").unwrap();
        assert_eq!((g.nx, g.ny), (2, 2));
        assert_eq!(g.at(1, 1), 4.0);
        assert!((g.dx - 1.0).abs() < 1e-12);
    }

    #[test]
    fn plane_levelling_with_mask_recovers_step() {
        let mut f = tilted_step(60, 60, 5.0);
        let mask: Vec<bool> = (0..3600).map(|i| !((20..40).contains(&(i % 60)) && (20..40).contains(&(i / 60)))).collect();
        subtract_poly(&mut f, 1, Some(&mask)).unwrap();
        let r = roughness(&f, Some(&mask)).unwrap();
        assert!(r.rq < 1e-9, "substrate is flat after levelling: {}", r.rq);
        assert!((f.at(30, 30) - 5.0).abs() < 1e-9);
        let (lab, grains) = label(&f, &f.z.iter().map(|&z| z > otsu(&f.z)).collect::<Vec<_>>(), 5);
        assert_eq!(grains.len(), 1);
        assert_eq!(grains[0].pixels, 400);
        let t = flake_thickness(&f, &lab, 1, 2, Some(2.5)).unwrap();
        assert!((t.thickness - 5.0).abs() < 1e-9);
        assert!((t.layers.unwrap() - 2.0).abs() < 1e-9);
        assert!(flake_thickness(&f, &lab, 1, 2, None).unwrap().layers.is_none());
    }

    #[test]
    fn line_levelling_removes_row_offsets() {
        let mut f = Field::new(10, 4, (0..40).map(|i| (i / 10) as f64 * 7.0 + 0.1 * (i % 10) as f64).collect());
        level_lines(&mut f, LineLevel::Linear, None);
        assert!(f.z.iter().all(|v| v.abs() < 1e-9));
        let mut g = Field::new(5, 2, vec![1., 1., 1., 9., 1., 5., 5., 5., 5., 5.]);
        level_lines(&mut g, LineLevel::Median, None);
        assert_eq!(g.at(3, 0), 8.0);
        assert_eq!(g.at(0, 1), 0.0);
    }

    #[test]
    fn roughness_of_square_wave() {
        // ±1 square wave: Ra = Rq = 1, Rz = 2, Rsk = 0, Rku = 1
        let v: Vec<f64> = (0..100).map(|i| if i % 2 == 0 { 1.0 } else { -1.0 }).collect();
        let r = roughness_of(&v).unwrap();
        assert!((r.ra - 1.0).abs() < 1e-12 && (r.rq - 1.0).abs() < 1e-12 && (r.rz - 2.0).abs() < 1e-12);
        assert!(r.rsk.abs() < 1e-12 && (r.rku - 1.0).abs() < 1e-12);
    }

    #[test]
    fn step_from_profile() {
        let f = {
            let mut f = tilted_step(60, 60, 4.0);
            subtract_poly(&mut f, 1, Some(&(0..3600).map(|i| (i % 60) < 15).collect::<Vec<_>>())).unwrap();
            f
        };
        let p = profile(&f, (5.0, 30.0), (55.0, 30.0), 101);
        let s = step_height(&p.iter().map(|q| q.1).collect::<Vec<_>>(), 0.1).unwrap();
        assert!((s.height - 4.0).abs() < 1e-6, "{}", s.height);
        assert!((p.last().unwrap().0 - 50.0).abs() < 1e-9);
    }

    #[test]
    fn optical_contrast_classes_and_edges() {
        let rgb = Rgb { nx: 4, ny: 1, px: vec![200, 200, 200, 180, 180, 180, 200, 200, 200, 200, 200, 200] };
        let g = rgb.channel(Channel::Green);
        let sub = histogram_mode(&g.z);
        assert!((sub - 200.0).abs() < 1.0);
        let c = contrast(&g, 200.0);
        assert!((c.z[1] - 0.1).abs() < 1e-12 && c.z[0] == 0.0);
        let cl = parse_classes("0.05-0.12: 1L; 0.12 - 0.2 : 2L").unwrap();
        assert_eq!(cl[0], Class { label: "1L".into(), lo: 0.05, hi: 0.12 });
        assert_eq!(cl[1].hi, 0.2);
        assert!(parse_classes("0.1: 1L").is_err());
        let e = sobel(&g);
        assert!(e.z[0] > 0.0 && e.z[3] == 0.0);
    }

    #[test]
    fn placement_and_correlation() {
        let truth = Placement { ox: 3.0, oy: -2.0, scale: 0.5, rot_deg: 30.0, flip_y: true };
        let pairs: Vec<_> = [(0.0, 0.0), (10.0, 0.0), (0.0, 7.0), (4.0, 4.0)].iter().map(|&(x, y)| ((x, y), truth.apply(x, y))).collect();
        let p = Placement::from_points(&pairs, true).unwrap();
        assert!((p.scale - 0.5).abs() < 1e-9 && (p.rot_deg - 30.0).abs() < 1e-9 && (p.ox - 3.0).abs() < 1e-9);
        let c = correlate(&[(1.0, 2.0), (2.0, 4.1), (3.0, 5.9), (4.0, 8.0)]).unwrap();
        assert!(c.pearson > 0.99 && (c.spearman - 1.0).abs() < 1e-12 && (c.slope - 2.0).abs() < 0.1);
    }

    #[test]
    fn zero_lowest_sets_minimum_to_zero() {
        let mut f = Field::new(2, 2, vec![3.0, f64::NAN, -2.0, 5.0]);
        zero_lowest(&mut f);
        assert_eq!(f.z[0], 5.0);
        assert_eq!(f.z[2], 0.0);
        assert_eq!(f.z[3], 7.0);
        assert!(f.z[1].is_nan());
    }

    #[test]
    fn spikes_are_not_a_step_and_tiles_are_found() {
        let mut v = vec![0.0; 1000];
        v[300] = 45.0;
        v[301] = 40.0;
        v[700] = 44.0;
        assert!(step_height(&v, 0.1).is_none());
        // a 1 nm step with a few 50 nm particles: the robust threshold still splits at the step
        let mut w: Vec<f64> = (0..1000).map(|i| if i < 500 { 0.0 } else { 1.0 } + 0.01 * ((i * 7) % 5) as f64).collect();
        w[100] = 50.0;
        w[600] = 55.0;
        let st = step_height(&w, 0.1).unwrap();
        assert!((st.height - 1.0).abs() < 0.05, "{}", st.height);
        // a stitched tile: an offset rectangle in the corner
        let (nx, ny) = (60, 40);
        let z: Vec<f64> = (0..nx * ny).map(|i| if i % nx < 25 && i / nx < 15 { 12.0 } else { 0.0 }).collect();
        let f = Field::new(nx, ny, z.clone());
        let (_, g) = label(&f, &z.iter().map(|&v| v > 6.0).collect::<Vec<_>>(), 5);
        assert!(g[0].looks_like_tile(nx * ny));
    }

    #[test]
    fn flat_field_removes_vignetting() {
        let (nx, ny) = (80, 60);
        let z: Vec<f64> = (0..nx * ny)
            .map(|i| {
                let (x, y) = ((i % nx) as f64 / nx as f64 - 0.5, (i / nx) as f64 / ny as f64 - 0.5);
                let b = 200.0 * (1.0 - 0.8 * (x * x + y * y));
                if (30..45).contains(&(i % nx)) && (20..35).contains(&(i / nx)) { 0.9 * b } else { b }
            })
            .collect();
        let (c, _) = contrast_flat(&Field::new(nx, ny, z)).unwrap();
        assert!((c.at(37, 27) - 0.1).abs() < 0.01, "{}", c.at(37, 27));
        assert!(c.at(2, 2).abs() < 0.01 && c.at(77, 57).abs() < 0.01, "{} {}", c.at(2, 2), c.at(77, 57));
    }
}
