//! Spectroscopy menu: Raman E2g/A1g analysis, PL trion/A/B deconvolution and Raman maps,
//! based on established analysis scripts (see spectro.rs and MECHANICS.md).

use super::*;
use crate::data::Column;
use crate::graph::{Component, Label, LineStyle, Palette};
use crate::spectro::{self as sp, PlFit, RamanFit};
use crate::xunit::{SpecUnit, XConv};

mod strain_ui;
pub(super) use strain_ui::StrainDialog;

const REF_GREY: u32 = 0x999999;
const FIT_ORANGE: u32 = 0xD55E00;

pub(super) enum SpectroDialog {
    Raman { books: Vec<bool>, refs: Vec<bool>, mat: usize, single: bool, overlay: bool, gallery: bool, raw: bool, stacked: bool, unit: XConv, err: String },
    Pl {
        books: Vec<bool>,
        refs: Vec<bool>,
        mat: usize,
        tol_mev: f64,
        template: Option<usize>,
        single: bool,
        components: bool,
        overlay: bool,
        gallery: bool,
        lines: bool,
        bounds: bool,
        unit: XConv,
        err: String,
    },
    LaMaps { files: Vec<std::path::PathBuf>, o: LaOpts, err: String },
    Strain(Box<StrainDialog>),
}

/// Settings of the LA(M) map tool (la_maps.py); every value can be changed in the dialog.
#[derive(Clone)]
pub(super) struct LaOpts {
    pub la: (f64, f64),
    pub si: (f64, f64),
    pub contour: bool,
    pub pixels: bool,
    /// maps of the plain LA(M) counts (no Si normalisation)
    pub raw: bool,
    /// maps of LA(M)/Si (normalised to the Si band of the substrate)
    pub norm: bool,
    pub lines: bool,
    pub palette: Palette,
    pub reverse: bool,
    pub log: bool,
    /// one colour scale per quantity across all maps (la_maps.py)
    pub shared: bool,
    pub spectra: bool,
    pub stats: bool,
}

impl Default for LaOpts {
    fn default() -> Self {
        LaOpts {
            la: sp::LA_WINDOW,
            si: sp::SI_WINDOW,
            contour: true,
            pixels: false,
            raw: true,
            norm: true,
            lines: false,
            palette: Palette::Cividis,
            reverse: false,
            log: true,
            shared: true,
            spectra: false,
            stats: true,
        }
    }
}

impl SpectroDialog {
    pub(super) fn title(&self) -> String {
        match self {
            SpectroDialog::Raman { .. } => "Raman analysis · two modes (Voigt)".into(),
            SpectroDialog::Pl { .. } => "PL deconvolution · trion / A / B (Lorentz)".into(),
            SpectroDialog::LaMaps { .. } => "LA(M) maps · LA / Si".into(),
            SpectroDialog::Strain(_) => "Strain analysis · graphene / TMD presets".into(),
        }
    }
}

/// Words of a file name, lower case.
fn tokens(name: &str) -> Vec<String> {
    name.to_lowercase().split(|c: char| c.is_whitespace() || c == '_' || c == '-').filter(|t| !t.is_empty()).map(String::from).collect()
}

/// Untreated spectra by the scripts' naming ("pristine"; "untreated" also counts).
fn is_reference(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("pristine") || n.contains("untreated")
}

/// Leading number of a file name (the flake number in pipeline.py _flake_no).
fn flake_no(name: &str) -> Option<u32> {
    let t = name.trim_start();
    let d: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    d.parse().ok()
}

