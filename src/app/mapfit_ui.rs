//! Fitting a spectral map. The Advanced fitting dialog takes a map file as its source;
//! every point is fitted on the background thread and the results become parameter maps,
//! derived maps, a quality mask, region-of-interest statistics and histograms.

use super::*;
use crate::data::Column;
use crate::engine::mapping::{self, DerivedKind, Mask, Rect as Roi};
use crate::engine::pipeline::RunOutput;
use crate::spectro as sp;

/// A loaded map: point positions and one spectrum per point on a shared axis.
pub(super) struct MapSrc {
    pub stem: String,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub axis: Vec<f64>,
    pub spectra: Vec<Vec<f64>>,
}

impl MapSrc {
    pub fn load(p: &std::path::Path) -> Result<MapSrc, String> {
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "map".into());
        let m = read_text(p).and_then(|t| sp::load_map(&t)).map_err(|e| format!("{stem}: {e}"))?;
        Ok(MapSrc { stem, x: m.x, y: m.y, axis: m.shift, spectra: m.spectra })
    }

    /// One (name, x, y) per point for the pipeline.
    pub fn raw(&self) -> Vec<(String, Vec<f64>, Vec<f64>)> {
        self.spectra
            .iter()
            .enumerate()
            .map(|(i, s)| (format!("({}, {})", data::fmt_num(self.x[i]), data::fmt_num(self.y[i])), self.axis.clone(), s.clone()))
            .collect()
    }
}

/// What the map run makes besides the fits.
#[derive(Clone)]
pub(super) struct MapOpts {
    /// Maps of centre, FWHM, height, area.
    pub maps: [bool; 4],
    pub min_r2: Option<f64>,
    pub converged_only: bool,
    pub derived: Option<(DerivedKind, usize, usize)>,
    pub roi: Option<Roi>,
    /// 0 = Freedman–Diaconis.
    pub bins: usize,
}

impl Default for MapOpts {
    fn default() -> Self {
        MapOpts { maps: [true, true, false, true], min_r2: Some(0.9), converged_only: true, derived: None, roi: None, bins: 0 }
    }
}

/// Section 5 of the dialog when the source is a map.
pub(super) fn map_opts_ui(ui: &mut egui::Ui, o: &mut MapOpts, src: &MapSrc, peak_labels: &[String]) {
    ui.label(RichText::new("5 · Map outputs").strong());
    ui.horizontal(|ui| {
        ui.label("Maps of");
        for (k, t) in mapping::PEAK_PARAMS.iter().enumerate() {
            ui.checkbox(&mut o.maps[k], *t);
        }
        ui.label(RichText::new("(per peak; R² map always)").color(c_muted()));
    });
    ui.horizontal(|ui| {
        let mut on = o.min_r2.is_some();
        if ui.checkbox(&mut on, "Mask points with R² below").changed() {
            o.min_r2 = on.then_some(0.9);
        }
        if let Some(m) = &mut o.min_r2 {
            ui.add(egui::DragValue::new(m).range(0.0..=1.0).speed(0.005));
        }
        ui.checkbox(&mut o.converged_only, "and fits that did not converge");
    });
    ui.horizontal(|ui| {
        let mut on = o.derived.is_some();
        if ui.checkbox(&mut on, "Derived map").changed() {
            o.derived = on.then_some((DerivedKind::AreaRatio, 0, 1.min(peak_labels.len().saturating_sub(1))));
        }
        if let Some((k, a, b)) = &mut o.derived {
            egui::ComboBox::from_id_salt("mapfit-derived").selected_text(k.name()).show_ui(ui, |ui| {
                for d in DerivedKind::ALL {
                    ui.selectable_value(k, d, d.name());
                }
            });
            let pick = |ui: &mut egui::Ui, id: &str, v: &mut usize| {
                let text = peak_labels.get(*v).cloned().unwrap_or_else(|| format!("peak {}", *v + 1));
                egui::ComboBox::from_id_salt(id).width(70.0).selected_text(text).show_ui(ui, |ui| {
                    for (i, l) in peak_labels.iter().enumerate() {
                        ui.selectable_value(v, i, l);
                    }
                });
            };
            pick(ui, "mapfit-da", a);
            ui.label(if *k == DerivedKind::CentreDifference { "−" } else { "/" });
            pick(ui, "mapfit-db", b);
        }
    });
    ui.horizontal(|ui| {
        let mut on = o.roi.is_some();
        if ui.checkbox(&mut on, "Region of interest  X").changed() {
            let lo = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            o.roi = on.then(|| Roi { x0: lo(&src.x), x1: hi(&src.x), y0: lo(&src.y), y1: hi(&src.y) });
        }
        if let Some(r) = &mut o.roi {
            ui.add(egui::DragValue::new(&mut r.x0).speed(0.1));
            ui.label("to");
            ui.add(egui::DragValue::new(&mut r.x1).speed(0.1));
            ui.label("Y");
            ui.add(egui::DragValue::new(&mut r.y0).speed(0.1));
            ui.label("to");
            ui.add(egui::DragValue::new(&mut r.y1).speed(0.1));
        }
    });
    ui.horizontal(|ui| {
        ui.label("Histogram bins");
        ui.add(egui::DragValue::new(&mut o.bins).range(0..=200));
        ui.label(RichText::new("(0 = Freedman–Diaconis)").color(c_muted()));
    });
}

