//! Analysis ▸ Advanced Spectral Fitting: the fitting engine (engine/) behind a dialog.
//! Preprocessing → baseline → multi-peak fit (per spectrum or global) runs on a background thread
//! with progress and cancel; results land in workbooks, graphs (fit + residual panels) and a report
//! that carries the settings JSON and engine version so the run can be repeated.

use super::*;
use crate::data::Column;
use crate::engine::baseline::Baseline;
use crate::engine::fitting::{Ctl, FitOptions, ModelSpec, ParamSpec, PeakSpec, Tie, Weighting, detect_peaks};
use crate::engine::peaks::PeakShape;
use crate::engine::pipeline::{self, RunOutput, Settings};
use crate::engine::preprocess::{Normalize, Preprocess};
use crate::graph::{Component, Label};
use super::mapfit_ui::{MapOpts, MapSrc};
use crate::engine::xps::{self, Orbital};
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

const COLORS: [u32; 8] = [0x0072B2, 0xD55E00, 0x009E73, 0xCC79A7, 0xE69F00, 0x56B4E9, 0xF0E442, 0x000000];
/// Spectra drawn in the fit gallery; the numbers of every spectrum are in the workbooks.
const GALLERY_MAX: usize = 24;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum TieSel {
    Free,
    Fixed,
    Shared,
    /// Same parameter of peak `peak` (0-based) × factor + offset.
    Link { peak: usize, factor: f64, offset: f64 },
}

#[derive(Clone)]
pub(super) struct PeakRow {
    label: String,
    shape: PeakShape,
    centre: f64,
    height: f64,
    fwhm: f64,
    /// Ties of area, centre, width, extra (η / asymmetry / Lorentz width / Fano a).
    ties: [TieSel; 4],
}

pub(super) struct AdvFit {
    books: Vec<bool>,
    crop: Option<(f64, f64)>,
    spikes: Option<(f64, usize)>,
    smooth: Option<(usize, usize)>,
    normalize: Normalize,
    norm_x: f64,
    base: usize,
    poly_order: usize,
    regions: String,
    lambda: f64,
    asym: f64,
    iterations: usize,
    anchors: String,
    half_width: f64,
    peaks: Vec<PeakRow>,
    offset: bool,
    global: bool,
    weighting: Weighting,
    bootstrap: usize,
    seed: u64,
    ci_level: f64,
    detect_n: usize,
    detect_snr: f64,
    /// A spectral map as the source instead of the workbooks.
    map: Option<Arc<MapSrc>>,
    mopts: MapOpts,
    /// Tougaard C (eV²) for the Tougaard background.
    tougaard_c: f64,
    /// XPS mode: binding-energy axis, doublets, quantification.
    xps: Option<XpsOpts>,
    err: String,
}

const BASES: [&str; 8] = ["None", "Polynomial", "ALS", "airPLS", "Spline (anchors)", "Anchor points (linear)", "Shirley", "Tougaard (XPS)"];

/// Relative sensitivity factors read from the user's file.
type Rsf = Arc<BTreeMap<String, f64>>;

/// XPS options of the fitting dialog. Every number here is entered by hand; nothing is
/// assumed about the instrument (no default photon energy, work function or reference line).
#[derive(Clone)]
pub(super) struct XpsOpts {
    /// The recorded axis is kinetic energy: BE = hν − KE − φ.
    ke: bool,
    hv: f64,
    phi: f64,
    /// Charge correction: (measured BE of the reference peak, its reference BE).
    charge: Option<(f64, f64)>,
    rsf_path: String,
    rsf: Option<Rsf>,
    d_label: String,
    d_orb: Orbital,
    d_split: f64,
    d_same_width: bool,
}

impl XpsOpts {
    fn new() -> Self {
        XpsOpts { ke: false, hv: 0.0, phi: 0.0, charge: None, rsf_path: String::new(), rsf: None, d_label: String::new(), d_orb: Orbital::D, d_split: 0.0, d_same_width: true }
    }

    fn validate(&self) -> Result<(), String> {
        if self.ke && !(self.hv > 0.0) {
            return Err("XPS: enter the photon energy hν (eV) to convert kinetic to binding energy.".into());
        }
        Ok(())
    }

    /// The recorded x values as binding energy (with the charge correction).
    fn convert(&self, x: &[f64]) -> Vec<f64> {
        let mut v = if self.ke { xps::ke_to_be(x, self.hv, self.phi) } else { x.to_vec() };
        if let Some((m, r)) = self.charge {
            let shift = r - m;
            v.iter_mut().for_each(|e| *e += shift);
        }
        v
    }

    /// One line for the report.
    fn describe(&self) -> String {
        let mut t = if self.ke { format!("BE = hν − KE − φ with hν = {} eV, φ = {} eV", self.hv, self.phi) } else { "recorded as binding energy".into() };
        if let Some((m, r)) = self.charge {
            t += &format!("; charge correction {:+} eV (reference peak measured at {m} eV set to {r} eV)", r - m);
        }
        t
    }
}

/// What the results need from an XPS run.
#[derive(Clone)]
pub(super) struct XpsRun {
    rsf: Option<Rsf>,
    rsf_path: String,
    axis: String,
}

pub(super) struct Job {
    ctl: Arc<Ctl>,
    handle: Option<std::thread::JoinHandle<Result<RunOutput, String>>>,
    books: Vec<String>,
    started: std::time::Instant,
    map: Option<(Arc<MapSrc>, MapOpts)>,
    xps: Option<XpsRun>,
}

fn parse_list(s: &str) -> Result<Vec<f64>, String> {
    s.split([',', ';', ' '])
        .filter(|t| !t.trim().is_empty())
        .map(|t| t.trim().parse::<f64>().map_err(|_| format!("'{t}' is not a number")))
        .collect()
}

fn parse_ranges(s: &str) -> Result<Vec<(f64, f64)>, String> {
    s.split(';')
        .filter(|t| !t.trim().is_empty())
        .map(|t| {
            let v = parse_list(&t.replace('-', " ").replace('…', " "))?;
            if v.len() == 2 { Ok((v[0], v[1])) } else { Err(format!("'{t}' is not a range like 330-350")) }
        })
        .collect()
}

