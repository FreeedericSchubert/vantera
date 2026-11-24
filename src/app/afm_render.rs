//! Pictures of AFM maps for export: the 2D map or the 3D surface drawn in software at any size
//! (independent of the window), with a colour bar and a scale bar, saved as PNG.
//! The 3D surface uses the same orthographic projection as the on-screen view, so a length along
//! one side of the base is drawn to scale and the 3D scale bar runs along the front base edge.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use eframe::egui::Color32;

use crate::engine::afm::Field;
use crate::graph::{self, Palette};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Corner {
    BottomLeft,
    BottomRight,
    TopLeft,
    TopRight,
}

impl Corner {
    pub const ALL: [Corner; 4] = [Corner::BottomLeft, Corner::BottomRight, Corner::TopLeft, Corner::TopRight];
    pub fn name(self) -> &'static str {
        match self {
            Corner::BottomLeft => "bottom left",
            Corner::BottomRight => "bottom right",
            Corner::TopLeft => "top left",
            Corner::TopRight => "top right",
        }
    }
    pub fn right(self) -> bool {
        matches!(self, Corner::BottomRight | Corner::TopRight)
    }
    pub fn top(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::TopRight)
    }
}

/// Scale bar settings (window state, not saved with the project).
#[derive(Clone, Debug)]
pub struct ScaleBar {
    pub show: bool,
    /// Length in the image's length unit; empty picks a round length automatically.
    pub length: String,
    pub corner: Corner,
    pub white: bool,
}

impl Default for ScaleBar {
    fn default() -> Self {
        ScaleBar { show: true, length: String::new(), corner: Corner::BottomLeft, white: true }
    }
}

impl ScaleBar {
    /// Bar length in the image's length unit, or None when the pixel size is unknown.
    pub fn length_for(&self, f: &Field) -> Option<f64> {
        if !(f.dx > 0.0) || f.xy_unit.is_empty() || f.xy_unit == "px" || f.nx < 2 {
            return None;
        }
        let total = f.nx as f64 * f.dx;
        if let Ok(v) = self.length.trim().replace(',', ".").parse::<f64>() {
            if v > 0.0 && v <= total {
                return Some(v);
            }
        }
        Some(auto_len(total / 5.0))
    }
    pub fn label(len: f64, f: &Field) -> String {
        format!("{} {}", super::draw::sig(len), f.xy_unit)
    }
}

