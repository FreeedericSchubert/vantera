//! The Samples view: samples with the documents measured on them (by technique and condition),
//! their key numbers, and comparison / correlation of those numbers across samples.

use super::*;
use crate::samples::{self as sm, Link, Sample, Value};

#[derive(Default)]
pub struct SamplesUi {
    pub sel: Option<usize>,
    new_name: String,
    link_doc: String,
    link_tech: String,
    link_cond: String,
    p_name: String,
    p_value: String,
    p_unit: String,
    p_tech: String,
    take_report: Option<usize>,
    take_pick: Vec<bool>,
    take_filter: String,
    cmp_sel: BTreeSet<String>,
    cmp_x: String,
    cmp_y: String,
    err: String,
}

enum SAct {
    Open(String),
    NewSample,
    DeleteSample(usize),
    AddLink,
    RemoveLink(usize),
    AddValue,
    RemoveValue(usize),
    TakeValues,
    CompareTable,
    Correlate,
}

fn col(short: &str, d: Designation, long: &str, units: &str, cells: Vec<String>) -> data::Column {
    let mut c = data::Column::new(short, d);
    c.long_name = long.into();
    c.units = units.into();
    c.cells = cells;
    c
}

fn fmt(v: f64) -> String {
    if v == 0.0 || (v.abs() >= 1e-3 && v.abs() < 1e6) { format!("{}", (v * 1e6).round() / 1e6) } else { format!("{v:.4e}") }
}

impl App {
    /// Open the Samples view, optionally on one sample.
    pub(super) fn open_samples(&mut self, sel: Option<usize>) {
        if sel.is_some() {
            self.samples_ui.sel = sel;
        }
        self.activate(Win::Samples);
    }

    /// Link a document to a sample, guessing the technique from its name.
    pub(super) fn link_to_sample(&mut self, s: usize, doc: String) {
        let Some(smp) = self.project.samples.get_mut(s) else { return };
        if !smp.links.iter().any(|l| l.doc == doc) {
            smp.links.push(Link { technique: sm::guess_technique(&doc).into(), condition: String::new(), doc: doc.clone() });
        }
        self.status = format!("“{doc}” belongs to sample {} now", smp.name);
        self.history_dirty = true;
    }

