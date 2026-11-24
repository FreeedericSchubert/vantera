//! VAMAS surface-chemical-analysis files (.vms, ISO 14976), as written by CasaXPS, PHI
//! MultiPak, Kratos and Thermo exports. Each block is one spectrum (survey or region).
//!
//! The field order follows the ISO 14976 / VAMAS 1988 layout (Dench, Hazell & Seah, Surf.
//! Interface Anal. 13 (1988) 63); no code was taken from other readers. Only REGULAR scans are
//! read (start + step on the abscissa); IRREGULAR and MAPPING scans give an error. Files with a
//! parameter inclusion/exclusion list (blocks that leave out fields) are not read either.

/// One VAMAS block.
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub id: String,
    pub sample: String,
    pub technique: String,
    /// Characteristic energy of the source in eV (photon energy hν for XPS).
    pub source_energy: f64,
    pub source_label: String,
    pub pass_energy: f64,
    pub work_function: f64,
    pub species: String,
    pub transition: String,
    pub x_label: String,
    pub x_unit: String,
    /// Abscissa as stored in the file (kinetic energy for most XPS exports).
    pub x: Vec<f64>,
    pub y_label: String,
    pub y_unit: String,
    /// First corresponding variable (the counts).
    pub y: Vec<f64>,
    pub dwell: f64,
    pub scans: usize,
}

impl Block {
    /// Binding energy in eV: the stored abscissa if it already is one, otherwise hν − KE for
    /// XPS/UPS kinetic-energy blocks (CasaXPS convention: the work function is not subtracted,
    /// as instruments put it into the energy calibration). None for other abscissae.
    pub fn binding_energy(&self) -> Option<Vec<f64>> {
        let l = self.x_label.to_lowercase();
        if l.starts_with("binding") {
            Some(self.x.clone())
        } else if l.starts_with("kinetic") && matches!(self.technique.as_str(), "XPS" | "UPS") && self.source_energy > 0.0 {
            Some(self.x.iter().map(|k| self.source_energy - k).collect())
        } else {
            None
        }
    }
    /// Short display name: "W 4f", "Su1s", … (CasaXPS block ids end in a running number).
    pub fn name(&self) -> String {
        let id = self.id.trim();
        match id.rsplit_once(' ') {
            Some((a, b)) if !a.trim().is_empty() && b.bytes().all(|c| c.is_ascii_digit()) => a.trim().to_string(),
            _ => id.to_string(),
        }
    }
}

struct Lines<'a> {
    l: Vec<&'a str>,
    i: usize,
}

impl<'a> Lines<'a> {
    fn next(&mut self, what: &str) -> Result<&'a str, String> {
        let s = self.l.get(self.i).ok_or_else(|| format!("the file ends early (expected {what} at line {})", self.i + 1))?;
        self.i += 1;
        Ok(s.trim_end_matches('\r'))
    }
    fn skip(&mut self, n: usize, what: &str) -> Result<(), String> {
        for _ in 0..n {
            self.next(what)?;
        }
        Ok(())
    }
    fn int(&mut self, what: &str) -> Result<i64, String> {
        let line = self.i + 1;
        let s = self.next(what)?;
        s.trim().parse().map_err(|_| format!("line {line}: expected {what} (an integer), found \"{}\"", s.trim()))
    }
    fn count(&mut self, what: &str) -> Result<usize, String> {
        let line = self.i + 1;
        let n = self.int(what)?;
        usize::try_from(n).map_err(|_| format!("line {line}: {what} is negative ({n})"))
    }
    fn num(&mut self, what: &str) -> Result<f64, String> {
        let line = self.i + 1;
        let s = self.next(what)?;
        s.trim().parse().map_err(|_| format!("line {line}: expected {what} (a number), found \"{}\"", s.trim()))
    }
}

/// True if the text starts like a VAMAS file.
pub fn is_vamas(text: &str) -> bool {
    text.trim_start().starts_with("VAMAS Surface Chemical Analysis Standard Data Transfer Format")
}

