//! Publication figures: page size in mm, font and line sizes in pt, journal presets,
//! and vector (PDF, SVG) and raster (TIFF, PNG at a chosen dpi) export.
//!
//! A graph with `fig.on` is rendered on a page whose width is `width_mm`; every size
//! scales with `px_per_pt`, so the screen shows the figure as it will print. Export
//! renders the page in points (1 unit = 1 pt).

use crate::graph::Prim;
use ab_glyph::{Font, FontRef, OutlineCurve};
use eframe::egui::{Color32, Pos2, Rect, pos2};
use serde::{Deserialize, Serialize};

pub const PT_PER_MM: f32 = 72.0 / 25.4;

/// Liberation Sans has the metrics of Arial/Helvetica (SIL OFL 1.1, assets/fonts).
static REGULAR: &[u8] = include_bytes!("../assets/fonts/LiberationSans-Regular.ttf");
static BOLD: &[u8] = include_bytes!("../assets/fonts/LiberationSans-Bold.ttf");

fn font(bold: bool) -> FontRef<'static> {
    FontRef::try_from_slice(if bold { BOLD } else { REGULAR }).expect("bundled font")
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, Default)]
pub enum PanelStyle {
    /// a, b, c (Nature)
    #[default]
    Lower,
    /// A, B, C (Science)
    Upper,
    /// (a), (b), (c) (most physics and chemistry journals)
    Paren,
}

impl PanelStyle {
    pub fn label(self, i: usize) -> String {
        let c = (b'a' + (i % 26) as u8) as char;
        match self {
            PanelStyle::Lower => c.to_string(),
            PanelStyle::Upper => c.to_ascii_uppercase().to_string(),
            PanelStyle::Paren => format!("({c})"),
        }
    }
}

/// Figure settings of one graph.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FigStyle {
    pub on: bool,
    pub preset: String,
    pub width_mm: f32,
    pub height_mm: f32,
    /// Tick labels, axis titles and legend.
    pub font_pt: f32,
    /// Data lines (a style width of 1.5 maps to this).
    pub line_pt: f32,
    /// Axes and ticks.
    pub axis_pt: f32,
    pub ticks_in: bool,
    /// Closed box with ticks on all four sides; otherwise an open L frame.
    pub box_frame: bool,
    pub grid: bool,
    /// Panel letter drawn bold at the top left ("" = none).
    pub panel: String,
    pub panel_style: PanelStyle,
    pub dpi: u32,
}

impl Default for FigStyle {
    fn default() -> Self {
        let mut f = FigStyle {
            on: false,
            preset: String::new(),
            width_mm: 89.0,
            height_mm: 66.75,
            font_pt: 7.0,
            line_pt: 1.0,
            axis_pt: 0.6,
            ticks_in: false,
            box_frame: false,
            grid: false,
            panel: String::new(),
            panel_style: PanelStyle::Lower,
            dpi: 600,
        };
        PRESETS[0].apply(&mut f, 0);
        f
    }
}

impl FigStyle {
    pub fn width_pt(&self) -> f32 {
        self.width_mm.max(10.0) * PT_PER_MM
    }
    pub fn height_pt(&self) -> f32 {
        self.height_mm.max(10.0) * PT_PER_MM
    }
    /// The page in points.
    pub fn page_pt(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, eframe::egui::vec2(self.width_pt(), self.height_pt()))
    }
    pub fn preset(&self) -> Option<&'static Preset> {
        PRESETS.iter().find(|p| p.name == self.preset)
    }
    /// Raster size at the chosen dpi.
    pub fn pixels(&self) -> (u32, u32) {
        let px = |mm: f32| (mm.max(10.0) / 25.4 * self.dpi as f32).round() as u32;
        (px(self.width_mm), px(self.height_mm))
    }
}

/// Column widths and type sizes of a journal or publisher. Widths are from the author
/// guides as of 2026 (some via secondary sources); the dialog asks to check the current guide.
pub struct Preset {
    pub name: &'static str,
    pub widths: &'static [(&'static str, f32)],
    pub font_pt: f32,
    /// Smallest text the guide allows.
    pub min_pt: f32,
    pub max_height_mm: f32,
    pub panel: PanelStyle,
    pub ticks_in: bool,
    pub box_frame: bool,
    pub note: &'static str,
}

