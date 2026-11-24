//! Samples and experiments: each sample collects the documents measured on it (by technique and
//! condition) and its key numbers, so results of different techniques can be compared across
//! samples, so the work is organised around experiments rather than plots.

use serde::{Deserialize, Serialize};

/// Characterisation techniques a document can belong to.
pub const TECHNIQUES: [&str; 6] = ["Raman", "PL", "AFM / optical", "XPS", "Electrical", "Other"];

/// Suggested measurement conditions (any text is allowed).
pub const CONDITIONS: [&str; 5] = ["Room temperature", "Temperature series", "Power series", "2D mapping", "Single measurement"];

/// Suggested key numbers: (name, unit, technique). Names only; values always come from the
/// person's own results or typing, never from here.
pub const KEY_PARAMS: [(&str, &str, &str); 12] = [
    ("Raman E′ / E2g position", "cm⁻¹", "Raman"),
    ("Raman A1g position", "cm⁻¹", "Raman"),
    ("Raman A1g − E′ separation", "cm⁻¹", "Raman"),
    ("Raman LA(M)/Si", "", "Raman"),
    ("PL A exciton energy", "eV", "PL"),
    ("PL trion energy", "eV", "PL"),
    ("PL trion / A ratio", "", "PL"),
    ("Layer number", "", "Other"),
    ("AFM thickness", "nm", "AFM / optical"),
    ("AFM roughness Rq", "nm", "AFM / optical"),
    ("XPS composition (e.g. S/Mo)", "", "XPS"),
    ("Electrical mobility", "cm²/(V·s)", "Electrical"),
];

/// A document (workbook, graph, results table or image, by name) measured on a sample.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct Link {
    pub technique: String,
    pub condition: String,
    pub doc: String,
}

/// One key number of a sample.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct Value {
    pub param: String,
    pub value: f64,
    pub unit: String,
    pub technique: String,
    /// Where it came from: a results table and cell, or "typed".
    pub source: String,
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct Sample {
    pub name: String,
    pub material: String,
    pub notes: String,
    pub links: Vec<Link>,
    pub values: Vec<Value>,
}

impl Sample {
    /// Mean of all values of a parameter (one sample may hold several, e.g. two flakes).
    pub fn mean_of(&self, param: &str) -> Option<(f64, usize)> {
        let v: Vec<f64> = self.values.iter().filter(|v| v.param == param && v.value.is_finite()).map(|v| v.value).collect();
        (!v.is_empty()).then(|| (v.iter().sum::<f64>() / v.len() as f64, v.len()))
    }
}

/// Every parameter name used by any sample, in first-seen order, with its unit.
pub fn all_params(samples: &[Sample]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for s in samples {
        for v in &s.values {
            if !out.iter().any(|(p, _)| *p == v.param) {
                out.push((v.param.clone(), v.unit.clone()));
            }
        }
    }
    out
}

/// A number that can be taken from a results table.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub param: String,
    pub value: f64,
    pub unit: String,
    /// Which cell(s): "row · column" or "mean of n rows · column".
    pub cell: String,
}

/// Unit written in brackets at the end of a heading ("A1g (cm⁻¹)" → "cm⁻¹").
pub fn unit_of(head: &str) -> (String, String) {
    let h = head.trim();
    if h.ends_with(')') {
        if let Some(i) = h.rfind('(') {
            let unit = h[i + 1..h.len() - 1].trim().to_string();
            let name = h[..i].trim().to_string();
            if !name.is_empty() && unit.chars().count() <= 14 {
                return (name, unit);
            }
        }
    }
    (h.to_string(), String::new())
}

