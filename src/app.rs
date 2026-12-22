//! Main window state: project, files, analysis and the frame loop.

mod advfit_ui;
mod bias_ui;
mod mapfit_ui;
mod dialogs;
mod afm_render;
mod draw;
mod figure_ui;
mod image_ui;
mod fasthash;
mod keys;
mod samples_ui;
mod spectro_ui;
mod view;

use crate::data::{self, Designation, Workbook};
use crate::fit::{self, FitResult, FuncKind, Model};
use crate::graph::{self, DataPlot, FitCurve, Graph, PlotKind, Prim};
use draw::*;
use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Key, Margin, Order, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

// Modern theme: one palette for light and one for dark mode (switched at run time)
static DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn dark() -> bool {
    DARK.load(std::sync::atomic::Ordering::Relaxed)
}
fn c_bg() -> Color32 {
    if dark() { Color32::from_rgb(0x16, 0x18, 0x1D) } else { Color32::from_rgb(0xF4, 0xF5, 0xF8) }
}
fn c_surface() -> Color32 {
    if dark() { Color32::from_rgb(0x20, 0x23, 0x2A) } else { Color32::from_rgb(0xFF, 0xFF, 0xFF) }
}
fn c_sidebar() -> Color32 {
    if dark() { Color32::from_rgb(0x1B, 0x1E, 0x24) } else { Color32::from_rgb(0xFB, 0xFB, 0xFD) }
}
fn c_border() -> Color32 {
    if dark() { Color32::from_rgb(0x34, 0x38, 0x42) } else { Color32::from_rgb(0xE3, 0xE5, 0xEB) }
}
fn c_text() -> Color32 {
    if dark() { Color32::from_rgb(0xE4, 0xE7, 0xEC) } else { Color32::from_rgb(0x1F, 0x23, 0x2B) }
}
fn c_muted() -> Color32 {
    if dark() { Color32::from_rgb(0x9A, 0xA1, 0xAD) } else { Color32::from_rgb(0x6B, 0x72, 0x80) }
}
fn c_accent() -> Color32 {
    if dark() { Color32::from_rgb(0x6B, 0x93, 0xFF) } else { Color32::from_rgb(0x3B, 0x6E, 0xF5) }
}
fn c_accent_soft() -> Color32 {
    if dark() { Color32::from_rgb(0x26, 0x33, 0x52) } else { Color32::from_rgb(0xE8, 0xEF, 0xFE) }
}
fn c_hover() -> Color32 {
    if dark() { Color32::from_rgb(0x2A, 0x2E, 0x37) } else { Color32::from_rgb(0xF0, 0xF2, 0xF6) }
}
fn c_header_bg() -> Color32 {
    if dark() { Color32::from_rgb(0x1D, 0x20, 0x26) } else { Color32::from_rgb(0xF7, 0xF8, 0xFA) }
}
fn c_grid_line() -> Color32 {
    if dark() { Color32::from_rgb(0x2C, 0x30, 0x38) } else { Color32::from_rgb(0xEC, 0xEE, 0xF2) }
}
fn c_error() -> Color32 {
    if dark() { Color32::from_rgb(0xF2, 0x6B, 0x6B) } else { Color32::from_rgb(0xD9, 0x2D, 0x2D) }
}
fn c_row_hover() -> Color32 {
    if dark() { Color32::from_rgb(0x25, 0x29, 0x33) } else { Color32::from_rgb(0xF7, 0xF9, 0xFE) }
}
fn c_chip_x() -> Color32 {
    if dark() { Color32::from_rgb(0x4A, 0x37, 0x1C) } else { Color32::from_rgb(0xFD, 0xEB, 0xD3) }
}
fn c_chip_err() -> Color32 {
    if dark() { Color32::from_rgb(0x4A, 0x24, 0x24) } else { Color32::from_rgb(0xFC, 0xE4, 0xE4) }
}
fn c_chip_other() -> Color32 {
    if dark() { Color32::from_rgb(0x33, 0x37, 0x40) } else { Color32::from_rgb(0xEE, 0xEF, 0xF2) }
}
fn c_hover_stroke() -> Color32 {
    if dark() { Color32::from_rgb(0x3D, 0x53, 0x8A) } else { Color32::from_rgb(0xC9, 0xD7, 0xFC) }
}
fn c_active() -> Color32 {
    if dark() { Color32::from_rgb(0x2F, 0x40, 0x68) } else { Color32::from_rgb(0xD4, 0xE1, 0xFD) }
}
fn c_err_text() -> Color32 {
    if dark() { Color32::from_rgb(0xF2, 0x6B, 0x6B) } else { Color32::from_rgb(0xB0, 0x24, 0x18) }
}

const SCREENSHOT_FRAMES: u64 = 120;