impl Preset {
    /// Apply with the `w`-th width and a 4:3 page.
    pub fn apply(&self, f: &mut FigStyle, w: usize) {
        f.preset = self.name.into();
        f.width_mm = self.widths[w.min(self.widths.len() - 1)].1;
        f.height_mm = (f.width_mm * 0.75).min(self.max_height_mm);
        f.font_pt = self.font_pt;
        f.line_pt = 1.0;
        f.axis_pt = 0.6;
        f.ticks_in = self.ticks_in;
        f.box_frame = self.box_frame;
        f.grid = false;
        f.panel_style = self.panel;
        if !f.panel.is_empty() {
            f.panel = self.panel.label(0);
        }
    }
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Nature Portfolio",
        widths: &[("Single column", 89.0), ("1.5 column", 120.0), ("1.5 column, wide", 136.0), ("Double column", 183.0)],
        font_pt: 7.0,
        min_pt: 5.0,
        max_height_mm: 170.0,
        panel: PanelStyle::Lower,
        ticks_in: false,
        box_frame: false,
        note: "Text 5–7 pt Arial/Helvetica, panel letters bold lower case (8 pt). Height up to 170 mm with legend.",
    },
    Preset {
        name: "Science (AAAS)",
        widths: &[("1 column", 57.0), ("2 columns", 121.0), ("3 columns", 184.0)],
        font_pt: 7.0,
        min_pt: 6.0,
        max_height_mm: 220.0,
        panel: PanelStyle::Upper,
        ticks_in: false,
        box_frame: false,
        note: "Panel letters bold upper case. Widths from secondary sources: check the current AAAS guide.",
    },
    Preset {
        name: "ACS",
        widths: &[("Single column (3.25 in)", 82.55), ("Double column (7 in)", 177.8)],
        font_pt: 7.0,
        min_pt: 4.5,
        max_height_mm: 235.0,
        panel: PanelStyle::Paren,
        ticks_in: true,
        box_frame: true,
        note: "Helvetica/Arial, no text below 4.5 pt at print size.",
    },
    Preset {
        name: "RSC",
        widths: &[("Single column", 83.0), ("Double column", 171.0)],
        font_pt: 7.0,
        min_pt: 6.0,
        max_height_mm: 233.0,
        panel: PanelStyle::Paren,
        ticks_in: true,
        box_frame: true,
        note: "Widths from secondary sources: check the current RSC guide.",
    },
    Preset {
        name: "Elsevier",
        widths: &[("Single column", 90.0), ("1.5 column", 140.0), ("Double column", 190.0)],
        font_pt: 8.0,
        min_pt: 7.0,
        max_height_mm: 240.0,
        panel: PanelStyle::Paren,
        ticks_in: true,
        box_frame: true,
        note: "Elsevier artwork sizing: 90 / 140 / 190 mm.",
    },
    Preset {
        name: "Wiley (Adv. Mater., Small …)",
        widths: &[("Single column", 85.0), ("Double column", 175.0)],
        font_pt: 7.0,
        min_pt: 6.0,
        max_height_mm: 230.0,
        panel: PanelStyle::Lower,
        ticks_in: true,
        box_frame: true,
        note: "Approximate: Wiley journals differ, check the journal's author guide.",
    },
    Preset {
        name: "APS (Phys. Rev.)",
        widths: &[("Single column (3.4 in)", 86.0), ("Double column (7 in)", 178.0)],
        font_pt: 8.0,
        min_pt: 6.0,
        max_height_mm: 240.0,
        panel: PanelStyle::Paren,
        ticks_in: true,
        box_frame: true,
        note: "Revtex column widths.",
    },
    Preset {
        name: "AIP (APL, JAP, JCP)",
        widths: &[("Single column", 85.0), ("Double column", 170.0)],
        font_pt: 8.0,
        min_pt: 6.0,
        max_height_mm: 240.0,
        panel: PanelStyle::Paren,
        ticks_in: true,
        box_frame: true,
        note: "Check the current AIP Publishing guide.",
    },
    Preset {
        name: "IOP (2D Mater., Nanotechnology)",
        widths: &[("Single column", 85.0), ("Double column", 150.0)],
        font_pt: 8.0,
        min_pt: 7.0,
        max_height_mm: 220.0,
        panel: PanelStyle::Paren,
        ticks_in: true,
        box_frame: true,
        note: "IOP Publishing: 8.5 cm single, 15 cm double column; text 8–12 pt.",
    },
    Preset {
        name: "Thesis / report (A4)",
        widths: &[("Text width", 150.0), ("Half width", 72.0)],
        font_pt: 10.0,
        min_pt: 8.0,
        max_height_mm: 230.0,
        panel: PanelStyle::Paren,
        ticks_in: true,
        box_frame: true,
        note: "A4 with 30 mm margins.",
    },
];

// ---------------------------------------------------------------- text

