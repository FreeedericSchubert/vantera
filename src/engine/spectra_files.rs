//! Raman/PL and XPS spectrum files: JCAMP-DX (.jdx, .dx, .jcamp), Thermo Galactic GRAMS (.spc),
//! Renishaw WiRE (.wdf), Princeton Instruments WinSpec/LightField (.spe), SPECS Prodigy (.xy)
//! and Scienta SES (.txt) exports.
//!
//! Layouts follow the published format descriptions (JCAMP-DX 4.24, McDonald & Wilks, Appl.
//! Spectrosc. 42 (1988) 151; Galactic SPC.H; WinSpec 2.5 and LightField SPE 3.0 manuals) and the
//! header offsets used by py-wdf-reader for WDF; no code was taken from other readers. Every read
//! is bounds-checked: short or garbage input gives an Err, never a panic.

/// One spectrum, or several on the same X (map points, CCD rows, sub-files).
#[derive(Clone, Debug, Default)]
pub struct Spectrum {
    pub name: String,
    pub x_label: String,
    pub x_unit: String,
    pub x: Vec<f64>,
    pub y_label: String,
    pub y_unit: String,
    /// (series name, values); the name is empty for a lone spectrum.
    pub ys: Vec<(String, Vec<f64>)>,
    /// Header values (title, laser, pass energy, hν, …).
    pub meta: Vec<(String, String)>,
}

/// Most Y series read from one file (maps): more are dropped and noted in the meta.
pub const MAX_SERIES: usize = 2000;
/// Most points one JCAMP spectrum may decode to (guards against DUP counts in garbage).
const MAX_POINTS: usize = 20_000_000;

// ------------------------------------------------------------------ binary helpers

fn take(b: &[u8], off: usize, n: usize) -> Result<&[u8], String> {
    off.checked_add(n)
        .and_then(|end| b.get(off..end))
        .ok_or_else(|| format!("the file ends early ({n} bytes needed at offset {off}, the file has {})", b.len()))
}
fn arr<const N: usize>(b: &[u8], off: usize) -> Result<[u8; N], String> {
    let mut a = [0u8; N];
    a.copy_from_slice(take(b, off, N)?);
    Ok(a)
}
fn u16le(b: &[u8], off: usize) -> Result<u16, String> {
    Ok(u16::from_le_bytes(arr(b, off)?))
}
fn i16le(b: &[u8], off: usize) -> Result<i16, String> {
    Ok(i16::from_le_bytes(arr(b, off)?))
}
fn u32le(b: &[u8], off: usize) -> Result<u32, String> {
    Ok(u32::from_le_bytes(arr(b, off)?))
}
fn i32le(b: &[u8], off: usize) -> Result<i32, String> {
    Ok(i32::from_le_bytes(arr(b, off)?))
}
fn u64le(b: &[u8], off: usize) -> Result<u64, String> {
    Ok(u64::from_le_bytes(arr(b, off)?))
}
fn f32le(b: &[u8], off: usize) -> Result<f32, String> {
    Ok(f32::from_le_bytes(arr(b, off)?))
}
fn f64le(b: &[u8], off: usize) -> Result<f64, String> {
    Ok(f64::from_le_bytes(arr(b, off)?))
}
/// `n` values of `size` bytes from `off`, each decoded by `f`.
fn values(b: &[u8], off: usize, n: usize, size: usize, f: fn(&[u8]) -> f64) -> Result<Vec<f64>, String> {
    let len = n.checked_mul(size).ok_or("implausible value count")?;
    Ok(take(b, off, len)?.chunks_exact(size).map(f).collect())
}
/// f32 → f64 with the shortest decimal (500.1, not 500.1000061035156); NaN for inf/NaN.
fn short(v: f32) -> f64 {
    if v.is_finite() { v.to_string().parse().unwrap_or(v as f64) } else { f64::NAN }
}
fn f32v(c: &[u8]) -> f64 {
    short(f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
}
/// Zero-terminated text field.
fn cstr(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).trim().to_string()
}
fn linspace(a: f64, b: f64, n: usize) -> Vec<f64> {
    if n < 2 {
        return vec![a; n];
    }
    (0..n).map(|i| a + (b - a) * i as f64 / (n - 1) as f64).collect()
}
/// Leading number of a header value ("1486.61 eV" → 1486.61).
fn num(s: &str) -> Option<f64> {
    s.split_whitespace().next()?.replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
}
fn kv(k: &str, v: impl ToString) -> (String, String) {
    (k.to_string(), v.to_string())
}
/// Several series on one X: names only when there is more than one.
fn series_names(ys: &mut [(String, Vec<f64>)]) {
    if ys.len() == 1 {
        ys[0].0.clear();
    }
}

// ------------------------------------------------------------------ text dispatch

/// Text spectrum files recognised by content. None: not one of them (read it as ASCII).
/// `jcamp_ext` turns a missing `##TITLE` into an error instead of None.
pub fn parse_text(text: &str, jcamp_ext: bool) -> Option<Result<Vec<Spectrum>, String>> {
    if is_jcamp(text) {
        Some(parse_jcamp(text))
    } else if jcamp_ext {
        Some(Err("not a JCAMP-DX file (it does not start with ##TITLE=)".into()))
    } else if is_scienta_txt(text) {
        Some(parse_scienta_txt(text))
    } else if is_specs_xy(text) {
        Some(parse_specs_xy(text))
    } else {
        None
    }
}

// ------------------------------------------------------------------ JCAMP-DX

/// Label without spaces, '-', '/', '_' in upper case (JCAMP label rules).
fn jlabel(l: &str) -> String {
    l.chars().filter(|c| !matches!(c, ' ' | '-' | '/' | '_')).collect::<String>().to_uppercase()
}

/// First line that is not blank or a `$$` comment is `##TITLE=`.
pub fn is_jcamp(text: &str) -> bool {
    text.lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .find(|l| !l.is_empty() && !l.starts_with("$$"))
        .and_then(|l| l.strip_prefix("##"))
        .and_then(|l| l.split_once('='))
        .is_some_and(|(k, _)| jlabel(k) == "TITLE")
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tok {
    Abs(f64),
    Dif(f64),
    Dup(usize),
    Missing,
}

/// Splits one data line into AFFN numbers and ASDF tokens: SQZ `@A-I a-i` (absolute), DIF
/// `%J-R j-r` (difference), DUP `S-Z s` (repeat count), `?` (missing). An AFFN exponent needs a
/// sign (`1.5E+03`), as a bare `E` is the SQZ digit +5.
fn asdf_tokens(line: &str) -> Result<Vec<Tok>, String> {
    let b = line.as_bytes();
    let digits = |mut j: usize| {
        while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.') {
            j += 1;
        }
        j
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let ch = b[i];
        match ch {
            b' ' | b'\t' | b',' | b';' | b'\r' => i += 1,
            b'?' => {
                out.push(Tok::Missing);
                i += 1;
            }
            b'0'..=b'9' | b'.' | b'+' | b'-' => {
                let start = i;
                let mut j = digits(if matches!(ch, b'+' | b'-') { i + 1 } else { i });
                if j + 1 < b.len() && matches!(b[j], b'E' | b'e') && matches!(b[j + 1], b'+' | b'-') {
                    j = digits(j + 2);
                }
                let s = &line[start..j];
                out.push(Tok::Abs(s.parse().map_err(|_| format!("bad number \"{s}\""))?));
                i = j.max(i + 1);
            }
            _ => {
                let (kind, d) = match ch {
                    b'@' => (0, 0),
                    b'A'..=b'I' => (0, (ch - b'@') as i32),
                    b'a'..=b'i' => (0, -((ch - b'`') as i32)),
                    b'%' => (1, 0),
                    b'J'..=b'R' => (1, (ch - b'I') as i32),
                    b'j'..=b'r' => (1, -((ch - b'i') as i32)),
                    b'S'..=b'Z' => (2, (ch - b'R') as i32),
                    b's' => (2, 9),
                    _ => return Err(format!("unexpected character '{}'", String::from_utf8_lossy(&b[i..=i]))),
                };
                let j = digits(i + 1);
                let s = format!("{}{}{}", if d < 0 { "-" } else { "" }, d.abs(), &line[i + 1..j]);
                let bad = || format!("bad compressed value \"{}\"", &line[i..j]);
                out.push(match kind {
                    0 => Tok::Abs(s.parse().map_err(|_| bad())?),
                    1 => Tok::Dif(s.parse().map_err(|_| bad())?),
                    _ => Tok::Dup(s.parse().map_err(|_| bad())?),
                });
                i = j;
            }
        }
    }
    Ok(out)
}

/// `(X++(Y..Y))` lines: the raw Y values and, per value, (line X, position on the line). A line
/// that ends in DIF form is followed by a Y check (the next line repeats its last Y); it is
/// compared and dropped.
/// Raw Y values and, per value, (line X, position on the line).
type Decoded = (Vec<f64>, Vec<(f64, usize)>);

fn decode_xpp(lines: &[&str]) -> Result<Decoded, String> {
    let mut ys = Vec::new();
    let mut pos = Vec::new();
    let mut prev_dif = false;
    for (ln, line) in lines.iter().enumerate() {
        let err = |e: String| format!("XYDATA line {}: {e}", ln + 1);
        let toks = asdf_tokens(line).map_err(err)?;
        let mut it = toks.into_iter();
        let x0 = match it.next() {
            None => continue,
            Some(Tok::Abs(v)) => v,
            Some(_) => return Err(err("the line does not start with an X value".into())),
        };
        let mut ly: Vec<f64> = Vec::new();
        let mut last_dif: Option<f64> = None;
        for t in it {
            match t {
                Tok::Abs(v) => {
                    ly.push(v);
                    last_dif = None;
                }
                Tok::Missing => {
                    ly.push(f64::NAN);
                    last_dif = None;
                }
                Tok::Dif(d) => {
                    let p = ly.last().or(ys.last()).copied().ok_or_else(|| err("a DIF value has no value before it".into()))?;
                    ly.push(p + d);
                    last_dif = Some(d);
                }
                Tok::Dup(n) => {
                    let mut v = *ly.last().ok_or_else(|| err("a DUP count has no value before it".into()))?;
                    if n == 0 || ys.len() + ly.len() + n > MAX_POINTS {
                        return Err(err(format!("implausible DUP count {n}")));
                    }
                    for _ in 1..n {
                        v += last_dif.unwrap_or(0.0);
                        ly.push(v);
                    }
                }
            }
            if ys.len() + ly.len() > MAX_POINTS {
                return Err(err("too many points".into()));
            }
        }
        let mut skip = 0;
        if prev_dif && let (Some(&a), Some(&b)) = (ly.first(), ys.last()) {
            if (a - b).abs() > 1e-6 * a.abs().max(1.0) {
                return Err(err(format!("the Y check value {a} does not match the previous line's last value {b}")));
            }
            skip = 1;
        }
        prev_dif = last_dif.is_some();
        for (p, y) in ly.into_iter().enumerate().skip(skip) {
            ys.push(y);
            pos.push((x0, p));
        }
    }
    Ok((ys, pos))
}

