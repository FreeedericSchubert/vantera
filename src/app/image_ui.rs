//! AFM height maps and optical microscope images, with Raman / PL maps laid over them.
//! The numbers come from engine::afm; this file is the window: a tool panel on the left, the
//! image (2-D or 3-D) on the right, a height profile below it when a line is drawn.

use super::*;
use crate::engine::afm::{self, Channel, Field, Grain, LineLevel, Placement, Rgb};
use crate::engine::afm_files::{self, Scan};

/// The channels of one AFM file, waiting for the user to pick which to open.
pub struct ChannelPick {
    pub path: std::path::PathBuf,
    pub scans: Vec<Scan>,
    pub pick: Vec<bool>,
}
use crate::graph::Palette;
use super::afm_render::{self, Background, Corner, Export};

/// Defaults (mechanics.json, "microscopy" group; all estimated, none from a reference program).
pub const MIN_GRAIN_PX: usize = 20;
pub const EDGE_GAP_PX: usize = 3;
pub const STEP_TRIM: f64 = 0.10;
pub const PROFILE_POINTS: usize = 300;
pub const MESH_SIDE: usize = 96;
/// Grid side of the smooth on-screen surface (bicubic between the measured points).
pub const MESH_SIDE_SMOOTH: usize = 160;
/// Tilt limits of the 3D view (radians): almost edge-on to straight from above.
pub const PITCH_MIN: f32 = 0.1;
pub const PITCH_MAX: f32 = 1.55;
pub const OVERLAY_OPACITY: f32 = 0.6;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum ImageKind {
    #[default]
    Afm,
    Optical,
}

