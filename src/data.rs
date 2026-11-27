//! Workbooks, columns, ASCII import and column formulas.

use crate::expr::{self, Env};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Designation {
    X,
    Y,
    YError,
    Label,
    Disregard,
    /// Value over an X/Y grid (Raman maps).
    Z,
}

impl Designation {
    pub fn tag(self) -> &'static str {
        match self {
            Designation::X => "X",
            Designation::Y => "Y",
            Designation::YError => "yEr",
            Designation::Label => "L",
            Designation::Disregard => "N",
            Designation::Z => "Z",
        }
    }
    pub const ALL: [Designation; 6] = [
        Designation::X,
        Designation::Y,
        Designation::Z,
        Designation::YError,
        Designation::Label,
        Designation::Disregard,
    ];
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Column {
    pub short: String,
    pub designation: Designation,
    pub long_name: String,
    pub units: String,
    pub comments: String,
    pub formula: String,
    pub cells: Vec<String>,
}

impl Column {
    pub fn new(short: &str, designation: Designation) -> Self {
        Column {
            short: short.into(),
            designation,
            long_name: String::new(),
            units: String::new(),
            comments: String::new(),
            formula: String::new(),
            cells: Vec::new(),
        }
    }
    pub fn value(&self, row: usize) -> Option<f64> {
        self.cells.get(row).and_then(|s| parse_num(s))
    }
    pub fn set(&mut self, row: usize, text: String) {
        if self.cells.len() <= row {
            self.cells.resize(row + 1, String::new());
        }
        self.cells[row] = text;
    }
    pub fn len(&self) -> usize {
        let mut n = self.cells.len();
        while n > 0 && self.cells[n - 1].trim().is_empty() {
            n -= 1;
        }
        n
    }
    pub fn numbers(&self) -> Vec<f64> {
        (0..self.len()).filter_map(|r| self.value(r)).collect()
    }
    /// "Long Name (Units)" or the short name, used for axis titles and legends.
    pub fn title(&self) -> String {
        let base = if self.long_name.is_empty() { self.short.clone() } else { self.long_name.clone() };
        if self.units.is_empty() { base } else { format!("{base} ({})", self.units) }
    }
}

pub fn parse_num(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    t.parse::<f64>().ok().or_else(|| t.replace(',', ".").parse::<f64>().ok()).filter(|v| v.is_finite())
}

