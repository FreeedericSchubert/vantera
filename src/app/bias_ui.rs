//! Bias series of current maps (C-AFM): open the scans, pick spots on the aligned map, and read
//! their current-voltage curves and the constant-factor test. Calculations: engine/bias.rs.

use super::*;
use crate::engine::bias::{self, FactorOpts, FactorTest, Frame, IvPoint, NullTest, Spot};
use data::Column;
use std::thread::JoinHandle;

pub(super) const TITLE: &str = "Bias series of current maps";

/// Everything computed for the selected spot.
struct SpotResult {
    iv: Vec<IvPoint>,
    test: Result<FactorTest, String>,
    null: Option<NullTest>,
    /// Currents per scan (spot, background), A.
    cur: Vec<Option<(f64, f64)>>,
    books: Vec<Workbook>,
    graphs: [Graph; 2],
}

type Loaded = Result<(bias::Series, Vec<String>), String>;

pub(super) struct BiasUi {
    source: String,
    lattice_nm: f64,
    paths: Vec<PathBuf>,
    load: Option<JoinHandle<Loaded>>,
    series: Option<bias::Series>,
    skipped: Vec<String>,
    err: String,
    biases: Vec<f64>,
    shown: usize,
    tex: Option<(usize, egui::TextureHandle, (f64, f64))>,
    spots: Vec<Spot>,
    sel: usize,
    r_nm: f64,
    opts: FactorOpts,
    res: Option<SpotResult>,
    dirty: bool,
}

/// The .ibw files of the chosen folders and files.
fn scan_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    let ibw = |p: &PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ibw"));
    let mut v: Vec<PathBuf> = paths
        .iter()
        .flat_map(|p| match std::fs::read_dir(p) {
            Ok(d) => d.filter_map(|e| e.ok().map(|e| e.path())).filter(ibw).collect(),
            Err(_) => vec![p.clone()],
        })
        .filter(ibw)
        .collect();
    v.sort_by(|a, b| natural_cmp(&a.file_name().unwrap_or_default().to_string_lossy(), &b.file_name().unwrap_or_default().to_string_lossy()));
    v.dedup();
    v
}

/// Reads and aligns; files that are not usable current maps are left out and named.
fn load(paths: &[PathBuf], lattice_nm: f64) -> Loaded {
    let files = scan_files(paths);
    if files.is_empty() {
        return Err("There are no Asylum .ibw files here.".into());
    }
    let (mut frames, mut skipped): (Vec<Frame>, Vec<String>) = (vec![], vec![]);
    for p in &files {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        match std::fs::read(p).map_err(|e| e.to_string()).and_then(|b| bias::read_frame(&name, &b)) {
            Ok(f) => frames.push(f),
            Err(e) => skipped.push(format!("{name}: {e}")),
        }
    }
    if frames.is_empty() {
        return Err(format!("None of the {} files is a current map with a bias. {}", files.len(), skipped[0]));
    }
    // acquisition order: the time in the files, else the file names
    if frames.iter().all(|f| f.time.is_some()) {
        frames.sort_by(|a, b| a.time.unwrap_or(0.0).total_cmp(&b.time.unwrap_or(0.0)));
    }
    bias::Series::new(frames, lattice_nm).map(|s| (s, skipped))
}

fn pa(v: f64) -> String {
    if v.is_finite() { data::fmt_num((v * 1e12 * 1e4).round() / 1e4) } else { String::new() }
}

fn column(short: &str, d: Designation, long: &str, units: &str, cells: Vec<String>) -> Column {
    let mut c = Column::new(short, d);
    (c.long_name, c.units, c.cells) = (long.into(), units.into(), cells);
    c
}

/// What the curvature says, against the scatter at empty positions where that is known.
fn verdict(t: &FactorTest, null: &Option<NullTest>) -> &'static str {
    let lim = null.as_ref().map_or(1.96, |n| n.z95.max(1.96));
    if t.curv_z > lim {
        "The spot rises faster than a constant factor × the background: a contribution of its own sets in."
    } else if t.curv_z < -lim {
        "The spot rises more slowly than a constant factor × the background: its excess levels off."
    } else {
        "No curvature found: a constant factor × the background describes the spot in this range."
    }
}