/// Super- and subscript characters are drawn as smaller base glyphs, raised or lowered
/// (the font has no ⁻, and the result matches what journals typeset).
fn shape(text: &str) -> Vec<(char, f32, f32)> {
    const SUP: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿ";
    const SUB: &str = "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎";
    const BASE: &str = "0123456789+−=()n";
    text.chars()
        .map(|c| {
            if let Some(i) = SUP.chars().position(|x| x == c) {
                (BASE.chars().nth(i).unwrap_or(c), 0.7, 0.38)
            } else if let Some(i) = SUB.chars().position(|x| x == c) {
                (BASE.chars().nth(i).unwrap_or(c), 0.7, -0.15)
            } else {
                (c, 1.0, 0.0)
            }
        })
        .collect()
}

/// Width of a line of text at `size` (em size, same unit as the result), with kerning.
pub fn text_width(s: &str, size: f32, bold: bool) -> f32 {
    let f = font(bold);
    let k = size / f.units_per_em().unwrap_or(2048.0);
    let mut w = 0.0;
    let mut prev = None;
    for (ch, sc, _) in shape(s) {
        let id = f.glyph_id(ch);
        if let (Some(p), true) = (prev, sc == 1.0) {
            w += f.kern_unscaled(p, id);
        }
        w += f.h_advance_unscaled(id) * sc;
        prev = (sc == 1.0).then_some(id);
    }
    w * k
}

/// Ascent and descent (negative) at `size`.
fn vmetrics(size: f32, bold: bool) -> (f32, f32) {
    let f = font(bold);
    let k = size / f.units_per_em().unwrap_or(2048.0);
    (f.ascent_unscaled() * k, f.descent_unscaled() * k)
}

/// Where a text item starts: baseline origin and direction (vertical = reads upwards).
/// `align` as in `Prim::Text`: 0 left/top, 0.5 centre, 1 right/bottom; vertical text
/// is centred along its length like the SVG writer does.
struct Placed {
    origin: Pos2,
    vertical: bool,
}

fn place(pos: Pos2, text: &str, size: f32, align: (f32, f32), vertical: bool, bold: bool) -> Placed {
    let w = text_width(text, size, bold);
    let (asc, desc) = vmetrics(size, bold);
    let h = asc - desc;
    let ax = if vertical { 0.5 } else { align.0 };
    // offsets in the text's own frame: u along the text, v down
    let u = -ax * w;
    let v = -align.1 * h + asc;
    let origin = if vertical { pos2(pos.x + v, pos.y - u) } else { pos2(pos.x + u, pos.y + v) };
    Placed { origin, vertical }
}

/// Glyph outlines of a text item as closed polygons-with-curves, in page units.
/// Each contour: a start point and segments (line or cubic, quadratics raised).
enum Seg {
    Move(Pos2),
    Line(Pos2),
    Cubic(Pos2, Pos2, Pos2),
    Close,
}

fn outlines(text: &str, size: f32, pl: &Placed, bold: bool) -> Vec<Seg> {
    let f = font(bold);
    let k = size / f.units_per_em().unwrap_or(2048.0);
    let mut out = vec![];
    let mut pen = 0.0;
    let mut prev = None;
    for (ch, sc, rise) in shape(text) {
        let id = f.glyph_id(ch);
        if let (Some(p), true) = (prev, sc == 1.0) {
            pen += f.kern_unscaled(p, id) * k;
        }
        let kk = k * sc;
        let map = |x: f32, y: f32| -> Pos2 {
            // glyph space: y up; page: y down
            let (u, v) = (pen + x * kk, -(y * kk + rise * size));
            if pl.vertical { pos2(pl.origin.x + v, pl.origin.y - u) } else { pos2(pl.origin.x + u, pl.origin.y + v) }
        };
        if let Some(o) = f.outline(id) {
            let mut last: Option<ab_glyph::Point> = None;
            for c in &o.curves {
                let (start, end) = match c {
                    OutlineCurve::Line(a, b) | OutlineCurve::Quad(a, _, b) | OutlineCurve::Cubic(a, _, _, b) => (*a, *b),
                };
                if last.is_none_or(|l| (l.x - start.x).abs() > 1e-3 || (l.y - start.y).abs() > 1e-3) {
                    if last.is_some() {
                        out.push(Seg::Close);
                    }
                    out.push(Seg::Move(map(start.x, start.y)));
                }
                match c {
                    OutlineCurve::Line(_, b) => out.push(Seg::Line(map(b.x, b.y))),
                    OutlineCurve::Quad(a, q, b) => {
                        // quadratic → cubic
                        let c1 = (a.x + 2.0 / 3.0 * (q.x - a.x), a.y + 2.0 / 3.0 * (q.y - a.y));
                        let c2 = (b.x + 2.0 / 3.0 * (q.x - b.x), b.y + 2.0 / 3.0 * (q.y - b.y));
                        out.push(Seg::Cubic(map(c1.0, c1.1), map(c2.0, c2.1), map(b.x, b.y)));
                    }
                    OutlineCurve::Cubic(_, c1, c2, b) => out.push(Seg::Cubic(map(c1.x, c1.y), map(c2.x, c2.y), map(b.x, b.y))),
                }
                last = Some(end);
            }
            if last.is_some() {
                out.push(Seg::Close);
            }
        }
        pen += f.h_advance_unscaled(id) * kk;
        prev = (sc == 1.0).then_some(id);
    }
    out
}

