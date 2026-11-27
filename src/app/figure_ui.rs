//! Figure for Publication: journal presets, page size in mm, type and lines in pt,
//! a scaled preview and export to PDF, SVG, TIFF and PNG (figure.rs).

use super::*;
use crate::figure::{Format, PRESETS, PanelStyle};

impl App {
    pub(super) fn open_figure(&mut self) {
        match self.active_graph() {
            Some(g) => {
                self.project.graphs[g].fig.on = true;
                self.dialog = Some(Dialog::Figure(g));
            }
            None => self.message("Figure for Publication", "Open a graph first."),
        }
    }

    pub(super) fn figure_dialog(&mut self, ui: &mut egui::Ui, g: usize) -> bool {
        if g >= self.project.graphs.len() {
            return false;
        }
        let mut keep = true;
        let mut export = None;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(390.0);
                let f = &mut self.project.graphs[g].fig;
                ui.checkbox(&mut f.on, "Figure style on this graph").on_hover_text("The graph window then shows the figure at its print proportions.");
                ui.add_space(4.0);
                egui::Grid::new("fig_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label("Journal");
                    let shown = f.preset().map_or("Custom", |p| p.name);
                    egui::ComboBox::from_id_salt("fig_preset").width(250.0).selected_text(shown).show_ui(ui, |ui| {
                        for p in PRESETS {
                            if ui.selectable_label(f.preset == p.name, p.name).clicked() {
                                p.apply(f, 0);
                            }
                        }
                        if ui.selectable_label(f.preset().is_none(), "Custom").clicked() {
                            f.preset.clear();
                        }
                    });
                    ui.end_row();

                    ui.label("Width");
                    ui.vertical(|ui| {
                        if let Some(p) = f.preset() {
                            ui.horizontal_wrapped(|ui| {
                                for (name, w) in p.widths {
                                    if ui.selectable_label((f.width_mm - w).abs() < 0.01, format!("{name} · {w} mm")).clicked() {
                                        f.width_mm = *w;
                                        f.height_mm = (w * 0.75).min(p.max_height_mm);
                                    }
                                }
                            });
                        }
                        ui.add(egui::DragValue::new(&mut f.width_mm).range(20.0..=260.0).speed(0.5).suffix(" mm"));
                    });
                    ui.end_row();

                    ui.label("Height");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut f.height_mm).range(15.0..=260.0).speed(0.5).suffix(" mm"));
                        for (name, r) in [("4:3", 0.75), ("3:2", 2.0 / 3.0), ("1:1", 1.0), ("16:9", 9.0 / 16.0)] {
                            if ui.small_button(name).on_hover_text("Height from the width").clicked() {
                                f.height_mm = (f.width_mm * r * 100.0).round() / 100.0;
                            }
                        }
                    });
                    ui.end_row();

                    ui.label("Text");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut f.font_pt).range(4.0..=16.0).speed(0.1).fixed_decimals(1).suffix(" pt"));
                        if let Some(p) = f.preset().filter(|p| f.font_pt < p.min_pt) {
                            ui.label(RichText::new(format!("below the {} pt minimum", p.min_pt)).color(Color32::from_rgb(0xC0, 0x40, 0x30)));
                        }
                    });
                    ui.end_row();

                    ui.label("Lines");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("data").color(c_muted()));
                        ui.add(egui::DragValue::new(&mut f.line_pt).range(0.25..=4.0).speed(0.05).fixed_decimals(2).suffix(" pt"));
                        ui.label(RichText::new("axes").color(c_muted()));
                        ui.add(egui::DragValue::new(&mut f.axis_pt).range(0.25..=3.0).speed(0.05).fixed_decimals(2).suffix(" pt"));
                    });
                    ui.end_row();

                    ui.label("Frame");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut f.box_frame, true, "Box");
                        ui.radio_value(&mut f.box_frame, false, "Open (L)");
                        ui.separator();
                        ui.radio_value(&mut f.ticks_in, true, "Ticks in");
                        ui.radio_value(&mut f.ticks_in, false, "out");
                        ui.separator();
                        ui.checkbox(&mut f.grid, "Grid");
                    });
                    ui.end_row();

                    ui.label("Panel letter");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut f.panel).desired_width(44.0));
                        for st in [PanelStyle::Lower, PanelStyle::Upper, PanelStyle::Paren] {
                            if ui.small_button(st.label(0)).clicked() {
                                f.panel_style = st;
                                f.panel = st.label(0);
                            }
                        }
                        if ui.small_button("none").clicked() {
                            f.panel.clear();
                        }
                    });
                    ui.end_row();

                    ui.label("Raster");
                    ui.horizontal(|ui| {
                        for d in [300, 600, 1200] {
                            ui.radio_value(&mut f.dpi, d, format!("{d} dpi"));
                        }
                    });
                    ui.end_row();
                });
                ui.add_space(6.0);
                if let Some(p) = f.preset() {
                    ui.label(RichText::new(p.note).color(c_muted()));
                }
                ui.label(RichText::new("Sizes follow the author guides as of 2026; check the journal's current guide before submitting.").color(c_muted()).small());
                ui.add_space(8.0);
                let (px, py) = f.pixels();
                ui.label(format!("{:.1} × {:.1} mm · raster {px} × {py} px at {} dpi", f.width_mm, f.height_mm, f.dpi));
                ui.horizontal(|ui| {
                    for (fmt, tip) in [
                        (Format::Pdf, "Vector PDF, Helvetica text"),
                        (Format::Svg, "Vector SVG with its size in mm"),
                        (Format::Tiff, "LZW TIFF at the chosen dpi"),
                        (Format::Png, "PNG at the chosen dpi"),
                    ] {
                        if ui.button(format!("Export {}…", fmt.ext().to_uppercase())).on_hover_text(tip).clicked() {
                            export = Some(fmt);
                        }
                    }
                });
                ui.add_space(4.0);
                if primary(ui, "Close").clicked() {
                    keep = false;
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                let gr = &self.project.graphs[g];
                let aspect = graph::page_aspect(gr);
                let w = 360.0f32.min(300.0 * aspect);
                let (rect, _) = ui.allocate_exact_size(vec2(w, w / aspect), Sense::hover());
                let (shown, series) = graph::shown(gr, &self.project.books);
                let (prims, _) = graph::render(shown.as_ref().unwrap_or(gr), &series, rect);
                let painter = ui.painter_at(rect.expand(1.0));
                paint(&painter, &prims);
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, c_muted()), StrokeKind::Outside);
                ui.label(RichText::new("Preview, scaled").color(c_muted()).small());
            });
        });
        if let Some(fmt) = export {
            self.export_figure(g, fmt);
        }
        keep
    }

    pub(super) fn export_figure(&mut self, g: usize, fmt: Format) {
        let mut gr = self.project.graphs[g].clone();
        gr.fig.on = true;
        let ext = fmt.ext();
        let dlg = rfd::FileDialog::new().add_filter(ext.to_uppercase(), &[ext]).set_file_name(format!("{}.{ext}", gr.name));
        let Some(mut p) = dlg.save_file() else { return };
        if p.extension().is_none() {
            p.set_extension(ext);
        }
        let (shown, series) = graph::shown(&gr, &self.project.books);
        let (prims, _) = graph::render(shown.as_ref().unwrap_or(&gr), &series, gr.fig.page_pt());
        match crate::figure::export(&prims, &gr.fig, fmt, &p) {
            Ok(()) => {
                let (px, py) = gr.fig.pixels();
                let raster = if matches!(fmt, Format::Tiff | Format::Png) { format!(", {px} × {py} px at {} dpi", gr.fig.dpi) } else { String::new() };
                self.status = format!("Exported {} ({:.1} × {:.1} mm{raster})", p.display(), gr.fig.width_mm, gr.fig.height_mm);
            }
            Err(e) => self.message("Export Figure", e),
        }
    }
}