fn sweep_name(s: &bias::Series, q: usize) -> String {
    let b: Vec<f64> = s.frames.iter().zip(&s.sweep).filter(|(_, w)| **w == q).map(|(f, _)| f.bias).collect();
    match (b.first(), b.last()) {
        (Some(a), Some(z)) => format!("Sweep {} ({a:+} → {z:+} V)", q + 1),
        _ => format!("Sweep {}", q + 1),
    }
}

/// Workbooks (I–V, scans of the test) and graphs of one spot, names ending in `tag`.
fn documents(s: &bias::Series, r: &SpotResult, tag: &str) -> (Vec<Workbook>, [Graph; 2]) {
    let iv = &r.iv;
    let cells = |f: &dyn Fn(&IvPoint) -> String| iv.iter().map(f).collect::<Vec<_>>();
    let ln = |v: Option<f64>| v.filter(|v| v.is_finite()).map(|v| data::fmt_num((v * 1e5).round() / 1e5)).unwrap_or_default();
    let mut a = Workbook::new(&format!("IV {tag}"));
    a.columns = vec![
        column("A", Designation::X, "Bias", "V", cells(&|p| data::fmt_num(p.bias))),
        column("B", Designation::Y, "Spot", "pA", cells(&|p| pa(p.spot.0))),
        column("C", Designation::YError, "Standard error", "pA", cells(&|p| pa(p.spot.1))),
        column("D", Designation::Y, "Background", "pA", cells(&|p| pa(p.background.0))),
        column("E", Designation::YError, "Standard error", "pA", cells(&|p| pa(p.background.1))),
        column("F", Designation::Y, "ln(I spot / I background)", "", cells(&|p| ln(p.ln_ratio.map(|v| v.0)))),
        column("G", Designation::YError, "Standard error", "", cells(&|p| ln(p.ln_ratio.map(|v| v.1)))),
        column("H", Designation::Disregard, "Scans", "", cells(&|p| p.n.to_string())),
    ];
    a.rows = a.rows.max(iv.len());
    let plot = |book: &Workbook, y: &str, kind, color, label: String| DataPlot { book: book.name.clone(), ycol: y.into(), kind, color, label: Some(label), style: None, panel: 0 };
    let mut g1 = Graph::new(&format!("IV graph {tag}"));
    (g1.x_title, g1.y_title) = ("Bias (V)".into(), "Current (pA)".into());
    g1.plots = vec![plot(&a, "B", PlotKind::LineSymbol, 2, "Spot".into()), plot(&a, "D", PlotKind::LineSymbol, 1, "Background".into())];

    let mut b = Workbook::new(&format!("Factor {tag}"));
    b.columns.clear();
    let mut g2 = Graph::new(&format!("Factor graph {tag}"));
    (g2.x_title, g2.y_title) = ("|I| background (pA)".into(), "|I| spot (pA)".into());
    for f in r.test.iter().flat_map(|t| &t.sweeps) {
        let name = sweep_name(s, f.sweep);
        let (x, y) = (data::col_letter(b.columns.len()), data::col_letter(b.columns.len() + 1));
        b.columns.push(column(&x, Designation::X, "Background", "pA", f.points.iter().map(|p| pa(p.0)).collect()));
        b.columns.push(column(&y, Designation::Y, &name, "pA", f.points.iter().map(|p| pa(p.1)).collect()));
        b.rows = b.rows.max(f.points.len());
        let color = f.sweep + 1;
        g2.plots.push(plot(&b, &y, PlotKind::Scatter, color, name));
        let lo = f.points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let hi = f.points.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        let line = [lo, hi].map(|x| (x * 1e12, (f.offset + f.k * x) * 1e12)).to_vec();
        let mut c = FitCurve::simple(format!("k = {:.2} ± {:.2}", f.k, f.k_err), line);
        c.color = Some(graph::LINE_COLORS[color % graph::LINE_COLORS.len()]);
        g2.fits.push(c);
    }
    (vec![a, b], [g1, g2])
}