#[derive(Clone, Serialize, Deserialize)]
pub struct Report {
    pub name: String,
    pub title: String,
    pub table: Vec<Vec<String>>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Project {
    pub books: Vec<Workbook>,
    pub graphs: Vec<Graph>,
    pub reports: Vec<Report>,
    #[serde(default)]
    pub images: Vec<image_ui::ImageDoc>,
    /// Samples with their measurements and key numbers (samples.rs).
    #[serde(default)]
    pub samples: Vec<crate::samples::Sample>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Win {
    Book(usize),
    Graph(usize),
    Report(usize),
    Image(usize),
    /// The samples / experiments view.
    Samples,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cell {
    Meta(usize, usize),
    Data(usize, usize),
}

const META_ROWS: [&str; 4] = ["Long Name", "Units", "Comments", "F(x)="];

#[derive(Default)]
struct BookUi {
    sel_cols: BTreeSet<usize>,
    cursor: Option<Cell>,
    edit: Option<(Cell, String)>,
}

#[derive(Clone)]
struct FitSource {
    book: String,
    ycol: String,
    graph: Option<usize>,
}

/// Function choice shared by the single and the batch fit dialog.
#[derive(Clone)]
struct FitSetup {
    kind: FuncKind,
    peaks: usize,
    user_formula: String,
    user_params: String,
    /// Optional X window ("from", "to"); empty means the whole curve.
    xfrom: String,
    xto: String,
}

impl FitSetup {
    fn model(&self) -> Result<Model, String> {
        match self.kind {
            FuncKind::User => Model::user(&self.user_formula, &self.user_params),
            k if k.multi_peak() => Ok(Model::multi(k, self.peaks)),
            k => Ok(Model::builtin(k)),
        }
    }
    fn window(&self, pts: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
        let lo = data::parse_num(&self.xfrom).unwrap_or(f64::NEG_INFINITY);
        let hi = data::parse_num(&self.xto).unwrap_or(f64::INFINITY);
        let (lo, hi) = (lo.min(hi), lo.max(hi));
        pts.into_iter().filter(|p| p.0 >= lo && p.0 <= hi).collect()
    }
}

impl Default for FitSetup {
    fn default() -> Self {
        FitSetup {
            kind: FuncKind::Gauss,
            peaks: 2,
            user_formula: "y = a*exp(-b*x) + c".into(),
            user_params: "a, b, c".into(),
            xfrom: String::new(),
            xto: String::new(),
        }
    }
}

enum Dialog {
    SetValues { book: usize, col: usize, formula: String, from: usize, to: usize, err: String },
    Fit { src: FitSource, setup: FitSetup, err: String },
    BatchFit { setup: FitSetup, ycol: String, books: Vec<bool>, graphs: bool, err: String },
    GraphProps { graph: usize, auto_x: bool, auto_y: bool, auto_z: bool, xr: (String, String), yr: (String, String), zr: (String, String) },
    AddColumns { book: usize, n: usize },
    Message(String, String),
    About,
    /// Raman / PL analysis dialogs (spectro_ui.rs).
    Spectro(spectro_ui::SpectroDialog),
    /// Advanced spectral fitting (advfit_ui.rs).
    AdvFit(Box<advfit_ui::AdvFit>),
    /// Which channels of a multi-channel AFM file to open (image_ui.rs).
    AfmChannels(Box<image_ui::ChannelPick>),
    /// Bias series of current maps (bias_ui.rs).
    Bias(Box<bias_ui::BiasUi>),
    /// The keyboard shortcuts list, where keys are changed (keys.rs).
    Keys(keys::KeysDialog),
    /// Figure for Publication of a graph (figure_ui.rs).
    Figure(usize),
}

enum Action {
    Plot(PlotKind),
    SetDesignation(Designation),
    SetValues,
    AddColumns,
    DeleteColumns,
    Stats,
    LinearFit(FuncKind),
    OpenFit,
    OpenBatchFit,
    /// Overlay or contour of the first Y column of every workbook.
    SpectraPlot(PlotKind),
}

enum Shot {
    App(PathBuf),
    Graph(PathBuf, usize),
}

pub struct App {
    project: Project,
    path: Option<PathBuf>,
    tabs: Vec<Win>,
    active: Option<Win>,
    books_ui: HashMap<usize, BookUi>,
    images_ui: HashMap<usize, image_ui::ImageUi>,
    graph_rects: HashMap<usize, Rect>,
    dialog: Option<Dialog>,
    actions: Vec<Action>,
    status: String,
    frame: u64,
    screenshot: Option<PathBuf>,
    shot_wanted: Option<(Shot, u8)>,
    shot_buf: Arc<Mutex<Option<Arc<ColorImage>>>>,
    shot_pending: Option<Shot>,
    counter: HashMap<&'static str, usize>,
    title: String,
    /// Remembered between fits so a series of spectra is fitted the same way.
    last_setup: FitSetup,
    /// Advanced fit running on a background thread.
    job: Option<advfit_ui::Job>,
    /// The key for every command (keys.rs), or the user's own where changed.
    binds: keys::Bindings,
    /// Undo history: earlier states, newest last; redo holds what was undone.
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    /// The last recorded state and its fingerprint, to notice when the project changed.
    base: Snap,
    base_hash: u64,
    /// Something happened that may have changed the project; record it once input settles.
    history_dirty: bool,
    /// The project panel on the left was clicked last, so Delete removes its selected item.
    sidebar_focus: bool,
    /// State of the Samples view.
    samples_ui: samples_ui::SamplesUi,
}

/// One undo step: the whole project plus which tabs were open.
#[derive(Clone, Default)]
struct Snap {
    project: Project,
    tabs: Vec<Win>,
    active: Option<Win>,
    /// Size of the project as saved (bytes), to keep the history's memory in bounds.
    bytes: usize,
}

/// Most undo steps kept, and the most saved-project bytes they may add up to (estimated limits).
const UNDO_STEPS: usize = 50;
const UNDO_BYTES: usize = 400_000_000;

/// Fingerprint and size of a project. Numbers are hashed as raw bits (fasthash.rs), so this
/// stays fast with large AFM images; it runs after every click or key press for undo.
fn project_hash(p: &Project) -> (u64, usize) {
    fasthash::fingerprint(p)
}

/// Where a document ends up after document `gone` (same kind) is deleted; None for the deleted one.
fn shift_after_delete(x: Win, gone: Win) -> Option<Win> {
    let f = |i: usize, g: usize| if i == g { None } else if i > g { Some(i - 1) } else { Some(i) };
    match (x, gone) {
        (Win::Book(i), Win::Book(g)) => f(i, g).map(Win::Book),
        (Win::Graph(i), Win::Graph(g)) => f(i, g).map(Win::Graph),
        (Win::Report(i), Win::Report(g)) => f(i, g).map(Win::Report),
        (Win::Image(i), Win::Image(g)) => f(i, g).map(Win::Image),
        _ => Some(x),
    }
}

fn rekey<T>(m: &mut HashMap<usize, T>, g: usize) {
    let old = std::mem::take(m);
    for (k, v) in old {
        if k < g {
            m.insert(k, v);
        } else if k > g {
            m.insert(k - 1, v);
        }
    }
}

/// Where the light/dark choice is remembered between runs: ~/Library/Application Support/Vantera
/// on macOS, %APPDATA%\Vantera on Windows, $XDG_CONFIG_HOME/vantera (or ~/.config/vantera) elsewhere.
fn theme_file() -> Option<PathBuf> {
    if cfg!(windows) {
        return Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Vantera").join("theme"));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return Some(home?.join("Library").join("Application Support").join("Vantera").join("theme"));
    }
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| home.map(|h| h.join(".config")))?;
    Some(base.join("vantera").join("theme"))
}

fn saved_dark() -> bool {
    theme_file().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|t| t.trim() == "dark")
}

/// Switch between the light and the dark look; `remember` writes the choice for the next start.
fn set_dark(ctx: &egui::Context, on: bool, remember: bool) {
    DARK.store(on, std::sync::atomic::Ordering::Relaxed);
    if remember {
        if let Some(f) = theme_file() {
            let _ = f.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(f, if on { "dark" } else { "light" });
        }
    }
    style(ctx);
}

fn style(ctx: &egui::Context) {
    ctx.set_theme(if dark() { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.global_style_mut(|s| {
        s.visuals = if dark() { egui::Visuals::dark() } else { egui::Visuals::light() };
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.menu_margin = Margin::same(8);
        let v = &mut s.visuals;
        v.panel_fill = c_bg();
        v.window_fill = c_surface();
        v.extreme_bg_color = c_surface();
        v.faint_bg_color = c_header_bg();
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        v.window_stroke = Stroke::new(1.0, c_border());
        v.window_shadow.color = Color32::from_black_alpha(if dark() { 90 } else { 28 });
        v.popup_shadow.color = Color32::from_black_alpha(22);
        v.selection.bg_fill = c_accent_soft();
        v.selection.stroke = Stroke::new(1.0, c_accent());
        v.hyperlink_color = c_accent();
        v.override_text_color = Some(c_text());
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(8);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c_border());
        v.widgets.inactive.weak_bg_fill = c_hover();
        v.widgets.inactive.bg_fill = c_hover();
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.weak_bg_fill = c_accent_soft();
        v.widgets.hovered.bg_fill = c_accent_soft();
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, c_hover_stroke());
        v.widgets.active.weak_bg_fill = c_active();
        v.widgets.active.bg_fill = c_active();
        v.widgets.open.weak_bg_fill = c_accent_soft();
    });
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>, open: Vec<PathBuf>, auto: Vec<String>) -> Self {
        let dark_wanted = if auto.iter().any(|a| a == "--dark") {
            true
        } else if auto.iter().any(|a| a == "--light") {
            false
        } else {
            saved_dark()
        };
        set_dark(&cc.egui_ctx, dark_wanted, false);
        let mut app = App {
            project: Project::default(),
            path: None,
            tabs: vec![],
            active: None,
            books_ui: HashMap::new(),
            images_ui: HashMap::new(),
            graph_rects: HashMap::new(),
            dialog: None,
            actions: vec![],
            status: "Ready".into(),
            frame: 0,
            screenshot,
            shot_wanted: None,
            shot_buf: Arc::new(Mutex::new(None)),
            shot_pending: None,
            counter: HashMap::new(),
            title: String::new(),
            last_setup: FitSetup::default(),
            job: None,
            binds: keys::Bindings::load(),
            undo: vec![],
            redo: vec![],
            base: Snap::default(),
            base_hash: 0,
            history_dirty: false,
            sidebar_focus: false,
            samples_ui: Default::default(),
        };
        app.new_project();
        let advfit = auto.iter().find(|a| a.starts_with("--advfit")).cloned();
        let mapfit = auto.iter().find(|a| a.starts_with("--mapfit")).cloned();
        let xps = auto.iter().find(|a| a.starts_with("--xps")).cloned();
        let rsf = auto.iter().find_map(|a| a.strip_prefix("rsf:")).map(std::path::PathBuf::from);
        let spots: Vec<&str> = auto.iter().filter_map(|a| a.strip_prefix("bias-spot:")).collect();
        if auto.iter().any(|a| a == "--bias") {
            app.auto_bias(open, &spots);
        } else if let Some(a) = mapfit {
            app.auto_advfit(a == "--mapfit-run", open.into_iter().next(), None);
        } else if auto.iter().any(|a| a == "--map-dialog") {
            app.open_la_maps(open);
        } else if auto.iter().any(|a| a == "--map") {
            if let Err(e) = app.run_la_maps(&open, &spectro_ui::LaOpts::default()) {
                app.message("LA(M) maps", e);
            }
        } else {
            for p in open {
                app.open_path(p);
            }
        }
        if let Some(a) = advfit {
            app.auto_advfit(a == "--advfit-run", None, None);
        }
        if let Some(a) = xps {
            app.auto_advfit(a == "--xps-run", None, Some(rsf));
        }
        for a in &auto {
            match a.strip_prefix("show:") {
                // open a document by name (graph, workbook or result table)
                Some("Samples") => app.open_samples(None),
                Some(name) => {
                    if let Some((w, _)) = app.doc_list().into_iter().find(|(_, n)| n == name) {
                        app.activate(w);
                    }
                }
                None if a == "--figure" => {
                    // open the Figure dialog on the active graph, or the first one
                    if app.active_graph().is_none() && !app.project.graphs.is_empty() {
                        app.activate(Win::Graph(0));
                    }
                    app.open_figure();
                }
                None if a.starts_with("xunit:") => app.auto_xunit(&a["xunit:".len()..]),
                None if a.starts_with("view3d:") => app.image_auto(a),
                None if a.starts_with("export-afm:") => app.image_export_auto(&a["export-afm:".len()..]),
                None if matches!(a.as_str(), "--afm-auto" | "--optical-auto" | "--3d" | "--faceted" | "--overlay" | "--correlate") => app.image_auto(a),
                None => app.auto_run(a),
            }
        }
        app
    }

