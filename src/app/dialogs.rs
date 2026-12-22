//! Modal dialogs: Set Column Values, Nonlinear Curve Fit, graph settings, messages.

use super::*;
use crate::graph::Palette;

impl App {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let mut keep = true;
        let mut post: Option<Box<dyn FnOnce(&mut App)>> = None;
        let win = |title: &str| {
            egui::Window::new(RichText::new(title.to_string()).strong())
                .collapsible(false)
                .resizable(false)
                .movable(true)
                .pivot(Align2::CENTER_CENTER)
                .default_pos(ctx.content_rect().center())
                .constrain(true)
                .order(Order::Foreground)
                .frame(egui::Frame::window(&ctx.global_style()).inner_margin(Margin::same(16)))
        };
        match &mut d {
            Dialog::Spectro(sd) => {
                let title = sd.title();
                win(&title).show(ctx, |ui| keep = self.spectro_dialog(ui, sd));
            }
            Dialog::AfmChannels(cp) => {
                win("Open AFM channels").show(ctx, |ui| keep = self.channel_pick_dialog(ui, cp));
            }
            Dialog::Bias(b) => {
                win(bias_ui::TITLE).show(ctx, |ui| keep = self.bias_dialog(ui, b));
            }
            Dialog::Figure(g) => {
                let g = *g;
                win("Figure for Publication").show(ctx, |ui| keep = self.figure_dialog(ui, g));
            }
            Dialog::AdvFit(a) => {
                win(a.title()).show(ctx, |ui| keep = self.advfit_dialog(ui, a));
            }
            Dialog::Message(title, text) => {
                win(title).show(ctx, |ui| {
                    ui.label(text.as_str());
                    ui.add_space(8.0);
                    if primary(ui, "OK").clicked() {
                        keep = false;
                    }
                });
            }
            Dialog::Keys(kd) => {
                egui::Window::new(RichText::new("Keyboard Shortcuts").strong())
                    .collapsible(false)
                    .resizable(false)
                    .movable(true)
                    .pivot(Align2::CENTER_CENTER)
                    .default_pos(ctx.content_rect().center())
                    .constrain(true)
                    .order(Order::Foreground)
                    .frame(egui::Frame::window(&ctx.global_style()).inner_margin(Margin::same(16)))
                    .show(ctx, |ui| keep = kd.ui(ui, &mut self.binds));
            }
            Dialog::About => {
                win("About Vantera").show(ctx, |ui| {
                    ui.label(RichText::new("◆ Vantera").size(20.0).strong().color(c_accent()));
                    ui.label("Worksheets, graphs, curve fitting and statistics for Linux.");
                    ui.label(RichText::new("Fitter: Levenberg–Marquardt, tolerance 1E-9, up to 100 iterations.").color(c_muted()));
                    ui.add_space(8.0);
                    if primary(ui, "OK").clicked() {
                        keep = false;
                    }
                });
            }
            Dialog::AddColumns { book, n } => {
                win("Add New Columns").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Number of columns to add");
                        ui.add(egui::DragValue::new(n).range(1..=100));
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if primary(ui, "Add").clicked() {
                            for _ in 0..*n {
                                self.project.books[*book].add_column();
                            }
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::SetValues { book, col, formula, from, to, err } => {
                let wb = &self.project.books[*book];
                let title = format!("Set Values · {} · column {}", wb.name, wb.columns[*col].short);
                let names: Vec<String> = wb.columns.iter().map(|c| c.short.clone()).collect();
                win(&title).show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Rows from");
                        ui.add(egui::DragValue::new(from).range(1..=1_000_000));
                        ui.label("to");
                        ui.add(egui::DragValue::new(to).range(1..=1_000_000));
                    });
                    ui.label(RichText::new(format!("Col({}) =", names[*col])).strong());
                    ui.add(
                        egui::TextEdit::multiline(formula).desired_rows(3).desired_width(440.0).font(egui::TextStyle::Monospace),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Columns: {} (write col(A) or A) · i = row number · + − * / ^ · sin cos tan exp ln log sqrt abs · pi",
                            names.join(", ")
                        ))
                        .size(12.0)
                        .color(c_muted()),
                    );
                    if !err.is_empty() {
                        ui.colored_label(c_error(), err.as_str());
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let mut apply = |close: bool, keep: &mut bool, err: &mut String| {
                            let (b, c, f, a, z) = (*book, *col, formula.clone(), *from, *to);
                            match self.project.books[b].apply_formula(c, &f, a.max(1) - 1, z.max(a).max(1) - 1) {
                                Ok(()) => {
                                    err.clear();
                                    if close {
                                        *keep = false;
                                    }
                                }
                                Err(e) => *err = e,
                            }
                        };
                        if primary(ui, "OK").clicked() {
                            apply(true, &mut keep, err);
                        }
                        if ui.button("Apply").clicked() {
                            apply(false, &mut keep, err);
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::Fit { src, setup, err } => {
                let choices: Vec<(String, String, Option<usize>)> = match src.graph {
                    Some(g) => {
                        self.project.graphs[g].plots.iter().map(|p| (p.book.clone(), p.ycol.clone(), Some(g))).collect()
                    }
                    None => self
                        .project
                        .books
                        .iter()
                        .find(|b| b.name == src.book)
                        .map(|b| {
                            b.columns
                                .iter()
                                .filter(|c| c.designation == Designation::Y)
                                .map(|c| (b.name.clone(), c.short.clone(), None))
                                .collect()
                        })
                        .unwrap_or_default(),
                };
                win("Nonlinear Curve Fit").show(ctx, |ui| {
                    egui::Grid::new("fitgrid").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                        ui.label(RichText::new("Data").color(c_muted()));
                        egui::ComboBox::from_id_salt("fitsrc")
                            .selected_text(format!("{} · {}", src.book, src.ycol))
                            .show_ui(ui, |ui| {
                                for (b, c, g) in &choices {
                                    if ui.selectable_label(src.book == *b && src.ycol == *c, format!("{b} · {c}")).clicked() {
                                        *src = FitSource { book: b.clone(), ycol: c.clone(), graph: *g };
                                    }
                                }
                            });
                        ui.end_row();
                        setup_rows(ui, setup);
                    });
                    fit_footer(ui, err);
                    ui.horizontal(|ui| {
                        if primary(ui, "Fit").clicked() {
                            let pts = setup.window(self.source_points(src));
                            match setup.model().and_then(|m| fit::fit(&m, &pts, None)) {
                                Ok(r) => {
                                    let s = src.clone();
                                    self.last_setup = setup.clone();
                                    post = Some(Box::new(move |app: &mut App| app.finish_fit(s, r, false)));
                                    keep = false;
                                }
                                Err(e) => *err = e,
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::BatchFit { setup, ycol, books, graphs, err } => {
                let names: Vec<(String, usize)> =
                    self.project.books.iter().map(|b| (b.name.clone(), b.data_rows())).collect();
                books.resize(names.len(), false);
                win("Batch Fit · same function for many spectra").show(ctx, |ui| {
                    egui::Grid::new("batchgrid").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                        ui.label(RichText::new("Y column").color(c_muted()));
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(ycol).desired_width(50.0));
                            ui.label(RichText::new("short name, e.g. B = first Y column after the X column").size(12.0).color(c_muted()));
                        });
                        ui.end_row();
                        setup_rows(ui, setup);
                        ui.label(RichText::new("Graphs").color(c_muted()));
                        ui.checkbox(graphs, "Make a graph of each spectrum with its fit");
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Spectra ({} of {})", books.iter().filter(|b| **b).count(), names.len())).strong());
                        if ui.small_button("All").clicked() {
                            books.iter_mut().zip(&names).for_each(|(b, n)| *b = n.1 > 0);
                        }
                        if ui.small_button("None").clicked() {
                            books.iter_mut().for_each(|b| *b = false);
                        }
                    });
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        for (sel, (name, rows)) in books.iter_mut().zip(&names) {
                            ui.add_enabled(*rows > 0, egui::Checkbox::new(sel, format!("{name}  ({rows} points)")));
                        }
                    });
                    fit_footer(ui, err);
                    ui.horizontal(|ui| {
                        if primary(ui, "Fit all").clicked() {
                            let chosen: Vec<usize> = books.iter().enumerate().filter(|(_, b)| **b).map(|(i, _)| i).collect();
                            if chosen.is_empty() {
                                *err = "Tick at least one spectrum.".into();
                            } else {
                                let (s, y, g) = (setup.clone(), ycol.trim().to_string(), *graphs);
                                match self.run_batch_fit(&s, &y, &chosen, g) {
                                    Ok(()) => {
                                        self.last_setup = s;
                                        keep = false;
                                    }
                                    Err(e) => *err = e,
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                });
            }
            Dialog::GraphProps { graph: g, auto_x, auto_y, auto_z, xr, yr, zr } => {
                let gr = &mut self.project.graphs[*g];
                let has_z = gr.plots.iter().any(|p| matches!(p.kind, PlotKind::Map | PlotKind::Contour));
                let is_map = gr.plots.iter().any(|p| p.kind == PlotKind::Map);
                win(&format!("Graph settings · {}", gr.name)).show(ctx, |ui| {
                    egui::Grid::new("gp").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                        if let Some(c) = gr.x_conv.as_mut() {
                            ui.label(RichText::new("X unit").color(c_muted()));
                            ui.horizontal(|ui| {
                                let before = *c;
                                xunit_pick(ui, "gp_xunit", c);
                                if *c != before {
                                    // keep the typed X range on the same spectral positions
                                    for v in [&mut xr.0, &mut xr.1] {
                                        if let Some(x) = data::parse_num(v) {
                                            *v = sig(c.fwd(before.back(x)));
                                        }
                                    }
                                    if let (Some(a), Some(b)) = (data::parse_num(&xr.0), data::parse_num(&xr.1)) {
                                        if a > b {
                                            std::mem::swap(&mut xr.0, &mut xr.1);
                                        }
                                    }
                                }
                            });
                            ui.end_row();
                        }
                        ui.label(RichText::new("X axis title").color(c_muted()));
                        if gr.x_conv.is_some_and(|c| c.show != c.native) {
                            ui.label(RichText::new("set by the X unit").color(c_muted()));
                        } else {
                            ui.text_edit_singleline(&mut gr.x_title);
                        }
                        ui.end_row();
                        ui.label(RichText::new("Y axis title").color(c_muted()));
                        ui.text_edit_singleline(&mut gr.y_title);
                        ui.end_row();
                        ui.label(RichText::new("X scale").color(c_muted()));
                        ui.horizontal(|ui| {
                            ui.checkbox(auto_x, "Auto");
                            ui.add_enabled(!*auto_x, egui::TextEdit::singleline(&mut xr.0).desired_width(70.0));
                            ui.label("to");
                            ui.add_enabled(!*auto_x, egui::TextEdit::singleline(&mut xr.1).desired_width(70.0));
                            ui.checkbox(&mut gr.x_log, "Log10");
                        });
                        ui.end_row();
                        ui.label(RichText::new("Y scale").color(c_muted()));
                        ui.horizontal(|ui| {
                            ui.checkbox(auto_y, "Auto");
                            ui.add_enabled(!*auto_y, egui::TextEdit::singleline(&mut yr.0).desired_width(70.0));
                            ui.label("to");
                            ui.add_enabled(!*auto_y, egui::TextEdit::singleline(&mut yr.1).desired_width(70.0));
                            ui.checkbox(&mut gr.y_log, "Log10");
                        });
                        ui.end_row();
                        ui.label(RichText::new("Legend").color(c_muted()));
                        ui.checkbox(&mut gr.legend, "Show");
                        ui.end_row();
                        if has_z {
                            ui.label(RichText::new("Colour bar title").color(c_muted()));
                            ui.text_edit_singleline(&mut gr.z_title);
                            ui.end_row();
                            ui.label(RichText::new("Colour limits").color(c_muted()));
                            ui.horizontal(|ui| {
                                ui.checkbox(auto_z, "Auto");
                                ui.add_enabled(!*auto_z, egui::TextEdit::singleline(&mut zr.0).desired_width(70.0));
                                ui.label("to");
                                ui.add_enabled(!*auto_z, egui::TextEdit::singleline(&mut zr.1).desired_width(70.0));
                                ui.checkbox(&mut gr.z_log, "Log10");
                            });
                            ui.end_row();
                            ui.label(RichText::new("Colours").color(c_muted()));
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("palette").selected_text(gr.palette.name()).width(150.0).show_ui(ui, |ui| {
                                    for p in Palette::ALL {
                                        ui.selectable_value(&mut gr.palette, p, p.name());
                                    }
                                });
                                ui.checkbox(&mut gr.palette_reverse, "Reversed");
                            });
                            ui.end_row();
                            ui.label(RichText::new("Levels").color(c_muted()));
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut gr.z_levels).range(0..=200));
                                ui.label(RichText::new("0 = default (40 for maps)").size(12.0).color(c_muted()));
                            });
                            ui.end_row();
                            if is_map {
                                ui.label(RichText::new("Map style").color(c_muted()));
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut gr.map_contour, true, "Filled contour");
                                    ui.radio_value(&mut gr.map_contour, false, "Pixels");
                                    ui.add_enabled(gr.map_contour, egui::Checkbox::new(&mut gr.map_lines, "Contour lines"));
                                });
                                ui.end_row();
                            }
                        }
                    });
                    if has_z {
                        gr.z_range = if *auto_z {
                            None
                        } else {
                            match (data::parse_num(&zr.0), data::parse_num(&zr.1)) {
                                (Some(a), Some(b)) if a < b && (!gr.z_log || a > 0.0) => Some((a, b)),
                                _ => gr.z_range,
                            }
                        };
                        if !*auto_z && gr.z_log && data::parse_num(&zr.0).is_some_and(|a| a <= 0.0) {
                            ui.colored_label(c_error(), "A log colour scale needs a lower limit above 0.");
                        }
                    }
                    let range = |auto: bool, r: &(String, String)| -> Option<(f64, f64)> {
                        if auto {
                            return None;
                        }
                        let (a, b) = (data::parse_num(&r.0)?, data::parse_num(&r.1)?);
                        (a < b).then_some((a, b))
                    };
                    let conv = gr.x_conv.filter(|c| c.show != c.native && c.possible(c.show));
                    let typed = range(*auto_x, xr);
                    gr.x_range = match conv {
                        Some(c) => typed.map(|(a, b)| {
                            let (a, b) = (c.back(a), c.back(b));
                            if a <= b { (a, b) } else { (b, a) }
                        }),
                        None => typed,
                    };
                    gr.y_range = range(*auto_y, yr);
                    ui.add_space(6.0);
                    if primary(ui, "Done").clicked() {
                        keep = false;
                    }
                });
            }
        }
        if keep {
            self.dialog = Some(d);
        }
        if let Some(f) = post {
            f(self);
        }
    }
}