/// Plain colour and opacity (egui colours are premultiplied).
fn rgba(c: Color32) -> ([f32; 3], f32) {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    ([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0], a as f32 / 255.0)
}

// ---------------------------------------------------------------- PDF

/// WinAnsi bytes of a string, None when a character is outside it (then the text is
/// drawn as outlines so superscripts, Greek letters etc. still come out right).
fn win_ansi(s: &str) -> Option<Vec<u8>> {
    s.chars()
        .map(|c| match c as u32 {
            0x20..=0x7E | 0xA0..=0xFF => Some(c as u8),
            // minus as en dash: same width as the digits in Helvetica
            0x2013 | 0x2212 => Some(0x96),
            0x2014 => Some(0x97),
            0x2022 => Some(0x95),
            0x2026 => Some(0x85),
            0x2018 => Some(0x91),
            0x2019 => Some(0x92),
            0x201C => Some(0x93),
            0x201D => Some(0x94),
            _ => None,
        })
        .collect()
}

/// Single-page vector PDF of a page given in points. Text is Helvetica (editable);
/// characters outside WinAnsi are drawn as outlines of the bundled Arial-metric font.
pub fn to_pdf(prims: &[Prim], page: Rect) -> Vec<u8> {
    use std::fmt::Write;
    let (w, h) = (page.width(), page.height());
    let o = page.min;
    let mut cs = String::new();
    let mut alphas: Vec<u8> = vec![];
    // page units are y-down points: flip once
    let _ = writeln!(cs, "1 0 0 -1 0 {h:.3} cm 1 j 1 J");
    let xy = |p: Pos2| (p.x - o.x, p.y - o.y);
    let mut gs = |cs: &mut String, a: f32, alphas: &mut Vec<u8>| {
        let a8 = (a * 255.0).round() as u8;
        let i = match alphas.iter().position(|&x| x == a8) {
            Some(i) => i,
            None => {
                alphas.push(a8);
                alphas.len() - 1
            }
        };
        let _ = writeln!(cs, "/A{i} gs");
    };
    let path_segs = |cs: &mut String, segs: &[Seg]| {
        for s in segs {
            let _ = match s {
                Seg::Move(p) => writeln!(cs, "{:.3} {:.3} m", p.x - o.x, p.y - o.y),
                Seg::Line(p) => writeln!(cs, "{:.3} {:.3} l", p.x - o.x, p.y - o.y),
                Seg::Cubic(a, b, c) => {
                    writeln!(cs, "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c", a.x - o.x, a.y - o.y, b.x - o.x, b.y - o.y, c.x - o.x, c.y - o.y)
                }
                Seg::Close => writeln!(cs, "h"),
            };
        }
    };
    let poly = |cs: &mut String, pts: &mut dyn Iterator<Item = &Pos2>| {
        for (i, p) in pts.enumerate() {
            let (x, y) = xy(*p);
            let _ = writeln!(cs, "{x:.3} {y:.3} {}", if i == 0 { "m" } else { "l" });
        }
    };
    for pr in prims {
        match pr {
            Prim::Line { pts, color, width } => {
                if pts.len() < 2 {
                    continue;
                }
                let (c, a) = rgba(*color);
                gs(&mut cs, a, &mut alphas);
                let _ = writeln!(cs, "{:.4} {:.4} {:.4} RG {width:.3} w", c[0], c[1], c[2]);
                poly(&mut cs, &mut pts.iter());
                cs += "S\n";
            }
            Prim::Rect { rect, fill, stroke } => {
                let (x, y) = xy(rect.min);
                if let Some(f) = fill {
                    let (c, a) = rgba(*f);
                    gs(&mut cs, a, &mut alphas);
                    let _ = writeln!(cs, "{:.4} {:.4} {:.4} rg {x:.3} {y:.3} {:.3} {:.3} re f", c[0], c[1], c[2], rect.width(), rect.height());
                }
                if let Some((sc, sw)) = stroke {
                    let (c, a) = rgba(*sc);
                    gs(&mut cs, a, &mut alphas);
                    let _ = writeln!(cs, "{:.4} {:.4} {:.4} RG {sw:.3} w {x:.3} {y:.3} {:.3} {:.3} re S", c[0], c[1], c[2], rect.width(), rect.height());
                }
            }
            Prim::Circle { c, r, fill } => {
                let (col, a) = rgba(*fill);
                gs(&mut cs, a, &mut alphas);
                let (x, y) = xy(*c);
                let k = 0.5523 * r;
                let _ = writeln!(cs, "{:.4} {:.4} {:.4} rg", col[0], col[1], col[2]);
                let _ = writeln!(
                    cs,
                    "{:.3} {y:.3} m {:.3} {:.3} {:.3} {:.3} {x:.3} {:.3} c {:.3} {:.3} {:.3} {:.3} {:.3} {y:.3} c {:.3} {:.3} {:.3} {:.3} {x:.3} {:.3} c {:.3} {:.3} {:.3} {:.3} {:.3} {y:.3} c f",
                    x + r, x + r, y + k, x + k, y + r, y + r,
                    x - k, y + r, x - r, y + k, x - r,
                    x - r, y - k, x - k, y - r, y - r,
                    x + k, y - r, x + r, y - k, x + r,
                );
            }
            Prim::Poly { pts, fill } => {
                let (c, a) = rgba(*fill);
                gs(&mut cs, a, &mut alphas);
                let _ = writeln!(cs, "{:.4} {:.4} {:.4} rg", c[0], c[1], c[2]);
                poly(&mut cs, &mut pts.iter());
                cs += "h f\n";
            }
            Prim::Area { top, bottom, fill } => {
                let (c, a) = rgba(*fill);
                gs(&mut cs, a, &mut alphas);
                let _ = writeln!(cs, "{:.4} {:.4} {:.4} rg", c[0], c[1], c[2]);
                poly(&mut cs, &mut top.iter().chain(bottom.iter().rev()));
                cs += "h f\n";
            }
            Prim::Text { pos, text, size, color, align, vertical } => {
                pdf_text(&mut cs, &mut gs, &mut alphas, &path_segs, o, *pos, text, *size, *color, *align, *vertical, false);
            }
            Prim::Label { pos, text, size, color } => {
                pdf_text(&mut cs, &mut gs, &mut alphas, &path_segs, o, *pos, text, *size, *color, (0.0, 0.0), false, true);
            }
        }
    }

    // objects
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
    ];
    let gstates: String = alphas.iter().enumerate().map(|(i, a)| format!("/A{i} << /ca {0:.3} /CA {0:.3} >> ", *a as f32 / 255.0)).collect();
    objs.push(format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.3} {h:.3}] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> /ExtGState << {gstates}>> >> >>"
    ));
    objs.push(format!("<< /Length {} >>\nstream\n{cs}endstream", cs.chars().count()));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into());
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into());
    objs.push("<< /Producer (Vantera) /Creator (Vantera figure export) >>".into());
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offs = vec![];
    for (i, ob) in objs.iter().enumerate() {
        offs.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(latin1(ob));
        out.extend(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
    for o in offs {
        out.extend(format!("{o:010} 00000 n \n").bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R /Info {} 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1, objs.len()).bytes());
    out
}

/// The content stream holds WinAnsi text as chars 0..=255; write them as single bytes.
fn latin1(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}

#[allow(clippy::too_many_arguments)]
fn pdf_text(
    cs: &mut String,
    gs: &mut dyn FnMut(&mut String, f32, &mut Vec<u8>),
    alphas: &mut Vec<u8>,
    path_segs: &dyn Fn(&mut String, &[Seg]),
    o: Pos2,
    pos: Pos2,
    text: &str,
    size: f32,
    color: Color32,
    align: (f32, f32),
    vertical: bool,
    bold: bool,
) {
    use std::fmt::Write;
    if text.trim().is_empty() {
        return;
    }
    let (c, a) = rgba(color);
    gs(cs, a, alphas);
    let _ = writeln!(cs, "{:.4} {:.4} {:.4} rg", c[0], c[1], c[2]);
    let pl = place(pos, text, size, align, vertical, bold);
    // runs of equal size and rise; Helvetica when every run is WinAnsi, else outlines
    let mut runs: Vec<(f32, f32, String)> = vec![];
    for (ch, sc, rise) in shape(text) {
        match runs.last_mut() {
            Some(r) if r.0 == sc && r.1 == rise => r.2.push(ch),
            _ => runs.push((sc, rise, ch.to_string())),
        }
    }
    let encoded: Option<Vec<(f32, f32, Vec<u8>)>> = runs.iter().map(|(sc, rise, t)| win_ansi(t).map(|b| (*sc, *rise, b))).collect();
    match encoded {
        Some(runs) => {
            let (x, y) = (pl.origin.x - o.x, pl.origin.y - o.y);
            // y-down user space: flip the glyphs back; vertical reads upwards
            let m = if vertical { "0 -1 -1 0" } else { "1 0 0 -1" };
            let fnt = if bold { "F2" } else { "F1" };
            let _ = write!(cs, "BT {m} {x:.3} {y:.3} Tm");
            for (sc, rise, bytes) in runs {
                let mut s = String::new();
                for b in bytes {
                    if matches!(b, b'(' | b')' | b'\\') {
                        s.push('\\');
                    }
                    s.push(b as char);
                }
                let _ = write!(cs, " /{fnt} {:.3} Tf {:.3} Ts ({s}) Tj", size * sc, rise * size);
            }
            cs.push_str(" ET\n");
        }
        None => {
            path_segs(cs, &outlines(text, size, &pl, bold));
            cs.push_str("f\n");
        }
    }
}

// ---------------------------------------------------------------- SVG

/// SVG with its physical size in mm (the page is in points).
pub fn to_svg(prims: &[Prim], page: Rect, width_mm: f32, height_mm: f32) -> String {
    let s = crate::graph::to_svg(prims, page);
    let head = format!("width=\"{:.0}\" height=\"{:.0}\"", page.width(), page.height());
    s.replacen(&head, &format!("width=\"{width_mm:.2}mm\" height=\"{height_mm:.2}mm\""), 1)
}

// ---------------------------------------------------------------- raster

/// Renders the page (in points) at `dpi` into an RGBA image on white.
pub fn rasterize(prims: &[Prim], page: Rect, dpi: u32) -> Result<tiny_skia::Pixmap, String> {
    use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};
    let k = dpi as f32 / 72.0;
    let (w, h) = ((page.width() * k).round() as u32, (page.height() * k).round() as u32);
    if w as u64 * h as u64 > 400_000_000 {
        return Err(format!("{w} × {h} pixels is too large; lower the dpi."));
    }
    let mut pm = Pixmap::new(w.max(1), h.max(1)).ok_or("couldn't allocate the image")?;
    pm.fill(tiny_skia::Color::WHITE);
    let tr = Transform::from_row(k, 0.0, 0.0, k, -page.min.x * k, -page.min.y * k);
    let paint = |c: Color32| {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        let mut p = Paint::default();
        p.set_color_rgba8(r, g, b, a);
        p.anti_alias = true;
        p
    };
    let polyline = |pts: &mut dyn Iterator<Item = &Pos2>, close: bool| {
        let mut pb = PathBuilder::new();
        for (i, p) in pts.enumerate() {
            if i == 0 { pb.move_to(p.x, p.y) } else { pb.line_to(p.x, p.y) }
        }
        if close {
            pb.close();
        }
        pb.finish()
    };
    let stroke = |width: f32| Stroke { width, line_cap: LineCap::Butt, line_join: LineJoin::Round, ..Stroke::default() };
    for pr in prims {
        match pr {
            Prim::Line { pts, color, width } => {
                if let Some(p) = polyline(&mut pts.iter(), false) {
                    pm.stroke_path(&p, &paint(*color), &stroke(*width), tr, None);
                }
            }
            Prim::Rect { rect, fill, stroke: st } => {
                let Some(r) = tiny_skia::Rect::from_ltrb(rect.left(), rect.top(), rect.right(), rect.bottom()) else { continue };
                let p = PathBuilder::from_rect(r);
                if let Some(f) = fill {
                    pm.fill_path(&p, &paint(*f), FillRule::Winding, tr, None);
                }
                if let Some((c, sw)) = st {
                    pm.stroke_path(&p, &paint(*c), &stroke(*sw), tr, None);
                }
            }
            Prim::Circle { c, r, fill } => {
                if let Some(p) = PathBuilder::from_circle(c.x, c.y, *r) {
                    pm.fill_path(&p, &paint(*fill), FillRule::Winding, tr, None);
                }
            }
            Prim::Poly { pts, fill } => {
                if let Some(p) = polyline(&mut pts.iter(), true) {
                    pm.fill_path(&p, &paint(*fill), FillRule::Winding, tr, None);
                }
            }
            Prim::Area { top, bottom, fill } => {
                if let Some(p) = polyline(&mut top.iter().chain(bottom.iter().rev()), true) {
                    pm.fill_path(&p, &paint(*fill), FillRule::Winding, tr, None);
                }
            }
            Prim::Text { pos, text, size, color, align, vertical } => {
                let pl = place(*pos, text, *size, *align, *vertical, false);
                fill_segs(&mut pm, &outlines(text, *size, &pl, false), &paint(*color), tr);
            }
            Prim::Label { pos, text, size, color } => {
                let pl = place(*pos, text, *size, (0.0, 0.0), false, true);
                fill_segs(&mut pm, &outlines(text, *size, &pl, true), &paint(*color), tr);
            }
        }
    }
    Ok(pm)
}