    fn next_name(&mut self, base: &'static str) -> String {
        let used: Vec<String> = match base {
            "Book" => self.project.books.iter().map(|b| b.name.clone()).collect(),
            "Graph" => self.project.graphs.iter().map(|g| g.name.clone()).collect(),
            "Image" => self.project.images.iter().map(|d| d.name.clone()).collect(),
            _ => self.project.reports.iter().map(|r| r.name.clone()).collect(),
        };
        let c = self.counter.entry(base).or_insert(0);
        loop {
            *c += 1;
            let n = format!("{base}{c}");
            if !used.contains(&n) {
                return n;
            }
        }
    }

    fn new_project(&mut self) {
        self.project = Project::default();
        self.counter.clear();
        self.books_ui.clear();
        self.images_ui.clear();
        self.tabs.clear();
        self.path = None;
        let name = self.next_name("Book");
        self.project.books.push(Workbook::new(&name));
        self.activate(Win::Book(0));
        self.reset_history();
    }

    // ---------- undo / redo ----------

    fn snap(&self, bytes: usize) -> Snap {
        Snap { project: self.project.clone(), tabs: self.tabs.clone(), active: self.active, bytes }
    }

    /// Start a fresh history from the current project (new or opened project).
    fn reset_history(&mut self) {
        let (h, bytes) = project_hash(&self.project);
        self.undo.clear();
        self.redo.clear();
        self.base = self.snap(bytes);
        self.base_hash = h;
        self.history_dirty = false;
    }

    /// If the project changed since the last recorded state, make that state an undo step.
    fn commit_history(&mut self) {
        self.history_dirty = false;
        let (h, bytes) = project_hash(&self.project);
        if h == self.base_hash {
            self.base.tabs = self.tabs.clone();
            self.base.active = self.active;
            return;
        }
        let now = self.snap(bytes);
        let prev = std::mem::replace(&mut self.base, now);
        self.base_hash = h;
        self.undo.push(prev);
        self.redo.clear();
        while self.undo.len() > UNDO_STEPS
            || (self.undo.len() > 1 && self.undo.iter().map(|s| s.bytes).sum::<usize>() > UNDO_BYTES)
        {
            self.undo.remove(0);
        }
    }

    fn restore(&mut self, s: Snap) {
        let (h, _) = project_hash(&s.project);
        self.project = s.project.clone();
        let docs: Vec<Win> = self.doc_list().into_iter().map(|(w, _)| w).collect();
        self.tabs = s.tabs.iter().copied().filter(|w| docs.contains(w)).collect();
        self.active = s.active.filter(|w| docs.contains(w)).or_else(|| self.tabs.first().copied());
        if let Some(a) = self.active
            && !self.tabs.contains(&a)
        {
            self.tabs.push(a);
        }
        self.base = s;
        self.base_hash = h;
        self.books_ui.clear();
        self.images_ui.clear();
        self.graph_rects.clear();
        self.close_index_dialogs();
    }

    fn undo(&mut self) {
        if self.history_dirty {
            self.commit_history();
        }
        let Some(s) = self.undo.pop() else {
            self.status = "Nothing to undo".into();
            return;
        };
        let cur = self.snap(self.base.bytes);
        self.redo.push(cur);
        self.restore(s);
        self.status = format!("Undone · {} more step(s) can be undone", self.undo.len());
    }

    fn redo(&mut self) {
        let Some(s) = self.redo.pop() else {
            self.status = "Nothing to redo".into();
            return;
        };
        let cur = self.snap(self.base.bytes);
        self.undo.push(cur);
        self.restore(s);
        self.status = "Redone".into();
    }

    /// Dialogs that point at a workbook, graph or image by position can't stay open when those move.
    fn close_index_dialogs(&mut self) {
        if !matches!(self.dialog, None | Some(Dialog::Message(..)) | Some(Dialog::About) | Some(Dialog::Keys(_)) | Some(Dialog::Bias(_))) {
            self.dialog = None;
        }
    }

    /// Remove a workbook, graph, result table or image from the project (Ctrl+Z brings it back).
    fn delete_doc(&mut self, w: Win) {
        let Some(name) = self.doc_list().into_iter().find(|(d, _)| *d == w).map(|(_, n)| n) else { return };
        if self.history_dirty {
            self.commit_history();
        }
        match w {
            Win::Book(i) => {
                self.project.books.remove(i);
                rekey(&mut self.books_ui, i);
            }
            Win::Graph(i) => {
                self.project.graphs.remove(i);
                rekey(&mut self.graph_rects, i);
            }
            Win::Report(i) => {
                self.project.reports.remove(i);
            }
            Win::Image(i) => {
                self.project.images.remove(i);
                rekey(&mut self.images_ui, i);
            }
            Win::Samples => return,
        }
        let pos = self.tabs.iter().position(|t| *t == w);
        self.tabs = self.tabs.iter().filter_map(|&t| shift_after_delete(t, w)).collect();
        self.active = match self.active {
            Some(a) if a == w => pos.and_then(|p| self.tabs.get(p.min(self.tabs.len().saturating_sub(1)))).copied(),
            a => a.and_then(|a| shift_after_delete(a, w)),
        };
        self.close_index_dialogs();
        let undo = self.binds.get(keys::Cmd::Undo).map(|k| format!(" — {} brings it back", keys::format_bind(k))).unwrap_or_default();
        self.status = format!("Deleted {name}{undo}");
        self.commit_history();
    }