fn num(s: &str) -> Option<f64> {
    let t = s.trim().replace('−', "-");
    let t = t.split_whitespace().next()?;
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The numbers of a results table (first row = headings, first column = row names): the mean of
/// every numeric column over its rows first, then every single numeric cell.
pub fn candidates(table: &[Vec<String>]) -> Vec<Candidate> {
    let Some(head) = table.first() else { return vec![] };
    let rows = &table[1..];
    let mut out = vec![];
    // a two-column "Quantity | Value" table: each row is one number
    let pairs = head.len() == 2;
    if !pairs {
        for (c, h) in head.iter().enumerate().skip(1) {
            let v: Vec<f64> = rows.iter().filter_map(|r| r.get(c).and_then(|s| num(s))).collect();
            if v.len() >= 2 {
                let (name, unit) = unit_of(h);
                out.push(Candidate {
                    param: name.clone(),
                    value: v.iter().sum::<f64>() / v.len() as f64,
                    unit,
                    cell: format!("mean of {} rows · {name}", v.len()),
                });
            }
        }
    }
    for r in rows {
        let Some(label) = r.first() else { continue };
        for (c, cell) in r.iter().enumerate().skip(1) {
            let Some(value) = num(cell) else { continue };
            let h = head.get(c).map(|s| s.as_str()).unwrap_or("");
            let (param, unit) = if pairs {
                unit_of(label)
            } else {
                let (hn, hu) = unit_of(h);
                (format!("{hn} · {}", label.trim()), hu)
            };
            out.push(Candidate { param, value, unit, cell: format!("{} · {}", label.trim(), h.trim()) });
        }
    }
    out
}

/// Pearson correlation of paired values (None below three pairs or without spread).
pub fn pearson(p: &[(f64, f64)]) -> Option<f64> {
    if p.len() < 3 {
        return None;
    }
    let n = p.len() as f64;
    let (mx, my) = (p.iter().map(|q| q.0).sum::<f64>() / n, p.iter().map(|q| q.1).sum::<f64>() / n);
    let sxy: f64 = p.iter().map(|q| (q.0 - mx) * (q.1 - my)).sum();
    let sxx: f64 = p.iter().map(|q| (q.0 - mx).powi(2)).sum();
    let syy: f64 = p.iter().map(|q| (q.1 - my).powi(2)).sum();
    (sxx > 0.0 && syy > 0.0).then(|| sxy / (sxx * syy).sqrt())
}

/// Pairs (sample name, x, y) of two parameters over the samples that have both.
pub fn pairs(samples: &[Sample], px: &str, py: &str) -> Vec<(String, f64, f64)> {
    samples
        .iter()
        .filter_map(|s| Some((s.name.clone(), s.mean_of(px)?.0, s.mean_of(py)?.0)))
        .collect()
}

/// Technique a document most likely belongs to, from its name (RamanFit3, PLFit1, AFM2 …).
pub fn guess_technique(doc: &str) -> &'static str {
    let d = doc.to_lowercase();
    if d.starts_with("raman") || d.starts_with("lamaps") || d.contains("raman") || d.starts_with("strain") {
        "Raman"
    } else if d.starts_with("pl") {
        "PL"
    } else if d.starts_with("afm") || d.starts_with("optical") || d.starts_with("image") || d.starts_with("overlay") {
        "AFM / optical"
    } else if d.starts_with("xps") {
        "XPS"
    } else {
        "Other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn candidates_wide_and_pairs() {
        let t = vec![s(&["Spectrum", "E′ (cm⁻¹)", "A1g (cm⁻¹)"]), s(&["a", "385.0", "404.0"]), s(&["b", "386.0", "406.0"])];
        let c = candidates(&t);
        assert_eq!(c[0].param, "E′");
        assert_eq!(c[0].unit, "cm⁻¹");
        assert!((c[0].value - 385.5).abs() < 1e-12);
        assert!((c[1].value - 405.0).abs() < 1e-12);
        assert!(c.iter().any(|k| k.param == "A1g · b" && k.value == 406.0));
        let q = vec![s(&["Quantity", "Value"]), s(&["Thickness (nm)", "0.72"]), s(&["Image", "AFM1"])];
        let c = candidates(&q);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].param.as_str(), c[0].unit.as_str(), c[0].value), ("Thickness", "nm", 0.72));
    }

    #[test]
    fn compare_and_correlate() {
        let mk = |n: &str, a: f64, b: Option<f64>| Sample {
            name: n.into(),
            values: [Some(("x", a)), b.map(|b| ("y", b))]
                .into_iter()
                .flatten()
                .map(|(p, v)| Value { param: p.into(), value: v, ..Default::default() })
                .collect(),
            ..Default::default()
        };
        let mut sm = vec![mk("s1", 1.0, Some(2.0)), mk("s2", 2.0, Some(4.1)), mk("s3", 3.0, Some(5.9)), mk("s4", 9.0, None)];
        sm[0].values.push(Value { param: "x".into(), value: 1.0, ..Default::default() });
        assert_eq!(sm[0].mean_of("x"), Some((1.0, 2)));
        let p = pairs(&sm, "x", "y");
        assert_eq!(p.len(), 3);
        let r = pearson(&p.iter().map(|q| (q.1, q.2)).collect::<Vec<_>>()).unwrap();
        assert!(r > 0.9 && r <= 1.0);
        assert_eq!(all_params(&sm).len(), 2);
        assert_eq!(pearson(&[(1.0, 1.0), (2.0, 2.0)]), None);
    }
}