/// A round length (1, 2 or 5 × 10ⁿ) not longer than `want`.
pub fn auto_len(want: f64) -> f64 {
    let mag = 10f64.powf(want.log10().floor());
    [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * mag).filter(|l| *l <= want * (1.0 + 1e-9)).last().unwrap_or(mag)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Background {
    White,
    Black,
    Transparent,
}

impl Background {
    pub const ALL: [Background; 3] = [Background::White, Background::Black, Background::Transparent];
    pub fn name(self) -> &'static str {
        match self {
            Background::White => "white",
            Background::Black => "black",
            Background::Transparent => "transparent",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Export {
    pub width: u32,
    pub height: u32,
    pub background: Background,
    pub colorbar: bool,
    pub scale: ScaleBar,
}

impl Export {
    /// Text and axis colour on the background.
    fn fg(&self) -> [u8; 3] {
        match self.background {
            Background::White => [20, 20, 20],
            Background::Black => [240, 240, 240],
            Background::Transparent => {
                if self.scale.white {
                    [255, 255, 255]
                } else {
                    [0, 0, 0]
                }
            }
        }
    }
    fn font_px(&self) -> f32 {
        (self.width.min(self.height) as f32 * 0.03).max(12.0)
    }
}

/// Orthographic projection of the 3D view (same formulas as the on-screen surface).
pub struct Proj {
    cy: f64,
    sy: f64,
    cp: f64,
    sp: f64,
    w: f64,
    h: f64,
    m: f64,
    lo: f64,
    zfac: f64,
}

impl Proj {
    pub fn new(f: &Field, yaw: f64, pitch: f64, exag: f64) -> Self {
        let (lo, hi) = f.range();
        let span = if hi > lo { hi - lo } else { 1.0 };
        let (w, h) = (f.nx as f64, f.ny as f64);
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        // shape only: the full height range is a quarter of the longer side, times the slider
        Proj { cy, sy, cp, sp, w, h, m: w.max(h), lo: if lo.is_finite() { lo } else { 0.0 }, zfac: 0.25 * exag / span }
    }
    /// Height in projected units above the base (the lowest point).
    pub fn wz(&self, z: f64) -> f64 {
        if z.is_finite() {
            (z - self.lo) * self.zfac
        } else {
            0.0
        }
    }
    /// World coordinates (u, v) of a pixel position.
    fn uv(&self, x: f64, y: f64) -> (f64, f64) {
        ((x - self.w / 2.0) / self.m, (y - self.h / 2.0) / self.m)
    }
    /// Screen x, screen y (down) and nearness of a pixel position at a projected height.
    pub fn at(&self, x: f64, y: f64, wz: f64) -> (f64, f64, f64) {
        let (u, v) = self.uv(x, y);
        let (a, b) = (u * self.cy - v * self.sy, u * self.sy + v * self.cy);
        (a, b * self.sp - wz * self.cp, b * self.cp + wz * self.sp)
    }
    /// Scale bar of the 3D view: end points (projected units, left first) of a bar `len_px` pixels
    /// long, lying on the base along the front edge of the side that runs most across the screen.
    pub fn bar(&self, f: &Field, len_px: f64, right: bool) -> ((f64, f64), (f64, f64)) {
        let (xm, ym) = ((f.nx - 1) as f64, (f.ny - 1) as f64);
        let edges: [((f64, f64), (f64, f64)); 2] = if self.cy.abs() >= self.sy.abs() {
            [((0.0, 0.0), (xm, 0.0)), ((0.0, ym), (xm, ym))]
        } else {
            [((0.0, 0.0), (0.0, ym)), ((xm, 0.0), (xm, ym))]
        };
        // the front edge is the lower one on screen
        let low = |e: &((f64, f64), (f64, f64))| self.at(e.0 .0, e.0 .1, 0.0).1 + self.at(e.1 .0, e.1 .1, 0.0).1;
        let e = if low(&edges[0]) >= low(&edges[1]) { edges[0] } else { edges[1] };
        let (mut p, mut q) = e;
        if (self.at(p.0, p.1, 0.0).0 > self.at(q.0, q.1, 0.0).0) != right {
            std::mem::swap(&mut p, &mut q);
        }
        // start a little in from the chosen end, run towards the other one
        let full = ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt().max(1e-9);
        let d = ((q.0 - p.0) / full, (q.1 - p.1) / full);
        let inset = 0.05 * full;
        let s = (p.0 + d.0 * inset, p.1 + d.1 * inset);
        let t = (s.0 + d.0 * len_px, s.1 + d.1 * len_px);
        let (a, b) = (self.at(s.0, s.1, 0.0), self.at(t.0, t.1, 0.0));
        let (a, b) = ((a.0, a.1), (b.0, b.1));
        if a.0 <= b.0 {
            (a, b)
        } else {
            (b, a)
        }
    }
}

/// An RGBA canvas with simple anti-aliased drawing.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(w: usize, h: usize, bg: Background) -> Self {
        let c = match bg {
            Background::White => [1.0, 1.0, 1.0, 1.0],
            Background::Black => [0.0, 0.0, 0.0, 1.0],
            Background::Transparent => [0.0, 0.0, 0.0, 0.0],
        };
        Canvas { w, h, px: vec![c; w * h] }
    }
    /// Paint colour `c` (0..255) with coverage `a` over what is there.
    fn blend(&mut self, x: i64, y: i64, c: [u8; 3], a: f32) {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 || a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let d = &mut self.px[y as usize * self.w + x as usize];
        let oa = a + d[3] * (1.0 - a);
        if oa > 0.0 {
            for k in 0..3 {
                d[k] = (c[k] as f32 / 255.0 * a + d[k] * d[3] * (1.0 - a)) / oa;
            }
        }
        d[3] = oa;
    }
    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: [u8; 3]) {
        for y in y0.floor() as i64..y1.ceil() as i64 {
            let cy = ((y as f32 + 1.0).min(y1) - (y as f32).max(y0)).clamp(0.0, 1.0);
            for x in x0.floor() as i64..x1.ceil() as i64 {
                let cx = ((x as f32 + 1.0).min(x1) - (x as f32).max(x0)).clamp(0.0, 1.0);
                self.blend(x, y, c, cx * cy);
            }
        }
    }
    /// A thick segment with square ends, anti-aliased.
    fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: [u8; 3], alpha: f32) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        let (tx, ty) = (dx / len, dy / len);
        let hw = width / 2.0;
        let pad = hw + 2.0;
        let (xa, xb) = (a.0.min(b.0) - pad, a.0.max(b.0) + pad);
        let (ya, yb) = (a.1.min(b.1) - pad, a.1.max(b.1) + pad);
        for y in ya.floor() as i64..yb.ceil() as i64 {
            for x in xa.floor() as i64..xb.ceil() as i64 {
                let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                let along = px * tx + py * ty;
                let across = (-px * ty + py * tx).abs();
                let ca = (hw + 0.5 - across).clamp(0.0, 1.0);
                let cl = (along + 0.5).clamp(0.0, 1.0).min((len - along + 0.5).clamp(0.0, 1.0));
                self.blend(x, y, c, ca * cl * alpha);
            }
        }
    }
    fn into_image(self) -> image::RgbaImage {
        let mut out = image::RgbaImage::new(self.w as u32, self.h as u32);
        for (o, p) in out.pixels_mut().zip(&self.px) {
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            *o = image::Rgba([q(p[0]), q(p[1]), q(p[2]), q(p[3])]);
        }
        out
    }
}