fn fill_segs(pm: &mut tiny_skia::Pixmap, segs: &[Seg], paint: &tiny_skia::Paint, tr: tiny_skia::Transform) {
    let mut pb = tiny_skia::PathBuilder::new();
    for s in segs {
        match s {
            Seg::Move(p) => pb.move_to(p.x, p.y),
            Seg::Line(p) => pb.line_to(p.x, p.y),
            Seg::Cubic(a, b, c) => pb.cubic_to(a.x, a.y, b.x, b.y, c.x, c.y),
            Seg::Close => pb.close(),
        }
    }
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, paint, tiny_skia::FillRule::Winding, tr, None);
    }
}

/// RGB bytes of a pixmap drawn on white (alpha is always 255 there).
fn rgb_bytes(pm: &tiny_skia::Pixmap) -> Vec<u8> {
    pm.pixels().iter().flat_map(|p| [p.red(), p.green(), p.blue()]).collect()
}

/// PNG with the dpi stored (pHYs).
pub fn write_png(pm: &tiny_skia::Pixmap, dpi: u32, path: &std::path::Path) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), pm.width(), pm.height());
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let ppm = (dpi as f64 / 0.0254).round() as u32;
    enc.set_pixel_dims(Some(png::PixelDimensions { xppu: ppm, yppu: ppm, unit: png::Unit::Meter }));
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&rgb_bytes(pm)).map_err(|e| e.to_string())
}