/// All numbers of `(XY..XY)`-style lines, '?' as NaN.
fn affn_numbers(lines: &[&str]) -> Result<Vec<f64>, String> {
    lines
        .iter()
        .flat_map(|l| l.split(|c: char| c.is_whitespace() || c == ',' || c == ';'))
        .filter(|s| !s.is_empty())
        .map(|s| if s == "?" { Ok(f64::NAN) } else { s.parse().map_err(|_| format!("bad number \"{s}\" in the data")) })
        .collect()
}

fn jcamp_x_axis(units: &str, raman: bool) -> (String, String) {
    let u = units.trim().to_uppercase();
    let (l, un) = match u.as_str() {
        "1/CM" | "CM-1" | "CM^-1" | "WAVENUMBERS" => (if raman { "Raman Shift" } else { "Wavenumber" }, "cm⁻¹"),
        "NANOMETERS" | "NM" => ("Wavelength", "nm"),
        "MICROMETERS" | "MICRONS" | "UM" => ("Wavelength", "µm"),
        "EV" => ("Energy", "eV"),
        "SECONDS" | "S" => ("Time", "s"),
        "HZ" => ("Frequency", "Hz"),
        "PPM" => ("Chemical Shift", "ppm"),
        "M/Z" => ("Mass", "m/z"),
        "" => ("X", ""),
        _ => return ("X".into(), units.trim().to_string()),
    };
    (l.into(), un.into())
}

fn jcamp_y_axis(units: &str) -> (String, String) {
    let u = units.trim().to_uppercase();
    let (l, un) = match u.as_str() {
        "ABSORBANCE" => ("Absorbance", ""),
        "TRANSMITTANCE" => ("Transmittance", ""),
        "REFLECTANCE" => ("Reflectance", ""),
        "KUBELKA-MUNK" => ("Kubelka-Munk", ""),
        "COUNTS" => ("Intensity", "counts"),
        "ARBITRARY UNITS" | "" => ("Intensity", "a.u."),
        _ => return ("Intensity".into(), units.trim().to_string()),
    };
    (l.into(), un.into())
}

/// Every block with `##XYDATA=(X++(Y..Y))` or `(XY..XY)`, `##XYPOINTS=(XY..XY)` or `##PEAK TABLE=(XY..XY)` is
/// one spectrum; LINK files with several blocks give several. NTUPLES (NMR) are not read.
pub fn parse_jcamp(text: &str) -> Result<Vec<Spectrum>, String> {
    enum Mode {
        Xpp,
        Tuples(usize),
    }
    let mut out = Vec::new();
    let mut hdr: Vec<(String, String)> = Vec::new();
    let mut mode: Option<Mode> = None;
    let mut data: Vec<&str> = Vec::new();
    let flush = |hdr: &[(String, String)], mode: &Option<Mode>, data: &[&str], out: &mut Vec<Spectrum>| -> Result<(), String> {
        let Some(m) = mode else { return Ok(()) };
        let g = |k: &str| hdr.iter().find(|(a, _)| jlabel(a) == k).map(|(_, v)| v.as_str());
        let gn = |k: &str| g(k).and_then(num);
        let (xf, yf) = (gn("XFACTOR").unwrap_or(1.0), gn("YFACTOR").unwrap_or(1.0));
        let (x, y) = match m {
            Mode::Xpp => {
                let (mut ys, pos) = decode_xpp(data)?;
                let npoints = gn("NPOINTS").filter(|n| *n >= 1.0).map(|n| n as usize);
                if let Some(n) = npoints {
                    ys.truncate(n);
                }
                let n = ys.len();
                let x: Vec<f64> = match (gn("FIRSTX"), gn("LASTX")) {
                    (Some(a), Some(b)) => {
                        let step = (b - a) / (npoints.unwrap_or(n).max(2) - 1) as f64;
                        (0..n).map(|i| a + step * i as f64).collect()
                    }
                    _ => {
                        let dx = gn("DELTAX").ok_or("the XYDATA block has neither ##FIRSTX/##LASTX nor ##DELTAX")?;
                        pos[..n].iter().map(|&(x0, p)| x0 * xf + dx * p as f64).collect()
                    }
                };
                (x, ys.into_iter().map(|v| v * yf).collect::<Vec<_>>())
            }
            Mode::Tuples(k) => {
                let v = affn_numbers(data)?;
                let (x, y): (Vec<f64>, Vec<f64>) = v.chunks_exact(*k).map(|c| (c[0] * xf, c[1] * yf)).unzip();
                (x, y)
            }
        };
        if x.is_empty() {
            return Err("a JCAMP-DX block holds no data points".into());
        }
        let raman = g("DATATYPE").is_some_and(|t| t.to_uppercase().contains("RAMAN"));
        let (x_label, x_unit) = jcamp_x_axis(g("XUNITS").unwrap_or(""), raman);
        let (y_label, y_unit) = jcamp_y_axis(g("YUNITS").unwrap_or(""));
        let mut meta: Vec<(String, String)> = hdr.iter().filter(|(_, v)| !v.is_empty()).cloned().collect();
        if let Some((_, v)) = hdr.iter().find(|(k, _)| jlabel(k).contains("LASER") && jlabel(k).contains("WAVELENGTH"))
            && let Some(nm) = num(v)
        {
            meta.push(kv("Laser", format!("{nm} nm")));
        }
        out.push(Spectrum {
            name: g("TITLE").unwrap_or("").to_string(),
            x_label,
            x_unit,
            x,
            y_label,
            y_unit,
            ys: vec![(String::new(), y)],
            meta,
        });
        Ok(())
    };
    for raw in text.lines() {
        let line = match raw.find("$$") {
            Some(i) => &raw[..i],
            None => raw,
        }
        .trim();
        if let Some(rest) = line.strip_prefix("##") {
            flush(&hdr, &mode, &data, &mut out)?;
            mode = None;
            data.clear();
            let (k, v) = rest.split_once('=').unwrap_or((rest, ""));
            let (lab, v) = (jlabel(k), v.trim());
            match lab.as_str() {
                "TITLE" => hdr = vec![kv("TITLE", v)],
                "XYDATA" => {
                    let form = v.replace(' ', "").to_uppercase();
                    mode = Some(if form.starts_with("(X++(Y..Y))") {
                        Mode::Xpp
                    } else if form.starts_with("(XY..XY)") {
                        // Plain point pairs, as some instruments write (e.g. Ocean Optics Raman)
                        Mode::Tuples(2)
                    } else {
                        return Err(format!("##XYDATA={v} is not supported (only (X++(Y..Y)) and (XY..XY))"));
                    });
                }
                "XYPOINTS" | "PEAKTABLE" => {
                    // (XY..XY) or (XYW..XYW), (XYM..XYM): values per tuple = letters before ".."
                    let vars = v.trim_start_matches('(').split("..").next().unwrap_or("").chars().filter(|c| c.is_ascii_alphabetic()).count();
                    if vars < 2 {
                        return Err(format!("##{k}={v}: unknown variable list"));
                    }
                    mode = Some(Mode::Tuples(vars));
                }
                "END" => {}
                _ => hdr.push((k.trim().to_string(), v.to_string())),
            }
        } else if mode.is_some() && !line.is_empty() {
            data.push(line);
        }
    }
    flush(&hdr, &mode, &data, &mut out)?;
    if out.is_empty() {
        return Err("the JCAMP-DX file has no ##XYDATA, ##XYPOINTS or ##PEAK TABLE block".into());
    }
    Ok(out)
}

// ------------------------------------------------------------------ GRAMS .spc

fn spc_x_axis(code: u8) -> (&'static str, &'static str) {
    match code {
        1 => ("Wavenumber", "cm⁻¹"),
        2 => ("Wavelength", "µm"),
        3 => ("Wavelength", "nm"),
        4 => ("Time", "s"),
        5 => ("Time", "min"),
        6 => ("Frequency", "Hz"),
        7 => ("Frequency", "kHz"),
        8 => ("Frequency", "MHz"),
        9 => ("Mass", "m/z"),
        10 => ("Chemical Shift", "ppm"),
        11 => ("Time", "d"),
        12 => ("Time", "a"),
        13 => ("Raman Shift", "cm⁻¹"),
        14 => ("Energy", "eV"),
        16 => ("Diode", ""),
        17 => ("Channel", ""),
        18 => ("Angle", "°"),
        19 => ("Temperature", "°F"),
        20 => ("Temperature", "°C"),
        21 => ("Temperature", "K"),
        22 => ("Point", ""),
        23 => ("Time", "ms"),
        24 => ("Time", "µs"),
        25 => ("Time", "ns"),
        26 => ("Frequency", "GHz"),
        27 => ("Length", "cm"),
        28 => ("Length", "m"),
        29 => ("Length", "mm"),
        30 => ("Time", "h"),
        _ => ("X", ""),
    }
}

fn spc_y_axis(code: u8) -> (&'static str, &'static str) {
    match code {
        1 => ("Interferogram", ""),
        2 => ("Absorbance", ""),
        3 => ("Kubelka-Munk", ""),
        4 => ("Intensity", "counts"),
        5 => ("Voltage", "V"),
        6 => ("Angle", "°"),
        7 => ("Current", "mA"),
        8 => ("Length", "mm"),
        9 => ("Voltage", "mV"),
        10 => ("log(1/R)", ""),
        11 => ("Percent", "%"),
        12 => ("Intensity", ""),
        13 => ("Relative Intensity", ""),
        14 => ("Energy", ""),
        16 => ("Level", "dB"),
        19 => ("Temperature", "°F"),
        20 => ("Temperature", "°C"),
        21 => ("Temperature", "K"),
        22 => ("Refractive Index", ""),
        23 => ("Extinction Coefficient", ""),
        24 => ("Real", ""),
        25 => ("Imaginary", ""),
        26 => ("Complex", ""),
        128 => ("Transmission", ""),
        129 => ("Reflectance", ""),
        130 => ("Valley", ""),
        131 => ("Emission", ""),
        _ => ("Intensity", "a.u."),
    }
}

