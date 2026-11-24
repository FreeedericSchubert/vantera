//! Spectroscopy ▸ Strain analysis: material presets (graphene, MoS2, WS2, MoSe2, WSe2) for
//! Raman and PL peak positions, strain from the shifts, and for graphene the Lee et al. G–2D
//! strain/doping split. See strain.rs and MECHANICS.md, "Strain analysis".

use super::*;
use crate::strain::{self as st, Axis, Mode, PeakFit, Preset};

pub(in crate::app) struct StrainDialog {
    books: Vec<bool>,
    refs: Vec<bool>,
    axis: Axis,
    mode: Mode,
    presets: Vec<Preset>,
    n_builtin: usize,
    pick: usize,
    edit: Preset,
    save_name: String,
    graph: bool,
    err: String,
    info: String,
}

fn custom_path() -> Option<std::path::PathBuf> {
    theme_file().map(|t| st::custom_file(&t))
}

fn rate_cell(ui: &mut egui::Ui, v: &mut Option<f64>, speed: f64) {
    match v {
        Some(x) => {
            let clear = ui
                .horizontal(|ui| {
                    ui.add(egui::DragValue::new(x).speed(speed).max_decimals(4));
                    ui.small_button("✕").on_hover_text("Clear (unknown)").clicked()
                })
                .inner;
            if clear {
                *v = None;
            }
        }
        None => {
            if ui.small_button("enter…").on_hover_text("Not in the preset: enter a value").clicked() {
                *v = Some(0.0);
            }
        }
    }
}

impl App {
    pub(in crate::app) fn open_strain(&mut self) {
        if self.project.books.iter().all(|b| b.data_rows() == 0) {
            return self.message("Strain analysis", "Import your Raman or PL spectra first (File ▸ Import Folder…).");
        }
        let mut presets = st::builtin();
        let n_builtin = presets.len();
        if let Some(p) = custom_path() {
            presets.extend(st::load_custom(&p));
        }
        let books = self.default_pick("raman");
        let refs = self.project.books.iter().zip(&books).map(|(b, s)| *s && is_reference(&b.name)).collect();
        // graphene first; a recognised TMD (named, or from the strongest Raman line) moves the pick
        let first = |n: &str| n.split(' ').next().unwrap_or("").to_lowercase();
        let pick = match self.guess_material(&books, false) {
            None => 0,
            Some((m, _)) => presets.iter().position(|p| first(&p.name) == first(sp::MATERIALS[m].name)).unwrap_or(0),
        };
        let edit = presets[pick].clone();
        self.dialog = Some(Dialog::Spectro(SpectroDialog::Strain(Box::new(StrainDialog {
            books,
            refs,
            axis: Axis::Raman,
            mode: Mode::Biaxial,
            presets,
            n_builtin,
            pick,
            edit,
            save_name: String::new(),
            graph: true,
            err: String::new(),
            info: String::new(),
        }))));
    }

    /// `--strain`: the first preset whose name appears in the spectra names, else the material the
    /// Raman/PL tools would guess (graphene when nothing is recognised),
    /// biaxial, on the default choice of spectra, run straight away.
    pub(super) fn auto_strain(&mut self) {
        let books = self.default_pick("raman");
        let chosen: Vec<usize> = (0..books.len()).filter(|&i| books[i]).collect();
        let reference: Vec<usize> = chosen.iter().copied().filter(|&b| is_reference(&self.project.books[b].name)).collect();
        let all = st::builtin();
        let names: String = chosen.iter().map(|&b| self.project.books[b].name.to_lowercase()).collect::<Vec<_>>().join(" ");
        let first = |n: &str| n.split(' ').next().unwrap_or("").to_lowercase();
        // a material in the names (graphene included), else the Raman/PL guess of the spectro tools
        let preset = match all.iter().find(|p| names.contains(&first(&p.name))) {
            Some(p) => p.clone(),
            None => {
                match self.guess_material(&books, names.contains("pl")) {
                    None => all[0].clone(),
                    Some((m, _)) => all.iter().find(|p| first(&p.name) == first(sp::MATERIALS[m].name)).unwrap_or(&all[0]).clone(),
                }
            }
        };
        let axis = if names.contains("pl") && !preset.pl.is_empty() { Axis::Pl } else { Axis::Raman };
        if let Err(e) = self.run_strain(&chosen, &reference, axis, Mode::Biaxial, &preset, true) {
            self.message("Strain analysis", e);
        }
    }