pub fn col_letter(i: usize) -> String {
    let mut n = i + 1;
    let mut s = String::new();
    while n > 0 {
        let r = (n - 1) % 26;
        s.insert(0, (b'A' + r as u8) as char);
        n = (n - 1) / 26;
    }
    s
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Workbook {
    pub name: String,
    pub columns: Vec<Column>,
    pub rows: usize,
    /// `#Key=Value` header lines of the file (LabSpec: Laser, Date, …).
    #[serde(default)]
    pub meta: Vec<(String, String)>,
}

impl Workbook {
    pub fn new(name: &str) -> Self {
        Workbook {
            name: name.into(),
            columns: vec![Column::new("A", Designation::X), Column::new("B", Designation::Y)],
            rows: 32,
            meta: vec![],
        }
    }
    /// Laser line in nm from a `#Laser=532nm_Edge` header (pipeline.py laser_nm).
    pub fn laser_nm(&self) -> Option<f64> {
        let v = &self.meta.iter().find(|(k, _)| k.eq_ignore_ascii_case("laser"))?.1;
        let num: String = v.trim().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        let rest = v.trim()[num.len()..].trim_start().to_lowercase();
        (rest.starts_with("nm")).then(|| num.parse().ok()).flatten()
    }
    pub fn add_column(&mut self) -> usize {
        let short = (0..)
            .map(col_letter)
            .find(|n| !self.columns.iter().any(|c| &c.short == n))
            .unwrap();
        self.columns.push(Column::new(&short, Designation::Y));
        self.columns.len() - 1
    }
    pub fn find(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.short.eq_ignore_ascii_case(name))
    }
    /// The X column that a Y column plots against: the nearest X to its left.
    pub fn x_for(&self, ycol: usize) -> Option<usize> {
        (0..ycol).rev().find(|&i| self.columns[i].designation == Designation::X)
    }
    pub fn yerr_for(&self, ycol: usize) -> Option<usize> {
        let next = ycol + 1;
        (next < self.columns.len() && self.columns[next].designation == Designation::YError).then_some(next)
    }
    pub fn data_rows(&self) -> usize {
        self.columns.iter().map(|c| c.len()).max().unwrap_or(0)
    }
    /// Paired (x, y) points of a column; rows with a missing value are skipped.
    pub fn xy(&self, ycol: usize) -> Vec<(f64, f64)> {
        let y = &self.columns[ycol];
        let x = self.x_for(ycol).map(|i| &self.columns[i]);
        (0..y.len())
            .filter_map(|r| {
                let yv = y.value(r)?;
                let xv = match x {
                    Some(c) => c.value(r)?,
                    None => (r + 1) as f64,
                };
                Some((xv, yv))
            })
            .collect()
    }

    /// Runs a column formula for every row ("Set Column Values").
    pub fn apply_formula(&mut self, col: usize, formula: &str, from: usize, to: usize) -> Result<(), String> {
        let e = expr::parse(formula)?;
        let mut out = Vec::new();
        for r in from..=to {
            let env = RowEnv { wb: self, row: r };
            let v = expr::eval(&e, &env);
            out.push(match v {
                Ok(v) if v.is_finite() => fmt_num(v),
                Ok(_) => String::new(),
                Err(e) if r == from => return Err(e),
                Err(_) => String::new(),
            });
        }
        let c = &mut self.columns[col];
        for (k, s) in out.into_iter().enumerate() {
            c.set(from + k, s);
        }
        c.formula = formula.to_string();
        self.rows = self.rows.max(to + 1);
        Ok(())
    }
}

struct RowEnv<'a> {
    wb: &'a Workbook,
    row: usize,
}

impl Env for RowEnv<'_> {
    fn var(&self, name: &str) -> Option<f64> {
        if name == "i" {
            return Some((self.row + 1) as f64);
        }
        self.col(name)
    }
    fn col(&self, name: &str) -> Option<f64> {
        let c = self.wb.find(name)?;
        Some(self.wb.columns[c].value(self.row).unwrap_or(f64::NAN))
    }
}