/// GRAMS / Thermo Galactic .spc, new little-endian format (version byte 0x4B).
/// Header (512 bytes): ftflgs 0, fversn 1, fexper 2, fexp 3 (i8, 0x80 = float Y), fnpts u32 4,
/// ffirst f64 8, flast f64 16, fnsub u32 24, fxtype 28, fytype 29, fcmnt[130] 88. Then the X
/// array (f32 × fnpts) when TXVALS (0x80) is set, then per sub-file a 32-byte subheader (subexp
/// i8 at 1, subnpts u32 at 16) and its Y; with TXYXYS (0x40) each sub-file carries its own X
/// (f32 × subnpts) before Y. Y is f32 when the exponent is 0x80, else i32 · 2^(exp−32), or
/// i16 · 2^(exp−16) with TSPREC (0x01). fexp 0x80 makes every sub-file float; otherwise each
/// sub-file's own subexp is used.
pub fn parse_spc(b: &[u8]) -> Result<Vec<Spectrum>, String> {
    let ver = *b.get(1).ok_or("the .spc file is empty")?;
    match ver {
        0x4B => {}
        0x4C => return Err("big-endian .spc files (version 0x4C) are not supported".into()),
        0x4D => return parse_spc_old(b),
        v => return Err(format!("not a GRAMS .spc file (version byte 0x{v:02X})")),
    }
    let h = take(b, 0, 512)?;
    let fl = h[0];
    let (prec16, multi, xyxy, xvals) = (fl & 0x01 != 0, fl & 0x04 != 0, fl & 0x40 != 0, fl & 0x80 != 0);
    let fexp = h[3] as i8;
    let npts = u32le(b, 4)? as usize;
    let (first, last) = (f64le(b, 8)?, f64le(b, 16)?);
    let nsub = if multi { u32le(b, 24)? as usize } else { 1 };
    let (fexper, xtype, ytype) = (h[2], h[28], h[29]);
    if nsub == 0 {
        return Err("the .spc file holds no sub-files".into());
    }
    if !xyxy && (npts == 0 || npts > b.len() / 2) {
        return Err(format!("implausible point count {npts} in the .spc header"));
    }
    let mut off = 512;
    let shared_x = if xyxy {
        None
    } else if xvals {
        let x = values(b, off, npts, 4, f32v)?;
        off += 4 * npts;
        Some(x)
    } else {
        Some(linspace(first, last, npts))
    };
    let mut subs: Vec<(Vec<f64>, Vec<f64>)> = Vec::new();
    let mut dropped = 0;
    for s in 0..nsub {
        if subs.len() >= MAX_SERIES {
            dropped = nsub - s;
            break;
        }
        let sh = take(b, off, 32).map_err(|e| format!("sub-file {}: {e}", s + 1))?;
        let subexp = sh[1] as i8;
        let subnpts = u32le(b, off + 16)? as usize;
        off += 32;
        let (x, n) = match &shared_x {
            Some(x) => (x.clone(), npts),
            None => {
                let x = values(b, off, subnpts, 4, f32v)?;
                off += 4 * subnpts;
                (x, subnpts)
            }
        };
        let exp = if fexp == -128 { -128 } else { subexp };
        let y = if exp == -128 {
            values(b, off, n, 4, f32v)?
        } else if prec16 {
            let scale = 2f64.powi(exp as i32 - 16);
            values(b, off, n, 2, |c| i16::from_le_bytes([c[0], c[1]]) as f64)?.into_iter().map(|v| v * scale).collect()
        } else {
            let scale = 2f64.powi(exp as i32 - 32);
            values(b, off, n, 4, |c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64)?.into_iter().map(|v| v * scale).collect()
        };
        off += n * if exp != -128 && prec16 { 2 } else { 4 };
        subs.push((x, y));
    }
    let (mut xl, xu) = spc_x_axis(xtype);
    if fexper == 11 && xtype == 1 {
        xl = "Raman Shift"; // Raman experiment with a plain wavenumber axis
    }
    let (yl, yu) = spc_y_axis(ytype);
    let exper = [
        "General", "Gas Chromatogram", "Chromatogram", "HPLC", "FT-IR, FT-NIR, FT-Raman", "NIR", "", "UV-VIS",
        "X-ray Diffraction", "Mass Spectrum", "NMR", "Raman", "Fluorescence", "Atomic", "Chromatography Diode Array",
    ];
    let mut meta = vec![kv("Format", "GRAMS SPC")];
    if let Some(e) = exper.get(fexper as usize).filter(|e| !e.is_empty()) {
        meta.push(kv("Experiment", e));
    }
    let comment = cstr(&h[88..218]);
    if !comment.is_empty() {
        meta.push(kv("Comment", comment));
    }
    if nsub > 1 {
        meta.push(kv("Subfiles", nsub));
    }
    if dropped > 0 {
        meta.push(kv("Truncated", format!("{dropped} sub-files not read (limit {MAX_SERIES})")));
    }
    let base = Spectrum { x_label: xl.into(), x_unit: xu.into(), y_label: yl.into(), y_unit: yu.into(), meta, ..Default::default() };
    if shared_x.is_some() {
        let x = subs[0].0.clone();
        let mut ys: Vec<(String, Vec<f64>)> = subs.into_iter().enumerate().map(|(i, (_, y))| (format!("#{}", i + 1), y)).collect();
        series_names(&mut ys);
        Ok(vec![Spectrum { x, ys, ..base }])
    } else {
        let n = subs.len();
        Ok(subs
            .into_iter()
            .enumerate()
            .map(|(i, (x, y))| Spectrum { name: if n > 1 { format!("#{}", i + 1) } else { String::new() }, x, ys: vec![(String::new(), y)], ..base.clone() })
            .collect())
    }
}

/// Old GRAMS .spc (version byte 0x4D, before 1996). Header (224 bytes): oftflgs 0, oversn 1,
/// oexp i16 2, onpts f32 4, ofirst f32 8, olast f32 12, oxtype 16, oytype 17, ocmnt[130] 64.
/// Then per sub-file a 32-byte subheader (subexp i8 at 1) and onpts Y values: f32 when the
/// exponent is 0x80, else i32 · 2^(exp−32) stored as two little-endian 16-bit words, high word
/// first. X is always even from ofirst to olast. Multifiles (TMULTI) run to the end of the file.
fn parse_spc_old(b: &[u8]) -> Result<Vec<Spectrum>, String> {
    let h = take(b, 0, 224)?;
    let fl = h[0];
    if fl & 0x01 != 0 {
        return Err("old-format .spc with 16-bit values is not supported".into());
    }
    let multi = fl & 0x04 != 0;
    let oexp = i16le(b, 2)?;
    let npts = f32le(b, 4)?;
    if !(npts >= 1.0 && (npts as usize) < b.len()) {
        return Err(format!("implausible point count {npts} in the old .spc header"));
    }
    let npts = npts as usize;
    let x = linspace(f32le(b, 8)? as f64, f32le(b, 12)? as f64, npts);
    let block = 32 + 4 * npts;
    let nsub = if multi { (b.len() - 224) / block } else { 1 };
    if nsub == 0 {
        return Err("the old .spc file holds no sub-files".into());
    }
    let mut ys = Vec::new();
    for s in 0..nsub.min(MAX_SERIES) {
        let off = 224 + s * block;
        let sh = take(b, off, 32)?;
        let exp = if multi { sh[1] as i8 as i32 } else { oexp as i32 };
        let y = if exp == -128 || oexp == 0x80 {
            values(b, off + 32, npts, 4, f32v)?
        } else {
            let scale = 2f64.powi(exp - 32);
            values(b, off + 32, npts, 4, |c| i32::from_le_bytes([c[2], c[3], c[0], c[1]]) as f64)?.into_iter().map(|v| v * scale).collect()
        };
        ys.push((format!("#{}", s + 1), y));
    }
    let (xl, xu) = spc_x_axis(h[16]);
    let (yl, yu) = spc_y_axis(h[17]);
    let mut meta = vec![kv("Format", "GRAMS SPC (old format)")];
    let comment = cstr(&h[64..194]);
    if !comment.is_empty() {
        meta.push(kv("Comment", comment));
    }
    if nsub > 1 {
        meta.push(kv("Subfiles", nsub));
    }
    if nsub > MAX_SERIES {
        meta.push(kv("Truncated", format!("{} sub-files not read (limit {MAX_SERIES})", nsub - MAX_SERIES)));
    }
    series_names(&mut ys);
    Ok(vec![Spectrum { x_label: xl.into(), x_unit: xu.into(), x, y_label: yl.into(), y_unit: yu.into(), ys, meta, ..Default::default() }])
}

// ------------------------------------------------------------------ Renishaw .wdf

fn wdf_unit(code: u32) -> (&'static str, &'static str) {
    match code {
        1 => ("Raman Shift", "cm⁻¹"),
        2 => ("Wavenumber", "cm⁻¹"),
        3 => ("Wavelength", "nm"),
        4 => ("Energy", "eV"),
        5 => ("Length", "µm"),
        6 => ("Intensity", "counts"),
        7 => ("Charge", "electrons"),
        8 => ("Length", "mm"),
        9 => ("Length", "m"),
        10 => ("Temperature", "K"),
        11 => ("Pressure", "Pa"),
        12 => ("Time", "s"),
        13 => ("Time", "ms"),
        14 => ("Time", "h"),
        15 => ("Time", "d"),
        16 => ("Pixel", ""),
        17 => ("Intensity", ""),
        18 => ("Relative Intensity", ""),
        19 => ("Angle", "°"),
        20 => ("Angle", "rad"),
        21 => ("Temperature", "°C"),
        22 => ("Temperature", "°F"),
        23 => ("Heating Rate", "K/min"),
        25 => ("Time", "µs"),
        _ => ("X", ""),
    }
}