impl AdvFit {
    fn settings(&self) -> Result<Settings, String> {
        let baseline = match self.base {
            0 => Baseline::None,
            1 => Baseline::Polynomial { order: self.poly_order, regions: parse_ranges(&self.regions)? },
            2 => Baseline::Als { lambda: self.lambda, p: self.asym, iterations: self.iterations },
            3 => Baseline::AirPls { lambda: self.lambda, iterations: self.iterations },
            4 => Baseline::Spline { anchors: parse_list(&self.anchors)?, half_width: self.half_width },
            5 => Baseline::Anchors { anchors: parse_list(&self.anchors)?, half_width: self.half_width },
            6 => Baseline::Shirley { iterations: self.iterations },
            _ => Baseline::Tougaard { c: self.tougaard_c },
        };
        if let Some(x) = &self.xps {
            x.validate()?;
        }
        let mut peaks = vec![];
        for (i, r) in self.peaks.iter().enumerate() {
            if !(r.fwhm > 0.0) {
                return Err(format!("Peak {}: the FWHM must be positive", i + 1));
            }
            let mut p = PeakSpec::guess(r.shape, &r.label, r.centre, r.height, r.fwhm);
            for (j, t) in r.ties.iter().enumerate().take(p.params.len()) {
                p.params[j].tie = match *t {
                    TieSel::Free => Tie::Free,
                    TieSel::Fixed => Tie::Fixed,
                    TieSel::Shared => Tie::Shared,
                    TieSel::Link { peak, factor, offset } => {
                        if peak >= self.peaks.len() || peak == i {
                            return Err(format!("Peak {}: link to peak {} does not exist", i + 1, peak + 1));
                        }
                        if self.peaks[peak].shape.n_params() <= j {
                            return Err(format!("Peak {}: peak {} has no such parameter", i + 1, peak + 1));
                        }
                        Tie::Link { peak, param: j, factor, offset }
                    }
                };
            }
            peaks.push(p);
        }
        if peaks.is_empty() {
            return Err("Add at least one peak (or use Detect peaks).".into());
        }
        Ok(Settings {
            preprocess: Preprocess {
                crop: self.crop,
                spikes: self.spikes,
                smooth: self.smooth,
                normalize: self.normalize,
                norm_x: self.norm_x,
                calibrate: None,
                resample: None,
            },
            baseline,
            model: ModelSpec { peaks, offset: self.offset.then(|| ParamSpec::free(0.0, f64::NEG_INFINITY, f64::INFINITY)) },
            options: FitOptions { weighting: self.weighting, bootstrap: self.bootstrap, seed: self.seed, ci_level: self.ci_level, ..FitOptions::default() },
            global: self.global,
        })
    }
}

fn tie_ui(ui: &mut egui::Ui, id: (&str, usize, usize), t: &mut TieSel, n_peaks: usize) {
    let text = match t {
        TieSel::Free => "free".to_string(),
        TieSel::Fixed => "fixed".into(),
        TieSel::Shared => "shared".into(),
        TieSel::Link { peak, .. } => format!("→ peak {}", *peak + 1),
    };
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(id).width(78.0).selected_text(text).show_ui(ui, |ui| {
            ui.selectable_value(t, TieSel::Free, "free");
            ui.selectable_value(t, TieSel::Fixed, "fixed");
            ui.selectable_value(t, TieSel::Shared, "shared (global)");
            if n_peaks > 1 && ui.selectable_label(matches!(t, TieSel::Link { .. }), "link to another peak").clicked() {
                *t = TieSel::Link { peak: 0, factor: 1.0, offset: 0.0 };
            }
        });
        if let TieSel::Link { peak, factor, offset } = t {
            let mut p1 = *peak + 1;
            ui.add(egui::DragValue::new(&mut p1).range(1..=n_peaks.max(1)).prefix("#"));
            *peak = p1 - 1;
            ui.add(egui::DragValue::new(factor).speed(0.01).prefix("×"));
            ui.add(egui::DragValue::new(offset).speed(0.1).prefix("+"));
        }
    });
}

fn opt_range(ui: &mut egui::Ui, label: &str, v: &mut Option<(f64, f64)>, default: (f64, f64)) {
    ui.horizontal(|ui| {
        let mut on = v.is_some();
        if ui.checkbox(&mut on, label).changed() {
            *v = on.then_some(default);
        }
        if let Some((a, b)) = v {
            ui.add(egui::DragValue::new(a).speed(1.0));
            ui.label("to");
            ui.add(egui::DragValue::new(b).speed(1.0));
        }
    });
}

impl App {
    /// The Advanced fitting dialog with a spectral map (LabSpec map export) as its source.
    pub(super) fn open_mapfit(&mut self, path: Option<std::path::PathBuf>) {
        if self.job.is_some() {
            return self.message("Map fitting", "A fit is still running; wait for it or cancel it first.");
        }
        let Some(path) = path.or_else(|| rfd::FileDialog::new().add_filter("Map export", &["txt", "tsv", "dat"]).pick_file()) else { return };
        let src = match MapSrc::load(&path) {
            Ok(s) => s,
            Err(e) => return self.message("Map fitting", e),
        };
        self.open_advfit_with(Some(Arc::new(src)));
    }

    pub(super) fn open_advfit(&mut self) {
        self.open_advfit_with(None);
    }

    /// Spectroscopy ▸ XPS analysis: the fitting dialog in XPS mode (binding-energy axis, Shirley
    /// background, spin–orbit doublets, quantification from the user's sensitivity factors).
    pub(super) fn open_xps(&mut self) {
        self.open_advfit_with(None);
        if let Some(Dialog::AdvFit(a)) = &mut self.dialog {
            a.xps = Some(XpsOpts::new());
            a.base = 6;
            a.peaks.iter_mut().for_each(|r| r.shape = PeakShape::PseudoVoigt);
        }
    }

    fn open_advfit_with(&mut self, map: Option<Arc<MapSrc>>) {
        if map.is_none() && self.project.books.iter().all(|b| b.data_rows() == 0) {
            return self.message("Advanced spectral fitting", "Import spectra first (File ▸ Import…).");
        }
        if self.job.is_some() {
            return self.message("Advanced spectral fitting", "A fit is still running; wait for it or cancel it first.");
        }
        let n = self.project.books.len();
        let mut books = vec![false; n];
        if let Some(Win::Book(b)) = self.active {
            books[b] = true;
        } else if let Some(b) = (0..n).find(|&b| self.first_y(b).is_some()) {
            books[b] = true;
        }
        let map_range = map.as_ref().map(|m| (m.axis.iter().copied().fold(f64::INFINITY, f64::min), m.axis.iter().copied().fold(f64::NEG_INFINITY, f64::max)));
        let range = (0..n)
            .filter(|&b| books[b])
            .filter_map(|b| self.spectrum(b))
            .map(|s| (s.first().map_or(0.0, |p| p.0), s.last().map_or(1.0, |p| p.0)))
            .next()
            .unwrap_or((0.0, 1.0));
        let range = map_range.unwrap_or(range);
        self.dialog = Some(Dialog::AdvFit(Box::new(AdvFit {
            books,
            crop: Some(range),
            spikes: None,
            smooth: None,
            normalize: Normalize::None,
            norm_x: 0.0,
            base: 2,
            poly_order: 1,
            regions: String::new(),
            lambda: 1e7,
            asym: 0.01,
            iterations: 10,
            anchors: String::new(),
            half_width: 2.0,
            peaks: vec![],
            offset: false,
            global: false,
            weighting: Weighting::Uniform,
            bootstrap: 0,
            seed: 1,
            ci_level: 0.95,
            detect_n: 4,
            detect_snr: 5.0,
            map,
            mopts: MapOpts::default(),
            tougaard_c: xps::TOUGAARD_C,
            xps: None,
            err: String::new(),
        })));
    }

