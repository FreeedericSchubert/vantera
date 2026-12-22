//! Menu bar, toolbar, sidebar, tabs, worksheet grid and graph view.

use super::*;
use super::keys::Cmd;

/// A toolbar button.
#[derive(Clone, Copy)]
enum Tool {
    NewProject,
    Open,
    Save,
    Import,
    ImportFolder,
    NewBook,
    AddCol,
    SetValues,
    Plot(PlotKind),
    AllSpectra(PlotKind),
    Linear,
    Fit,
    Batch,
    Stats,
    Raman,
    Pl,
    LaMaps,
    AdvFit,
    MapFit,
    Xps,
    Afm,
    Optical,
    MapOverlay,
    GraphProps,
    Rescale,
    Png,
    Svg,
    Csv,
    Theme,
}

const PLOT_KINDS: [PlotKind; 5] =
    [PlotKind::Line, PlotKind::Scatter, PlotKind::LineSymbol, PlotKind::Column, PlotKind::Contour];

impl App {
    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.label(RichText::new("◆ Vantera").strong().color(c_accent()));
            ui.add_space(8.0);
            ui.menu_button("File", |ui| {
                if self.cmd_button(ui, Cmd::NewProject) {
                    self.new_project();
                }
                if self.cmd_button(ui, Cmd::NewWorkbook) {
                    self.new_book();
                }
                if self.cmd_button(ui, Cmd::Open) {
                    self.open_dialog();
                }
                ui.separator();
                if self.cmd_button(ui, Cmd::Save) {
                    self.save(false);
                }
                if self.cmd_button(ui, Cmd::SaveAs) {
                    self.save(true);
                }
                ui.separator();
                if self.cmd_button(ui, Cmd::Import) {
                    self.import_dialog();
                }
                if ui.button("Import Folder of Spectra…").clicked() {
                    self.import_folder();
                }
                ui.menu_button("Export", |ui| {
                    if ui.button("Worksheet as CSV…").clicked() {
                        self.export_csv();
                    }
                    if ui.button("Results Table as CSV…").clicked() {
                        self.export_report();
                    }
                    if ui.add(egui::Button::new("Graph as PNG…").shortcut_text(self.key_text(ui.ctx(), Cmd::ExportPng))).clicked() {
                        self.export_graph(false);
                    }
                    if ui.button("Graph as SVG…").clicked() {
                        self.export_graph(true);
                    }
                    if ui.button("Figure for Publication (PDF, TIFF, PNG, SVG)…").clicked() {
                        self.open_figure();
                    }
                });
                ui.separator();
                if self.cmd_button(ui, Cmd::Quit) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui
                    .add_enabled(!self.undo.is_empty() || self.history_dirty, egui::Button::new("Undo").shortcut_text(self.key_text(ui.ctx(), Cmd::Undo)))
                    .clicked()
                {
                    self.undo();
                }
                if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("Redo").shortcut_text(self.key_text(ui.ctx(), Cmd::Redo))).clicked() {
                    self.redo();
                }
                ui.separator();
                let name = self.active.and_then(|a| self.doc_list().into_iter().find(|(w, _)| *w == a)).map(|(_, n)| n);
                let label = match &name {
                    Some(n) => format!("Delete “{n}”"),
                    None => "Delete".into(),
                };
                if ui.add_enabled(name.is_some(), egui::Button::new(label).shortcut_text(self.key_text(ui.ctx(), Cmd::Delete))).clicked()
                    && let Some(w) = self.active
                {
                    self.delete_doc(w);
                }
                ui.separator();
                if self.cmd_button(ui, Cmd::Shortcuts) {
                    self.dialog = Some(Dialog::Keys(Default::default()));
                }
            });
            ui.menu_button("Column", |ui| {
                ui.menu_button("Set As", |ui| {
                    for d in Designation::ALL {
                        if ui.button(designation_name(d)).clicked() {
                            self.actions.push(Action::SetDesignation(d));
                        }
                    }
                });
                if self.cmd_button(ui, Cmd::SetValues) {
                    self.actions.push(Action::SetValues);
                }
                if ui.button("Add New Columns…").clicked() {
                    self.actions.push(Action::AddColumns);
                }
                if ui.button("Delete Selected Columns").clicked() {
                    self.actions.push(Action::DeleteColumns);
                }
            });
            ui.menu_button("Plot", |ui| {
                for k in PLOT_KINDS {
                    if ui.button(k.name()).clicked() {
                        self.actions.push(Action::Plot(k));
                    }
                }
                ui.separator();
                if ui.button("Overlay of All Spectra").clicked() {
                    self.actions.push(Action::SpectraPlot(PlotKind::Line));
                }
                if ui.button("Contour of All Spectra").clicked() {
                    self.actions.push(Action::SpectraPlot(PlotKind::Contour));
                }
            });
            ui.menu_button("Graph", |ui| {
                if ui.button("Axes, Titles and Legend…").clicked() {
                    self.open_graph_props();
                }
                if ui.button("Figure for Publication…").on_hover_text("Journal presets: size in mm, text in pt, PDF/TIFF export").clicked() {
                    self.open_figure();
                }
                if ui.add(egui::Button::new("Rescale to Show All").shortcut_text(self.key_text(ui.ctx(), Cmd::Rescale))).clicked() {
                    if let Some(g) = self.active_graph() {
                        self.project.graphs[g].x_range = None;
                        self.project.graphs[g].y_range = None;
                    }
                }
                if ui.button("Remove Fit Curves").clicked() {
                    if let Some(g) = self.active_graph() {
                        self.project.graphs[g].fits.clear();
                        self.project.graphs[g].note.clear();
                    }
                }
            });
            ui.menu_button("Analysis", |ui| {
                if ui.button("Linear Fit").clicked() {
                    self.actions.push(Action::LinearFit(FuncKind::Line));
                }
                if ui.button("Polynomial Fit (order 2)").clicked() {
                    self.actions.push(Action::LinearFit(FuncKind::Parabola));
                }
                if ui.button("Polynomial Fit (order 3)").clicked() {
                    self.actions.push(Action::LinearFit(FuncKind::Poly3));
                }
                if self.cmd_button(ui, Cmd::NonlinearFit) {
                    self.actions.push(Action::OpenFit);
                }
                if ui.button("Batch Fit of Many Spectra…").clicked() {
                    self.actions.push(Action::OpenBatchFit);
                }
            });
            ui.menu_button("Spectroscopy", |ui| {
                if ui.button("Raman analysis (two modes)…").clicked() {
                    self.open_raman();
                }
                if ui.button("PL deconvolution (trion / A / B)…").clicked() {
                    self.open_pl();
                }
                if ui.button("Strain analysis (graphene / TMD presets, Raman or PL)…").clicked() {
                    self.open_strain();
                }
                ui.separator();
                if ui.button("LA(M) maps · LA / Si (one or several files)…").clicked() {
                    self.open_la_maps(vec![]);
                }
                ui.separator();
                if ui.button("Advanced spectral fitting (baselines, ties, global, bootstrap)…").clicked() {
                    self.open_advfit();
                }
                if ui.button("Fit a spectral map (parameter maps, masks, histograms)…").clicked() {
                    self.open_mapfit(None);
                }
                ui.separator();
                if ui.button("XPS analysis (BE axis, Shirley / Tougaard, doublets, quantification)…").clicked() {
                    self.open_xps();
                }
            });
            ui.menu_button("Microscopy", |ui| {
                if ui.button("Open AFM height map (.gsf, text, image)…").clicked() {
                    self.open_afm_dialog();
                }
                if ui.button("Bias series of current maps (C-AFM)…").on_hover_text("Folders of Asylum .ibw scans of one area at different bias: drift alignment, I–V curves of picked spots, constant-factor test").clicked() {
                    self.open_bias_dialog();
                }
                if ui.button("Open optical microscope image…").clicked() {
                    self.open_optical_dialog();
                }
                ui.separator();
                if ui.button("Lay a Raman / PL map over the image…").clicked() {
                    self.open_overlay();
                }
            });
            ui.menu_button("Samples", |ui| {
                if ui.button("Samples and experiments (measurements, key numbers, compare)…").clicked() {
                    self.open_samples(None);
                }
                if let Some(w) = self.active.filter(|w| *w != Win::Samples) {
                    let doc = self.name_of(w);
                    ui.menu_button(format!("Add “{doc}” to sample"), |ui| {
                        if self.project.samples.is_empty() {
                            ui.label("No samples yet");
                        }
                        let names: Vec<String> = self.project.samples.iter().map(|s| s.name.clone()).collect();
                        for (k, n) in names.iter().enumerate() {
                            if ui.button(n).clicked() {
                                self.link_to_sample(k, doc.clone());
                            }
                        }
                    });
                }
            });
            ui.menu_button("Statistics", |ui| {
                if ui.button("Statistics on Columns").clicked() {
                    self.actions.push(Action::Stats);
                }
            });
            ui.menu_button("View", |ui| {
                let label = if dark() { "Light mode" } else { "Dark mode" };
                if ui.add(egui::Button::new(label).shortcut_text(self.key_text(ui.ctx(), Cmd::ToggleTheme))).clicked() {
                    set_dark(ui.ctx(), !dark(), true);
                }
                if self.cmd_button(ui, Cmd::Fullscreen) {
                    let on = ui.ctx().input(|i| i.viewport().fullscreen.unwrap_or(false));
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(!on));
                }
            });
            ui.menu_button("Help", |ui| {
                if self.cmd_button(ui, Cmd::Shortcuts) {
                    self.dialog = Some(Dialog::Keys(Default::default()));
                }
                if ui.button("About Vantera").clicked() {
                    self.dialog = Some(Dialog::About);
                }
            });
        });
    }

    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        use Tool::*;
        let theme = if dark() { ("☀ Light", "Switch to the light look") } else { ("☾ Dark", "Switch to the dark look") };
        let groups: Vec<Vec<(&str, &str, Tool)>> = vec![
            vec![
                ("＋", "New project", NewProject),
                ("📂", "Open a project or data file", Open),
                ("💾", "Save project", Save),
                ("⬇", "Import ASCII / CSV", Import),
                ("🗀", "Import a whole folder of spectra", ImportFolder),
            ],
            vec![("▦ Book", "New workbook", NewBook), ("＋ Col", "Add a column", AddCol), ("ƒx", "Set column values from a formula", SetValues)],
            vec![
                ("📈 Line", "Line plot of the selected columns", Plot(PlotKind::Line)),
                ("⁘ Scatter", "Scatter plot", Plot(PlotKind::Scatter)),
                ("⊷ Line+Sym.", "Line + symbol plot", Plot(PlotKind::LineSymbol)),
                ("📊 Column", "Column (bar) plot", Plot(PlotKind::Column)),
                ("◍ Contour", "Contour map of the selected Y columns", Plot(PlotKind::Contour)),
                ("≋ Overlay", "Overlay of the first Y column of every workbook", AllSpectra(PlotKind::Line)),
                ("▤ Stack map", "Contour of all spectra (one workbook per row)", AllSpectra(PlotKind::Contour)),
            ],
            vec![
                ("∕ Linear", "Linear fit", Linear),
                ("∿ Fit", "Nonlinear curve fit (also several peaks)", Fit),
                ("⧉ Batch", "Fit the same function to many spectra", Batch),
                ("Σ Stats", "Statistics on columns", Stats),
            ],
            vec![
                ("Raman", "Raman analysis (two modes)", Raman),
                ("PL", "PL deconvolution (trion / A / B)", Pl),
                ("LA maps", "LA(M) maps · LA / Si (one or several files)", LaMaps),
                ("Adv. fit", "Advanced spectral fitting (baselines, ties, global fit, bootstrap)", AdvFit),
                ("Map fit", "Fit a spectral map (parameter maps, masks, histograms)", MapFit),
                ("XPS", "XPS analysis (binding-energy axis, Shirley / Tougaard, doublets, quantification)", Xps),
            ],
            vec![
                ("◎ AFM", "Open an AFM height map: levelling, grains, roughness, profiles, flake thickness, 3D", Afm),
                ("Optical", "Open an optical microscope image: channels, contrast, flake segmentation", Optical),
                ("Map overlay", "Lay a Raman / PL map over the open AFM or optical image", MapOverlay),
            ],
            vec![("⚙ Axes", "Axes, titles and legend of the open graph", GraphProps), ("⤢ Rescale", "Rescale the open graph to show all data", Rescale)],
            vec![
                ("PNG", "Export the open graph as PNG", Png),
                ("SVG", "Export the open graph as SVG", Svg),
                ("CSV", "Export the open results table as CSV", Csv),
            ],
            vec![(theme.0, theme.1, Theme)],
        ];
        let mut acts: Vec<Tool> = vec![];
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
            for (gi, group) in groups.iter().enumerate() {
                // start a new row when this group (its width from the last frame) doesn't fit
                let wid = ui.scope_id().with(("toolbar-group", gi));
                let w: f32 = ui.data(|d| d.get_temp(wid)).unwrap_or(0.0);
                if gi > 0 {
                    if ui.available_size_before_wrap().x < w + 6.0 {
                        ui.end_row();
                    } else {
                        ui.add_space(6.0);
                    }
                }
                let shown = egui::Frame::new()
                    .fill(c_surface())
                    .stroke(Stroke::new(1.0, c_border()))
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(4, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (text, tip, t) in group.iter() {
                                let b = egui::Button::new(RichText::new(*text).size(13.5)).frame(false);
                                if ui.add(b).on_hover_text(*tip).clicked() {
                                    acts.push(*t);
                                }
                            }
                        });
                    });
                let gw = shown.response.rect.width();
                ui.data_mut(|d| d.insert_temp(wid, gw));
            }
        });
        for a in acts {
            match a {
                NewProject => self.new_project(),
                Open => self.open_dialog(),
                Save => self.save(false),
                Import => self.import_dialog(),
                ImportFolder => self.import_folder(),
                NewBook => self.new_book(),
                AddCol => match self.active {
                    Some(Win::Book(bk)) => {
                        self.project.books[bk].add_column();
                    }
                    _ => self.message("Add Column", "Open a workbook first."),
                },
                SetValues => self.actions.push(Action::SetValues),
                Plot(k) => self.actions.push(Action::Plot(k)),
                AllSpectra(k) => self.actions.push(Action::SpectraPlot(k)),
                Linear => self.actions.push(Action::LinearFit(FuncKind::Line)),
                Fit => self.actions.push(Action::OpenFit),
                Batch => self.actions.push(Action::OpenBatchFit),
                Stats => self.actions.push(Action::Stats),
                Raman => self.open_raman(),
                Pl => self.open_pl(),
                LaMaps => self.open_la_maps(vec![]),
                AdvFit => self.open_advfit(),
                MapFit => self.open_mapfit(None),
                Xps => self.open_xps(),
                Afm => self.open_afm_dialog(),
                Optical => self.open_optical_dialog(),
                MapOverlay => self.open_overlay(),
                GraphProps => self.open_graph_props(),
                Rescale => match self.active_graph() {
                    Some(g) => {
                        self.project.graphs[g].x_range = None;
                        self.project.graphs[g].y_range = None;
                    }
                    None => self.message("Rescale", "Open a graph first."),
                },
                Png => self.export_graph(false),
                Svg => self.export_graph(true),
                Csv => self.export_report(),
                Theme => set_dark(ui.ctx(), !dark(), true),
            }
        }
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        let pname = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled project".into());
        ui.label(RichText::new("PROJECT").size(11.0).color(c_muted()).strong());
        ui.label(RichText::new(pname).size(15.0).strong());
        ui.add_space(8.0);
        // samples first: the project is organised around them
        ui.horizontal(|ui| {
            ui.label(RichText::new("SAMPLES").size(11.0).color(c_muted()).strong());
            if ui.small_button("＋").on_hover_text("Open the Samples view to add a sample").clicked() {
                self.open_samples(None);
            }
        });
        if self.project.samples.is_empty() {
            ui.label(RichText::new("—").color(c_muted()));
        }
        let mut open_sample = None;
        for (k, s) in self.project.samples.iter().enumerate() {
            let selected = self.active == Some(Win::Samples) && self.samples_ui.sel == Some(k);
            let text = format!("◈  {}{}", s.name, if s.material.is_empty() { String::new() } else { format!(" · {}", s.material) });
            if ui.selectable_label(selected, text).clicked() {
                open_sample = Some(k);
            }
        }
        if let Some(k) = open_sample {
            self.open_samples(Some(k));
        }
        let docs = self.doc_list();
        let mut delete = None;
        let mut add_to: Option<(usize, String)> = None;
        let sample_names: Vec<String> = self.project.samples.iter().map(|s| s.name.clone()).collect();
        for (title, kind) in [("WORKBOOKS", 0u8), ("GRAPHS", 1), ("IMAGES", 3), ("RESULTS", 2)] {
            let items: Vec<&(Win, String)> = docs
                .iter()
                .filter(|(w, _)| matches!((w, kind), (Win::Book(_), 0) | (Win::Graph(_), 1) | (Win::Report(_), 2) | (Win::Image(_), 3)))
                .collect();
            ui.add_space(6.0);
            ui.label(RichText::new(title).size(11.0).color(c_muted()).strong());
            if items.is_empty() {
                ui.label(RichText::new("—").color(c_muted()));
            }
            for (w, name) in items {
                let selected = self.active == Some(*w);
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                let fill = if selected {
                    c_accent_soft()
                } else if resp.hovered() {
                    c_hover()
                } else {
                    Color32::TRANSPARENT
                };
                let p = ui.painter();
                p.rect_filled(rect, 8.0, fill);
                let color = if selected { c_accent() } else { c_text() };
                p.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, icon(*w), FontId::proportional(14.0), color);
                p.text(rect.left_center() + vec2(32.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(14.0), color);
                if resp.clicked() || resp.secondary_clicked() {
                    self.activate(*w);
                    self.sidebar_focus = true;
                }
                resp.context_menu(|ui| {
                    if !sample_names.is_empty() {
                        ui.menu_button("Add to sample", |ui| {
                            for (k, n) in sample_names.iter().enumerate() {
                                if ui.button(n).clicked() {
                                    add_to = Some((k, name.clone()));
                                    ui.close();
                                }
                            }
                        });
                    }
                    if ui.add(egui::Button::new("Delete").shortcut_text(self.binds.text(ui.ctx(), Cmd::Delete))).clicked() {
                        delete = Some(*w);
                        ui.close();
                    }
                });
            }
        }
        if let Some((k, d)) = add_to {
            self.link_to_sample(k, d);
        }
        if let Some(w) = delete {
            self.delete_doc(w);
        }
    }

    /// A menu entry for a command, showing its key; true when clicked.
    fn cmd_button(&self, ui: &mut egui::Ui, c: Cmd) -> bool {
        ui.add(egui::Button::new(c.label()).shortcut_text(self.key_text(ui.ctx(), c))).clicked()
    }

    fn tab_strip(&mut self, ui: &mut egui::Ui) {
        let mut close = None;
        let mut pick = None;
        egui::ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for &w in &self.tabs {
                    let active = self.active == Some(w);
                    let frame = egui::Frame::new()
                        .fill(if active { c_surface() } else { Color32::TRANSPARENT })
                        .stroke(if active { Stroke::new(1.0, c_border()) } else { Stroke::NONE })
                        .corner_radius(CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 })
                        .inner_margin(Margin { left: 12, right: 6, top: 6, bottom: 6 });
                    frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let color = if active { c_text() } else { c_muted() };
                            let text = RichText::new(format!("{}  {}", icon(w), self.name_of(w))).color(color);
                            if ui.add(egui::Label::new(text).sense(Sense::click())).clicked() {
                                pick = Some(w);
                            }
                            if ui.add(egui::Button::new(RichText::new("×").color(c_muted())).frame(false).small()).clicked() {
                                close = Some(w);
                            }
                        });
                    });
                }
            });
        });
        if let Some(w) = pick {
            self.active = Some(w);
        }
        if let Some(w) = close {
            self.close_tab(w);
        }
    }

    pub(super) fn workspace(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new().inner_margin(Margin { left: 12, right: 12, top: 8, bottom: 0 }).show(ui, |ui| {
            self.tab_strip(ui);
        });
        let card = egui::Frame::new()
            .fill(c_surface())
            .stroke(Stroke::new(1.0, c_border()))
            .corner_radius(12)
            .inner_margin(Margin::same(10))
            .outer_margin(Margin { left: 12, right: 12, top: 0, bottom: 12 });
        card.show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            match self.active {
                Some(Win::Book(b)) => self.book_ui(ui, b),
                Some(Win::Graph(g)) => self.graph_ui(ui, g),
                Some(Win::Report(r)) => report_ui(ui, &self.project.reports[r]),
                Some(Win::Image(i)) => self.image_ui(ui, i),
                Some(Win::Samples) => self.samples_view(ui),
                None => {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("Open a workbook or graph from the sidebar, or import a data file.").color(c_muted()),
                        );
                    });
                }
            }
        });
    }

    fn book_keys(&mut self, ui: &egui::Ui, b: usize, nrows: usize) {
        let st = self.books_ui.entry(b).or_default();
        let wb = &mut self.project.books[b];
        let events = ui.ctx().input(|i| i.events.clone());
        for ev in events {
            match ev {
                egui::Event::Text(t) if st.edit.is_none() => {
                    if let Some(c) = st.cursor {
                        st.edit = Some((c, t));
                    }
                }
                egui::Event::Key { key, pressed: true, modifiers, .. } if st.edit.is_none() => {
                    let Some(c) = st.cursor else { continue };
                    let last = wb.columns.len().saturating_sub(1);
                    let meta_last = META_ROWS.len() - 1;
                    st.cursor = Some(match (c, key) {
                        (Cell::Data(r, k), Key::ArrowDown) => Cell::Data((r + 1).min(nrows), k),
                        (Cell::Data(0, k), Key::ArrowUp) => Cell::Meta(meta_last, k),
                        (Cell::Data(r, k), Key::ArrowUp) => Cell::Data(r - 1, k),
                        (Cell::Meta(m, k), Key::ArrowDown) if m < meta_last => Cell::Meta(m + 1, k),
                        (Cell::Meta(_, k), Key::ArrowDown) => Cell::Data(0, k),
                        (Cell::Meta(m, k), Key::ArrowUp) => Cell::Meta(m.saturating_sub(1), k),
                        (Cell::Data(r, k), Key::ArrowRight | Key::Tab) => Cell::Data(r, (k + 1).min(last)),
                        (Cell::Data(r, k), Key::ArrowLeft) => Cell::Data(r, k.saturating_sub(1)),
                        (Cell::Meta(m, k), Key::ArrowRight | Key::Tab) => Cell::Meta(m, (k + 1).min(last)),
                        (Cell::Meta(m, k), Key::ArrowLeft) => Cell::Meta(m, k.saturating_sub(1)),
                        (c, Key::Enter | Key::F2) => {
                            st.edit = Some((c, cell_text(wb, c)));
                            c
                        }
                        (c, Key::Delete | Key::Backspace) if !modifiers.any() => {
                            set_cell(wb, c, String::new());
                            c
                        }
                        (c, _) => c,
                    });
                }
                _ => {}
            }
        }
    }

    pub(super) fn book_ui(&mut self, ui: &mut egui::Ui, b: usize) {
        let row_h = 26.0;
        let col_w = 110.0;
        let head_w = 84.0;
        let nrows = {
            let wb = &self.project.books[b];
            wb.rows.max(wb.data_rows() + 1)
        };
        if self.dialog.is_none() {
            self.book_keys(ui, b, nrows);
        }
        let st = self.books_ui.entry(b).or_default();
        let wb = &mut self.project.books[b];
        let total = 1 + META_ROWS.len() + nrows;
        let font = FontId::proportional(13.5);
        let actions = &mut self.actions;

        let mut commit: Option<(Cell, String, bool)> = None;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        egui::ScrollArea::both().auto_shrink([false, false]).show_rows(ui, row_h, total, |ui, range| {
            ui.set_min_width(head_w + col_w * wb.columns.len() as f32);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for row in range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let (rect, resp) = ui.allocate_exact_size(vec2(head_w, row_h), Sense::click());
                    let p = ui.painter();
                    p.rect_filled(rect, 0.0, c_header_bg());
                    p.line_segment([rect.left_bottom() - vec2(0.0, 0.5), rect.right_bottom() - vec2(0.0, 0.5)], Stroke::new(1.0, c_grid_line()));
                    p.line_segment([rect.right_top() - vec2(0.5, 0.0), rect.right_bottom() - vec2(0.5, 0.0)], Stroke::new(1.0, c_border()));
                    let label = match row {
                        0 => String::new(),
                        r if r <= META_ROWS.len() => META_ROWS[r - 1].to_string(),
                        r => (r - META_ROWS.len()).to_string(),
                    };
                    p.text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, label, FontId::proportional(12.5), c_muted());
                    if resp.clicked() {
                        st.sel_cols.clear();
                    }
                    for c in 0..wb.columns.len() {
                        let (rect, resp) = ui.allocate_exact_size(vec2(col_w, row_h), Sense::click());
                        let selected_col = st.sel_cols.contains(&c);
                        if row == 0 {
                            column_header(ui, rect, &wb.columns[c], selected_col);
                            if resp.clicked() {
                                if !ui.input(|i| i.modifiers.ctrl || i.modifiers.shift) {
                                    st.sel_cols.clear();
                                }
                                st.sel_cols.insert(c);
                                st.cursor = None;
                                st.edit = None;
                            }
                            resp.context_menu(|ui| {
                                if !st.sel_cols.contains(&c) {
                                    st.sel_cols.clear();
                                    st.sel_cols.insert(c);
                                }
                                column_menu(ui, wb, st, actions);
                            });
                            continue;
                        }
                        let cell = if row <= META_ROWS.len() {
                            Cell::Meta(row - 1, c)
                        } else {
                            Cell::Data(row - 1 - META_ROWS.len(), c)
                        };
                        let is_cursor = st.cursor == Some(cell);
                        if let Some((e, buf)) = st.edit.as_mut() {
                            if *e == cell {
                                ui.painter().rect_filled(rect, 0.0, c_surface());
                                let te = egui::TextEdit::singleline(buf)
                                    .font(font.clone())
                                    .frame(egui::Frame::NONE)
                                    .desired_width(col_w - 12.0);
                                let r = ui.put(rect.shrink2(vec2(6.0, 3.0)), te);
                                ui.painter().rect_stroke(rect, 4.0, Stroke::new(2.0, c_accent()), StrokeKind::Inside);
                                r.request_focus();
                                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                                if ui.input(|i| i.key_pressed(Key::Escape)) {
                                    st.edit = None;
                                } else if enter || r.lost_focus() {
                                    commit = Some((cell, buf.clone(), enter));
                                }
                                continue;
                            }
                        }
                        let p = ui.painter();
                        let meta = matches!(cell, Cell::Meta(..));
                        let bg = if is_cursor || selected_col {
                            c_accent_soft()
                        } else if meta {
                            c_sidebar()
                        } else if resp.hovered() {
                            c_row_hover()
                        } else {
                            c_surface()
                        };
                        p.rect_filled(rect, 0.0, bg);
                        p.line_segment([rect.left_bottom() - vec2(0.0, 0.5), rect.right_bottom() - vec2(0.0, 0.5)], Stroke::new(1.0, c_grid_line()));
                        p.line_segment([rect.right_top() - vec2(0.5, 0.0), rect.right_bottom() - vec2(0.5, 0.0)], Stroke::new(1.0, c_grid_line()));
                        if is_cursor {
                            p.rect_stroke(rect, 4.0, Stroke::new(2.0, c_accent()), StrokeKind::Inside);
                        }
                        let text = cell_text(wb, cell);
                        if !text.is_empty() {
                            let num = !meta && data::parse_num(&text).is_some();
                            let shown = clip_text(&text.replace('\n', " · "), 13);
                            let color = if meta { c_muted() } else { c_text() };
                            if num {
                                p.text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, shown, font.clone(), color);
                            } else {
                                p.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, shown, font.clone(), color);
                            }
                        }
                        if resp.clicked() {
                            st.cursor = Some(cell);
                            st.sel_cols.clear();
                            st.edit = None;
                        }
                        if resp.double_clicked() {
                            st.edit = Some((cell, cell_text(wb, cell)));
                        }
                    }
                });
            }
        });
        if let Some((cell, text, enter)) = commit {
            set_cell(wb, cell, text);
            st.edit = None;
            if enter {
                st.cursor = Some(match cell {
                    Cell::Data(r, c) => Cell::Data(r + 1, c),
                    Cell::Meta(m, c) if m + 1 < META_ROWS.len() => Cell::Meta(m + 1, c),
                    Cell::Meta(_, c) => Cell::Data(0, c),
                });
            }
            if let Cell::Data(r, _) = cell {
                if r + 1 >= wb.rows {
                    wb.rows = r + 2;
                }
            }
        }
        // quick summary of the selected columns in the status bar
        let vals: Vec<f64> = st.sel_cols.iter().flat_map(|&c| wb.columns[c].numbers()).collect();
        if !vals.is_empty() {
            let s = fit::stats(&vals);
            self.status = format!("Average = {}    Sum = {}    Count = {}", sig(s.mean), sig(s.sum), s.n);
        }
    }

    pub(super) fn graph_ui(&mut self, ui: &mut egui::Ui, g: usize) {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        let page = fit_aspect(rect, graph::page_aspect(&self.project.graphs[g]));
        self.graph_rects.insert(g, page);
        let gr = &self.project.graphs[g];
        let (shown, series) = graph::shown(gr, &self.project.books);
        let (prims, lay) = graph::render(shown.as_ref().unwrap_or(gr), &series, page);
        paint(&ui.painter_at(rect), &prims);
        if let Some(p) = resp.hover_pos() {
            if lay.frame.contains(p) {
                let (x, y) = lay.from_screen(p);
                self.status = format!("{}    X = {}    Y = {}", gr.name, sig(x), sig(y));
            }
        }
        if resp.double_clicked() {
            self.open_graph_props();
        }
        resp.context_menu(|ui| {
            if ui.button("Axes, Titles and Legend…").clicked() {
                self.open_graph_props();
                ui.close();
            }
            ui.menu_button("Change Plot Type", |ui| {
                for k in PLOT_KINDS {
                    if ui.button(k.name()).clicked() {
                        for p in &mut self.project.graphs[g].plots {
                            p.kind = k;
                        }
                        ui.close();
                    }
                }
            });
            if ui.button("Nonlinear Curve Fit…").clicked() {
                self.actions.push(Action::OpenFit);
                ui.close();
            }
            if ui.button("Linear Fit").clicked() {
                self.actions.push(Action::LinearFit(FuncKind::Line));
                ui.close();
            }
            if ui.button("Figure for Publication…").clicked() {
                ui.close();
                self.open_figure();
            }
            ui.separator();
            if ui.button("Export as PNG…").clicked() {
                ui.close();
                self.export_graph(false);
            }
            if ui.button("Export as SVG…").clicked() {
                ui.close();
                self.export_graph(true);
            }
        });
    }
}