/// Renishaw WiRE .wdf: a chain of blocks, each with a 16-byte header (4-byte ASCII name, u32
/// uid, u64 size including the header). The WDF1 block (512 bytes) holds, as read by
/// py-wdf-reader: points per spectrum u32 at 60, capacity u64 at 64, spectra collected u64 at
/// 72, X-list length u32 at 88, application name [24] at 96, measurement type u32 at 132 (1
/// single, 2 series, 3 map), laser wavenumber f32 (cm⁻¹) at 156, title [160] at 240. DATA holds
/// count × points f32; XLST holds u32 type, u32 unit, then the X values (f32). Maps give one
/// spectrum with a Y series per point (at most MAX_SERIES); map coordinates (ORGN) are not read.
pub fn parse_wdf(b: &[u8]) -> Result<Vec<Spectrum>, String> {
    if !b.starts_with(b"WDF1") {
        return Err("not a Renishaw .wdf file (no WDF1 header)".into());
    }
    take(b, 0, 512)?;
    let npts = u32le(b, 60)? as usize;
    let count = u64le(b, 72)?;
    let xlen = u32le(b, 88)? as usize;
    let mtype = u32le(b, 132)?;
    let laser_wn = f32le(b, 156)?;
    let (app, title) = (cstr(&b[96..120]), cstr(&b[240..400]));
    if npts == 0 {
        return Err("the .wdf file has 0 points per spectrum".into());
    }
    // walk the block chain
    let (mut data, mut xlst) = (None, None);
    let mut off = 0usize;
    while off.checked_add(16).is_some_and(|e| e <= b.len()) {
        let size = u64le(b, off + 8)?;
        let size = usize::try_from(size).ok().filter(|s| *s >= 16).ok_or_else(|| format!("bad .wdf block size {size} at offset {off}"))?;
        let end = off.saturating_add(size).min(b.len());
        match &b[off..off + 4] {
            b"DATA" => data = Some((off + 16, end)),
            b"XLST" => xlst = Some((off + 16, end)),
            _ => {}
        }
        off = off.saturating_add(size);
    }
    let (d0, d1) = data.ok_or("the .wdf file has no DATA block")?;
    let avail = (d1 - d0) / (4 * npts);
    let n = (count.min(avail as u64) as usize).min(MAX_SERIES);
    if n == 0 {
        return Err("the .wdf DATA block holds no complete spectrum".into());
    }
    let (x, xl, xu) = match xlst {
        Some((x0, _)) if xlen == npts => {
            let unit = u32le(b, x0 + 4)?;
            let (l, u) = wdf_unit(unit);
            (values(b, x0 + 8, npts, 4, f32v)?, l, u)
        }
        _ => ((1..=npts).map(|i| i as f64).collect(), "Point", ""),
    };
    let mut ys = Vec::with_capacity(n);
    for i in 0..n {
        ys.push((format!("#{}", i + 1), values(b, d0 + 4 * npts * i, npts, 4, f32v)?));
    }
    series_names(&mut ys);
    let mut meta = vec![kv("Format", "Renishaw WDF")];
    if !title.is_empty() {
        meta.push(kv("Title", &title));
    }
    if !app.is_empty() {
        meta.push(kv("Application", app));
    }
    if laser_wn > 0.0 && laser_wn.is_finite() {
        meta.push(kv("Laser", format!("{:.2} nm", 1e7 / laser_wn as f64)));
    }
    if let Some(t) = ["", "Single", "Series", "Map"].get(mtype as usize).filter(|t| !t.is_empty()) {
        meta.push(kv("Measurement", t));
    }
    meta.push(kv("Spectra", count));
    if (n as u64) < count {
        meta.push(kv("Truncated", format!("{n} of {count} spectra read (limit {MAX_SERIES} or end of data)")));
    }
    Ok(vec![Spectrum { name: title, x_label: xl.into(), x_unit: xu.into(), x, y_label: "Intensity".into(), y_unit: "counts".into(), ys, meta }])
}

// ------------------------------------------------------------------ Princeton .spe

/// `<Wavelength …>a,b,c</Wavelength>` from a LightField XML footer (not WavelengthMapping/Error).
fn xml_wavelengths(xml: &str) -> Option<Vec<f64>> {
    let mut from = 0;
    while let Some(i) = xml[from..].find("<Wavelength") {
        let s = from + i + "<Wavelength".len();
        from = s;
        if !xml[s..].starts_with([' ', '>']) {
            continue;
        }
        let body = &xml[s + xml[s..].find('>')? + 1..];
        let body = &body[..body.find("</Wavelength>")?];
        return body.split(',').map(|v| v.trim().parse().ok()).collect();
    }
    None
}

/// Princeton Instruments WinSpec (v2.x) / LightField (v3) .spe. 4100-byte header: exposure f32
/// at 10, xdim u16 at 42, datatype i16 at 108 (0 f32, 1 i32, 2 i16, 3 u16, 5 f64, 6 u8, 8 u32),
/// ydim u16 at 656, XML footer offset u64 at 678 (v3), frames i32 at 1446, version f32 at
/// 1992; X calibration: polynom_order u8 at 3101, polynom_coeff f64[6] at 3263, laser_position
/// f64 at 3311. Data (frames × ydim × xdim) start at 4100. X: v3 footer `<Wavelength>` when it
/// has xdim values, else the WinSpec polynomial in 1-based pixel numbers (assumed nm), else the
/// pixel number. Rows are kept as Y series when ydim ≤ 64, else summed per frame.
pub fn parse_spe(b: &[u8]) -> Result<Vec<Spectrum>, String> {
    if b.starts_with(b"SOFH") {
        return parse_phi_spe(b);
    }
    if b.len() < 4100 {
        return Err("the file is too short for a Princeton Instruments .spe (the header is 4100 bytes)".into());
    }
    let exposure = f32le(b, 10)?;
    let xdim = u16le(b, 42)? as usize;
    let dtype = i16le(b, 108)?;
    let ydim = (u16le(b, 656)? as usize).max(1);
    let frames = i32le(b, 1446)?.max(1) as usize;
    let ver = f32le(b, 1992)?;
    let (size, conv): (usize, fn(&[u8]) -> f64) = match dtype {
        0 => (4, f32v),
        1 => (4, |c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64),
        2 => (2, |c| i16::from_le_bytes([c[0], c[1]]) as f64),
        3 => (2, |c| u16::from_le_bytes([c[0], c[1]]) as f64),
        5 => (8, |c| f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]])),
        6 => (1, |c| c[0] as f64),
        8 => (4, |c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64),
        d => return Err(format!("unknown .spe data type {d}")),
    };
    if xdim == 0 {
        return Err("the .spe header gives 0 pixels per row".into());
    }
    let row_len = xdim * size;
    let frame_len = row_len * ydim;
    let nframes = frames.min((b.len() - 4100) / frame_len);
    if nframes == 0 {
        return Err("the .spe file holds no complete frame".into());
    }
    let mut meta = vec![kv("Format", format!("Princeton Instruments SPE {ver}"))];
    if exposure > 0.0 && exposure.is_finite() {
        meta.push(kv("Exposure", format!("{} s", short(exposure))));
    }
    let xml = if ver >= 3.0 {
        let off = u64le(b, 678)?;
        usize::try_from(off).ok().filter(|&o| o >= 4100).and_then(|o| b.get(o..)).map(String::from_utf8_lossy)
    } else {
        None
    };
    let wl = xml.as_deref().and_then(xml_wavelengths).filter(|w| w.len() == xdim);
    let (x, xl, xu) = if let Some(w) = wl {
        meta.push(kv("Calibration", "LightField wavelength list"));
        (w, "Wavelength", "nm")
    } else {
        let order = b[3101] as usize;
        let c: Vec<f64> = (0..6).map(|k| f64le(b, 3263 + 8 * k)).collect::<Result<_, _>>()?;
        if (1..=5).contains(&order) && c[1..=order].iter().any(|v| *v != 0.0) && c.iter().all(|v| v.is_finite()) {
            meta.push(kv("Calibration", format!("WinSpec polynomial, order {order}, 1-based pixels")));
            let x = (1..=xdim).map(|p| c[..=order].iter().rev().fold(0.0, |a, k| a * p as f64 + k)).collect();
            (x, "Wavelength", "nm")
        } else {
            ((1..=xdim).map(|p| p as f64).collect(), "Pixel", "")
        }
    };
    let laser = f64le(b, 3311)?;
    if laser > 100.0 && laser < 3000.0 {
        meta.push(kv("Laser", format!("{laser} nm")));
    } else if let Some(l) = xml.as_deref().and_then(|x| {
        // unverified: LightField may write the Raman laser line as a laserWavelength attribute
        let i = x.find("laserWavelength=\"")? + "laserWavelength=\"".len();
        x[i..].split('"').next().and_then(num)
    }) {
        meta.push(kv("Laser", format!("{l} nm")));
    }
    let keep_rows = ydim <= 64;
    if !keep_rows {
        meta.push(kv("Rows", format!("{ydim} rows summed per frame")));
    }
    let mut ys = Vec::new();
    'frames: for f in 0..nframes {
        let base = 4100 + f * frame_len;
        if keep_rows {
            for r in 0..ydim {
                if ys.len() >= MAX_SERIES {
                    meta.push(kv("Truncated", format!("only the first {MAX_SERIES} rows/frames read")));
                    break 'frames;
                }
                let name = match (nframes > 1, ydim > 1) {
                    (true, true) => format!("frame {} row {}", f + 1, r + 1),
                    (true, false) => format!("frame {}", f + 1),
                    _ => format!("row {}", r + 1),
                };
                ys.push((name, values(b, base + r * row_len, xdim, size, conv)?));
            }
        } else {
            if ys.len() >= MAX_SERIES {
                meta.push(kv("Truncated", format!("only the first {MAX_SERIES} frames read")));
                break;
            }
            let mut sum = vec![0.0; xdim];
            for r in 0..ydim {
                for (s, v) in sum.iter_mut().zip(values(b, base + r * row_len, xdim, size, conv)?) {
                    *s += v;
                }
            }
            ys.push((format!("frame {}", f + 1), sum));
        }
    }
    series_names(&mut ys);
    if frames > nframes {
        meta.push(kv("Frames", format!("{nframes} of {frames} present in the file")));
    }
    Ok(vec![Spectrum { x_label: xl.into(), x_unit: xu.into(), x, y_label: "Intensity".into(), y_unit: "counts".into(), ys, meta, ..Default::default() }])
}

// ------------------------------------------------------------------ XPS text exports