pub fn fmt_num(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let a = v.abs();
    if !(1e-5..1e10).contains(&a) {
        let s = format!("{v:.6E}");
        // trim mantissa zeros: 1.500000E3 -> 1.5E3
        if let Some((m, e)) = s.split_once('E') {
            let m = m.trim_end_matches('0').trim_end_matches('.');
            return format!("{m}E{e}");
        }
        return s;
    }
    let s = format!("{v:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    // keep at most 10 significant digits like a worksheet cell
    if s.replace(['-', '.'], "").trim_start_matches('0').len() > 10 {
        let p = (9 - a.log10().floor() as i32).clamp(0, 12) as usize;
        let s = format!("{v:.p$}");
        return s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    s
}

pub const IMPORT_LONG_NAME_LINE: usize = 1;
pub const IMPORT_UNITS_LINE: usize = 2;
pub const IMPORT_COMMENT_FROM: usize = 3;
pub const IMPORT_COMMENT_TO: usize = 15;

/// ASCII/CSV import (MECHANICS.md, Data import).
/// One workbook per VAMAS block: binding energy (eV) as X when the block allows it, otherwise
/// the stored abscissa, and the first corresponding variable (counts) as Y. Source, pass
/// energy, dwell and scans go into the workbook's header values.
pub fn import_vamas(stem: &str, text: &str) -> Result<Vec<Workbook>, String> {
    let blocks = crate::engine::vamas::parse(text)?;
    if blocks.is_empty() {
        return Err("the VAMAS file holds no blocks".into());
    }
    Ok(blocks
        .iter()
        .map(|b| {
            let mut wb = Workbook::new(&format!("{stem} {}", b.name()));
            let (x, xl, xu) = match b.binding_energy() {
                Some(be) => (be, "Binding Energy".to_string(), "eV".to_string()),
                None => (b.x.clone(), b.x_label.clone(), b.x_unit.clone()),
            };
            wb.columns[0].long_name = xl;
            wb.columns[0].units = xu;
            wb.columns[0].cells = x.iter().map(|v| format!("{v:.4}")).collect();
            wb.columns[1].long_name = if b.y_label.is_empty() { "Intensity".into() } else { b.y_label.clone() };
            wb.columns[1].units = b.y_unit.clone();
            wb.columns[1].comments = [b.species.as_str(), b.transition.as_str()].join(" ").trim().to_string();
            wb.columns[1].cells = b.y.iter().map(|v| format!("{v}")).collect();
            wb.rows = wb.rows.max(x.len());
            wb.meta = vec![
                ("Technique".into(), b.technique.clone()),
                ("Block".into(), b.id.clone()),
                ("Sample".into(), b.sample.clone()),
                ("Source".into(), format!("{} {} eV", b.source_label, b.source_energy)),
                ("PassEnergy".into(), format!("{} eV", b.pass_energy)),
                ("Abscissa".into(), format!("{} ({})", b.x_label, b.x_unit)),
                ("Dwell".into(), format!("{} s", b.dwell)),
                ("Scans".into(), b.scans.to_string()),
            ];
            wb
        })
        .collect())
}

/// Extensions of the spectrum formats read by `import_spectrum_file` (Scienta .txt is found by content).
pub const SPECTRUM_EXTS: &[&str] = &["jdx", "dx", "jcamp", "spc", "wdf", "spe", "xy"];

/// Spectrum files by content and extension: JCAMP-DX, GRAMS .spc, Renishaw .wdf, Princeton .spe,
/// SPECS .xy, Scienta .txt. One workbook per spectrum; series that share X (map points, CCD
/// rows, sub-files) are Y columns of one workbook. None: not one of these formats (fall back to ASCII).
pub fn import_spectrum_file(stem: &str, ext: &str, bytes: &[u8]) -> Option<Result<Vec<Workbook>, String>> {
    use crate::engine::spectra_files as sf;
    let ext = ext.to_ascii_lowercase();
    let parsed = match ext.as_str() {
        "spc" => sf::parse_spc(bytes),
        "wdf" => sf::parse_wdf(bytes),
        "spe" => sf::parse_spe(bytes),
        e => sf::parse_text(&String::from_utf8_lossy(bytes), matches!(e, "jdx" | "dx" | "jcamp"))?,
    };
    Some(parsed.and_then(|v| {
        if v.is_empty() {
            return Err("the file holds no spectra".into());
        }
        let single = v.len() == 1;
        Ok(v.iter().enumerate().map(|(i, s)| spectrum_workbook(stem, s, single, i)).collect())
    }))
}

fn spectrum_workbook(stem: &str, s: &crate::engine::spectra_files::Spectrum, single: bool, i: usize) -> Workbook {
    let cell = |v: &f64| if v.is_finite() { fmt_num(*v) } else { String::new() };
    let name = match (single, s.name.is_empty()) {
        (true, _) => stem.to_string(),
        (false, true) => format!("{stem} {}", i + 1),
        (false, false) => format!("{stem} {}", s.name),
    };
    let mut wb = Workbook::new(&name);
    wb.columns.truncate(1);
    wb.columns[0].long_name = s.x_label.clone();
    wb.columns[0].units = s.x_unit.clone();
    wb.columns[0].cells = s.x.iter().map(cell).collect();
    for (k, (sname, y)) in s.ys.iter().enumerate() {
        let mut c = Column::new(&col_letter(k + 1), Designation::Y);
        c.long_name = if sname.is_empty() { s.y_label.clone() } else { format!("{} {sname}", s.y_label) };
        c.units = s.y_unit.clone();
        c.cells = y.iter().map(cell).collect();
        wb.columns.push(c);
    }
    if wb.columns.len() == 1 {
        wb.columns.push(Column::new("B", Designation::Y));
    }
    wb.rows = wb.rows.max(s.x.len());
    wb.meta = s.meta.clone();
    wb
}

pub fn import_ascii(name: &str, text: &str) -> Result<Workbook, String> {
    // '#' lines are instrument metadata (LabSpec: #Laser=…, #Date=…), not column labels
    let meta: Vec<(String, String)> = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix('#'))
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string())))
        .collect();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).collect();
    if lines.is_empty() {
        return Err("The file is empty".into());
    }
    let sep = detect_sep(&lines);
    let split = |l: &str| -> Vec<String> {
        match sep {
            Some(c) => l.split(c).map(|s| s.trim().trim_matches('"').to_string()).collect(),
            None => l.split_whitespace().map(|s| s.trim_matches('"').to_string()).collect(),
        }
    };
    let rows: Vec<Vec<String>> = lines.iter().map(|l| split(l)).collect();
    let is_data = |r: &Vec<String>| {
        let n = r.iter().filter(|s| !s.is_empty()).count();
        n > 0 && r.iter().filter(|s| parse_num(s).is_some()).count() * 2 > n
    };
    // header lines (1-based): long name 1, units 2, comments 3–15
    let header = rows.iter().take_while(|r| !is_data(r)).count();
    // columns from the data rows (a wide header alone must not make every row that wide)
    let widest = |rs: &[Vec<String>]| rs.iter().map(|r| r.len()).max().unwrap_or(0);
    let ncols = match widest(&rows[header..]) {
        0 => widest(&rows),
        n => n,
    }
    .max(1);
    let mut wb = Workbook::new(name);
    wb.columns.clear();
    for c in 0..ncols {
        let mut col = Column::new(&col_letter(c), if c == 0 { Designation::X } else { Designation::Y });
        let get = |r: usize| rows.get(r).and_then(|row| row.get(c)).cloned().unwrap_or_default();
        if header >= IMPORT_LONG_NAME_LINE {
            col.long_name = get(IMPORT_LONG_NAME_LINE - 1);
        }
        if header >= IMPORT_UNITS_LINE {
            col.units = get(IMPORT_UNITS_LINE - 1);
        }
        let comments: Vec<String> = (IMPORT_COMMENT_FROM..=IMPORT_COMMENT_TO.min(header))
            .map(|l| get(l - 1))
            .filter(|s| !s.is_empty())
            .collect();
        col.comments = comments.join("\n");
        for r in rows.iter().skip(header) {
            col.cells.push(r.get(c).cloned().unwrap_or_default());
        }
        wb.columns.push(col);
    }
    wb.rows = wb.data_rows().max(32);
    wb.meta = meta;
    Ok(wb)
}