fn lighten(c: u32, f: f64) -> u32 {
    let ch = |s: u32| -> u32 {
        let v = ((c >> s) & 0xFF) as f64;
        ((v + (255.0 - v) * f).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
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

/// A reference set: each untreated spectrum (normalised) by flake number, and their mean.
struct Refs {
    by_flake: Vec<(Option<u32>, Vec<(f64, f64)>)>,
    mean: Vec<(f64, f64)>,
}

impl Refs {
    fn build(list: Vec<(Option<u32>, Vec<(f64, f64)>)>) -> Option<Refs> {
        if list.is_empty() {
            return None;
        }
        // common range, the first reference's grid (pipeline.py build_pristine_refs)
        let lo = list.iter().map(|(_, p)| p[0].0).fold(f64::MIN, f64::max);
        let hi = list.iter().map(|(_, p)| p[p.len() - 1].0).fold(f64::MAX, f64::min);
        let grid: Vec<f64> = list[0].1.iter().map(|p| p.0).filter(|x| *x >= lo && *x <= hi).collect();
        let mean = grid
            .iter()
            .map(|&x| (x, list.iter().map(|(_, p)| sp::interp0(p, x)).sum::<f64>() / list.len() as f64))
            .collect();
        Some(Refs { by_flake: list, mean })
    }
    /// The same flake's untreated spectrum if there is one, otherwise the mean.
    fn for_name(&self, name: &str) -> (Vec<(f64, f64)>, String) {
        let n = flake_no(name);
        if let Some((_, p)) = self.by_flake.iter().find(|(f, _)| f.is_some() && *f == n) {
            return (p.clone(), format!("untreated (same flake {})", n.unwrap()));
        }
        (self.mean.clone(), format!("untreated (mean of {})", self.by_flake.len()))
    }
}

impl App {
    pub(super) fn unique_book(&self, base: &str) -> String {
        let mut name = base.to_string();
        let mut k = 2;
        while self.project.books.iter().any(|b| b.name == name) {
            name = format!("{base} {k}");
            k += 1;
        }
        name
    }

    pub(super) fn unique_graph(&mut self, base: &str) -> String {
        let mut name = base.to_string();
        let mut k = 2;
        while self.project.graphs.iter().any(|g| g.name == name) {
            name = format!("{base} {k}");
            k += 1;
        }
        name
    }

    /// (x, y) of the first Y column of a workbook.
    pub(super) fn spectrum(&self, b: usize) -> Option<Vec<(f64, f64)>> {
        let c = self.first_y(b)?;
        Some(sp::sorted(self.project.books[b].xy(c)))
    }

    fn default_pick(&self, word: &str) -> Vec<bool> {
        let named: Vec<bool> = self.project.books.iter().map(|b| tokens(&b.name).iter().any(|t| t == word)).collect();
        let has_data: Vec<bool> = (0..self.project.books.len()).map(|b| self.first_y(b).is_some()).collect();
        if named.iter().any(|v| *v) {
            named.iter().zip(&has_data).map(|(a, b)| *a && *b).collect()
        } else {
            has_data
        }
    }

    pub(super) fn open_raman(&mut self) {
        if self.project.books.iter().all(|b| b.data_rows() == 0) {
            return self.message("Raman analysis", "Import your Raman spectra first (File ▸ Import Folder…).");
        }
        let books = self.default_pick("raman");
        let refs = self.project.books.iter().zip(&books).map(|(b, s)| *s && is_reference(&b.name)).collect();
        let mat = self.guess_material(&books, false).map_or(0, |g| g.0);
        let unit = XConv { show: SpecUnit::RamanShift, ..self.spec_unit(&books, SpecUnit::RamanShift) };
        self.dialog = Some(Dialog::Spectro(SpectroDialog::Raman {
            books,
            refs,
            mat,
            single: false,
            overlay: true,
            gallery: true,
            raw: false,
            stacked: true,
            unit,
            err: String::new(),
        }));
    }

    pub(super) fn open_pl(&mut self) {
        if self.project.books.iter().all(|b| b.data_rows() == 0) {
            return self.message("PL deconvolution", "Import your PL spectra first (File ▸ Import Folder…).");
        }
        let books = self.default_pick("pl");
        let refs = self.project.books.iter().zip(&books).map(|(b, s)| *s && is_reference(&b.name)).collect();
        let mat = self.guess_material(&books, true).map_or(0, |g| g.0);
        let unit = self.spec_unit(&books, SpecUnit::Ev);
        self.dialog = Some(Dialog::Spectro(SpectroDialog::Pl {
            books,
            refs,
            mat,
            tol_mev: sp::PL_CENTER_TOL * 1000.0,
            template: None,
            single: false,
            components: false,
            overlay: true,
            gallery: true,
            lines: false,
            bounds: false,
            unit,
            err: String::new(),
        }));
    }

    /// `--raman` / `--pl` on the command line: the dialog's default choices, run straight away.
    pub(super) fn auto_run(&mut self, what: &str) {
        if what == "--strain-dialog" {
            return self.open_strain();
        }
        if what == "--strain" {
            return self.auto_strain();
        }
        let word = match what {
            "--raman" => "raman",
            "--pl" => "pl",
            _ => return,
        };
        let books = self.default_pick(word);
        let chosen: Vec<usize> = (0..books.len()).filter(|&i| books[i]).collect();
        let reference: Vec<usize> = chosen.iter().copied().filter(|&b| is_reference(&self.project.books[b].name)).collect();
        let (mat, how) = self.guess_material(&books, word == "pl").unwrap_or((0, "not recognised, first preset"));
        let res = if word == "raman" {
            let unit = self.spec_unit(&books, SpecUnit::RamanShift);
            self.run_raman(&chosen, &reference, [false, true, true, false, true], mat, unit)
        } else {
            let o = PlOpts {
                mat,
                tol: sp::PL_CENTER_TOL,
                template: None,
                single: false,
                components: false,
                overlay: true,
                gallery: true,
                lines: false,
                bounds: false,
                unit: self.spec_unit(&books, SpecUnit::Ev),
            };
            self.run_pl(&chosen, &reference, o)
        };
        match res {
            Ok(()) => self.status = format!("{} · material {} ({how})", self.status, sp::MATERIALS[mat].name),
            Err(e) => self.message("Analysis", e),
        }
    }

    /// Default material for the chosen books: a material named in their names, else the one whose
    /// Raman windows hold the strongest Raman line of the project's spectra, else (PL) the one
    /// whose A exciton is nearest the PL maximum. Returns (index into MATERIALS, how), None when
    /// nothing is recognised.
    pub(super) fn guess_material(&self, chosen: &[bool], pl: bool) -> Option<(usize, &'static str)> {
        let names: Vec<&str> = (0..self.project.books.len()).filter(|&b| chosen.get(b) == Some(&true)).map(|b| self.project.books[b].name.as_str()).collect();
        if let Some(i) = sp::material_from_name(&names.join(" ")) {
            return Some((i, "named in the spectra"));
        }
        let raman_books = self.default_pick("raman");
        let raman: Vec<Vec<(f64, f64)>> = (0..raman_books.len()).filter(|&b| raman_books[b]).filter_map(|b| self.raman_spectrum(b)).collect();
        if let Some(i) = sp::guess_raman_material(&raman) {
            return Some((i, "from the strongest Raman line"));
        }
        if pl {
            let specs: Vec<Vec<(f64, f64)>> = (0..chosen.len()).filter(|&b| chosen[b]).filter_map(|b| self.pl_spectrum(b).ok()).collect();
            if let Some(i) = sp::guess_pl_material(&specs) {
                return Some((i, "from the PL maximum; MoSe2 and WSe2 overlap, check"));
            }
        }
        None
    }

    /// Unit choice of a Raman/PL run, with the laser line of the first chosen spectrum that has one.
    fn spec_unit(&self, chosen: &[bool], native: SpecUnit) -> XConv {
        let laser = (0..self.project.books.len()).filter(|&b| chosen.get(b) == Some(&true)).find_map(|b| self.project.books[b].laser_nm());
        XConv { native, show: native, laser_nm: laser, jacobian: false }
    }

    fn unit_row(ui: &mut egui::Ui, id: &str, unit: &mut XConv) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("X unit").color(c_muted()));
            super::dialogs::xunit_pick(ui, id, unit);
        });
        ui.label(
            RichText::new("Only how the X axis is drawn; fits and tables stay in cm⁻¹ / eV. Can be changed later under Axes.")
                .size(12.0)
                .color(c_muted()),
        );
    }

    /// Material preset picker shared by the Raman and PL dialogs.
    fn material_pick(ui: &mut egui::Ui, id: &str, mat: &mut usize) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Material").strong());
            egui::ComboBox::from_id_salt(id).selected_text(sp::MATERIALS[*mat].name).show_ui(ui, |ui| {
                for (i, m) in sp::MATERIALS.iter().enumerate() {
                    ui.selectable_value(mat, i, m.name);
                }
            });
            ui.label(RichText::new(sp::MATERIALS[*mat].note).size(12.0).color(c_muted()));
        });
    }

    /// Spectrum list with "use" and "untreated reference" ticks.
    fn pick_list(&self, ui: &mut egui::Ui, books: &mut Vec<bool>, refs: &mut Vec<bool>) {
        let n = self.project.books.len();
        books.resize(n, false);
        refs.resize(n, false);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Spectra ({} chosen)", books.iter().filter(|b| **b).count())).strong());
            if ui.small_button("All").clicked() {
                for (i, b) in books.iter_mut().enumerate() {
                    *b = self.first_y(i).is_some();
                }
            }
            if ui.small_button("None").clicked() {
                books.iter_mut().for_each(|b| *b = false);
            }
        });
        ui.label(RichText::new("Tick 'untreated' for the reference spectra (names with 'pristine' are preset).").size(12.0).color(c_muted()));
        egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
            egui::Grid::new("spectro_pick").num_columns(2).spacing([16.0, 2.0]).show(ui, |ui| {
                for i in 0..n {
                    let ok = self.first_y(i).is_some();
                    let name = &self.project.books[i].name;
                    ui.add_enabled(ok, egui::Checkbox::new(&mut books[i], name.as_str()));
                    ui.add_enabled(ok && books[i], egui::Checkbox::new(&mut refs[i], "untreated"));
                    ui.end_row();
                }
            });
        });
    }

    /// Body of the Raman / PL dialogs; returns false when the dialog should close.
    pub(super) fn spectro_dialog(&mut self, ui: &mut egui::Ui, sd: &mut SpectroDialog) -> bool {
        let mut keep = true;
        match sd {
            SpectroDialog::Strain(d) => keep = self.strain_dialog(ui, d),
            SpectroDialog::Raman { books, refs, mat, single, overlay, gallery, raw, stacked, unit, err } => {
                Self::material_pick(ui, "raman_mat", mat);
                let m = &sp::MATERIALS[*mat];
                let (w0, w1) = (&m.raman[0], &m.raman[1]);
                ui.label(
                    RichText::new(format!(
                        "Two Voigt peaks in {:.0}–{:.0} cm⁻¹ over the 10th-percentile background: {} {:.0}–{:.0}, {} {:.0}–{:.0} cm⁻¹.",
                        m.raman_xlim.0, m.raman_xlim.1, w0.name, w0.lo, w0.hi, w1.name, w1.lo, w1.hi
                    ))
                    .size(12.5)
                    .color(c_muted()),
                );
                ui.add_space(4.0);
                self.pick_list(ui, books, refs);
                ui.add_space(6.0);
                ui.label(RichText::new("Make").strong());
                ui.checkbox(single, "a full-range graph of each spectrum with peak labels (100–900 cm⁻¹)");
                ui.checkbox(overlay, format!("an overlay of the fits ({:.0}–{:.0} cm⁻¹) with the untreated reference", m.raman_xlim.0, m.raman_xlim.1));
                let la = m.la_line.map(|l| format!(", with LA(M) at {l:.0} cm⁻¹")).unwrap_or_default();
                ui.checkbox(gallery, format!("a gallery, normalised to the {}/{} maximum{la}", w0.name, w1.name));
                ui.checkbox(raw, "a raw gallery (as measured; reference scaled to the same Si peak, 510–530 cm⁻¹)");
                ui.checkbox(stacked, format!("stacked {}/{} fits and a graph of the shifts vs. untreated", w0.name, w1.name));
                Self::unit_row(ui, "raman_xunit", unit);
                if !err.is_empty() {
                    ui.colored_label(c_error(), err.as_str());
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary(ui, "Analyse").clicked() {
                        let chosen: Vec<usize> = (0..books.len()).filter(|&i| books[i]).collect();
                        let reference: Vec<usize> = (0..refs.len()).filter(|&i| refs[i] && books[i]).collect();
                        if chosen.is_empty() {
                            *err = "Tick at least one spectrum.".into();
                        } else {
                            match self.run_raman(&chosen, &reference, [*single, *overlay, *gallery, *raw, *stacked], *mat, *unit) {
                                Ok(()) => keep = false,
                                Err(e) => *err = e,
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            }
            SpectroDialog::Pl { books, refs, mat, tol_mev, template, single, components, overlay, gallery, lines, bounds, unit, err } => {
                Self::material_pick(ui, "pl_mat", mat);
                let m = &sp::MATERIALS[*mat];
                let peaks: Vec<String> = m.pl.iter().map(|p| format!("{} {:.2}", p.label, p.center)).collect();
                ui.label(
                    RichText::new(format!(
                        "{} Lorentzians in {}–{} eV over the window minimum: {} eV. \
                         Up to {} starts with ±{:.0} % perturbed seeds until R² ≥ {}.",
                        m.pl.len(),
                        m.pl_fit.0,
                        m.pl_fit.1,
                        peaks.join(", "),
                        sp::PL_MAX_RETRY,
                        sp::PL_PERTURB * 100.0,
                        sp::PL_R2_TARGET
                    ))
                    .size(12.5)
                    .color(c_muted()),
                );
                ui.add_space(4.0);
                self.pick_list(ui, books, refs);
                ui.add_space(6.0);
                egui::Grid::new("pl_opts").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new("Centre tolerance").color(c_muted()));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(tol_mev).range(0.0..=100.0).speed(0.5).suffix(" meV"));
                        ui.label(RichText::new("0 = centres fixed").size(12.0).color(c_muted()));
                    });
                    ui.end_row();
                    ui.label(RichText::new("Extra component").color(c_muted()));
                    let names: Vec<String> = self.project.books.iter().map(|b| b.name.clone()).collect();
                    let shown = template.and_then(|t| names.get(t).cloned()).unwrap_or_else(|| "none".into());
                    egui::ComboBox::from_id_salt("pl_template").selected_text(shown).width(240.0).show_ui(ui, |ui| {
                        ui.selectable_value(template, None, "none");
                        for (i, n) in names.iter().enumerate() {
                            ui.selectable_value(template, Some(i), n);
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.label(
                        RichText::new("e.g. the emission of the dopant film, added as a freely scaled template").size(12.0).color(c_muted()),
                    );
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.label(RichText::new("Make").strong());
                ui.checkbox(single, format!("a graph of each spectrum ({:.2}–{:.2} eV) with the untreated reference", m.pl_plot.0, m.pl_plot.1));
                ui.add_enabled(*single, egui::Checkbox::new(components, "… with the fitted components"));
                ui.checkbox(overlay, "an area-normalised overlay");
                ui.checkbox(gallery, "a gallery of all fits with their trion/A ratio");
                ui.checkbox(lines, format!("sharp lines above the PL ({:.2}–{:.2} eV on a Raman-shift axis)", m.lines_ev.0, m.lines_ev.1));
                ui.checkbox(bounds, "a bounds check: refit with ±30 meV and flag parameters at their limits");
                Self::unit_row(ui, "pl_xunit", unit);
                if !err.is_empty() {
                    ui.colored_label(c_error(), err.as_str());
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary(ui, "Deconvolve").clicked() {
                        let chosen: Vec<usize> = (0..books.len()).filter(|&i| books[i]).collect();
                        let reference: Vec<usize> = (0..refs.len()).filter(|&i| refs[i] && books[i]).collect();
                        if chosen.is_empty() {
                            *err = "Tick at least one spectrum.".into();
                        } else {
                            let opts = PlOpts {
                                mat: *mat,
                                tol: *tol_mev / 1000.0,
                                template: *template,
                                single: *single,
                                components: *components,
                                overlay: *overlay,
                                gallery: *gallery,
                                lines: *lines,
                                bounds: *bounds,
                                unit: *unit,
                            };
                            match self.run_pl(&chosen, &reference, opts) {
                                Ok(()) => keep = false,
                                Err(e) => *err = e,
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            }
            SpectroDialog::LaMaps { files, o, err } => {
                ui.label(
                    RichText::new(
                        "LabSpec map exports: the LA(M) band and the Si band are summed per point and drawn as maps. \
                         The colour limits, colours and style can be changed later in each graph's properties.",
                    )
                    .size(12.5)
                    .color(c_muted()),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Add map files…").clicked() {
                        if let Some(v) = rfd::FileDialog::new()
                            .add_filter("LabSpec map export", &["txt", "tsv", "dat"])
                            .add_filter("All files", &["*"])
                            .pick_files()
                        {
                            for p in v {
                                if !files.contains(&p) {
                                    files.push(p);
                                }
                            }
                        }
                    }
                    if !files.is_empty() && ui.button("Clear").clicked() {
                        files.clear();
                    }
                });
                egui::ScrollArea::vertical().max_height(120.0).id_salt("la_files").show(ui, |ui| {
                    if files.is_empty() {
                        ui.label(RichText::new("No files yet.").color(c_muted()));
                    }
                    let mut drop = None;
                    for (i, f) in files.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.small_button("✕").clicked() {
                                drop = Some(i);
                            }
                            ui.label(f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                        });
                    }
                    if let Some(i) = drop {
                        files.remove(i);
                    }
                });
                ui.add_space(6.0);
                egui::Grid::new("la_opts").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                    let win = |ui: &mut egui::Ui, w: &mut (f64, f64)| {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut w.0).speed(1.0).range(0.0..=5000.0));
                            ui.label("–");
                            ui.add(egui::DragValue::new(&mut w.1).speed(1.0).range(0.0..=5000.0));
                            ui.label("cm⁻¹");
                        });
                    };
                    ui.label(RichText::new("LA(M) window").color(c_muted()));
                    win(ui, &mut o.la);
                    ui.end_row();
                    ui.label(RichText::new("Si window").color(c_muted()));
                    win(ui, &mut o.si);
                    ui.end_row();
                    ui.label(RichText::new("Colours").color(c_muted()));
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("la_palette").selected_text(o.palette.name()).show_ui(ui, |ui| {
                            for p in Palette::ALL {
                                ui.selectable_value(&mut o.palette, p, p.name());
                            }
                        });
                        ui.checkbox(&mut o.reverse, "Reversed");
                    });
                    ui.end_row();
                    ui.label(RichText::new("Colour scale").color(c_muted()));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut o.log, "Log10");
                        ui.checkbox(&mut o.shared, "same limits for all maps");
                    });
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.label(RichText::new("Make").strong());
                ui.horizontal(|ui| {
                    ui.label("Maps of");
                    ui.checkbox(&mut o.raw, "LA(M) counts (not normalised)");
                    ui.checkbox(&mut o.norm, "LA(M)/Si (normalised to the Si band)");
                });
                ui.checkbox(&mut o.contour, "filled contour maps");
                ui.add_enabled(o.contour, egui::Checkbox::new(&mut o.lines, "… with contour lines"));
                ui.checkbox(&mut o.pixels, "pixel maps (one square per measured point)");
                ui.checkbox(&mut o.spectra, "a spectra check: mean of the top 10 % vs. bottom 50 % of the LA(M) sums");
                let stat_of = if o.norm { "LA(M)/Si" } else { "LA(M) counts" };
                ui.checkbox(&mut o.stats, format!("a table of {stat_of} per map (maximum, written area, outside)"));
                if !err.is_empty() {
                    ui.colored_label(c_error(), err.as_str());
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary(ui, "Make maps").clicked() {
                        if files.is_empty() {
                            *err = "Add at least one map file.".into();
                        } else if !o.raw && !o.norm {
                            *err = "Tick LA(M) counts, LA(M)/Si or both.".into();
                        } else if !(o.la.1 > o.la.0 && (!o.norm || o.si.1 > o.si.0)) {
                            *err = "Each window needs a lower and a higher end.".into();
                        } else {
                            match self.run_la_maps(files, o) {
                                Ok(()) => keep = false,
                                Err(e) => *err = e,
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            }
        }
        keep
    }

    // ── Raman ────────────────────────────────────────────────────────────────

    fn raman_spectrum(&self, b: usize) -> Option<Vec<(f64, f64)>> {
        Some(sp::raman_to_shift(&self.spectrum(b)?, self.project.books[b].laser_nm()))
    }

    fn run_raman(&mut self, chosen: &[usize], reference: &[usize], make: [bool; 5], mat: usize, unit: XConv) -> Result<(), String> {
        let [single, overlay, gallery, raw, stacked] = make;
        let m = &sp::MATERIALS[mat.min(sp::MATERIALS.len() - 1)];
        let (n0, n1) = (m.raman[0].name, m.raman[1].name);
        let refs = Refs::build(
            reference
                .iter()
                .filter_map(|&b| {
                    let s = self.raman_spectrum(b)?;
                    Some((flake_no(&self.project.books[b].name), sp::raman_norm(&s, m)?.0))
                })
                .collect(),
        );
        let mut fits: Vec<(usize, Vec<(f64, f64)>, RamanFit)> = vec![];
        let mut failed: Vec<String> = vec![];
        for &b in chosen {
            let name = self.project.books[b].name.clone();
            let Some(s) = self.raman_spectrum(b) else { continue };
            match sp::raman_fit(&s, m) {
                Ok(f) => fits.push((b, s, f)),
                Err(e) => failed.push(format!("{name}: {e}")),
            }
        }
        if fits.is_empty() {
            return Err(failed.join("\n"));
        }
        let is_ref = |b: usize| reference.contains(&b);
        let mean = |k: usize| {
            let v: Vec<f64> = fits.iter().filter(|f| is_ref(f.0)).map(|f| f.2.peaks[k].pos).collect();
            if v.is_empty() { f64::NAN } else { v.iter().sum::<f64>() / v.len() as f64 }
        };
        let (e0, a0) = (mean(0), mean(1));

        // results table (pipeline.py analyse_raman + make_raman_modes)
        let head = [
            "Spectrum".to_string(), format!("{n0} (cm⁻¹)"), "±".into(), "FWHM".into(), "±".into(), format!("{n1} (cm⁻¹)"), "±".into(),
            "FWHM".into(), "±".into(), format!("Δω {n1}−{n0}"), format!("Δ{n0} vs untreated"),
            format!("Δ{n1} vs untreated"), format!("σ/γ {n0}"), format!("σ/γ {n1}"), "Background".into(), "R²".into(), "Red. χ²".into(), "Fit status".into(),
        ];
        let mut t = vec![head.to_vec()];
        for (b, _, f) in &fits {
            let (e, a) = (&f.peaks[0], &f.peaks[1]);
            t.push(vec![
                self.project.books[*b].name.clone(),
                format!("{:.2}", e.pos),
                format!("{:.2}", e.pos_err),
                format!("{:.2}", e.fwhm),
                format!("{:.2}", e.fwhm_err),
                format!("{:.2}", a.pos),
                format!("{:.2}", a.pos_err),
                format!("{:.2}", a.fwhm),
                format!("{:.2}", a.fwhm_err),
                format!("{:.2}", a.pos - e.pos),
                if e0.is_finite() { format!("{:+.2}", e.pos - e0) } else { "--".into() },
                if a0.is_finite() { format!("{:+.2}", a.pos - a0) } else { "--".into() },
                format!("{:.2}/{:.2}", e.sigma, e.gamma),
                format!("{:.2}/{:.2}", a.sigma, a.gamma),
                format!("{:.1}", f.bg),
                format!("{:.4}", f.fit.r2),
                format!("{:.4}", f.fit.redchi),
                format!(
                    "{} ({} iterations){}",
                    f.fit.status,
                    f.fit.iterations,
                    if raman_at_edge(f, m) { " · peak at window edge: wrong material or window?" } else { "" }
                ),
            ]);
        }
        if e0.is_finite() {
            t.push(vec![String::new(); head.len()]);
            let mut row = vec![String::new(); head.len()];
            row[0] = format!("untreated mean ({} spectra)", fits.iter().filter(|f| is_ref(f.0)).count());
            row[1] = format!("{e0:.2}");
            row[5] = format!("{a0:.2}");
            t.push(row);
        }
        for f in &failed {
            let mut row = vec![String::new(); head.len()];
            row[0] = f.clone();
            t.push(row);
        }

        // parameter workbook: one row per spectrum
        let names: Vec<String> = fits.iter().map(|f| self.project.books[f.0].name.clone()).collect();
        let xs = index_or_numbers(&names);
        let pick = |g: &dyn Fn(&RamanFit) -> f64| fits.iter().map(|f| num(g(&f.2))).collect::<Vec<_>>();
        let mut wb = Workbook::new(&self.unique_book("Raman modes"));
        wb.columns = vec![
            col("A", Designation::Label, "Spectrum", "", names.clone()),
            col("B", Designation::X, xs.0, "", xs.1),
            col("C", Designation::Y, n0, "cm⁻¹", pick(&|f| f.peaks[0].pos)),
            col("D", Designation::YError, &format!("{n0} err"), "cm⁻¹", pick(&|f| f.peaks[0].pos_err)),
            col("E", Designation::Y, n1, "cm⁻¹", pick(&|f| f.peaks[1].pos)),
            col("F", Designation::YError, &format!("{n1} err"), "cm⁻¹", pick(&|f| f.peaks[1].pos_err)),
            col("G", Designation::Y, &format!("FWHM {n0}"), "cm⁻¹", pick(&|f| f.peaks[0].fwhm)),
            col("H", Designation::Y, &format!("FWHM {n1}"), "cm⁻¹", pick(&|f| f.peaks[1].fwhm)),
            col("I", Designation::Y, &format!("Δω {n1}−{n0}"), "cm⁻¹", pick(&|f| f.peaks[1].pos - f.peaks[0].pos)),
            col("J", Designation::Y, &format!("Δ{n0} vs untreated"), "cm⁻¹", pick(&|f| f.peaks[0].pos - e0)),
            col("K", Designation::YError, &format!("Δ{n0} err"), "cm⁻¹", pick(&|f| f.peaks[0].pos_err)),
            col("L", Designation::Y, &format!("Δ{n1} vs untreated"), "cm⁻¹", pick(&|f| f.peaks[1].pos - a0)),
            col("M", Designation::YError, &format!("Δ{n1} err"), "cm⁻¹", pick(&|f| f.peaks[1].pos_err)),
            col("N", Designation::Y, "R²", "", pick(&|f| f.fit.r2)),
        ];
        wb.rows = names.len().max(32);
        let modes_book = wb.name.clone();
        self.project.books.push(wb);

        // curves for the graphs go into one workbook of X/Y pairs
        let mut cw = Workbook::new(&self.unique_book("Raman curves"));
        cw.columns.clear();
        let add_pair = |cw: &mut Workbook, label: &str, pts: &[(f64, f64)]| -> String {
            let xs = data::col_letter(cw.columns.len());
            let ys = data::col_letter(cw.columns.len() + 1);
            cw.columns.push(col(&xs, Designation::X, "Raman shift", "cm⁻¹", pts.iter().map(|p| num(p.0)).collect()));
            cw.columns.push(col(&ys, Designation::Y, label, "", pts.iter().map(|p| num(p.1)).collect()));
            ys
        };
        let mut graphs: Vec<Graph> = vec![];
        let base_book = cw.name.clone();

        if single {
            for (b, s, _) in &fits {
                let name = self.project.books[*b].name.clone();
                let full = sp::window(s, sp::RAMAN_FULL_XLIM);
                let ycol = add_pair(&mut cw, &name, &full);
                let mut g = Graph::new(&format!("Raman {name}"));
                g.x_title = "Raman shift (cm⁻¹)".into();
                g.y_title = "Raman intensity (cts)".into();
                g.x_range = Some(sp::RAMAN_FULL_XLIM);
                g.plots.push(plot(&base_book, &ycol, &name, Some(style(0x000000, false, 1.2)), 0));
                if let (Some(r), false) = (&refs, is_ref(*b)) {
                    if let Some((_, peak, base)) = sp::raman_norm(s, m) {
                        let (rp, label) = r.for_name(&name);
                        let scaled: Vec<(f64, f64)> = rp.iter().map(|&(x, y)| (x, y * peak + base)).collect();
                        g.fits.push(curve(label, scaled, REF_GREY, false, 0));
                    }
                }
                let ys: Vec<f64> = full.iter().map(|p| p.1).collect();
                for i in sp::find_peaks(&ys, sp::RAMAN_PROMINENCE, sp::RAMAN_DISTANCE) {
                    g.labels.push(Label { x: full[i].0, y: full[i].1, text: format!("{:.0}", full[i].0), panel: 0 });
                }
                graphs.push(g);
            }
        }
        if overlay {
            let mut g = Graph::new("Raman overlay");
            g.x_title = "Raman shift (cm⁻¹)".into();
            g.y_title = "Raman intensity (cts)".into();
            g.x_range = Some(m.raman_xlim);
            for (i, (b, s, f)) in fits.iter().enumerate() {
                let name = self.project.books[*b].name.clone();
                let c = sp::OVERLAY_COLORS[i % sp::OVERLAY_COLORS.len()];
                let ycol = add_pair(&mut cw, &name, &sp::window(s, m.raman_xlim));
                let mut p = plot(&base_book, &ycol, &format!("{name} (data)"), Some(style(lighten(c, 0.7), false, 0.8)), 0);
                p.label = Some(name.clone());
                g.plots.push(p);
                let mut fc = curve(format!("{name} fit"), f.curve.clone(), c, false, 0);
                fc.components = f.components.iter().map(|pts| Component { label: String::new(), color: c, pts: pts.clone() }).collect();
                fc.base = f.bg;
                g.fits.push(fc);
                for pk in &f.peaks {
                    g.labels.push(Label {
                        x: pk.pos,
                        y: pk.height,
                        text: format!("{} {:.1} cm⁻¹ · FWHM {:.2}", pk.name, pk.pos, pk.fwhm),
                        panel: 0,
                    });
                }
            }
            if let Some(r) = &refs {
                if !fits.iter().any(|f| is_ref(f.0)) {
                    if let Some((_, peak, base)) = sp::raman_norm(&fits[0].1, m) {
                        let name0 = self.project.books[fits[0].0].name.clone();
                        let (rp, label) = r.for_name(&name0);
                        let scaled = sp::window(&rp, m.raman_xlim).iter().map(|&(x, y)| (x, y * peak + base)).collect();
                        g.fits.push(curve(label, scaled, 0x737373, true, 0));
                    }
                }
            }
            graphs.push(g);
        }
        if gallery {
            // pipeline.py make_raman_full_gallery: 150–480 cm⁻¹, normalised, LA(M) marked
            let xl = if m.la_line.is_some() { (150.0, 480.0) } else { (m.raman_xlim.0 - 50.0, m.raman_xlim.1 + 30.0) };
            let mut g = Graph::new("Raman gallery");
            g.x_title = "Raman shift (cm⁻¹)".into();
            g.y_title = "Intensity (norm.)".into();
            g.x_range = Some(xl);
            g.y_range = Some((-0.05, 1.2));
            g.gallery_cols = 3;
            g.markers = m.la_line.into_iter().collect();
            for (i, (b, s, _)) in fits.iter().enumerate() {
                let name = self.project.books[*b].name.clone();
                let Some((norm, _, _)) = sp::raman_norm(s, m) else { continue };
                let ycol = add_pair(&mut cw, &format!("{name} (norm.)"), &sp::window(&norm, xl));
                g.plots.push(plot(&base_book, &ycol, &name, Some(style(0x000000, false, 1.0)), i));
                if let (Some(r), false) = (&refs, is_ref(*b)) {
                    let (rp, label) = r.for_name(&name);
                    g.fits.push(curve(label, sp::window(&rp, xl), REF_GREY, false, i));
                }
                set_note(&mut g, i, vec![name]);
            }
            graphs.push(g);
        }
        if raw {
            // pipeline.py make_raman_raw_gallery: as exported; reference scaled to the same Si peak
            let raw_refs: Vec<(Option<u32>, Vec<(f64, f64)>)> = reference
                .iter()
                .filter_map(|&b| {
                    let s = self.raman_spectrum(b)?;
                    let si = sp::si_band(&s)?;
                    Some((flake_no(&self.project.books[b].name), s.iter().map(|&(x, y)| (x, y / si)).collect()))
                })
                .collect();
            let rr = Refs::build(raw_refs);
            let mut g = Graph::new("Raman raw gallery");
            g.x_title = "Raman shift (cm⁻¹)".into();
            g.y_title = "Intensity (counts)".into();
            g.gallery_cols = 3;
            for (i, (b, s, _)) in fits.iter().enumerate() {
                let name = self.project.books[*b].name.clone();
                let ycol = add_pair(&mut cw, &format!("{name} (raw)"), s);
                g.plots.push(plot(&base_book, &ycol, &name, Some(style(0x000000, false, 0.9)), i));
                if let (Some(r), Some(si), false) = (&rr, sp::si_band(s), is_ref(*b)) {
                    let (rp, label) = r.for_name(&name);
                    g.fits.push(curve(label, rp.iter().map(|&(x, y)| (x, y * si)).collect(), 0x8C8C8C, false, i));
                }
                set_note(&mut g, i, vec![name]);
            }
            graphs.push(g);
        }
        if stacked {
            // pipeline.py make_raman_modes (a): window data and fit normalised to the fit maximum,
            // stacked 1.15 apart; dotted lines at the untreated mean positions
            let mut g = Graph::new("Raman modes (stacked)");
            g.x_title = "Raman shift (cm⁻¹)".into();
            g.y_title = "Intensity (normalized, offset)".into();
            g.x_range = Some(m.stacked_xlim);
            g.hide_y_ticks = true;
            g.legend = false;
            g.markers = [e0, a0].into_iter().filter(|v| v.is_finite()).collect();
            let n = fits.len();
            for (i, (b, _, f)) in fits.iter().enumerate() {
                let name = self.project.books[*b].name.clone();
                let off = (n - 1 - i) as f64 * 1.15;
                let h = f.curve.iter().map(|p| p.1 - f.bg).fold(f64::MIN, f64::max).max(1e-12);
                let data: Vec<(f64, f64)> = f.window.iter().map(|&(x, y)| (x, (y - f.bg) / h + off)).collect();
                let ycol = add_pair(&mut cw, &format!("{name} (stacked)"), &data);
                g.plots.push(plot(&base_book, &ycol, &name, Some(style(0x8C8C8C, false, 0.8)), 0));
                let c = sp::OVERLAY_COLORS[i % sp::OVERLAY_COLORS.len()];
                let fitc: Vec<(f64, f64)> = f.curve.iter().map(|&(x, y)| (x, (y - f.bg) / h + off)).collect();
                g.fits.push(curve(name.clone(), fitc, if c == 0 { 0x1F232B } else { c }, false, 0));
                g.labels.push(Label { x: m.stacked_xlim.0 + 1.0, y: off + 0.35, text: name, panel: 0 });
            }
            graphs.push(g);
            // (b) shifts vs untreated mean, with fit errors
            let mut g = Graph::new("Raman shifts vs untreated");
            g.x_title = xs_title(&names);
            g.y_title = "Shift vs. untreated mean (cm⁻¹)".into();
            for (k, ycol) in ["J", "L"].iter().enumerate() {
                g.plots.push(DataPlot {
                    book: modes_book.clone(),
                    ycol: ycol.to_string(),
                    kind: PlotKind::Scatter,
                    color: k + 1,
                    label: Some([n0, n1][k].into()),
                    style: None,
                    panel: 0,
                });
            }
            if e0.is_finite() {
                graphs.push(g);
            }
        }
        if !cw.columns.is_empty() {
            cw.rows = cw.data_rows().max(32);
            self.project.books.push(cw);
        }
        tag_units(&mut graphs, unit);
        self.push_graphs(graphs);
        let ok = fits.len();
        self.report("RamanFit", format!("Raman {n0}/{n1} Voigt fits of {ok} spectra ({})", m.name), t);
        let edge = fits.iter().filter(|f| raman_at_edge(&f.2, m)).count();
        self.status = format!(
            "Raman analysis: {ok} spectra fitted{}{}",
            if failed.is_empty() { String::new() } else { format!(", {} failed", failed.len()) },
            if edge > 0 { format!(", {edge} with a peak at its window edge") } else { String::new() }
        );
        if edge * 2 > ok {
            self.message(
                "Raman analysis",
                format!(
                    "In {edge} of {ok} spectra a fitted peak sits on the edge of its {} window. The material preset probably \
                     doesn't match the sample; choose another under Spectroscopy ▸ Raman.",
                    m.name
                ),
            );
        }
        Ok(())
    }

    // ── PL ───────────────────────────────────────────────────────────────────

    fn pl_spectrum(&self, b: usize) -> Result<Vec<(f64, f64)>, String> {
        let s = self.spectrum(b).ok_or("no data")?;
        let book = &self.project.books[b];
        let x_label = self.first_y(b).and_then(|c| book.x_for(c)).map(|i| format!("{} {}", book.columns[i].units, book.columns[i].long_name)).unwrap_or_default();
        sp::pl_to_ev(&s, book.laser_nm(), &x_label)
    }

    fn run_pl(&mut self, chosen: &[usize], reference: &[usize], o: PlOpts) -> Result<(), String> {
        let m = &sp::MATERIALS[o.mat.min(sp::MATERIALS.len() - 1)];
        let template = match o.template {
            Some(t) => Some(self.pl_spectrum(t).map_err(|e| format!("Template: {e}"))?),
            None => None,
        };
        let refs = Refs::build(
            reference
                .iter()
                .filter_map(|&b| {
                    let s = self.pl_spectrum(b).ok()?;
                    Some((flake_no(&self.project.books[b].name), sp::pl_norm(&s, m)?.0))
                })
                .collect(),
        );
        let mut fits: Vec<(usize, Vec<(f64, f64)>, PlFit, Option<PlFit>)> = vec![];
        let mut failed = vec![];
        for &b in chosen {
            let name = self.project.books[b].name.clone();
            let s = match self.pl_spectrum(b) {
                Ok(s) => s,
                Err(e) => {
                    failed.push(format!("{name}: {e}"));
                    continue;
                }
            };
            match sp::pl_fit(&s, o.tol, template.as_deref(), m) {
                Ok(f) => {
                    let wide = if o.bounds { sp::pl_fit(&s, sp::PL_CENTER_TOL_WIDE, template.as_deref(), m).ok() } else { None };
                    fits.push((b, s, f, wide));
                }
                Err(e) => failed.push(format!("{name}: {e}")),
            }
        }
        if fits.is_empty() {
            return Err(failed.join("\n"));
        }
        let is_ref = |b: usize| reference.contains(&b);
        let ref_ratios: Vec<f64> = fits.iter().filter(|f| is_ref(f.0)).map(|f| f.2.ratio).filter(|r| r.is_finite()).collect();
        let r0 = (!ref_ratios.is_empty()).then(|| ref_ratios.iter().sum::<f64>() / ref_ratios.len() as f64);

        // results table (pipeline.py analyse_pl stats + write_ratio_table)
        let mut head: Vec<String> = ["Spectrum", "Trion/A area ratio", "±", "ρ(trion, A)", "Reduction vs untreated"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        for pk in m.pl {
            head.extend([
                format!("{} centre (eV)", pk.label),
                "±".into(),
                "FWHM (meV)".into(),
                "±".into(),
                "Height (cts)".into(),
                "±".into(),
                "Area (cts·eV)".into(),
                "±".into(),
            ]);
        }
        head.extend(["Template scale", "R²", "Red. χ²", "AIC", "BIC", "N points", "N free", "Starts", "At limit", "Note", "Fit status"].map(String::from));
        if o.bounds {
            head.push("Ratio with ±30 meV".into());
        }
        let mut t = vec![head.clone()];
        for (b, _, f, wide) in &fits {
            let mut row = vec![
                self.project.books[*b].name.clone(),
                format!("{:.4}", f.ratio),
                format!("{:.4}", f.ratio_err),
                format!("{:+.3}", f.corr),
                match r0 {
                    Some(r0) if f.ratio > 0.0 => format!("{:.1}", r0 / f.ratio),
                    _ => "--".into(),
                },
            ];
            for pk in &f.peaks {
                row.extend([
                    format!("{:.5}", pk.center),
                    format!("{:.5}", pk.center_err),
                    format!("{:.2}", pk.fwhm_mev),
                    format!("{:.2}", pk.fwhm_err_mev),
                    format!("{:.1}", pk.height),
                    format!("{:.1}", pk.height_err),
                    format!("{:.4}", pk.area),
                    format!("{:.4}", pk.area_err),
                ]);
            }
            let limits: Vec<String> =
                f.peaks.iter().flat_map(|p| p.at_limit.iter().map(move |l| format!("{} {l}", p.label))).collect();
            row.extend([
                f.template_scale.map(|v| format!("{v:.4}")).unwrap_or_default(),
                format!("{:.5}", f.fit.r2),
                format!("{:.4}", f.fit.redchi),
                format!("{:.2}", f.fit.aic),
                format!("{:.2}", f.fit.bic),
                f.fit.n.to_string(),
                f.fit.nvary.to_string(),
                f.attempts.to_string(),
                limits.join(", "),
                f.warning.clone().unwrap_or_default(),
                format!("{} ({} iterations)", f.fit.status, f.fit.iterations),
            ]);
            if o.bounds {
                row.push(wide.as_ref().map(|w| format!("{:.4}", w.ratio)).unwrap_or_else(|| "--".into()));
            }
            t.push(row);
        }
        if let Some(r0) = r0 {
            let mut row = vec![String::new(); head.len()];
            row[0] = format!("untreated mean ({} spectra)", ref_ratios.len());
            row[1] = format!("{r0:.4}");
            t.push(vec![String::new(); head.len()]);
            t.push(row);
        }
        for f in &failed {
            let mut row = vec![String::new(); head.len()];
            row[0] = f.clone();
            t.push(row);
        }

        // parameter workbook
        let names: Vec<String> = fits.iter().map(|f| self.project.books[f.0].name.clone()).collect();
        let xs = index_or_numbers(&names);
        let pick = |g: &dyn Fn(&PlFit) -> f64| fits.iter().map(|f| num(g(&f.2))).collect::<Vec<_>>();
        let mut wb = Workbook::new(&self.unique_book("PL fits"));
        wb.columns = vec![
            col("A", Designation::Label, "Spectrum", "", names.clone()),
            col("B", Designation::X, xs.0, "", xs.1),
            col("C", Designation::Y, "Trion/A area ratio", "", pick(&|f| f.ratio)),
            col("D", Designation::YError, "Ratio err", "", pick(&|f| f.ratio_err)),
            col("E", Designation::Y, "Trion centre", "eV", pick(&|f| f.peaks[0].center)),
            col("F", Designation::Y, "A centre", "eV", pick(&|f| f.peaks[1].center)),
            col("G", Designation::Y, "B centre", "eV", pick(&|f| f.peaks.get(2).map_or(f64::NAN, |p| p.center))),
            col("H", Designation::Y, "Trion FWHM", "meV", pick(&|f| f.peaks[0].fwhm_mev)),
            col("I", Designation::Y, "A FWHM", "meV", pick(&|f| f.peaks[1].fwhm_mev)),
            col("J", Designation::Y, "B FWHM", "meV", pick(&|f| f.peaks.get(2).map_or(f64::NAN, |p| p.fwhm_mev))),
            col("K", Designation::Y, "Trion area", "cts·eV", pick(&|f| f.peaks[0].area)),
            col("L", Designation::Y, "A area", "cts·eV", pick(&|f| f.peaks[1].area)),
            col("M", Designation::Y, "R²", "", pick(&|f| f.fit.r2)),
        ];
        wb.rows = names.len().max(32);
        let fits_book = wb.name.clone();
        self.project.books.push(wb);

        let mut cw = Workbook::new(&self.unique_book("PL curves"));
        cw.columns.clear();
        let base_book = cw.name.clone();
        let add_pair = |cw: &mut Workbook, xlabel: (&str, &str), label: &str, pts: &[(f64, f64)]| -> String {
            let xs = data::col_letter(cw.columns.len());
            let ys = data::col_letter(cw.columns.len() + 1);
            cw.columns.push(col(&xs, Designation::X, xlabel.0, xlabel.1, pts.iter().map(|p| num(p.0)).collect()));
            cw.columns.push(col(&ys, Designation::Y, label, "", pts.iter().map(|p| num(p.1)).collect()));
            ys
        };
        let ev = ("Energy", "eV");
        let mut graphs: Vec<Graph> = vec![];
        let ref_for = |name: &str, s: &[(f64, f64)]| -> Option<(Vec<(f64, f64)>, String)> {
            let r = refs.as_ref()?;
            let (_, area, off) = sp::pl_norm(s, m)?;
            let (rp, label) = r.for_name(name);
            Some((rp.iter().map(|&(x, y)| (x, y * area + off)).collect(), label))
        };

        if o.single {
            for (b, s, f, _) in &fits {
                let name = self.project.books[*b].name.clone();
                let ycol = add_pair(&mut cw, ev, &name, &sp::window(s, m.pl_plot));
                let mut g = Graph::new(&format!("PL {name}"));
                g.x_title = "Energy (eV)".into();
                g.y_title = "PL intensity (cts)".into();
                g.x_range = Some(m.pl_plot);
                g.plots.push(plot(&base_book, &ycol, &name, Some(style(0x000000, false, 1.2)), 0));
                if !is_ref(*b) {
                    if let Some((rp, label)) = ref_for(&name, s) {
                        g.fits.push(curve(label, rp, REF_GREY, false, 0));
                    }
                }
                if o.components {
                    let mut fc = curve("Fit".into(), f.curve.clone(), FIT_ORANGE, true, 0);
                    fc.components = f.components.iter().map(|(l, c, p)| Component { label: l.clone(), color: *c, pts: p.clone() }).collect();
                    fc.base = f.bg;
                    g.fits.push(fc);
                }
                g.note = vec![format!("A⁻/A⁰ = {:.3} ± {:.3}", f.ratio, f.ratio_err), format!("R² = {:.4}", f.fit.r2)];
                graphs.push(g);
            }
        }
        if o.overlay {
            // pipeline.py make_pl_overlay: minimum removed, equal area over 1.65–2.20 eV
            let mut g = Graph::new("PL overlay (area-normalised)");
            g.x_title = "Energy (eV)".into();
            g.y_title = "Normalized intensity (a.u.)".into();
            g.x_range = Some(m.pl_plot);
            for (i, (b, s, _, _)) in fits.iter().enumerate() {
                let name = self.project.books[*b].name.clone();
                let Some((norm, _, _)) = sp::pl_norm(s, m) else { continue };
                let ycol = add_pair(&mut cw, ev, &format!("{name} (norm.)"), &norm);
                g.plots.push(plot(&base_book, &ycol, &name, Some(style(sp::OVERLAY_COLORS[i % sp::OVERLAY_COLORS.len()], false, 1.2)), 0));
            }
            if let Some(r) = &refs {
                if !fits.iter().any(|f| is_ref(f.0)) {
                    let (rp, label) = r.for_name(&self.project.books[fits[0].0].name);
                    g.fits.push(curve(label, rp, 0x737373, true, 0));
                }
            }
            graphs.push(g);
        }
        if o.gallery {
            // pipeline.py make_pl_fit_gallery: data, filled components, total fit dashed, reference
            let mut g = Graph::new("PL fit gallery");
            g.x_title = "Energy (eV)".into();
            g.y_title = "PL (cts)".into();
            g.x_range = Some(m.pl_plot);
            g.gallery_cols = 5.min(fits.len()).max(1);
            for (i, (b, s, f, _)) in fits.iter().enumerate() {
                let name = self.project.books[*b].name.clone();
                let ycol = add_pair(&mut cw, ev, &name, &sp::window(s, m.pl_plot));
                g.plots.push(plot(&base_book, &ycol, &name, Some(style(0x000000, false, 0.9)), i));
                if !is_ref(*b) {
                    if let Some((rp, label)) = ref_for(&name, s) {
                        g.fits.push(curve(label, rp, 0x8C8C8C, false, i));
                    }
                }
                let mut fc = curve("Fit".into(), f.curve.clone(), FIT_ORANGE, true, i);
                fc.components = f.components.iter().map(|(l, c, p)| Component { label: l.clone(), color: *c, pts: p.clone() }).collect();
                fc.base = f.bg;
                g.fits.push(fc);
                set_note(&mut g, i, vec![name, format!("A⁻/A⁰ = {:.2}", f.ratio)]);
            }
            graphs.push(g);
        }
        if o.lines {
            // pipeline.py make_pl_raman_lines_plot: running median removed, stacked
            let traces: Vec<(String, Vec<(f64, f64)>)> = fits
                .iter()
                .map(|(b, s, _, _)| {
                    let nm = self.project.books[*b].laser_nm().unwrap_or(sp::DEFAULT_LASER_NM);
                    (self.project.books[*b].name.clone(), sp::sharp_lines(s, nm, m))
                })
                .filter(|t| !t.1.is_empty())
                .collect();
            if !traces.is_empty() {
                let step = 1.15 * traces.iter().flat_map(|t| t.1.iter().map(|p| p.1)).fold(f64::MIN, f64::max).max(1e-12);
                let mut g = Graph::new("Sharp lines on the PL");
                g.x_title = "Raman shift (cm⁻¹)".into();
                g.y_title = "Intensity (cts, offset)".into();
                g.hide_y_ticks = true;
                g.legend = false;
                let n = traces.len();
                for (i, (name, pts)) in traces.iter().enumerate() {
                    let off = (n - 1 - i) as f64 * step;
                    let data: Vec<(f64, f64)> = pts.iter().map(|&(x, y)| (x, y + off)).collect();
                    let ycol = add_pair(&mut cw, ("Raman shift", "cm⁻¹"), &format!("{name} (lines)"), &data);
                    g.plots.push(plot(&base_book, &ycol, name, Some(style(sp::OVERLAY_COLORS[i % sp::OVERLAY_COLORS.len()], false, 0.9)), 0));
                    g.labels.push(Label { x: pts[0].0, y: off + 0.25 * step, text: name.clone(), panel: 0 });
                }
                graphs.push(g);
            }
        }
        // ratio per spectrum, with error bars
        let mut g = Graph::new("Trion/A ratio");
        g.x_title = xs_title(&names);
        g.y_title = "A⁻/A⁰ area ratio".into();
        g.plots.push(DataPlot {
            book: fits_book,
            ycol: "C".into(),
            kind: PlotKind::Scatter,
            color: 1,
            label: Some("Trion/A".into()),
            style: None,
            panel: 0,
        });
        graphs.push(g);
        if !cw.columns.is_empty() {
            cw.rows = cw.data_rows().max(32);
            self.project.books.push(cw);
        }
        tag_units(&mut graphs, o.unit);
        self.push_graphs(graphs);
        let ok = fits.len();
        self.report("PLFit", format!("PL deconvolution of {ok} {} spectra, {} peaks (±{:.0} meV)", m.name, m.pl.len(), o.tol * 1000.0), t);
        let pinned = fits.iter().filter(|f| f.2.peaks.iter().any(|p| p.at_limit.contains(&"centre"))).count();
        self.status = format!(
            "PL deconvolution: {ok} spectra fitted{}{}",
            if failed.is_empty() { String::new() } else { format!(", {} failed", failed.len()) },
            if pinned > 0 { format!(", {pinned} with a centre at its bound") } else { String::new() }
        );
        if pinned * 2 > ok {
            self.message(
                "PL deconvolution",
                format!(
                    "In {pinned} of {ok} spectra a peak centre sits on its bound. The {} preset probably doesn't match \
                     the sample; choose another material or widen the centre tolerance.",
                    m.name
                ),
            );
        }
        Ok(())
    }

    pub(super) fn push_graphs(&mut self, graphs: Vec<Graph>) {
        for mut g in graphs {
            g.name = self.unique_graph(&g.name);
            self.project.graphs.push(g);
            let i = self.project.graphs.len() - 1;
            if !self.tabs.contains(&Win::Graph(i)) {
                self.tabs.push(Win::Graph(i));
            }
        }
    }

    // ── Raman maps (la_maps.py) ─────────────────────────────────────────────────

    /// Opens the LA(M) map tool, optionally with files already picked.
    pub(super) fn open_la_maps(&mut self, files: Vec<std::path::PathBuf>) {
        self.dialog = Some(Dialog::Spectro(SpectroDialog::LaMaps { files, o: LaOpts::default(), err: String::new() }));
    }

    /// la_maps.py: per file a sheet of LA(M), Si and LA(M)/Si sums and their maps; one colour scale
    /// per quantity across all maps (global minimum to the next doubling tick above the maximum).
    pub(super) fn run_la_maps(&mut self, files: &[std::path::PathBuf], o: &LaOpts) -> Result<(), String> {
        struct One {
            stem: String,
            map: sp::RamanMap,
            la: Vec<f64>,
            si: Vec<f64>,
            ratio: Vec<f64>,
        }
        let mut maps = vec![];
        let mut failed = vec![];
        for p in files {
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "map".into());
            match read_text(p).and_then(|t| sp::load_map(&t)) {
                Ok(map) => {
                    let la = map.window_sum(o.la);
                    let si = map.window_sum(o.si);
                    let ratio = la.iter().zip(&si).map(|(a, b)| if *b != 0.0 { a / b } else { f64::NAN }).collect();
                    maps.push(One { stem, map, la, si, ratio });
                }
                Err(e) => failed.push(format!("{stem}: {e}")),
            }
        }
        if maps.is_empty() {
            return Err(failed.join("\n"));
        }
        // shared limits per quantity
        let range = |get: &dyn Fn(&One) -> &Vec<f64>| -> Option<(f64, f64)> {
            if !o.shared {
                return None;
            }
            let v: Vec<f64> = maps.iter().flat_map(|m| get(m).iter().copied()).filter(|v| v.is_finite() && (!o.log || *v > 0.0)).collect();
            let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if !(hi > lo) {
                return None;
            }
            if o.log {
                let t = sp::log_ticks(lo, hi, sp::MAP_MAX_TICKS);
                Some((lo, t.last().copied().unwrap_or(hi).max(hi)))
            } else {
                Some((lo, hi))
            }
        };
        let la_range = range(&|m| &m.la);
        let ratio_range = range(&|m| &m.ratio);
        let w = |r: (f64, f64)| format!("{}–{}", data::fmt_num(r.0), data::fmt_num(r.1));

        let mut graphs = vec![];
        // the stats follow LA(M)/Si when it is made, otherwise the plain LA(M) counts
        let stat_name = if o.norm { "LA(M)/Si" } else { "LA(M) (cts)" };
        let mut table = vec![vec!["Map".into(), "Points".into(), format!("max {stat_name}"), "written".into(), "outside".into()]];
        for m in &maps {
            let s = |v: &[f64]| v.iter().map(|x| num(*x)).collect::<Vec<_>>();
            let mut wb = Workbook::new(&self.unique_book(&format!("{} map", m.stem)));
            wb.columns = vec![
                col("A", Designation::X, "X", "µm", s(&m.map.x)),
                col("B", Designation::Y, "Y", "µm", s(&m.map.y)),
                col("C", Designation::Z, &format!("LA(M) sum ({})", w(o.la)), "cts", s(&m.la)),
                col("D", Designation::Z, &format!("Si sum ({})", w(o.si)), "cts", s(&m.si)),
                col("E", Designation::Z, "LA(M)/Si", "", s(&m.ratio)),
            ];
            wb.rows = m.map.x.len().max(32);
            let book = wb.name.clone();
            self.project.books.push(wb);

            let mut styles = vec![];
            if o.contour {
                styles.push((true, ""));
            }
            if o.pixels {
                styles.push((false, " (pixels)"));
            }
            for (contour, suffix) in styles {
                let kinds = [(o.raw, "C", "LA map", "LA(M) (counts)", la_range), (o.norm, "E", "LA/Si map", "LA(M)/Si", ratio_range)];
                for (_, zc, title, z_title, zr) in kinds.into_iter().filter(|k| k.0) {
                    let mut g = Graph::new(&format!("{} {title}{suffix}", m.stem));
                    g.x_title = "X (µm)".into();
                    g.y_title = "Y (µm)".into();
                    g.z_title = z_title.into();
                    g.z_log = o.log;
                    g.z_range = zr;
                    g.palette = o.palette;
                    g.palette_reverse = o.reverse;
                    g.legend = false;
                    g.map_contour = contour;
                    g.map_lines = o.lines;
                    g.plots.push(DataPlot { book: book.clone(), ycol: zc.into(), kind: PlotKind::Map, color: 0, label: None, style: None, panel: 0 });
                    graphs.push(g);
                }
            }

            if o.spectra {
                let (hot, cold) = m.map.split_means(&m.la, sp::MAP_HOT_SHARE, sp::MAP_COLD_SHARE);
                let mut sb = Workbook::new(&self.unique_book(&format!("{} spectra", m.stem)));
                sb.columns = vec![
                    col("A", Designation::X, "Raman shift", "cm⁻¹", s(&m.map.shift)),
                    col("B", Designation::Y, "Mean of the top 10 % (LA)", "cts", s(&hot)),
                    col("C", Designation::Y, "Mean of the bottom 50 % (LA)", "cts", s(&cold)),
                ];
                sb.rows = m.map.shift.len().max(32);
                let sbook = sb.name.clone();
                self.project.books.push(sb);
                let mut g = Graph::new(&format!("{} spectra check", m.stem));
                g.x_title = "Raman shift (cm⁻¹)".into();
                g.y_title = "Intensity (cts)".into();
                g.plots.push(plot(&sbook, "B", "top 10 % of LA(M)", Some(style(0xD55E00, false, 1.2)), 0));
                g.plots.push(plot(&sbook, "C", "bottom 50 % of LA(M)", Some(style(0x0072B2, false, 1.2)), 0));
                graphs.push(g);
            }

            let st = sp::la_stats(&m.map.x, &m.map.y, if o.norm { &m.ratio } else { &m.la });
            let f = |v: f64| if v.is_finite() { format!("{v:.3}") } else { "–".into() };
            table.push(vec![m.stem.clone(), format!("{}×{}", st.nx, st.ny), f(st.max), f(st.written), f(st.outside)]);
        }
        self.push_graphs(graphs);
        let n = maps.len();
        if o.stats {
            self.report("LaMaps", format!("{stat_name} of {n} map{} (written = mean above half the maximum, outside = mean of the lower half)", if n == 1 { "" } else { "s" }), table);
        }
        self.status = format!(
            "LA(M) maps: {n} map{} made{}",
            if n == 1 { "" } else { "s" },
            if failed.is_empty() { String::new() } else { format!(", {} could not be read", failed.len()) }
        );
        if !failed.is_empty() {
            self.message("LA(M) maps", format!("Some files could not be read:\n{}", failed.join("\n")));
        }
        Ok(())
    }
}