/// PHI MultiPak / SmartSoft .spe (VersaProbe, Quantera): ASCII header `SOFH` … `EOFH`, then a
/// binary block. Header: `NoSpectralReg: n`, one `SpectralRegDef: idx n name Z npts step start
/// end …` per acquired region (BE axis, start + i·step), `XraySource: Al 1486.6 mono`. Binary
/// block (little endian): i32 groups, i32 regions, then a 96-byte entry per region whose i32
/// fields 7, 21 and 22 are npts, byte length and data offset from the block start; data are
/// f32 counts. If the table does not check out, the regions are read back to back from the end.
fn parse_phi_spe(b: &[u8]) -> Result<Vec<Spectrum>, String> {
    let eofh = b.windows(4).position(|w| w == b"EOFH").ok_or("PHI .spe: no EOFH header end")?;
    let head = String::from_utf8_lossy(&b[..eofh]);
    let mut start = eofh + 4;
    while matches!(b.get(start), Some(b'\r' | b'\n')) {
        start += 1;
    }
    let blk = &b[start..];
    let val = |k: &str| head.lines().find_map(|l| l.strip_prefix(k).map(|v| v.trim().to_string()));
    let mut regs = Vec::new();
    for l in head.lines() {
        let Some(v) = l.strip_prefix("SpectralRegDef:") else { continue };
        let f: Vec<&str> = v.split_whitespace().collect();
        let (Some(name), Some(n), Some(step), Some(x0)) =
            (f.get(2), f.get(4).and_then(|v| v.parse::<usize>().ok()), f.get(5).and_then(|v| num(v)), f.get(6).and_then(|v| num(v)))
        else {
            return Err(format!("PHI .spe: unreadable region line `{}`", l.trim()));
        };
        if n == 0 || n > MAX_POINTS {
            return Err(format!("PHI .spe: region {name} has {n} points"));
        }
        regs.push((name.to_string(), n, step, x0));
    }
    if regs.is_empty() {
        return Err("PHI .spe: no SpectralRegDef lines (only spectra are supported, not profiles or images)".into());
    }
    // Data offsets: the region table when it is consistent, else back to back from the end.
    let table: Option<Vec<usize>> = (i32le(blk, 4).ok() == Some(regs.len() as i32))
        .then(|| {
            regs.iter()
                .enumerate()
                .map(|(r, (_, n, _, _))| {
                    let e = 8 + r * 96;
                    let (np, len, off) = (i32le(blk, e + 28).ok()?, i32le(blk, e + 84).ok()?, i32le(blk, e + 88).ok()?);
                    (np as usize == *n && len as usize == n * 4 && off >= 0 && off as usize + n * 4 <= blk.len()).then_some(off as usize)
                })
                .collect()
        })
        .flatten();
    let offs = match table {
        Some(t) => t,
        None => {
            let total: usize = regs.iter().map(|r| r.1 * 4).sum();
            let mut o = blk.len().checked_sub(total).ok_or("PHI .spe: the data block is shorter than the regions")?;
            regs.iter()
                .map(|r| {
                    let here = o;
                    o += r.1 * 4;
                    here
                })
                .collect()
        }
    };
    let mut common = vec![kv("Format", "PHI MultiPak .spe")];
    for (k, label) in [("InstrumentModel:", "Instrument"), ("Technique:", "Technique"), ("XraySource:", "X-ray source"), ("AnalyserWorkFcn:", "Analyser work function"), ("FileDate:", "Date")] {
        if let Some(v) = val(k).filter(|v| !v.is_empty()) {
            common.push(kv(label, v));
        }
    }
    let mut out = Vec::new();
    for ((name, n, step, x0), off) in regs.into_iter().zip(offs) {
        let y = values(blk, off, n, 4, f32v)?;
        let x = (0..n).map(|i| x0 + i as f64 * step).collect();
        let mut meta = common.clone();
        meta.push(kv("Region", &name));
        meta.push(kv("Step", format!("{} eV", step.abs())));
        out.push(Spectrum { name, x_label: "Binding Energy".into(), x_unit: "eV".into(), x, y_label: "Intensity".into(), y_unit: "counts".into(), ys: vec![(String::new(), y)], meta });
    }
    Ok(out)
}

fn set(h: &mut Vec<(String, String)>, k: &str, v: &str) {
    match h.iter_mut().find(|(a, _)| a == k) {
        Some(e) => e.1 = v.to_string(),
        None => h.push(kv(k, v)),
    }
}
fn get<'a>(h: &'a [(String, String)], k: &str) -> Option<&'a str> {
    h.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
}

/// Kinetic → binding energy (BE = hν − KE − φ) when the axis is kinetic and hν is known.
fn xps_axis(x: Vec<f64>, binding: bool, hv: Option<f64>, wf: f64, meta: &mut Vec<(String, String)>) -> (Vec<f64>, String) {
    match (binding, hv) {
        (true, _) => (x, "Binding Energy".into()),
        (false, Some(hv)) => {
            meta.push(kv("Abscissa", format!("kinetic energy converted: BE = hν − KE − φ (hν = {hv} eV, φ = {wf} eV)")));
            (x.into_iter().map(|k| hv - k - wf).collect(), "Binding Energy".into())
        }
        (false, None) => (x, "Kinetic Energy".into()),
    }
}

/// `# Key: value` comment header with a `# Region:` line and SpecsLab/Prodigy or XPS keys.
pub fn is_specs_xy(text: &str) -> bool {
    let head: Vec<&str> = text.lines().take(60).map(str::trim).collect();
    let key = |l: &str, k: &str| l.strip_prefix('#').and_then(|r| r.split_once(':')).is_some_and(|(a, _)| a.trim() == k);
    let region = text.lines().take(400).any(|l| key(l.trim(), "Region"));
    let prodigy = head.iter().any(|l| l.starts_with('#') && (l.contains("SpecsLab") || l.contains("Prodigy")));
    let keys = head.iter().any(|l| key(l, "Excitation Energy") || key(l, "Analysis Method") || key(l, "ColumnLabels"));
    region && (prodigy || keys)
}

/// SPECS Prodigy .xy: each run of data lines after a `#` header is one spectrum (regions, cycles,
/// curves, scans). The energy axis is taken from `# Energy Axis:`, else `# ColumnLabels:`,
/// else from which of `# Binding Energy:` / `# Kinetic Energy:` the header has (default
/// kinetic). The work function is `# Eff. Workfunction:` / `# Work Function:` (0 if absent).
pub fn parse_specs_xy(text: &str) -> Result<Vec<Spectrum>, String> {
    let mut hdr: Vec<(String, String)> = Vec::new();
    // (header at the block start, x, y)
    type Block = (Vec<(String, String)>, Vec<f64>, Vec<f64>);
    let mut blocks: Vec<Block> = Vec::new();
    let mut global: Option<Vec<(String, String)>> = None;
    let mut in_data = false;
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(c) = t.strip_prefix('#') {
            in_data = false;
            let Some((k, v)) = c.split_once(':') else { continue };
            let (k, v) = (k.trim(), v.trim());
            if k == "Region" {
                // A new region: drop the keys of the previous one, keep the export settings.
                let g = global.get_or_insert_with(|| hdr.clone());
                hdr = g.clone();
                set(&mut hdr, k, v);
            } else if k == "Cycle" {
                // "# Cycle: 0, Curve: 0, Scan: 0"
                for key in ["Curve", "Scan"] {
                    hdr.retain(|(a, _)| a != key);
                }
                for part in c.split(',') {
                    if let Some((k2, v2)) = part.split_once(':') {
                        set(&mut hdr, k2.trim(), v2.trim());
                    }
                }
            } else {
                set(&mut hdr, k, v);
            }
            continue;
        }
        let mut it = t.split_whitespace().map(num);
        let (Some(Some(x)), Some(Some(y))) = (it.next(), it.next()) else { continue };
        if !in_data {
            blocks.push((hdr.clone(), Vec::new(), Vec::new()));
            in_data = true;
        }
        if let Some(b) = blocks.last_mut() {
            b.1.push(x);
            b.2.push(y);
        }
    }
    if blocks.is_empty() {
        return Err("the SPECS .xy file holds no data".into());
    }
    // With "Separate Scan Data" each scan is its own block, and loops repeat a region as cycles.
    // Scans of one cycle (same region, spectrum ID, cycle, curve and X) are averaged; the cycles
    // of one region (same X) become Y series of one spectrum. A lone cycle keeps its scans.
    let key = |b: &Block, ks: &[&str]| ks.iter().map(|k| get(&b.0, k).unwrap_or("").to_string()).collect::<Vec<_>>();
    let mut scans: Vec<Vec<Block>> = Vec::new();
    for b in blocks {
        match scans.last_mut() {
            Some(g) if get(&b.0, "Scan").is_some() && key(&g[0], &["Region", "Spectrum ID", "Cycle", "Curve"]) == key(&b, &["Region", "Spectrum ID", "Cycle", "Curve"]) && g[0].1 == b.1 => g.push(b),
            _ => scans.push(vec![b]),
        }
    }
    let mut regions: Vec<Vec<Vec<Block>>> = Vec::new();
    for g in scans {
        match regions.last_mut() {
            Some(r) if key(&r[0][0], &["Region", "Spectrum ID", "Curve"]) == key(&g[0], &["Region", "Spectrum ID", "Curve"]) && r[0][0].1 == g[0].1 => r.push(g),
            _ => regions.push(vec![g]),
        }
    }
    let mean = |g: &[Block]| -> Vec<f64> { (0..g[0].2.len()).map(|i| g.iter().map(|b| b.2[i]).sum::<f64>() / g.len() as f64).collect() };
    let mut out = Vec::new();
    for r in regions {
        let h = &r[0][0].0;
        let lower = |k: &str| get(h, k).map(str::to_lowercase);
        // First ColumnLabels word: "energy" (axis per the export settings) or e.g. "index", "time".
        let xcol = lower("ColumnLabels").and_then(|c| c.split_whitespace().next().map(str::to_string)).unwrap_or_else(|| "energy".into());
        let energy = xcol.contains("energy");
        let binding = if xcol.contains("binding") || xcol.contains("kinetic") {
            xcol.contains("binding")
        } else if let Some(a) = lower("Energy Axis") {
            a.contains("binding")
        } else {
            get(h, "Binding Energy").is_some() && get(h, "Kinetic Energy").is_none()
        };
        let hv = get(h, "Excitation Energy").and_then(num).filter(|v| *v > 0.0);
        let wf = h.iter().find(|(k, _)| k.to_lowercase().replace(' ', "").contains("workfunction")).and_then(|(_, v)| num(v)).unwrap_or(0.0);
        let mut meta: Vec<(String, String)> = h.iter().filter(|(k, v)| !v.is_empty() && !matches!(k.as_str(), "Scan" | "Cycle" | "Parameter")).cloned().collect();
        meta.insert(0, kv("Format", "SPECS Prodigy XY"));
        let x = r[0][0].1.clone();
        let (x, xl, xu) = if energy {
            if !binding && hv.is_some() {
                meta.push(kv("Work Function", format!("{wf} eV")));
            }
            let (x, xl) = xps_axis(x, binding, hv, wf, &mut meta);
            (x, xl, "eV".to_string())
        } else {
            let mut l = xcol.clone();
            if let Some(f) = l.get_mut(..1) {
                f.make_ascii_uppercase();
            }
            (x, l, String::new())
        };
        let mut name = get(h, "Region").unwrap_or("").to_string();
        if get(h, "Curves/Scan").and_then(num).is_some_and(|n| n > 1.0)
            && let Some(k) = get(h, "Curve")
        {
            name = format!("{name} curve {k}");
        }
        let y_unit = get(h, "ColumnLabels").and_then(|c| c.split_whitespace().nth(1)).unwrap_or("counts").to_string();
        let ys = if r.len() > 1 {
            if r.iter().any(|g| g.len() > 1) {
                meta.push(kv("Scans", "the scans of each cycle are averaged"));
            }
            let mut ys: Vec<(String, Vec<f64>)> = r.iter().map(|g| (format!("cycle {}", get(&g[0].0, "Cycle").unwrap_or("?")), mean(g))).collect();
            if ys.len() > MAX_SERIES {
                meta.push(kv("Truncated", format!("{} cycles not read (limit {MAX_SERIES})", ys.len() - MAX_SERIES)));
                ys.truncate(MAX_SERIES);
            }
            ys
        } else if r[0].len() > 1 {
            let g = &r[0];
            let mut ys = vec![(format!("mean of {} scans", g.len()), mean(g))];
            ys.extend(g.iter().map(|b| (format!("scan {}", get(&b.0, "Scan").unwrap_or("?")), b.2.clone())));
            ys
        } else {
            vec![(String::new(), r[0][0].2.clone())]
        };
        out.push(Spectrum { name, x_label: xl, x_unit: xu, x, y_label: "Intensity".into(), y_unit, ys, meta });
    }
    Ok(out)
}