fn col(short: &str, d: Designation, long: &str, cells: Vec<String>) -> Column {
    let mut c = Column::new(short, d);
    c.long_name = long.into();
    c.cells = cells;
    c
}

fn num(v: f64) -> String {
    if v.is_finite() { data::fmt_num(v) } else { String::new() }
}

impl App {
    /// Results of a map run: a parameter workbook, maps, histograms and a report.
    pub(super) fn mapfit_results(&mut self, src: &MapSrc, o: &MapOpts, out: RunOutput) {
        let n = src.x.len();
        let mut q = mapping::quantities(&out, n);
        let n_peaks = q.iter().filter(|x| x.name.starts_with("Centre ")).count();
        let mut warnings = out.warnings.clone();
        if let Some((k, a, b)) = o.derived {
            match mapping::derived(&q, k, a, b) {
                Ok(d) => q.push(d),
                Err(e) => warnings.push(format!("Derived map skipped: {e}")),
            }
        }
        let mask = Mask { min_r2: o.min_r2, converged_only: o.converged_only, range: None }.apply(&q);
        let kept = mask.iter().filter(|k| **k).count();
        // quality columns are shown for every fitted point; the rest only where the mask keeps it
        let quality = |name: &str| matches!(name, "R²" | "Reduced χ²" | "Converged");

        // 1. workbook: X, Y, one Z column per quantity, the mask
        let mut wb = Workbook::new(&self.unique_book(&format!("{} fit map", src.stem)));
        let s = |v: &[f64]| v.iter().map(|x| num(*x)).collect::<Vec<_>>();
        wb.columns = vec![col("A", Designation::X, "X", s(&src.x)), col("B", Designation::Y, "Y", s(&src.y))];
        wb.columns[0].units = "µm".into();
        wb.columns[1].units = "µm".into();
        let mut letter = vec![];
        for qq in &q {
            let l = data::col_letter(wb.columns.len());
            let cells = qq.values.iter().zip(&mask).map(|(v, k)| if *k || quality(&qq.name) { num(*v) } else { String::new() }).collect();
            wb.columns.push(col(&l, Designation::Z, &qq.name, cells));
            letter.push(l);
        }
        let l = data::col_letter(wb.columns.len());
        wb.columns.push(col(&l, Designation::Z, "Kept by mask (1/0)", mask.iter().map(|k| if *k { "1".into() } else { "0".into() }).collect()));
        wb.rows = n.max(32);
        let book = wb.name.clone();
        self.project.books.push(wb);

        // 2. maps
        let wanted = |i: usize, name: &str| -> bool {
            if i < n_peaks * 4 {
                o.maps[i % 4]
            } else {
                name == "R²" || !quality(name)
            }
        };
        let mut graphs = vec![];
        for (i, qq) in q.iter().enumerate() {
            if !wanted(i, &qq.name) {
                continue;
            }
            let mut g = Graph::new(&format!("{} {}", src.stem, qq.name));
            g.x_title = "X (µm)".into();
            g.y_title = "Y (µm)".into();
            g.z_title = qq.name.clone();
            g.legend = false;
            g.map_contour = false;
            g.plots.push(DataPlot { book: book.clone(), ycol: letter[i].clone(), kind: PlotKind::Map, color: 0, label: None, style: None, panel: 0 });
            if !quality(&qq.name) {
                g.note = vec![format!("{kept} of {n} points kept by the mask")];
            }
            graphs.push(g);
        }

        // 3. histograms of the mapped peak parameters and the derived map (kept points)
        let mut hb = Workbook::new(&self.unique_book(&format!("{} histograms", src.stem)));
        hb.columns.clear();
        let mut hg = Graph::new(&format!("{} histograms", src.stem));
        hg.gallery_cols = 2;
        hg.legend = false;
        hg.x_title = "Value".into();
        hg.y_title = "Points".into();
        let mut panel = 0;
        for (i, qq) in q.iter().enumerate() {
            if quality(&qq.name) || !wanted(i, &qq.name) {
                continue;
            }
            let h = mapping::histogram(&qq.values, &mask, (o.bins > 0).then_some(o.bins));
            if h.is_empty() {
                continue;
            }
            let lx = data::col_letter(hb.columns.len());
            hb.columns.push(col(&lx, Designation::X, &format!("{} bin centre", qq.name), h.iter().map(|b| num(b.0)).collect()));
            let ly = data::col_letter(hb.columns.len());
            hb.columns.push(col(&ly, Designation::Y, &format!("{} count", qq.name), h.iter().map(|b| b.1.to_string()).collect()));
            hg.plots.push(DataPlot { book: hb.name.clone(), ycol: ly, kind: PlotKind::Column, color: 0x3B6EF5, label: Some(qq.name.clone()), style: None, panel });
            if hg.panel_notes.len() <= panel {
                hg.panel_notes.resize(panel + 1, vec![]);
            }
            hg.panel_notes[panel] = vec![qq.name.clone()];
            panel += 1;
        }
        if !hb.columns.is_empty() {
            hb.rows = hb.columns.iter().map(|c| c.cells.len()).max().unwrap_or(0).max(32);
            self.project.books.push(hb);
            graphs.push(hg);
        }
        self.push_graphs(graphs);

        // 4. report
        let failed: Vec<String> = out.fits.iter().enumerate().filter_map(|(i, f)| f.as_ref().err().map(|e| format!("{}: {e}", out.prepared.get(i).map_or("?", |p| p.name.as_str())))).collect();
        let not_conv = out.fits.iter().filter(|f| f.as_ref().is_ok_and(|f| !f.converged)).count();
        let roi_keep: Option<Vec<bool>> = o.roi.map(|r| (0..n).map(|i| mask[i] && r.contains(src.x[i], src.y[i])).collect());
        let mut t: Vec<Vec<String>> = vec![vec!["Quantity".into(), "Points".into(), "Mean".into(), "SD".into(), "Median".into(), "Min".into(), "Max".into(), "Area".into()]];
        let line = |a: &str, b: String| vec![a.to_string(), b, String::new(), String::new(), String::new(), String::new(), String::new(), String::new()];
        t.push(line("Engine", out.engine_version.into()));
        t.push(line("Map", format!("{} · {n} points · {} axis values", src.stem, src.axis.len())));
        t.push(line("Fits", format!("{} fitted, {} failed, {not_conv} not converged", n - failed.len(), failed.len())));
        t.push(line(
            "Mask",
            format!(
                "{kept} of {n} kept ({}{})",
                o.min_r2.map_or("no R² limit".into(), |m| format!("R² ≥ {m}")),
                if o.converged_only { ", converged only" } else { "" }
            ),
        ));
        if let Some(r) = o.roi {
            t.push(line("Region of interest", format!("X {} … {}, Y {} … {} µm", num(r.x0), num(r.x1), num(r.y0), num(r.y1))));
        }
        for w in &warnings {
            t.push(line("Warning", w.clone()));
        }
        for f in failed.iter().take(5) {
            t.push(line("Failed fit", f.clone()));
        }
        let all = vec![true; n];
        for qq in &q {
            let k = if quality(&qq.name) { &all } else { &mask };
            let mut rows = vec![("kept points", mapping::summary(&qq.values, k))];
            if let Some(rk) = &roi_keep {
                rows.push(("region of interest", mapping::summary(&qq.values, rk)));
            }
            for (area, st) in rows {
                t.push(vec![qq.name.clone(), st.n.to_string(), num(st.mean), num(st.sd), num(st.median), num(st.min), num(st.max), area.into()]);
            }
        }
        t.push(line("Note", "Per-point fit curves are not stored for maps; refit single points with the spectra list to inspect them".into()));
        t.push(line("Settings (JSON)", out.settings_json.replace('\n', " ")));
        self.report("MapFit", format!("Map fit · {}", src.stem), t);
        self.status = format!("Map fit of {} done: {kept} of {n} points kept", src.stem);
    }
}