impl BiasUi {
    fn new(paths: Vec<PathBuf>) -> Self {
        let source = match &paths[..] {
            [p] => p.display().to_string(),
            v => v.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().to_string()).collect::<Vec<_>>().join(", "),
        };
        BiasUi {
            source,
            lattice_nm: bias::LATTICE_NM,
            paths,
            load: None,
            series: None,
            skipped: vec![],
            err: String::new(),
            biases: vec![],
            shown: 0,
            tex: None,
            spots: vec![],
            sel: 0,
            r_nm: 3.0,
            opts: FactorOpts::default(),
            res: None,
            dirty: false,
        }
    }

    fn start(&mut self) {
        let (p, a) = (self.paths.clone(), self.lattice_nm);
        self.err.clear();
        self.load = Some(std::thread::spawn(move || load(&p, a)));
    }

    /// Takes the finished alignment; spots stay where they were picked only if the grid is new.
    fn finish(&mut self, r: Loaded) {
        match r {
            Ok((s, skipped)) => {
                self.biases = s.biases();
                // the bias furthest from 0 V on the side of the test range
                self.shown = if self.opts.from < 0.0 { 0 } else { self.biases.len() - 1 };
                let (nx, ny) = s.size();
                self.r_nm = self.r_nm.clamp(2.0 * s.px_nm, 0.4 * nx.min(ny) as f64 * s.px_nm);
                if self.biases[0] > self.opts.to.min(self.opts.from) + 0.3 {
                    // no scans on the negative side: test the positive end instead
                    let top = self.biases[self.biases.len() - 1];
                    (self.opts.from, self.opts.to) = (top, top - 0.5);
                    self.shown = self.biases.len() - 1;
                }
                (self.series, self.skipped, self.tex, self.res) = (Some(s), skipped, None, None);
                self.spots.clear();
            }
            Err(e) => self.err = e,
        }
    }

    fn compute(&mut self) {
        self.dirty = false;
        self.res = None;
        let (Some(s), Some(p)) = (&self.series, self.spots.get(self.sel)) else { return };
        let others: Vec<Spot> = self.spots.iter().enumerate().filter(|(i, _)| *i != self.sel).map(|(_, q)| *q).collect();
        let cur = bias::spot_currents(s, *p, &others);
        let test = bias::factor_test(s, &cur, &self.opts);
        let null = test.is_ok().then(|| bias::null_test(s, &self.spots, p.r, &self.opts)).flatten();
        let mut r = SpotResult { iv: bias::iv_curve(s, &cur), test, null, cur, books: vec![], graphs: [Graph::new("a"), Graph::new("b")] };
        (r.books, r.graphs) = documents(s, &r, "preview");
        // no legends in the small preview (they would cover the points): the text has the colours
        r.graphs.iter_mut().for_each(|g| g.legend = false);
        // the preview shows the side of 0 V that is tested; the current is often far larger on the other
        let neg = self.opts.from + self.opts.to < 0.0;
        let side: Vec<&IvPoint> = r.iv.iter().filter(|p| if neg { p.bias <= 0.0 } else { p.bias >= 0.0 }).collect();
        let v = |f: fn(f64, f64) -> f64, x: fn(&IvPoint) -> [f64; 2]| side.iter().flat_map(|p| x(p)).reduce(f);
        if let (Some(x0), Some(x1), Some(y0), Some(y1)) =
            (v(f64::min, |p| [p.bias; 2]), v(f64::max, |p| [p.bias; 2]), v(f64::min, |p| [p.spot.0 * 1e12, p.background.0 * 1e12]), v(f64::max, |p| [p.spot.0 * 1e12, p.background.0 * 1e12]))
            && x1 > x0
            && y1 > y0
        {
            let (mx, my) = (0.04 * (x1 - x0), 0.06 * (y1 - y0));
            r.graphs[0].x_range = Some((x0 - mx, x1 + mx));
            r.graphs[0].y_range = Some((y0 - my, y1 + my));
        }
        self.res = Some(r);
    }

    fn texture(&mut self, ctx: &egui::Context) {
        let Some(s) = &self.series else { return };
        if self.tex.as_ref().is_some_and(|t| t.0 == self.shown) {
            return;
        }
        let m: Vec<f64> = s.mean_map(self.biases[self.shown]).iter().map(|v| v * 1e12).collect();
        // colour scale without the outermost 0.5 %: single-pixel spikes would hide the rest
        let (lo, hi) = (crate::engine::stats::percentile(&m, 0.005), crate::engine::stats::percentile(&m, 0.995));
        let span = if hi > lo { hi - lo } else { 1.0 };
        let px = m.iter().map(|&v| if v.is_finite() { graph::palette_color(graph::Palette::Cividis, ((v - lo) / span).clamp(0.0, 1.0)) } else { Color32::TRANSPARENT }).collect();
        let (nx, ny) = s.size();
        let t = ctx.load_texture("bias-map", ColorImage::new([nx, ny], px), egui::TextureOptions::NEAREST);
        self.tex = Some((self.shown, t, (lo, hi)));
    }

    fn map_ui(&mut self, ui: &mut egui::Ui) {
        self.texture(ui.ctx());
        let (Some(s), Some((_, tex, (lo, hi)))) = (&self.series, &self.tex) else { return };
        let (nx, ny) = s.size();
        let side = (ui.ctx().content_rect().height() - 230.0).clamp(240.0, 400.0);
        let k = side / nx.max(ny) as f32; // screen points per pixel
        let (rect, resp) = ui.allocate_exact_size(vec2(nx as f32 * k, ny as f32 * k), Sense::click());
        let p = ui.painter_at(rect);
        p.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let at = |q: &Spot| rect.min + vec2((q.x as f32 + 0.5) * k, (q.y as f32 + 0.5) * k);
        for (i, q) in self.spots.iter().enumerate() {
            let on = i == self.sel;
            // dark under light, so the ring shows on every map colour
            for (w, c) in [(if on { 4.0 } else { 3.0 }, Color32::from_black_alpha(170)), (if on { 2.0 } else { 1.0 }, Color32::WHITE)] {
                p.circle_stroke(at(q), q.r as f32 * k, Stroke::new(w, c));
            }
            if on {
                for f in [bias::ANNULUS.0, bias::ANNULUS.1] {
                    p.circle_stroke(at(q), (q.r * f) as f32 * k, Stroke::new(1.0, Color32::from_white_alpha(120)));
                }
            }
            p.text(at(q), Align2::CENTER_CENTER, (i + 1).to_string(), FontId::proportional(13.0), Color32::WHITE);
        }
        let range = format!("{lo:.1} … {hi:.1} pA");
        let px_nm = s.px_nm;
        if resp.clicked()
            && let Some(c) = resp.interact_pointer_pos()
        {
            let q = (c - rect.min) / k;
            let (x, y) = (q.x as f64 - 0.5, q.y as f64 - 0.5);
            match self.spots.iter().position(|s| (s.x - x).hypot(s.y - y) < s.r) {
                Some(i) => self.sel = i,
                None => {
                    self.spots.push(Spot { x, y, r: self.r_nm / px_nm });
                    self.sel = self.spots.len() - 1;
                }
            }
            self.r_nm = self.spots[self.sel].r * px_nm;
            self.dirty = true;
        }
        ui.horizontal(|ui| {
            let n = self.biases.len() - 1;
            ui.spacing_mut().slider_width = 190.0;
            let b = &self.biases;
            ui.add(egui::Slider::new(&mut self.shown, 0..=n).show_value(false));
            ui.label(format!("{:+} V", b[self.shown]));
            ui.label(RichText::new(range).color(c_muted()).size(12.0));
        });
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        let Some(px) = self.series.as_ref().map(|s| s.px_nm) else { return };
        ui.horizontal(|ui| {
            for i in 0..self.spots.len() {
                if ui.selectable_label(i == self.sel, format!("Spot {}", i + 1)).clicked() {
                    self.sel = i;
                    self.r_nm = self.spots[i].r * px;
                    self.dirty = true;
                }
            }
            if !self.spots.is_empty() && ui.button("Remove").clicked() {
                self.spots.remove(self.sel);
                self.sel = self.sel.min(self.spots.len().saturating_sub(1));
                self.dirty = true;
            }
        });
        ui.horizontal(|ui| {
            let (nx, ny) = self.series.as_ref().map_or((0, 0), |s| s.size());
            ui.label("Radius");
            if ui.add(egui::DragValue::new(&mut self.r_nm).speed(0.05).range(1.5 * px..=0.4 * nx.min(ny) as f64 * px).suffix(" nm").max_decimals(2)).changed()
                && let Some(q) = self.spots.get_mut(self.sel)
            {
                q.r = self.r_nm / px;
                self.dirty = true;
            }
            ui.label("Test range");
            for v in [&mut self.opts.from, &mut self.opts.to] {
                self.dirty |= ui.add(egui::DragValue::new(v).speed(0.02).range(-20.0..=20.0).suffix(" V").max_decimals(2)).changed();
            }
        });
    }

    fn results(&mut self, ui: &mut egui::Ui) {
        let (Some(s), Some(r)) = (&self.series, &self.res) else {
            ui.add_space(20.0);
            ui.label(RichText::new("Click a spot on the map. The ring between the two thin circles is its background.").color(c_muted()));
            return;
        };
        ui.spacing_mut().interact_size.y = 18.0;
        let height = ((ui.ctx().content_rect().height() - 410.0) / 2.0).clamp(95.0, 172.0);
        // a coloured square, then the text
        let key = |ui: &mut egui::Ui, color: usize, text: String| {
            ui.label(RichText::new("■").color(graph::rgb(graph::LINE_COLORS[color % graph::LINE_COLORS.len()])));
            ui.label(text);
        };
        ui.horizontal(|ui| {
            key(ui, 2, "Spot".into());
            key(ui, 1, "Background".into());
        });
        for g in &r.graphs {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            let page = fit_aspect(rect, graph::page_aspect(g));
            let page = if g.plots.is_empty() { page } else { Rect::from_center_size(rect.center(), vec2(page.width().max(rect.width().min(330.0)), rect.height())) };
            let (shown, series) = graph::shown(g, &r.books);
            let (prims, _) = graph::render(shown.as_ref().unwrap_or(g), &series, page);
            paint(&ui.painter_at(rect), &prims);
        }
        match &r.test {
            Ok(t) => {
                for f in &t.sweeps {
                    let text = format!("{}: k = {:.2} ± {:.2}, curvature p = {:.2}", sweep_name(s, f.sweep), f.k, f.k_err, f.curv_p);
                    ui.horizontal(|ui| key(ui, f.sweep + 1, text));
                }
                ui.label(RichText::new(verdict(t, &r.null)).strong());
                let null = match &r.null {
                    Some(n) => format!("{} empty positions: k = {:.2} ± {:.2}, 95 % have |z| < {:.1}.", n.n, n.k.0, n.k.1, n.z95),
                    None => "No room for a check at empty positions.".into(),
                };
                ui.label(RichText::new(format!("Curvature of all sweeps z = {:+.1}. {null}", t.curv_z)).color(c_muted()).size(12.0));
            }
            Err(e) => {
                ui.colored_label(c_error(), e.as_str());
            }
        }
        let lost = r.cur.iter().filter(|c| c.is_none()).count();
        if lost > 0 {
            ui.label(RichText::new(format!("The spot is outside the frame in {lost} of {} scans.", s.frames.len())).color(c_muted()).size(12.0));
        }
    }
}