    pub(super) fn strain_dialog(&mut self, ui: &mut egui::Ui, d: &mut StrainDialog) -> bool {
        let mut keep = true;
        ui.label(
            RichText::new(
                "Each peak is fitted with one Lorentzian over a straight background inside its window. \
                 Strain (%) = shift ÷ shift rate; the unstrained position is the mean of the spectra ticked \
                 'untreated', otherwise the value below. Rates come from the cited papers; empty ones are unknown.",
            )
            .size(12.5)
            .color(c_muted()),
        );
        ui.add_space(4.0);
        egui::Grid::new("strain_top").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new("Material").color(c_muted()));
            let mut pick = d.pick;
            let label = |i: usize, p: &Preset| if i < d.n_builtin { p.name.clone() } else { format!("{} (custom)", p.name) };
            egui::ComboBox::from_id_salt("strain_preset").selected_text(label(d.pick, &d.presets[d.pick])).width(220.0).show_ui(ui, |ui| {
                for (i, p) in d.presets.iter().enumerate() {
                    ui.selectable_value(&mut pick, i, label(i, p));
                }
            });
            if pick != d.pick {
                d.pick = pick;
                d.edit = d.presets[pick].clone();
                d.info.clear();
            }
            ui.end_row();
            ui.label(RichText::new("Spectra are").color(c_muted()));
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.axis, Axis::Raman, "Raman (cm⁻¹)");
                ui.add_enabled_ui(!d.edit.pl.is_empty(), |ui| {
                    ui.radio_value(&mut d.axis, Axis::Pl, "PL (eV)");
                });
            });
            ui.end_row();
            ui.label(RichText::new("Strain").color(c_muted()));
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.mode, Mode::Uniaxial, "uniaxial");
                ui.radio_value(&mut d.mode, Mode::Biaxial, "biaxial");
            });
            ui.end_row();
        });
        if d.edit.pl.is_empty() {
            d.axis = Axis::Raman;
        }
        ui.add_space(4.0);
        self.pick_list(ui, &mut d.books, &mut d.refs);
        ui.add_space(6.0);
        let unit = d.axis.unit();
        let speed = if d.axis == Axis::Raman { 0.1 } else { 0.001 };
        ui.label(RichText::new("Peaks").strong());
        let peaks = if d.axis == Axis::Raman { &mut d.edit.raman } else { &mut d.edit.pl };
        egui::Grid::new("strain_peaks").num_columns(6).spacing([12.0, 4.0]).striped(true).show(ui, |ui| {
            for h in ["Peak", &format!("Window ({unit})"), &format!("Unstrained ({unit})"), &format!("Uniaxial ({unit}/%)"), &format!("Biaxial ({unit}/%)"), "Source"] {
                ui.label(RichText::new(h).color(c_muted()).size(12.0));
            }
            ui.end_row();
            for p in peaks.iter_mut() {
                ui.label(&p.name);
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut p.lo).speed(speed).max_decimals(3));
                    ui.label("–");
                    ui.add(egui::DragValue::new(&mut p.hi).speed(speed).max_decimals(3));
                });
                ui.add(egui::DragValue::new(&mut p.ref_pos).speed(speed).max_decimals(4));
                rate_cell(ui, &mut p.uni, speed);
                rate_cell(ui, &mut p.bi, speed);
                ui.label(RichText::new("ⓘ").color(c_muted())).on_hover_text(&p.source);
                ui.end_row();
            }
        });
        if let (Some(v), Axis::Raman) = (&mut d.edit.vector, d.axis) {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("G–2D vector model").strong());
                ui.label(RichText::new("ⓘ").color(c_muted())).on_hover_text(&v.source);
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("strain slope Δω2D/ΔωG").color(c_muted()));
                ui.add(egui::DragValue::new(&mut v.strain_slope).speed(0.01).max_decimals(3));
                ui.label(RichText::new("doping slope").color(c_muted()));
                ui.add(egui::DragValue::new(&mut v.doping_slope).speed(0.01).max_decimals(3));
            });
            ui.label(RichText::new("The reference point is the G and 2D 'unstrained' values above (or the untreated mean).").size(12.0).color(c_muted()));
        }
        if !d.edit.note.is_empty() {
            ui.label(RichText::new(&d.edit.note).size(12.0).color(c_muted()));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Preset").color(c_muted()));
            ui.add(egui::TextEdit::singleline(&mut d.save_name).hint_text("name").desired_width(160.0));
            if ui.button("Save as custom").clicked() {
                let name = d.save_name.trim().to_string();
                if name.is_empty() {
                    d.err = "Give the preset a name.".into();
                } else if d.presets[..d.n_builtin].iter().any(|p| p.name == name) {
                    d.err = "That is a built-in preset's name; choose another.".into();
                } else {
                    let mut p = d.edit.clone();
                    p.name = name.clone();
                    match d.presets.iter().position(|q| q.name == name) {
                        Some(i) => d.presets[i] = p,
                        None => d.presets.push(p),
                    }
                    d.pick = d.presets.iter().position(|q| q.name == name).unwrap_or(0);
                    match custom_path().ok_or("No config folder".to_string()).and_then(|f| st::save_custom(&f, &d.presets[d.n_builtin..])) {
                        Ok(()) => {
                            d.err.clear();
                            d.info = format!("Saved preset '{name}'.");
                        }
                        Err(e) => d.err = format!("Could not save presets: {e}"),
                    }
                }
            }
            if ui.button("Reset").on_hover_text("Back to the saved values of this preset").clicked() {
                d.edit = d.presets[d.pick].clone();
            }
            if d.pick >= d.n_builtin && ui.button("Delete custom").clicked() {
                let name = d.presets.remove(d.pick).name;
                d.pick = 0;
                d.edit = d.presets[0].clone();
                if let Some(f) = custom_path() {
                    let _ = st::save_custom(&f, &d.presets[d.n_builtin..]);
                }
                d.info = format!("Deleted preset '{name}'.");
            }
        });
        if !d.info.is_empty() {
            ui.label(RichText::new(&d.info).size(12.0).color(c_muted()));
        }
        ui.checkbox(&mut d.graph, if d.edit.vector.is_some() && d.axis == Axis::Raman { "a G vs 2D graph with the strain and doping lines" } else { "a graph of the strain (or shifts) per spectrum" });
        if !d.err.is_empty() {
            ui.colored_label(c_error(), d.err.as_str());
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if primary(ui, "Analyse").clicked() {
                let chosen: Vec<usize> = (0..d.books.len()).filter(|&i| d.books[i]).collect();
                let reference: Vec<usize> = (0..d.refs.len()).filter(|&i| d.refs[i] && d.books[i]).collect();
                let peaks = if d.axis == Axis::Raman { &d.edit.raman } else { &d.edit.pl };
                if chosen.is_empty() {
                    d.err = "Tick at least one spectrum.".into();
                } else if let Some(p) = peaks.iter().find(|p| !(p.hi > p.lo)) {
                    d.err = format!("The window of {} needs a lower and a higher end.", p.name);
                } else {
                    match self.run_strain(&chosen, &reference, d.axis, d.mode, &d.edit, d.graph) {
                        Ok(()) => keep = false,
                        Err(e) => d.err = e,
                    }
                }
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
        keep
    }

    fn run_strain(&mut self, chosen: &[usize], reference: &[usize], axis: Axis, mode: Mode, preset: &Preset, graph: bool) -> Result<(), String> {
        let peaks = if axis == Axis::Raman { &preset.raman } else { &preset.pl };
        let unit = axis.unit();
        let mut rows: Vec<(usize, Vec<Option<PeakFit>>)> = vec![];
        let mut failed: Vec<String> = vec![];
        for &b in chosen {
            let name = self.project.books[b].name.clone();
            let spec = match axis {
                Axis::Raman => self.raman_spectrum(b).ok_or_else(|| "no data".to_string()),
                Axis::Pl => self.pl_spectrum(b),
            };
            let spec = match spec {
                Ok(s) => s,
                Err(e) => {
                    failed.push(format!("{name}: {e}"));
                    continue;
                }
            };
            let fits: Vec<Option<PeakFit>> = peaks
                .iter()
                .map(|p| match st::fit_peak(&spec, p.lo, p.hi) {
                    Ok(f) => Some(f),
                    Err(e) => {
                        failed.push(format!("{name} · {}: {e}", p.name));
                        None
                    }
                })
                .collect();
            if fits.iter().any(|f| f.is_some()) {
                rows.push((b, fits));
            }
        }
        if rows.is_empty() {
            return Err(if failed.is_empty() { "No peak could be fitted.".into() } else { failed.join("\n") });
        }
        // unstrained positions: mean of the untreated spectra, else the preset value
        let refs: Vec<(f64, String)> = peaks
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let v: Vec<f64> = rows.iter().filter(|r| reference.contains(&r.0)).filter_map(|r| r.1[k].as_ref().map(|f| f.pos)).collect();
                if v.is_empty() {
                    (p.ref_pos, "preset".to_string())
                } else {
                    (v.iter().sum::<f64>() / v.len() as f64, format!("untreated mean of {}", v.len()))
                }
            })
            .collect();
        let rate = |p: &st::Peak| if mode == Mode::Uniaxial { p.uni } else { p.bi };
        let vector = match (&preset.vector, axis) {
            (Some(v), Axis::Raman) => {
                let gi = peaks.iter().position(|p| p.name == "G");
                let di = peaks.iter().position(|p| p.name == "2D");
                match (gi, di) {
                    (Some(gi), Some(di)) => {
                        let mut v = v.clone();
                        v.g0 = refs[gi].0;
                        v.d0 = refs[di].0;
                        Some((v, gi, di))
                    }
                    _ => None,
                }
            }
            _ => None,
        };

        let names: Vec<String> = rows.iter().map(|r| self.project.books[r.0].name.clone()).collect();
        let xs = index_or_numbers(&names);
        let mut wb = Workbook::new(&self.unique_book(&format!("Strain {}", preset.name)));
        wb.columns = vec![col("A", Designation::Label, "Spectrum", "", names.clone()), col("B", Designation::X, xs.0, "", xs.1)];
        let add = |wb: &mut Workbook, d: Designation, long: String, units: &str, cells: Vec<String>| -> String {
            let l = data::col_letter(wb.columns.len());
            wb.columns.push(col(&l, d, &long, units, cells));
            l
        };
        let mut strain_cols: Vec<(String, String)> = vec![];
        let mut shift_cols: Vec<(String, String)> = vec![];
        let mut head = vec!["Spectrum".to_string()];
        for (k, p) in peaks.iter().enumerate() {
            let get = |g: &dyn Fn(&PeakFit) -> f64| rows.iter().map(|r| r.1[k].as_ref().map(g).map(num).unwrap_or_default()).collect::<Vec<_>>();
            let r0 = refs[k].0;
            add(&mut wb, Designation::Y, p.name.clone(), unit, get(&|f| f.pos));
            add(&mut wb, Designation::YError, format!("{} err", p.name), unit, get(&|f| f.pos_err));
            add(&mut wb, Designation::Y, format!("FWHM {}", p.name), unit, get(&|f| f.fwhm));
            let dc = add(&mut wb, Designation::Y, format!("Δ{}", p.name), unit, get(&|f| f.pos - r0));
            shift_cols.push((dc, format!("Δ{}", p.name)));
            head.extend([format!("{} ({unit})", p.name), "±".into(), "FWHM".into(), format!("Δ{}", p.name)]);
            if let Some(r) = rate(p) {
                let sc = add(&mut wb, Designation::Y, format!("ε from {} ({})", p.name, mode.name()), "%", get(&|f| st::strain_from_shift(f.pos - r0, Some(r))));
                strain_cols.push((sc, format!("ε from {}", p.name)));
                head.push(format!("ε {} (%)", p.name));
            }
        }
        if let Some((v, gi, _)) = &vector {
            let parts: Vec<(f64, f64)> = rows
                .iter()
                .map(|r| match (&r.1[*gi], &r.1[vector.as_ref().unwrap().2]) {
                    (Some(g), Some(d)) => st::decompose(v, g.pos, d.pos),
                    _ => (f64::NAN, f64::NAN),
                })
                .collect();
            add(&mut wb, Designation::Y, "ΔωG from strain".into(), "cm⁻¹", parts.iter().map(|p| num(p.0)).collect());
            add(&mut wb, Designation::Y, "ΔωG from doping".into(), "cm⁻¹", parts.iter().map(|p| num(p.1)).collect());
            head.extend(["ΔωG strain".into(), "ΔωG doping".into()]);
            if let Some(r) = rate(&peaks[*gi]) {
                let sc = add(&mut wb, Designation::Y, format!("ε vector model ({})", mode.name()), "%", parts.iter().map(|p| num(st::strain_from_shift(p.0, Some(r)))).collect());
                strain_cols.push((sc, "ε (vector model)".into()));
                head.push("ε vector (%)".into());
            }
        }
        add(&mut wb, Designation::Y, "R² (worst peak)".into(), "", rows.iter().map(|r| num(r.1.iter().flatten().map(|f| f.r2).fold(f64::INFINITY, f64::min))).collect());
        wb.rows = names.len().max(32);
        let book = wb.name.clone();

        // report: the same numbers as text
        let mut t = vec![head.clone()];
        for (i, r) in rows.iter().enumerate() {
            let mut row = vec![names[i].clone()];
            let cell = |c: &Column| c.cells.get(i).cloned().unwrap_or_default();
            for c in wb.columns.iter().skip(2) {
                if c.long_name.starts_with("R²") {
                    continue;
                }
                row.push(cell(c));
            }
            let _ = r;
            t.push(row);
        }
        t.push(vec![String::new(); 1]);
        for (k, p) in peaks.iter().enumerate() {
            let r = rate(p).map(|r| format!("{r} {unit}/% ({})", mode.name())).unwrap_or_else(|| format!("no {} rate (not set)", mode.name()));
            t.push(vec![format!("{}: unstrained {:.4} {unit} ({}); {r}; source: {}", p.name, refs[k].0, refs[k].1, p.source)]);
        }
        if let Some((v, _, _)) = &vector {
            t.push(vec![format!(
                "Vector model: reference G {:.2}, 2D {:.2} cm⁻¹; slopes {} (strain), {} (doping); {}",
                v.g0, v.d0, v.strain_slope, v.doping_slope, v.source
            )]);
        }
        for f in &failed {
            t.push(vec![format!("not fitted: {f}")]);
        }
        let width = t[0].len();
        for row in t.iter_mut() {
            row.resize(width, String::new());
        }
        self.project.books.push(wb);

        let mut graphs = vec![];
        if graph {
            if let Some((v, gi, di)) = &vector {
                let pts: Vec<(f64, f64, String)> = rows
                    .iter()
                    .zip(&names)
                    .filter_map(|(r, n)| Some((r.1[*gi].as_ref()?.pos, r.1[*di].as_ref()?.pos, n.clone())))
                    .collect();
                if !pts.is_empty() {
                    let mut gw = Workbook::new(&self.unique_book("Strain G-2D data"));
                    gw.columns = vec![
                        col("A", Designation::Label, "Spectrum", "", pts.iter().map(|p| p.2.clone()).collect()),
                        col("B", Designation::X, "ωG", "cm⁻¹", pts.iter().map(|p| num(p.0)).collect()),
                        col("C", Designation::Y, "ω2D", "cm⁻¹", pts.iter().map(|p| num(p.1)).collect()),
                    ];
                    gw.rows = pts.len().max(32);
                    let gmin = pts.iter().map(|p| p.0).fold(v.g0, f64::min) - 5.0;
                    let gmax = pts.iter().map(|p| p.0).fold(v.g0, f64::max) + 5.0;
                    let (sl, dl) = st::vector_lines(v, (gmin, gmax));
                    let mut g = Graph::new("Strain G vs 2D");
                    g.x_title = "ωG (cm⁻¹)".into();
                    g.y_title = "ω2D (cm⁻¹)".into();
                    g.plots.push(DataPlot { book: gw.name.clone(), ycol: "C".into(), kind: PlotKind::Scatter, color: 1, label: Some("spectra".into()), style: None, panel: 0 });
                    g.fits.push(curve(format!("strain line (slope {})", v.strain_slope), sl, 0x0072B2, true, 0));
                    g.fits.push(curve(format!("hole-doping line (slope {})", v.doping_slope), dl, 0xD55E00, true, 0));
                    g.labels.push(Label { x: v.g0, y: v.d0, text: "unstrained, undoped".into(), panel: 0 });
                    self.project.books.push(gw);
                    graphs.push(g);
                }
            } else {
                let (cols, title) = if strain_cols.is_empty() { (&shift_cols, format!("Shift vs. unstrained ({unit})")) } else { (&strain_cols, format!("Strain, {} (%)", mode.name())) };
                let mut g = Graph::new(&format!("Strain {}", preset.name));
                g.x_title = xs_title(&names);
                g.y_title = title;
                for (k, (c, label)) in cols.iter().enumerate() {
                    g.plots.push(DataPlot { book: book.clone(), ycol: c.clone(), kind: PlotKind::Scatter, color: k + 1, label: Some(label.clone()), style: None, panel: 0 });
                }
                graphs.push(g);
            }
        }
        if graph {
            // every peak fit: measured window (grey) and fit, one row of panels per spectrum
            let mut g = Graph::new(&format!("Strain fits {}", preset.name));
            g.x_title = format!("{} ({unit})", if axis == Axis::Raman { "Raman shift" } else { "Energy" });
            g.y_title = "Intensity".into();
            g.gallery_cols = peaks.len();
            g.legend = false;
            for (i, r) in rows.iter().enumerate() {
                for (k, f) in r.1.iter().enumerate() {
                    let panel = i * peaks.len() + k;
                    if let Some(f) = f {
                        g.fits.push(curve(format!("{} data", names[i]), f.data.clone(), 0x8C8C8C, false, panel));
                        g.fits.push(curve(format!("{} fit", names[i]), f.curve.clone(), FIT_ORANGE, false, panel));
                        set_note(&mut g, panel, vec![names[i].clone(), format!("{} {:.4} {unit}", peaks[k].name, f.pos)]);
                    } else {
                        set_note(&mut g, panel, vec![names[i].clone(), format!("{}: not fitted", peaks[k].name)]);
                    }
                }
            }
            graphs.push(g);
        }
        self.push_graphs(graphs);
        let ok = rows.len();
        self.report("Strain", format!("Strain analysis · {} · {} · {} spectra", preset.name, mode.name(), ok), t);
        self.status = format!("Strain analysis: {ok} spectra{}", if failed.is_empty() { String::new() } else { format!(", {} peaks not fitted", failed.len()) });
        Ok(())
    }
}