    /// Run one keyboard / menu command.
    fn run_cmd(&mut self, ctx: &egui::Context, c: keys::Cmd) {
        use keys::Cmd::*;
        match c {
            Undo => self.undo(),
            Redo => self.redo(),
            Delete => {
                if let Some(w) = self.active {
                    self.delete_doc(w);
                }
            }
            NewWorkbook => self.new_book(),
            NewProject => self.new_project(),
            Open => self.open_dialog(),
            Save => self.save(false),
            SaveAs => self.save(true),
            Import => self.import_dialog(),
            SetValues => self.actions.push(Action::SetValues),
            NonlinearFit => self.actions.push(Action::OpenFit),
            CloseTab => {
                if let Some(w) = self.active {
                    self.close_tab(w);
                }
            }
            NextTab | PrevTab => {
                if let Some(i) = self.active.and_then(|a| self.tabs.iter().position(|t| *t == a)) {
                    let n = self.tabs.len();
                    let j = if c == NextTab { (i + 1) % n } else { (i + n - 1) % n };
                    self.active = Some(self.tabs[j]);
                }
            }
            Rescale => {
                if let Some(g) = self.active_graph() {
                    self.project.graphs[g].x_range = None;
                    self.project.graphs[g].y_range = None;
                }
            }
            ExportPng => self.export_graph(false),
            Fullscreen => {
                let on = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!on));
            }
            Shortcuts => self.dialog = Some(Dialog::Keys(keys::KeysDialog::default())),
            ToggleTheme => set_dark(ctx, !dark(), true),
            OpenAfm => self.open_afm_dialog(),
            GraphProps => self.open_graph_props(),
            Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
        self.history_dirty = true;
    }

    /// Menu text for a command's key ("" when it has none).
    fn key_text(&self, ctx: &egui::Context, c: keys::Cmd) -> String {
        self.binds.text(ctx, c)
    }

    fn new_book(&mut self) {
        let n = self.next_name("Book");
        self.add_book(Workbook::new(&n));
    }

    fn add_book(&mut self, wb: Workbook) -> usize {
        self.project.books.push(wb);
        let i = self.project.books.len() - 1;
        self.activate(Win::Book(i));
        i
    }

    fn activate(&mut self, w: Win) {
        if !self.tabs.contains(&w) {
            self.tabs.push(w);
        }
        self.active = Some(w);
    }

    fn close_tab(&mut self, w: Win) {
        if let Some(i) = self.tabs.iter().position(|t| *t == w) {
            self.tabs.remove(i);
            if self.active == Some(w) {
                self.active = self.tabs.get(i.min(self.tabs.len().saturating_sub(1))).copied();
            }
        }
    }

    fn report(&mut self, base: &'static str, title: String, table: Vec<Vec<String>>) {
        let name = self.next_name(base);
        self.project.reports.push(Report { name, title, table });
        let i = self.project.reports.len() - 1;
        self.activate(Win::Report(i));
    }

    fn message(&mut self, title: &str, text: impl Into<String>) {
        self.dialog = Some(Dialog::Message(title.into(), text.into()));
    }

    fn name_of(&self, w: Win) -> String {
        match w {
            Win::Book(i) => self.project.books[i].name.clone(),
            Win::Graph(i) => self.project.graphs[i].name.clone(),
            Win::Report(i) => self.project.reports[i].name.clone(),
            Win::Image(i) => self.project.images[i].name.clone(),
            Win::Samples => "Samples".into(),
        }
    }

    fn doc_list(&self) -> Vec<(Win, String)> {
        let p = &self.project;
        p.books
            .iter()
            .enumerate()
            .map(|(i, b)| (Win::Book(i), b.name.clone()))
            .chain(p.graphs.iter().enumerate().map(|(i, g)| (Win::Graph(i), g.name.clone())))
            .chain(p.reports.iter().enumerate().map(|(i, r)| (Win::Report(i), r.name.clone())))
            .chain(p.images.iter().enumerate().map(|(i, d)| (Win::Image(i), d.name.clone())))
            .collect()
    }

    // ---------- files ----------

    fn open_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Projects and data", &["oljson", "csv", "txt", "dat", "tsv", "opju", "opj", "vms", "jdx", "dx", "jcamp", "spc", "wdf", "spe", "xy", "spm", "gsf", "gwy", "ibw", "h5", "jpk", "jpk-qi-image", "sxm", "png", "jpg", "jpeg", "tif", "tiff", "bmp"])
            .add_filter("All files", &["*"])
            .pick_file()
        {
            self.open_path(p);
        }
    }

    fn import_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Spectra and tables", &[&["csv", "txt", "dat", "tsv", "asc", "prn", "vms"], data::SPECTRUM_EXTS].concat())
            .add_filter("Raman / PL (JCAMP-DX, SPC, WiRE, LightField)", &["jdx", "dx", "jcamp", "spc", "wdf", "spe"])
            .add_filter("XPS (VAMAS, SPECS .xy, Scienta .txt)", &["vms", "xy", "txt"])
            .add_filter("All files", &["*"])
            .pick_file()
        {
            self.import_path(p);
        }
    }

    fn open_path(&mut self, p: PathBuf) {
        // a folder (dropped or given on the command line) is a folder of spectra
        if p.is_dir() {
            return self.import_folder_path(p);
        }
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if ext == "oljson" {
            match std::fs::read_to_string(&p)
                .map_err(|e| e.to_string())
                .and_then(|s| serde_json::from_str::<Project>(&s).map_err(|e| e.to_string()))
                .and_then(|pr| pr.images.iter().try_for_each(|i| i.check()).map(|_| pr))
            {
                Ok(pr) => {
                    self.project = pr;
                    self.books_ui.clear();
                    self.images_ui.clear();
                    self.counter.clear();
                    // reopen every document; show the first graph if there is one
                    self.tabs = self.doc_list().into_iter().map(|(w, _)| w).collect();
                    self.active = self
                        .tabs
                        .iter()
                        .copied()
                        .find(|w| matches!(w, Win::Graph(_)))
                        .or_else(|| self.tabs.first().copied());
                    self.status = format!("Opened {}", p.display());
                    self.path = Some(p);
                    self.reset_history();
                }
                Err(e) => self.message("Open Project", format!("Couldn't open the project:\n{e}")),
            }
        } else if crate::engine::afm_files::is_scan_ext(&ext)
            || (matches!(ext.as_str(), "tif" | "tiff")
                && std::fs::read(&p).is_ok_and(|b| crate::engine::afm_files::is_jpk_tiff(&b) || crate::engine::afm_files::is_height_tiff(&b)))
        {
            self.open_afm_path(&p);
        } else if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "tif" | "tiff" | "bmp") {
            self.open_optical_path(&p);
        } else if ext == "opju" || ext == "opj" {
            self.message(
                "Open",
                "Origin project files (.opju/.opj) use a closed format and can't be opened here.\n\
                 Export the worksheets from Origin as CSV/ASCII and import them instead.",
            );
        } else {
            self.import_path(p);
        }
    }

    /// Adds imported workbooks; an untouched empty Book1 is replaced.
    fn add_imported_books(&mut self, books: Vec<Workbook>) {
        if self.project.books.len() == 1
            && self.project.graphs.is_empty()
            && self.project.reports.is_empty()
            && self.project.books[0].data_rows() == 0
        {
            self.project.books.clear();
            self.books_ui.clear();
            self.tabs.clear();
        }
        for mut wb in books {
            if self.project.books.iter().any(|b| b.name == wb.name) {
                wb.name = self.next_name("Book");
            }
            self.add_book(wb);
        }
    }

    fn import_path(&mut self, p: PathBuf) {
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => return self.message("Import", format!("Couldn't read the file:\n{e}")),
        };
        // UTF-8, otherwise Latin-1 (common for instrument exports)
        let text = String::from_utf8(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect());
        let mut name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Book").to_string();
        if self.project.books.iter().any(|b| b.name == name) {
            name = self.next_name("Book");
        }
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Spectrum").to_string();
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        // instrument formats: JCAMP-DX, SPC, WDF, SPE, SPECS .xy, Scienta .txt
        if let Some(res) = data::import_spectrum_file(&stem, &ext, &bytes) {
            return match res {
                Ok(books) => {
                    let n = books.len();
                    self.add_imported_books(books);
                    self.status = format!("Imported {} ({n} workbook{})", p.display(), if n == 1 { "" } else { "s" });
                }
                Err(e) => self.message("Import", format!("Couldn't read {}:\n{e}", p.display())),
            };
        }
        if crate::engine::vamas::is_vamas(&text) {
            return match data::import_vamas(&stem, &text) {
                Ok(books) => {
                    let n = books.len();
                    self.add_imported_books(books);
                    self.status = format!("Imported {} ({n} VAMAS blocks, one workbook each)", p.display());
                }
                Err(e) => self.message("Import", format!("Couldn't read the VAMAS file:\n{e}")),
            };
        }
        match data::import_ascii(&name, &text) {
            Ok(wb) => {
                let (rows, cols) = (wb.data_rows(), wb.columns.len());
                // an untouched empty Book1 is replaced by the first import
                if self.project.books.len() == 1
                    && self.project.graphs.is_empty()
                    && self.project.reports.is_empty()
                    && self.project.books[0].data_rows() == 0
                {
                    self.project.books.clear();
                    self.books_ui.clear();
                    self.tabs.clear();
                }
                self.add_book(wb);
                self.status = format!("Imported {} ({rows} rows, {cols} columns)", p.display());
            }
            Err(e) => self.message("Import", e),
        }
    }

    fn save(&mut self, as_new: bool) {
        let path = match (&self.path, as_new) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new()
                .add_filter("Vantera project", &["oljson"])
                .set_file_name("Untitled.oljson")
                .save_file(),
        };
        let Some(mut path) = path else { return };
        if path.extension().is_none() {
            path.set_extension("oljson");
        }
        match serde_json::to_string_pretty(&self.project)
            .map_err(|e| e.to_string())
            .and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string()))
        {
            Ok(()) => {
                self.status = format!("Saved {}", path.display());
                self.path = Some(path);
            }
            Err(e) => self.message("Save Project", format!("Couldn't save:\n{e}")),
        }
    }

    fn export_csv(&mut self) {
        let Some(Win::Book(b)) = self.active else {
            return self.message("Export", "Open a workbook first.");
        };
        let wb = &self.project.books[b];
        let dlg = rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name(format!("{}.csv", wb.name));
        if let Some(p) = dlg.save_file() {
            match std::fs::write(&p, data::export_csv(wb)) {
                Ok(()) => self.status = format!("Exported {}", p.display()),
                Err(e) => self.message("Export", e.to_string()),
            }
        }
    }

    fn active_graph(&self) -> Option<usize> {
        match self.active {
            Some(Win::Graph(g)) => Some(g),
            _ => None,
        }
    }

    fn export_graph(&mut self, svg: bool) {
        let Some(g) = self.active_graph() else {
            return self.message("Export Graph", "Open a graph first.");
        };
        let name = self.project.graphs[g].name.clone();
        let ext = if svg { "svg" } else { "png" };
        let dlg = rfd::FileDialog::new().add_filter(ext.to_uppercase(), &[ext]).set_file_name(format!("{name}.{ext}"));
        let Some(mut p) = dlg.save_file() else { return };
        if p.extension().is_none() {
            p.set_extension(ext);
        }
        if svg {
            let aspect = graph::page_aspect(&self.project.graphs[g]);
            let page = Rect::from_min_size(Pos2::ZERO, vec2(800.0 * aspect.max(4.0 / 3.0) / (4.0 / 3.0), 800.0 * aspect.max(4.0 / 3.0) / (4.0 / 3.0) / aspect));
            let (shown, series) = graph::shown(&self.project.graphs[g], &self.project.books);
            let (prims, _) = graph::render(shown.as_ref().unwrap_or(&self.project.graphs[g]), &series, page);
            match std::fs::write(&p, graph::to_svg(&prims, page)) {
                Ok(()) => self.status = format!("Exported {}", p.display()),
                Err(e) => self.message("Export Graph", e.to_string()),
            }
        } else {
            self.activate(Win::Graph(g));
            self.shot_wanted = Some((Shot::Graph(p, g), 2));
        }
    }

    /// `--xunit ev|nm|cm-1|mev|wn[+j]`: show every spectral graph in that X unit.
    fn auto_xunit(&mut self, arg: &str) {
        use crate::xunit::SpecUnit;
        let (name, jac) = arg.strip_suffix("+j").map_or((arg, false), |n| (n, true));
        let show = match name.to_lowercase().as_str() {
            "ev" => SpecUnit::Ev,
            "nm" => SpecUnit::Nm,
            "cm-1" | "shift" => SpecUnit::RamanShift,
            "mev" => SpecUnit::RamanShiftMeV,
            "wn" => SpecUnit::Wavenumber,
            _ => return self.message("X unit", format!("Unknown unit {name:?}: ev, nm, cm-1, mev or wn.")),
        };
        for g in self.project.graphs.iter_mut() {
            if let Some(c) = g.x_conv.as_mut() {
                if c.possible(show) {
                    c.show = show;
                    c.jacobian = jac;
                }
            }
        }
    }

    fn open_graph_props(&mut self) {
        if let Some(g) = self.active_graph() {
            let gr = &self.project.graphs[g];
            let (mut xr, yr) = (gr.x_range.unwrap_or((0.0, 10.0)), gr.y_range.unwrap_or((0.0, 10.0)));
            if let Some(c) = gr.x_conv.filter(|c| c.show != c.native && c.possible(c.show)) {
                let (a, b) = (c.fwd(xr.0), c.fwd(xr.1));
                xr = if a <= b { (a, b) } else { (b, a) };
            }
            let zr = gr.z_range.map(|(a, b)| (sig(a), sig(b))).unwrap_or_default();
            self.dialog = Some(Dialog::GraphProps {
                graph: g,
                auto_x: gr.x_range.is_none(),
                auto_y: gr.y_range.is_none(),
                auto_z: gr.z_range.is_none(),
                xr: (sig(xr.0), sig(xr.1)),
                yr: (sig(yr.0), sig(yr.1)),
                zr,
            });
        } else {
            self.message("Graph", "Open a graph first.");
        }
    }

    // ---------- analysis ----------

    fn selected_or_y(&self, b: usize) -> Vec<usize> {
        let wb = &self.project.books[b];
        let sel = self.books_ui.get(&b).map(|u| u.sel_cols.clone()).unwrap_or_default();
        let ys: Vec<usize> = sel.iter().copied().filter(|&c| wb.columns[c].designation == Designation::Y).collect();
        if !ys.is_empty() {
            return ys;
        }
        if !sel.is_empty() {
            return sel.into_iter().filter(|&c| wb.columns[c].designation != Designation::X).collect();
        }
        (0..wb.columns.len()).filter(|&c| wb.columns[c].designation == Designation::Y).collect()
    }

    fn plot(&mut self, kind: PlotKind) {
        let Some(Win::Book(b)) = self.active else {
            return self.message("Plot", "Open a workbook and select Y columns first.");
        };
        let cols = self.selected_or_y(b);
        let wb = &self.project.books[b];
        let cols: Vec<usize> = cols.into_iter().filter(|&c| !wb.xy(c).is_empty()).collect();
        if cols.is_empty() {
            return self.message("Plot", "There is no data to plot yet. Type or import numbers into a Y column first.");
        }
        if kind == PlotKind::Contour && cols.len() < 2 {
            return self.message(
                "Contour",
                "A contour plot needs at least two Y columns (each column becomes one row of the map).\n\
                 For a folder of spectra use Plot ▸ Contour of All Spectra.",
            );
        }
        let name = self.next_name("Graph");
        let wb = &self.project.books[b];
        let mut g = Graph::new(&name);
        g.x_title = wb.x_for(cols[0]).map(|x| wb.columns[x].title()).unwrap_or_else(|| "Row Number".into());
        g.y_title = wb.columns[cols[0]].title();
        if kind == PlotKind::Contour {
            g.z_title = g.y_title.clone();
            g.y_title = "Column".into();
            g.legend = false;
        }
        for (i, &c) in cols.iter().enumerate() {
            g.plots.push(DataPlot { book: wb.name.clone(), ycol: wb.columns[c].short.clone(), kind, color: i, label: None, style: None, panel: 0 });
        }
        self.project.graphs.push(g);
        let gi = self.project.graphs.len() - 1;
        self.activate(Win::Graph(gi));
        self.status = format!("{} plot of {} column(s) created", kind.name(), cols.len());
    }

    fn fit_source(&self) -> Option<FitSource> {
        match self.active? {
            Win::Graph(g) => {
                let p = self.project.graphs[g].plots.first()?;
                Some(FitSource { book: p.book.clone(), ycol: p.ycol.clone(), graph: Some(g) })
            }
            Win::Book(b) => {
                let c = *self.selected_or_y(b).first()?;
                let wb = &self.project.books[b];
                Some(FitSource { book: wb.name.clone(), ycol: wb.columns[c].short.clone(), graph: None })
            }
            Win::Report(_) | Win::Image(_) | Win::Samples => None,
        }
    }

    fn source_points(&self, s: &FitSource) -> Vec<(f64, f64)> {
        self.project
            .books
            .iter()
            .find(|b| b.name == s.book)
            .and_then(|b| b.find(&s.ycol).map(|c| b.xy(c)))
            .unwrap_or_default()
    }

    fn finish_fit(&mut self, src: FitSource, r: FitResult, linear: bool) {
        let label = format!("{} fit of {}", r.func_name, src.ycol);
        // the source graph, or a new scatter graph of the data
        let g = match src.graph {
            Some(g) => g,
            None => {
                let name = self.next_name("Graph");
                let mut g = Graph::new(&name);
                if let Some(b) = self.project.books.iter().find(|b| b.name == src.book) {
                    if let Some(c) = b.find(&src.ycol) {
                        g.x_title = b.x_for(c).map(|x| b.columns[x].title()).unwrap_or_else(|| "Row Number".into());
                        g.y_title = b.columns[c].title();
                    }
                }
                g.plots.push(DataPlot {
                    book: src.book.clone(),
                    ycol: src.ycol.clone(),
                    kind: PlotKind::Scatter,
                    color: 0,
                    label: None,
                    style: None,
                    panel: 0,
                });
                self.project.graphs.push(g);
                self.project.graphs.len() - 1
            }
        };
        let gr = &mut self.project.graphs[g];
        gr.fits.push(FitCurve::simple(label, r.curve.clone()));
        // the fitted parameters are pasted onto the graph
        let mut note = vec![format!("Model: {}", r.func_name), r.formula.clone()];
        for i in 0..r.values.len() {
            note.push(format!("{} = {} ± {}", r.names[i], sig(r.values[i]), sig(r.errors[i])));
        }
        note.push(format!("Reduced Chi-Sqr = {}", sig(r.reduced_chisq)));
        note.push(format!("Adj. R-Square = {}", sig(r.adj_r2)));
        gr.note = note;
        let mut t = vec![vec!["Parameter".into(), "Value".into(), "Standard Error".into()]];
        for i in 0..r.values.len() {
            t.push(vec![r.names[i].clone(), sig(r.values[i]), sig(r.errors[i])]);
        }
        for (n, v) in &r.derived {
            t.push(vec![n.clone(), sig(*v), String::new()]);
        }
        t.push(vec![String::new(); 3]);
        let rows = [
            ("Equation", r.formula.clone()),
            ("Number of Points", r.n.to_string()),
            ("Degrees of Freedom", r.n.saturating_sub(r.values.len()).to_string()),
            ("Reduced Chi-Sqr", sig(r.reduced_chisq)),
            ("Residual Sum of Squares", sig(r.ssr)),
            ("R-Square (COD)", sig(r.r2)),
            ("Adj. R-Square", sig(r.adj_r2)),
            ("Iterations", r.iterations.to_string()),
            ("Fit Status", r.status.clone()),
        ];
        for (k, v) in rows {
            t.push(vec![k.into(), v, String::new()]);
        }
        let base = if linear { "FitLinear" } else { "FitNL" };
        self.report(base, format!("{} fit on {} · {}", r.func_name, src.book, src.ycol), t);
        // keep the graph tab next to the report so both are one click away
        if !self.tabs.contains(&Win::Graph(g)) {
            let at = self.tabs.len().saturating_sub(1);
            self.tabs.insert(at, Win::Graph(g));
        }
        self.status = r.status;
    }

    // ---------- folders of spectra ----------

    fn import_folder(&mut self) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.import_folder_path(dir);
        }
    }

    /// Imports every text data file of a folder (natural name order) as one workbook each,
    /// then draws an overlay and a contour map of all of them.
    fn import_folder_path(&mut self, dir: PathBuf) {
        let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
            Ok(rd) => rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file() && is_data_file(p)).collect(),
            Err(e) => return self.message("Import Folder", format!("Couldn't read the folder:\n{e}")),
        };
        files.sort_by(|a, b| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
        if files.is_empty() {
            return self.message("Import Folder", "No .csv, .txt, .dat, .tsv, .asc, .prn or .xy files in this folder.");
        }
        if self.project.books.len() == 1
            && self.project.graphs.is_empty()
            && self.project.reports.is_empty()
            && self.project.books[0].data_rows() == 0
        {
            self.project.books.clear();
            self.books_ui.clear();
            self.tabs.clear();
            self.active = None;
        }
        let mut added = vec![];
        let mut skipped = vec![];
        for p in &files {
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Book").to_string();
            let name = if self.project.books.iter().any(|b| b.name == stem) { format!("{stem} ({})", added.len() + 1) } else { stem };
            match read_text(p).and_then(|t| data::import_ascii(&name, &t)) {
                Ok(wb) if wb.columns.len() >= 2 && wb.data_rows() > 0 => {
                    self.project.books.push(wb);
                    added.push(self.project.books.len() - 1);
                }
                _ => skipped.push(p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()),
            }
        }
        if added.is_empty() {
            return self.message("Import Folder", "None of the files could be read as columns of numbers.");
        }
        self.activate(Win::Book(added[0]));
        self.spectra_graph(PlotKind::Line, &added);
        if added.len() >= 2 {
            self.spectra_graph(PlotKind::Contour, &added);
        }
        let dirname = dir.file_name().map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
        self.status = format!("Imported {} spectra from {dirname}", added.len());
        if !skipped.is_empty() {
            self.message("Import Folder", format!("Imported {} files. Skipped (no numeric columns):\n{}", added.len(), skipped.join("\n")));
        }
    }

    /// The first Y column with data in a workbook (the spectrum's intensity).
    fn first_y(&self, b: usize) -> Option<usize> {
        let wb = &self.project.books[b];
        (0..wb.columns.len()).find(|&c| wb.columns[c].designation == Designation::Y && !wb.xy(c).is_empty())
    }

    /// One graph of many workbooks: an overlay of lines or a contour map (one row per spectrum).
    fn spectra_graph(&mut self, kind: PlotKind, books: &[usize]) {
        let rows: Vec<(usize, usize)> = books.iter().filter_map(|&b| self.first_y(b).map(|c| (b, c))).collect();
        if rows.is_empty() || (kind == PlotKind::Contour && rows.len() < 2) {
            return self.message("Plot", "Import at least two spectra first (File ▸ Import Folder…).");
        }
        let name = self.next_name("Graph");
        let mut g = Graph::new(&name);
        let (b0, c0) = rows[0];
        let wb = &self.project.books[b0];
        g.x_title = wb.x_for(c0).map(|x| wb.columns[x].title()).unwrap_or_else(|| "Row Number".into());
        g.y_title = wb.columns[c0].title();
        if kind == PlotKind::Contour {
            g.z_title = g.y_title.clone();
            g.y_title = "Spectrum".into();
            g.legend = false;
        }
        for (i, &(b, c)) in rows.iter().enumerate() {
            let wb = &self.project.books[b];
            g.plots.push(DataPlot {
                book: wb.name.clone(),
                ycol: wb.columns[c].short.clone(),
                kind,
                color: i,
                label: Some(wb.name.clone()),
                style: None,
                panel: 0,
            });
        }
        self.project.graphs.push(g);
        let gi = self.project.graphs.len() - 1;
        self.activate(Win::Graph(gi));
    }

    fn all_spectra(&mut self, kind: PlotKind) {
        let books: Vec<usize> = (0..self.project.books.len()).collect();
        self.spectra_graph(kind, &books);
    }

    fn open_batch_fit(&mut self) {
        if self.project.books.iter().all(|b| b.data_rows() == 0) {
            return self.message("Batch Fit", "Import your spectra first (File ▸ Import Folder…).");
        }
        let ycol = match self.active {
            Some(Win::Book(b)) => self.selected_or_y(b).first().map(|&c| self.project.books[b].columns[c].short.clone()),
            _ => None,
        }
        .unwrap_or_else(|| "B".into());
        let books = self.project.books.iter().map(|b| b.data_rows() > 0).collect();
        self.dialog =
            Some(Dialog::BatchFit { setup: self.last_setup.clone(), ycol, books, graphs: false, err: String::new() });
    }

    /// Fits the same function to one column of many workbooks. Results go to a report table and to a
    /// parameter workbook (one row per spectrum) so peak positions etc. can be plotted against it.
    fn run_batch_fit(&mut self, setup: &FitSetup, ycol: &str, books: &[usize], graphs: bool) -> Result<(), String> {
        let model = setup.model()?;
        let mut head: Vec<String> = vec!["Spectrum".into()];
        for n in &model.names {
            head.push(n.clone());
            head.push(format!("{n} Err"));
        }
        let mut derived_names: Vec<String> = vec![];
        let mut rows: Vec<(String, Option<FitResult>, String)> = vec![];
        for &b in books {
            let wb = &self.project.books[b];
            let Some(c) = wb.find(ycol) else {
                rows.push((wb.name.clone(), None, format!("no column {ycol}")));
                continue;
            };
            let pts = setup.window(wb.xy(c));
            match fit::fit(&model, &pts, None) {
                Ok(r) => {
                    if derived_names.is_empty() {
                        derived_names = r.derived.iter().map(|d| d.0.clone()).collect();
                    }
                    let status = r.status.clone();
                    rows.push((wb.name.clone(), Some(r), status));
                }
                Err(e) => rows.push((wb.name.clone(), None, e)),
            }
        }
        if rows.iter().all(|r| r.1.is_none()) {
            return Err(format!("No spectrum could be fitted: {}", rows.first().map(|r| r.2.clone()).unwrap_or_default()));
        }
        head.extend(derived_names.iter().cloned());
        head.extend(["Adj. R-Square", "Reduced Chi-Sqr", "Points", "Status"].map(String::from));
        let mut table = vec![head.clone()];
        for (name, r, status) in &rows {
            let mut line = vec![name.clone()];
            match r {
                Some(r) => {
                    for i in 0..r.values.len() {
                        line.push(sig(r.values[i]));
                        line.push(sig(r.errors[i]));
                    }
                    line.extend(r.derived.iter().map(|d| sig(d.1)));
                    line.extend([sig(r.adj_r2), sig(r.reduced_chisq), r.n.to_string()]);
                }
                None => line.extend(std::iter::repeat_n(String::new(), head.len() - 2)),
            }
            line.push(status.clone());
            table.push(line);
        }

        // parameter workbook: X = number in the spectrum name (or its position), Y = value, yEr = error
        let pname = self.next_name("BatchParams");
        let mut wb = Workbook::new(&pname);
        wb.columns.clear();
        let nums: Vec<Option<f64>> = rows.iter().map(|r| graph::number_in(&r.0)).collect();
        let use_nums = nums.iter().all(|n| n.is_some());
        let mut label = data::Column::new("A", Designation::Label);
        label.long_name = "Spectrum".into();
        label.cells = rows.iter().map(|r| r.0.clone()).collect();
        let mut x = data::Column::new("B", Designation::X);
        x.long_name = if use_nums { "Number in name".into() } else { "Index".into() };
        x.cells = (0..rows.len()).map(|i| if use_nums { data::fmt_num(nums[i].unwrap()) } else { (i + 1).to_string() }).collect();
        wb.columns.extend([label, x]);
        for (k, n) in model.names.iter().enumerate() {
            for err in [false, true] {
                let short = data::col_letter(wb.columns.len());
                let mut col = data::Column::new(&short, if err { Designation::YError } else { Designation::Y });
                col.long_name = if err { format!("{n} Err") } else { n.clone() };
                col.cells = rows
                    .iter()
                    .map(|r| r.1.as_ref().map(|f| data::fmt_num(if err { f.errors[k] } else { f.values[k] })).unwrap_or_default())
                    .collect();
                wb.columns.push(col);
            }
        }
        for (k, n) in derived_names.iter().enumerate() {
            let short = data::col_letter(wb.columns.len());
            let mut col = data::Column::new(&short, Designation::Y);
            col.long_name = n.clone();
            col.cells = rows
                .iter()
                .map(|r| r.1.as_ref().and_then(|f| f.derived.get(k)).map(|d| data::fmt_num(d.1)).unwrap_or_default())
                .collect();
            wb.columns.push(col);
        }
        wb.rows = rows.len().max(32);
        self.project.books.push(wb);

        if graphs {
            for (name, r, _) in &rows {
                let (Some(r), Some(b)) = (r, self.project.books.iter().position(|b| &b.name == name)) else { continue };
                let gname = self.next_name("Graph");
                let wb = &self.project.books[b];
                let Some(c) = wb.find(ycol) else { continue };
                let mut g = Graph::new(&gname);
                g.x_title = wb.x_for(c).map(|x| wb.columns[x].title()).unwrap_or_else(|| "Row Number".into());
                g.y_title = wb.columns[c].title();
                g.plots.push(DataPlot { book: name.clone(), ycol: ycol.into(), kind: PlotKind::Line, color: 0, label: Some(name.clone()), style: None, panel: 0 });
                g.fits.push(FitCurve::simple(format!("{} fit", r.func_name), r.curve.clone()));
                g.note = std::iter::once(format!("{name} · {}", r.func_name))
                    .chain((0..r.values.len()).map(|i| format!("{} = {} ± {}", r.names[i], sig(r.values[i]), sig(r.errors[i]))))
                    .chain(std::iter::once(format!("Adj. R-Square = {}", sig(r.adj_r2))))
                    .collect();
                self.project.graphs.push(g);
            }
        }
        let ok = rows.iter().filter(|r| r.1.is_some()).count();
        let title = format!("{} fit of column {ycol} in {} spectra ({ok} fitted)", model.kind.name(), rows.len());
        self.report("BatchFit", title, table);
        self.status = format!("Batch fit done: {ok} of {} spectra fitted; parameters are in {pname}", rows.len());
        Ok(())
    }

    fn export_report(&mut self) {
        let Some(Win::Report(r)) = self.active else {
            return self.message("Export", "Open a results table first.");
        };
        let rep = &self.project.reports[r];
        let dlg = rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name(format!("{}.csv", rep.name));
        let Some(p) = dlg.save_file() else { return };
        let quote = |s: &String| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.clone() };
        let csv: String = rep.table.iter().map(|row| row.iter().map(quote).collect::<Vec<_>>().join(",") + "\n").collect();
        match std::fs::write(&p, csv) {
            Ok(()) => self.status = format!("Exported {}", p.display()),
            Err(e) => self.message("Export", e.to_string()),
        }
    }

    fn run_linear(&mut self, kind: FuncKind) {
        let Some(src) = self.fit_source() else {
            return self.message("Fit", "Open a workbook (select a Y column) or a graph first.");
        };
        let pts = self.source_points(&src);
        match fit::linear_fit(kind, &pts) {
            Ok(r) => self.finish_fit(src, r, true),
            Err(e) => self.message("Fit", e),
        }
    }

    fn stats(&mut self) {
        let Some(Win::Book(b)) = self.active else {
            return self.message("Statistics on Columns", "Open a workbook first.");
        };
        let cols = self.selected_or_y(b);
        let wb = &self.project.books[b];
        let head = ["Column", "N total", "Mean", "Standard Deviation", "SE of Mean", "Sum", "Minimum", "Median", "Maximum"];
        let mut t = vec![head.iter().map(|s| s.to_string()).collect::<Vec<_>>()];
        for c in cols {
            let s = fit::stats(&wb.columns[c].numbers());
            t.push(vec![
                wb.columns[c].title(),
                s.n.to_string(),
                sig(s.mean),
                sig(s.sd),
                sig(s.sem),
                sig(s.sum),
                sig(s.min),
                sig(s.median),
                sig(s.max),
            ]);
        }
        let title = format!("Descriptive statistics of {}", wb.name);
        self.report("DescStats", title, t);
    }

    fn run_actions(&mut self) {
        for a in std::mem::take(&mut self.actions) {
            match a {
                Action::Plot(k) => self.plot(k),
                Action::Stats => self.stats(),
                Action::LinearFit(k) => self.run_linear(k),
                Action::OpenFit => match self.fit_source() {
                    Some(src) => self.dialog = Some(Dialog::Fit { src, setup: self.last_setup.clone(), err: String::new() }),
                    None => self.message("Nonlinear Curve Fit", "Open a workbook (select a Y column) or a graph first."),
                },
                Action::OpenBatchFit => self.open_batch_fit(),
                Action::SpectraPlot(k) => self.all_spectra(k),
                Action::SetDesignation(d) => {
                    if let Some(Win::Book(b)) = self.active {
                        let sel = self.books_ui.get(&b).map(|u| u.sel_cols.clone()).unwrap_or_default();
                        for c in sel {
                            self.project.books[b].columns[c].designation = d;
                        }
                    }
                }
                Action::SetValues => self.open_set_values(),
                Action::AddColumns => {
                    if let Some(Win::Book(b)) = self.active {
                        self.dialog = Some(Dialog::AddColumns { book: b, n: 1 });
                    }
                }
                Action::DeleteColumns => {
                    if let Some(Win::Book(b)) = self.active {
                        let ui = self.books_ui.entry(b).or_default();
                        let sel: Vec<usize> = ui.sel_cols.iter().rev().copied().collect();
                        ui.sel_cols.clear();
                        ui.cursor = None;
                        for c in sel {
                            self.project.books[b].columns.remove(c);
                        }
                    }
                }
            }
        }
    }

    fn open_set_values(&mut self) {
        let Some(Win::Book(b)) = self.active else {
            return self.message("Set Column Values", "Open a workbook first.");
        };
        let ui = self.books_ui.entry(b).or_default();
        let col = ui.sel_cols.iter().next().copied().or(match ui.cursor {
            Some(Cell::Data(_, c)) | Some(Cell::Meta(_, c)) => Some(c),
            None => None,
        });
        let Some(c) = col else {
            return self.message("Set Column Values", "Click a column header first.");
        };
        let wb = &self.project.books[b];
        let to = wb.data_rows().max(wb.rows).max(1);
        let formula = wb.columns[c].formula.clone();
        self.dialog = Some(Dialog::SetValues { book: b, col: c, formula, from: 1, to, err: String::new() });
    }

    fn handle_screenshots(&mut self, ctx: &egui::Context) {
        let taken = self.shot_buf.lock().unwrap().take();
        if let Some(img) = taken {
            match self.shot_pending.take() {
                Some(Shot::App(path)) => {
                    if let Err(e) = save_png(&img, None, &path) {
                        eprintln!("screenshot failed: {e}");
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Some(Shot::Graph(path, g)) => {
                    let saved = match self.graph_rects.get(&g) {
                        Some(r) => save_png(&img, Some((*r, ctx.pixels_per_point())), &path),
                        None => Err("The graph isn't on screen".into()),
                    };
                    match saved {
                        Ok(()) => self.status = format!("Exported {}", path.display()),
                        Err(e) => self.message("Export Graph", e),
                    }
                }
                None => {}
            }
        }
        // wait a couple of frames so the graph is on screen before reading pixels
        if let Some((s, n)) = self.shot_wanted.take() {
            if n > 0 || self.shot_pending.is_some() {
                self.shot_wanted = Some((s, n.saturating_sub(1)));
            } else {
                self.shot_pending = Some(s);
                let buf = self.shot_buf.clone();
                ctx.request_screenshot(move |img| {
                    *buf.lock().unwrap() = Some(img);
                });
            }
        }
        if self.screenshot.is_some() || self.shot_pending.is_some() || self.shot_wanted.is_some() {
            ctx.request_repaint();
        }
        if let Some(p) = &self.screenshot {
            if self.frame == SCREENSHOT_FRAMES {
                self.shot_wanted = Some((Shot::App(p.clone()), 0));
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        // recording a new key in the Keyboard Shortcuts dialog takes every key press
        if let Some(Dialog::Keys(kd)) = &mut self.dialog
            && kd.capture.is_some()
        {
            kd.capture_key(ctx, &mut self.binds);
            return;
        }
        let typing = ctx.text_edit_focused();
        let busy = !matches!(self.dialog, None | Some(Dialog::Message(..)) | Some(Dialog::About));
        let side = self.sidebar_focus;
        let hits = self.binds.take_pressed(ctx, |c| match c {
            keys::Cmd::Delete => side && !typing && !busy,
            c if c.editing() => !typing && !busy,
            _ => true,
        });
        for c in hits {
            self.run_cmd(ctx, c);
        }
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            self.open_path(f.path().to_path_buf());
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frame += 1;
        // any input may change the project; it is recorded for undo once input settles
        let (acted, settling) = ctx.input(|i| {
            let acted = i.pointer.any_released()
                || i.events.iter().any(|e| matches!(e, egui::Event::MouseWheel { .. }))
                || !i.raw.dropped_files.is_empty()
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Paste(_) | egui::Event::Text(_)));
            (acted, i.pointer.any_down() || i.events.iter().any(|e| matches!(e, egui::Event::MouseWheel { .. })))
        });
        let job_running = self.job.is_some();
        if acted || !self.actions.is_empty() {
            self.history_dirty = true;
        }
        self.shortcuts(&ctx);

        let file = self.path.as_ref().and_then(|p| p.file_name()).map(|p| p.to_string_lossy().to_string());
        let title = format!("Vantera — {}", file.unwrap_or_else(|| "Untitled".into()));
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        let bar = |fill: Color32, x: i8, y: i8| egui::Frame::new().fill(fill).inner_margin(Margin::symmetric(x, y));
        egui::Panel::top("menu")
            .show_separator_line(false)
            .frame(bar(c_surface(), 12, 6).stroke(Stroke::new(1.0, c_border())))
            .show(ui, |ui| self.menu_bar(ui));
        egui::Panel::top("toolbar").show_separator_line(false).frame(bar(c_bg(), 12, 8)).show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show_separator_line(false).frame(bar(c_surface(), 12, 5).stroke(Stroke::new(1.0, c_border()))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&self.status).color(c_muted()).size(12.5));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let p = &self.project;
                    let text = format!("{} workbooks · {} graphs · {} results", p.books.len(), p.graphs.len(), p.reports.len());
                    ui.label(RichText::new(text).color(c_muted()).size(12.5));
                });
            });
        });
        let side = egui::Panel::left("sidebar")
            .show_separator_line(false)
            .resizable(true)
            .default_size(210.0)
            .frame(bar(c_sidebar(), 12, 4).stroke(Stroke::new(1.0, c_border())))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.sidebar(ui));
            })
            .response
            .rect;
        if let Some(p) = ctx.input(|i| if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None })
            && !side.contains(p)
        {
            self.sidebar_focus = false;
        }
        egui::CentralPanel::no_frame().frame(egui::Frame::NONE.fill(c_bg())).show(ui, |ui| self.workspace(ui));
        self.dialogs(&ctx);
        self.poll_job(&ctx);
        self.run_actions();
        if job_running && self.job.is_none() {
            self.history_dirty = true;
        }
        if self.history_dirty && !settling && !ctx.text_edit_focused() {
            self.commit_history();
        }
        self.handle_screenshots(&ctx);
    }
}