/// Reads all blocks of a VAMAS file.
pub fn parse(text: &str) -> Result<Vec<Block>, String> {
    if !is_vamas(text) {
        return Err("not a VAMAS file (the first line is not the VAMAS format identifier)".into());
    }
    let mut r = Lines { l: text.trim_start().split('\n').collect(), i: 0 };
    r.skip(4, "the file header")?; // format identifier, institution, instrument model, operator
    r.next("the experiment identifier")?;
    let nc = r.count("the number of comment lines")?;
    r.skip(nc, "a comment line")?;
    let mode = r.next("the experiment mode")?.trim().to_string();
    let scan = r.next("the scan mode")?.trim().to_string();
    if scan != "REGULAR" {
        return Err(format!("{scan} scans are not read (only REGULAR)"));
    }
    if matches!(mode.as_str(), "MAP" | "MAPDP" | "NORM" | "SDP") {
        r.next("the number of spectral regions")?;
    }
    if matches!(mode.as_str(), "MAP" | "MAPDP") {
        r.skip(3, "the analysis positions")?;
    }
    let nexp = r.count("the number of experimental variables")?;
    r.skip(2 * nexp, "an experimental variable label")?;
    let nincl = r.int("the parameter inclusion list length")?;
    if nincl != 0 {
        return Err("VAMAS files with a parameter inclusion/exclusion list are not read".into());
    }
    let nman = r.count("the number of manually entered items")?;
    r.skip(nman, "a manually entered item")?;
    let nfut = r.count("the number of future experiment entries")?;
    r.skip(nfut, "a future experiment entry")?;
    let nfutb = r.count("the number of future block entries")?;
    let nblocks = r.count("the number of blocks")?;
    let map = matches!(mode.as_str(), "MAP" | "MAPDP" | "MAPSV" | "MAPSVDP" | "SEM");
    let sputter = matches!(mode.as_str(), "MAPDP" | "MAPSVDP" | "SDP" | "SDPSV");
    let mut out = Vec::with_capacity(nblocks.min(r.l.len()));
    for _ in 0..nblocks {
        // some exporters declare more blocks than they write (e.g. 39 declared, 16 present, then
        // "end of experiment"): keep the blocks that are there
        if !out.is_empty() && r.l.get(r.i).is_some_and(|s| s.trim().eq_ignore_ascii_case("end of experiment")) {
            break;
        }
        let mut b = Block { id: r.next("the block identifier")?.trim().into(), sample: r.next("the sample identifier")?.trim().into(), ..Default::default() };
        r.skip(7, "the block date and time")?;
        let nc = r.count("the number of block comment lines")?;
        r.skip(nc, "a block comment line")?;
        b.technique = r.next("the technique")?.trim().to_string();
        if matches!(mode.as_str(), "MAP" | "MAPDP") {
            r.skip(2, "the x/y coordinate")?;
        }
        r.skip(nexp, "an experimental variable value")?;
        b.source_label = r.next("the analysis source label")?.trim().to_string();
        let ion_technique = matches!(b.technique.as_str(), "FABMS" | "FABMS energy spec" | "ISS" | "SIMS" | "SIMS energy spec" | "SNMS" | "SNMS energy spec");
        if sputter || ion_technique {
            r.skip(3, "the sputtering ion")?;
        }
        b.source_energy = r.num("the source energy")?;
        r.skip(3, "the source strength and beam width")?;
        if map {
            r.skip(2, "the field of view")?;
        }
        if matches!(mode.as_str(), "MAPSV" | "MAPSVDP" | "SEM") {
            r.skip(6, "the linescan coordinates")?;
        }
        r.skip(2, "the source angles")?;
        r.next("the analyser mode")?;
        b.pass_energy = r.num("the pass energy")?;
        if b.technique == "AES diff" {
            r.next("the differential width")?;
        }
        r.next("the magnification")?;
        b.work_function = r.num("the work function")?;
        r.skip(5, "the target bias, analysis width and take-off angles")?;
        b.species = r.next("the species label")?.trim().to_string();
        b.transition = r.next("the transition label")?.trim().to_string();
        r.next("the charge of the detected particle")?;
        b.x_label = r.next("the abscissa label")?.trim().to_string();
        b.x_unit = r.next("the abscissa units")?.trim().to_string();
        let start = r.num("the abscissa start")?;
        let step = r.num("the abscissa increment")?;
        let ncorr = r.count("the number of corresponding variables")?;
        if ncorr == 0 {
            return Err(format!("block \"{}\" has no corresponding variables", b.id));
        }
        for k in 0..ncorr {
            let lab = r.next("a corresponding variable label")?.trim().to_string();
            let unit = r.next("a corresponding variable unit")?.trim().to_string();
            if k == 0 {
                b.y_label = lab;
                // "d" is VAMAS for dimensionless
                b.y_unit = if unit == "d" { "counts".into() } else { unit };
            }
        }
        r.next("the signal mode")?;
        b.dwell = r.num("the signal collection time")?;
        b.scans = r.count("the number of scans")?;
        r.next("the signal time correction")?;
        let spectro = matches!(b.technique.as_str(), "AES diff" | "AES dir" | "EDX" | "ELS" | "UPS" | "XPS" | "XRF");
        if spectro && sputter {
            r.skip(7, "the sputtering source")?;
        }
        r.skip(3, "the sample tilt and rotation")?;
        let nadd = r.count("the number of additional parameters")?;
        r.skip(3 * nadd, "an additional parameter")?;
        r.skip(nfutb, "a future block entry")?;
        let nval = r.count("the number of ordinate values")?;
        r.skip(2 * ncorr, "the ordinate minimum/maximum")?;
        if nval % ncorr != 0 {
            return Err(format!("block \"{}\": {nval} values do not split into {ncorr} variables", b.id));
        }
        let n = nval / ncorr;
        b.y.reserve(n.min(r.l.len()));
        for k in 0..nval {
            let v = r.num("an ordinate value")?;
            if k % ncorr == 0 {
                b.y.push(v);
            }
        }
        b.x = (0..n).map(|k| start + k as f64 * step).collect();
        out.push(b);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A two-block NORM/REGULAR file shaped like a CasaXPS export (values invented).
    fn sample() -> String {
        let mut s = String::new();
        let mut l = |x: &str| {
            s.push_str(x);
            s.push_str("\r\n");
        };
        for x in ["VAMAS Surface Chemical Analysis Standard Data Transfer Format 1988 May 4", "Not Specified", "Test", "Not Specified", "Not Specified", "2", "comment 1", "comment 2", "NORM", "REGULAR", "2", "1", "Exp Variable", "d", "0", "0", "0", "0", "2"] {
            l(x);
        }
        let block = |l: &mut dyn FnMut(&str), id: &str, start: &str, ys: &[&str], ncorr: usize| {
            for x in [id, "sample A", "2025", "3", "19", "10", "20", "30", "0", "1", "block comment", "XPS", "0", "Al", "1486.6", "300", "1e30", "1e30", "0", "0", "FAT", "23.5", "1e37", "4.2", "0", "1e37", "1e37", "45", "0", "W", "4f", "-1", "Kinetic Energy", "eV", start, "0.5"] {
                l(x);
            }
            l(&ncorr.to_string());
            l("Intensity");
            l("d");
            if ncorr == 2 {
                l("Transmission");
                l("d");
            }
            for x in ["pulse counting", "0.1", "3", "0", "0", "0", "0", "0"] {
                l(x);
            }
            l(&(ys.len() * ncorr).to_string());
            for _ in 0..2 * ncorr {
                l("0");
            }
            for y in ys {
                l(y);
                if ncorr == 2 {
                    l("12.5");
                }
            }
        };
        block(&mut l, "W 4f 5", "1446.6", &["100", "110", "130"], 2);
        block(&mut l, "Su1s 1", "286.6", &["5", "6"], 1);
        l("end of experiment");
        s
    }

    #[test]
    fn reads_blocks() {
        let b = parse(&sample()).unwrap();
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].name(), "W 4f");
        assert_eq!(b[0].technique, "XPS");
        assert_eq!(b[0].species, "W");
        assert_eq!(b[0].y, vec![100.0, 110.0, 130.0]);
        assert_eq!(b[0].x, vec![1446.6, 1447.1, 1447.6]);
        assert_eq!(b[0].y_unit, "counts");
        assert_eq!(b[0].scans, 3);
        assert!((b[0].pass_energy - 23.5).abs() < 1e-12);
        let be = b[0].binding_energy().unwrap();
        assert!((be[0] - 40.0).abs() < 1e-9 && (be[2] - 39.0).abs() < 1e-9);
        assert_eq!(b[1].name(), "Su1s");
        assert_eq!(b[1].y, vec![5.0, 6.0]);
        assert!((b[1].binding_energy().unwrap()[0] - 1200.0).abs() < 1e-9);
    }

    #[test]
    fn huge_counts_fail_cleanly() {
        // a header declaring 10^15 blocks or values must not try to allocate them
        let s = sample();
        let lines: Vec<&str> = s.lines().collect();
        let blocks_line = 18; // "2" blocks, after the future-block count
        assert_eq!(lines[blocks_line], "2");
        let mut big = lines.clone();
        big[blocks_line] = "1000000000000000";
        let _ = parse(&big.join("\r\n"));
        for (i, l) in lines.iter().enumerate() {
            if l.trim().parse::<u64>().is_ok_and(|v| v > 2) {
                let mut m = lines.clone();
                m[i] = "1000000000000000";
                let _ = parse(&m.join("\r\n"));
            }
        }
    }

    #[test]
    fn errors_are_clear() {
        assert!(parse("x,y\n1,2\n").unwrap_err().contains("not a VAMAS"));
        let s = sample();
        let cut: String = s.lines().take(60).map(|l| format!("{l}\n")).collect();
        assert!(parse(&cut).unwrap_err().contains("ends early"));
        // fewer blocks than declared, but a proper end: the blocks present are read
        let more = s.replacen("d\r\n0\r\n0\r\n0\r\n0\r\n2\r\n", "d\r\n0\r\n0\r\n0\r\n0\r\n5\r\n", 1);
        assert_ne!(more, s);
        assert_eq!(parse(&more).unwrap().len(), 2);
        let irr = s.replacen("REGULAR", "IRREGULAR", 1);
        assert!(parse(&irr).unwrap_err().contains("IRREGULAR"));
    }
}