/// Scienta SES text export: starts with `[Info]` and has `[Data n]` sections.
pub fn is_scienta_txt(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim_start().starts_with("[Info]") && text.contains("[Data ")
}

/// Scienta SES .txt: `[Region n]` and `[Info n]` key=value sections and a `[Data n]` table
/// (energy, then counts; several count columns are summed, and kept as series when ≤ 64). The axis
/// is binding when `Energy Scale` (or `Dimension 1 name`) says so; kinetic energies are converted
/// with BE = hν − KE from `Excitation Energy` (no work function).
pub fn parse_scienta_txt(text: &str) -> Result<Vec<Spectrum>, String> {
    struct Sec {
        name: String,
        kv: Vec<(String, String)>,
        rows: Vec<Vec<f64>>,
    }
    let mut secs: Vec<Sec> = Vec::new();
    for line in text.lines() {
        let t = line.trim().trim_start_matches('\u{feff}');
        if t.starts_with('[') && t.ends_with(']') {
            secs.push(Sec { name: t[1..t.len() - 1].trim().to_string(), kv: Vec::new(), rows: Vec::new() });
            continue;
        }
        let Some(s) = secs.last_mut() else { continue };
        if s.name.starts_with("Data") {
            let row: Option<Vec<f64>> = t.split_whitespace().map(num).collect();
            if let Some(r) = row.filter(|r| r.len() >= 2) {
                s.rows.push(r);
            }
        } else if let Some((k, v)) = t.split_once('=') {
            s.kv.push(kv(k.trim(), v.trim()));
        }
    }
    let mut out = Vec::new();
    for d in secs.iter().filter(|s| s.name.starts_with("Data ")) {
        let idx = d.name["Data ".len()..].trim();
        let mut h: Vec<(String, String)> = Vec::new();
        for s in secs.iter().filter(|s| s.name == format!("Region {idx}") || s.name == format!("Info {idx}")) {
            for (k, v) in &s.kv {
                set(&mut h, k, v);
            }
        }
        if d.rows.is_empty() {
            continue;
        }
        let x: Vec<f64> = d.rows.iter().map(|r| r[0]).collect();
        let y: Vec<f64> = d.rows.iter().map(|r| r[1..].iter().sum()).collect();
        let cols = d.rows.iter().map(|r| r.len() - 1).max().unwrap_or(1);
        let scale = get(&h, "Energy Scale").or(get(&h, "Dimension 1 name")).unwrap_or("").to_lowercase();
        let binding = scale.contains("binding");
        let hv = get(&h, "Excitation Energy").and_then(num).filter(|v| *v > 0.0);
        // the energy scale list is long and repeats the data
        let mut meta: Vec<(String, String)> = h.iter().filter(|(k, v)| !v.is_empty() && !k.ends_with("scale")).cloned().collect();
        meta.insert(0, kv("Format", "Scienta SES"));
        // Up to 64 columns (sequence iterations, a few angles) stay as series after their sum;
        // more (an angle-resolved image) are only summed.
        let mut ys = vec![(String::new(), y)];
        if cols > 1 && cols <= 64 {
            let dim = get(&h, "Dimension 2 name").map(|n| n.split('[').next().unwrap_or(n).trim().to_string()).unwrap_or_else(|| "column".into());
            let scale: Vec<&str> = get(&h, "Dimension 2 scale").map(|s| s.split_whitespace().collect()).unwrap_or_default();
            ys[0].0 = "sum".into();
            for c in 0..cols {
                let label = scale.get(c).and_then(|v| num(v)).map_or_else(|| (c + 1).to_string(), |v| v.to_string());
                ys.push((format!("{dim} {label}"), d.rows.iter().map(|r| r.get(c + 1).copied().unwrap_or(f64::NAN)).collect()));
            }
        } else if cols > 1 {
            meta.push(kv("Columns", format!("{cols} count columns summed")));
        }
        let (x, xl) = xps_axis(x, binding, hv, 0.0, &mut meta);
        let name = get(&h, "Region Name").unwrap_or(idx).to_string();
        out.push(Spectrum { name, x_label: xl, x_unit: "eV".into(), x, y_label: "Intensity".into(), y_unit: "counts".into(), ys, meta });
    }
    if out.is_empty() {
        return Err("the Scienta file holds no [Data] section with values".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9 * y.abs().max(1.0))
    }
    fn put(b: &mut [u8], off: usize, v: &[u8]) {
        b[off..off + v.len()].copy_from_slice(v);
    }

    #[test]
    fn spectra_files_asdf_tokens() {
        use Tok::*;
        assert_eq!(asdf_tokens("1a2").unwrap(), vec![Abs(1.0), Abs(-12.0)]);
        assert_eq!(asdf_tokens("5A0T").unwrap(), vec![Abs(5.0), Abs(10.0), Dup(2)]);
        assert_eq!(asdf_tokens("100 1.5E+03,-2 ?").unwrap(), vec![Abs(100.0), Abs(1500.0), Abs(-2.0), Missing]);
        assert_eq!(asdf_tokens("7@J%j3s").unwrap(), vec![Abs(7.0), Abs(0.0), Dif(1.0), Dif(0.0), Dif(-13.0), Dup(9)]);
        assert!(asdf_tokens("1 2 #").is_err());
    }

    #[test]
    fn spectra_files_jcamp_dif_dup() {
        // raw Y 10 12 12 12 11 | 15 15 15 | 20 20, YFACTOR 0.5; lines 2–4 open with the Y check
        let t = "##TITLE=test\n##JCAMP-DX=4.24\n##DATA TYPE=RAMAN SPECTRUM\n##XUNITS=1/CM\n##YUNITS=ARBITRARY UNITS\n\
                 ##XFACTOR=1\n##YFACTOR=0.5\n##FIRSTX=100\n##LASTX=109\n##NPOINTS=10\n##$LASER WAVELENGTH=532\n\
                 ##XYDATA=(X++(Y..Y)) $$ compressed\n100A0K%Tj\n104A1M%T\n107A5N%\n109B0\n##END=\n";
        assert!(is_jcamp(t));
        let s = parse_jcamp(t).unwrap();
        assert_eq!(s.len(), 1);
        let s = &s[0];
        assert_eq!(s.name, "test");
        assert_eq!((s.x_label.as_str(), s.x_unit.as_str()), ("Raman Shift", "cm⁻¹"));
        assert!(close(&s.x, &(100..110).map(|v| v as f64).collect::<Vec<_>>()));
        assert!(close(&s.ys[0].1, &[5.0, 6.0, 6.0, 6.0, 5.5, 7.5, 7.5, 7.5, 10.0, 10.0]));
        assert!(s.meta.contains(&kv("Laser", "532 nm")));
        // a wrong Y check is an error
        assert!(parse_jcamp(&t.replace("104A1M", "104A2M")).is_err());
    }

    #[test]
    fn spectra_files_jcamp_affn_points_and_link() {
        let t = "##TITLE=link\n##BLOCKS=2\n##TITLE=a\n##XUNITS=NANOMETERS\n##YUNITS=COUNTS\n##XFACTOR=1\n##YFACTOR=2\n\
                 ##FIRSTX=500\n##LASTX=503\n##NPOINTS=4\n##XYDATA=(X++(Y..Y))\n500 1 2\n502 3 4\n##END=\n\
                 ##TITLE=b\n##XUNITS=1/CM\n##YUNITS=ABSORBANCE\n##PEAK TABLE=(XY..XY)\n500.0, 10; 501.5, 20\n502,30\n##END=\n##END=\n";
        let s = parse_jcamp(t).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].x_label, "Wavelength");
        assert!(close(&s[0].x, &[500.0, 501.0, 502.0, 503.0]));
        assert!(close(&s[0].ys[0].1, &[2.0, 4.0, 6.0, 8.0]));
        assert_eq!((s[1].name.as_str(), s[1].x_label.as_str(), s[1].y_label.as_str()), ("b", "Wavenumber", "Absorbance"));
        assert!(close(&s[1].x, &[500.0, 501.5, 502.0]));
        assert!(close(&s[1].ys[0].1, &[10.0, 20.0, 30.0]));
    }

    fn spc_header(flags: u8, fexp: u8, npts: u32, first: f64, last: f64, nsub: u32) -> Vec<u8> {
        let mut h = vec![0u8; 512];
        h[0] = flags;
        h[1] = 0x4B;
        h[2] = 11;
        h[3] = fexp;
        put(&mut h, 4, &npts.to_le_bytes());
        put(&mut h, 8, &first.to_le_bytes());
        put(&mut h, 16, &last.to_le_bytes());
        put(&mut h, 24, &nsub.to_le_bytes());
        h[28] = 13;
        h[29] = 4;
        put(&mut h, 88, b"synthetic");
        h
    }

    #[test]
    fn spectra_files_spc_float_even() {
        let mut f = spc_header(0, 0x80, 4, 100.0, 400.0, 1);
        f.extend([0u8; 32]);
        for v in [1.5f32, 2.0, -3.25, 4.0] {
            f.extend(v.to_le_bytes());
        }
        let s = parse_spc(&f).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].x_label.as_str(), s[0].y_unit.as_str()), ("Raman Shift", "counts"));
        assert!(close(&s[0].x, &[100.0, 200.0, 300.0, 400.0]));
        assert!(close(&s[0].ys[0].1, &[1.5, 2.0, -3.25, 4.0]));
        assert!(s[0].meta.contains(&kv("Comment", "synthetic")));
    }

    #[test]
    fn spectra_files_spc_multi_xvals_int() {
        // TMULTI | TXVALS, integer Y: sub-file 1 i32 with subexp 16 (v/65536), sub-file 2 i32 with subexp 18
        let mut f = spc_header(0x84, 0, 3, 0.0, 0.0, 2);
        for v in [500.5f32, 501.0, 502.25] {
            f.extend(v.to_le_bytes());
        }
        for (exp, vals) in [(16u8, [65536i32 * 3, -65536, 32768]), (18, [65536, 0, 2])] {
            let mut sh = [0u8; 32];
            sh[1] = exp;
            f.extend(sh);
            for v in vals {
                f.extend(v.to_le_bytes());
            }
        }
        let s = parse_spc(&f).unwrap();
        assert!(close(&s[0].x, &[500.5, 501.0, 502.25]));
        assert_eq!(s[0].ys.len(), 2);
        assert!(close(&s[0].ys[0].1, &[3.0, -1.0, 0.5]));
        assert!(close(&s[0].ys[1].1, &[4.0, 0.0, 8.0 / 65536.0]));
        // 16-bit Y (TSPREC): i16 · 2^(exp−16)
        let mut g = spc_header(0x01, 16, 2, 1.0, 2.0, 1);
        let mut sh = [0u8; 32];
        sh[1] = 16;
        g.extend(sh);
        g.extend(7i16.to_le_bytes());
        g.extend((-2i16).to_le_bytes());
        assert!(close(&parse_spc(&g).unwrap()[0].ys[0].1, &[7.0, -2.0]));
        let mut old = f.clone();
        old[1] = 0x4D;
        let _ = parse_spc(&old); // old format is read now (see spectra_files_real_world_layouts); must not panic
    }

    fn wdf_file(npts: u32, count: u64, unit: u32) -> Vec<u8> {
        let mut h = vec![0u8; 512];
        put(&mut h, 0, b"WDF1");
        put(&mut h, 4, &1u32.to_le_bytes());
        put(&mut h, 8, &512u64.to_le_bytes());
        put(&mut h, 60, &npts.to_le_bytes());
        put(&mut h, 64, &count.to_le_bytes());
        put(&mut h, 72, &count.to_le_bytes());
        put(&mut h, 88, &npts.to_le_bytes());
        put(&mut h, 96, b"WiRE");
        put(&mut h, 132, &3u32.to_le_bytes());
        put(&mut h, 156, &(1e7f32 / 532.0).to_le_bytes());
        put(&mut h, 240, b"si map");
        let n = npts as usize * count as usize;
        h.extend(b"DATA");
        h.extend(2u32.to_le_bytes());
        h.extend((16 + 4 * n as u64).to_le_bytes());
        for i in 0..n {
            h.extend((i as f32 * 10.0).to_le_bytes());
        }
        h.extend(b"XLST");
        h.extend(3u32.to_le_bytes());
        h.extend((24 + 4 * npts as u64).to_le_bytes());
        h.extend(1u32.to_le_bytes());
        h.extend(unit.to_le_bytes());
        for i in 0..npts {
            h.extend((100.0f32 + 0.5 * i as f32).to_le_bytes());
        }
        h
    }

    #[test]
    fn spectra_files_wdf_map() {
        let s = parse_wdf(&wdf_file(3, 2, 1)).unwrap();
        assert_eq!(s.len(), 1);
        let s = &s[0];
        assert_eq!((s.name.as_str(), s.x_label.as_str(), s.x_unit.as_str()), ("si map", "Raman Shift", "cm⁻¹"));
        assert!(close(&s.x, &[100.0, 100.5, 101.0]));
        assert_eq!(s.ys.len(), 2);
        assert_eq!(s.ys[1].0, "#2");
        assert!(close(&s.ys[1].1, &[30.0, 40.0, 50.0]));
        assert!(s.meta.contains(&kv("Laser", "532.00 nm")));
        assert!(s.meta.contains(&kv("Measurement", "Map")));
        let one = parse_wdf(&wdf_file(4, 1, 3)).unwrap();
        assert_eq!((one[0].x_label.as_str(), one[0].ys.len(), one[0].ys[0].0.as_str()), ("Wavelength", 1, ""));
    }

    fn spe_v2() -> Vec<u8> {
        let mut h = vec![0u8; 4100];
        put(&mut h, 10, &0.5f32.to_le_bytes());
        put(&mut h, 42, &4u16.to_le_bytes());
        put(&mut h, 108, &3i16.to_le_bytes());
        put(&mut h, 656, &2u16.to_le_bytes());
        put(&mut h, 1446, &1i32.to_le_bytes());
        put(&mut h, 1992, &2.5f32.to_le_bytes());
        h[3101] = 1;
        put(&mut h, 3263, &500.0f64.to_le_bytes());
        put(&mut h, 3271, &0.5f64.to_le_bytes());
        put(&mut h, 3311, &532.0f64.to_le_bytes());
        for v in [1u16, 2, 3, 4, 10, 20, 30, 40] {
            h.extend(v.to_le_bytes());
        }
        h
    }

    #[test]
    fn spectra_files_spe_v2_rows() {
        let s = parse_spe(&spe_v2()).unwrap();
        let s = &s[0];
        // 1-based pixels: 500 + 0.5·p
        assert!(close(&s.x, &[500.5, 501.0, 501.5, 502.0]));
        assert_eq!(s.x_label, "Wavelength");
        assert_eq!(s.ys.len(), 2);
        assert_eq!(s.ys[1].0, "row 2");
        assert!(close(&s.ys[1].1, &[10.0, 20.0, 30.0, 40.0]));
        assert!(s.meta.contains(&kv("Laser", "532 nm")));
        assert!(s.meta.contains(&kv("Exposure", "0.5 s")));
        assert!(parse_spe(b"SOFH\nFORMAT").is_err());
    }

    #[test]
    fn spectra_files_phi_spe() {
        let head = "SOFH\r\nTechnique: XPS\r\nNoSpectralReg: 2\r\nSpectralRegDef: 1 1 O1s 8 3 -0.5000 531.0 530.0 0 0 0.4 69.0 AREA\r\n\
                    SpectralRegDef: 2 2 C1s 6 2 -1.0000 290.0 289.0 0 0 0.8 69.0 AREA\r\nXraySource: Al 1486.6 mono\r\nEOFH\r\n";
        let mut blk = vec![0u8; 8 + 2 * 96];
        put(&mut blk, 0, &1i32.to_le_bytes());
        put(&mut blk, 4, &2i32.to_le_bytes());
        let base = blk.len() as i32;
        for (r, (n, off)) in [(3i32, base), (2, base + 12)].into_iter().enumerate() {
            let e = 8 + r * 96;
            put(&mut blk, e + 28, &n.to_le_bytes());
            put(&mut blk, e + 84, &(n * 4).to_le_bytes());
            put(&mut blk, e + 88, &off.to_le_bytes());
        }
        for v in [10.0f32, 20.0, 30.0, 7.0, 8.0] {
            blk.extend_from_slice(&v.to_le_bytes());
        }
        let mut b = head.as_bytes().to_vec();
        b.extend_from_slice(&blk);
        let s = parse_spe(&b).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].name, "O1s");
        assert_eq!(s[0].x_label, "Binding Energy");
        assert!(close(&s[0].x, &[531.0, 530.5, 530.0]));
        assert!(close(&s[0].ys[0].1, &[10.0, 20.0, 30.0]));
        assert!(close(&s[1].x, &[290.0, 289.0]));
        assert!(close(&s[1].ys[0].1, &[7.0, 8.0]));
        assert!(s[0].meta.contains(&kv("X-ray source", "Al 1486.6 mono")));
        // A broken table falls back to back-to-back regions at the end of the block.
        let tail = b.len() - 200 - 20;
        put(&mut b, tail + 4, &9i32.to_le_bytes());
        assert!(close(&parse_spe(&b).unwrap()[1].ys[0].1, &[7.0, 8.0]));
    }

    #[test]
    fn spectra_files_spe_v3_xml() {
        let mut h = vec![0u8; 4100];
        put(&mut h, 42, &3u16.to_le_bytes());
        put(&mut h, 656, &1u16.to_le_bytes());
        put(&mut h, 1446, &2i32.to_le_bytes());
        put(&mut h, 1992, &3.0f32.to_le_bytes());
        for v in [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0] {
            h.extend(v.to_le_bytes());
        }
        let off = h.len() as u64;
        put(&mut h, 678, &off.to_le_bytes());
        h.extend(b"<SpeFormat><Calibrations><WavelengthMapping><Wavelength xml:space=\"preserve\">600.1,600.2,600.3</Wavelength></WavelengthMapping></Calibrations></SpeFormat>");
        let s = parse_spe(&h).unwrap();
        let s = &s[0];
        assert!(close(&s.x, &[600.1, 600.2, 600.3]));
        assert_eq!(s.ys.len(), 2);
        assert_eq!(s.ys[1].0, "frame 2");
        assert!(close(&s.ys[1].1, &[4.0, 5.0, 6.0]));
    }

    const SPECS: &str = "# Created by:        SpecsLab Prodigy, Version 4.0\n# Group:             g\n# Number of Regions: 2\n\
        # Region:            C1s\n# Analysis Method:   XPS\n# Energy Axis:       Kinetic Energy\n# Excitation Energy: 1486.6\n\
        # Pass Energy:       20\n# Eff. Workfunction: 4.5\n# Number of Scans:   3\n#\n# Cycle: 0, Curve: 0\n# ColumnLabels: energy counts/s\n\
        1196.1  100\n1196.2  110\n#\n# Region:            O1s\n# Energy Axis:       Binding Energy\n# Cycle: 0, Curve: 0\n\
        # ColumnLabels: energy counts/s\n531.0  5\n530.9  6\n530.8  7\n";

    #[test]
    fn spectra_files_specs_xy() {
        assert!(is_specs_xy(SPECS));
        assert!(!is_scienta_txt(SPECS) && !is_jcamp(SPECS));
        let s = parse_specs_xy(SPECS).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].name.as_str(), s[0].x_label.as_str(), s[0].y_unit.as_str()), ("C1s", "Binding Energy", "counts/s"));
        assert!(close(&s[0].x, &[1486.6 - 1196.1 - 4.5, 1486.6 - 1196.2 - 4.5]));
        assert!(s[0].meta.contains(&kv("Work Function", "4.5 eV")));
        assert!(close(&s[1].x, &[531.0, 530.9, 530.8]));
        assert!(close(&s[1].ys[0].1, &[5.0, 6.0, 7.0]));
        assert!(!is_specs_xy("# x y\n1 2\n3 4\n"));
    }

    const SCIENTA: &str = "[Info]\nNumber of Regions=1\nVersion=1.3\n\n[Region 1]\nRegion Name=Au4f\nDimension 1 name=Kinetic Energy [eV]\n\
        Dimension 1 size=3\nDimension 1 scale=1400 1400.1 1400.2\n\n[Info 1]\nRegion Name=Au4f\nPass Energy=50\nExcitation Energy=1486.6\n\
        Energy Scale=Kinetic\nNumber of Sweeps=4\nStep Time=100\n\n[Data 1]\n1400.000  10  1\n1400.100  20  2\n1400.200  30  3\n";

    #[test]
    fn spectra_files_scienta_txt() {
        assert!(is_scienta_txt(SCIENTA) && !is_specs_xy(SCIENTA));
        let s = parse_scienta_txt(SCIENTA).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].name.as_str(), s[0].x_label.as_str()), ("Au4f", "Binding Energy"));
        assert!(close(&s[0].x, &[86.6, 86.5, 86.4]));
        assert!(close(&s[0].ys[0].1, &[11.0, 22.0, 33.0]));
        assert!(s[0].meta.contains(&kv("Pass Energy", "50")));
        assert!(!s[0].meta.iter().any(|(k, _)| k == "Dimension 1 scale"));
        let b = SCIENTA.replace("Energy Scale=Kinetic", "Energy Scale=Binding");
        assert!(close(&parse_scienta_txt(&b).unwrap()[0].x, &[1400.0, 1400.1, 1400.2]));
    }

    #[test]
    fn spectra_files_real_world_layouts() {
        // SPECS with "Separate Scan Data": scans of one region become series plus their mean;
        // an alignment region with an index column is not an energy axis.
        let specs = "# Created by: SpecsLab Prodigy\n#   Energy Axis: Binding Energy\n#   Separate Scan Data: yes\n\
            # Region: Align\n# Spectrum ID: 1\n# Kinetic Energy: 780\n# Cycle: 0\n# Cycle: 0, Curve: 0, Scan: 0\n# ColumnLabels: index counts/s\n0 5\n1 6\n\
            # Region: Fe2p\n# Spectrum ID: 2\n# Excitation Energy: 1486.6\n# Cycle: 0\n\
            # Cycle: 0, Curve: 0, Scan: 0\n# ColumnLabels: energy counts/s\n710 2\n709 4\n\
            # Cycle: 0, Curve: 0, Scan: 1\n# ColumnLabels: energy counts/s\n710 4\n709 8\n";
        let s = parse_specs_xy(specs).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].name.as_str(), s[0].x_label.as_str(), s[0].x_unit.as_str()), ("Align", "Index", ""));
        assert_eq!((s[1].name.as_str(), s[1].x_label.as_str()), ("Fe2p", "Binding Energy"));
        assert!(close(&s[1].x, &[710.0, 709.0]));
        let names: Vec<&str> = s[1].ys.iter().map(|y| y.0.as_str()).collect();
        assert_eq!(names, ["mean of 2 scans", "scan 0", "scan 1"]);
        assert!(close(&s[1].ys[0].1, &[3.0, 6.0]));
        // Two cycles of one region: one series per cycle (scans averaged).
        let loops = specs.replace("# Cycle: 0, Curve: 0, Scan: 1\n", "# Cycle: 1\n# Cycle: 1, Curve: 0, Scan: 0\n");
        let l = parse_specs_xy(&loops).unwrap();
        assert_eq!(l[1].ys.iter().map(|y| y.0.as_str()).collect::<Vec<_>>(), ["cycle 0", "cycle 1"]);
        assert!(close(&l[1].ys[1].1, &[4.0, 8.0]));
        // The previous region's Kinetic Energy key must not leak into Fe2p.
        assert!(!s[1].meta.iter().any(|(k, _)| k == "Kinetic Energy"));

        // Scienta sequence: the sum, then one series per iteration.
        let sc = SCIENTA.replace("Step Time=100", "Step Time=100\nDimension 2 name=Seq. Iteration[a.u.]\nDimension 2 scale=1.00000 2.00000");
        let y = &parse_scienta_txt(&sc).unwrap()[0].ys;
        assert_eq!(y.iter().map(|y| y.0.as_str()).collect::<Vec<_>>(), ["sum", "Seq. Iteration 1", "Seq. Iteration 2"]);
        assert!(close(&y[2].1, &[1.0, 2.0, 3.0]));

        // JCAMP ##XYDATA=(XY..XY) point pairs.
        let j = "##TITLE=t\n##JCAMP-DX=4.24\n##DATA TYPE=RAMAN SPECTRUM\n##XUNITS=1/CM\n##YUNITS=ARBITRARY UNITS\n##XYDATA=(XY..XY)\n100.5, 42.0\n102.5, 44.5\n##END=\n";
        let s = parse_jcamp(j).unwrap();
        assert_eq!(s[0].x_label, "Raman Shift");
        assert!(close(&s[0].x, &[100.5, 102.5]) && close(&s[0].ys[0].1, &[42.0, 44.5]));

        // Old-format SPC (0x4D): two sub-files, i32 with swapped 16-bit words.
        let mut b = vec![0u8; 224];
        b[0] = 0x04;
        b[1] = 0x4D;
        put(&mut b, 2, &32i16.to_le_bytes());
        put(&mut b, 4, &2f32.to_le_bytes());
        put(&mut b, 8, &100f32.to_le_bytes());
        put(&mut b, 12, &200f32.to_le_bytes());
        b[16] = 1;
        for (exp, vals) in [(32i8, [70000i32, -3]), (31, [4, 6])] {
            let mut sh = [0u8; 32];
            sh[1] = exp as u8;
            b.extend_from_slice(&sh);
            for v in vals {
                let w = v.to_le_bytes();
                b.extend_from_slice(&[w[2], w[3], w[0], w[1]]);
            }
        }
        let s = parse_spc(&b).unwrap();
        assert_eq!((s[0].x_label.as_str(), s[0].ys.len()), ("Wavenumber", 2));
        assert!(close(&s[0].x, &[100.0, 200.0]));
        assert!(close(&s[0].ys[0].1, &[70000.0, -3.0]) && close(&s[0].ys[1].1, &[2.0, 3.0]));
    }

    #[test]
    fn spectra_files_workbooks() {
        let wb = crate::data::import_spectrum_file("map", "WDF", &wdf_file(3, 2, 1)).unwrap().unwrap();
        assert_eq!(wb.len(), 1);
        assert_eq!(wb[0].columns.len(), 3);
        assert_eq!(wb[0].columns[0].title(), "Raman Shift (cm⁻¹)");
        assert_eq!(wb[0].xy(2), vec![(100.0, 30.0), (100.5, 40.0), (101.0, 50.0)]);
        assert_eq!(wb[0].laser_nm(), Some(532.0));
        let x = crate::data::import_spectrum_file("s", "xy", SPECS.as_bytes()).unwrap().unwrap();
        assert_eq!(x.len(), 2);
        assert_eq!(x[1].name, "s O1s");
        assert!(crate::data::import_spectrum_file("p", "txt", b"1 2\n3 4\n").is_none());
        assert!(crate::data::import_spectrum_file("p", "jdx", b"1 2\n").unwrap().is_err());
    }

    #[test]
    fn spectra_files_garbage_does_not_panic() {
        let mut seed = 0x2545F4914F6CDD1Du64;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let samples = [spe_v2(), wdf_file(3, 2, 1), spc_header(0x80, 0x80, 3, 0.0, 1.0, 1)];
        for s in &samples {
            for n in 0..s.len() {
                let _ = (parse_spc(&s[..n]), parse_wdf(&s[..n]), parse_spe(&s[..n]));
            }
            assert!(parse_spe(&s[..s.len().min(4099)]).is_err());
        }
        for len in [0usize, 1, 2, 100, 600, 5000] {
            for _ in 0..50 {
                let mut b: Vec<u8> = (0..len).map(|_| rnd() as u8).collect();
                let _ = parse_spc(&b);
                let _ = parse_spe(&b);
                if b.len() >= 4 {
                    b[..4].copy_from_slice(b"WDF1");
                    let _ = parse_wdf(&b);
                    b[1] = 0x4B;
                    let _ = parse_spc(&b);
                }
                let t: String = b.iter().map(|&c| (c % 96 + 32) as char).collect();
                let _ = (parse_jcamp(&format!("##TITLE=x\n##XYDATA=(X++(Y..Y))\n{t}")), parse_specs_xy(&t), parse_scienta_txt(&t));
            }
        }
        for t in [SPECS, SCIENTA] {
            for n in 0..t.len() {
                let _ = parse_text(&t[..n], false);
            }
        }
        assert!(parse_wdf(&wdf_file(3, 2, 1)[..530]).is_err());
        assert!(parse_spc(b"\x00\x4B").is_err());
    }
}