    fn chosen(&self, a: &AdvFit) -> Vec<(String, Vec<f64>, Vec<f64>)> {
        if let Some(m) = &a.map {
            return m.raw();
        }
        (0..self.project.books.len())
            .filter(|&b| a.books.get(b) == Some(&true))
            .filter_map(|b| {
                let s = self.spectrum(b)?;
                let x: Vec<f64> = s.iter().map(|p| p.0).collect();
                let x = match &a.xps {
                    Some(o) => o.convert(&x),
                    None => x,
                };
                Some((self.project.books[b].name.clone(), x, s.iter().map(|p| p.1).collect()))
            })
            .collect()
    }

    /// Returns false when the dialog should close.
    pub(super) fn advfit_dialog(&mut self, ui: &mut egui::Ui, a: &mut AdvFit) -> bool {
        let mut keep = true;
        ui.set_max_width(760.0);
        egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
            // spectra
            if let Some(m) = &a.map {
                ui.label(RichText::new(format!("Map {} · {} points · {} axis values", m.stem, m.x.len(), m.axis.len())).strong());
                ui.label(RichText::new("Every point is fitted on its own with the model below; peak detection uses the mean spectrum.").color(c_muted()));
                ui.separator();
            } else {
            let n = self.project.books.len();
            a.books.resize(n, false);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Spectra ({} chosen)", a.books.iter().filter(|b| **b).count())).strong());
                if ui.small_button("All").clicked() {
                    a.books.iter_mut().for_each(|b| *b = true);
                }
                if ui.small_button("None").clicked() {
                    a.books.iter_mut().for_each(|b| *b = false);
                }
            });
            egui::ScrollArea::vertical().id_salt("advfit-books").max_height(110.0).show(ui, |ui| {
                for (b, on) in a.books.iter_mut().enumerate() {
                    let wb = &self.project.books[b];
                    if wb.data_rows() > 0 {
                        ui.checkbox(on, &wb.name);
                    }
                }
            });
            ui.separator();
            }

            if let Some(o) = &mut a.xps {
                ui.label(RichText::new("XPS · binding-energy axis").strong());
                let mut changed = false;
                ui.horizontal(|ui| {
                    changed |= ui.radio_value(&mut o.ke, false, "Recorded as binding energy").changed();
                    changed |= ui.radio_value(&mut o.ke, true, "Kinetic energy → BE = hν − KE − φ").changed();
                    if o.ke {
                        ui.label("hν");
                        changed |= ui.add(egui::DragValue::new(&mut o.hv).speed(0.1).suffix(" eV")).changed();
                        ui.label("φ");
                        changed |= ui.add(egui::DragValue::new(&mut o.phi).speed(0.01).suffix(" eV")).changed();
                    }
                });
                ui.horizontal(|ui| {
                    let mut on = o.charge.is_some();
                    if ui.checkbox(&mut on, "Charge correction: the reference peak measured at").changed() {
                        o.charge = on.then_some((0.0, 0.0));
                        changed = true;
                    }
                    if let Some((m, r)) = &mut o.charge {
                        changed |= ui.add(egui::DragValue::new(m).speed(0.01).suffix(" eV")).changed();
                        ui.label("is set to");
                        changed |= ui.add(egui::DragValue::new(r).speed(0.01).suffix(" eV")).changed();
                    }
                });
                if changed {
                    // the crop window was in the old axis units
                    a.crop = None;
                }
                ui.label(RichText::new("hν, φ and the reference values come from your instrument; Vantera assumes none.").color(c_muted()).size(12.0));
                ui.horizontal(|ui| {
                    if ui.button("Load sensitivity factors…").on_hover_text("A text file with one line per element line: name and factor (tab, comma or semicolon), e.g. 'Mo 3d, <factor>'").clicked() {
                        if let Some(path) = rfd::FileDialog::new().add_filter("Sensitivity factors", &["txt", "csv", "tsv", "dat"]).pick_file() {
                            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| xps::parse_rsf(&t)) {
                                Ok(m) => {
                                    o.rsf = Some(Arc::new(m));
                                    o.rsf_path = path.display().to_string();
                                }
                                Err(e) => a.err = format!("Sensitivity factors: {e}"),
                            }
                        }
                    }
                    match &o.rsf {
                        Some(m) => {
                            ui.label(format!("{} factors from {}", m.len(), std::path::Path::new(&o.rsf_path).file_name().map_or(String::new(), |f| f.to_string_lossy().into_owned())));
                            if ui.small_button("✕").clicked() {
                                o.rsf = None;
                                o.rsf_path.clear();
                            }
                        }
                        None => {
                            ui.label(RichText::new("none loaded: areas only, no atomic %").color(c_muted()));
                        }
                    }
                });
                ui.separator();
            }

            ui.label(RichText::new("1 · Preprocessing (in this order)").strong());
            opt_range(ui, "Crop x", &mut a.crop, (0.0, 1.0));
            ui.horizontal(|ui| {
                let mut on = a.spikes.is_some();
                if ui.checkbox(&mut on, "Remove spikes, modified z >").changed() {
                    a.spikes = on.then_some((6.0, 3));
                }
                if let Some((z, w)) = &mut a.spikes {
                    ui.add(egui::DragValue::new(z).range(2.0..=50.0).speed(0.1));
                    ui.label("replace ±");
                    ui.add(egui::DragValue::new(w).range(1..=20));
                    ui.label("points");
                }
            });
            ui.horizontal(|ui| {
                let mut on = a.smooth.is_some();
                if ui.checkbox(&mut on, "Savitzky–Golay smoothing, window").changed() {
                    a.smooth = on.then_some((7, 2));
                }
                if let Some((w, o)) = &mut a.smooth {
                    ui.add(egui::DragValue::new(w).range(3..=201));
                    if *w % 2 == 0 {
                        *w += 1;
                    }
                    ui.label("order");
                    ui.add(egui::DragValue::new(o).range(0..=6));
                }
            });
            ui.horizontal(|ui| {
                ui.label("Normalise");
                egui::ComboBox::from_id_salt("advfit-norm").selected_text(format!("{:?}", a.normalize)).show_ui(ui, |ui| {
                    for (v, t) in [
                        (Normalize::None, "None"),
                        (Normalize::Max, "Max = 1"),
                        (Normalize::Area, "Area = 1"),
                        (Normalize::MinMax, "Min–max 0…1"),
                        (Normalize::AtX, "Value at x = 1"),
                    ] {
                        ui.selectable_value(&mut a.normalize, v, t);
                    }
                });
                if a.normalize == Normalize::AtX {
                    ui.label("x");
                    ui.add(egui::DragValue::new(&mut a.norm_x));
                }
            });
            ui.separator();

            ui.label(RichText::new("2 · Baseline (subtracted before fitting)").strong());
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("advfit-base").selected_text(BASES[a.base]).show_ui(ui, |ui| {
                    for (i, t) in BASES.iter().enumerate() {
                        ui.selectable_value(&mut a.base, i, *t);
                    }
                });
                match a.base {
                    1 => {
                        ui.label("order");
                        ui.add(egui::DragValue::new(&mut a.poly_order).range(0..=8));
                        ui.label("peak-free regions");
                        ui.add(egui::TextEdit::singleline(&mut a.regions).hint_text("330-350; 450-480 (empty: lower envelope)").desired_width(230.0));
                    }
                    2 | 3 => {
                        ui.label("λ");
                        let sp = a.lambda * 0.01;
                        ui.add(egui::DragValue::new(&mut a.lambda).range(1.0..=1e12).speed(sp));
                        if a.base == 2 {
                            ui.label("p");
                            ui.add(egui::DragValue::new(&mut a.asym).range(0.0001..=0.5).speed(0.001));
                        }
                        ui.label("iterations");
                        ui.add(egui::DragValue::new(&mut a.iterations).range(1..=100));
                    }
                    4 | 5 => {
                        ui.label("anchor x");
                        ui.add(egui::TextEdit::singleline(&mut a.anchors).hint_text("320, 360, 430, 470").desired_width(180.0));
                        ui.label("± avg");
                        ui.add(egui::DragValue::new(&mut a.half_width).range(0.0..=1e6));
                    }
                    6 => {
                        ui.label("iterations");
                        ui.add(egui::DragValue::new(&mut a.iterations).range(1..=100));
                    }
                    7 => {
                        ui.label("C");
                        ui.add(egui::DragValue::new(&mut a.tougaard_c).range(1.0..=1e6).suffix(" eV²"));
                        ui.label(RichText::new("universal 1643 eV² (Tougaard 1989); B scaled to the high-BE end").color(c_muted()).size(12.0));
                    }
                    _ => {}
                }
            });
            ui.separator();

            ui.label(RichText::new("3 · Peak model").strong());
            ui.horizontal(|ui| {
                if ui.button("Detect peaks").on_hover_text("On the first chosen spectrum after preprocessing and baseline").clicked() {
                    self.detect(a);
                }
                ui.label("up to");
                ui.add(egui::DragValue::new(&mut a.detect_n).range(1..=20));
                ui.label("peaks, S/N ≥");
                ui.add(egui::DragValue::new(&mut a.detect_snr).range(1.0..=1000.0));
                if ui.button("+ Peak").clicked() {
                    let (c, w) = a.crop.map_or((0.0, 1.0), |(l, h)| ((l + h) / 2.0, (h - l).abs() / 20.0));
                    let shape = a.peaks.last().map_or(PeakShape::Lorentzian, |r| r.shape);
                    a.peaks.push(PeakRow { label: format!("P{}", a.peaks.len() + 1), shape, centre: c, height: 1.0, fwhm: w.max(1e-6), ties: [TieSel::Free; 4] });
                }
            });
            if let Some(o) = &mut a.xps {
                ui.horizontal(|ui| {
                    ui.label("Spin–orbit doublet");
                    ui.add(egui::TextEdit::singleline(&mut o.d_label).hint_text("line, e.g. Mo 3d").desired_width(90.0));
                    egui::ComboBox::from_id_salt("xps-orb").width(40.0).selected_text(o.d_orb.name()).show_ui(ui, |ui| {
                        for v in Orbital::ALL {
                            ui.selectable_value(&mut o.d_orb, v, v.name());
                        }
                    });
                    ui.label("splitting ΔE");
                    ui.add(egui::DragValue::new(&mut o.d_split).range(0.0..=100.0).speed(0.01).suffix(" eV"));
                    ui.checkbox(&mut o.d_same_width, "same width");
                    if ui.button("+ Doublet").on_hover_text("Adds the j = l + ½ line and its partner at +ΔE binding energy; the partner's area is tied to the degeneracy ratio (2j + 1) and its position to +ΔE").clicked() {
                        if !(o.d_split > 0.0) {
                            a.err = "Enter the spin–orbit splitting ΔE of this line and chemical state (from your reference).".into();
                        } else {
                            let (c, w) = a.crop.map_or_else(
                                || a.peaks.last().map_or((0.0, 1.0), |r| (r.centre, r.fwhm)),
                                |(l, h)| ((l + h) / 2.0, (h - l).abs() / 20.0),
                            );
                            let shape = a.peaks.last().map_or(PeakShape::PseudoVoigt, |r| r.shape);
                            let (j1, j2) = o.d_orb.j_labels();
                            let name = if o.d_label.trim().is_empty() { format!("D{}", a.peaks.len() / 2 + 1) } else { o.d_label.trim().to_string() };
                            let i = a.peaks.len();
                            a.peaks.push(PeakRow { label: format!("{name}{j1}"), shape, centre: c, height: 1.0, fwhm: w.max(1e-6), ties: [TieSel::Free; 4] });
                            let ratio = o.d_orb.area_ratio();
                            let width = if o.d_same_width { TieSel::Link { peak: i, factor: 1.0, offset: 0.0 } } else { TieSel::Free };
                            a.peaks.push(PeakRow {
                                label: format!("{name}{j2}"),
                                shape,
                                centre: c + o.d_split,
                                height: ratio,
                                fwhm: w.max(1e-6),
                                ties: [TieSel::Link { peak: i, factor: ratio, offset: 0.0 }, TieSel::Link { peak: i, factor: 1.0, offset: o.d_split }, width, TieSel::Free],
                            });
                            a.err.clear();
                        }
                    }
                });
            }
            let np = a.peaks.len();
            let mut remove = None;
            egui::Grid::new("advfit-peaks").striped(true).spacing([8.0, 4.0]).show(ui, |ui| {
                for h in ["#", "Label", "Shape", "Centre", "Height", "FWHM", "Area tie", "Centre tie", "Width tie", "4th param tie", ""] {
                    ui.label(RichText::new(h).color(c_muted()).size(12.0));
                }
                ui.end_row();
                for (i, r) in a.peaks.iter_mut().enumerate() {
                    ui.label(format!("{}", i + 1));
                    ui.add(egui::TextEdit::singleline(&mut r.label).desired_width(50.0));
                    egui::ComboBox::from_id_salt(("advfit-shape", i)).width(110.0).selected_text(r.shape.name()).show_ui(ui, |ui| {
                        for s in PeakShape::ALL {
                            ui.selectable_value(&mut r.shape, s, s.name());
                        }
                    });
                    ui.add(egui::DragValue::new(&mut r.centre).speed(0.1));
                    let sp = r.height.abs().max(1.0) * 0.01;
                    ui.add(egui::DragValue::new(&mut r.height).speed(sp));
                    ui.add(egui::DragValue::new(&mut r.fwhm).speed(0.05).range(1e-9..=1e9));
                    for (j, t) in r.ties.iter_mut().enumerate() {
                        if j < r.shape.n_params() {
                            tie_ui(ui, ("advfit-tie", i, j), t, np);
                        } else {
                            ui.label("—");
                        }
                    }
                    if ui.small_button("✕").clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
            if let Some(i) = remove {
                a.peaks.remove(i);
            }
            ui.checkbox(&mut a.offset, "Fit a constant offset with the peaks");
            ui.separator();

            ui.label(RichText::new("4 · Fit").strong());
            ui.horizontal(|ui| {
                if a.map.is_none() {
                    ui.checkbox(&mut a.global, "Global fit (shared parameters common to all spectra)");
                }
            });
            ui.horizontal(|ui| {
                ui.label("Weighting");
                ui.selectable_value(&mut a.weighting, Weighting::Uniform, "uniform");
                ui.selectable_value(&mut a.weighting, Weighting::Poisson, "Poisson (raw counts)");
                ui.label("Confidence");
                ui.add(egui::DragValue::new(&mut a.ci_level).range(0.5..=0.999).speed(0.001));
            });
            ui.horizontal(|ui| {
                ui.label("Bootstrap resamples");
                ui.add(egui::DragValue::new(&mut a.bootstrap).range(0..=5000));
                ui.label("seed");
                ui.add(egui::DragValue::new(&mut a.seed));
                ui.label(RichText::new("(0 = covariance errors only)").color(c_muted()));
            });
            if let Some(m) = a.map.clone() {
                ui.separator();
                let labels: Vec<String> = a.peaks.iter().map(|r| r.label.clone()).collect();
                super::mapfit_ui::map_opts_ui(ui, &mut a.mopts, &m, &labels);
            }
        });
        if !a.err.is_empty() {
            ui.colored_label(c_err_text(), &a.err);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if primary(ui, "Run").clicked() {
                let raw = self.chosen(a);
                match (raw.is_empty(), a.settings()) {
                    (true, _) => a.err = "Choose at least one spectrum.".into(),
                    (_, Err(e)) => a.err = e,
                    (false, Ok(mut s)) => {
                        if a.map.is_some() {
                            s.global = false;
                        }
                        let map = a.map.clone().map(|m| (m, a.mopts.clone()));
                        self.start_advfit(raw, s, map, a.xps_run());
                        keep = false;
                    }
                }
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
        keep
    }

    fn detect(&self, a: &mut AdvFit) {
        a.err.clear();
        let first = match &a.map {
            Some(m) => Some((format!("{} mean", m.stem), m.axis.clone(), crate::engine::mapping::mean_spectrum(&m.spectra))),
            None => self.chosen(a).into_iter().next(),
        };
        match (first, a.settings_for_detect()) {
            (Some((name, x, y)), Ok(s)) => match pipeline::prepare(&name, &x, &y, &s) {
                Ok(p) => {
                    let found = detect_peaks(&p.x, &p.corrected, a.detect_n, a.detect_snr);
                    if found.is_empty() {
                        a.err = "No peaks above the noise threshold.".into();
                    }
                    let shape = a.peaks.first().map_or(PeakShape::Lorentzian, |r| r.shape);
                    a.peaks = found
                        .iter()
                        .enumerate()
                        .map(|(i, &(c, h, w))| PeakRow { label: format!("P{}", i + 1), shape, centre: c, height: h, fwhm: w, ties: [TieSel::Free; 4] })
                        .collect();
                }
                Err(e) => a.err = e,
            },
            (None, _) => a.err = "Choose a spectrum first.".into(),
            (_, Err(e)) => a.err = e,
        }
    }

    /// `--advfit` opens the dialog; `--advfit-run` fits every opened spectrum with the defaults
    /// and detected peaks (used for checks and screenshots).
    /// `xps`: XPS mode, with an optional sensitivity-factor file (`--rsf`).
    pub(super) fn auto_advfit(&mut self, run: bool, map: Option<std::path::PathBuf>, xps: Option<Option<std::path::PathBuf>>) {
        match (map, &xps) {
            (Some(p), _) => self.open_mapfit(Some(p)),
            (None, Some(_)) => self.open_xps(),
            (None, None) => self.open_advfit(),
        }
        if let (Some(Some(path)), Some(Dialog::AdvFit(a))) = (&xps, &mut self.dialog) {
            if let Some(o) = &mut a.xps {
                match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| xps::parse_rsf(&t)) {
                    Ok(m) => {
                        o.rsf = Some(Arc::new(m));
                        o.rsf_path = path.display().to_string();
                    }
                    Err(e) => a.err = format!("Sensitivity factors: {e}"),
                }
            }
        }
        if !run {
            return;
        }
        let Some(Dialog::AdvFit(mut a)) = self.dialog.take() else { return };
        for (b, on) in a.books.iter_mut().enumerate() {
            *on = self.first_y(b).is_some();
        }
        // the crop window came from the first spectrum; the auto run uses each spectrum's full range
        a.crop = None;
        let ticked: Vec<usize> = (0..a.books.len()).filter(|&b| a.books[b]).collect();
        if a.map.is_none() && a.xps.is_some() && ticked.len() > 1 {
            // XPS blocks (C 1s, O 1s, F 1s, …) cover different BE windows: fit each block
            // on its own, with its own detected peaks
            let mut errs = vec![];
            for &b in &ticked {
                a.books.iter_mut().enumerate().for_each(|(i, on)| *on = i == b);
                a.peaks.clear();
                self.detect(&mut a);
                let raw = self.chosen(&a);
                match a.settings().and_then(|s| pipeline::run(&raw, &s, &Ctl::default())) {
                    Ok(out) => {
                        let names: Vec<String> = raw.iter().map(|r| r.0.clone()).collect();
                        self.advfit_results(&names, out, a.xps_run().as_ref());
                    }
                    Err(e) => {
                        let name = raw.first().map(|r| r.0.clone()).unwrap_or_else(|| self.project.books[b].name.clone());
                        errs.push(format!("{name}: {e}"));
                    }
                }
            }
            if !errs.is_empty() {
                self.message("Advanced spectral fitting", errs.join("\n"));
            }
            return;
        }
        self.detect(&mut a);
        if a.map.is_some() && a.peaks.len() >= 2 {
            a.mopts.derived = Some((crate::engine::mapping::DerivedKind::CentreDifference, 1, 0));
        }
        let raw = self.chosen(&a);
        match a.settings().and_then(|s| pipeline::run(&raw, &s, &Ctl::default())) {
            Ok(out) if a.map.is_some() => {
                let m = a.map.clone().unwrap();
                self.mapfit_results(&m, &a.mopts, out);
            }
            Ok(out) => {
                let names: Vec<String> = raw.iter().map(|r| r.0.clone()).collect();
                self.advfit_results(&names, out, a.xps_run().as_ref());
            }
            Err(e) => self.message("Advanced spectral fitting", e),
        }
    }

    fn start_advfit(&mut self, raw: Vec<(String, Vec<f64>, Vec<f64>)>, s: Settings, map: Option<(Arc<MapSrc>, MapOpts)>, xps: Option<XpsRun>) {
        let ctl = Arc::new(Ctl::default());
        let c2 = ctl.clone();
        let books = raw.iter().map(|r| r.0.clone()).collect();
        let handle = std::thread::spawn(move || pipeline::run(&raw, &s, &c2));
        self.job = Some(Job { ctl, handle: Some(handle), books, started: std::time::Instant::now(), map, xps });
        self.status = "Advanced fit running…".into();
    }

    /// Called every frame: progress window, cancel, and collecting the result.
    pub(super) fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.job else { return };
        if job.handle.as_ref().is_some_and(|h| h.is_finished()) {
            let res = job.handle.take().unwrap().join().unwrap_or_else(|_| Err("the fitting thread stopped unexpectedly".into()));
            let books = std::mem::take(&mut job.books);
            let secs = job.started.elapsed().as_secs_f64();
            let map = job.map.take();
            let xps = job.xps.take();
            self.job = None;
            match res {
                Ok(out) if map.is_some() => {
                    let (m, o) = map.unwrap();
                    self.mapfit_results(&m, &o, out);
                    self.status = format!("{} · {secs:.1} s", self.status);
                }
                Ok(out) => {
                    self.advfit_results(&books, out, xps.as_ref());
                    self.status = format!("Advanced fit of {} spectra done in {secs:.1} s", books.len());
                }
                Err(e) if e == "cancelled" => self.status = "Advanced fit cancelled".into(),
                Err(e) => self.message("Advanced spectral fitting", e),
            }
            return;
        }
        let (done, total) = (job.ctl.done.load(Ordering::Relaxed), job.ctl.total.load(Ordering::Relaxed).max(1));
        let cancelling = job.ctl.cancelled();
        let mut cancel = false;
        egui::Window::new(RichText::new("Advanced spectral fitting").strong())
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -40.0))
            .show(ctx, |ui| {
                ui.label(format!("{} spectra · {:.0} s", job.books.len(), job.started.elapsed().as_secs_f64()));
                ui.add(egui::ProgressBar::new(done as f32 / total as f32).text(format!("{done} / {total}")).desired_width(260.0));
                if cancelling {
                    ui.label(RichText::new("Cancelling…").color(c_muted()));
                } else if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        if cancel {
            job.ctl.cancel.store(true, Ordering::Relaxed);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    fn advfit_results(&mut self, books: &[String], out: RunOutput, xps: Option<&XpsRun>) {
        // 1. processed data, baseline, corrected, fit, residual and components per spectrum
        let mut dw = Workbook::new(&self.unique_book("Adv fit curves"));
        dw.columns.clear();
        let push = |w: &mut Workbook, d: Designation, long: &str, v: &[f64]| -> String {
            let s = data::col_letter(w.columns.len());
            w.columns.push(col(&s, d, long, "", v.iter().map(|&x| num(x)).collect()));
            s
        };
        // spectrum fits by spectrum index (global: one outcome holding all spectra)
        let mut fits: Vec<Option<(&crate::engine::fitting::FitOutcome, usize)>> = vec![None; out.prepared.len()];
        if out.fits.len() == 1 && out.prepared.len() > 1 {
            if let Ok(f) = &out.fits[0] {
                for (i, slot) in fits.iter_mut().enumerate() {
                    *slot = Some((f, i));
                }
            }
        } else {
            for (i, f) in out.fits.iter().enumerate() {
                if let (Ok(f), Some(slot)) = (f, fits.get_mut(i)) {
                    *slot = Some((f, 0));
                }
            }
        }
        let curves_book = dw.name.clone();
        let mut g = Graph::new(if xps.is_some() { "XPS fit" } else { "Advanced fit" });
        g.gallery_cols = 2;
        g.x_title = if xps.is_some() { "Binding energy (eV)".into() } else { "x".into() };
        if xps.is_some() {
            // binding energy increases to the left
            let (lo, hi) = out.prepared.iter().flat_map(|p| p.x.iter().copied()).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
            if lo < hi {
                g.x_range = Some((hi, lo));
            }
        }
        g.y_title = "Intensity (baseline-corrected)".into();
        let mut shown = 0;
        for (i, p) in out.prepared.iter().enumerate() {
            push(&mut dw, Designation::X, &format!("{} x", p.name), &p.x);
            push(&mut dw, Designation::Y, &format!("{} processed", p.name), &p.y);
            push(&mut dw, Designation::Y, &format!("{} baseline", p.name), &p.baseline);
            let yc = push(&mut dw, Designation::Y, &format!("{} corrected", p.name), &p.corrected);
            let Some((f, k)) = fits[i] else { continue };
            let sf = &f.spectra[k];
            push(&mut dw, Designation::X, &format!("{} fit x", p.name), &sf.x);
            push(&mut dw, Designation::Y, &format!("{} fit", p.name), &sf.fit);
            let yr = push(&mut dw, Designation::Y, &format!("{} residual", p.name), &sf.residual);
            for (j, c) in sf.components.iter().enumerate() {
                let label = f.peaks.iter().find(|r| r.spectrum == k && r.peak == j).map_or(format!("peak {}", j + 1), |r| r.label.clone());
                push(&mut dw, Designation::Y, &format!("{} {label}", p.name), c);
            }
            if shown < GALLERY_MAX {
                let (pf, pr) = (2 * shown, 2 * shown + 1);
                g.plots.push(plot(&curves_book, &yc, &p.name, Some(style(0x404040, false, 1.0)), pf));
                let pts: Vec<(f64, f64)> = sf.x.iter().copied().zip(sf.fit.iter().copied()).collect();
                let mut fc = curve(format!("{} fit", p.name), pts, FIT_RED, false, pf);
                fc.base = sf.offset;
                fc.components = sf
                    .components
                    .iter()
                    .enumerate()
                    .map(|(j, c)| Component {
                        label: String::new(),
                        color: COLORS[j % COLORS.len()],
                        pts: sf.x.iter().copied().zip(c.iter().map(|v| v + sf.offset)).collect(),
                    })
                    .collect();
                g.fits.push(fc);
                for r in f.peaks.iter().filter(|r| r.spectrum == k) {
                    g.labels.push(Label { x: r.centre.value, y: r.height.value + sf.offset, text: format!("{} {:.2}", r.label, r.centre.value), panel: pf });
                }
                g.plots.push(plot(&curves_book, &yr, "residual", Some(style(0x0072B2, false, 0.8)), pr));
                set_note(&mut g, pf, vec![p.name.clone(), format!("R² {:.4}", sf.r2)]);
                set_note(&mut g, pr, vec![format!("residual · RMSE {:.3}", sf.rmse)]);
                shown += 1;
            }
        }
        dw.rows = dw.columns.iter().map(|c| c.cells.len()).max().unwrap_or(0).max(32);
        self.project.books.push(dw);

        // 2. one row per peak per spectrum (for plotting against temperature, power …)
        let mut pw = Workbook::new(&self.unique_book("Adv fit peaks"));
        pw.columns.clear();
        let mut rows: Vec<Vec<String>> = vec![];
        for (i, slot) in fits.iter().enumerate() {
            let Some((f, k)) = slot else { continue };
            let sf = &f.spectra[*k];
            for r in f.peaks.iter().filter(|r| r.spectrum == *k) {
                rows.push(vec![
                    out.prepared[i].name.clone(),
                    r.label.clone(),
                    r.shape.name().into(),
                    num(r.centre.value),
                    num(r.centre.se),
                    num(r.fwhm.value),
                    num(r.fwhm.se),
                    num(r.height.value),
                    num(r.height.se),
                    num(r.area.value),
                    num(r.area.se),
                    num(sf.r2),
                ]);
            }
        }
        let heads = [
            ("Spectrum", Designation::Label),
            ("Peak", Designation::Label),
            ("Shape", Designation::Label),
            ("Centre", Designation::Y),
            ("Centre SE", Designation::YError),
            ("FWHM", Designation::Y),
            ("FWHM SE", Designation::YError),
            ("Height", Designation::Y),
            ("Height SE", Designation::YError),
            ("Area", Designation::Y),
            ("Area SE", Designation::YError),
            ("R²", Designation::Y),
        ];
        for (c, (h, d)) in heads.iter().enumerate() {
            pw.columns.push(col(&data::col_letter(c), *d, h, "", rows.iter().map(|r| r[c].clone()).collect()));
        }
        pw.rows = rows.len().max(32);
        self.project.books.push(pw);

        // 3. report: statistics, parameters with SE / CI / bootstrap, warnings, settings
        let mut t: Vec<Vec<String>> = vec![vec!["Item".into(), "Value".into(), "SE".into(), "CI low".into(), "CI high".into(), "Bootstrap SD".into(), "Note".into()]];
        let line = |a: &str, b: String| vec![a.to_string(), b, String::new(), String::new(), String::new(), String::new(), String::new()];
        t.push(line("Engine", out.engine_version.into()));
        t.push(line("Spectra", books.join(", ")));
        if let Some(x) = xps {
            t.push(line("XPS axis", x.axis.clone()));
        }
        for w in &out.warnings {
            t.push(line("Warning", w.clone()));
        }
        if let Ok(st) = serde_json::from_str::<Settings>(&out.settings_json) {
            t.push(line("Baseline", st.baseline.name().into()));
        }
        for p in &out.prepared {
            if p.spikes > 0 {
                t.push(line(&format!("{} spikes replaced", p.name), p.spikes.to_string()));
            }
            for l in &p.log {
                t.push(line(&format!("{} preprocessing", p.name), l.clone()));
            }
        }
        for (i, f) in out.fits.iter().enumerate() {
            let who = if out.fits.len() == 1 && out.prepared.len() > 1 { "Global fit".to_string() } else { out.prepared.get(i).map_or(String::new(), |p| p.name.clone()) };
            match f {
                Err(e) => t.push(line(&who, format!("failed: {e}"))),
                Ok(f) => {
                    t.push(line(&who, format!("{} · {} iterations · {}", if f.converged { "converged" } else { "NOT converged" }, f.iterations, f.message)));
                    t.push(line("  N points / parameters / dof", format!("{} / {} / {}", f.n, f.k, f.dof)));
                    t.push(line("  χ² / reduced χ²", format!("{} / {}", num(f.chi2), num(f.redchi))));
                    t.push(line("  R² / adj. R² / RMSE", format!("{} / {} / {}", num(f.r2), num(f.adj_r2), num(f.rmse))));
                    t.push(line("  AIC / BIC", format!("{} / {}", num(f.aic), num(f.bic))));
                    for v in &f.vars {
                        let name = match v.spectrum {
                            Some(s) if out.prepared.len() > 1 => format!("  {} [{}]", v.name, out.prepared.get(s).map_or("", |p| p.name.as_str())),
                            _ => format!("  {}", v.name),
                        };
                        let mut note = vec![];
                        if v.at_bound {
                            note.push("at bound".to_string());
                        }
                        if let Some((l, h)) = v.boot_ci {
                            note.push(format!("bootstrap CI {} … {}", num(l), num(h)));
                        }
                        t.push(vec![name, num(v.value), num(v.se), num(v.ci.0), num(v.ci.1), v.boot_sd.map_or(String::new(), num), note.join("; ")]);
                    }
                    for w in &f.warnings {
                        t.push(line("  Warning", w.clone()));
                    }
                    // strongest parameter correlations
                    let mut cor = vec![];
                    for a in 0..f.correlation.len() {
                        for b in a + 1..f.correlation.len() {
                            let r = f.correlation[a][b];
                            if r.abs() > 0.9 && a < f.vars.len() && b < f.vars.len() {
                                cor.push(format!("{}–{} {:.3}", f.vars[a].name, f.vars[b].name, r));
                            }
                        }
                    }
                    if !cor.is_empty() {
                        t.push(line("  |correlation| > 0.9", cor.join(", ")));
                    }
                }
            }
        }
        t.push(line("Settings (JSON)", out.settings_json.replace('\n', " ")));
        if out.prepared.len() > GALLERY_MAX {
            t.push(line("Graph", format!("the gallery shows the first {GALLERY_MAX} spectra; all are in the workbooks")));
        }
        self.push_graphs(vec![g]);
        self.report("AdvFit", if xps.is_some() { "XPS fit".into() } else { "Advanced spectral fit".into() }, t);
        if let Some(x) = xps {
            self.xps_quant(&out, &fits, x);
        }
    }

    /// XPS quantification: atomic % = (A/S) / Σ(A/S) per spectrum from the user's sensitivity
    /// factors; without a file only the areas are listed.
    fn xps_quant(&mut self, out: &RunOutput, fits: &[Option<(&crate::engine::fitting::FitOutcome, usize)>], x: &XpsRun) {
        let mut t: Vec<Vec<String>> = vec![vec!["Spectrum".into(), "Line".into(), "Peaks".into(), "Area".into(), "Area SE".into(), "RSF".into(), "Atomic %".into(), "Atomic % SE".into(), "Note".into()]];
        // notes go in the last column so the numbers stay on screen
        let row = |a: &str, b: &str, c: String| vec![a.to_string(), b.to_string(), String::new(), String::new(), String::new(), String::new(), String::new(), String::new(), c];
        t.push(row("Axis", "", x.axis.clone()));
        match &x.rsf {
            Some(_) => {
                let f = std::path::Path::new(&x.rsf_path).file_name().map_or(x.rsf_path.clone(), |f| f.to_string_lossy().into_owned());
                t.push(row("Sensitivity factors", "", format!("from your file {f}")));
            }
            None => t.push(row("Sensitivity factors", "", "none loaded: atomic % needs a file of relative sensitivity factors for your instrument".into())),
        }
        for (i, slot) in fits.iter().enumerate() {
            let Some((f, k)) = slot else { continue };
            let name = out.prepared.get(i).map_or(String::new(), |p| p.name.clone());
            let peaks: Vec<(String, f64, f64)> = f.peaks.iter().filter(|r| r.spectrum == *k).map(|r| (r.label.clone(), r.area.value, r.area.se)).collect();
            match &x.rsf {
                Some(m) => {
                    let (rows, missing) = xps::quantify(&peaks, m);
                    for r in rows {
                        t.push(vec![name.clone(), r.name.clone(), r.peaks.join(" + "), num(r.area), num(r.area_se), num(r.rsf), num(r.atomic_pct), num(r.atomic_pct_se), String::new()]);
                    }
                    if !missing.is_empty() {
                        t.push(row(&name, "not quantified", format!("no sensitivity factor for: {}", missing.join(", "))));
                    }
                }
                None => {
                    for (l, a, se) in peaks {
                        t.push(vec![name.clone(), xps::line_key(&l), l, num(a), num(se), String::new(), String::new(), String::new(), "needs a sensitivity factor".into()]);
                    }
                }
            }
        }
        t.push(row("Note", "", "SE first order, covariances ignored; no corrections beyond your factors".into()));
        self.report("XPSQuant", "XPS quantification".into(), t);
    }
}

const FIT_RED: u32 = 0xD62728;

impl AdvFit {
    /// Settings for peak detection: preprocessing and baseline only (no peaks needed yet).
    fn settings_for_detect(&self) -> Result<Settings, String> {
        let mut tmp = AdvFit { peaks: vec![], ..self.clone_shallow() };
        tmp.peaks.push(PeakRow { label: "x".into(), shape: PeakShape::Gaussian, centre: 0.0, height: 1.0, fwhm: 1.0, ties: [TieSel::Free; 4] });
        tmp.settings()
    }

    pub(super) fn title(&self) -> &'static str {
        if self.xps.is_some() { "XPS analysis" } else { "Advanced spectral fitting" }
    }

    fn xps_run(&self) -> Option<XpsRun> {
        self.xps.as_ref().map(|o| XpsRun { rsf: o.rsf.clone(), rsf_path: o.rsf_path.clone(), axis: o.describe() })
    }

    fn clone_shallow(&self) -> AdvFit {
        AdvFit {
            books: self.books.clone(),
            crop: self.crop,
            spikes: self.spikes,
            smooth: self.smooth,
            normalize: self.normalize,
            norm_x: self.norm_x,
            base: self.base,
            poly_order: self.poly_order,
            regions: self.regions.clone(),
            lambda: self.lambda,
            asym: self.asym,
            iterations: self.iterations,
            anchors: self.anchors.clone(),
            half_width: self.half_width,
            peaks: vec![],
            offset: self.offset,
            global: self.global,
            weighting: self.weighting,
            bootstrap: self.bootstrap,
            seed: self.seed,
            ci_level: self.ci_level,
            detect_n: self.detect_n,
            detect_snr: self.detect_snr,
            map: self.map.clone(),
            mopts: self.mopts.clone(),
            tougaard_c: self.tougaard_c,
            xps: self.xps.clone(),
            err: String::new(),
        }
    }
}

fn col(short: &str, d: Designation, long: &str, units: &str, cells: Vec<String>) -> Column {
    let mut c = Column::new(short, d);
    c.long_name = long.into();
    c.units = units.into();
    c.cells = cells;
    c
}

fn num(v: f64) -> String {
    if v.is_finite() { data::fmt_num(v) } else { String::new() }
}

fn style(color: u32, dashed: bool, width: f32) -> crate::graph::LineStyle {
    crate::graph::LineStyle { color, dashed, width }
}

fn plot(book: &str, ycol: &str, label: &str, style: Option<crate::graph::LineStyle>, panel: usize) -> DataPlot {
    DataPlot { book: book.into(), ycol: ycol.into(), kind: PlotKind::Line, color: 0, label: Some(label.into()), style, panel }
}

fn curve(label: String, pts: Vec<(f64, f64)>, color: u32, dashed: bool, panel: usize) -> FitCurve {
    let mut c = FitCurve::simple(label, pts);
    c.color = Some(color);
    c.dashed = dashed;
    c.panel = panel;
    c
}

fn set_note(g: &mut Graph, panel: usize, lines: Vec<String>) {
    if g.panel_notes.len() <= panel {
        g.panel_notes.resize(panel + 1, vec![]);
    }
    g.panel_notes[panel] = lines;
}