/// A Raman / PL map laid over the image.
#[derive(Clone, Serialize, Deserialize)]
pub struct Overlay {
    pub book: String,
    pub zcol: String,
    pub opacity: f32,
    pub place: Placement,
    pub palette: Palette,
    pub show: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ImageDoc {
    pub name: String,
    pub kind: ImageKind,
    pub source: String,
    /// As imported: heights (AFM) or the gray channel (optical). "Reset" goes back to it.
    pub raw: Field,
    /// What is shown and measured: levelled heights, a colour channel, contrast or edges.
    pub field: Field,
    /// The photo itself (optical images).
    pub rgb: Option<Rgb>,
    pub palette: Palette,
    pub overlay: Option<Overlay>,
    /// Processing steps applied since the import, in order.
    pub history: Vec<String>,
}

impl ImageDoc {
    /// Size invariants of an image read from a project file.
    pub fn check(&self) -> Result<(), String> {
        let named = |e: String| format!("image \"{}\": {e}", self.name);
        self.raw.check().map_err(named)?;
        self.field.check().map_err(named)?;
        if let Some(c) = &self.rgb {
            if c.nx.checked_mul(c.ny).and_then(|n| n.checked_mul(3)) != Some(c.px.len()) || grid_dims_ok(c.nx, c.ny).is_err() {
                return Err(named("the photo's size does not match its pixels".into()));
            }
        }
        Ok(())
    }
    pub fn afm(name: &str, source: &str, f: Field) -> Self {
        ImageDoc { name: name.into(), kind: ImageKind::Afm, source: source.into(), raw: f.clone(), field: f, palette: Palette::Cividis, ..Default::default() }
    }
    pub fn optical(name: &str, source: &str, rgb: Rgb) -> Self {
        let f = rgb.channel(Channel::Gray);
        ImageDoc {
            name: name.into(),
            kind: ImageKind::Optical,
            source: source.into(),
            raw: f.clone(),
            field: f,
            rgb: Some(rgb),
            palette: Palette::Greys,
            ..Default::default()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ViewMode {
    #[default]
    Flat,
    Surface,
}

/// Window state that is not saved with the project.
/// Shown when an AFM map comes from a picture or a TIFF without a height scale.
const IMAGE_ONLY_NOTE: &str = "This file holds an image only: the values are gray levels or raw numbers, not heights, and \
the pixel size is unknown. Quantitative heights may be unavailable. Enter the pixel size and the height factor under \
Calibration, or open the original instrument file (.spm, .gwy, .ibw, .jpk) instead.";

pub(super) struct ImageUi {
    tex: Option<egui::TextureHandle>,
    dirty: bool,
    view: ViewMode,
    show_photo: bool,
    order: usize,
    exclude_grains: bool,
    dx: String,
    xy_unit: String,
    zscale: String,
    z_unit: String,
    thr: String,
    above: bool,
    min_px: usize,
    gap: usize,
    layer: String,
    channel: Channel,
    substrate: String,
    classes: String,
    class_map: Vec<u8>,
    labels: Vec<usize>,
    edge: Vec<bool>,
    grains: Vec<Grain>,
    line: Option<(Pos2, Pos2)>,
    drag: Option<Pos2>,
    prof: Vec<(f64, f64)>,
    step: Option<afm::Step>,
    trace_zero: bool,
    yaw: f32,
    pitch: f32,
    exag: f32,
    /// 3D drawn as a smooth (bicubically interpolated, smooth-shaded) surface, not as flat triangles.
    smooth: bool,
    points: String,
    info: String,
    bar: afm_render::ScaleBar,
    ex_w: u32,
    ex_h: u32,
    ex_bg: afm_render::Background,
    ex_cbar: bool,
}

impl Default for ImageUi {
    fn default() -> Self {
        ImageUi {
            tex: None,
            dirty: true,
            view: ViewMode::Flat,
            show_photo: true,
            order: 1,
            exclude_grains: true,
            dx: String::new(),
            xy_unit: String::new(),
            zscale: "1".into(),
            z_unit: String::new(),
            thr: String::new(),
            above: true,
            min_px: MIN_GRAIN_PX,
            gap: EDGE_GAP_PX,
            layer: String::new(),
            channel: Channel::Gray,
            substrate: String::new(),
            classes: String::new(),
            class_map: vec![],
            labels: vec![],
            edge: vec![],
            grains: vec![],
            line: None,
            drag: None,
            prof: vec![],
            step: None,
            trace_zero: false,
            yaw: 0.6,
            pitch: 0.9,
            exag: 1.0,
            smooth: true,
            points: String::new(),
            info: String::new(),
            bar: afm_render::ScaleBar::default(),
            ex_w: 3000,
            ex_h: 2000,
            ex_bg: afm_render::Background::White,
            ex_cbar: true,
        }
    }
}

const CLASS_COLORS: [Color32; 6] = [
    Color32::from_rgb(0x3B, 0x6E, 0xF5),
    Color32::from_rgb(0x22, 0xB5, 0x73),
    Color32::from_rgb(0xF5, 0xA6, 0x23),
    Color32::from_rgb(0xE5, 0x48, 0x4D),
    Color32::from_rgb(0x9B, 0x51, 0xE0),
    Color32::from_rgb(0x14, 0xB8, 0xC4),
];

fn num(v: f64) -> String {
    if v.is_finite() { data::fmt_num(v) } else { String::new() }
}

fn unit_or_px(u: &str) -> String {
    if u.is_empty() { "px".into() } else { u.into() }
}

fn col(short: &str, d: Designation, long: &str, units: &str, cells: Vec<String>) -> data::Column {
    let mut c = data::Column::new(short, d);
    c.long_name = long.into();
    c.units = units.into();
    c.cells = cells;
    c
}

/// (x, y, value) points of a map column: positions from its X column and the nearest Y column to
/// its left, as the Map plot reads them.
pub(super) fn map_points(wb: &Workbook, zcol: &str) -> Vec<(f64, f64, f64)> {
    let Some(c) = wb.find(zcol) else { return vec![] };
    let xc = wb.x_for(c);
    let yc = (0..c).rev().find(|&i| wb.columns[i].designation == Designation::Y);
    let (Some(xc), Some(yc)) = (xc, yc) else { return vec![] };
    let (cx, cy, cz) = (&wb.columns[xc], &wb.columns[yc], &wb.columns[c]);
    (0..cz.len()).filter_map(|r| Some((cx.value(r)?, cy.value(r)?, cz.value(r)?))).collect()
}

/// Columns of a workbook that can be laid over an image as a map.
pub(super) fn map_columns(wb: &Workbook) -> Vec<String> {
    (0..wb.columns.len())
        .filter(|&c| matches!(wb.columns[c].designation, Designation::Y | Designation::Z))
        .map(|c| wb.columns[c].short.clone())
        .filter(|s| map_points(wb, s).len() >= 4)
        .collect()
}

/// Typical spacing of map points along one axis (median of the gaps between distinct positions).
fn step_of(v: impl Iterator<Item = f64>) -> f64 {
    let mut u: Vec<f64> = v.collect();
    u.sort_by(|a, b| a.total_cmp(b));
    u.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let gaps: Vec<f64> = u.windows(2).map(|w| w[1] - w[0]).collect();
    let m = afm::median(&gaps);
    if m.is_finite() && m > 0.0 { m } else { 1.0 }
}

fn parse_points(s: &str) -> Result<Vec<((f64, f64), (f64, f64))>, String> {
    let mut out = vec![];
    for line in s.split([';', '\n']).map(str::trim).filter(|l| !l.is_empty()) {
        let cleaned = line.replace("->", " ").replace('→', " ").replace(',', " ");
        let v: Vec<f64> = cleaned
            .split_whitespace()
            .map(|t| t.parse::<f64>())
            .collect::<Result<_, _>>()
            .map_err(|_| format!("“{line}”: write map x, map y → image x, image y"))?;
        if v.len() != 4 {
            return Err(format!("“{line}”: four numbers are needed (map x, map y → image x, image y)"));
        }
        out.push(((v[0], v[1]), (v[2], v[3])));
    }
    Ok(out)
}

/// First guess of a placement: the map's centre on the image's centre, same length unit.
fn centred(pts: &[(f64, f64, f64)], f: &Field) -> Placement {
    let n = pts.len().max(1) as f64;
    let (mx, my) = (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n);
    let (cx, cy) = (f.nx as f64 * f.dx / 2.0, f.ny as f64 * f.dx / 2.0);
    Placement { ox: cx - mx, oy: cy - my, ..Default::default() }
}

impl App {
    fn unique_image(&self, base: &str) -> String {
        let mut name = base.to_string();
        let mut k = 2;
        while self.project.images.iter().any(|d| d.name == name) {
            name = format!("{base} {k}");
            k += 1;
        }
        name
    }

    pub(super) fn add_image(&mut self, doc: ImageDoc) {
        // an untouched empty Book1 is replaced by the first file
        if self.project.books.len() == 1
            && self.project.graphs.is_empty()
            && self.project.reports.is_empty()
            && self.project.images.is_empty()
            && self.project.books[0].data_rows() == 0
        {
            self.project.books.clear();
            self.books_ui.clear();
            self.tabs.clear();
        }
        self.project.images.push(doc);
        let i = self.project.images.len() - 1;
        self.activate(Win::Image(i));
    }

    /// Reads an AFM height map: Bruker NanoScope (.spm, .001 …), Gwyddion (.gwy, .gsf), Asylum
    /// (.ibw), JPK (.jpk, .jpk-qi-image), Nanonis (.sxm), a TIFF with raw samples, a text matrix or
    /// X Y Z text, or a picture as gray values (with a warning that heights need calibrating).
    /// Files with several channels ask which to open (the height channel is ticked).
    pub(super) fn open_afm_path(&mut self, p: &std::path::Path) {
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "AFM".into());
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let tif = matches!(ext.as_str(), "tif" | "tiff");
        let scan_file = afm_files::is_scan_ext(&ext);
        let read = if scan_file || tif { Some(std::fs::read(p).map_err(|e| e.to_string()).and_then(|b| afm_files::read_scans(&b))) } else { None };
        if let Some(read) = read.filter(|r| scan_file || r.is_ok()) {
            match read {
                Ok(scans) if scans.len() == 1 => {
                    let s = scans.into_iter().next().unwrap();
                    self.add_scan(p, &stem, s);
                }
                Ok(scans) => {
                    let pick = afm_files::default_pick(&scans);
                    self.dialog = Some(Dialog::AfmChannels(Box::new(ChannelPick { path: p.to_path_buf(), scans, pick })));
                }
                Err(e) => self.message("Open AFM height map", format!("{stem}: {e}")),
            }
            return;
        }
        let res: Result<Field, String> = match ext.as_str() {
            "png" | "jpg" | "jpeg" | "tif" | "tiff" | "bmp" => image::open(p).map_err(|e| e.to_string()).map(|img| {
                let g = img.to_luma32f();
                let mut f = Field::new(g.width() as usize, g.height() as usize, g.pixels().map(|q| q.0[0] as f64).collect());
                f.z_unit = "gray (0–1)".into();
                f
            }),
            _ => read_text(p).and_then(|t| afm::parse_text(&t)),
        };
        match res {
            Ok(f) => {
                let name = self.unique_image(&stem);
                let (nx, ny) = (f.nx, f.ny);
                let gray = f.z_unit.starts_with("gray");
                self.add_image(ImageDoc::afm(&name, &p.display().to_string(), f));
                self.status = format!("Opened AFM height map {} ({nx} × {ny} points)", p.display());
                if gray {
                    self.message("Image only", IMAGE_ONLY_NOTE);
                }
            }
            Err(e) => self.message("Open AFM height map", format!("{stem}: {e}")),
        }
    }

    fn add_scan(&mut self, p: &std::path::Path, stem: &str, s: Scan) {
        let base = if s.name.is_empty() { stem.to_string() } else { format!("{stem} {}", s.name) };
        let name = self.unique_image(&base);
        let (nx, ny) = (s.field.nx, s.field.ny);
        let raw = s.field.z_unit == "raw";
        self.add_image(ImageDoc::afm(&name, &p.display().to_string(), s.field));
        self.status = if s.name.is_empty() {
            format!("Opened AFM height map {} ({nx} × {ny} points)", p.display())
        } else {
            format!("Opened AFM channel {} of {} ({nx} × {ny} points)", s.name, p.display())
        };
        if raw {
            self.message("Image only", IMAGE_ONLY_NOTE);
        }
    }

    /// The channel list of a multi-channel AFM file; returns false when the dialog closes.
    pub(super) fn channel_pick_dialog(&mut self, ui: &mut egui::Ui, cp: &mut ChannelPick) -> bool {
        let stem = cp.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "AFM".into());
        ui.label(format!("{} has {} channels. Each one you tick opens as its own image.", stem, cp.scans.len()));
        ui.add_space(6.0);
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (s, on) in cp.scans.iter().zip(cp.pick.iter_mut()) {
                let f = &s.field;
                ui.checkbox(on, format!("{}   ({} × {}, {})", s.name, f.nx, f.ny, if f.z_unit.is_empty() { "no unit" } else { &f.z_unit }));
            }
        });
        ui.add_space(8.0);
        let mut keep = true;
        ui.horizontal(|ui| {
            let any = cp.pick.iter().any(|&b| b);
            if ui.add_enabled(any, egui::Button::new("Open")).clicked() {
                let chosen: Vec<Scan> = cp.scans.iter().zip(&cp.pick).filter(|(_, on)| **on).map(|(s, _)| s.clone()).collect();
                for s in chosen {
                    self.add_scan(&cp.path.clone(), &stem, s);
                }
                keep = false;
            }
            if ui.button("All").clicked() {
                cp.pick.iter_mut().for_each(|b| *b = true);
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
        keep
    }

    pub(super) fn open_optical_path(&mut self, p: &std::path::Path) {
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Image".into());
        match image::open(p) {
            Ok(img) => {
                let rgb = img.to_rgb8();
                let (nx, ny) = (rgb.width() as usize, rgb.height() as usize);
                let name = self.unique_image(&stem);
                self.add_image(ImageDoc::optical(&name, &p.display().to_string(), Rgb { nx, ny, px: rgb.into_raw() }));
                self.status = format!("Opened optical image {} ({nx} × {ny} pixels)", p.display());
            }
            Err(e) => self.message("Open optical image", format!("{stem}: {e}")),
        }
    }

    pub(super) fn open_afm_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("AFM height maps", &["spm", "001", "002", "003", "004", "gwy", "gsf", "ibw", "h5", "jpk", "jpk-qi-image", "sxm", "txt", "csv", "dat", "asc", "xyz", "tif", "tiff", "png"])
            .add_filter("All files", &["*"])
            .pick_file()
        {
            self.open_afm_path(&p);
        }
    }

    pub(super) fn open_optical_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "tif", "tiff", "bmp"])
            .add_filter("All files", &["*"])
            .pick_file()
        {
            self.open_optical_path(&p);
        }
    }

    /// Opens the overlay section of the active (or first) image.
    pub(super) fn open_overlay(&mut self) {
        let i = match self.active {
            Some(Win::Image(i)) => Some(i),
            _ => (!self.project.images.is_empty()).then_some(0),
        };
        let Some(i) = i else {
            return self.message("Overlay a map", "Open an AFM height map or an optical image first (Microscopy menu), and a Raman / PL map.");
        };
        if self.project.images[i].overlay.is_none() {
            if let Err(e) = self.attach_first_map(i) {
                return self.message("Overlay a map", e);
            }
        }
        self.activate(Win::Image(i));
    }

    fn attach_first_map(&mut self, i: usize) -> Result<(), String> {
        let (book, zcol) = self
            .project
            .books
            .iter()
            .find_map(|b| map_columns(b).into_iter().next().map(|c| (b.name.clone(), c)))
            .ok_or("No workbook holds a map (X, Y and value columns). Run LA(M) maps or a map fit, or import an X Y value table.")?;
        let pts = map_points(self.project.books.iter().find(|b| b.name == book).unwrap(), &zcol);
        let place = centred(&pts, &self.project.images[i].field);
        self.project.images[i].overlay = Some(Overlay { book, zcol, opacity: OVERLAY_OPACITY, place, palette: Palette::Cividis, show: true });
        Ok(())
    }

    /// Command-line checks: `--afm-auto`, `--optical-auto`, `--3d`, `--overlay`, `--correlate`.
    pub(super) fn image_auto(&mut self, what: &str) {
        let Some(i) = (match self.active {
            Some(Win::Image(i)) => Some(i),
            _ => (!self.project.images.is_empty()).then_some(0),
        }) else {
            return;
        };
        if what == "--overlay" || what == "--correlate" {
            if self.project.images[i].overlay.is_none() {
                if let Err(e) = self.attach_first_map(i) {
                    self.status = e;
                    return;
                }
            }
            if what == "--correlate" {
                let doc = self.project.images[i].clone();
                self.correlate(&doc);
            } else {
                self.activate(Win::Image(i));
            }
            return;
        }
        let mut doc = std::mem::take(&mut self.project.images[i]);
        let mut st = self.images_ui.remove(&i).unwrap_or_default();
        match what {
            "--afm-auto" => {
                // row offsets first (raw scans drift from line to line), then the plane, then both
                // again on the substrate only once the grains are known
                self.level_lines(&mut doc, &mut st, LineLevel::Median);
                self.level_plane(&mut doc, &mut st);
                self.find_grains(&mut doc, &mut st);
                self.level_lines(&mut doc, &mut st, LineLevel::Median);
                self.level_plane(&mut doc, &mut st);
                self.find_grains(&mut doc, &mut st);
                let (w, h) = (doc.field.nx as f32, doc.field.ny as f32);
                st.line = Some((pos2(0.05 * w, 0.5 * h), pos2(0.95 * w, 0.5 * h)));
                st.trace_zero = true;
                self.make_profile(&doc, &mut st);
                self.thickness(&doc, &mut st, false);
            }
            "--optical-auto" => {
                st.channel = Channel::Green;
                self.set_channel(&mut doc, &mut st);
                self.optical_contrast(&mut doc, &mut st);
                // the substrate sits at C ≈ 0, so the flakes are the class further from 0
                // (brighter flakes give negative contrast)
                let t = afm::otsu_robust(&doc.field.z);
                let side = |hi: bool| {
                    let v: Vec<f64> = doc.field.z.iter().copied().filter(|z| z.is_finite() && (*z >= t) == hi).collect();
                    if v.is_empty() { 0.0 } else { afm::median(&v).abs() }
                };
                st.above = side(true) >= side(false);
                self.find_grains(&mut doc, &mut st);
                let (w, h) = (doc.field.nx as f32, doc.field.ny as f32);
                st.line = Some((pos2(0.05 * w, 0.5 * h), pos2(0.95 * w, 0.5 * h)));
                self.make_profile(&doc, &mut st);
            }
            "--3d" => st.view = ViewMode::Surface,
            _ if what.starts_with("view3d:") => {
                // yaw,pitch[,exaggeration] in degrees (exaggeration as a factor)
                let v: Vec<f32> = what["view3d:".len()..].split(',').filter_map(|t| t.trim().parse().ok()).collect();
                if let [yaw, pitch, rest @ ..] = v.as_slice() {
                    st.view = ViewMode::Surface;
                    st.yaw = yaw.to_radians();
                    st.pitch = pitch.to_radians().clamp(PITCH_MIN, PITCH_MAX);
                    if let Some(e) = rest.first() {
                        st.exag = e.clamp(0.1, 10.0);
                    }
                }
            }
            "--faceted" => st.smooth = false,
            _ => {}
        }
        self.project.images[i] = doc;
        self.images_ui.insert(i, st);
        self.activate(Win::Image(i));
    }

    // ------------------------------------------------------------ processing steps

    fn grain_mask(st: &ImageUi, n: usize) -> Option<Vec<bool>> {
        (st.exclude_grains && st.labels.len() == n && st.labels.iter().any(|&l| l != 0)).then(|| st.labels.iter().map(|&l| l == 0).collect())
    }

    fn level_plane(&mut self, doc: &mut ImageDoc, st: &mut ImageUi) {
        let mask = Self::grain_mask(st, doc.field.z.len());
        match afm::subtract_poly(&mut doc.field, st.order, mask.as_deref()) {
            Ok(()) => {
                let what = if st.order == 1 { "plane".to_string() } else { format!("polynomial background (order {})", st.order) };
                let on = if mask.is_some() { ", fitted to the substrate only" } else { "" };
                doc.history.push(format!("Subtracted a {what}{on}"));
                afm::zero_to(&mut doc.field, mask.as_deref());
                st.dirty = true;
            }
            Err(e) => self.message("Levelling", e),
        }
    }

    fn level_lines(&mut self, doc: &mut ImageDoc, st: &mut ImageUi, how: LineLevel) {
        let mask = Self::grain_mask(st, doc.field.z.len());
        afm::level_lines(&mut doc.field, how, mask.as_deref());
        afm::zero_to(&mut doc.field, mask.as_deref());
        doc.history.push(format!("Line levelling ({})", if how == LineLevel::Median { "median of each row" } else { "straight line per row" }));
        st.dirty = true;
    }

    fn set_channel(&mut self, doc: &mut ImageDoc, st: &mut ImageUi) {
        if let Some(rgb) = &doc.rgb {
            doc.field = rgb.channel(st.channel);
            doc.field.dx = doc.raw.dx;
            doc.field.xy_unit = doc.raw.xy_unit.clone();
            doc.history.push(format!("{} channel", st.channel.name()));
            st.show_photo = false;
            st.dirty = true;
        }
    }

    fn optical_contrast(&mut self, doc: &mut ImageDoc, st: &mut ImageUi) {
        if doc.field.z_unit == "contrast" {
            return self.message("Optical contrast", "The image already shows contrast. Pick a colour channel first.");
        }
        match data::parse_num(&st.substrate) {
            Some(sub) => {
                doc.field = afm::contrast(&doc.field, sub);
                doc.history.push(format!("Contrast C = (I_sub − I) / I_sub with I_sub = {}", num(sub)));
            }
            // no substrate value entered: fit the substrate as a smooth background (vignetting)
            None => match afm::contrast_flat(&doc.field) {
                Ok((c, med)) => {
                    doc.field = c;
                    doc.history.push(format!(
                        "Contrast C = (B − I) / B with B a polynomial (order {}) fitted to the substrate (median B = {})",
                        afm::FLAT_ORDER,
                        num(med)
                    ));
                }
                Err(e) => return self.message("Optical contrast", e),
            },
        }
        st.show_photo = false;
        st.dirty = true;
    }

    fn find_grains(&mut self, doc: &mut ImageDoc, st: &mut ImageUi) {
        let f = &doc.field;
        let t = match data::parse_num(&st.thr) {
            Some(t) => t,
            None => {
                let t = afm::otsu_robust(&f.z);
                st.thr = num(t);
                t
            }
        };
        let mask: Vec<bool> = f.z.iter().map(|&z| z.is_finite() && if st.above { z >= t } else { z < t }).collect();
        let (lab, grains) = afm::label(f, &mask, st.min_px);
        st.edge = afm::boundary(&lab, f.nx, f.ny);
        st.labels = lab;
        st.info = format!("{} grain(s) / flake(s) {} {} {}, at least {} px", grains.len(), if st.above { "≥" } else { "<" }, sig(t), f.z_unit, st.min_px);
        st.grains = grains;
        st.dirty = true;
    }

    fn make_profile(&mut self, doc: &ImageDoc, st: &mut ImageUi) {
        let Some((a, b)) = st.line else { return };
        st.prof = afm::profile(&doc.field, (a.x as f64, a.y as f64), (b.x as f64, b.y as f64), PROFILE_POINTS);
        if st.trace_zero {
            let m = st.prof.iter().map(|p| p.1).filter(|v| v.is_finite()).fold(f64::INFINITY, f64::min);
            if m.is_finite() {
                st.prof.iter_mut().for_each(|p| p.1 -= m);
            }
        }
        st.step = afm::step_height(&st.prof.iter().map(|p| p.1).collect::<Vec<_>>(), STEP_TRIM);
    }

    // ------------------------------------------------------------ results

    fn roughness_report(&mut self, doc: &ImageDoc, st: &ImageUi) {
        let f = &doc.field;
        let u = &f.z_unit;
        let mut t = vec![vec![
            "Region".into(),
            "Points".into(),
            format!("Ra ({u})"),
            format!("Rq ({u})"),
            format!("Rp ({u})"),
            format!("Rv ({u})"),
            format!("Rz = Rp + Rv ({u})"),
            "Rsk".into(),
            "Rku".into(),
        ]];
        let mut row = |name: String, r: Option<afm::Roughness>| {
            if let Some(r) = r {
                t.push(vec![name, r.n.to_string(), num(r.ra), num(r.rq), num(r.rp), num(r.rv), num(r.rz), num(r.rsk), num(r.rku)]);
            }
        };
        row("Whole image".into(), afm::roughness(f, None));
        if st.labels.len() == f.z.len() && !st.grains.is_empty() {
            let sub: Vec<bool> = st.labels.iter().map(|&l| l == 0).collect();
            row("Substrate (outside grains)".into(), afm::roughness(f, Some(&sub)));
            for g in st.grains.iter().take(20) {
                let m: Vec<bool> = st.labels.iter().map(|&l| l == g.id).collect();
                row(format!("Grain {}", g.id), afm::roughness(f, Some(&m)));
            }
        }
        t.push(vec![
            "Note".into(),
            "Areal values about the mean of each region; Rz here is the largest peak-to-valley height of the region (Rp + Rv), not the five-point ISO 4287 Rz. Level the image first.".into(),
        ]);
        self.report("AFM", format!("Surface roughness · {}", doc.name), t);
    }

    fn grains_report(&mut self, doc: &ImageDoc, st: &ImageUi) {
        if st.grains.is_empty() {
            return self.message("Grains", "No grains found. Press “Find grains / flakes” first, or lower the minimum size.");
        }
        let f = &doc.field;
        let (xu, zu) = (unit_or_px(&f.xy_unit), f.z_unit.clone());
        let name = self.unique_book(&format!("{} grains", doc.name));
        let mut wb = Workbook::new(&name);
        wb.columns.clear();
        let g = &st.grains;
        wb.columns.push(col("A", Designation::X, "Grain", "", g.iter().map(|g| g.id.to_string()).collect()));
        wb.columns.push(col("B", Designation::Y, "Area", &format!("{xu}²"), g.iter().map(|g| num(g.area)).collect()));
        wb.columns.push(col("C", Designation::Y, "Equivalent diameter", &xu, g.iter().map(|g| num(g.eq_diameter)).collect()));
        wb.columns.push(col("D", Designation::Y, "Mean value", &zu, g.iter().map(|g| num(g.mean)).collect()));
        wb.columns.push(col("E", Designation::Y, "Maximum", &zu, g.iter().map(|g| num(g.max)).collect()));
        wb.columns.push(col("F", Designation::Y, "Centre x", &xu, g.iter().map(|g| num(g.cx)).collect()));
        wb.columns.push(col("G", Designation::Y, "Centre y", &xu, g.iter().map(|g| num(g.cy)).collect()));
        wb.columns.push(col("H", Designation::Y, "Touches the edge", "", g.iter().map(|g| if g.touches_edge { "1" } else { "0" }.to_string()).collect()));
        wb.rows = g.len().max(32);
        self.project.books.push(wb);
        let mut gr = Graph::new(&self.next_name("Graph"));
        gr.x_title = "Grain".into();
        gr.y_title = format!("Equivalent diameter ({xu})");
        gr.legend = false;
        gr.plots.push(DataPlot { book: name.clone(), ycol: "C".into(), kind: PlotKind::Column, color: 0, label: None, style: None, panel: 0 });
        self.project.graphs.push(gr);
        let areas: Vec<f64> = g.iter().map(|g| g.area).collect();
        let s = fit::stats(&areas);
        let t = vec![
            vec!["Quantity".into(), "Value".into()],
            vec!["Image".into(), doc.name.clone()],
            vec!["Selection".into(), st.info.clone()],
            vec!["Grains".into(), g.len().to_string()],
            vec![format!("Mean area ({xu}²)"), num(s.mean)],
            vec!["Covered fraction".into(), num(g.iter().map(|g| g.pixels).sum::<usize>() as f64 / f.z.len() as f64)],
            vec!["Grains touching the edge".into(), g.iter().filter(|g| g.touches_edge).count().to_string()],
            vec!["Table".into(), format!("workbook “{name}”")],
        ];
        self.report("AFM", format!("Grains · {}", doc.name), t);
    }

    fn thickness(&mut self, doc: &ImageDoc, st: &mut ImageUi, show: bool) {
        if st.grains.is_empty() {
            return self.message("Flake thickness", "Find the flake first (“Find grains / flakes”): each grain is taken as a flake.");
        }
        let layer = data::parse_num(&st.layer);
        let f = &doc.field;
        let u = &f.z_unit;
        let mut t = vec![vec![
            "Grain".into(),
            format!("Flake level ({u})"),
            format!("Substrate level ({u})"),
            format!("Thickness ({u})"),
            format!("± SE ({u})"),
            "Flake px".into(),
            "Substrate px".into(),
            "Layers".into(),
        ]];
        let npx = f.z.len();
        let tiles: Vec<usize> = st.grains.iter().filter(|g| g.looks_like_tile(npx)).map(|g| g.id).collect();
        for g in st.grains.iter().filter(|g| !tiles.contains(&g.id)).take(20) {
            if let Some(r) = afm::flake_thickness(f, &st.labels, g.id, st.gap, layer) {
                t.push(vec![
                    g.id.to_string(),
                    num(r.flake),
                    num(r.substrate),
                    num(r.thickness),
                    num(r.se),
                    r.n_flake.to_string(),
                    r.n_substrate.to_string(),
                    r.layers.map(|l| format!("{l:.2}")).unwrap_or_else(|| "enter a layer thickness".into()),
                ]);
            }
        }
        let tile_note = if tiles.is_empty() {
            String::new()
        } else {
            format!(
                "{} grain(s) ({}) are filled rectangles on the image edge, i.e. stitched tiles with their own height offset; \
                 they are left out. Level the tiles before measuring.",
                tiles.len(),
                tiles.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", ")
            )
        };
        if let Some(r) = t.get(1) {
            st.info = format!(
                "Grain {}: thickness {} {} (± {}){}",
                r[0],
                data::parse_num(&r[3]).map(sig).unwrap_or_default(),
                u,
                data::parse_num(&r[4]).map(sig).unwrap_or_default(),
                if tiles.is_empty() { String::new() } else { format!(" · {} stitched tile(s) skipped", tiles.len()) }
            );
        }
        if !tile_note.is_empty() {
            t.push(vec!["Stitched tiles".into(), tile_note]);
        }
        t.push(vec![
            "Method".into(),
            format!("median of the flake minus median of the substrate; substrate = pixels more than {} px from every grain; SE from both spreads", st.gap),
        ]);
        t.push(vec![
            "Layers".into(),
            match layer {
                Some(l) => format!("thickness / {} {u} per layer (entered by you)", num(l)),
                None => "not computed: no layer thickness entered".into(),
            },
        ]);
        let title = format!("Flake thickness · {}", doc.name);
        if show {
            self.report("AFM", title, t);
        } else {
            let name = self.next_name("AFM");
            self.project.reports.push(Report { name, title, table: t });
        }
    }

    fn profile_out(&mut self, doc: &ImageDoc, st: &ImageUi) {
        if st.prof.is_empty() {
            return self.message("Height profile", "Drag a line across the image first.");
        }
        let f = &doc.field;
        let xu = unit_or_px(&f.xy_unit);
        let what = if doc.kind == ImageKind::Afm { "Height" } else { "Value" };
        let name = self.unique_book(&format!("{} profile", doc.name));
        let mut wb = Workbook::new(&name);
        wb.columns.clear();
        wb.columns.push(col("A", Designation::X, "Distance", &xu, st.prof.iter().map(|p| num(p.0)).collect()));
        wb.columns.push(col("B", Designation::Y, what, &f.z_unit, st.prof.iter().map(|p| num(p.1)).collect()));
        wb.rows = st.prof.len();
        self.project.books.push(wb);
        let mut g = Graph::new(&self.next_name("Graph"));
        g.x_title = format!("Distance ({xu})");
        g.y_title = format!("{what} ({})", f.z_unit);
        g.legend = false;
        g.plots.push(DataPlot { book: name, ycol: "B".into(), kind: PlotKind::Line, color: 0, label: None, style: None, panel: 0 });
        if let Some(s) = &st.step {
            g.note = vec![format!("Step {} ± {} {} (levels split at {})", sig(s.height), sig(s.se), f.z_unit, sig(s.threshold))];
        }
        self.project.graphs.push(g);
        let gi = self.project.graphs.len() - 1;
        self.activate(Win::Graph(gi));
    }

    fn channel_report(&mut self, doc: &ImageDoc, st: &ImageUi) {
        let Some(rgb) = &doc.rgb else { return };
        let flake: Option<Vec<bool>> =
            (st.labels.len() == rgb.nx * rgb.ny && !st.grains.is_empty()).then(|| st.labels.iter().map(|&l| l != 0).collect());
        let mut t = vec![vec![
            "Channel".into(),
            "Mean (all)".into(),
            "SD (all)".into(),
            "Substrate (mode)".into(),
            "Flake mean".into(),
            "Flake contrast".into(),
        ]];
        for c in Channel::ALL {
            let f = rgb.channel(c);
            let s = fit::stats(&f.z);
            let sub = afm::histogram_mode(&f.z);
            let (fm, fc) = match &flake {
                Some(m) => {
                    let v: Vec<f64> = f.z.iter().zip(m).filter(|(_, m)| **m).map(|(z, _)| *z).collect();
                    let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
                    (num(mean), num((sub - mean) / sub))
                }
                None => ("find flakes first".into(), String::new()),
            };
            t.push(vec![c.name().into(), num(s.mean), num(s.sd), num(sub), fm, fc]);
        }
        t.push(vec![
            "Note".into(),
            "Contrast = (I_sub − I_flake) / I_sub per channel; the substrate is the most frequent value. Values depend on the light source, camera and substrate, so compare only within one setup.".into(),
        ]);
        self.report("Optical", format!("Colour channels · {}", doc.name), t);
    }

    fn classify(&mut self, doc: &ImageDoc, st: &mut ImageUi) {
        let classes = match afm::parse_classes(&st.classes) {
            Ok(c) if !c.is_empty() => c,
            Ok(_) => return self.message("Layer classes", "Enter contrast ranges from your own calibration, e.g. 0.05-0.12: 1L; 0.12-0.20: 2L"),
            Err(e) => return self.message("Layer classes", e),
        };
        let f = &doc.field;
        st.class_map = f.z.iter().map(|&z| classes.iter().position(|c| z >= c.lo && z < c.hi).map_or(0, |k| (k + 1) as u8)).collect();
        let a1 = f.dx * f.dx;
        let xu = unit_or_px(&f.xy_unit);
        let mut t = vec![vec!["Class".into(), format!("{} range", f.z_unit), "Pixels".into(), format!("Area ({xu}²)"), "Fraction".into()]];
        for (k, c) in classes.iter().enumerate() {
            let n = st.class_map.iter().filter(|&&m| m as usize == k + 1).count();
            t.push(vec![c.label.clone(), format!("{} – {}", num(c.lo), num(c.hi)), n.to_string(), num(n as f64 * a1), num(n as f64 / f.z.len() as f64)]);
        }
        t.push(vec!["Note".into(), "Ranges entered by you (no built-in calibration).".into()]);
        st.dirty = true;
        self.report("Optical", format!("Layer classes · {}", doc.name), t);
    }

    fn correlate(&mut self, doc: &ImageDoc) {
        let Some(ov) = &doc.overlay else { return };
        let Some(wb) = self.project.books.iter().find(|b| b.name == ov.book) else {
            return self.message("Correlation", format!("The workbook “{}” is gone.", ov.book));
        };
        let f = &doc.field;
        let pairs: Vec<(f64, f64, f64, f64)> = map_points(wb, &ov.zcol)
            .into_iter()
            .filter_map(|(x, y, z)| {
                let (u, v) = ov.place.apply(x, y);
                let h = f.sample(u / f.dx - 0.5, v / f.dx - 0.5)?;
                Some((x, y, z, h))
            })
            .collect();
        let zname = wb.find(&ov.zcol).map(|c| wb.columns[c].title()).unwrap_or_else(|| ov.zcol.clone());
        let Some(c) = afm::correlate(&pairs.iter().map(|p| (p.3, p.2)).collect::<Vec<_>>()) else {
            return self.message("Correlation", "Fewer than 3 map points fall on the image. Move or scale the map first.");
        };
        let what = if doc.kind == ImageKind::Afm { "height" } else { "value" };
        let name = self.unique_book(&format!("{} × {}", doc.name, ov.book));
        let mut out = Workbook::new(&name);
        out.columns.clear();
        out.columns.push(col("A", Designation::X, &format!("Image {what}"), &f.z_unit, pairs.iter().map(|p| num(p.3)).collect()));
        out.columns.push(col("B", Designation::Y, &zname, "", pairs.iter().map(|p| num(p.2)).collect()));
        out.columns.push(col("C", Designation::Y, "Map x", "", pairs.iter().map(|p| num(p.0)).collect()));
        out.columns.push(col("D", Designation::Y, "Map y", "", pairs.iter().map(|p| num(p.1)).collect()));
        out.rows = pairs.len();
        self.project.books.push(out);
        let mut g = Graph::new(&self.next_name("Graph"));
        g.x_title = format!("Image {what} ({})", f.z_unit);
        g.y_title = zname.clone();
        g.legend = false;
        g.plots.push(DataPlot { book: name.clone(), ycol: "B".into(), kind: PlotKind::Scatter, color: 0, label: None, style: None, panel: 0 });
        g.note = vec![format!("n = {}   Pearson r = {:.3}   Spearman ρ = {:.3}", c.n, c.pearson, c.spearman)];
        self.project.graphs.push(g);
        let p = &ov.place;
        let t = vec![
            vec!["Quantity".into(), "Value".into()],
            vec!["Image".into(), doc.name.clone()],
            vec!["Map".into(), format!("{} · {}", ov.book, zname)],
            vec!["Map points on the image".into(), c.n.to_string()],
            vec!["Pearson r".into(), format!("{:.4}", c.pearson)],
            vec!["Spearman ρ".into(), format!("{:.4}", c.spearman)],
            vec!["Line: map value = a + b · image value".into(), format!("a = {}, b = {}", sig(c.intercept), sig(c.slope))],
            vec![
                "Placement".into(),
                format!("offset ({}, {}), scale {}, rotation {}°, map y up: {}", sig(p.ox), sig(p.oy), sig(p.scale), sig(p.rot_deg), p.flip_y),
            ],
            vec!["Sampling".into(), "image value interpolated (bilinear) at each map point's centre; the laser spot size is not taken into account".into()],
            vec!["Pairs".into(), format!("workbook “{name}”")],
        ];
        self.report("Overlay", format!("Map ↔ image correlation · {}", doc.name), t);
    }

    // ------------------------------------------------------------ window

    pub(super) fn image_ui(&mut self, ui: &mut egui::Ui, i: usize) {
        let mut doc = std::mem::take(&mut self.project.images[i]);
        let mut st = self.images_ui.remove(&i).unwrap_or_default();
        if st.dx.is_empty() {
            st.dx = num(doc.field.dx);
            st.xy_unit = doc.field.xy_unit.clone();
            st.z_unit = doc.field.z_unit.clone();
        }
        let avail = ui.available_rect_before_wrap();
        let panel = Rect::from_min_size(avail.min, vec2(300.0f32.min(avail.width() * 0.4), avail.height()));
        let view = Rect::from_min_max(pos2(panel.right() + 12.0, avail.top()), avail.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(panel), |ui| {
            egui::ScrollArea::vertical().id_salt(("imgpanel", i)).auto_shrink([false, false]).show(ui, |ui| {
                self.image_panel(ui, &mut doc, &mut st);
            });
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(view), |ui| {
            self.image_view(ui, &mut doc, &mut st);
        });
        ui.allocate_rect(avail, Sense::hover());
        if i < self.project.images.len() {
            self.project.images[i] = doc;
        }
        self.images_ui.insert(i, st);
    }

    fn image_panel(&mut self, ui: &mut egui::Ui, doc: &mut ImageDoc, st: &mut ImageUi) {
        let head = |ui: &mut egui::Ui, t: &str| {
            ui.add_space(8.0);
            ui.label(RichText::new(t).size(11.0).color(c_muted()).strong());
        };
        ui.label(RichText::new(&doc.name).size(15.0).strong());
        let f = &doc.field;
        ui.label(
            RichText::new(format!(
                "{} · {} × {} px · {} {}/px",
                if doc.kind == ImageKind::Afm { "AFM height map" } else { "Optical image" },
                f.nx,
                f.ny,
                sig(f.dx),
                unit_or_px(&f.xy_unit)
            ))
            .color(c_muted())
            .size(12.0),
        );
        if !st.info.is_empty() {
            ui.label(RichText::new(&st.info).color(c_accent()).size(12.0));
        }

        head(ui, "VIEW");
        ui.horizontal(|ui| {
            if ui.selectable_label(st.view == ViewMode::Flat, "2D").clicked() {
                st.view = ViewMode::Flat;
            }
            if ui.selectable_label(st.view == ViewMode::Surface, "3D surface").clicked() {
                st.view = ViewMode::Surface;
            }
            if doc.rgb.is_some() && ui.selectable_label(st.show_photo, "Photo").on_hover_text("Show the photo instead of the analysed channel").clicked() {
                st.show_photo = !st.show_photo;
                st.dirty = true;
            }
        });
        let before = doc.palette;
        egui::ComboBox::from_id_salt("img-pal").selected_text(doc.palette.name()).show_ui(ui, |ui| {
            for p in Palette::ALL {
                ui.selectable_value(&mut doc.palette, p, p.name());
            }
        });
        if before != doc.palette {
            st.dirty = true;
        }
        if st.view == ViewMode::Surface {
            ui.add(egui::Slider::new(&mut st.exag, 0.1..=10.0).logarithmic(true).text("height ×"));
            ui.horizontal(|ui| {
                let mut yaw = (st.yaw.to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
                if ui.add(egui::DragValue::new(&mut yaw).range(-180.0..=180.0).speed(1.0).prefix("turn ").suffix("°")).changed() {
                    st.yaw = yaw.to_radians();
                }
                let mut pitch = st.pitch.to_degrees();
                if ui.add(egui::DragValue::new(&mut pitch).range(PITCH_MIN.to_degrees()..=PITCH_MAX.to_degrees()).speed(1.0).prefix("tilt ").suffix("°")).changed() {
                    st.pitch = pitch.to_radians();
                }
            });
            ui.horizontal(|ui| {
                for (name, yaw, pitch) in [("Default", 0.6f32, 0.9f32), ("Front", 0.0, 0.35), ("Side", std::f32::consts::FRAC_PI_2, 0.35), ("Top", 0.0, PITCH_MAX)] {
                    if ui.small_button(name).clicked() {
                        (st.yaw, st.pitch) = (yaw, pitch);
                    }
                }
            });
            ui.checkbox(&mut st.smooth, "Smooth surface")
                .on_hover_text("On: heights interpolated bicubically between the measured points and shaded smoothly.\nOff: the measured points as flat triangles (polygon view).");
            ui.label(RichText::new("Drag the surface to turn it. The export uses this view.").color(c_muted()).size(12.0));
        }

        head(ui, "SCALE BAR");
        if doc.field.dx > 0.0 && !doc.field.xy_unit.is_empty() && doc.field.xy_unit != "px" {
            ui.checkbox(&mut st.bar.show, "Show scale bar");
            ui.add_enabled_ui(st.bar.show, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Length");
                    ui.add(egui::TextEdit::singleline(&mut st.bar.length).desired_width(60.0).hint_text("auto"));
                    ui.label(&doc.field.xy_unit);
                });
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("img-bar-corner").selected_text(st.bar.corner.name()).show_ui(ui, |ui| {
                        for c in Corner::ALL {
                            ui.selectable_value(&mut st.bar.corner, c, c.name());
                        }
                    });
                    ui.selectable_value(&mut st.bar.white, true, "white");
                    ui.selectable_value(&mut st.bar.white, false, "black");
                });
            });
            if st.view == ViewMode::Surface {
                ui.label(RichText::new("In 3D the bar lies along the front edge of the base; left or right follows the corner.").color(c_muted()).size(12.0));
            }
        } else {
            ui.label(RichText::new("Needs a pixel size with a length unit (Calibration).").color(c_muted()).size(12.0));
        }

        head(ui, "EXPORT PICTURE");
        const SIZES: [(u32, u32); 4] = [(1920, 1080), (3000, 2000), (4000, 3000), (6000, 4000)];
        ui.horizontal(|ui| {
            let cur = if SIZES.contains(&(st.ex_w, st.ex_h)) { format!("{} × {}", st.ex_w, st.ex_h) } else { "custom".into() };
            egui::ComboBox::from_id_salt("img-ex-size").selected_text(cur).show_ui(ui, |ui| {
                for (w, h) in SIZES {
                    if ui.selectable_label((st.ex_w, st.ex_h) == (w, h), format!("{w} × {h}")).clicked() {
                        (st.ex_w, st.ex_h) = (w, h);
                    }
                }
            });
            ui.add(egui::DragValue::new(&mut st.ex_w).range(200..=12000).suffix(" px"));
            ui.label("×");
            ui.add(egui::DragValue::new(&mut st.ex_h).range(200..=12000).suffix(" px"));
        });
        ui.horizontal(|ui| {
            ui.label("Background");
            egui::ComboBox::from_id_salt("img-ex-bg").selected_text(st.ex_bg.name()).show_ui(ui, |ui| {
                for b in Background::ALL {
                    ui.selectable_value(&mut st.ex_bg, b, b.name());
                }
            });
            ui.checkbox(&mut st.ex_cbar, "colour bar");
        });
        let what = if st.view == ViewMode::Surface { "Export 3D view as PNG…" } else { "Export 2D map as PNG…" };
        if ui.button(what).on_hover_text("Drawn again at the chosen size, not a screen grab. Uses the current palette, turn, tilt, height × and smoothing.").clicked() {
            let dlg = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name(format!("{}{}.png", doc.name, if st.view == ViewMode::Surface { "_3d" } else { "" }));
            if let Some(mut path) = dlg.save_file() {
                if path.extension().is_none() {
                    path.set_extension("png");
                }
                self.export_image(doc, st, &path);
            }
        }

        head(ui, "CALIBRATION (entered by you)");
        egui::Grid::new("img-cal").num_columns(3).spacing([6.0, 4.0]).show(ui, |ui| {
            ui.label("Pixel size");
            ui.add(egui::TextEdit::singleline(&mut st.dx).desired_width(70.0));
            ui.add(egui::TextEdit::singleline(&mut st.xy_unit).desired_width(40.0).hint_text("µm"));
            ui.end_row();
            ui.label("Values ×");
            ui.add(egui::TextEdit::singleline(&mut st.zscale).desired_width(70.0));
            ui.add(egui::TextEdit::singleline(&mut st.z_unit).desired_width(40.0).hint_text("nm"));
            ui.end_row();
        });
        if ui.button("Apply calibration").clicked() {
            match (data::parse_num(&st.dx), data::parse_num(&st.zscale)) {
                (Some(dx), Some(k)) if dx > 0.0 && k != 0.0 => {
                    for f in [&mut doc.raw, &mut doc.field] {
                        f.dx = dx;
                        f.xy_unit = st.xy_unit.trim().to_string();
                        if k != 1.0 {
                            f.z.iter_mut().for_each(|z| *z *= k);
                        }
                        f.z_unit = st.z_unit.trim().to_string();
                    }
                    doc.history.push(format!("Calibration: {} {}/px, values × {}", num(dx), st.xy_unit.trim(), num(k)));
                    st.zscale = "1".into();
                    self.make_profile(doc, st);
                    st.dirty = true;
                }
                _ => self.message("Calibration", "Enter a positive pixel size and a non-zero factor."),
            }
        }

        if doc.kind == ImageKind::Afm {
            head(ui, "LEVELLING AND BACKGROUND");
            ui.horizontal(|ui| {
                ui.label("Order");
                ui.add(egui::DragValue::new(&mut st.order).range(1..=3));
                if ui.button("Subtract background").on_hover_text("Order 1 = plane, 2–3 = polynomial background").clicked() {
                    self.level_plane(doc, st);
                    self.make_profile(doc, st);
                }
            });
            ui.checkbox(&mut st.exclude_grains, "Fit only outside found grains / flakes");
            ui.horizontal(|ui| {
                if ui.button("Line level (median)").clicked() {
                    self.level_lines(doc, st, LineLevel::Median);
                    self.make_profile(doc, st);
                }
                if ui.button("Line level (linear)").clicked() {
                    self.level_lines(doc, st, LineLevel::Linear);
                    self.make_profile(doc, st);
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Lowest point = 0").on_hover_text("Shifts all heights so the lowest pixel is 0").clicked() {
                    afm::zero_lowest(&mut doc.field);
                    doc.history.push("Lowest point set to 0".into());
                    st.dirty = true;
                    self.make_profile(doc, st);
                }
                if ui
                    .button("Substrate = 0")
                    .on_hover_text("Shifts all heights so the substrate is 0: the median outside found grains, or of the pixels below the Otsu threshold")
                    .clicked()
                {
                    let mask = Self::grain_mask(st, doc.field.z.len()).unwrap_or_else(|| {
                        let t = afm::otsu_robust(&doc.field.z);
                        doc.field.z.iter().map(|&v| v <= t).collect()
                    });
                    afm::zero_to(&mut doc.field, Some(&mask));
                    doc.history.push("Substrate set to 0".into());
                    st.dirty = true;
                    self.make_profile(doc, st);
                }
            });
        } else {
            head(ui, "COLOUR CHANNELS AND CONTRAST");
            ui.horizontal(|ui| {
                for c in Channel::ALL {
                    if ui.selectable_label(st.channel == c && !st.show_photo && doc.field.z_unit == "intensity", c.name()).clicked() {
                        st.channel = c;
                        self.set_channel(doc, st);
                        self.make_profile(doc, st);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Substrate I");
                ui.add(egui::TextEdit::singleline(&mut st.substrate).desired_width(60.0).hint_text("auto"));
                if ui.button("Contrast").on_hover_text("C = (I_sub − I) / I_sub; empty substrate = a smooth background fitted to the substrate (corrects vignetting)").clicked() {
                    self.optical_contrast(doc, st);
                    self.make_profile(doc, st);
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Edges (Sobel)").on_hover_text("Shows flake boundaries as the gradient magnitude").clicked() {
                    doc.field = afm::sobel(&doc.field);
                    doc.history.push("Sobel edges".into());
                    st.show_photo = false;
                    st.dirty = true;
                    self.make_profile(doc, st);
                }
                if ui.button("Channel table").clicked() {
                    self.channel_report(doc, st);
                }
            });
        }
        if ui.button("Reset to the imported data").clicked() {
            let (dx, xu) = (doc.field.dx, doc.field.xy_unit.clone());
            doc.field = doc.raw.clone();
            doc.field.dx = dx;
            doc.field.xy_unit = xu;
            doc.history.clear();
            st.labels.clear();
            st.edge.clear();
            st.grains.clear();
            st.class_map.clear();
            st.info.clear();
            st.show_photo = doc.rgb.is_some();
            self.make_profile(doc, st);
            st.dirty = true;
        }

        head(ui, if doc.kind == ImageKind::Afm { "GRAINS, PARTICLES AND FLAKES" } else { "FLAKE SEGMENTATION" });
        ui.horizontal(|ui| {
            ui.label("Threshold");
            ui.add(egui::TextEdit::singleline(&mut st.thr).desired_width(64.0).hint_text("Otsu"));
            if ui.small_button("Otsu").on_hover_text("Automatic threshold (Otsu)").clicked() {
                st.thr.clear();
            }
        });
        ui.horizontal(|ui| {
            ui.radio_value(&mut st.above, true, "above");
            ui.radio_value(&mut st.above, false, "below");
            ui.label("min px");
            ui.add(egui::DragValue::new(&mut st.min_px).range(1..=100000));
        });
        ui.horizontal(|ui| {
            if ui.button("Find grains / flakes").clicked() {
                self.find_grains(doc, st);
            }
            if ui.button("Table").clicked() {
                self.grains_report(doc, st);
            }
        });
        if doc.kind == ImageKind::Afm {
            head(ui, "ROUGHNESS AND THICKNESS");
            if ui.button("Roughness Ra, Rq, Rz …").clicked() {
                self.roughness_report(doc, st);
            }
            ui.horizontal(|ui| {
                ui.label("Layer thickness");
                ui.add(egui::TextEdit::singleline(&mut st.layer).desired_width(56.0).hint_text("none"));
                ui.label(&doc.field.z_unit);
            });
            ui.horizontal(|ui| {
                ui.label("Edge gap px");
                ui.add(egui::DragValue::new(&mut st.gap).range(0..=50));
                if ui.button("Flake thickness").clicked() {
                    self.thickness(doc, st, true);
                }
            });
        } else {
            head(ui, "LAYER CLASSES (your contrast calibration)");
            ui.add(egui::TextEdit::multiline(&mut st.classes).desired_rows(2).desired_width(f32::INFINITY).hint_text("0.05-0.12: 1L; 0.12-0.20: 2L"));
            if ui.button("Classify by contrast").clicked() {
                self.classify(doc, st);
            }
        }

        head(ui, "PROFILE AND STEP HEIGHT");
        ui.label(RichText::new("Drag a line across the image.").color(c_muted()).size(12.0));
        if ui.checkbox(&mut st.trace_zero, "Trace: lowest point = 0").on_hover_text("Shifts the height trace so its lowest point is 0").changed() {
            self.make_profile(doc, st);
        }
        if let Some(s) = &st.step {
            ui.label(format!("Step {} ± {} {}  ({} / {} points)", sig(s.height), sig(s.se), doc.field.z_unit, s.n_low, s.n_high));
        } else if !st.prof.is_empty() {
            ui.label(format!("No step: no second level holds {} % of the profile (spikes are not a step)", afm::STEP_MIN_FRACTION * 100.0));
        }
        if ui.button("Profile → workbook and graph").clicked() {
            self.profile_out(doc, st);
        }

        head(ui, "RAMAN / PL MAP OVERLAY");
        let books: Vec<(String, Vec<String>)> =
            self.project.books.iter().map(|b| (b.name.clone(), map_columns(b))).filter(|(_, c)| !c.is_empty()).collect();
        if books.is_empty() {
            ui.label(RichText::new("No map in the project yet: run LA(M) maps or a map fit, or import an X, Y, value table.").color(c_muted()).size(12.0));
        } else if doc.overlay.is_none() && ui.button("Lay a map over this image").clicked() {
            let (b, c) = (&books[0].0, &books[0].1[0]);
            let pts = map_points(self.project.books.iter().find(|x| &x.name == b).unwrap(), c);
            doc.overlay = Some(Overlay {
                book: b.clone(),
                zcol: c.clone(),
                opacity: OVERLAY_OPACITY,
                place: centred(&pts, &doc.field),
                palette: Palette::Cividis,
                show: true,
            });
        }
        let mut drop = false;
        let mut run = false;
        let unit = unit_or_px(&doc.field.xy_unit);
        if let Some(ov) = &mut doc.overlay {
            ui.checkbox(&mut ov.show, "Show the map");
            egui::ComboBox::from_id_salt("ov-book").selected_text(format!("{} · {}", ov.book, ov.zcol)).width(250.0).show_ui(ui, |ui| {
                for (b, cols) in &books {
                    for c in cols {
                        if ui.selectable_label(&ov.book == b && &ov.zcol == c, format!("{b} · {c}")).clicked() {
                            ov.book = b.clone();
                            ov.zcol = c.clone();
                        }
                    }
                }
            });
            ui.add(egui::Slider::new(&mut ov.opacity, 0.0..=1.0).text("opacity"));
            egui::ComboBox::from_id_salt("ov-pal").selected_text(ov.palette.name()).show_ui(ui, |ui| {
                for p in Palette::ALL {
                    ui.selectable_value(&mut ov.palette, p, p.name());
                }
            });
            egui::Grid::new("ov-place").num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
                ui.label(format!("Offset x ({unit})"));
                ui.add(egui::DragValue::new(&mut ov.place.ox).speed(0.05));
                ui.end_row();
                ui.label(format!("Offset y ({unit})"));
                ui.add(egui::DragValue::new(&mut ov.place.oy).speed(0.05));
                ui.end_row();
                ui.label("Scale (image / map unit)");
                ui.add(egui::DragValue::new(&mut ov.place.scale).speed(0.005).range(1e-6..=1e6));
                ui.end_row();
                ui.label("Rotation (°)");
                ui.add(egui::DragValue::new(&mut ov.place.rot_deg).speed(0.2));
                ui.end_row();
            });
            ui.checkbox(&mut ov.place.flip_y, "Map Y axis points up");
            ui.label(RichText::new("Control points: map x, map y → image x, image y (≥ 2, one per line)").color(c_muted()).size(12.0));
            ui.add(egui::TextEdit::multiline(&mut st.points).desired_rows(2).desired_width(f32::INFINITY).hint_text("0 0 → 4.2 3.1\n20 0 → 24.0 3.4"));
            ui.horizontal(|ui| {
                if ui.button("Fit placement").on_hover_text("Offset, scale and rotation that match the points best (least squares)").clicked() {
                    match parse_points(&st.points).and_then(|p| {
                        Placement::from_points(&p, ov.place.flip_y).ok_or_else(|| "The points do not fix a placement (enter at least two different ones).".to_string())
                    }) {
                        Ok(p) => ov.place = p,
                        Err(e) => st.info = e,
                    }
                }
                if ui.button("Correlate").on_hover_text("Map value against the image value under each map point").clicked() {
                    run = true;
                }
                if ui.button("Remove").clicked() {
                    drop = true;
                }
            });
        }
        if drop {
            doc.overlay = None;
        }
        if run {
            self.correlate(doc);
        }
        if !doc.history.is_empty() {
            head(ui, "STEPS APPLIED");
            for h in &doc.history {
                ui.label(RichText::new(format!("• {h}")).size(12.0).color(c_muted()));
            }
        }
    }

    fn texture(&self, ctx: &egui::Context, doc: &ImageDoc, st: &mut ImageUi) {
        if !st.dirty && st.tex.is_some() {
            return;
        }
        let px = Self::image_pixels(doc, st);
        let img = ColorImage::new([doc.field.nx, doc.field.ny], px);
        st.tex = Some(ctx.load_texture(format!("img-{}", doc.name), img, egui::TextureOptions::NEAREST));
        st.dirty = false;
    }

    /// The colours of the 2D view: photo or palette, with grain classes and edges on top.
    fn image_pixels(doc: &ImageDoc, st: &ImageUi) -> Vec<Color32> {
        let f = &doc.field;
        let (lo, hi) = f.range();
        let span = if hi > lo { hi - lo } else { 1.0 };
        let mut px: Vec<Color32> = match (&doc.rgb, st.show_photo) {
            (Some(rgb), true) => rgb.px.chunks_exact(3).map(|p| Color32::from_rgb(p[0], p[1], p[2])).collect(),
            _ => f.z.iter().map(|&z| if z.is_finite() { graph::palette_color(doc.palette, (z - lo) / span) } else { Color32::TRANSPARENT }).collect(),
        };
        if st.class_map.len() == px.len() {
            for (p, &k) in px.iter_mut().zip(&st.class_map) {
                if k > 0 {
                    let c = CLASS_COLORS[(k as usize - 1) % CLASS_COLORS.len()];
                    *p = Color32::from_rgb(
                        ((p.r() as u16 + c.r() as u16) / 2) as u8,
                        ((p.g() as u16 + c.g() as u16) / 2) as u8,
                        ((p.b() as u16 + c.b() as u16) / 2) as u8,
                    );
                }
            }
        }
        if st.edge.len() == px.len() {
            for (p, &e) in px.iter_mut().zip(&st.edge) {
                if e {
                    *p = Color32::from_rgb(0x2E, 0xE6, 0xA0);
                }
            }
        }
        px
    }

    fn export_options(st: &ImageUi) -> Export {
        Export { width: st.ex_w.clamp(200, 12000), height: st.ex_h.clamp(200, 12000), background: st.ex_bg, colorbar: st.ex_cbar, scale: st.bar.clone() }
    }

    /// Draw the current view again at the export size and save it as PNG.
    fn export_image(&mut self, doc: &ImageDoc, st: &ImageUi, path: &std::path::Path) {
        let ex = Self::export_options(st);
        let photo = doc.rgb.is_some() && st.show_photo;
        let img = if st.view == ViewMode::Surface {
            afm_render::render_3d(&doc.field, doc.palette, st.yaw as f64, st.pitch as f64, st.exag as f64, st.smooth, &ex)
        } else {
            afm_render::render_2d(&Self::image_pixels(doc, st), &doc.field, doc.palette, ex.colorbar && !photo, &ex)
        };
        match img.save(path) {
            Ok(()) => self.status = format!("Exported {} ({} × {} px)", path.display(), ex.width, ex.height),
            Err(e) => self.message("Export picture", format!("Could not write {}: {e}", path.display())),
        }
    }

    /// Command line: `--export-afm PATH` writes the open image's current view.
    pub(super) fn image_export_auto(&mut self, path: &str) {
        let Some(i) = (match self.active {
            Some(Win::Image(i)) => Some(i),
            _ => (!self.project.images.is_empty()).then_some(0),
        }) else {
            return;
        };
        let doc = self.project.images[i].clone();
        let st = self.images_ui.remove(&i).unwrap_or_default();
        self.export_image(&doc, &st, std::path::Path::new(path));
        self.images_ui.insert(i, st);
    }

    fn image_view(&mut self, ui: &mut egui::Ui, doc: &mut ImageDoc, st: &mut ImageUi) {
        let full = ui.available_rect_before_wrap();
        if doc.field.nx == 0 || doc.field.ny == 0 {
            return;
        }
        let prof_h = if st.prof.is_empty() || st.view == ViewMode::Surface { 0.0 } else { (full.height() * 0.3).clamp(120.0, 220.0) };
        let area = Rect::from_min_max(full.min, pos2(full.right() - 80.0, full.bottom() - prof_h - if prof_h > 0.0 { 10.0 } else { 0.0 }));
        let painter = ui.painter_at(full);
        // colour bar
        if !(doc.rgb.is_some() && st.show_photo) {
            let f = &doc.field;
            let (lo, hi) = f.range();
            let bar = Rect::from_min_max(pos2(area.right() + 14.0, area.top() + 24.0), pos2(area.right() + 28.0, area.bottom() - 20.0));
            let n = 64;
            for k in 0..n {
                let t0 = k as f32 / n as f32;
                let r = Rect::from_min_max(
                    pos2(bar.left(), bar.bottom() - (t0 + 1.0 / n as f32) * bar.height()),
                    pos2(bar.right(), bar.bottom() - t0 * bar.height()),
                );
                painter.rect_filled(r, 0.0, graph::palette_color(doc.palette, t0 as f64 + 0.5 / n as f64));
            }
            painter.rect_stroke(bar, 0.0, Stroke::new(1.0, c_border()), StrokeKind::Outside);
            let fnt = FontId::proportional(11.5);
            painter.text(bar.right_top() + vec2(4.0, 0.0), Align2::LEFT_CENTER, sig(hi), fnt.clone(), c_text());
            painter.text(bar.right_bottom() + vec2(4.0, 0.0), Align2::LEFT_CENTER, sig(lo), fnt.clone(), c_text());
            painter.text(bar.center_top() - vec2(0.0, 14.0), Align2::CENTER_CENTER, &f.z_unit, fnt, c_muted());
        }

        if st.view == ViewMode::Surface {
            self.surface(ui, area, doc, st);
            return;
        }
        self.texture(ui.ctx(), doc, st);
        let f = &doc.field;
        let img = fit_aspect(area, f.nx as f32 / f.ny as f32);
        let resp = ui.interact(img, ui.scope_id().with("img-area"), Sense::click_and_drag());
        if let Some(t) = &st.tex {
            painter.image(t.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        painter.rect_stroke(img, 0.0, Stroke::new(1.0, c_border()), StrokeKind::Outside);
        let sx = img.width() / f.nx as f32;
        // pixel coordinates (centres at integers) <-> screen
        let to_scr = |p: Pos2| img.min + vec2((p.x + 0.5) * sx, (p.y + 0.5) * sx);
        let to_px = |s: Pos2| pos2((s.x - img.min.x) / sx - 0.5, (s.y - img.min.y) / sx - 0.5);

        // scale bar: a round length near a fifth of the width
        if let Some(len) = st.bar.length_for(f).filter(|_| st.bar.show) {
            let w = (len / f.dx) as f32 * sx;
            let x = if st.bar.corner.right() { img.right() - 14.0 - w } else { img.left() + 14.0 };
            let y = if st.bar.corner.top() { img.top() + 30.0 } else { img.bottom() - 16.0 };
            let a = pos2(x, y);
            let (c, o) = if st.bar.white { (Color32::WHITE, Color32::BLACK) } else { (Color32::BLACK, Color32::WHITE) };
            painter.line_segment([a, a + vec2(w, 0.0)], Stroke::new(5.0, o));
            painter.line_segment([a, a + vec2(w, 0.0)], Stroke::new(3.0, c));
            painter.text(a + vec2(w / 2.0, -6.0), Align2::CENTER_BOTTOM, afm_render::ScaleBar::label(len, f), FontId::proportional(12.0), c);
        }

        // Raman / PL map overlay: one rotated cell per map point
        if let Some(ov) = doc.overlay.as_ref().filter(|o| o.show) {
            if let Some(wb) = self.project.books.iter().find(|b| b.name == ov.book) {
                let pts = map_points(wb, &ov.zcol);
                let (zlo, zhi) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p.2), a.1.max(p.2)));
                let (hx, hy) = (step_of(pts.iter().map(|p| p.0)) / 2.0, step_of(pts.iter().map(|p| p.1)) / 2.0);
                let alpha = (ov.opacity.clamp(0.0, 1.0) * 255.0) as u8;
                let mut mesh = egui::Mesh::default();
                for &(x, y, z) in &pts {
                    let c = graph::palette_color(ov.palette, if zhi > zlo { (z - zlo) / (zhi - zlo) } else { 0.5 });
                    let c = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha);
                    let base = mesh.vertices.len() as u32;
                    for (ddx, ddy) in [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)] {
                        let (u, v) = ov.place.apply(x + ddx, y + ddy);
                        mesh.colored_vertex(to_scr(pos2((u / f.dx) as f32 - 0.5, (v / f.dx) as f32 - 0.5)), c);
                    }
                    mesh.add_triangle(base, base + 1, base + 2);
                    mesh.add_triangle(base, base + 2, base + 3);
                }
                ui.painter_at(img).add(egui::Shape::mesh(mesh));
                let zt = wb.find(&ov.zcol).map(|c| wb.columns[c].title()).unwrap_or_default();
                let label = format!("map: {zt}  {} … {}", sig(zlo), sig(zhi));
                let pos = img.right_top() + vec2(-6.0, 6.0);
                let g = painter.layout_no_wrap(label, FontId::proportional(12.0), Color32::WHITE);
                let r = Rect::from_min_size(pos - vec2(g.size().x, 0.0), g.size()).expand(3.0);
                painter.rect_filled(r, 3.0, Color32::from_black_alpha(150));
                painter.galley(r.min + vec2(3.0, 3.0), g, Color32::WHITE);
            }
        }

        // profile line: drag to draw
        if resp.drag_started() {
            st.drag = resp.interact_pointer_pos().map(to_px);
        }
        if let (Some(a), Some(p)) = (st.drag, resp.interact_pointer_pos()) {
            if resp.dragged() {
                st.line = Some((a, to_px(p)));
            }
        }
        if resp.drag_stopped() {
            st.drag = None;
            self.make_profile(doc, st);
        }
        if let Some((a, b)) = st.line {
            painter.line_segment([to_scr(a), to_scr(b)], Stroke::new(3.0, Color32::from_black_alpha(160)));
            painter.line_segment([to_scr(a), to_scr(b)], Stroke::new(1.6, Color32::WHITE));
            painter.circle_filled(to_scr(a), 4.0, c_accent());
            painter.circle_filled(to_scr(b), 4.0, Color32::WHITE);
        }
        if let Some(p) = resp.hover_pos() {
            let q = to_px(p);
            let f = &doc.field;
            if let Some(z) = f.sample(q.x as f64, q.y as f64) {
                self.status = format!(
                    "{}    x = {} {}    y = {} {}    value = {} {}",
                    doc.name,
                    sig((q.x as f64 + 0.5) * f.dx),
                    f.xy_unit,
                    sig((q.y as f64 + 0.5) * f.dx),
                    f.xy_unit,
                    sig(z),
                    f.z_unit
                );
            }
        }

        if prof_h > 0.0 {
            let r = Rect::from_min_max(pos2(full.left(), full.bottom() - prof_h), full.max);
            Self::profile_chart(ui, r, doc, st);
        }
    }

    fn profile_chart(ui: &egui::Ui, r: Rect, doc: &ImageDoc, st: &ImageUi) {
        let p = ui.painter_at(r);
        p.rect_filled(r, 8.0, c_sidebar());
        let fr = Rect::from_min_max(r.min + vec2(64.0, 12.0), r.max - vec2(16.0, 30.0));
        let (x0, x1) = (st.prof.first().map_or(0.0, |q| q.0), st.prof.last().map_or(1.0, |q| q.0));
        let (mut y0, mut y1) = st.prof.iter().filter(|q| q.1.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |a, q| (a.0.min(q.1), a.1.max(q.1)));
        if !(y1 > y0) {
            y0 = if y0.is_finite() { y0 } else { 0.0 };
            y1 = y0 + 1.0;
        }
        let pad = (y1 - y0) * 0.08;
        y0 -= pad;
        y1 += pad;
        let sx = |x: f64| fr.left() + ((x - x0) / (x1 - x0).max(1e-300)) as f32 * fr.width();
        let sy = |y: f64| fr.bottom() - ((y - y0) / (y1 - y0)) as f32 * fr.height();
        p.rect_stroke(fr, 0.0, Stroke::new(1.0, c_border()), StrokeKind::Inside);
        if let Some(s) = &st.step {
            for (v, c) in [(s.low, Color32::from_rgb(0x22, 0xB5, 0x73)), (s.high, Color32::from_rgb(0xF5, 0xA6, 0x23))] {
                p.line_segment([pos2(fr.left(), sy(v)), pos2(fr.right(), sy(v))], Stroke::new(1.2, c));
            }
            p.text(
                fr.right_top() + vec2(-6.0, 4.0),
                Align2::RIGHT_TOP,
                format!("step {} ± {} {}", sig(s.height), sig(s.se), doc.field.z_unit),
                FontId::proportional(12.5),
                c_text(),
            );
        }
        let pts: Vec<Pos2> = st.prof.iter().filter(|q| q.1.is_finite()).map(|q| pos2(sx(q.0), sy(q.1))).collect();
        p.add(egui::Shape::line(pts, Stroke::new(1.6, c_accent())));
        let fnt = FontId::proportional(11.5);
        let f = &doc.field;
        p.text(pos2(fr.left() - 6.0, fr.top()), Align2::RIGHT_TOP, sig(y1), fnt.clone(), c_muted());
        p.text(pos2(fr.left() - 6.0, fr.bottom()), Align2::RIGHT_BOTTOM, sig(y0), fnt.clone(), c_muted());
        p.text(pos2(fr.left(), fr.bottom() + 4.0), Align2::LEFT_TOP, sig(x0), fnt.clone(), c_muted());
        p.text(
            pos2(fr.center().x, fr.bottom() + 4.0),
            Align2::CENTER_TOP,
            format!("distance ({})   ·   value ({})", unit_or_px(&f.xy_unit), f.z_unit),
            fnt.clone(),
            c_muted(),
        );
        p.text(pos2(fr.right(), fr.bottom() + 4.0), Align2::RIGHT_TOP, sig(x1), fnt, c_muted());
    }

    /// 3-D surface: a decimated mesh, turned by dragging, drawn back to front with simple shading.
    fn surface(&mut self, ui: &mut egui::Ui, area: Rect, doc: &ImageDoc, st: &mut ImageUi) {
        let resp = ui.interact(area, ui.scope_id().with("surf"), Sense::drag());
        if resp.dragged() {
            let d = resp.drag_delta();
            st.yaw += d.x * 0.01;
            st.pitch = (st.pitch + d.y * 0.01).clamp(PITCH_MIN, PITCH_MAX);
        }
        let f = &doc.field;
        if f.nx < 2 || f.ny < 2 {
            return;
        }
        // grid positions in pixels: every step-th measured point, or a finer bicubic grid
        let (gx, gy) = if st.smooth {
            let k = MESH_SIDE_SMOOTH as f64 / f.nx.max(f.ny) as f64;
            (((f.nx as f64 * k).round() as usize).max(2), ((f.ny as f64 * k).round() as usize).max(2))
        } else {
            let step = (f.nx.max(f.ny) as f64 / MESH_SIDE as f64).ceil().max(1.0) as usize;
            ((f.nx - 1) / step + 1, (f.ny - 1) / step + 1)
        };
        if gx < 2 || gy < 2 {
            return;
        }
        let (sx, sy) = ((f.nx - 1) as f64 / (gx - 1) as f64, (f.ny - 1) as f64 / (gy - 1) as f64);
        let (lo, hi) = f.range();
        let span = if hi > lo { hi - lo } else { 1.0 };
        let pr = afm_render::Proj::new(f, st.yaw as f64, st.pitch as f64, st.exag as f64);
        let m = f.nx.max(f.ny) as f64;
        // (screen x, screen y, nearness, colour position, projected height)
        let mut pts = Vec::with_capacity(gx * gy);
        for j in 0..gy {
            for i in 0..gx {
                let (x, y) = ((i as f64 * sx).min((f.nx - 1) as f64), (j as f64 * sy).min((f.ny - 1) as f64));
                let z = if st.smooth { afm_render::bicubic(f, x, y) } else { f.at(x.round() as usize, y.round() as usize) };
                let wz = pr.wz(z);
                let (a, b, near) = pr.at(x, y, wz);
                pts.push((a, b, near, if z.is_finite() { ((z - lo) / span).clamp(0.0, 1.0) } else { 0.0 }, wz));
            }
        }
        // fit the surface and its base corners, as the export does
        let (mut ax, mut bx, mut ay, mut by) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        let corners = [(0.0, 0.0), ((f.nx - 1) as f64, 0.0), (0.0, (f.ny - 1) as f64), ((f.nx - 1) as f64, (f.ny - 1) as f64)];
        for (a, b) in pts.iter().map(|p| (p.0, p.1)).chain(corners.iter().map(|c| {
            let p = pr.at(c.0, c.1, 0.0);
            (p.0, p.1)
        })) {
            ax = ax.min(a);
            bx = bx.max(a);
            ay = ay.min(b);
            by = by.max(b);
        }
        let s = (0.92 * area.width() as f64 / (bx - ax).max(1e-9)).min(0.92 * area.height() as f64 / (by - ay).max(1e-9));
        let c = area.center();
        let scr = |p: &(f64, f64, f64, f64, f64)| pos2(c.x + ((p.0 - (ax + bx) / 2.0) * s) as f32, c.y + ((p.1 - (ay + by) / 2.0) * s) as f32);
        let (cu, cv) = (sx / m, sy / m);
        // slope shading, light from the upper left
        let shade = |gzx: f64, gzy: f64| (0.75 + 0.25 * (-(gzx + gzy) / (1.0 + gzx * gzx + gzy * gzy).sqrt())).clamp(0.45, 1.0);
        let tint = |t: f64, sh: f64| {
            let col = graph::palette_color(doc.palette, t);
            Color32::from_rgb((col.r() as f64 * sh) as u8, (col.g() as f64 * sh) as u8, (col.b() as f64 * sh) as u8)
        };
        // smooth: one colour per grid point from its central-difference slope
        let vcol: Vec<Color32> = if st.smooth {
            (0..gx * gy)
                .map(|k| {
                    let (i, j) = (k % gx, k / gx);
                    let (i0, i1, j0, j1) = (i.saturating_sub(1), (i + 1).min(gx - 1), j.saturating_sub(1), (j + 1).min(gy - 1));
                    let gzx = (pts[j * gx + i1].4 - pts[j * gx + i0].4) / ((i1 - i0).max(1) as f64 * cu);
                    let gzy = (pts[j1 * gx + i].4 - pts[j0 * gx + i].4) / ((j1 - j0).max(1) as f64 * cv);
                    tint(pts[k].3, shade(gzx, gzy))
                })
                .collect()
        } else {
            vec![]
        };
        let mut tris = vec![];
        for j in 0..gy - 1 {
            for i in 0..gx - 1 {
                let k = j * gx + i;
                for t in [[k, k + 1, k + gx + 1], [k, k + gx + 1, k + gx]] {
                    let near = (pts[t[0]].2 + pts[t[1]].2 + pts[t[2]].2) / 3.0;
                    tris.push((near, t));
                }
            }
        }
        tris.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut mesh = egui::Mesh::default();
        for (_, t) in tris {
            let (p0, p1, p2) = (&pts[t[0]], &pts[t[1]], &pts[t[2]]);
            let base = mesh.vertices.len() as u32;
            if st.smooth {
                for k in t {
                    mesh.colored_vertex(scr(&pts[k]), vcol[k]);
                }
            } else {
                let (gzx, gzy) = ((p1.4 - p0.4) / cu, (p2.4 - p1.4) / cv);
                let col = tint((p0.3 + p1.3 + p2.3) / 3.0, shade(gzx, gzy));
                for p in [p0, p1, p2] {
                    mesh.colored_vertex(scr(p), col);
                }
            }
            mesh.add_triangle(base, base + 1, base + 2);
        }
        ui.painter_at(area).add(egui::Shape::mesh(mesh));
        if let Some(len) = st.bar.length_for(f).filter(|_| st.bar.show) {
            let (a, b) = pr.bar(f, len / f.dx, st.bar.corner.right());
            let to = |p: (f64, f64)| scr(&(p.0, p.1, 0.0, 0.0, 0.0)) + vec2(0.0, 12.0);
            let (a, b) = (to(a), to(b));
            let fg = c_text();
            painter_line(ui, a, b, fg);
            ui.painter().text(pos2((a.x + b.x) / 2.0, a.y.max(b.y) + 6.0), Align2::CENTER_TOP, afm_render::ScaleBar::label(len, f), FontId::proportional(12.0), fg);
        }
        ui.painter().text(
            area.left_top() + vec2(6.0, 4.0),
            Align2::LEFT_TOP,
            format!("height × {:.1} (shape only; read numbers from 2D, profiles and tables)", st.exag),
            FontId::proportional(12.0),
            c_muted(),
        );
    }
}

fn painter_line(ui: &egui::Ui, a: Pos2, b: Pos2, c: Color32) {
    let p = ui.painter();
    p.line_segment([a, b], Stroke::new(3.0, c));
    let n = vec2(0.0, 5.0);
    p.line_segment([a - n, a + n], Stroke::new(1.5, c));
    p.line_segment([b - n, b + n], Stroke::new(1.5, c));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_points_parse() {
        let p = parse_points("0 0 → 4.2 3.1\n20, 0 -> 24 3.4").unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[1], ((20.0, 0.0), (24.0, 3.4)));
        assert!(parse_points("1 2 3").is_err());
    }

    #[test]
    fn map_spacing() {
        assert!((step_of([0.0, 0.5, 1.0, 0.5, 1.5].into_iter()) - 0.5).abs() < 1e-12);
    }
}

fn grid_dims_ok(nx: usize, ny: usize) -> Result<(usize, usize), String> {
    crate::engine::afm::grid_dims(nx as f64, ny as f64)
}