fn font() -> FontRef<'static> {
    FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).expect("built-in font")
}

/// Width and height of a text line.
fn text_size(s: &str, size: f32) -> (f32, f32) {
    let f = font();
    let sf = f.as_scaled(PxScale::from(size));
    let mut w = 0.0;
    let mut prev = None;
    for ch in s.chars() {
        let id = sf.glyph_id(ch);
        if let Some(p) = prev {
            w += sf.kern(p, id);
        }
        w += sf.h_advance(id);
        prev = Some(id);
    }
    (w, sf.ascent() - sf.descent())
}

/// Draw text with its anchor at (x, y): `ax`, `ay` = 0 left/top, 0.5 centre, 1 right/bottom.
/// `halo` draws a soft outline in that colour first so the text reads on any picture.
fn text(cv: &mut Canvas, s: &str, x: f32, y: f32, size: f32, c: [u8; 3], ax: f32, ay: f32, halo: Option<[u8; 3]>) {
    let f = font();
    let sf = f.as_scaled(PxScale::from(size));
    let (w, h) = text_size(s, size);
    let x0 = x - ax * w;
    let base = y - ay * h + sf.ascent();
    let mut glyphs = vec![];
    let mut pen = x0;
    let mut prev = None;
    for ch in s.chars() {
        let id = sf.glyph_id(ch);
        if let Some(p) = prev {
            pen += sf.kern(p, id);
        }
        glyphs.push(id.with_scale_and_position(PxScale::from(size), ab_glyph::point(pen, base)));
        pen += sf.h_advance(id);
        prev = Some(id);
    }
    let r = (size * 0.08).max(1.0).round() as i64;
    let passes: Vec<(i64, i64, [u8; 3], f32)> = match halo {
        Some(hc) => {
            let mut v = vec![];
            for dy in -r..=r {
                for dx in -r..=r {
                    if (dx, dy) != (0, 0) && dx * dx + dy * dy <= r * r + 1 {
                        v.push((dx, dy, hc, 0.35));
                    }
                }
            }
            v.push((0, 0, c, 1.0));
            v
        }
        None => vec![(0, 0, c, 1.0)],
    };
    for (dx, dy, col, al) in passes {
        for g in &glyphs {
            if let Some(o) = f.outline_glyph(g.clone()) {
                let b = o.px_bounds();
                o.draw(|gx, gy, cov| cv.blend(b.min.x as i64 + gx as i64 + dx, b.min.y as i64 + gy as i64 + dy, col, cov * al));
            }
        }
    }
}

