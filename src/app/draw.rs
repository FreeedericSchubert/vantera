//! Small drawing and formatting helpers.

use super::*;

pub(super) fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(c_accent()).corner_radius(8))
}

pub(super) fn designation_name(d: Designation) -> &'static str {
    match d {
        Designation::X => "X",
        Designation::Y => "Y",
        Designation::YError => "Y Error",
        Designation::Label => "Label",
        Designation::Disregard => "Disregard",
        Designation::Z => "Z",
    }
}

pub(super) fn report_ui(ui: &mut egui::Ui, r: &Report) {
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(4.0);
        ui.label(RichText::new(&r.title).size(17.0).strong());
        ui.label(RichText::new(&r.name).color(c_muted()).size(12.0));
        ui.add_space(10.0);
        egui::Grid::new(("report", &r.name)).striped(true).spacing([24.0, 8.0]).show(ui, |ui| {
            for (i, row) in r.table.iter().enumerate() {
                for cell in row {
                    if i == 0 {
                        ui.label(RichText::new(cell).color(c_muted()).strong().size(12.5));
                    } else if cell.chars().count() > 80 {
                        // long notes (settings JSON) stay readable on hover and in the CSV export
                        let short: String = cell.chars().take(77).collect();
                        ui.label(format!("{short}…")).on_hover_text(cell);
                    } else {
                        ui.label(cell);
                    }
                }
                ui.end_row();
            }
        });
    });
}

pub(super) fn cell_text(wb: &Workbook, c: Cell) -> String {
    match c {
        Cell::Meta(m, k) => {
            let col = &wb.columns[k];
            match m {
                0 => col.long_name.clone(),
                1 => col.units.clone(),
                2 => col.comments.clone(),
                _ => col.formula.clone(),
            }
        }
        Cell::Data(r, k) => wb.columns[k].cells.get(r).cloned().unwrap_or_default(),
    }
}

pub(super) fn set_cell(wb: &mut Workbook, c: Cell, text: String) {
    match c {
        Cell::Meta(m, k) => {
            if m == 3 {
                // typing into F(x)= runs the formula over all rows
                let to = wb.data_rows().max(wb.rows).max(1) - 1;
                if text.trim().is_empty() {
                    wb.columns[k].formula.clear();
                } else {
                    let _ = wb.apply_formula(k, &text, 0, to);
                }
                return;
            }
            let col = &mut wb.columns[k];
            match m {
                0 => col.long_name = text,
                1 => col.units = text,
                _ => col.comments = text,
            }
        }
        Cell::Data(r, k) => wb.columns[k].set(r, text),
    }
}

pub(super) fn clip_text(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { s.chars().take(n - 1).collect::<String>() + "…" }
}

/// Up to 6 significant digits.
pub(super) fn sig(v: f64) -> String {
    if !v.is_finite() {
        return "--".into();
    }
    if v == 0.0 {
        return "0".into();
    }
    let a = v.abs();
    if !(1e-4..1e7).contains(&a) {
        let s = format!("{v:.5E}");
        if let Some((m, e)) = s.split_once('E') {
            let m = m.trim_end_matches('0').trim_end_matches('.');
            return format!("{m}E{e}");
        }
        return s;
    }
    let dec = (5 - a.log10().floor() as i32).max(0) as usize;
    let s = format!("{v:.dec$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

pub(super) fn fit_aspect(r: Rect, aspect: f32) -> Rect {
    let (w, h) = (r.width(), r.height());
    let size = if w / h > aspect { vec2(h * aspect, h) } else { vec2(w, w / aspect) };
    Rect::from_center_size(r.center(), size)
}

pub(super) fn paint(p: &egui::Painter, prims: &[Prim]) {
    for pr in prims {
        match pr {
            Prim::Line { pts, color, width } => {
                p.line(pts.clone(), Stroke::new(*width, *color));
            }
            Prim::Rect { rect, fill, stroke } => {
                if let Some(f) = fill {
                    p.rect_filled(*rect, 0.0, *f);
                }
                if let Some((c, w)) = stroke {
                    p.rect_stroke(*rect, 0.0, Stroke::new(*w, *c), StrokeKind::Middle);
                }
            }
            Prim::Circle { c, r, fill, .. } => {
                p.circle_filled(*c, *r, *fill);
            }
            Prim::Poly { pts, fill, .. } => {
                p.add(egui::Shape::convex_polygon(pts.clone(), *fill, Stroke::NONE));
            }
            Prim::Area { top, bottom, fill } => {
                // one triangle strip for the whole band
                let mut mesh = egui::epaint::Mesh::default();
                for (t, b) in top.iter().zip(bottom) {
                    mesh.colored_vertex(*t, *fill);
                    mesh.colored_vertex(*b, *fill);
                }
                for i in 0..top.len().saturating_sub(1) as u32 {
                    let k = 2 * i;
                    mesh.add_triangle(k, k + 1, k + 2);
                    mesh.add_triangle(k + 1, k + 3, k + 2);
                }
                p.add(egui::Shape::mesh(mesh));
            }
            Prim::Label { pos, text, size, color } => {
                // bold by drawing twice, a hair apart
                for dx in [0.0, (size * 0.04).max(0.5)] {
                    p.text(*pos + vec2(dx, 0.0), Align2::LEFT_TOP, text, FontId::proportional(*size), *color);
                }
            }
            Prim::Text { pos, text, size, color, align, vertical } => {
                let font = FontId::proportional(*size);
                if *vertical {
                    let galley = p.layout_no_wrap(text.clone(), font, *color);
                    let s = galley.size();
                    let at = pos2(pos.x - s.y / 2.0, pos.y + s.x / 2.0);
                    p.add(egui::epaint::TextShape::new(at, galley, *color).with_angle(-std::f32::consts::FRAC_PI_2));
                } else {
                    let ax = |f: f32| {
                        if f < 0.25 {
                            egui::Align::Min
                        } else if f > 0.75 {
                            egui::Align::Max
                        } else {
                            egui::Align::Center
                        }
                    };
                    p.text(*pos, Align2([ax(align.0), ax(align.1)]), text, font, *color);
                }
            }
        }
    }
}

pub(super) fn save_png(img: &ColorImage, crop: Option<(Rect, f32)>, path: &std::path::Path) -> Result<(), String> {
    let [w, h] = img.size;
    let (x0, y0, cw, ch) = match crop {
        Some((r, ppp)) => {
            let x0 = ((r.left() * ppp).round().max(0.0) as usize).min(w);
            let y0 = ((r.top() * ppp).round().max(0.0) as usize).min(h);
            let x1 = ((r.right() * ppp).round() as usize).min(w);
            let y1 = ((r.bottom() * ppp).round() as usize).min(h);
            (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
        }
        None => (0, 0, w, h),
    };
    if cw == 0 || ch == 0 {
        return Err("Nothing to save".into());
    }
    let mut buf = Vec::with_capacity(cw * ch * 4);
    for y in y0..y0 + ch {
        for x in x0..x0 + cw {
            let c = img.pixels[y * w + x];
            buf.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
        }
    }
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(dir);
        }
    }
    image::save_buffer(path, &buf, cw as u32, ch as u32, image::ColorType::Rgba8).map_err(|e| e.to_string())
}