/// LZW-compressed RGB TIFF with the dpi stored.
pub fn write_tiff(pm: &tiny_skia::Pixmap, dpi: u32, path: &std::path::Path) -> Result<(), String> {
    use tiff::encoder::{Compression, Rational, TiffEncoder, colortype::RGB8};
    use tiff::tags::ResolutionUnit;
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = TiffEncoder::new(std::io::BufWriter::new(file)).map_err(|e| e.to_string())?.with_compression(Compression::Lzw);
    let mut img = enc.new_image::<RGB8>(pm.width(), pm.height()).map_err(|e| e.to_string())?;
    img.resolution(ResolutionUnit::Inch, Rational { n: dpi, d: 1 });
    img.write_data(&rgb_bytes(pm)).map_err(|e| e.to_string())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Pdf,
    Svg,
    Tiff,
    Png,
}

impl Format {
    pub fn ext(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Svg => "svg",
            Format::Tiff => "tif",
            Format::Png => "png",
        }
    }
}

/// Writes a rendered figure page (points) in the chosen format.
pub fn export(prims: &[Prim], fig: &FigStyle, fmt: Format, path: &std::path::Path) -> Result<(), String> {
    let page = fig.page_pt();
    match fmt {
        Format::Pdf => std::fs::write(path, to_pdf(prims, page)).map_err(|e| e.to_string()),
        Format::Svg => std::fs::write(path, to_svg(prims, page, fig.width_mm, fig.height_mm)).map_err(|e| e.to_string()),
        Format::Tiff => write_tiff(&rasterize(prims, page, fig.dpi)?, fig.dpi, path),
        Format::Png => write_png(&rasterize(prims, page, fig.dpi)?, fig.dpi, path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Graph, PlotKind, Series};

    fn demo() -> (Graph, Vec<Series>) {
        let mut g = Graph::new("Fig");
        g.x_title = "Raman shift (cm⁻¹)".into();
        g.y_title = "Intensity (a.u.)".into();
        g.fig.on = true;
        g.fig.panel = "a".into();
        let pts: Vec<(f64, f64)> = (0..200).map(|i| (300.0 + i as f64, (-(i as f64 - 100.0).powi(2) / 50.0).exp())).collect();
        let s = Series { label: "MoS₂".into(), pts, yerr: vec![], kind: PlotKind::Line, color: 0, style: None, panel: 0, xyz: vec![] };
        (g, vec![s])
    }

    #[test]
    fn presets_are_sane() {
        for p in PRESETS {
            assert!(!p.widths.is_empty());
            for (_, w) in p.widths {
                assert!((40.0..=200.0).contains(w), "{} {w}", p.name);
            }
            assert!(p.font_pt >= p.min_pt);
            let mut f = FigStyle::default();
            p.apply(&mut f, 99);
            assert_eq!(f.width_mm, p.widths[p.widths.len() - 1].1);
            assert!(f.height_mm <= p.max_height_mm);
        }
        let mut f = FigStyle::default();
        PRESETS[0].apply(&mut f, 0);
        assert_eq!(f.width_mm, 89.0);
        assert!((f.width_pt() - 252.28).abs() < 0.01);
    }

    #[test]
    fn text_is_exact_size() {
        // Arial metrics: "0" is 0.556 em wide
        let w = text_width("0000", 10.0, false);
        assert!((w - 22.24).abs() < 0.05, "{w}");
        assert!(text_width("bbb", 10.0, true) > text_width("bbb", 10.0, false));
        // superscripts and Greek have glyphs
        for c in ['−', '¹', 'µ', 'λ', '°', 'Å', '2'] {
            assert_ne!(font(false).glyph_id(c).0, 0, "{c}");
        }
        // cm⁻¹ is wider than cm and narrower than cm-1 at full size
        let (a, b, c) = (text_width("cm", 10.0, false), text_width("cm⁻¹", 10.0, false), text_width("cm−1", 10.0, false));
        assert!(a < b && b < c, "{a} {b} {c}");
    }

    #[test]
    fn fonts_in_figure_mode_are_points() {
        let (g, s) = demo();
        let page = g.fig.page_pt();
        let (prims, _) = crate::graph::render(&g, &s, page);
        let sizes: Vec<f32> = prims.iter().filter_map(|p| if let Prim::Text { size, .. } = p { Some(*size) } else { None }).collect();
        assert!(!sizes.is_empty());
        assert!(sizes.iter().all(|s| (*s - 7.0).abs() < 0.01), "{sizes:?}");
        assert!(prims.iter().any(|p| matches!(p, Prim::Label { text, .. } if text == "a")));
        // on screen at twice the size everything doubles
        let big = Rect::from_min_size(Pos2::ZERO, page.size() * 2.0);
        let (prims2, _) = crate::graph::render(&g, &s, big);
        let s2 = prims2.iter().find_map(|p| if let Prim::Text { size, .. } = p { Some(*size) } else { None }).unwrap();
        assert!((s2 - 14.0).abs() < 0.01);
    }

    #[test]
    fn pdf_svg_and_raster_export() {
        let (g, s) = demo();
        let page = g.fig.page_pt();
        let (prims, _) = crate::graph::render(&g, &s, page);
        if let Ok(d) = std::env::var("VANTERA_FIG_DIR") {
            // a boxed, ticks-in variant (ACS) for a look
            let mut g2 = g.clone();
            PRESETS[2].apply(&mut g2.fig, 0);
            g2.fig.panel = "(b)".into();
            let (p2, _) = crate::graph::render(&g2, &s, g2.fig.page_pt());
            write_png(&rasterize(&p2, g2.fig.page_pt(), 300).unwrap(), 300, &std::path::Path::new(&d).join("acs.png")).unwrap();
        }
        let pdf = to_pdf(&prims, page);
        let txt = String::from_utf8_lossy(&pdf);
        assert!(txt.starts_with("%PDF-1.4"));
        assert!(txt.contains("/MediaBox [0 0 252.283"));
        assert!(txt.contains("(Intensity \\(a.u.\\)) Tj"));
        // cm⁻¹: superscript run, raised and smaller
        let has = |n: &[u8]| pdf.windows(n.len()).any(|w| w == n);
        assert!(has(b"(\x961) Tj") && has(b"2.660 Ts"), "superscript run");
        assert!(txt.trim_end().ends_with("%%EOF"));
        // xref offsets point at the objects
        let xref_at: usize = txt.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        assert!(pdf[xref_at..].starts_with(b"xref"));
        let tail = String::from_utf8_lossy(&pdf[xref_at..]);
        let first = tail.lines().nth(3).unwrap();
        let off: usize = first[..10].parse().unwrap();
        assert!(pdf[off..].starts_with(b"1 0 obj"));

        let svg = to_svg(&prims, page, g.fig.width_mm, g.fig.height_mm);
        assert!(svg.contains("width=\"89.00mm\""));

        let mut f = g.fig.clone();
        f.dpi = 300;
        let pm = rasterize(&prims, page, f.dpi).unwrap();
        assert_eq!((pm.width(), pm.height()), f.pixels());
        // ink was drawn: some dark pixels, mostly white
        let dark = pm.pixels().iter().filter(|p| p.red() < 100).count();
        assert!(dark > 500 && dark < pm.pixels().len() / 4, "{dark}");
        // VANTERA_FIG_DIR keeps the files for a look
        let keep = std::env::var("VANTERA_FIG_DIR").ok();
        let dir = keep.clone().map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join(format!("vantera-fig-{}", std::process::id())));
        std::fs::create_dir_all(&dir).unwrap();
        for fmt in [Format::Pdf, Format::Svg, Format::Tiff, Format::Png] {
            let p = dir.join(format!("fig.{}", fmt.ext()));
            export(&prims, &f, fmt, &p).unwrap();
            assert!(std::fs::metadata(&p).unwrap().len() > 100);
        }
        let img = image::open(dir.join("fig.tif")).unwrap();
        assert_eq!((img.width(), img.height()), f.pixels());
        if keep.is_none() {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