/// Function, peak count, formula and X window rows of the fit dialogs (inside a two-column grid).
fn setup_rows(ui: &mut egui::Ui, setup: &mut FitSetup) {
    ui.label(RichText::new("Function").color(c_muted()));
    egui::ComboBox::from_id_salt("fitfn").selected_text(setup.kind.name()).width(240.0).show_ui(ui, |ui| {
        for k in FuncKind::ALL {
            ui.selectable_value(&mut setup.kind, k, k.name());
        }
    });
    ui.end_row();
    if setup.kind.multi_peak() {
        ui.label(RichText::new("Peaks").color(c_muted()));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut setup.peaks).range(1..=fit::MAX_PEAKS));
            ui.label(RichText::new("shared baseline y0; starting values from the tallest maxima").size(12.0).color(c_muted()));
        });
        ui.end_row();
    }
    if setup.kind == FuncKind::User {
        ui.label(RichText::new("Formula").color(c_muted()));
        ui.add(egui::TextEdit::singleline(&mut setup.user_formula).desired_width(340.0).font(egui::TextStyle::Monospace));
        ui.end_row();
        ui.label(RichText::new("Parameters").color(c_muted()));
        ui.add(egui::TextEdit::singleline(&mut setup.user_params).desired_width(340.0));
        ui.end_row();
    } else {
        ui.label(RichText::new("Equation").color(c_muted()));
        ui.monospace(setup.kind.formula());
        ui.end_row();
        ui.label(RichText::new("Parameters").color(c_muted()));
        match setup.model() {
            Ok(m) => ui.label(m.names.join(", ")),
            Err(e) => ui.colored_label(c_error(), e),
        };
        ui.end_row();
    }
    ui.label(RichText::new("X range").color(c_muted()));
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut setup.xfrom).hint_text("start").desired_width(80.0));
        ui.label("to");
        ui.add(egui::TextEdit::singleline(&mut setup.xto).hint_text("end").desired_width(80.0));
        ui.label(RichText::new("empty = whole curve").size(12.0).color(c_muted()));
    });
    ui.end_row();
}