pub(super) struct PlOpts {
    pub mat: usize,
    tol: f64,
    template: Option<usize>,
    single: bool,
    components: bool,
    overlay: bool,
    gallery: bool,
    lines: bool,
    bounds: bool,
    unit: XConv,
}

/// Give the spectral graphs of a run their X unit: data stay in cm⁻¹ / eV, `unit.show` is drawn.
fn tag_units(graphs: &mut [Graph], unit: XConv) {
    for g in graphs.iter_mut() {
        let native = match g.x_title.as_str() {
            "Raman shift (cm⁻¹)" => SpecUnit::RamanShift,
            "Energy (eV)" => SpecUnit::Ev,
            _ => continue,
        };
        let mut c = XConv { native, show: unit.show, laser_nm: unit.laser_nm, jacobian: unit.jacobian };
        if !c.possible(c.show) {
            c.show = native;
        }
        g.x_conv = Some(c);
    }
}

fn style(color: u32, dashed: bool, width: f32) -> LineStyle {
    LineStyle { color, dashed, width }
}

fn plot(book: &str, ycol: &str, label: &str, style: Option<LineStyle>, panel: usize) -> DataPlot {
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

/// X column of a results sheet: the numbers in the names (temperatures, times …) when every
/// name has a distinct one, otherwise 1, 2, 3 …
fn index_or_numbers(names: &[String]) -> (&'static str, Vec<String>) {
    let nums: Vec<Option<f64>> = names.iter().map(|n| graph::number_in(n)).collect();
    let mut d: Vec<f64> = nums.iter().flatten().copied().collect();
    d.sort_by(|a, b| a.total_cmp(b));
    d.dedup();
    if nums.iter().all(|n| n.is_some()) && d.len() == names.len() && names.len() > 1 {
        ("Number in name", nums.iter().map(|n| data::fmt_num(n.unwrap())).collect())
    } else {
        ("Index", (1..=names.len()).map(|i| i.to_string()).collect())
    }
}

fn xs_title(names: &[String]) -> String {
    index_or_numbers(names).0.to_string()
}

/// A fitted Raman peak on the edge of its window.
fn raman_at_edge(f: &RamanFit, m: &sp::Material) -> bool {
    f.peaks.iter().zip(&m.raman).any(|(p, w)| sp::at_window_edge(p.pos, w.lo, w.hi))
}