fn is_data_file(p: &std::path::Path) -> bool {
    let hidden = p.file_name().and_then(|f| f.to_str()).is_some_and(|f| f.starts_with('.'));
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    !hidden && ["csv", "txt", "dat", "tsv", "asc", "prn", "xy"].contains(&ext.as_str())
}

/// UTF-8, otherwise Latin-1 (common for instrument exports).
fn read_text(p: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    Ok(String::from_utf8(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect()))
}

/// "scan_2" before "scan_10".
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = vec![];
        for c in s.chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() {
                Some((kind, text)) if *kind == d => text.push(c),
                _ => out.push((d, c.to_string())),
            }
        }
        out
    }
    let (ca, cb) = (chunks(&a.to_lowercase()), chunks(&b.to_lowercase()));
    for (x, y) in ca.iter().zip(&cb) {
        let ord = if x.0 && y.0 {
            let (p, q) = (x.1.trim_start_matches('0'), y.1.trim_start_matches('0'));
            p.len().cmp(&q.len()).then_with(|| p.cmp(q))
        } else {
            x.1.cmp(&y.1)
        };
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    ca.len().cmp(&cb.len())
}

#[cfg(test)]
mod theme_tests {
    use super::*;

    #[test]
    fn both_palettes_differ_and_return() {
        let all: [fn() -> Color32; 19] = [
            c_bg, c_surface, c_sidebar, c_border, c_text, c_muted, c_accent, c_accent_soft, c_hover, c_header_bg,
            c_grid_line, c_error, c_row_hover, c_chip_x, c_chip_err, c_chip_other, c_hover_stroke, c_active, c_err_text,
        ];
        DARK.store(false, std::sync::atomic::Ordering::Relaxed);
        let light: Vec<Color32> = all.iter().map(|f| f()).collect();
        DARK.store(true, std::sync::atomic::Ordering::Relaxed);
        let dark: Vec<Color32> = all.iter().map(|f| f()).collect();
        DARK.store(false, std::sync::atomic::Ordering::Relaxed);
        for (l, d) in light.iter().zip(&dark) {
            assert_ne!(l, d);
        }
        // dark text on a light page, light text on a dark page
        assert!(light[4].r() < light[0].r() && dark[4].r() > dark[0].r());
    }
}

#[cfg(test)]
mod delete_tests {
    use super::*;

    #[test]
    fn deleting_shifts_later_documents_of_the_same_kind() {
        assert_eq!(shift_after_delete(Win::Graph(3), Win::Graph(1)), Some(Win::Graph(2)));
        assert_eq!(shift_after_delete(Win::Graph(0), Win::Graph(1)), Some(Win::Graph(0)));
        assert_eq!(shift_after_delete(Win::Graph(1), Win::Graph(1)), None);
        assert_eq!(shift_after_delete(Win::Book(4), Win::Graph(1)), Some(Win::Book(4)));
        let mut m: HashMap<usize, &str> = [(0, "a"), (1, "b"), (2, "c")].into_iter().collect();
        rekey(&mut m, 1);
        assert_eq!(m.get(&0), Some(&"a"));
        assert_eq!(m.get(&1), Some(&"c"));
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn project_fingerprint_notices_changes() {
        let mut p = Project::default();
        p.books.push(Workbook::new("Book1"));
        let (a, _) = project_hash(&p);
        assert_eq!(a, project_hash(&p.clone()).0);
        p.books[0].name = "Book2".into();
        assert_ne!(a, project_hash(&p).0);
    }
}