fn icon(w: Win) -> &'static str {
    match w {
        Win::Book(_) => "▦",
        Win::Graph(_) => "📈",
        Win::Report(_) => "📄",
        Win::Image(_) => "◎",
        Win::Samples => "◈",
    }
}

fn column_header(ui: &egui::Ui, rect: Rect, col: &data::Column, selected: bool) {
    let p = ui.painter();
    p.rect_filled(rect, 0.0, if selected { c_accent_soft() } else { c_header_bg() });
    p.line_segment([rect.left_bottom() - vec2(0.0, 0.5), rect.right_bottom() - vec2(0.0, 0.5)], Stroke::new(1.0, c_border()));
    p.line_segment([rect.right_top() - vec2(0.5, 0.0), rect.right_bottom() - vec2(0.5, 0.0)], Stroke::new(1.0, c_grid_line()));
    p.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, &col.short, FontId::proportional(13.5), c_text());
    // designation chip (X, Y, yEr, L, N)
    let tag = col.designation.tag();
    let w = 9.0 * tag.len() as f32 + 8.0;
    let chip = Rect::from_min_size(rect.right_center() - vec2(10.0 + w, 9.0), vec2(w, 18.0));
    let fill = match col.designation {
        Designation::X => c_chip_x(),
        Designation::Y => c_accent_soft(),
        Designation::YError => c_chip_err(),
        _ => c_chip_other(),
    };
    p.rect_filled(chip, 9.0, fill);
    p.text(chip.center(), Align2::CENTER_CENTER, tag, FontId::proportional(11.5), c_text());
}

fn column_menu(ui: &mut egui::Ui, wb: &mut Workbook, st: &mut BookUi, actions: &mut Vec<Action>) {
    ui.menu_button("Set As", |ui| {
        for d in Designation::ALL {
            if ui.button(designation_name(d)).clicked() {
                for &k in &st.sel_cols {
                    wb.columns[k].designation = d;
                }
                ui.close();
            }
        }
    });
    if ui.button("Set Column Values…").clicked() {
        actions.push(Action::SetValues);
        ui.close();
    }
    ui.menu_button("Plot", |ui| {
        for k in PLOT_KINDS {
            if ui.button(k.name()).clicked() {
                actions.push(Action::Plot(k));
                ui.close();
            }
        }
    });
    if ui.button("Statistics on Columns").clicked() {
        actions.push(Action::Stats);
        ui.close();
    }
    ui.separator();
    if ui.button("Delete Column").clicked() {
        actions.push(Action::DeleteColumns);
        ui.close();
    }
}