impl App {
    pub(super) fn open_bias_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new().set_title("Folders with the .ibw scans of one area").pick_folders() {
            self.open_bias(p);
        }
    }

    fn open_bias(&mut self, paths: Vec<PathBuf>) {
        let mut b = BiasUi::new(paths);
        b.start();
        self.dialog = Some(Dialog::Bias(Box::new(b)));
    }

    /// Command line: `--bias FOLDER… [--bias-spot X,Y,R]…` (nm from the top left corner of the map).
    pub(super) fn auto_bias(&mut self, paths: Vec<PathBuf>, spots: &[&str]) {
        let mut b = BiasUi::new(paths);
        let r = load(&b.paths, b.lattice_nm);
        b.finish(r);
        if let Some(px) = b.series.as_ref().map(|s| s.px_nm) {
            for t in spots {
                match t.split(',').map(|v| v.trim().parse::<f64>().ok().filter(|v| v.is_finite())).collect::<Option<Vec<_>>>().as_deref() {
                    Some(&[x, y, r]) if r > 0.0 => b.spots.push(Spot { x: x / px, y: y / px, r: r / px }),
                    _ => b.err = format!("--bias-spot needs X,Y,R in nm, not {t:?}"),
                }
            }
            b.r_nm = b.spots.first().map_or(b.r_nm, |s| s.r * px);
            for i in 0..b.spots.len() {
                b.sel = i;
                b.compute();
                self.add_bias_results(&b);
            }
            b.sel = 0;
            b.dirty = !b.spots.is_empty();
        }
        self.dialog = Some(Dialog::Bias(Box::new(b)));
    }

    pub(super) fn bias_dialog(&mut self, ui: &mut egui::Ui, b: &mut BiasUi) -> bool {
        if b.load.as_ref().is_some_and(|h| h.is_finished())
            && let Some(h) = b.load.take()
        {
            let r = h.join().unwrap_or_else(|_| Err("Reading the scans stopped unexpectedly.".into()));
            b.finish(r);
        }
        let mut keep = true;
        ui.set_width(if b.series.is_some() { 830.0 } else { 420.0 });
        ui.label(RichText::new(clip_text(&b.source, 110)).color(c_muted()).size(12.0));
        if b.load.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading and aligning the scans…");
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        } else if let Some(s) = &b.series {
            let free = s.support.iter().filter(|&&n| n == 0).count();
            let (dx, dy) = s.drift_range();
            let mut info = format!("{} scans, {} sweep(s), drift up to {:.1} nm.", s.frames.len(), s.offset.len(), dx.hypot(dy));
            if free > 0 {
                info += &format!(" {free} scans show nothing to align on; their position is interpolated.");
            }
            if s.offset.iter().any(Option::is_none) {
                info += " A sweep has no 0 V scan: its current offset is not removed.";
            }
            ui.label(info);
            if !b.skipped.is_empty() {
                ui.label(RichText::new(format!("{} file(s) left out", b.skipped.len())).color(c_muted())).on_hover_text(b.skipped.join("\n"));
            }
            // while a value is dragged the result follows only at the end
            if b.dirty && !ui.input(|i| i.pointer.any_down()) {
                b.compute();
            }
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| b.map_ui(ui));
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.set_width(400.0);
                    b.controls(ui);
                    b.results(ui);
                });
            });
        }
        if !b.err.is_empty() {
            ui.colored_label(c_error(), b.err.as_str());
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(b.res.is_some() && !b.dirty, egui::Button::new("Add spot to project")).on_hover_text("Workbooks, graphs and a result table of the selected spot").clicked() {
                self.add_bias_results(b);
            }
            if ui.button("Close").clicked() {
                keep = false;
            }
            if b.series.is_some() && b.load.is_none() {
                ui.add_space(16.0);
                ui.label("Lattice constant").on_hover_text("Scans that resolve the atomic lattice are also aligned on it. 0: do not use it.");
                ui.add(egui::DragValue::new(&mut b.lattice_nm).speed(0.001).range(0.0..=1.0).suffix(" nm").max_decimals(3));
                if ui.button("Align again").on_hover_text("Clears the picked spots").clicked() {
                    b.start();
                }
            }
        });
        keep
    }

    fn add_bias_results(&mut self, b: &BiasUi) {
        let (Some(s), Some(r), Some(p)) = (&b.series, &b.res, b.spots.get(b.sel)) else { return };
        let tag = (1..).map(|i| format!("spot {i}")).find(|t| !self.project.books.iter().any(|w| w.name == format!("IV {t}")) && !self.project.graphs.iter().any(|g| g.name == format!("IV graph {t}"))).unwrap_or_default();
        let (books, graphs) = documents(s, r, &tag);
        for w in books.into_iter().filter(|w| !w.columns.is_empty()) {
            self.add_book(w);
        }
        for g in graphs.into_iter().filter(|g| !g.plots.is_empty()) {
            self.project.graphs.push(g);
            self.activate(Win::Graph(self.project.graphs.len() - 1));
        }
        let row = |a: &str, v: String| vec![a.to_string(), v];
        let mut t = vec![
            row("Quantity", "Value".into()),
            row("Scans", format!("{} ({})", s.frames.len(), b.source)),
            row("Spot centre x, y; radius (nm)", format!("{:.2}, {:.2}; {:.2}", p.x * s.px_nm, p.y * s.px_nm, p.r * s.px_nm)),
            row("Background ring (radii)", format!("{} to {}", bias::ANNULUS.0, bias::ANNULUS.1)),
            row("Test range (V)", format!("{} to {}", b.opts.from, b.opts.to)),
        ];
        for (q, o) in s.offset.iter().enumerate() {
            t.push(row(&format!("{}: current at 0 V, subtracted (pA)", sweep_name(s, q)), o.map_or("no 0 V scan".into(), |v| format!("{:.2}", v * 1e12))));
        }
        match &r.test {
            Ok(f) => {
                for q in &f.sweeps {
                    t.push(row(&format!("{}: factor k", sweep_name(s, q.sweep)), format!("{:.3} ± {:.3} ({} scans)", q.k, q.k_err, q.n)));
                    t.push(row(&format!("{}: curvature t, p", sweep_name(s, q.sweep)), format!("{:+.2}, {:.4}", q.curv_t, q.curv_p)));
                }
                t.push(row("Curvature of all sweeps, z", format!("{:+.2}", f.curv_z)));
                if let Some(n) = &r.null {
                    t.push(row("Empty positions: number; k mean ± sd; 95 % of |z| below", format!("{}; {:.3} ± {:.3}; {:.2}", n.n, n.k.0, n.k.1, n.z95)));
                }
                t.push(row("Result", verdict(f, &r.null).into()));
            }
            Err(e) => t.push(row("Factor test", e.clone())),
        }
        let title = format!("{TITLE}: {tag}");
        self.report("BiasSeries", title, t);
        self.status = format!("Added {tag} of the bias series to the project");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 40 × 40 px of 1 nm, 0 … −2 V; a disk at (12, 25) nm carries 1.5 × the local current.
    fn series() -> bias::Series {
        let frames = (0..=20)
            .map(|i| {
                let b = -(i as f64) / 10.0;
                let local = 50.0 * ((-b - 2.0) / 0.15).exp();
                let z = (0..1600).map(|j| {
                    let k = if ((j % 40) as f64 - 12.0).hypot((j / 40) as f64 - 25.0) < 4.0 { 1.5 } else { 1.0 };
                    (-(20.0 * (-b / 0.2).tanh() + k * local) - 0.01 * ((j * 7919 + i * 31) % 13) as f64) as f32 * 1e-12
                });
                Frame { name: i.to_string(), bias: b, time: None, nx: 40, ny: 40, px_nm: 1.0, cur: vec![z.collect()] }
            })
            .collect();
        bias::Series::new(frames, 0.0).unwrap()
    }

    fn click(b: &mut BiasUi, ctx: &egui::Context, map_px: (f32, f32)) {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0));
        let mut origin = Pos2::ZERO;
        let mut frame = |b: &mut BiasUi, events: Vec<egui::Event>| {
            let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| {
                origin = ui.next_widget_position();
                b.map_ui(ui);
            });
            origin
        };
        let o = frame(b, vec![]);
        let p = o + vec2((map_px.0 + 0.5) * 10.0, (map_px.1 + 0.5) * 10.0); // 400 points for 40 px
        let press = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(b, vec![egui::Event::PointerMoved(p)]);
        frame(b, vec![press(true)]);
        frame(b, vec![press(false)]);
    }

    #[test]
    fn click_picks_a_spot_and_gives_its_factor() {
        let mut b = BiasUi::new(vec![]);
        b.finish(Ok((series(), vec![])));
        let ctx = egui::Context::default();
        click(&mut b, &ctx, (12.0, 25.0));
        assert_eq!(b.spots.len(), 1);
        assert!((b.spots[0].x - 12.0).abs() < 0.2 && (b.spots[0].y - 25.0).abs() < 0.2, "{:?}", b.spots);
        assert!(b.dirty);
        b.compute();
        let r = b.res.as_ref().unwrap();
        let k = r.test.as_ref().unwrap().sweeps[0].k;
        assert!((k - 1.5).abs() < 0.05, "{k}");
        assert!(r.graphs.iter().all(|g| graph::shown(g, &r.books).1.iter().all(|s| !s.pts.is_empty())));
        click(&mut b, &ctx, (30.0, 10.0)); // a second spot
        assert_eq!((b.spots.len(), b.sel), (2, 1));
        click(&mut b, &ctx, (13.0, 25.0)); // inside the first: selected, not added
        assert_eq!((b.spots.len(), b.sel), (2, 0));
    }

    #[test]
    fn folders_without_scans_are_refused() {
        assert!(load(&[PathBuf::from("/nonexistent")], 0.0).is_err());
    }
}