    pub(super) fn samples_view(&mut self, ui: &mut egui::Ui) {
        let mut st = std::mem::take(&mut self.samples_ui);
        let docs = self.doc_list();
        let reports: Vec<String> = self.project.reports.iter().map(|r| r.name.clone()).collect();
        let mut acts: Vec<SAct> = vec![];
        if st.sel.is_some_and(|i| i >= self.project.samples.len()) {
            st.sel = None;
        }
        if st.sel.is_none() && !self.project.samples.is_empty() {
            st.sel = Some(0);
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new("Samples").size(17.0).strong());
            ui.label(
                RichText::new("Each sample collects its measurements by technique and condition and its key numbers, so they can be compared across samples.")
                    .color(c_muted()),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for (i, s) in self.project.samples.iter().enumerate() {
                    let label = if s.material.is_empty() { s.name.clone() } else { format!("{} · {}", s.name, s.material) };
                    if ui.selectable_label(st.sel == Some(i), label).clicked() {
                        st.sel = Some(i);
                    }
                }
                ui.add(egui::TextEdit::singleline(&mut st.new_name).hint_text("new sample name").desired_width(150.0));
                if ui.button("＋ New sample").clicked() {
                    acts.push(SAct::NewSample);
                }
            });
            if !st.err.is_empty() {
                ui.colored_label(c_error(), &st.err);
            }
            ui.separator();
            if let Some(si) = st.sel {
                let s = &mut self.project.samples[si];
                egui::Grid::new("sample-head").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut s.name);
                    ui.end_row();
                    ui.label("Material");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut s.material).desired_width(120.0));
                        egui::ComboBox::from_id_salt("sample-mat").selected_text("pick").show_ui(ui, |ui| {
                            for m in crate::spectro::MATERIALS.iter() {
                                if ui.selectable_label(s.material == m.name, m.name).clicked() {
                                    s.material = m.name.into();
                                }
                            }
                        });
                    });
                    ui.end_row();
                    ui.label("Notes");
                    ui.add(egui::TextEdit::multiline(&mut s.notes).desired_rows(2).desired_width(420.0));
                    ui.end_row();
                });
                if ui.button("Delete this sample").clicked() {
                    acts.push(SAct::DeleteSample(si));
                }

                // ----- measurements by technique and condition -----
                ui.add_space(8.0);
                ui.label(RichText::new("MEASUREMENTS").size(11.0).color(c_muted()).strong());
                if s.links.is_empty() {
                    ui.label(RichText::new("No documents yet. Link one below, or right-click a document in the sidebar → “Add to sample”.").color(c_muted()));
                }
                let mut techs: Vec<String> = sm::TECHNIQUES.iter().map(|t| t.to_string()).collect();
                for l in &s.links {
                    if !techs.contains(&l.technique) {
                        techs.push(l.technique.clone());
                    }
                }
                for t in &techs {
                    let idx: Vec<usize> = (0..s.links.len()).filter(|&k| &s.links[k].technique == t).collect();
                    if idx.is_empty() {
                        continue;
                    }
                    ui.label(RichText::new(t).strong());
                    let mut conds: Vec<String> = vec![];
                    for &k in &idx {
                        if !conds.contains(&s.links[k].condition) {
                            conds.push(s.links[k].condition.clone());
                        }
                    }
                    for c in conds {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(14.0);
                            ui.label(RichText::new(if c.is_empty() { "—".to_string() } else { c.clone() }).color(c_muted()));
                            for &k in idx.iter().filter(|&&k| s.links[k].condition == c) {
                                let d = &s.links[k].doc;
                                let there = docs.iter().any(|(_, n)| n == d);
                                let text = if there { d.clone() } else { format!("{d} (missing)") };
                                if ui.link(text).on_hover_text("Open").clicked() && there {
                                    acts.push(SAct::Open(d.clone()));
                                }
                                if ui.small_button("×").on_hover_text("Remove from this sample").clicked() {
                                    acts.push(SAct::RemoveLink(k));
                                }
                            }
                        });
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label("Link");
                    egui::ComboBox::from_id_salt("link-doc")
                        .selected_text(if st.link_doc.is_empty() { "a document…".to_string() } else { st.link_doc.clone() })
                        .show_ui(ui, |ui| {
                            for (_, n) in &docs {
                                if ui.selectable_label(st.link_doc == *n, n).clicked() {
                                    st.link_doc = n.clone();
                                    st.link_tech = sm::guess_technique(n).into();
                                }
                            }
                        });
                    egui::ComboBox::from_id_salt("link-tech")
                        .selected_text(if st.link_tech.is_empty() { "technique".to_string() } else { st.link_tech.clone() })
                        .show_ui(ui, |ui| {
                            for t in sm::TECHNIQUES {
                                ui.selectable_value(&mut st.link_tech, t.to_string(), t);
                            }
                        });
                    ui.add(egui::TextEdit::singleline(&mut st.link_cond).hint_text("condition").desired_width(130.0));
                    egui::ComboBox::from_id_salt("link-cond").selected_text("▾").show_ui(ui, |ui| {
                        for c in sm::CONDITIONS {
                            ui.selectable_value(&mut st.link_cond, c.to_string(), c);
                        }
                    });
                    if ui.button("Add").clicked() {
                        acts.push(SAct::AddLink);
                    }
                });

                // ----- key numbers -----
                ui.add_space(8.0);
                ui.label(RichText::new("KEY NUMBERS").size(11.0).color(c_muted()).strong());
                if !s.values.is_empty() {
                    egui::Grid::new("sample-values").striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                        for h in ["Parameter", "Value", "Unit", "Technique", "From", ""] {
                            ui.label(RichText::new(h).color(c_muted()).strong().size(12.5));
                        }
                        ui.end_row();
                        for (k, v) in s.values.iter_mut().enumerate() {
                            ui.add(egui::TextEdit::singleline(&mut v.param).desired_width(200.0));
                            ui.add(egui::DragValue::new(&mut v.value).speed(0.0).custom_formatter(|x, _| fmt(x)));
                            ui.add(egui::TextEdit::singleline(&mut v.unit).desired_width(70.0));
                            ui.label(&v.technique);
                            let src = if v.source.chars().count() > 40 { format!("{}…", v.source.chars().take(39).collect::<String>()) } else { v.source.clone() };
                            ui.label(RichText::new(src).color(c_muted())).on_hover_text(&v.source);
                            if ui.small_button("×").clicked() {
                                acts.push(SAct::RemoveValue(k));
                            }
                            ui.end_row();
                        }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label("Type a number");
                    ui.add(egui::TextEdit::singleline(&mut st.p_name).hint_text("parameter").desired_width(190.0));
                    egui::ComboBox::from_id_salt("p-suggest").selected_text("▾").show_ui(ui, |ui| {
                        for (n, u, t) in sm::KEY_PARAMS {
                            if ui.selectable_label(st.p_name == n, n).clicked() {
                                st.p_name = n.into();
                                st.p_unit = u.into();
                                st.p_tech = t.into();
                            }
                        }
                    });
                    ui.add(egui::TextEdit::singleline(&mut st.p_value).hint_text("value").desired_width(80.0));
                    ui.add(egui::TextEdit::singleline(&mut st.p_unit).hint_text("unit").desired_width(70.0));
                    if ui.button("Add").clicked() {
                        acts.push(SAct::AddValue);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Take numbers from a results table");
                    let cur = st.take_report.and_then(|r| reports.get(r)).cloned().unwrap_or_else(|| "pick…".into());
                    egui::ComboBox::from_id_salt("take-rep").selected_text(cur).show_ui(ui, |ui| {
                        for (r, n) in reports.iter().enumerate() {
                            if ui.selectable_label(st.take_report == Some(r), n).clicked() {
                                st.take_report = Some(r);
                                st.take_pick.clear();
                            }
                        }
                    });
                    if st.take_report.is_some() {
                        ui.add(egui::TextEdit::singleline(&mut st.take_filter).hint_text("filter").desired_width(110.0));
                    }
                });
                if let Some(r) = st.take_report.filter(|&r| r < self.project.reports.len()) {
                    let rep = &self.project.reports[r];
                    let cands = sm::candidates(&rep.table);
                    st.take_pick.resize(cands.len(), false);
                    if cands.is_empty() {
                        ui.label(RichText::new("This table has no numbers.").color(c_muted()));
                    } else {
                        ui.label(RichText::new(&rep.title).color(c_muted()));
                        let f = st.take_filter.to_lowercase();
                        egui::ScrollArea::vertical().id_salt("take-list").max_height(200.0).show(ui, |ui| {
                            for (k, c) in cands.iter().enumerate() {
                                if !f.is_empty() && !c.cell.to_lowercase().contains(&f) && !c.param.to_lowercase().contains(&f) {
                                    continue;
                                }
                                let unit = if c.unit.is_empty() { String::new() } else { format!(" {}", c.unit) };
                                ui.checkbox(&mut st.take_pick[k], format!("{} = {}{unit}   ({})", c.param, fmt(c.value), c.cell));
                            }
                        });
                        if ui.button("Add the ticked numbers to this sample").clicked() {
                            acts.push(SAct::TakeValues);
                        }
                    }
                }
            }

            // ----- across samples -----
            ui.separator();
            ui.label(RichText::new("COMPARE SAMPLES").size(11.0).color(c_muted()).strong());
            let params = sm::all_params(&self.project.samples);
            if params.is_empty() {
                ui.label(RichText::new("Add key numbers to the samples first.").color(c_muted()));
            } else {
                // table of every sample against every parameter
                egui::ScrollArea::horizontal().id_salt("cmp-grid").show(ui, |ui| {
                    egui::Grid::new("cmp").striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                        ui.label(RichText::new("Sample").color(c_muted()).strong());
                        for (p, u) in &params {
                            let mut on = st.cmp_sel.contains(p);
                            let head = if u.is_empty() { p.clone() } else { format!("{p} ({u})") };
                            if ui.checkbox(&mut on, RichText::new(head).strong().size(12.5)).changed() {
                                if on { st.cmp_sel.insert(p.clone()) } else { st.cmp_sel.remove(p) };
                            }
                        }
                        ui.end_row();
                        for s in &self.project.samples {
                            ui.label(&s.name);
                            for (p, _) in &params {
                                ui.label(match s.mean_of(p) {
                                    Some((v, 1)) => fmt(v),
                                    Some((v, n)) => format!("{} (mean of {n})", fmt(v)),
                                    None => "—".into(),
                                });
                            }
                            ui.end_row();
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Comparison workbook + bar charts of the ticked parameters").clicked() {
                        acts.push(SAct::CompareTable);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Correlate");
                    for (id, v) in [("cx", &mut st.cmp_x), ("cy", &mut st.cmp_y)] {
                        egui::ComboBox::from_id_salt(id)
                            .selected_text(if v.is_empty() { if id == "cx" { "X parameter" } else { "Y parameter" }.to_string() } else { v.clone() })
                            .show_ui(ui, |ui| {
                                for (p, _) in &params {
                                    ui.selectable_value(v, p.clone(), p);
                                }
                            });
                    }
                    if ui.button("Scatter plot + Pearson r").clicked() {
                        acts.push(SAct::Correlate);
                    }
                });
            }
        });
        self.samples_ui = st;
        for a in acts {
            self.samples_act(a);
        }
    }

    fn samples_act(&mut self, a: SAct) {
        let st = &mut self.samples_ui;
        st.err.clear();
        let sel = st.sel.filter(|&i| i < self.project.samples.len());
        match a {
            SAct::Open(d) => {
                if let Some((w, _)) = self.doc_list().into_iter().find(|(_, n)| *n == d) {
                    self.activate(w);
                }
            }
            SAct::NewSample => {
                let mut name = st.new_name.trim().to_string();
                if name.is_empty() {
                    name = format!("Sample {:03}", self.project.samples.len() + 1);
                }
                if self.project.samples.iter().any(|s| s.name == name) {
                    st.err = format!("There is already a sample “{name}”.");
                    return;
                }
                st.new_name.clear();
                self.project.samples.push(Sample { name, ..Default::default() });
                st.sel = Some(self.project.samples.len() - 1);
            }
            SAct::DeleteSample(i) => {
                self.project.samples.remove(i);
                st.sel = None;
            }
            SAct::AddLink => {
                let Some(i) = sel else { return };
                if st.link_doc.is_empty() {
                    st.err = "Pick a document to link.".into();
                    return;
                }
                let tech = if st.link_tech.is_empty() { sm::guess_technique(&st.link_doc).to_string() } else { st.link_tech.clone() };
                let l = Link { technique: tech, condition: st.link_cond.trim().to_string(), doc: st.link_doc.clone() };
                let s = &mut self.project.samples[i];
                s.links.retain(|x| x.doc != l.doc);
                s.links.push(l);
            }
            SAct::RemoveLink(k) => {
                if let Some(i) = sel {
                    self.project.samples[i].links.remove(k);
                }
            }
            SAct::AddValue => {
                let Some(i) = sel else { return };
                let Some(v) = data::parse_num(&st.p_value) else {
                    st.err = "The value must be a number.".into();
                    return;
                };
                if st.p_name.trim().is_empty() {
                    st.err = "Give the parameter a name.".into();
                    return;
                }
                let tech = sm::KEY_PARAMS.iter().find(|k| k.0 == st.p_name).map(|k| k.2.to_string()).unwrap_or_else(|| st.p_tech.clone());
                self.project.samples[i].values.push(Value {
                    param: st.p_name.trim().into(),
                    value: v,
                    unit: st.p_unit.trim().into(),
                    technique: if tech.is_empty() { "Other".into() } else { tech },
                    source: "typed".into(),
                });
                st.p_value.clear();
            }
            SAct::RemoveValue(k) => {
                if let Some(i) = sel {
                    self.project.samples[i].values.remove(k);
                }
            }
            SAct::TakeValues => {
                let (Some(i), Some(r)) = (sel, st.take_report.filter(|&r| r < self.project.reports.len())) else { return };
                let rep = &self.project.reports[r];
                let cands = sm::candidates(&rep.table);
                let tech = sm::guess_technique(&rep.name).to_string();
                let picked: Vec<Value> = cands
                    .iter()
                    .zip(&st.take_pick)
                    .filter(|(_, on)| **on)
                    .map(|(c, _)| Value {
                        param: c.param.clone(),
                        value: c.value,
                        unit: c.unit.clone(),
                        technique: tech.clone(),
                        source: format!("{}: {}", rep.name, c.cell),
                    })
                    .collect();
                if picked.is_empty() {
                    st.err = "Tick at least one number.".into();
                    return;
                }
                let n = picked.len();
                let rname = rep.name.clone();
                st.take_pick.clear();
                let s = &mut self.project.samples[i];
                s.values.extend(picked);
                if !s.links.iter().any(|l| l.doc == rname) {
                    s.links.push(Link { technique: tech, condition: String::new(), doc: rname.clone() });
                }
                self.status = format!("Added {n} number{} from {rname}", if n == 1 { "" } else { "s" });
            }
            SAct::CompareTable => self.sample_comparison(),
            SAct::Correlate => self.sample_correlation(),
        }
        self.history_dirty = true;
    }

    fn sample_comparison(&mut self) {
        let params: Vec<(String, String)> =
            sm::all_params(&self.project.samples).into_iter().filter(|(p, _)| self.samples_ui.cmp_sel.contains(p)).collect();
        if params.is_empty() {
            self.samples_ui.err = "Tick the parameters to compare in the table headings.".into();
            return;
        }
        let ss = &self.project.samples;
        let name = self.unique_book("Sample comparison");
        let mut wb = Workbook::new(&name);
        wb.columns = vec![
            col("A", Designation::Label, "Sample", "", ss.iter().map(|s| s.name.clone()).collect()),
            col("B", Designation::Label, "Material", "", ss.iter().map(|s| s.material.clone()).collect()),
            col("C", Designation::X, "Sample no.", "", (1..=ss.len()).map(|k| k.to_string()).collect()),
        ];
        for (k, (p, u)) in params.iter().enumerate() {
            let cells = ss.iter().map(|s| s.mean_of(p).map(|v| fmt(v.0)).unwrap_or_default()).collect();
            wb.columns.push(col(&data::col_letter(3 + k), Designation::Y, p, u, cells));
        }
        wb.rows = ss.len().max(32);
        let key: Vec<String> = ss.iter().enumerate().map(|(k, s)| format!("{} = {}", k + 1, s.name)).collect();
        self.project.books.push(wb);
        let mut first = None;
        for (k, (p, u)) in params.iter().enumerate().take(8) {
            let mut g = Graph::new(&self.next_name("Graph"));
            g.x_title = "Sample no.".into();
            g.y_title = if u.is_empty() { p.clone() } else { format!("{p} ({u})") };
            g.legend = false;
            g.note = vec![key.join(" · ")];
            g.plots.push(DataPlot { book: name.clone(), ycol: data::col_letter(3 + k), kind: PlotKind::Column, color: k, label: None, style: None, panel: 0 });
            self.project.graphs.push(g);
            first.get_or_insert(self.project.graphs.len() - 1);
        }
        let b = self.project.books.len() - 1;
        self.activate(Win::Book(b));
        if let Some(g) = first {
            self.activate(Win::Graph(g));
        }
        self.status = format!("Compared {} parameter{} over {} samples", params.len(), if params.len() == 1 { "" } else { "s" }, ss_len(&self.project.samples));
    }

    fn sample_correlation(&mut self) {
        let (px, py) = (self.samples_ui.cmp_x.clone(), self.samples_ui.cmp_y.clone());
        if px.is_empty() || py.is_empty() || px == py {
            self.samples_ui.err = "Pick two different parameters to correlate.".into();
            return;
        }
        let pr = sm::pairs(&self.project.samples, &px, &py);
        if pr.len() < 2 {
            self.samples_ui.err = "Fewer than two samples have both numbers.".into();
            return;
        }
        let units = sm::all_params(&self.project.samples);
        let unit = |p: &str| units.iter().find(|(q, _)| q == p).map(|(_, u)| u.clone()).unwrap_or_default();
        let (ux, uy) = (unit(&px), unit(&py));
        let name = self.unique_book(&format!("Correlation {px} vs {py}"));
        let mut wb = Workbook::new(&name);
        wb.columns = vec![
            col("A", Designation::X, &px, &ux, pr.iter().map(|p| fmt(p.1)).collect()),
            col("B", Designation::Y, &py, &uy, pr.iter().map(|p| fmt(p.2)).collect()),
            col("C", Designation::Label, "Sample", "", pr.iter().map(|p| p.0.clone()).collect()),
        ];
        wb.rows = pr.len().max(32);
        self.project.books.push(wb);
        let r = sm::pearson(&pr.iter().map(|p| (p.1, p.2)).collect::<Vec<_>>());
        let rtext = match r {
            Some(r) => format!("Pearson r = {r:.3} (n = {})", pr.len()),
            None => format!("n = {}: too few samples or no spread for a correlation coefficient", pr.len()),
        };
        let mut g = Graph::new(&self.next_name("Graph"));
        g.x_title = if ux.is_empty() { px.clone() } else { format!("{px} ({ux})") };
        g.y_title = if uy.is_empty() { py.clone() } else { format!("{py} ({uy})") };
        g.legend = false;
        g.note = vec![rtext.clone()];
        g.plots.push(DataPlot { book: name, ycol: "B".into(), kind: PlotKind::Scatter, color: 0, label: None, style: None, panel: 0 });
        self.project.graphs.push(g);
        let gi = self.project.graphs.len() - 1;
        self.activate(Win::Graph(gi));
        self.status = rtext;
    }
}

fn ss_len(s: &[Sample]) -> usize {
    s.len()
}