fn detect_sep(lines: &[&str]) -> Option<char> {
    let sample: Vec<&&str> = lines.iter().rev().take(20).collect();
    for c in ['\t', ',', ';'] {
        let counts: Vec<usize> = sample.iter().map(|l| l.matches(c).count()).collect();
        if counts.iter().all(|&n| n > 0 && n == counts[0]) {
            // a comma might be a decimal separator if it shows up once per number
            if c == ',' && sample.iter().all(|l| l.contains(';')) {
                continue;
            }
            return Some(c);
        }
    }
    None
}

pub fn export_csv(wb: &Workbook) -> String {
    let mut s = String::new();
    let line = |f: &dyn Fn(&Column) -> String| -> String {
        wb.columns.iter().map(f).collect::<Vec<_>>().join(",") + "\n"
    };
    s += &line(&|c| if c.long_name.is_empty() { c.short.clone() } else { c.long_name.clone() });
    if wb.columns.iter().any(|c| !c.units.is_empty()) {
        s += &line(&|c| c.units.clone());
    }
    for r in 0..wb.data_rows() {
        s += &line(&|c| c.cells.get(r).cloned().unwrap_or_default());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_lines_follow_ascii_oif() {
        let text = "Time,Signal\nsec,mV\nrun 1,probe A\nfiltered,raw\n0,1\n1,2\n";
        let wb = import_ascii("t", text).unwrap();
        let b = &wb.columns[1];
        assert_eq!((b.long_name.as_str(), b.units.as_str()), ("Signal", "mV"));
        assert_eq!(b.comments, "probe A\nraw");
        assert_eq!(wb.data_rows(), 2);
    }
}
