//! Graph windows: model, layout and drawing (to the screen and to SVG).

use crate::data::Workbook;
use eframe::egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

/// Line colours, in the order new curves take them: the Okabe–Ito palette, which stays
/// distinguishable with red–green and blue–yellow colour blindness (Okabe & Ito, 2008).
/// Yellow comes last because it is faint on white.
pub const LINE_COLORS: [u32; 8] = [0x000000, 0x0072B2, 0xD55E00, 0x009E73, 0xCC79A7, 0xE69F00, 0x56B4E9, 0xF0E442];
/// Fill colours, in the order new columns and areas take them: Okabe–Ito mixed 1:1 with white.
pub const FILL_COLORS: [u32; 8] = [0xF3CF80, 0xAAD9F4, 0x80CEB9, 0xF7F1A0, 0x80B8D8, 0xEAAE80, 0xE5BCD3, 0xCCCCCC];

pub fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum PlotKind {
    Line,
    Scatter,
    LineSymbol,
    Column,
    /// Filled contour: every plotted Y column (or spectrum) is one row of the map.
    Contour,
    /// Pixel map of a Z column over X/Y positions (Raman maps).
    Map,
}

impl PlotKind {
    pub fn name(self) -> &'static str {
        match self {
            PlotKind::Line => "Line",
            PlotKind::Scatter => "Scatter",
            PlotKind::LineSymbol => "Line + Symbol",
            PlotKind::Column => "Column",
            PlotKind::Contour => "Contour",
            PlotKind::Map => "Map",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DataPlot {
    pub book: String,
    pub ycol: String,
    pub kind: PlotKind,
    pub color: usize,
    /// Legend text instead of the column's long name (e.g. the file name of a spectrum).
    #[serde(default)]
    pub label: Option<String>,
    /// Fixed colour / dashes instead of the increment list (reference spectra, overlays).
    #[serde(default)]
    pub style: Option<LineStyle>,
    /// Gallery panel this plot belongs to.
    #[serde(default)]
    pub panel: usize,
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub struct LineStyle {
    pub color: u32,
    pub dashed: bool,
    pub width: f32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Component {
    pub label: String,
    pub color: u32,
    pub pts: Vec<(f64, f64)>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct FitCurve {
    pub label: String,
    pub pts: Vec<(f64, f64)>,
    #[serde(default)]
    pub color: Option<u32>,
    #[serde(default)]
    pub dashed: bool,
    #[serde(default)]
    pub panel: usize,
    /// Filled peak components drawn under the fit (each already includes the background).
    #[serde(default)]
    pub components: Vec<Component>,
    /// Background level the components are filled down to.
    #[serde(default)]
    pub base: f64,
}

impl FitCurve {
    pub fn simple(label: String, pts: Vec<(f64, f64)>) -> Self {
        FitCurve { label, pts, color: None, dashed: false, panel: 0, components: vec![], base: 0.0 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum Palette {
    Viridis,
    /// Rainbow-like map palette (la_maps.py CMAP = "turbo").
    Turbo,
    Plasma,
    Inferno,
    Magma,
    /// Designed to look the same with and without colour blindness (Nuñez et al., PLoS ONE 2018).
    #[default]
    Cividis,
    Greys,
    Coolwarm,
    Jet,
    /// Black – navy – slate – orange – gold – white, as in the AFM height images of the
    /// 2DCC data package 10.26207/nq7e-2929 (sampled from their colour bars).
    BlueGold,
}

impl Palette {
    pub const ALL: [Palette; 10] = [
        Palette::Cividis,
        Palette::Viridis,
        Palette::Inferno,
        Palette::Plasma,
        Palette::Magma,
        Palette::BlueGold,
        Palette::Turbo,
        Palette::Greys,
        Palette::Coolwarm,
        Palette::Jet,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Palette::Viridis => "Viridis",
            Palette::Turbo => "Turbo (rainbow, not colour-blind safe)",
            Palette::Plasma => "Plasma",
            Palette::Inferno => "Inferno",
            Palette::Magma => "Magma",
            Palette::Cividis => "Cividis (colour-blind safe)",
            Palette::Greys => "Greys",
            Palette::Coolwarm => "Cool–warm",
            Palette::BlueGold => "Blue–gold",
            Palette::Jet => "Jet (not colour-blind safe)",
        }
    }
}

/// Text at a data position, with a dot (peak labels).
#[derive(Clone, Serialize, Deserialize)]
pub struct Label {
    pub x: f64,
    pub y: f64,
    pub text: String,
    #[serde(default)]
    pub panel: usize,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Graph {
    pub name: String,
    pub plots: Vec<DataPlot>,
    pub fits: Vec<FitCurve>,
    pub x_title: String,
    pub y_title: String,
    pub x_range: Option<(f64, f64)>,
    pub y_range: Option<(f64, f64)>,
    pub x_log: bool,
    pub y_log: bool,
    pub legend: bool,
    pub note: Vec<String>,
    /// Colour-scale title of a contour plot.
    #[serde(default)]
    pub z_title: String,
    /// > 0: one small panel per `panel` number, this many per row (fit galleries).
    #[serde(default)]
    pub gallery_cols: usize,
    /// Text shown in each gallery panel (sample name, ratio …), by panel number.
    #[serde(default)]
    pub panel_notes: Vec<Vec<String>>,
    /// Offset (stacked) plots have no meaningful Y numbers.
    #[serde(default)]
    pub hide_y_ticks: bool,
    /// Dotted vertical marker lines (e.g. LA(M) at 227 cm⁻¹, untreated mean positions).
    #[serde(default)]
    pub markers: Vec<f64>,
    #[serde(default)]
    pub labels: Vec<Label>,
    /// Logarithmic colour scale of maps.
    #[serde(default)]
    pub z_log: bool,
    #[serde(default)]
    pub palette: Palette,
    /// Draw an X/Y/Z map as a smooth filled contour plot with contour lines instead of pixels.
    #[serde(default)]
    pub map_contour: bool,
    /// Fixed colour-scale limits (None: from the data).
    #[serde(default)]
    pub z_range: Option<(f64, f64)>,
    /// Number of colour levels (0: the default, 40 for maps, 10 for contour plots).
    #[serde(default)]
    pub z_levels: usize,
    /// Contour lines on a map contour plot (la_maps.py draws none).
    #[serde(default)]
    pub map_lines: bool,
    /// Run the palette from its last colour to its first.
    #[serde(default)]
    pub palette_reverse: bool,
    /// Display unit of a spectral X axis (Raman shift, eV, nm); the data stay in the native unit.
    #[serde(default)]
    pub x_conv: Option<crate::xunit::XConv>,
    /// Publication figure: page size in mm, type and lines in pt (figure.rs).
    #[serde(default)]
    pub fig: crate::figure::FigStyle,
}

impl Graph {
    pub fn new(name: &str) -> Self {
        Graph {
            name: name.into(),
            plots: vec![],
            fits: vec![],
            x_title: String::new(),
            y_title: String::new(),
            x_range: None,
            y_range: None,
            x_log: false,
            y_log: false,
            legend: true,
            note: vec![],
            z_title: String::new(),
            gallery_cols: 0,
            panel_notes: vec![],
            hide_y_ticks: false,
            markers: vec![],
            labels: vec![],
            z_log: false,
            palette: Palette::Cividis,
            map_contour: false,
            z_range: None,
            z_levels: 0,
            map_lines: false,
            palette_reverse: false,
            x_conv: None,
            fig: Default::default(),
        }
    }
}

pub struct Series {
    pub label: String,
    pub pts: Vec<(f64, f64)>,
    pub yerr: Vec<Option<f64>>,
    pub kind: PlotKind,
    pub color: usize,
    pub style: Option<LineStyle>,
    pub panel: usize,
    /// (x, y, z) points of a map.
    pub xyz: Vec<(f64, f64, f64)>,
}

pub fn resolve(g: &Graph, books: &[Workbook]) -> Vec<Series> {
    let mut out = vec![];
    for p in &g.plots {
        let Some(wb) = books.iter().find(|b| b.name == p.book) else { continue };
        let Some(c) = wb.find(&p.ycol) else { continue };
        let pts = wb.xy(c);
        let err = wb.yerr_for(c).map(|e| &wb.columns[e]);
        let yerr = match err {
            Some(e) => {
                let y = &wb.columns[c];
                let xc = wb.x_for(c).map(|i| &wb.columns[i]);
                (0..y.len())
                    .filter(|&r| y.value(r).is_some() && xc.is_none_or(|x| x.value(r).is_some()))
                    .map(|r| e.value(r))
                    .collect()
            }
            None => vec![None; pts.len()],
        };
        let col = &wb.columns[c];
        let label = match &p.label {
            Some(l) => l.clone(),
            None if col.long_name.is_empty() => col.short.clone(),
            None => col.long_name.clone(),
        };
        // a map plots Z over the X column and the nearest Y column to its left
        let mut xyz = vec![];
        if p.kind == PlotKind::Map {
            let xc = wb.x_for(c);
            let yc = (0..c).rev().find(|&i| wb.columns[i].designation == crate::data::Designation::Y);
            if let (Some(xc), Some(yc)) = (xc, yc) {
                let (cx, cy, cz) = (&wb.columns[xc], &wb.columns[yc], &wb.columns[c]);
                xyz = (0..cz.len()).filter_map(|r| Some((cx.value(r)?, cy.value(r)?, cz.value(r)?))).collect();
            }
        }
        out.push(Series { label, pts, yerr, kind: p.kind, color: p.color, style: p.style, panel: p.panel, xyz });
    }
    out
}

/// Drawing primitives shared by the screen painter and the SVG writer.
pub enum Prim {
    Line { pts: Vec<Pos2>, color: Color32, width: f32 },
    Rect { rect: Rect, fill: Option<Color32>, stroke: Option<(Color32, f32)> },
    Circle { c: Pos2, r: f32, fill: Color32 },
    Poly { pts: Vec<Pos2>, fill: Color32 },
    /// Filled band between `top` and `bottom` (same length, same x) — one shape per peak component.
    Area { top: Vec<Pos2>, bottom: Vec<Pos2>, fill: Color32 },
    Text { pos: Pos2, text: String, size: f32, color: Color32, align: (f32, f32), vertical: bool },
    /// Bold text anchored at its top left (panel letters of figures).
    Label { pos: Pos2, text: String, size: f32, color: Color32 },
}

pub struct Layout {
    pub frame: Rect,
    pub xr: (f64, f64),
    pub yr: (f64, f64),
    pub x_log: bool,
    pub y_log: bool,
}

impl Layout {
    fn tx(v: f64, log: bool) -> f64 {
        if log { v.log10() } else { v }
    }
    pub fn to_screen(&self, x: f64, y: f64) -> Pos2 {
        let (x0, x1) = (Self::tx(self.xr.0, self.x_log), Self::tx(self.xr.1, self.x_log));
        let (y0, y1) = (Self::tx(self.yr.0, self.y_log), Self::tx(self.yr.1, self.y_log));
        let fx = (Self::tx(x, self.x_log) - x0) / (x1 - x0);
        let fy = (Self::tx(y, self.y_log) - y0) / (y1 - y0);
        pos2(
            self.frame.left() + (fx as f32) * self.frame.width(),
            self.frame.bottom() - (fy as f32) * self.frame.height(),
        )
    }
    pub fn from_screen(&self, p: Pos2) -> (f64, f64) {
        let fx = ((p.x - self.frame.left()) / self.frame.width()) as f64;
        let fy = ((self.frame.bottom() - p.y) / self.frame.height()) as f64;
        let inv = |f: f64, r: (f64, f64), log: bool| {
            let (a, b) = (Self::tx(r.0, log), Self::tx(r.1, log));
            let v = a + f * (b - a);
            if log { 10f64.powf(v) } else { v }
        };
        (inv(fx, self.xr, self.x_log), inv(fy, self.yr, self.y_log))
    }
}

/// Picks "nice" tick values (1, 2, 2.5, 5 × 10^k) and a padded range.
pub fn nice_ticks(lo: f64, hi: f64, target: usize) -> (f64, f64, Vec<f64>) {
    let (mut lo, mut hi) = (lo, hi);
    if (hi - lo).abs() < 1e-300 {
        let d = if lo == 0.0 { 1.0 } else { lo.abs() * 0.1 };
        lo -= d;
        hi += d;
    }
    let raw = (hi - lo) / target as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    let a = (lo / step).floor() * step;
    let b = (hi / step).ceil() * step;
    let n = ((b - a) / step).round() as i64;
    let ticks = (0..=n).map(|i| a + i as f64 * step).map(|v| if v.abs() < step * 1e-9 { 0.0 } else { v }).collect();
    (a, b, ticks)
}

fn log_ticks(lo: f64, hi: f64) -> (f64, f64, Vec<f64>) {
    let a = lo.max(1e-300).log10().floor();
    let b = hi.max(1e-300).log10().ceil().max(a + 1.0);
    let ticks = (a as i32..=b as i32).map(|e| 10f64.powi(e)).collect();
    (10f64.powf(a), 10f64.powf(b), ticks)
}

pub fn tick_label(v: f64, step: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let a = v.abs();
    if !(1e-3..1e6).contains(&a) {
        let e = a.log10().floor() as i32;
        let m = v / 10f64.powi(e);
        if (m - m.round()).abs() < 1e-9 {
            return format!("{}E{}", m.round(), e);
        }
        return format!("{m:.1}E{e}");
    }
    let dec = (-step.abs().log10().floor()).max(0.0) as usize;
    let dec = if (step * 10f64.powi(dec as i32) - (step * 10f64.powi(dec as i32)).round()).abs() > 1e-6 {
        dec + 1
    } else {
        dec
    };
    format!("{v:.dec$}")
}

pub fn data_bounds(series: &[Series], fits: &[FitCurve], xlog: bool, ylog: bool) -> Option<((f64, f64), (f64, f64))> {
    let mut xr = (f64::MAX, f64::MIN);
    let mut yr = (f64::MAX, f64::MIN);
    let mut any = false;
    let mut add = |x: f64, y: f64| {
        if (xlog && x <= 0.0) || (ylog && y <= 0.0) || !x.is_finite() || !y.is_finite() {
            return;
        }
        any = true;
        xr = (xr.0.min(x), xr.1.max(x));
        yr = (yr.0.min(y), yr.1.max(y));
    };
    for s in series {
        for (i, &(x, y)) in s.pts.iter().enumerate() {
            let e = s.yerr.get(i).copied().flatten().unwrap_or(0.0).abs();
            add(x, y - e);
            add(x, y + e);
            if s.kind == PlotKind::Column && !ylog {
                add(x, 0.0);
            }
        }
    }
    for f in fits {
        for &(x, y) in &f.pts {
            add(x, y);
        }
    }
    any.then_some((xr, yr))
}

/// Lays out the page and returns primitives plus the axis mapping.
/// Series and graph as drawn, with a spectral X unit conversion applied.
pub fn shown(g: &Graph, books: &[Workbook]) -> (Option<Graph>, Vec<Series>) {
    let mut series = resolve(g, books);
    let d = crate::xunit::apply(g, &mut series);
    (d, series)
}

pub fn render(g: &Graph, series: &[Series], page: Rect) -> (Vec<Prim>, Layout) {
    // figure mode: screen pixels (or export units) per point
    let k = g.fig.on.then(|| page.width() / g.fig.width_pt());
    let (mut out, lay) = render_panels(g, series, page, k);
    if let (Some(k), false) = (k, g.fig.panel.trim().is_empty()) {
        out.push(Prim::Label {
            pos: page.min + vec2(1.0 * k, 1.0 * k),
            text: g.fig.panel.trim().into(),
            size: (g.fig.font_pt + 1.0) * k,
            color: Color32::BLACK,
        });
    }
    (out, lay)
}

fn render_panels(g: &Graph, series: &[Series], page: Rect, k: Option<f32>) -> (Vec<Prim>, Layout) {
    if g.gallery_cols == 0 {
        return render_one(g, series, page, Titles::Both, 1.0, k);
    }
    // gallery: one small graph per panel number, `gallery_cols` per row
    let mut panels: Vec<usize> = series.iter().map(|s| s.panel).chain(g.fits.iter().map(|f| f.panel)).collect();
    panels.sort_unstable();
    panels.dedup();
    let mut out = vec![Prim::Rect { rect: page, fill: Some(Color32::WHITE), stroke: None }];
    let cols = g.gallery_cols.max(1);
    let rows = panels.len().div_ceil(cols).max(1);
    let (cw, ch) = (page.width() / cols as f32, page.height() / rows as f32);
    let mut first = None;
    for (i, &p) in panels.iter().enumerate() {
        let (r, c) = (i / cols, i % cols);
        let cell = Rect::from_min_size(page.min + vec2(c as f32 * cw, r as f32 * ch), vec2(cw, ch));
        let mut sub = g.clone();
        sub.gallery_cols = 0;
        sub.legend = false;
        sub.fits.retain(|f| f.panel == p);
        sub.labels.retain(|l| l.panel == p);
        sub.note = g.panel_notes.get(p).cloned().unwrap_or_default();
        let ser: Vec<Series> = series
            .iter()
            .filter(|s| s.panel == p)
            .map(|s| Series {
                label: s.label.clone(),
                pts: s.pts.clone(),
                yerr: s.yerr.clone(),
                kind: s.kind,
                color: s.color,
                style: s.style,
                panel: s.panel,
                xyz: s.xyz.clone(),
            })
            .collect();
        let last_row = i + cols >= panels.len();
        let titles = match (last_row, c == 0) {
            (true, true) => Titles::Both,
            (true, false) => Titles::X,
            (false, true) => Titles::Y,
            _ => Titles::None,
        };
        let (prims, lay) = render_one(&sub, &ser, cell, titles, 0.8, k);
        out.extend(prims);
        first.get_or_insert(lay);
    }
    let lay = first.unwrap_or(Layout { frame: page, xr: (0.0, 1.0), yr: (0.0, 1.0), x_log: false, y_log: false });
    (out, lay)
}

#[derive(Clone, Copy, PartialEq)]
enum Titles {
    Both,
    X,
    Y,
    None,
}

/// Splits a polyline into dashes (reference spectra are drawn dashed).
fn dashes(pts: &[Pos2], on: f32, off: f32) -> Vec<Vec<Pos2>> {
    let mut out = vec![];
    let mut cur = vec![];
    let mut left = on;
    let mut drawing = true;
    for w in pts.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut len = (b - a).length();
        while len > 0.0 {
            let step = len.min(left);
            let p = a + (b - a).normalized() * step;
            if drawing {
                if cur.is_empty() {
                    cur.push(a);
                }
                cur.push(p);
            }
            left -= step;
            len -= step;
            a = p;
            if left <= 0.0 {
                if drawing && cur.len() >= 2 {
                    out.push(std::mem::take(&mut cur));
                }
                cur.clear();
                drawing = !drawing;
                left = if drawing { on } else { off };
            }
        }
    }
    if cur.len() >= 2 {
        out.push(cur);
    }
    out
}

fn render_one(g: &Graph, series: &[Series], page: Rect, titles: Titles, zoom: f32, k: Option<f32>) -> (Vec<Prim>, Layout) {
    let mut out = vec![];
    let fig = k.map(|k| (k, &g.fig));
    let black = if fig.is_some() { Color32::BLACK } else { Color32::from_rgb(0x2B, 0x2F, 0x36) };
    let grid = Color32::from_rgb(0xEC, 0xEE, 0xF2);
    out.push(Prim::Rect { rect: page, fill: Some(Color32::WHITE), stroke: None });
    let s = match fig {
        // the whole layout follows the type size, so fonts come out in exact points
        Some((k, f)) => k * f.font_pt / 13.0,
        None => (page.width() / 600.0).clamp(0.6, 2.5) * if zoom < 1.0 { 1.0 / zoom.max(0.5) * 0.6 } else { 1.0 },
    };
    let font = 13.0 * s;
    // line widths: style width 1.5 = the figure's line width; axes and ticks
    let lw_of = |w: f32| match fig {
        Some((k, f)) => w / 1.5 * f.line_pt * k,
        None => w * s,
    };
    let axis_w = fig.map(|(k, f)| f.axis_pt * k).unwrap_or(1.2 * s);
    let show_grid = fig.is_none_or(|(_, f)| f.grid);
    let is_map = series.iter().any(|s| s.kind == PlotKind::Map);
    let map = if is_map { map_grid(series) } else { contour_grid(series) };
    // figure pages are tighter: no space is wasted at print size
    let tight_fig = fig.is_some();
    let right = if map.is_some() { 118.0 } else if tight_fig { 16.0 } else { 30.0 };
    let with_y = titles == Titles::Both || titles == Titles::Y;
    let with_x = titles == Titles::Both || titles == Titles::X;
    let left = match (with_y, tight_fig) {
        (true, true) => 64.0,
        (true, false) => 78.0,
        (false, true) => 46.0,
        (false, false) => 58.0,
    };
    let bottom = match (with_x, tight_fig) {
        (true, true) => 48.0,
        (true, false) => 62.0,
        (false, true) => 34.0,
        (false, false) => 40.0,
    };
    let mut frame = Rect::from_min_max(
        pos2(page.left() + left * s, page.top() + 30.0 * s),
        pos2(page.right() - right * s, page.bottom() - bottom * s),
    );
    let lines: Vec<&Series> = series.iter().filter(|s| !matches!(s.kind, PlotKind::Contour | PlotKind::Map)).collect();
    let bounds = match &map {
        // the map fills the frame exactly; other plots on top keep to its range
        Some(m) => Some(((m.xs[0], m.xs[m.xs.len() - 1]), (m.ys[0], m.ys[m.ys.len() - 1]))),
        None => data_bounds(series, &g.fits, g.x_log, g.y_log),
    };
    let ((dx0, dx1), (dy0, dy1)) = bounds.unwrap_or(((0.0, 10.0), (0.0, 10.0)));
    let (mut dx0, mut dx1) = (dx0, dx1);
    // column plots need half a bar of room on each side
    if series.iter().any(|s| s.kind == PlotKind::Column) {
        let w = bar_spacing(series);
        dx0 -= w * 0.6;
        dx1 += w * 0.6;
    }
    let tight = |r: Option<(f64, f64)>, lo: f64, hi: f64| if map.is_some() { r.or(Some((lo, hi))) } else { r };
    let (xr, xt) = axis(tight(g.x_range, dx0, dx1), dx0, dx1, g.x_log);
    let (mut yr, mut yt) = axis(tight(g.y_range, dy0, dy1), dy0, dy1, g.y_log);
    // maps: the same µm per pixel on both axes (la_maps.py set_aspect("equal"))
    if is_map && map.is_some() && !g.x_log && !g.y_log {
        let (w, h) = ((xr.1 - xr.0).abs(), (yr.1 - yr.0).abs());
        if w > 0.0 && h > 0.0 {
            let k = (frame.width() as f64 / w).min(frame.height() as f64 / h);
            let (fw, fh) = ((w * k) as f32, (h * k) as f32);
            frame = Rect::from_min_size(pos2(frame.left() + (frame.width() - fw) / 2.0, frame.top()), vec2(fw, fh));
        }
    }
    // bars stand on the X axis when all values are positive
    if series.iter().any(|s| s.kind == PlotKind::Column) && g.y_range.is_none() && !g.y_log && dy0 >= 0.0 {
        yr.0 = 0.0;
        yt.retain(|v| *v >= 0.0);
    }
    let lay = Layout { frame, xr, yr, x_log: g.x_log, y_log: g.y_log };

    // light grid at the major ticks
    for &v in xt.iter().filter(|_| show_grid) {
        let x = lay.to_screen(v, yr.0).x;
        if x > frame.left() + 1.0 && x < frame.right() - 1.0 {
            out.push(Prim::Line { pts: vec![pos2(x, frame.top()), pos2(x, frame.bottom())], color: grid, width: 1.0 * s });
        }
    }
    for &v in yt.iter().filter(|_| show_grid) {
        let y = lay.to_screen(xr.0, v).y;
        if y > frame.top() + 1.0 && y < frame.bottom() - 1.0 {
            out.push(Prim::Line { pts: vec![pos2(frame.left(), y), pos2(frame.right(), y)], color: grid, width: 1.0 * s });
        }
    }

    if let Some(m) = &map {
        let levels = if g.z_levels > 0 { g.z_levels } else if is_map { crate::spectro::MAP_LEVELS } else { CONTOUR_LEVELS };
        let base = ScaleOpts {
            log: g.z_log,
            levels,
            lines: true,
            palette: g.palette,
            reverse: g.palette_reverse,
            range: g.z_range,
            smooth: false,
            line_every: 1,
        };
        let opts = if is_map && g.map_contour {
            // filled contour plot of the map (la_maps.py contourf: 40 log levels, no lines);
            // optional lines at about every tenth of the levels
            ScaleOpts { lines: g.map_lines, smooth: true, line_every: (levels / MAP_LINES_SHOWN).max(1), ..base }
        } else if is_map {
            // la_maps.py: pixel map, log scale (if chosen), 40 fill levels, no contour lines
            ScaleOpts { lines: false, ..base }
        } else {
            base
        };
        draw_contour(&mut out, m, &lay, s, font, black, &g.z_title, opts);
    } else if series.iter().any(|s| s.kind == PlotKind::Contour) {
        out.push(Prim::Text {
            pos: frame.center(),
            text: "A contour plot needs at least two Y columns or spectra".into(),
            size: font,
            color: black,
            align: (0.5, 0.5),
            vertical: false,
        });
    }

    // data, clipped by drawing order; points outside are skipped
    let inside = |p: Pos2| frame.expand(1.0).contains(p);
    let ncol = series.iter().filter(|s| s.kind == PlotKind::Column).count().max(1);
    let mut col_i = 0;
    // filled peak components under the fits
    for f in &g.fits {
        for comp in &f.components {
            let fill = Color32::from_rgba_unmultiplied(
                (comp.color >> 16) as u8,
                (comp.color >> 8) as u8,
                comp.color as u8,
                90,
            );
            let inside: Vec<(f64, f64)> = comp.pts.iter().copied().filter(|p| p.0 >= xr.0 && p.0 <= xr.1 && p.1.is_finite()).collect();
            if inside.len() >= 2 {
                let base = f.base.clamp(yr.0, yr.1);
                let top = inside.iter().map(|p| lay.to_screen(p.0, p.1.clamp(yr.0, yr.1))).collect();
                let bottom = inside.iter().map(|p| lay.to_screen(p.0, base)).collect();
                out.push(Prim::Area { top, bottom, fill });
            }
        }
    }
    for sr in lines.iter().copied() {
        let lc = match sr.style {
            Some(st) => rgb(st.color),
            None => rgb(LINE_COLORS[sr.color % LINE_COLORS.len()]),
        };
        let lw = lw_of(sr.style.map(|st| st.width).unwrap_or(1.5));
        let dashed = sr.style.is_some_and(|st| st.dashed);
        let pts: Vec<Pos2> = sr
            .pts
            .iter()
            .filter(|(x, y)| (!g.x_log || *x > 0.0) && (!g.y_log || *y > 0.0))
            .map(|&(x, y)| lay.to_screen(x, y))
            .collect();
        match sr.kind {
            PlotKind::Column => {
                let spacing = bar_spacing(series);
                let group = spacing * 0.8;
                let bw = group / ncol as f64;
                let base = if g.y_log { yr.0 } else { 0.0f64.clamp(yr.0, yr.1) };
                for &(x, y) in &sr.pts {
                    let x0 = x - group / 2.0 + bw * col_i as f64;
                    let a = lay.to_screen(x0, base);
                    let b = lay.to_screen(x0 + bw, y);
                    let r = Rect::from_two_pos(a, b).intersect(frame);
                    if r.width() > 0.0 && r.height() >= 0.0 {
                        out.push(Prim::Rect {
                            rect: r,
                            fill: Some(rgb(FILL_COLORS[sr.color % FILL_COLORS.len()])),
                            stroke: Some((black, 1.0 * s)),
                        });
                    }
                }
                col_i += 1;
            }
            PlotKind::Line | PlotKind::LineSymbol => {
                for seg in split_inside(&pts, &frame) {
                    if dashed {
                        for d in dashes(&seg, 5.0 * s, 3.0 * s) {
                            out.push(Prim::Line { pts: d, color: lc, width: lw });
                        }
                    } else {
                        out.push(Prim::Line { pts: seg, color: lc, width: lw });
                    }
                }
            }
            PlotKind::Scatter | PlotKind::Contour | PlotKind::Map => {}
        }
        // error bars from a yEr column next to the Y column
        for (i, &(x, y)) in sr.pts.iter().enumerate() {
            if let Some(Some(e)) = sr.yerr.get(i) {
                let (a, b) = (lay.to_screen(x, y - e), lay.to_screen(x, y + e));
                if inside(a) || inside(b) {
                    let (a, b) = (clamp_y(a, &frame), clamp_y(b, &frame));
                    out.push(Prim::Line { pts: vec![a, b], color: lc, width: 1.0 * s });
                    for p in [a, b] {
                        out.push(Prim::Line {
                            pts: vec![p - vec2(4.0 * s, 0.0), p + vec2(4.0 * s, 0.0)],
                            color: lc,
                            width: 1.0 * s,
                        });
                    }
                }
            }
        }
        if matches!(sr.kind, PlotKind::Scatter | PlotKind::LineSymbol) {
            for &p in pts.iter().filter(|p| inside(**p)) {
                symbol(&mut out, sr.color, p, 4.0 * s, lc);
            }
        }
    }
    for (i, f) in g.fits.iter().enumerate() {
        let c = rgb(f.color.unwrap_or(LINE_COLORS[(fit_color_start(series) + i) % LINE_COLORS.len()]));
        let pts: Vec<Pos2> = f
            .pts
            .iter()
            .filter(|(x, y)| y.is_finite() && (!g.x_log || *x > 0.0) && (!g.y_log || *y > 0.0))
            .map(|&(x, y)| lay.to_screen(x, y))
            .collect();
        for seg in split_inside(&pts, &frame) {
            if f.dashed {
                for d in dashes(&seg, 5.0 * s, 3.0 * s) {
                    out.push(Prim::Line { pts: d, color: c, width: lw_of(1.6) });
                }
            } else {
                out.push(Prim::Line { pts: seg, color: c, width: lw_of(2.0) });
            }
        }
    }
    // dotted marker lines and peak labels
    for &m in &g.markers {
        let x = lay.to_screen(m, yr.0).x;
        if x > frame.left() && x < frame.right() {
            let seg = [pos2(x, frame.top()), pos2(x, frame.bottom())];
            for d in dashes(&seg, 2.0 * s, 3.0 * s) {
                out.push(Prim::Line { pts: d, color: Color32::from_gray(110), width: 1.0 * s });
            }
        }
    }
    for l in &g.labels {
        let p = lay.to_screen(l.x, l.y);
        if frame.contains(p) {
            out.push(Prim::Circle { c: p, r: 2.2 * s, fill: black });
            out.push(Prim::Text {
                pos: p - vec2(0.0, 6.0 * s),
                text: l.text.clone(),
                size: font * 0.8,
                color: black,
                align: (0.5, 1.0),
                vertical: false,
            });
        }
    }

    // axes: bottom/left with ticks and labels; top/right as plain lines, or in figure
    // mode a box with mirrored ticks or an open L frame
    let boxed = fig.is_none_or(|(_, f)| f.box_frame);
    if boxed {
        out.push(Prim::Rect { rect: frame, fill: None, stroke: Some((black, axis_w)) });
    } else {
        out.push(Prim::Line { pts: vec![frame.left_top(), frame.left_bottom(), frame.right_bottom()], color: black, width: axis_w });
    }
    let tick_in = fig.is_some_and(|(_, f)| f.ticks_in);
    let tick = match fig {
        Some((k, f)) => f.font_pt * 0.45 * k,
        None => 6.0 * s,
    };
    // ticks point down/left (out) or up/right (in); labels clear outward ticks only
    let td = if tick_in { -tick } else { tick };
    let gap = if tick_in { 0.0 } else { tick };
    let mirror = fig.is_some() && boxed;
    let minor_w = if fig.is_some() { axis_w } else { 1.0 * s };
    let xstep = step_of(&xt);
    for &v in &xt {
        let p = lay.to_screen(v, yr.0);
        if p.x < frame.left() - 0.5 || p.x > frame.right() + 0.5 {
            continue;
        }
        out.push(Prim::Line { pts: vec![p, p + vec2(0.0, td)], color: black, width: axis_w });
        if mirror {
            let q = pos2(p.x, frame.top());
            out.push(Prim::Line { pts: vec![q, q - vec2(0.0, td)], color: black, width: axis_w });
        }
        out.push(Prim::Text {
            pos: p + vec2(0.0, gap + 3.0 * s),
            text: tick_label(v, xstep),
            size: font,
            color: black,
            align: (0.5, 0.0),
            vertical: false,
        });
    }
    let ystep = step_of(&yt);
    for &v in &yt {
        let p = lay.to_screen(xr.0, v);
        if p.y < frame.top() - 0.5 || p.y > frame.bottom() + 0.5 {
            continue;
        }
        if g.hide_y_ticks {
            continue;
        }
        out.push(Prim::Line { pts: vec![p, p - vec2(td, 0.0)], color: black, width: axis_w });
        if mirror {
            let q = pos2(frame.right(), p.y);
            out.push(Prim::Line { pts: vec![q, q + vec2(td, 0.0)], color: black, width: axis_w });
        }
        out.push(Prim::Text {
            pos: p - vec2(gap + 4.0 * s, 0.0),
            text: tick_label(v, ystep),
            size: font,
            color: black,
            align: (1.0, 0.5),
            vertical: false,
        });
    }
    // minor ticks: one between majors on linear axes
    if !g.x_log {
        for w in xt.windows(2) {
            let p = lay.to_screen((w[0] + w[1]) / 2.0, yr.0);
            if p.x > frame.left() && p.x < frame.right() {
                out.push(Prim::Line { pts: vec![p, p + vec2(0.0, td * 0.5)], color: black, width: minor_w });
                if mirror {
                    let q = pos2(p.x, frame.top());
                    out.push(Prim::Line { pts: vec![q, q - vec2(0.0, td * 0.5)], color: black, width: minor_w });
                }
            }
        }
    }
    if !g.y_log && !g.hide_y_ticks {
        for w in yt.windows(2) {
            let p = lay.to_screen(xr.0, (w[0] + w[1]) / 2.0);
            if p.y > frame.top() && p.y < frame.bottom() {
                out.push(Prim::Line { pts: vec![p, p - vec2(td * 0.5, 0.0)], color: black, width: minor_w });
                if mirror {
                    let q = pos2(frame.right(), p.y);
                    out.push(Prim::Line { pts: vec![q, q + vec2(td * 0.5, 0.0)], color: black, width: minor_w });
                }
            }
        }
    }
    let xt_title = if g.x_title.is_empty() { "X Axis Title" } else { &g.x_title };
    let yt_title = if g.y_title.is_empty() { "Y Axis Title" } else { &g.y_title };
    let title_size = if fig.is_some() { font } else { font * 1.15 };
    if matches!(titles, Titles::Both | Titles::X) {
        out.push(Prim::Text {
            pos: pos2(frame.center().x, page.bottom() - if tight_fig { 4.0 } else { 10.0 } * s),
            text: xt_title.into(),
            size: title_size,
            color: black,
            align: (0.5, 1.0),
            vertical: false,
        });
    }
    if matches!(titles, Titles::Both | Titles::Y) {
        out.push(Prim::Text {
            pos: pos2(page.left() + if tight_fig { 10.0 } else { 14.0 } * s, frame.center().y),
            text: yt_title.into(),
            size: title_size,
            color: black,
            align: (0.5, 0.5),
            vertical: true,
        });
    }

    // legend, top-left inside the frame
    if g.legend && (!lines.is_empty() || !g.fits.is_empty()) {
        let mut p = frame.left_top() + vec2(12.0 * s, 10.0 * s);
        let row = font * 1.35;
        // long overlays (a folder of spectra) list the first entries only
        let more = lines.len().saturating_sub(LEGEND_MAX);
        let mut entries: Vec<(String, Option<usize>, PlotKind, Color32)> = lines
            .iter()
            .take(LEGEND_MAX)
            .map(|sr| {
                let c = sr.style.map(|st| rgb(st.color)).unwrap_or(rgb(LINE_COLORS[sr.color % LINE_COLORS.len()]));
                (sr.label.clone(), Some(sr.color), sr.kind, c)
            })
            .chain(g.fits.iter().enumerate().map(|(i, f)| {
                let c = f.color.unwrap_or(LINE_COLORS[(fit_color_start(series) + i) % LINE_COLORS.len()]);
                (f.label.clone(), None, PlotKind::Line, rgb(c))
            }))
            .collect();
        if more > 0 {
            // text-only row (Contour marks "no line sample")
            entries.insert(LEGEND_MAX, (format!("… and {more} more"), None, PlotKind::Contour, black));
        }
        let width = entries.iter().map(|e| e.0.chars().count()).max().unwrap_or(1) as f32 * font * 0.56 + 44.0 * s;
        out.push(Prim::Rect {
            rect: Rect::from_min_size(p - vec2(6.0 * s, 4.0 * s), vec2(width, row * entries.len() as f32 + 6.0 * s)),
            fill: Some(Color32::WHITE),
            stroke: None,
        });
        for (label, color, kind, c) in entries {
            let mid = p + vec2(14.0 * s, row / 2.0);
            match kind {
                PlotKind::Column => out.push(Prim::Rect {
                    rect: Rect::from_center_size(mid, vec2(18.0 * s, 10.0 * s)),
                    fill: Some(rgb(FILL_COLORS[color.unwrap_or(0) % FILL_COLORS.len()])),
                    stroke: Some((black, 1.0 * s)),
                }),
                PlotKind::Contour => {}
                _ => {
                    if kind != PlotKind::Scatter {
                        out.push(Prim::Line {
                            pts: vec![mid - vec2(14.0 * s, 0.0), mid + vec2(14.0 * s, 0.0)],
                            color: c,
                            width: if color.is_none() { lw_of(2.0) } else { lw_of(1.5) },
                        });
                    }
                    if let (Some(ci), true) = (color, kind != PlotKind::Line) {
                        symbol(&mut out, ci, mid, 4.0 * s, c);
                    }
                }
            }
            out.push(Prim::Text {
                pos: p + vec2(34.0 * s, row / 2.0),
                text: label,
                size: font,
                color: black,
                align: (0.0, 0.5),
                vertical: false,
            });
            p.y += row;
        }
    }

    // parameter table pasted after fitting, top-right
    if !g.note.is_empty() {
        let row = font * 1.2;
        let w = g.note.iter().map(|l| l.chars().count()).max().unwrap_or(1) as f32 * font * 0.55 + 12.0 * s;
        let r = Rect::from_min_size(
            pos2(frame.right() - w - 8.0 * s, frame.top() + 8.0 * s),
            vec2(w, row * g.note.len() as f32 + 8.0 * s),
        );
        out.push(Prim::Rect { rect: r, fill: Some(Color32::from_rgb(0xFB, 0xFB, 0xFD)), stroke: Some((Color32::from_rgb(0xE3, 0xE5, 0xEB), 1.0 * s)) });
        for (i, l) in g.note.iter().enumerate() {
            out.push(Prim::Text {
                pos: r.left_top() + vec2(6.0 * s, 4.0 * s + row * i as f32),
                text: l.clone(),
                size: font * 0.92,
                color: black,
                align: (0.0, 0.0),
                vertical: false,
            });
        }
    }
    (out, lay)
}

const LEGEND_MAX: usize = 12;
/// Contour colour levels and resampling limits (estimated).
pub const CONTOUR_LEVELS: usize = 10;
const CONTOUR_MAX_COLS: usize = 400;
/// Viridis palette anchors.
const VIRIDIS: [u32; 9] = [0x440154, 0x472D7B, 0x3B528B, 0x2C728E, 0x21918C, 0x28AE80, 0x5EC962, 0xADDC30, 0xFDE725];

/// Colour-table entries of a colour map (256).
pub const CONTOUR_COLOR_TABLE: usize = 256;

/// Palette colour at t in 0..1, picked from a table of CONTOUR_COLOR_TABLE entries.
pub fn viridis(t: f64) -> Color32 {
    let steps = (CONTOUR_COLOR_TABLE - 1) as f64;
    let t = (t.clamp(0.0, 1.0) * steps).round() / steps;
    let t = t * (VIRIDIS.len() - 1) as f64;
    let i = (t.floor() as usize).min(VIRIDIS.len() - 2);
    let f = t - i as f64;
    let (a, b) = (rgb(VIRIDIS[i]), rgb(VIRIDIS[i + 1]));
    let mix = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * f).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// A regular map built from several curves: columns share one X grid, each curve is a row.
pub struct ContourMap {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub z: Vec<Vec<f64>>,
}

/// First number in a label ("300 K", "t=5 min", "scan_012") or None.
pub fn number_in(label: &str) -> Option<f64> {
    let chars: Vec<char> = label.chars().collect();
    let start = chars.iter().position(|c| c.is_ascii_digit())?;
    let neg = start > 0 && chars[start - 1] == '-' && (start == 1 || !chars[start - 2].is_alphanumeric());
    let num: String = chars[start..].iter().take_while(|c| c.is_ascii_digit() || **c == '.').collect();
    num.trim_end_matches('.').parse::<f64>().ok().map(|v| if neg { -v } else { v })
}

pub fn contour_grid(series: &[Series]) -> Option<ContourMap> {
    let rows: Vec<&Series> = series.iter().filter(|s| s.kind == PlotKind::Contour && s.pts.len() >= 2).collect();
    if rows.len() < 2 {
        return None;
    }
    let sorted: Vec<Vec<(f64, f64)>> = rows
        .iter()
        .map(|s| {
            let mut p = s.pts.clone();
            p.sort_by(|a, b| a.0.total_cmp(&b.0));
            p
        })
        .collect();
    let x0 = sorted.iter().map(|p| p[0].0).fold(f64::MAX, f64::min);
    let x1 = sorted.iter().map(|p| p[p.len() - 1].0).fold(f64::MIN, f64::max);
    if !(x1 > x0) {
        return None;
    }
    let ncols = sorted.iter().map(|p| p.len()).max().unwrap_or(2).clamp(2, CONTOUR_MAX_COLS);
    let xs: Vec<f64> = (0..ncols).map(|i| x0 + (x1 - x0) * i as f64 / (ncols - 1) as f64).collect();
    // row positions: numbers in the labels when they are all distinct, otherwise 1, 2, 3 ...
    let nums: Vec<Option<f64>> = rows.iter().map(|s| number_in(&s.label)).collect();
    let mut distinct: Vec<f64> = nums.iter().flatten().copied().collect();
    distinct.sort_by(|a, b| a.total_cmp(b));
    distinct.dedup();
    let use_nums = nums.iter().all(|n| n.is_some()) && distinct.len() == rows.len();
    let mut order: Vec<(f64, usize)> = (0..rows.len())
        .map(|i| (if use_nums { nums[i].unwrap() } else { (i + 1) as f64 }, i))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let interp = |p: &[(f64, f64)], x: f64| -> f64 {
        if x < p[0].0 || x > p[p.len() - 1].0 {
            return f64::NAN;
        }
        let k = p.partition_point(|q| q.0 < x).clamp(1, p.len() - 1);
        let (a, b) = (p[k - 1], p[k]);
        if b.0 == a.0 { a.1 } else { a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0) }
    };
    let z = order.iter().map(|&(_, i)| xs.iter().map(|&x| interp(&sorted[i], x)).collect()).collect();
    Some(ContourMap { xs, ys: order.iter().map(|o| o.0).collect(), z })
}

/// Turbo-like rainbow anchors (matplotlib "turbo" sampled at 0, 1/6 … 1; approximation).
const TURBO: [u32; 7] = [0x30123B, 0x4686FB, 0x1BE5B5, 0xA2FC3C, 0xFBB938, 0xE4460A, 0x7A0403];

/// Further presets: matplotlib colour maps sampled at equal steps (approximations).
const PLASMA: [u32; 10] = [0x0D0887, 0x46039F, 0x7201A8, 0x9C179E, 0xBD3786, 0xD8576B, 0xED7953, 0xFB9F3A, 0xFDCA26, 0xF0F921];
const INFERNO: [u32; 10] = [0x000004, 0x1B0C41, 0x4A0C6B, 0x781C6D, 0xA52C60, 0xCF4446, 0xED6925, 0xFB9B06, 0xF7D13D, 0xFCFFA4];
const MAGMA: [u32; 10] = [0x000004, 0x180F3D, 0x440F76, 0x721F81, 0x9E2F7F, 0xCD4071, 0xF1605D, 0xFD9668, 0xFECA8D, 0xFCFDBF];
const CIVIDIS: [u32; 10] = [0x00224E, 0x123570, 0x3B496C, 0x575D6D, 0x707173, 0x8A8678, 0xA59C74, 0xC3B369, 0xE1CC55, 0xFEE838];
const GREYS: [u32; 2] = [0xFFFFFF, 0x000000];
const COOLWARM: [u32; 8] = [0x3B4CC0, 0x6788EE, 0x9ABBFF, 0xC9D7F0, 0xEDD1C2, 0xF7A889, 0xE26952, 0xB40426];
/// 17 equal steps read off the colour bars of the AFM images in the 2DCC data package
/// (three images, identical to ±2 per channel).
const BLUEGOLD: [u32; 17] = [
    0x000000, 0x0C0D1F, 0x181A40, 0x24265F, 0x2F3768, 0x3B4B6F, 0x475D75, 0x64696F, 0x897159, 0xB27549, 0xCF8440, 0xE0A048, 0xF0BD50,
    0xF9D55B, 0xFEE396, 0xFEF0C9, 0xFEFEFC,
];
const JET: [u32; 9] = [0x000080, 0x0000FF, 0x0080FF, 0x00FFFF, 0x80FF80, 0xFFFF00, 0xFF8000, 0xFF0000, 0x800000];

pub fn palette_color(p: Palette, t: f64) -> Color32 {
    let table: &[u32] = match p {
        Palette::Viridis => return viridis(t),
        Palette::Turbo => &TURBO,
        Palette::Plasma => &PLASMA,
        Palette::Inferno => &INFERNO,
        Palette::Magma => &MAGMA,
        Palette::Cividis => &CIVIDIS,
        Palette::Greys => &GREYS,
        Palette::Coolwarm => &COOLWARM,
        Palette::Jet => &JET,
        Palette::BlueGold => &BLUEGOLD,
    };
    let steps = (CONTOUR_COLOR_TABLE - 1) as f64;
    let t = (t.clamp(0.0, 1.0) * steps).round() / steps * (table.len() - 1) as f64;
    let i = (t.floor() as usize).min(table.len() - 2);
    let f = t - i as f64;
    let (a, b) = (rgb(table[i]), rgb(table[i + 1]));
    let mix = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * f).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

#[derive(Clone, Copy)]
struct ScaleOpts {
    log: bool,
    levels: usize,
    lines: bool,
    palette: Palette,
    reverse: bool,
    /// Fixed colour-scale limits.
    range: Option<(f64, f64)>,
    /// Fill by bilinear interpolation inside each grid cell instead of one colour per point.
    smooth: bool,
    /// Draw a contour line at every n-th level.
    line_every: usize,
}

/// Map contour plots: sub-cells per grid cell side for the smooth fill, and about this many
/// contour lines when lines are switched on (both estimated: la_maps.py contourf draws none).
pub const MAP_SUBCELLS: usize = 6;
pub const MAP_LINES_SHOWN: usize = 10;

/// Raster of map points: unique X and Y (rounded to 0.001 µm) and Z on that grid
/// (la_maps.py to_grid).
fn map_grid(series: &[Series]) -> Option<ContourMap> {
    let pts: Vec<(f64, f64, f64)> = series.iter().filter(|s| s.kind == PlotKind::Map).flat_map(|s| s.xyz.clone()).collect();
    if pts.len() < 4 {
        return None;
    }
    let key = |v: f64| (v * 1000.0).round() as i64;
    let mut xs: Vec<i64> = pts.iter().map(|p| key(p.0)).collect();
    let mut ys: Vec<i64> = pts.iter().map(|p| key(p.1)).collect();
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    if xs.len() < 2 || ys.len() < 2 {
        return None;
    }
    let mut z = vec![vec![f64::NAN; xs.len()]; ys.len()];
    for p in &pts {
        let (c, r) = (xs.binary_search(&key(p.0)).ok()?, ys.binary_search(&key(p.1)).ok()?);
        z[r][c] = p.2;
    }
    Some(ContourMap {
        xs: xs.iter().map(|&v| v as f64 / 1000.0).collect(),
        ys: ys.iter().map(|&v| v as f64 / 1000.0).collect(),
        z,
    })
}

/// Filled contour bands, contour lines (marching squares) and a colour scale.
#[allow(clippy::too_many_arguments)]
fn draw_contour(
    out: &mut Vec<Prim>,
    m: &ContourMap,
    lay: &Layout,
    s: f32,
    font: f32,
    ink: Color32,
    z_title: &str,
    opts: ScaleOpts,
) {
    let log = opts.log && m.z.iter().flatten().any(|v| v.is_finite() && *v > 0.0);
    let finite = m.z.iter().flatten().copied().filter(|v| v.is_finite() && (!log || *v > 0.0));
    let (zmin, zmax) = finite.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    if zmin > zmax {
        return;
    }
    // linear: nice ticks are the levels; log: from the lowest value to the doubling tick above
    // the highest (la_maps.py color_norm / log_ticks), split into `levels` log-spaced bands
    // fixed limits (Graph settings) replace the data range; values beyond them get the end colours
    let fixed = opts.range.filter(|(a, b)| b > a && (!log || *a > 0.0));
    let n = opts.levels.max(2);
    let (lo, hi, levels, ticks) = if log {
        let (lo, hi) = match fixed {
            Some(r) => r,
            None => (zmin, *crate::spectro::log_ticks(zmin, zmax, crate::spectro::MAP_MAX_TICKS).last().unwrap()),
        };
        let mut t = crate::spectro::log_ticks(lo, hi, crate::spectro::MAP_MAX_TICKS);
        t.retain(|v| *v <= hi * (1.0 + 1e-9));
        let lv: Vec<f64> = (0..=n).map(|i| lo * (hi / lo).powf(i as f64 / n as f64)).collect();
        (lo, hi, lv, t)
    } else if let Some((lo, hi)) = fixed {
        let lv: Vec<f64> = (0..=n).map(|i| lo + (hi - lo) * i as f64 / n as f64).collect();
        (lo, hi, lv, nice_ticks(lo, hi, 6).2)
    } else {
        let (lo, hi, lv) = nice_ticks(zmin, zmax, opts.levels);
        (lo, hi, lv.clone(), lv)
    };
    let nb = (levels.len() - 1).max(1);
    let frac = |v: f64| if log { (v / lo).ln() / (hi / lo).ln() } else { (v - lo) / (hi - lo) };
    let band = |v: f64| ((frac(v) * nb as f64).floor().max(0.0) as usize).min(nb - 1);
    let color = |b: usize| {
        let t = (b as f64 + 0.5) / nb as f64;
        palette_color(opts.palette, if opts.reverse { 1.0 - t } else { t })
    };
    // cell edges halfway between grid points
    let edges = |v: &[f64]| -> Vec<f64> {
        let n = v.len();
        let mut e = vec![v[0]];
        e.extend((1..n).map(|i| (v[i - 1] + v[i]) / 2.0));
        e.push(v[n - 1]);
        e
    };
    let (ex, ey) = (edges(&m.xs), edges(&m.ys));
    if opts.smooth {
        // bilinear values on MAP_SUBCELLS² sub-cells of every grid cell with four values;
        // runs of one colour along a sub-row become one rectangle
        let n = MAP_SUBCELLS;
        for r in 0..m.ys.len().saturating_sub(1) {
            for j in 0..n {
                let ty = (j as f64 + 0.5) / n as f64;
                let y0 = m.ys[r] + (m.ys[r + 1] - m.ys[r]) * j as f64 / n as f64;
                let y1 = m.ys[r] + (m.ys[r + 1] - m.ys[r]) * (j + 1) as f64 / n as f64;
                let mut run: Option<(usize, f64)> = None; // (band, start x)
                let flush = |run: &mut Option<(usize, f64)>, x_end: f64, out: &mut Vec<Prim>| {
                    if let Some((b, x0)) = run.take() {
                        let rect = Rect::from_two_pos(lay.to_screen(x0, y0), lay.to_screen(x_end, y1));
                        out.push(Prim::Rect { rect: rect.expand(0.3), fill: Some(color(b)), stroke: None });
                    }
                };
                for c in 0..m.xs.len().saturating_sub(1) {
                    let v = [m.z[r][c], m.z[r][c + 1], m.z[r + 1][c], m.z[r + 1][c + 1]];
                    for i in 0..n {
                        let x0 = m.xs[c] + (m.xs[c + 1] - m.xs[c]) * i as f64 / n as f64;
                        if v.iter().any(|q| !q.is_finite()) {
                            flush(&mut run, x0, out);
                            continue;
                        }
                        let tx = (i as f64 + 0.5) / n as f64;
                        let z = v[0] * (1.0 - tx) * (1.0 - ty) + v[1] * tx * (1.0 - ty) + v[2] * (1.0 - tx) * ty + v[3] * tx * ty;
                        let b = band(z);
                        match run {
                            Some((rb, _)) if rb == b => {}
                            _ => {
                                flush(&mut run, x0, out);
                                run = Some((b, x0));
                            }
                        }
                    }
                }
                flush(&mut run, *m.xs.last().unwrap(), out);
            }
        }
    }
    for (r, row) in m.z.iter().enumerate().filter(|_| !opts.smooth) {
        let mut c = 0;
        while c < row.len() {
            if !row[c].is_finite() {
                c += 1;
                continue;
            }
            // merge runs of equal colour into one rectangle
            let b = band(row[c]);
            let mut e = c + 1;
            while e < row.len() && row[e].is_finite() && band(row[e]) == b {
                e += 1;
            }
            let rect = Rect::from_two_pos(lay.to_screen(ex[c], ey[r]), lay.to_screen(ex[e], ey[r + 1]));
            out.push(Prim::Rect { rect: rect.expand(0.3), fill: Some(color(b)), stroke: None });
            c = e;
        }
    }
    // contour lines at the inner levels
    let line = Color32::from_rgba_unmultiplied(0x20, 0x20, 0x28, 110);
    let line_levels: &[f64] = if opts.lines { &levels } else { &[] };
    let every = opts.line_every.max(1);
    for &lv in line_levels.iter().enumerate().skip(1).take(nb.saturating_sub(1)).filter(|(k, _)| k % every == 0).map(|(_, v)| v) {
        for r in 0..m.ys.len() - 1 {
            for c in 0..m.xs.len() - 1 {
                let v = [m.z[r][c], m.z[r][c + 1], m.z[r + 1][c + 1], m.z[r + 1][c]];
                if v.iter().any(|q| !q.is_finite()) {
                    continue;
                }
                let corner = [(m.xs[c], m.ys[r]), (m.xs[c + 1], m.ys[r]), (m.xs[c + 1], m.ys[r + 1]), (m.xs[c], m.ys[r + 1])];
                let mut hits = vec![];
                for k in 0..4 {
                    let (a, b) = (v[k] - lv, v[(k + 1) % 4] - lv);
                    if (a < 0.0) != (b < 0.0) {
                        let t = a / (a - b);
                        let (p, q) = (corner[k], corner[(k + 1) % 4]);
                        hits.push(lay.to_screen(p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t));
                    }
                }
                for pair in hits.chunks(2).filter(|h| h.len() == 2) {
                    out.push(Prim::Line { pts: vec![pair[0], pair[1]], color: line, width: 0.7 * s });
                }
            }
        }
    }
    // colour scale right of the frame
    let f = lay.frame;
    let bar = Rect::from_min_max(pos2(f.right() + 16.0 * s, f.top()), pos2(f.right() + 30.0 * s, f.bottom()));
    for b in 0..nb {
        let y0 = bar.bottom() - bar.height() * b as f32 / nb as f32;
        let y1 = bar.bottom() - bar.height() * (b + 1) as f32 / nb as f32;
        out.push(Prim::Rect { rect: Rect::from_x_y_ranges(bar.x_range(), y1..=y0), fill: Some(color(b)), stroke: None });
    }
    out.push(Prim::Rect { rect: bar, fill: None, stroke: Some((ink, 1.0 * s)) });
    let shown: Vec<f64> = if log || fixed.is_some() {
        ticks.clone()
    } else {
        let every = nb.div_ceil(6);
        ticks.iter().copied().enumerate().filter(|(i, _)| i % every == 0).map(|(_, v)| v).collect()
    };
    let step = if log {
        0.0
    } else if fixed.is_some() && ticks.len() > 1 {
        ticks[1] - ticks[0]
    } else {
        (hi - lo) / nb as f64
    };
    for lv in shown {
        let f = frac(lv);
        if !(-1e-9..=1.0 + 1e-9).contains(&f) {
            continue;
        }
        let y = bar.bottom() - bar.height() * f as f32;
        let text = if log { crate::data::fmt_num(lv) } else { tick_label(lv, step) };
        out.push(Prim::Text { pos: pos2(bar.right() + 5.0 * s, y), text, size: font * 0.9, color: ink, align: (0.0, 0.5), vertical: false });
    }
    if !z_title.is_empty() {
        out.push(Prim::Text {
            pos: pos2(bar.right() + 54.0 * s, bar.center().y),
            text: z_title.to_string(),
            size: font,
            color: ink,
            align: (0.5, 0.5),
            vertical: true,
        });
    }
}

fn fit_color_start(series: &[Series]) -> usize {
    series.iter().map(|s| s.color + 1).max().unwrap_or(1)
}

fn bar_spacing(series: &[Series]) -> f64 {
    let mut xs: Vec<f64> =
        series.iter().filter(|s| s.kind == PlotKind::Column).flat_map(|s| s.pts.iter().map(|p| p.0)).collect();
    xs.sort_by(|a, b| a.total_cmp(b));
    xs.dedup();
    let d = xs.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 0.0).fold(f64::INFINITY, f64::min);
    if d.is_finite() { d } else { 1.0 }
}

fn axis(fixed: Option<(f64, f64)>, lo: f64, hi: f64, log: bool) -> ((f64, f64), Vec<f64>) {
    if let Some((a, b)) = fixed {
        // a reversed range (hi, lo) draws a reversed axis, e.g. XPS binding energy
        let (lo, hi) = (a.min(b), a.max(b));
        let ticks = if log { log_ticks(lo, hi).2 } else { nice_ticks(lo, hi, 6).2 };
        return ((a, b), ticks.into_iter().filter(|v| *v >= a.min(b) - 1e-12 && *v <= a.max(b) + 1e-12).collect());
    }
    if log {
        let (a, b, t) = log_ticks(lo, hi);
        return ((a, b), t);
    }
    // 5% padding around the data; ticks are the "nice" values inside that range
    let pad = if hi > lo { (hi - lo) * 0.05 } else { lo.abs().max(1.0) * 0.1 };
    let (a, b) = (lo - pad, hi + pad);
    let t = nice_ticks(a, b, 6).2.into_iter().filter(|v| *v >= a - 1e-12 && *v <= b + 1e-12).collect();
    ((a, b), t)
}

fn step_of(t: &[f64]) -> f64 {
    if t.len() >= 2 { (t[1] - t[0]).abs() } else { 1.0 }
}

fn clamp_y(p: Pos2, r: &Rect) -> Pos2 {
    pos2(p.x, p.y.clamp(r.top(), r.bottom()))
}

/// Splits a polyline into runs of points that stay inside the frame.
fn split_inside(pts: &[Pos2], frame: &Rect) -> Vec<Vec<Pos2>> {
    let f = frame.expand(0.5);
    let mut out: Vec<Vec<Pos2>> = vec![];
    let mut cur: Vec<Pos2> = vec![];
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if let Some((ca, cb)) = clip_segment(a, b, &f) {
            if cur.last() != Some(&ca) {
                if cur.len() >= 2 {
                    out.push(std::mem::take(&mut cur));
                }
                cur.clear();
                cur.push(ca);
            }
            cur.push(cb);
        }
    }
    if cur.len() >= 2 {
        out.push(cur);
    }
    out
}

/// Liang–Barsky line clipping.
fn clip_segment(a: Pos2, b: Pos2, r: &Rect) -> Option<(Pos2, Pos2)> {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (p, q) in [(-d.x, a.x - r.left()), (d.x, r.right() - a.x), (-d.y, a.y - r.top()), (d.y, r.bottom() - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 <= t1).then(|| (a + d * t0, a + d * t1))
}

/// Symbol shape increment: circle, square, up triangle, down triangle, diamond.
fn symbol(out: &mut Vec<Prim>, idx: usize, c: Pos2, r: f32, color: Color32) {
    match idx % 5 {
        0 => out.push(Prim::Circle { c, r, fill: color }),
        1 => out.push(Prim::Rect {
            rect: Rect::from_center_size(c, Vec2::splat(r * 1.8)),
            fill: Some(color),
            stroke: None,
        }),
        2 => out.push(Prim::Poly {
            pts: vec![c + vec2(0.0, -r * 1.2), c + vec2(r * 1.1, r * 0.8), c + vec2(-r * 1.1, r * 0.8)],
            fill: color }),
        3 => out.push(Prim::Poly {
            pts: vec![c + vec2(0.0, r * 1.2), c + vec2(r * 1.1, -r * 0.8), c + vec2(-r * 1.1, -r * 0.8)],
            fill: color }),
        _ => out.push(Prim::Poly {
            pts: vec![c + vec2(0.0, -r * 1.3), c + vec2(r * 1.1, 0.0), c + vec2(0.0, r * 1.3), c + vec2(-r * 1.1, 0.0)],
            fill: color }),
    }
}

fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn to_svg(prims: &[Prim], page: Rect) -> String {
    let o = page.min.to_vec2();
    let p = |q: Pos2| format!("{:.2},{:.2}", q.x - o.x, q.y - o.y);
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.0} {h:.0}\" font-family=\"Arial, Helvetica, sans-serif\">\n",
        w = page.width(),
        h = page.height()
    );
    for pr in prims {
        match pr {
            Prim::Line { pts, color, width } => {
                let d: Vec<String> = pts.iter().map(|q| p(*q)).collect();
                s += &format!(
                    "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.2}\" stroke-linejoin=\"round\"/>\n",
                    d.join(" "),
                    hex(*color)
                );
            }
            Prim::Rect { rect, fill, stroke } => {
                s += &format!(
                    "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{}\"{}/>\n",
                    rect.left() - o.x,
                    rect.top() - o.y,
                    rect.width(),
                    rect.height(),
                    fill.map(hex).unwrap_or("none".into()),
                    stroke.map(|(c, w)| format!(" stroke=\"{}\" stroke-width=\"{w:.2}\"", hex(c))).unwrap_or_default()
                );
            }
            Prim::Circle { c, r, fill, .. } => {
                s += &format!(
                    "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{r:.2}\" fill=\"{}\"/>\n",
                    c.x - o.x,
                    c.y - o.y,
                    hex(*fill)
                );
            }
            Prim::Poly { pts, fill, .. } => {
                let d: Vec<String> = pts.iter().map(|q| p(*q)).collect();
                s += &format!("<polygon points=\"{}\" fill=\"{}\"/>\n", d.join(" "), hex(*fill));
            }
            Prim::Area { top, bottom, fill } => {
                let d: Vec<String> = top.iter().chain(bottom.iter().rev()).map(|q| p(*q)).collect();
                // fill colours carry premultiplied alpha; the SVG gets the plain colour + opacity
                let a = fill.a().max(1) as f32;
                let c = Color32::from_rgb(
                    (fill.r() as f32 * 255.0 / a).min(255.0) as u8,
                    (fill.g() as f32 * 255.0 / a).min(255.0) as u8,
                    (fill.b() as f32 * 255.0 / a).min(255.0) as u8,
                );
                s += &format!(
                    "<polygon points=\"{}\" fill=\"{}\" fill-opacity=\"{:.2}\"/>\n",
                    d.join(" "),
                    hex(c),
                    fill.a() as f32 / 255.0
                );
            }
            Prim::Text { pos, text, size, color, align, vertical } => {
                let anchor = if align.0 < 0.25 {
                    "start"
                } else if align.0 > 0.75 {
                    "end"
                } else {
                    "middle"
                };
                let baseline = if align.1 < 0.25 {
                    "hanging"
                } else if align.1 > 0.75 {
                    "auto"
                } else {
                    "middle"
                };
                let (x, y) = (pos.x - o.x, pos.y - o.y);
                let rot = if *vertical { format!(" transform=\"rotate(-90 {x:.2} {y:.2})\"") } else { String::new() };
                s += &format!(
                    "<text x=\"{x:.2}\" y=\"{y:.2}\" font-size=\"{size:.1}\" fill=\"{}\" text-anchor=\"{}\" dominant-baseline=\"{}\"{rot}>{}</text>\n",
                    hex(*color),
                    if *vertical { "middle" } else { anchor },
                    baseline,
                    esc(text)
                );
            }
            Prim::Label { pos, text, size, color } => {
                s += &format!(
                    "<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{size:.1}\" font-weight=\"bold\" fill=\"{}\" dominant-baseline=\"hanging\">{}</text>\n",
                    pos.x - o.x,
                    pos.y - o.y,
                    hex(*color),
                    esc(text)
                );
            }
        }
    }
    s += "</svg>\n";
    s
}

/// Width/height of a graph page: 4:3, or one 4:3 cell per gallery panel.
pub fn page_aspect(g: &Graph) -> f32 {
    if g.fig.on {
        return g.fig.width_mm.max(10.0) / g.fig.height_mm.max(10.0);
    }
    if g.gallery_cols == 0 {
        return 4.0 / 3.0;
    }
    let mut panels: Vec<usize> = g.plots.iter().map(|p| p.panel).chain(g.fits.iter().map(|f| f.panel)).collect();
    panels.sort_unstable();
    panels.dedup();
    let cols = g.gallery_cols.min(panels.len()).max(1);
    let rows = panels.len().div_ceil(cols).max(1);
    cols as f32 * 4.0 / 3.0 / rows as f32
}