fn rgb(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

/// Plot area left after the margins, the colour bar and the room below for a 3D scale bar.
fn plot_rect(ex: &Export, colorbar: bool, below: f32) -> (f32, f32, f32, f32) {
    let fs = ex.font_px();
    let margin = (ex.width.min(ex.height) as f32 * 0.04).max(8.0);
    let right = if colorbar { fs * 6.5 } else { 0.0 };
    (margin, margin, ex.width as f32 - margin - right, ex.height as f32 - margin - below)
}

/// Vertical colour bar to the right of the plot area, with the range and unit.
fn colour_bar(cv: &mut Canvas, ex: &Export, f: &Field, palette: Palette, plot: (f32, f32, f32, f32)) {
    let fs = ex.font_px();
    let fg = ex.fg();
    let (lo, hi) = f.range();
    if !(lo.is_finite() && hi.is_finite()) {
        return;
    }
    let x0 = plot.2 + fs * 1.2;
    let x1 = x0 + fs * 1.1;
    let (y0, y1) = (plot.1 + fs * 1.8, plot.3 - fs * 0.6);
    let n = (y1 - y0).ceil().max(1.0) as i64;
    for k in 0..n {
        let t = 1.0 - (k as f64 + 0.5) / n as f64;
        cv.rect(x0, y0 + k as f32, x1, y0 + k as f32 + 1.0, rgb(graph::palette_color(palette, t)));
    }
    let lw = (fs * 0.06).max(1.0);
    for (a, b) in [((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))] {
        cv.line(a, b, lw, fg, 1.0);
    }
    // three significant digits are plenty on a figure
    let sig = |v: f64| super::draw::sig(if v == 0.0 { 0.0 } else { let m = 10f64.powf(v.abs().log10().floor() - 2.0); (v / m).round() * m });
    text(cv, &sig(hi), x1 + fs * 0.35, y0, fs * 0.85, fg, 0.0, 0.5, None);
    text(cv, &sig(lo), x1 + fs * 0.35, y1, fs * 0.85, fg, 0.0, 0.5, None);
    if !f.z_unit.is_empty() {
        text(cv, &f.z_unit, (x0 + x1) / 2.0, y0 - fs * 0.5, fs * 0.85, fg, 0.5, 1.0, None);
    }
}

/// The 2D map: `px` are the colours shown on screen (nx × ny, transparent where there is no value).
pub fn render_2d(px: &[Color32], f: &Field, palette: Palette, colorbar: bool, ex: &Export) -> image::RgbaImage {
    let mut cv = Canvas::new(ex.width as usize, ex.height as usize, ex.background);
    let plot = plot_rect(ex, colorbar, 0.0);
    let (pw, ph) = (plot.2 - plot.0, plot.3 - plot.1);
    let s = (pw / f.nx as f32).min(ph / f.ny as f32);
    let (iw, ih) = ((f.nx as f32 * s).round(), (f.ny as f32 * s).round());
    let (ix, iy) = ((plot.0 + (pw - iw) / 2.0).round(), (plot.1 + (ph - ih) / 2.0).round());
    for oy in 0..ih as usize {
        let sy = ((oy as f32 + 0.5) / s) as usize;
        for ox in 0..iw as usize {
            let sx = ((ox as f32 + 0.5) / s) as usize;
            let c = px[sy.min(f.ny - 1) * f.nx + sx.min(f.nx - 1)];
            cv.blend(ix as i64 + ox as i64, iy as i64 + oy as i64, rgb(c), c.a() as f32 / 255.0);
        }
    }
    if colorbar {
        colour_bar(&mut cv, ex, f, palette, (plot.0, iy, ix + iw, iy + ih));
    }
    let sb = &ex.scale;
    if let Some(len) = sb.length_for(f).filter(|_| sb.show) {
        let fs = ex.font_px();
        let w = (len / f.dx) as f32 * s;
        let pad = fs * 0.9;
        let thick = (fs * 0.32).max(3.0);
        let x0 = if sb.corner.right() { ix + iw - pad - w } else { ix + pad };
        let y = if sb.corner.top() { iy + pad + fs * 1.3 } else { iy + ih - pad - thick / 2.0 };
        let (c, o) = if sb.white { ([255, 255, 255], [0, 0, 0]) } else { ([0, 0, 0], [255, 255, 255]) };
        cv.line((x0, y), (x0 + w, y), thick + (fs * 0.12).max(2.0), o, 0.55);
        cv.line((x0, y), (x0 + w, y), thick, c, 1.0);
        text(&mut cv, &ScaleBar::label(len, f), x0 + w / 2.0, y - thick / 2.0 - fs * 0.25, fs, c, 0.5, 1.0, Some(o));
    }
    cv.into_image()
}

/// Most grid points a side of a smoothed 3D export.
pub const SMOOTH_MAX_SIDE: usize = 1200;

/// Height at a fractional pixel position: Catmull-Rom (bicubic) interpolation of the 4×4
/// neighbours; missing neighbours take the nearest pixel's value, a missing nearest pixel stays NaN.
pub fn bicubic(f: &Field, x: f64, y: f64) -> f64 {
    let (nx, ny) = (f.nx as i64, f.ny as i64);
    let near = f.at((x.round() as i64).clamp(0, nx - 1) as usize, (y.round() as i64).clamp(0, ny - 1) as usize);
    if !near.is_finite() {
        return f64::NAN;
    }
    let (x0, y0) = (x.floor() as i64, y.floor() as i64);
    let (tx, ty) = (x - x0 as f64, y - y0 as f64);
    let w = |t: f64| -> [f64; 4] {
        let (t2, t3) = (t * t, t * t * t);
        [0.5 * (-t3 + 2.0 * t2 - t), 0.5 * (3.0 * t3 - 5.0 * t2 + 2.0), 0.5 * (-3.0 * t3 + 4.0 * t2 + t), 0.5 * (t3 - t2)]
    };
    let (wx, wy) = (w(tx), w(ty));
    let mut sum = 0.0;
    for (j, wyj) in wy.iter().enumerate() {
        let yy = (y0 - 1 + j as i64).clamp(0, ny - 1) as usize;
        for (i, wxi) in wx.iter().enumerate() {
            let xx = (x0 - 1 + i as i64).clamp(0, nx - 1) as usize;
            let z = f.at(xx, yy);
            sum += wxi * wyj * if z.is_finite() { z } else { near };
        }
    }
    sum
}

/// The 3D surface as seen at (yaw, pitch), z-buffered. `smooth`: heights interpolated bicubically
/// onto a grid about as fine as the picture (up to SMOOTH_MAX_SIDE a side) with smooth shading;
/// otherwise the measured points (up to 1024 a side) as flat-shaded triangles.
pub fn render_3d(f: &Field, palette: Palette, yaw: f64, pitch: f64, exag: f64, smooth: bool, ex: &Export) -> image::RgbaImage {
    let mut cv = Canvas::new(ex.width as usize, ex.height as usize, ex.background);
    if f.nx < 2 || f.ny < 2 {
        return cv.into_image();
    }
    let fs = ex.font_px();
    let bar_len = ex.scale.length_for(f).filter(|_| ex.scale.show);
    let below = if bar_len.is_some() { fs * 3.0 } else { 0.0 };
    let plot = plot_rect(ex, ex.colorbar, below);
    let pr = Proj::new(f, yaw, pitch, exag);
    let (lo, hi) = f.range();
    let span = if hi > lo { hi - lo } else { 1.0 };

    let (gx, gy) = if smooth {
        // about one grid cell per 1.5 picture pixels along the longer side, never coarser than the data
        let side = ((ex.width.max(ex.height) as f64 / 1.5) as usize).clamp(f.nx.max(f.ny).min(SMOOTH_MAX_SIDE), SMOOTH_MAX_SIDE);
        let k = side as f64 / f.nx.max(f.ny) as f64;
        (((f.nx as f64 * k).round() as usize).max(2), ((f.ny as f64 * k).round() as usize).max(2))
    } else {
        let step = (f.nx.max(f.ny) as f64 / 1024.0).ceil().max(1.0) as usize;
        ((f.nx - 1) / step + 1, (f.ny - 1) / step + 1)
    };
    let (sx, sy_) = ((f.nx - 1) as f64 / (gx - 1) as f64, (f.ny - 1) as f64 / (gy - 1) as f64);
    let gpos = |i: usize, j: usize| ((i as f64 * sx).min((f.nx - 1) as f64), (j as f64 * sy_).min((f.ny - 1) as f64));
    let zs: Vec<f64> = (0..gx * gy)
        .map(|k| {
            let (x, y) = gpos(k % gx, k / gx);
            if smooth { bicubic(f, x, y) } else { f.at(x.round() as usize, y.round() as usize) }
        })
        .collect();

    // light and view directions in world coordinates (u, v, height); light from the upper left
    let (cy, sy, cp, sp) = (pr.cy, pr.sy, pr.cp, pr.sp);
    let view = [sy * cp, cy * cp, sp];
    let right = [cy, -sy, 0.0];
    let up = [-sy * sp, -cy * sp, cp];
    let norm = |v: [f64; 3]| { let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12); [v[0] / l, v[1] / l, v[2] / l] };
    let l = norm([-0.5 * right[0] + 0.6 * up[0] + 0.65 * view[0], -0.5 * right[1] + 0.6 * up[1] + 0.65 * view[1], -0.5 * right[2] + 0.6 * up[2] + 0.65 * view[2]]);
    let hv = norm([l[0] + view[0], l[1] + view[1], l[2] + view[2]]);

    struct V {
        x: f64,
        y: f64,
        d: f64,
        c: [f32; 3],
        ok: bool,
    }
    let (cu, cv_) = (sx / pr.m, sy_ / pr.m);
    // colour of a surface point with normal n
    let shade_col = |n: [f64; 3], t: f64| -> [f32; 3] {
        let diff = (n[0] * l[0] + n[1] * l[1] + n[2] * l[2]).max(0.0);
        let spec = (n[0] * hv[0] + n[1] * hv[1] + n[2] * hv[2]).max(0.0).powi(40) * 0.18;
        let shade = 0.32 + 0.72 * diff;
        let col = graph::palette_color(palette, t);
        [col.r(), col.g(), col.b()].map(|v| ((v as f64 / 255.0) * shade + spec).min(1.0) as f32)
    };
    let wz = |k: usize| pr.wz(zs[k]);
    let mut verts = Vec::with_capacity(gx * gy);
    for j in 0..gy {
        for i in 0..gx {
            let k = j * gx + i;
            let (x, y) = gpos(i, j);
            let z = zs[k];
            let (a, b, d) = pr.at(x, y, wz(k));
            let ok = z.is_finite();
            let grad = |k0: usize, k1: usize, n: f64, cell: f64| {
                if zs[k0].is_finite() && zs[k1].is_finite() && n > 0.0 {
                    (wz(k1) - wz(k0)) / (n * cell)
                } else {
                    0.0
                }
            };
            let (i0, i1) = (i.saturating_sub(1), (i + 1).min(gx - 1));
            let (j0, j1) = (j.saturating_sub(1), (j + 1).min(gy - 1));
            let gu = grad(j * gx + i0, j * gx + i1, (i1 - i0) as f64, cu);
            let gv = grad(j0 * gx + i, j1 * gx + i, (j1 - j0) as f64, cv_);
            let c = shade_col(norm([-gu, -gv, 1.0]), if ok { (z - lo) / span } else { 0.0 });
            verts.push(V { x: a, y: b, d, c, ok });
        }
    }
    // fit the surface and its base corners into the plot area
    let (mut ax, mut bx, mut ay, mut by) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    let mut grow = |x: f64, y: f64| {
        ax = ax.min(x);
        bx = bx.max(x);
        ay = ay.min(y);
        by = by.max(y);
    };
    for v in verts.iter().filter(|v| v.ok) {
        grow(v.x, v.y);
    }
    for (x, y) in [(0, 0), (f.nx - 1, 0), (0, f.ny - 1), (f.nx - 1, f.ny - 1)] {
        let p = pr.at(x as f64, y as f64, 0.0);
        grow(p.0, p.1);
    }
    let (pw, ph) = ((plot.2 - plot.0) as f64, (plot.3 - plot.1) as f64);
    let samples = pw * ph;
    let ss: usize = if samples * 4.0 <= 25e6 { 2 } else { 1 };
    let (bw, bh) = ((pw * ss as f64).ceil() as usize, (ph * ss as f64).ceil() as usize);
    let s = (0.98 * bw as f64 / (bx - ax).max(1e-9)).min(0.98 * bh as f64 / (by - ay).max(1e-9));
    let (ox, oy) = (bw as f64 / 2.0 - (ax + bx) / 2.0 * s, bh as f64 / 2.0 - (ay + by) / 2.0 * s);
    for v in &mut verts {
        v.x = v.x * s + ox;
        v.y = v.y * s + oy;
    }
    let mut depth = vec![f32::NEG_INFINITY; bw * bh];
    let mut col = vec![[0u8; 3]; bw * bh];
    for j in 0..gy - 1 {
        for i in 0..gx - 1 {
            let k = j * gx + i;
            for t in [[k, k + 1, k + gx + 1], [k, k + gx + 1, k + gx]] {
                let (p0, p1, p2) = (&verts[t[0]], &verts[t[1]], &verts[t[2]]);
                if !(p0.ok && p1.ok && p2.ok) {
                    continue;
                }
                // faceted: one colour per triangle from its own plane
                let flat = (!smooth).then(|| {
                    let (a, b, c) = (t[0], t[1], t[2]);
                    let pos = |k: usize| (((k % gx) as f64) * cu, ((k / gx) as f64) * cv_, wz(k));
                    let (q0, q1, q2) = (pos(a), pos(b), pos(c));
                    let (e1, e2) = ([q1.0 - q0.0, q1.1 - q0.1, q1.2 - q0.2], [q2.0 - q0.0, q2.1 - q0.1, q2.2 - q0.2]);
                    let mut n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
                    if n[2] < 0.0 {
                        n = n.map(|v| -v);
                    }
                    let t = ((zs[a] + zs[b] + zs[c]) / 3.0 - lo) / span;
                    shade_col(norm(n), t)
                });
                let area = (p1.x - p0.x) * (p2.y - p0.y) - (p2.x - p0.x) * (p1.y - p0.y);
                if area.abs() < 1e-12 {
                    continue;
                }
                let x_lo = p0.x.min(p1.x).min(p2.x).floor().max(0.0) as usize;
                let x_hi = (p0.x.max(p1.x).max(p2.x).ceil() as usize).min(bw);
                let y_lo = p0.y.min(p1.y).min(p2.y).floor().max(0.0) as usize;
                let y_hi = (p0.y.max(p1.y).max(p2.y).ceil() as usize).min(bh);
                for py in y_lo..y_hi {
                    let yc = py as f64 + 0.5;
                    for px in x_lo..x_hi {
                        let xc = px as f64 + 0.5;
                        let w0 = ((p1.x - xc) * (p2.y - yc) - (p2.x - xc) * (p1.y - yc)) / area;
                        let w1 = ((p2.x - xc) * (p0.y - yc) - (p0.x - xc) * (p2.y - yc)) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                            continue;
                        }
                        let d = (w0 * p0.d + w1 * p1.d + w2 * p2.d) as f32;
                        let idx = py * bw + px;
                        if d > depth[idx] {
                            depth[idx] = d;
                            let mut c = [0u8; 3];
                            for q in 0..3 {
                                let v = match flat {
                                    Some(fc) => fc[q],
                                    None => w0 as f32 * p0.c[q] + w1 as f32 * p1.c[q] + w2 as f32 * p2.c[q],
                                };
                                c[q] = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                            }
                            col[idx] = c;
                        }
                    }
                }
            }
        }
    }
    // average the samples into the picture; partly covered pixels give smooth edges
    let (x0, y0) = (plot.0.round() as i64, plot.1.round() as i64);
    for py in 0..bh / ss {
        for px in 0..bw / ss {
            let (mut sum, mut n) = ([0f32; 3], 0usize);
            for dy in 0..ss {
                for dx in 0..ss {
                    let idx = (py * ss + dy) * bw + px * ss + dx;
                    if depth[idx] > f32::NEG_INFINITY {
                        for q in 0..3 {
                            sum[q] += col[idx][q] as f32;
                        }
                        n += 1;
                    }
                }
            }
            if n > 0 {
                let c = sum.map(|v| (v / n as f32 + 0.5) as u8);
                cv.blend(x0 + px as i64, y0 + py as i64, c, n as f32 / (ss * ss) as f32);
            }
        }
    }
    drop(depth);
    drop(col);
    if ex.colorbar {
        colour_bar(&mut cv, ex, f, palette, plot);
    }
    if let Some(len) = bar_len {
        let (a, b) = pr.bar(f, len / f.dx, ex.scale.corner.right());
        let map = |p: (f64, f64)| (((p.0 * s + ox) / ss as f64) as f32 + plot.0, ((p.1 * s + oy) / ss as f64) as f32 + plot.1);
        let (a, b) = (map(a), map(b));
        let off = fs * 0.7;
        let (a, b) = ((a.0, a.1 + off), (b.0, b.1 + off));
        let fg = ex.fg();
        cv.line(a, b, (fs * 0.28).max(3.0), fg, 1.0);
        // end ticks, upright on screen
        for p in [a, b] {
            cv.line((p.0, p.1 - fs * 0.35), (p.0, p.1 + fs * 0.35), (fs * 0.1).max(1.5), fg, 1.0);
        }
        let mid = ((a.0 + b.0) / 2.0, a.1.max(b.1));
        text(&mut cv, &ScaleBar::label(len, f), mid.0, mid.1 + fs * 0.45, fs, fg, 0.5, 0.0, None);
    }
    cv.into_image()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bump(n: usize) -> Field {
        let mut z = vec![0.0; n * n];
        for y in 0..n {
            for x in 0..n {
                let (u, v) = (x as f64 - n as f64 / 2.0, y as f64 - n as f64 / 2.0);
                z[y * n + x] = 3.0 * (-(u * u + v * v) / (n as f64 * n as f64 / 30.0)).exp();
            }
        }
        Field { nx: n, ny: n, dx: 0.02, xy_unit: "µm".into(), z_unit: "nm".into(), z }
    }

    #[test]
    fn round_lengths() {
        assert_eq!(auto_len(2.56), 2.0);
        assert_eq!(auto_len(0.7), 0.5);
        assert_eq!(auto_len(10.0), 10.0);
        let f = bump(100); // 2 µm wide
        let mut sb = ScaleBar::default();
        assert_eq!(sb.length_for(&f), Some(0.2));
        sb.length = "0,5".into();
        assert_eq!(sb.length_for(&f), Some(0.5));
        sb.length = "50".into(); // longer than the image: back to automatic
        assert_eq!(sb.length_for(&f), Some(0.2));
    }

    #[test]
    fn pictures_have_the_requested_size_and_content() {
        let f = bump(120);
        let ex = Export { width: 640, height: 480, background: Background::White, colorbar: true, scale: ScaleBar::default() };
        let img = render_3d(&f, Palette::Inferno, 0.6, 0.9, 1.0, true, &ex);
        assert_eq!(img.dimensions(), (640, 480));
        let coloured = img.pixels().filter(|p| !(p[0] > 245 && p[1] > 245 && p[2] > 245)).count();
        assert!(coloured > 640 * 480 / 10, "surface covers too little: {coloured}");
        let px: Vec<Color32> = f.z.iter().map(|&z| graph::palette_color(Palette::Inferno, z / 3.0)).collect();
        let ex2 = Export { background: Background::Transparent, ..ex };
        let img2 = render_2d(&px, &f, Palette::Inferno, true, &ex2);
        assert_eq!(img2.dimensions(), (640, 480));
        assert_eq!(img2.get_pixel(1, 1)[3], 0, "margin stays transparent");
        assert_eq!(img2.get_pixel(320, 240)[3], 255);
        if let Ok(dir) = std::env::var("VANTERA_RENDER_DIR") {
            let big = Export { width: 1800, height: 1200, background: Background::White, colorbar: true, scale: ScaleBar { corner: Corner::BottomRight, ..ScaleBar::default() } };
            render_3d(&f, Palette::Viridis, 0.6, 0.9, 1.0, true, &big).save(format!("{dir}/t3d.png")).unwrap();
            render_2d(&px, &f, Palette::Inferno, true, &Export { background: Background::Black, ..big }).save(format!("{dir}/t2d.png")).unwrap();
        }
    }

    #[test]
    fn bicubic_hits_the_data_points_and_flat_mode_renders() {
        let f = bump(40);
        for (x, y) in [(3usize, 7usize), (20, 20), (39, 0)] {
            assert!((bicubic(&f, x as f64, y as f64) - f.at(x, y)).abs() < 1e-12);
        }
        let mid = bicubic(&f, 20.5, 20.0);
        assert!(mid > f.at(22, 20) && mid.is_finite());
        let ex = Export { width: 400, height: 300, background: Background::White, colorbar: false, scale: ScaleBar::default() };
        for smooth in [false, true] {
            let img = render_3d(&f, Palette::Inferno, 1.2, 0.5, 2.0, smooth, &ex);
            let coloured = img.pixels().filter(|p| !(p[0] > 245 && p[1] > 245 && p[2] > 245)).count();
            assert!(coloured > 400 * 300 / 10, "smooth={smooth}: {coloured}");
        }
    }

    #[test]
    fn scale_bar_is_to_scale_in_3d() {
        // seen from above (pitch 90°) without turning, the bar is horizontal and len/width of the side
        let f = bump(100);
        let pr = Proj::new(&f, 0.0, std::f64::consts::FRAC_PI_2 - 1e-9, 1.0);
        let (a, b) = pr.bar(&f, 50.0, false);
        let (l, r) = (pr.at(0.0, 99.0, 0.0), pr.at(99.0, 99.0, 0.0));
        assert!(((b.0 - a.0) / (r.0 - l.0) - 50.0 / 99.0).abs() < 1e-6);
        assert!((a.1 - b.1).abs() < 1e-9);
    }
}