fn fit_footer(ui: &mut egui::Ui, err: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new("Levenberg–Marquardt · tolerance 1E-9 · max. 100 iterations · errors scaled by √(Reduced Chi-Sqr)")
            .size(12.0)
            .color(c_muted()),
    );
    if !err.is_empty() {
        ui.colored_label(c_error(), err);
    }
    ui.add_space(6.0);
}

/// X unit, laser line and Jacobian controls of a spectral graph (Raman/PL dialogs, graph settings).
pub(super) fn xunit_pick(ui: &mut egui::Ui, id: &str, c: &mut crate::xunit::XConv) {
    use crate::xunit::SpecUnit;
    egui::ComboBox::from_id_salt(id).selected_text(c.show.name()).width(170.0).show_ui(ui, |ui| {
        for u in SpecUnit::ALL {
            let ok = c.possible(u);
            ui.add_enabled_ui(ok, |ui| {
                ui.selectable_value(&mut c.show, u, u.name())
                    .on_disabled_hover_text("Needs the laser line: enter it to the right.");
            });
        }
    });
    let shift = matches!(c.native, SpecUnit::RamanShift | SpecUnit::RamanShiftMeV);
    let absolute = |u: SpecUnit| !matches!(u, SpecUnit::RamanShift | SpecUnit::RamanShiftMeV);
    if shift || absolute(c.show) != absolute(c.native) {
        let mut l = c.laser_nm.unwrap_or(0.0);
        let r = ui.add(egui::DragValue::new(&mut l).range(0.0..=3000.0).speed(0.1).prefix("laser ").suffix(" nm"))
            .on_hover_text("Laser line for converting a Raman shift to an absolute unit (0 = unknown).");
        if r.changed() {
            c.laser_nm = (l > 0.0).then_some(l);
        }
    }
    ui.checkbox(&mut c.jacobian, "Jacobian").on_hover_text(
        "Rescale the intensities as densities per shown unit (counts per eV ↔ per nm: × hc/λ²), \
         normalised to 1 in the middle of the X range. Off: the counts are only moved along X.",
    );
    if !c.possible(c.show) {
        c.show = c.native;
    }
}
