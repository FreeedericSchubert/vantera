//! More AFM / SPM file formats for the AFM module, besides .gsf and text (afm.rs):
//! JPK image scans (.jpk, .jpk-qi-image: TIFF with JPK tags), Gwyddion's own files (.gwy, so
//! anything Gwyddion opens can be saved there and opened here) and Nanonis scans (.sxm).
//!
//! Layout facts follow Gwyddion's published readers (jpk.h / jpkscan.c, gwyfile.c, nanonis.c);
//! no code was taken from them. Every reader returns all channels of the file with the row at
//! the top of the image first, lengths in µm and heights in nm when the file says metres.

use super::afm::{grid_dims, Field};

/// One channel of a scan file.
#[derive(Clone, Debug)]
pub struct Scan {
    pub name: String,
    pub field: Field,
}

/// Recognises the file by its first bytes (the extension only breaks ties) and reads every channel.
pub fn read_scans(bytes: &[u8]) -> Result<Vec<Scan>, String> {
    if bytes.starts_with(b"Gwyddion Simple Field") {
        return super::afm::parse_gsf(bytes).map(|field| vec![Scan { name: "Height".into(), field }]);
    }
    if bytes.starts_with(b"GWYP") {
        return read_gwy(bytes);
    }
    if bytes.starts_with(b"GWYO") {
        return Err("this is an old (version 1) Gwyddion file; open it in Gwyddion and save it again as .gwy".into());
    }
    if bytes.starts_with(b":NANONIS_VERSION:") {
        return read_sxm(bytes);
    }
    if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        return if is_jpk_tiff(bytes) { read_jpk(bytes) } else { read_plain_tiff(bytes) };
    }
    if bytes.starts_with(b"\\*File list") || bytes.starts_with(b"\\*Force file list") || bytes.starts_with(b"?*File list") {
        return read_nanoscope(bytes);
    }
    if bytes.len() >= 384 && (bytes[..2] == [5, 0] || bytes[..2] == [0, 5]) {
        return read_ibw(bytes);
    }
    if bytes.starts_with(b"\x89HDF\r\n\x1a\n") {
        return read_ar_h5(bytes);
    }
    if bytes.starts_with(b"II+\0") || bytes.starts_with(b"MM\0+") {
        return Err("BigTIFF files are not read yet; save the scan as .gwy or .gsf in Gwyddion".into());
    }
    Err("not a recognised scan file (Bruker .spm, Gwyddion .gwy / .gsf, Asylum .ibw / .h5, JPK .jpk, Nanonis .sxm, TIFF)".into())
}

/// File extensions that are always instrument scan files (NanoScope also numbers its files
/// .001, .002, …).
pub fn is_scan_ext(ext: &str) -> bool {
    matches!(ext, "gsf" | "gwy" | "jpk" | "jpk-qi-image" | "sxm" | "spm" | "ibw" | "h5") || (!ext.is_empty() && ext.len() <= 3 && ext.bytes().all(|c| c.is_ascii_digit()))
}

/// Builds a field from SI values: lengths in metres become µm, heights in metres become nm.
fn si_field(nx: usize, ny: usize, xreal: f64, mut z: Vec<f64>, z_unit: &str, xy_unit: &str) -> Field {
    let mut f = Field::new(nx, ny, vec![]);
    let z_unit = z_unit.trim();
    if z_unit == "m" {
        z.iter_mut().for_each(|v| *v *= 1e9);
        f.z_unit = "nm".into();
    } else {
        f.z_unit = z_unit.to_string();
    }
    f.z = z;
    if xreal.is_finite() && xreal > 0.0 && nx > 0 {
        if xy_unit == "m" {
            f.dx = xreal * 1e6 / nx as f64;
            f.xy_unit = "µm".into();
        } else {
            f.dx = xreal / nx as f64;
            f.xy_unit = xy_unit.to_string();
        }
    }
    f
}

// ---------------------------------------------------------------- TIFF / JPK

#[derive(Clone, Debug)]
enum TagVal {
    Ints(Vec<i64>),
    Floats(Vec<f64>),
    Text(String),
}

struct Tiff<'a> {
    b: &'a [u8],
    le: bool,
}

impl<'a> Tiff<'a> {
    fn u16(&self, o: usize) -> Option<u16> {
        let s = self.b.get(o..o + 2)?;
        Some(if self.le { u16::from_le_bytes([s[0], s[1]]) } else { u16::from_be_bytes([s[0], s[1]]) })
    }
    fn u32(&self, o: usize) -> Option<u32> {
        let s: [u8; 4] = self.b.get(o..o + 4)?.try_into().ok()?;
        Some(if self.le { u32::from_le_bytes(s) } else { u32::from_be_bytes(s) })
    }
    fn u64(&self, o: usize) -> Option<u64> {
        let s: [u8; 8] = self.b.get(o..o + 8)?.try_into().ok()?;
        Some(if self.le { u64::from_le_bytes(s) } else { u64::from_be_bytes(s) })
    }

    /// Every IFD as (tag, value) pairs.
    fn dirs(&self) -> Result<Vec<Vec<(u16, TagVal)>>, String> {
        let mut out = vec![];
        let mut off = self.u32(4).ok_or("the TIFF header is cut short")? as usize;
        let mut seen = std::collections::HashSet::new();
        // tag values decoded in total; a valid file never needs more than its own length
        let mut budget = self.b.len();
        while off != 0 && out.len() < 1000 && seen.insert(off) {
            let n = self.u16(off).ok_or("a TIFF directory lies outside the file")? as usize;
            let mut tags = vec![];
            for k in 0..n {
                let e = off + 2 + 12 * k;
                let (Some(tag), Some(typ), Some(count)) = (self.u16(e), self.u16(e + 2), self.u32(e + 4)) else {
                    return Err("a TIFF directory is cut short".into());
                };
                let count = count as usize;
                let size = match typ {
                    1 | 2 | 6 | 7 => 1,
                    3 | 8 => 2,
                    4 | 9 | 11 => 4,
                    5 | 10 | 12 | 16 | 17 => 8,
                    _ => continue,
                };
                let total = size * count;
                let at = if total <= 4 { e + 8 } else { self.u32(e + 8).unwrap_or(u32::MAX) as usize };
                if at.checked_add(total).is_none_or(|end| end > self.b.len()) {
                    continue;
                }
                budget = budget.checked_sub(count).ok_or("the TIFF tags hold more values than the file has bytes")?;
                let val = match typ {
                    2 => {
                        let s = &self.b[at..at + count];
                        let s = s.split(|&c| c == 0).next().unwrap_or(&[]);
                        TagVal::Text(String::from_utf8_lossy(s).to_string())
                    }
                    1 | 7 => TagVal::Ints(self.b[at..at + count].iter().map(|&v| v as i64).collect()),
                    6 => TagVal::Ints(self.b[at..at + count].iter().map(|&v| v as i8 as i64).collect()),
                    3 => TagVal::Ints((0..count).filter_map(|i| self.u16(at + 2 * i)).map(|v| v as i64).collect()),
                    8 => TagVal::Ints((0..count).filter_map(|i| self.u16(at + 2 * i)).map(|v| v as i16 as i64).collect()),
                    4 => TagVal::Ints((0..count).filter_map(|i| self.u32(at + 4 * i)).map(|v| v as i64).collect()),
                    9 => TagVal::Ints((0..count).filter_map(|i| self.u32(at + 4 * i)).map(|v| v as i32 as i64).collect()),
                    16 => TagVal::Ints((0..count).filter_map(|i| self.u64(at + 8 * i)).map(|v| v as i64).collect()),
                    17 => TagVal::Ints((0..count).filter_map(|i| self.u64(at + 8 * i)).map(|v| v as i64).collect()),
                    11 => TagVal::Floats((0..count).filter_map(|i| self.u32(at + 4 * i)).map(|v| f32::from_bits(v) as f64).collect()),
                    12 => TagVal::Floats((0..count).filter_map(|i| self.u64(at + 8 * i)).map(f64::from_bits).collect()),
                    5 | 10 => TagVal::Floats(
                        (0..count)
                            .filter_map(|i| {
                                let (a, b) = (self.u32(at + 8 * i)?, self.u32(at + 8 * i + 4)?);
                                Some(if typ == 5 { a as f64 / b as f64 } else { a as i32 as f64 / b as i32 as f64 })
                            })
                            .collect(),
                    ),
                    _ => continue,
                };
                tags.push((tag, val));
            }
            out.push(tags);
            off = self.u32(off + 2 + 12 * n).unwrap_or(0) as usize;
        }
        Ok(out)
    }
}

fn tag(d: &[(u16, TagVal)], t: u16) -> Option<&TagVal> {
    d.iter().find(|(k, _)| *k == t).map(|(_, v)| v)
}
fn tag_int(d: &[(u16, TagVal)], t: u16) -> Option<i64> {
    match tag(d, t)? {
        TagVal::Ints(v) => v.first().copied(),
        TagVal::Floats(v) => v.first().map(|f| *f as i64),
        TagVal::Text(s) => s.trim().parse().ok(),
    }
}
fn tag_ints(d: &[(u16, TagVal)], t: u16) -> Vec<i64> {
    match tag(d, t) {
        Some(TagVal::Ints(v)) => v.clone(),
        _ => vec![],
    }
}
fn tag_f64(d: &[(u16, TagVal)], t: u16) -> Option<f64> {
    match tag(d, t)? {
        TagVal::Floats(v) => v.first().copied(),
        TagVal::Ints(v) => v.first().map(|i| *i as f64),
        TagVal::Text(s) => s.trim().parse().ok(),
    }
}
fn tag_text(d: &[(u16, TagVal)], t: u16) -> Option<String> {
    match tag(d, t)? {
        TagVal::Text(s) => Some(s.clone()),
        _ => None,
    }
}

// JPK tags (Gwyddion's jpk.h)
const JPK_GRID_ULENGTH: u16 = 0x8042;
const JPK_GRID_VLENGTH: u16 = 0x8043;
const JPK_GRID_REFLECT: u16 = 0x8045;
const JPK_CHANNEL: u16 = 0x8050;
const JPK_CHANNEL_RETRACE: u16 = 0x8051;
const JPK_CHANNEL_FANCY: u16 = 0x8052;
const JPK_NR_SLOTS: u16 = 0x8080;
const JPK_DEFAULT_SLOT: u16 = 0x8081;
const fn jpk_slot(base: u16, n: u16) -> u16 {
    base + n * 0x30
}
const JPK_SLOT_NAME: u16 = 0x8090;
const JPK_ENCODER_UNIT: u16 = 0x80A2;
const JPK_SCALING_TYPE: u16 = 0x80A3;
const JPK_SCALING_MULTIPLY: u16 = 0x80A4;
const JPK_SCALING_OFFSET: u16 = 0x80A5;

/// The raw samples of one grayscale TIFF directory (uncompressed strips), as f64.
fn tiff_samples(t: &Tiff, d: &[(u16, TagVal)]) -> Result<(usize, usize, Vec<f64>), String> {
    let nx = tag_int(d, 256).ok_or("no image width")?;
    let ny = tag_int(d, 257).ok_or("no image height")?;
    let (nx, ny) = grid_dims(nx as f64, ny as f64)?;
    let bits = tag_int(d, 258).unwrap_or(1);
    let format = tag_int(d, 339).unwrap_or(1); // 1 unsigned, 2 signed, 3 float
    if tag_int(d, 259).unwrap_or(1) != 1 {
        return Err("compressed TIFF data is not read yet".into());
    }
    if tag_int(d, 277).unwrap_or(1) != 1 {
        return Err("not a single-channel image".into());
    }
    let offs = tag_ints(d, 273);
    let counts = tag_ints(d, 279);
    if offs.is_empty() {
        return Err("tiled TIFF data is not read yet".into());
    }
    let bytes_per = (bits / 8) as usize;
    if !matches!((bits, format), (8 | 16 | 32, 1 | 2) | (32 | 64, 3)) {
        return Err(format!("{bits}-bit samples of format {format} are not read"));
    }
    let need = nx * ny * bytes_per;
    if need > t.b.len() {
        return Err("the image data is cut short".into());
    }
    let mut raw = Vec::with_capacity(need);
    for (k, &o) in offs.iter().enumerate() {
        let len = counts.get(k).map(|&c| c as usize).unwrap_or(need - raw.len()).min(need - raw.len());
        let o = usize::try_from(o).map_err(|_| "the image data lies outside the file")?;
        let s = o.checked_add(len).and_then(|e| t.b.get(o..e)).ok_or("the image data lies outside the file")?;
        raw.extend_from_slice(s);
        if raw.len() >= need {
            break;
        }
    }
    if raw.len() < need {
        return Err("the image data is cut short".into());
    }
    let tt = Tiff { b: &raw, le: t.le };
    let z = (0..nx * ny)
        .map(|i| {
            let o = i * bytes_per;
            match (bits, format) {
                (8, 1) => raw[o] as f64,
                (8, _) => raw[o] as i8 as f64,
                (16, 1) => tt.u16(o).unwrap_or(0) as f64,
                (16, _) => tt.u16(o).unwrap_or(0) as i16 as f64,
                (32, 1) => tt.u32(o).unwrap_or(0) as f64,
                (32, 2) => tt.u32(o).unwrap_or(0) as i32 as f64,
                (32, _) => f32::from_bits(tt.u32(o).unwrap_or(0)) as f64,
                _ => f64::from_bits(tt.u64(o).unwrap_or(0)),
            }
        })
        .collect();
    Ok((nx, ny, z))
}

/// JPK image scan: IFD 0 holds the grid size (metres) and a thumbnail; every further 16- or
/// 32-bit grayscale IFD is a channel, scaled by its default calibration slot (value =
/// raw · multiply + offset, unit from the slot). Unless the grid is reflected, the first stored
/// row is the bottom of the image.
pub fn read_jpk(bytes: &[u8]) -> Result<Vec<Scan>, String> {
    let le = bytes.starts_with(b"II");
    let t = Tiff { b: bytes, le };
    let dirs = t.dirs()?;
    let first = dirs.first().ok_or("the TIFF file has no images")?;
    let (Some(ulen), Some(_vlen)) = (tag_f64(first, JPK_GRID_ULENGTH), tag_f64(first, JPK_GRID_VLENGTH)) else {
        return Err("a TIFF file without JPK scan size; open it as an optical image or convert it in Gwyddion".into());
    };
    let ulen = if ulen.abs() > 0.0 { ulen.abs() } else { 1.0 };
    let reflect = tag_int(first, JPK_GRID_REFLECT).unwrap_or(0) != 0;
    let mut out = vec![];
    let mut skipped = vec![];
    let mut budget = bytes.len(); // samples decoded in total (each takes at least 2 bytes of file)
    for d in dirs.iter() {
        let photometric = tag_int(d, 262).unwrap_or(-1);
        let bits = tag_int(d, 258).unwrap_or(0);
        if !matches!(photometric, 0 | 1) || !matches!(bits, 16 | 32) {
            continue; // the thumbnail and anything that isn't a data channel
        }
        let Some(name) = tag_text(d, JPK_CHANNEL_FANCY).or_else(|| tag_text(d, JPK_CHANNEL)) else { continue };
        let retrace = tag_int(d, JPK_CHANNEL_RETRACE).unwrap_or(0) != 0;
        let name = format!("{name}{}", if retrace { " (retrace)" } else { "" });
        let slots = tag_int(d, JPK_NR_SLOTS).unwrap_or(0).clamp(0, 64) as u16;
        let default = tag_text(d, JPK_DEFAULT_SLOT).unwrap_or_default();
        let (mut mult, mut off, mut unit, mut scaled) = (1.0, 0.0, String::new(), false);
        for i in 0..slots {
            if tag_text(d, jpk_slot(JPK_SLOT_NAME, i)).as_deref() == Some(default.as_str()) {
                if tag_text(d, jpk_slot(JPK_SCALING_TYPE, i)).as_deref() == Some("LinearScaling") {
                    mult = tag_f64(d, jpk_slot(JPK_SCALING_MULTIPLY, i)).unwrap_or(1.0);
                    off = tag_f64(d, jpk_slot(JPK_SCALING_OFFSET, i)).unwrap_or(0.0);
                    scaled = true;
                }
                unit = tag_text(d, jpk_slot(JPK_ENCODER_UNIT, i)).unwrap_or_default();
                break;
            }
        }
        match tiff_samples(&t, d) {
            Ok((nx, ny, raw)) => {
                budget = budget.checked_sub(nx * ny).ok_or("the JPK channels hold more data than the file")?;
                let mut z = Vec::with_capacity(nx * ny);
                for j in 0..ny {
                    let src = if reflect { j } else { ny - 1 - j };
                    z.extend(raw[src * nx..(src + 1) * nx].iter().map(|v| v * mult + off));
                }
                let unit = if unit.is_empty() || !scaled { "raw".to_string() } else { unit };
                out.push(Scan { name, field: si_field(nx, ny, ulen, z, &unit, "m") });
            }
            Err(e) => skipped.push(format!("{name}: {e}")),
        }
    }
    if out.is_empty() {
        return Err(if skipped.is_empty() { "no JPK data channels found".into() } else { skipped.join("; ") });
    }
    Ok(out)
}

/// True for a TIFF that carries a JPK scan size (so it opens as an AFM scan, not a photo).
pub fn is_jpk_tiff(bytes: &[u8]) -> bool {
    if !(bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*")) {
        return false;
    }
    let t = Tiff { b: bytes, le: bytes.starts_with(b"II") };
    t.dirs().ok().and_then(|d| d.into_iter().next()).is_some_and(|d| tag_f64(&d, JPK_GRID_ULENGTH).is_some())
}

// ---------------------------------------------------------------- Gwyddion .gwy

/// A deserialised Gwyddion object: its type name and named components.
#[derive(Debug, Clone)]
struct GwyObj {
    class: String,
    items: Vec<(String, GwyVal)>,
}

#[derive(Debug, Clone)]
enum GwyVal {
    Num(f64),
    Text(String),
    Obj(GwyObj),
    Nums(Vec<f64>),
    Other,
}

impl GwyObj {
    fn get(&self, k: &str) -> Option<&GwyVal> {
        self.items.iter().find(|(n, _)| n == k).map(|(_, v)| v)
    }
    fn num(&self, k: &str) -> Option<f64> {
        match self.get(k)? {
            GwyVal::Num(v) => Some(*v),
            _ => None,
        }
    }
    fn unit(&self, k: &str) -> String {
        match self.get(k) {
            Some(GwyVal::Obj(o)) => match o.get("unitstr") {
                Some(GwyVal::Text(s)) => s.clone(),
                _ => String::new(),
            },
            _ => String::new(),
        }
    }
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let s = self.b.get(self.p..self.p.checked_add(n).ok_or("bad size")?).ok_or("the .gwy file is cut short")?;
        self.p += n;
        Ok(s)
    }
    fn cstr(&mut self) -> Result<String, String> {
        let rest = self.b.get(self.p..).ok_or("the .gwy file is cut short")?;
        let n = rest.iter().position(|&c| c == 0).ok_or("a .gwy name has no end")?;
        let s = String::from_utf8_lossy(&rest[..n]).to_string();
        self.p += n + 1;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn object(&mut self, depth: usize) -> Result<GwyObj, String> {
        if depth > 64 {
            return Err("the .gwy file nests too deep".into());
        }
        let class = self.cstr()?;
        let size = self.u32()? as usize;
        let end = self.p.checked_add(size).filter(|&e| e <= self.b.len()).ok_or("the .gwy file is cut short")?;
        let mut items = vec![];
        while self.p < end {
            let name = self.cstr()?;
            let ty = self.take(1)?[0];
            let val = self.value(ty, depth)?;
            items.push((name, val));
        }
        self.p = end;
        Ok(GwyObj { class, items })
    }
    fn value(&mut self, ty: u8, depth: usize) -> Result<GwyVal, String> {
        Ok(match ty {
            b'b' | b'c' => GwyVal::Num(self.take(1)?[0] as f64),
            b'i' => GwyVal::Num(i32::from_le_bytes(self.take(4)?.try_into().unwrap()) as f64),
            b'q' => GwyVal::Num(i64::from_le_bytes(self.take(8)?.try_into().unwrap()) as f64),
            b'd' => GwyVal::Num(f64::from_le_bytes(self.take(8)?.try_into().unwrap())),
            b's' => GwyVal::Text(self.cstr()?),
            b'o' => GwyVal::Obj(self.object(depth + 1)?),
            b'C' => {
                let n = self.u32()? as usize;
                self.take(n)?;
                GwyVal::Other
            }
            b'I' | b'Q' => {
                let n = self.u32()? as usize;
                self.take(n * if ty == b'I' { 4 } else { 8 })?;
                GwyVal::Other
            }
            b'D' => {
                let n = self.u32()? as usize;
                let s = self.take(n.checked_mul(8).ok_or("bad size")?)?;
                GwyVal::Nums(s.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect())
            }
            b'S' => {
                let n = self.u32()? as usize;
                for _ in 0..n {
                    self.cstr()?;
                }
                GwyVal::Other
            }
            b'O' => {
                let n = self.u32()? as usize;
                for _ in 0..n {
                    self.object(depth + 1)?;
                }
                GwyVal::Other
            }
            _ => return Err(format!("unknown .gwy component type '{}'", ty as char)),
        })
    }
}

/// Gwyddion file (version 2, "GWYP"): a serialised GwyContainer, little-endian. Image channels
/// are GwyDataField objects under "/N/data" with titles at "/N/data/title".
pub fn read_gwy(bytes: &[u8]) -> Result<Vec<Scan>, String> {
    let mut r = Rd { b: bytes, p: 4 };
    let top = r.object(0)?;
    if top.class != "GwyContainer" {
        return Err("the .gwy file does not hold a container".into());
    }
    let mut chans: Vec<(usize, Scan)> = vec![];
    for (key, val) in &top.items {
        let Some(id) = key.strip_prefix('/').and_then(|k| k.strip_suffix("/data")).and_then(|k| k.parse::<usize>().ok()) else {
            continue;
        };
        let GwyVal::Obj(df) = val else { continue };
        if df.class != "GwyDataField" {
            continue;
        }
        let (Some(nx), Some(ny)) = (df.num("xres"), df.num("yres")) else { continue };
        let Ok((nx, ny)) = grid_dims(nx, ny) else { continue };
        let Some(GwyVal::Nums(z)) = df.get("data") else { continue };
        if z.len() < nx * ny {
            continue;
        }
        let title = match top.get(&format!("/{id}/data/title")) {
            Some(GwyVal::Text(s)) => s.clone(),
            _ => format!("Channel {id}"),
        };
        let xy = df.unit("si_unit_xy");
        let field = si_field(nx, ny, df.num("xreal").unwrap_or(0.0), z[..nx * ny].to_vec(), &df.unit("si_unit_z"), if xy.is_empty() { "m" } else { &xy });
        chans.push((id, Scan { name: title, field }));
    }
    chans.sort_by_key(|(id, _)| *id);
    if chans.is_empty() {
        return Err("the .gwy file has no image channels (curves, spectra and volume data are not read)".into());
    }
    Ok(chans.into_iter().map(|(_, s)| s).collect())
}

// ---------------------------------------------------------------- Nanonis .sxm

/// Nanonis scan: a text header of ":KEY:" lines with values on the lines below, ending with
/// ":SCANIT_END:", then 0x1A 0x04 and big-endian float32 data, channel after channel (forward,
/// then backward when the direction is "both"). Backward scans are mirrored left-right; with
/// SCAN_DIR "up" the first stored row is the bottom of the image.
pub fn read_sxm(bytes: &[u8]) -> Result<Vec<Scan>, String> {
    let mark = bytes.windows(2).position(|w| w == [0x1a, 0x04]).ok_or("the .sxm file has no data start mark")?;
    let head = String::from_utf8_lossy(&bytes[..mark]);
    let mut keys: Vec<(String, Vec<String>)> = vec![];
    for line in head.lines() {
        let l = line.trim();
        if l.len() > 2 && l.starts_with(':') && l.ends_with(':') {
            keys.push((l.trim_matches(':').to_string(), vec![]));
        } else if let Some(last) = keys.last_mut() {
            if !l.is_empty() {
                last.1.push(line.to_string());
            }
        }
    }
    let get = |k: &str| keys.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
    let nums = |k: &str| -> Vec<f64> { get(k).join(" ").split_whitespace().filter_map(|s| s.parse().ok()).collect() };
    let version = nums("NANONIS_VERSION").first().copied().unwrap_or(2.0);
    let px = nums("SCAN_PIXELS");
    if px.len() < 2 {
        return Err("the .sxm header has no SCAN_PIXELS".into());
    }
    let (mut nx, mut ny) = grid_dims(px[0], px[1])?;
    if version < 2.0 {
        std::mem::swap(&mut nx, &mut ny);
    }
    let range = nums("SCAN_RANGE");
    let xreal = range.first().copied().unwrap_or(0.0).abs();
    let up = get("SCAN_DIR").join(" ").trim() == "up";
    let bogus_time = get("ACQ_TIME").join(" ").trim() == "N/A" || get("SCAN_TIME").join(" ").trim_start().starts_with("NaN");
    // DATA_INFO: a header row, then Channel Name Unit Direction Calibration Offset
    let mut chans = vec![];
    for (k, line) in get("DATA_INFO").iter().enumerate() {
        let c: Vec<&str> = line.split('\t').map(str::trim).filter(|s| !s.is_empty()).collect();
        if k == 0 || c.len() < 4 {
            continue;
        }
        let dirs: &[bool] = match c[3] {
            "both" if !bogus_time => &[false, true],
            "backward" => &[true],
            _ => &[false],
        };
        for &back in dirs {
            chans.push((c[1].replace('_', " "), c[2].to_string(), back, c[3] == "both" && !bogus_time));
        }
    }
    if chans.is_empty() {
        return Err("the .sxm header has no DATA_INFO channels".into());
    }
    let mut p = mark + 2;
    let n = nx * ny;
    let mut out = vec![];
    for (name, unit, back, both) in chans {
        let s = bytes.get(p..p + 4 * n).ok_or("the .sxm data is cut short")?;
        p += 4 * n;
        let raw: Vec<f64> = s.chunks_exact(4).map(|c| f32::from_be_bytes(c.try_into().unwrap()) as f64).collect();
        let mut z = vec![f64::NAN; n];
        for j in 0..ny {
            let dst_row = if up { ny - 1 - j } else { j };
            for i in 0..nx {
                let dst_col = if back { nx - 1 - i } else { i };
                z[dst_row * nx + dst_col] = raw[j * nx + i];
            }
        }
        let label = if both { format!("{name} ({})", if back { "backward" } else { "forward" }) } else { name };
        out.push(Scan { name: label, field: si_field(nx, ny, xreal, z, &unit, "m") });
    }
    Ok(out)
}

/// The channel to open by default: the first height / topography one, else the first.
pub fn default_pick(scans: &[Scan]) -> Vec<bool> {
    let is_height = |s: &Scan| {
        let n = s.name.to_lowercase();
        (n.contains("height") || n.contains("topograph") || n == "z" || n.starts_with("z ")) && !n.contains("retrace") && !n.contains("backward")
    };
    let first = scans.iter().position(is_height).unwrap_or(0);
    (0..scans.len()).map(|i| i == first).collect()
}

// ---------------------------------------------------------------- Asylum .h5

/// Asylum Research HDF5 image files ("ARFormat", written by the Jupiter / Cypher software
/// AR 7+). Images are `/DataSet/Resolution 0/Frame 0/<channel>/Image`; units and the scan
/// window come from `/DataSetInfo/Global/Channels/<channel>/ImageDims` (`DataUnits`,
/// `DimScaling` = [y0, y1, x0, x1] in `DimUnits`). Only the first frame is read. As in .ibw,
/// the first stored row is the bottom of the image.
pub fn read_ar_h5(bytes: &[u8]) -> Result<Vec<Scan>, String> {
    use hdf5_reader::Hdf5File;
    let f = Hdf5File::from_bytes(bytes).map_err(|e| format!("couldn't read the HDF5 file: {e}"))?;
    let root = f.root_group().map_err(|e| e.to_string())?;
    let format = root.attribute("ARFormat").ok().and_then(|a| a.read_string().ok()).unwrap_or_default();
    if format.is_empty() {
        return read_generic_h5(&f);
    }
    if format != "Image" {
        return Err(format!("Asylum \"{format}\" files are not read (only images)"));
    }
    let frame = "/DataSet/Resolution 0/Frame 0";
    let mut names = f.group("/DataSetInfo").ok().and_then(|g| g.attribute("ChannelNames").ok()).and_then(|a| a.read_strings().ok()).unwrap_or_default();
    if names.is_empty() {
        names = f.group(frame).map_err(|e| format!("no image frame in the file: {e}"))?.member_names().map_err(|e| e.to_string())?.0;
    }
    let scan_size = f
        .group("/DataSetInfo/Global/Parameters/Scan")
        .ok()
        .and_then(|g| g.attribute("ScanSizeX").ok())
        .and_then(|a| a.read_as_f64().ok().or_else(|| a.read_1d::<f64>().ok().and_then(|v| v.first().copied())));
    let mut out = vec![];
    for ch in names {
        let ds = f.dataset(&format!("{frame}/{ch}/Image")).map_err(|e| format!("channel {ch}: {e}"))?;
        let shape = ds.shape().to_vec();
        if shape.len() != 2 || shape[0] == 0 || shape[1] == 0 {
            return Err(format!("channel {ch}: expected a 2-D image, found shape {shape:?}"));
        }
        let (ny, nx) = (shape[0] as usize, shape[1] as usize);
        grid_dims(nx as f64, ny as f64).map_err(|e| format!("channel {ch}: {e}"))?;
        let vals: Vec<f64> = match ds.read_array::<f32>() {
            Ok(a) => a.iter().map(|&v| v as f64).collect(),
            Err(_) => ds.read_array::<f64>().map_err(|e| format!("channel {ch}: {e}"))?.iter().copied().collect(),
        };
        if vals.len() != nx * ny {
            return Err(format!("channel {ch}: {} values for a {nx}×{ny} image", vals.len()));
        }
        let dims = f.group(&format!("/DataSetInfo/Global/Channels/{ch}/ImageDims")).ok();
        let attr_str = |k: &str| dims.as_ref().and_then(|g| g.attribute(k).ok()).and_then(|a| a.read_string().ok());
        let unit = match attr_str("DataUnits").unwrap_or_default().trim() {
            "°" | "deg" | "degree" | "degrees" => "deg".to_string(),
            u => u.to_string(),
        };
        let xy_unit = dims.as_ref().and_then(|g| g.attribute("DimUnits").ok()).and_then(|a| a.read_strings().ok()).and_then(|v| v.last().cloned()).unwrap_or_else(|| "m".into());
        let scaling = dims.as_ref().and_then(|g| g.attribute("DimScaling").ok()).and_then(|a| a.read_1d::<f64>().ok());
        let xreal = match scaling.as_deref() {
            Some([_, _, x0, x1]) => (x1 - x0).abs(),
            _ => scan_size.unwrap_or(f64::NAN),
        };
        let (zq, zbase) = si_prefix(&unit);
        let mut z = Vec::with_capacity(nx * ny);
        for j in 0..ny {
            let row = ny - 1 - j;
            z.extend(vals[row * nx..(row + 1) * nx].iter().map(|v| v * zq));
        }
        let (base, dir) = ch.split_once(':').map(|(a, b)| (a.to_string(), b.to_lowercase())).unwrap_or((ch.clone(), String::new()));
        let name = if dir.is_empty() { base } else { format!("{base} ({dir})") };
        out.push(Scan { name, field: si_field(nx, ny, xreal, z, &zbase, xy_unit.trim()) });
    }
    if out.is_empty() {
        return Err("the Asylum file holds no image channels".into());
    }
    Ok(out)
}

/// Any other HDF5 file: every 2-D numeric dataset (at least 8×8) becomes a channel, named by
/// its path. Values as stored; the unit comes from a `unit`/`units`/`DataUnits` attribute when
/// there is one (metres become nm). No pixel size is in a general file, so x/y stay in pixels.
fn read_generic_h5(f: &hdf5_reader::Hdf5File) -> Result<Vec<Scan>, String> {
    let mut paths = vec![];
    let mut todo = vec![String::new()];
    while let Some(g) = todo.pop() {
        if paths.len() > 64 {
            break;
        }
        let grp = if g.is_empty() { f.root_group() } else { f.group(&g) };
        let Ok(grp) = grp else { continue };
        let Ok((groups, sets)) = grp.member_names() else { continue };
        for n in sets {
            paths.push(format!("{g}/{n}"));
        }
        for n in groups.into_iter().rev() {
            todo.push(format!("{g}/{n}"));
        }
    }
    let mut out = vec![];
    for path in paths {
        let Ok(ds) = f.dataset(&path) else { continue };
        let shape = ds.shape().to_vec();
        if shape.len() != 2 || shape[0] < 8 || shape[1] < 8 {
            continue;
        }
        let (ny, nx) = (shape[0] as usize, shape[1] as usize);
        if grid_dims(nx as f64, ny as f64).is_err() {
            continue;
        }
        let vals: Option<Vec<f64>> = ds
            .read_array::<f64>()
            .map(|a| a.iter().copied().collect())
            .or_else(|_| ds.read_array::<f32>().map(|a| a.iter().map(|&v| v as f64).collect()))
            .or_else(|_| ds.read_array::<i32>().map(|a| a.iter().map(|&v| v as f64).collect()))
            .or_else(|_| ds.read_array::<i16>().map(|a| a.iter().map(|&v| v as f64).collect()))
            .or_else(|_| ds.read_array::<u16>().map(|a| a.iter().map(|&v| v as f64).collect()))
            .ok();
        let Some(vals) = vals.filter(|v| v.len() == nx * ny) else { continue };
        let unit = ["unit", "units", "Unit", "Units", "DataUnits"]
            .iter()
            .find_map(|k| ds.attribute(k).ok().and_then(|a| a.read_string().ok()))
            .unwrap_or_default();
        let (zq, zbase) = si_prefix(&unit);
        let z: Vec<f64> = vals.iter().map(|v| v * zq).collect();
        let mut field = si_field(nx, ny, nx as f64, z, &zbase, "px");
        field.dx = 1.0;
        field.xy_unit = "px".into();
        if unit.is_empty() {
            field.z_unit = "raw".into();
        }
        out.push(Scan { name: path.trim_start_matches('/').to_string(), field });
    }
    if out.is_empty() {
        return Err("the HDF5 file holds no 2-D image data (and is not an Asylum Research scan)".into());
    }
    Ok(out)
}

// ---------------------------------------------------------------- plain TIFF

/// Any other TIFF: each grayscale page with one sample per pixel, values as stored (no unit, no
/// pixel size: the file doesn't carry them). Compressed, tiled and colour TIFFs give an error so
/// the caller can fall back to reading them as a picture.
pub fn read_plain_tiff(bytes: &[u8]) -> Result<Vec<Scan>, String> {
    let t = Tiff { b: bytes, le: bytes.starts_with(b"II") };
    let dirs = t.dirs()?;
    let many = dirs.len() > 1;
    let (mut out, mut errs) = (vec![], vec![]);
    for (k, d) in dirs.iter().enumerate() {
        if !matches!(tag_int(d, 262).unwrap_or(1), 0 | 1) {
            errs.push(format!("page {}: colour image", k + 1));
            continue;
        }
        match tiff_samples(&t, d) {
            Ok((nx, ny, z)) => {
                let mut f = Field::new(nx, ny, z);
                f.z_unit = "raw".into();
                out.push(Scan { name: if many { format!("page {}", k + 1) } else { String::new() }, field: f });
            }
            Err(e) => errs.push(format!("page {}: {e}", k + 1)),
        }
    }
    if out.is_empty() {
        return Err(if errs.is_empty() { "the TIFF file has no images".into() } else { errs.join("; ") });
    }
    Ok(out)
}

/// True for a TIFF whose first page holds one 16-bit or wider sample per pixel: raw data rather
/// than a photo, so it opens as an AFM height map.
pub fn is_height_tiff(bytes: &[u8]) -> bool {
    if !(bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*")) {
        return false;
    }
    let t = Tiff { b: bytes, le: bytes.starts_with(b"II") };
    t.dirs().ok().and_then(|d| d.into_iter().next()).is_some_and(|d| {
        tag_int(&d, 277).unwrap_or(1) == 1 && tag_int(&d, 258).unwrap_or(1) >= 16 && matches!(tag_int(&d, 262).unwrap_or(1), 0 | 1)
    })
}

// ---------------------------------------------------------------- SI unit prefixes

/// Splits a unit like "nm", "~m", "µm" or "um" into its factor and base unit.
fn si_prefix(u: &str) -> (f64, String) {
    let u = u.trim();
    let mut ch = u.chars();
    let Some(c) = ch.next() else { return (1.0, String::new()) };
    let rest: String = ch.collect();
    if rest.is_empty() {
        return (1.0, u.to_string());
    }
    let f = match c {
        'p' => 1e-12,
        'n' => 1e-9,
        'u' | 'µ' | 'μ' | '~' | 'º' => 1e-6,
        'm' => 1e-3,
        'k' => 1e3,
        _ => return (1.0, u.to_string()),
    };
    (f, rest)
}

// ---------------------------------------------------------------- Bruker / Veeco NanoScope

/// One header section of a NanoScope file: its name and "key: value" lines (keys lower case).
struct NsSection {
    name: String,
    keys: Vec<(String, String)>,
}

impl NsSection {
    fn get(&self, k: &str) -> Option<&str> {
        let k = k.to_lowercase();
        self.keys.iter().find(|(a, _)| *a == k).map(|(_, v)| v.as_str())
    }
    fn num(&self, k: &str) -> Option<f64> {
        self.get(k)?.split_whitespace().next()?.parse().ok()
    }
}

/// A NanoScope "@" value: `V [soft scale] (hard scale units/LSB) hard value units`.
struct NsValue {
    soft: Option<String>,
    value: f64,
    units: String,
    text: String,
}

fn ns_value(s: &str) -> NsValue {
    let mut s = s.trim();
    if matches!(s.as_bytes(), [b'V' | b'S' | b'C', b' ', ..]) {
        s = s[1..].trim_start();
    }
    let mut soft = None;
    if let Some(r) = s.strip_prefix('[') {
        if let Some(e) = r.find(']') {
            soft = Some(r[..e].trim().to_string()).filter(|x| !x.is_empty());
            s = r[e + 1..].trim_start();
        }
    }
    if s.starts_with('(') {
        let mut depth = 0;
        for (i, c) in s.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        s = s[i + 1..].trim_start();
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    let text = s.trim_matches('"').to_string();
    let mut it = s.split_whitespace();
    let value = it.next().and_then(|v| v.parse().ok()).unwrap_or(f64::NAN);
    let units = it.next().unwrap_or("").to_string();
    NsValue { soft, value, units, text }
}

/// Bruker / Veeco NanoScope image files (.spm, .001, …): a text header of sections up to
/// "\*File list end", then little-endian 16-bit (32-bit from version 9.2) samples. Value =
/// raw / 256^(Bytes/pixel) · Z scale · sensitivity; the first stored row is the bottom of the
/// image. Force curves and force volumes are not read.
pub fn read_nanoscope(bytes: &[u8]) -> Result<Vec<Scan>, String> {
    if bytes.starts_with(b"\\*Force file list") {
        return Err("this is a NanoScope force-curve file; only images are read".into());
    }
    if bytes.starts_with(b"?*File list") {
        return Err("text-mode NanoScope files are not read; save the scan as .gwy or .gsf in Gwyddion".into());
    }
    let end = bytes.windows(15).position(|w| w == b"\\*File list end").ok_or("the NanoScope header has no end")?;
    let head: String = bytes[..end].iter().map(|&b| b as char).collect(); // Latin-1
    let mut secs: Vec<NsSection> = vec![];
    for line in head.split(['\r', '\n']).filter(|l| !l.is_empty()) {
        let Some(l) = line.strip_prefix('\\') else { continue };
        if let Some(name) = l.strip_prefix('*') {
            secs.push(NsSection { name: name.trim().to_string(), keys: vec![] });
            continue;
        }
        let skip = if l.len() > 3 && l.as_bytes()[0] == b'@' && l.as_bytes()[1].is_ascii_digit() && l.as_bytes()[2] == b':' { 3 } else { 0 };
        if let (Some(sec), Some(c)) = (secs.last_mut(), l[skip..].find(": ").or_else(|| l[skip..].strip_suffix(':').map(|x| x.len()))) {
            let (k, v) = l.split_at(skip + c);
            sec.keys.push((k.trim().to_lowercase(), v[1..].trim().to_string()));
        }
    }
    let find = |names: &[&str]| secs.iter().find(|s| names.iter().any(|n| s.name.eq_ignore_ascii_case(n)));
    let version = find(&["File list"]).and_then(|s| s.get("Version")).and_then(|v| i64::from_str_radix(v.trim().trim_start_matches("0x"), 16).ok()).unwrap_or(0);
    let bpp = if version >= 0x0920_0000 { 4 } else { 2 };
    let scanner = find(&["Scanner list", "Microscope list"]);
    let scanlist = find(&["Ciao scan list", "Afm list", "Stm list", "NC Afm list"]);
    let mut out = vec![];
    let mut errs = vec![];
    for s in secs.iter().filter(|s| ["AFM image list", "Ciao image list", "STM image list", "NCAFM image list", "Image list"].iter().any(|n| s.name.eq_ignore_ascii_case(n))) {
        let name = s
            .get("@2:Image Data")
            .or_else(|| s.get("@3:Image Data"))
            .map(|v| {
                let v = ns_value(v);
                v.soft.unwrap_or(v.text)
            })
            .or_else(|| s.get("Image data").map(|v| v.to_string()))
            .unwrap_or_else(|| "channel".into());
        let retrace = s.get("Line Direction").is_some_and(|d| d.eq_ignore_ascii_case("Retrace"));
        let name = format!("{name}{}", if retrace { " (retrace)" } else { "" });
        match ns_channel(bytes, s, scanner, scanlist, bpp) {
            Ok(f) => out.push(Scan { name, field: f }),
            Err(e) => errs.push(format!("{name}: {e}")),
        }
    }
    if out.is_empty() {
        return Err(if errs.is_empty() { "no image channels in this NanoScope file".into() } else { errs.join("; ") });
    }
    Ok(out)
}

fn ns_channel(bytes: &[u8], s: &NsSection, scanner: Option<&NsSection>, scanlist: Option<&NsSection>, bpp: usize) -> Result<Field, String> {
    let (nx, ny) = grid_dims(s.num("Samps/line").ok_or("no Samps/line")?, s.num("Number of lines").ok_or("no Number of lines")?)?;
    let qbpp = s.num("Bytes/pixel").unwrap_or(2.0) as i32;
    let off = s.num("Data offset").ok_or("no Data offset")?;
    if !(off >= 0.0 && off < bytes.len() as f64) {
        return Err("the image size does not match the data in the file".into());
    }
    let off = off as usize;
    let len = s.num("Data length").unwrap_or((bpp * nx * ny) as f64);
    if !(len >= (bpp * nx * ny) as f64) || off + bpp * nx * ny > bytes.len() {
        return Err("the image size does not match the data in the file".into());
    }
    // scan size: "10 10 um" or "10 um"
    let ss = s.get("Scan size").or_else(|| scanlist.and_then(|l| l.get("Scan size"))).ok_or("no Scan size")?;
    let parts: Vec<&str> = ss.split_whitespace().collect();
    let xreal: f64 = parts.first().and_then(|v| v.parse().ok()).ok_or("cannot read Scan size")?;
    let xyu = parts.iter().rev().find(|p| p.parse::<f64>().is_err()).copied().unwrap_or("nm");
    let (xq, xbase) = si_prefix(xyu);
    // z scale
    let (scale, zunit) = if let Some(v) = s.get("@2:Z scale") {
        let v = ns_value(v);
        match v.soft.as_ref().and_then(|soft| {
            let key = format!("@{soft}");
            scanner.and_then(|l| l.get(&key)).or_else(|| scanlist.and_then(|l| l.get(&key))).map(|x| (soft, ns_value(x)))
        }) {
            Some((soft, sens)) => {
                let num = sens.units.split('/').next().unwrap_or("");
                if num.is_empty() {
                    (v.value * sens.value, if soft == "Sens. Phase" { "deg".to_string() } else { "V".to_string() })
                } else {
                    let (q, base) = si_prefix(num);
                    (v.value * sens.value * q, base)
                }
            }
            None => {
                let (q, base) = si_prefix(&v.units);
                (v.value * q, base)
            }
        }
    } else if let Some(v) = s.get("Z scale") {
        let v = ns_value(v);
        let (q, base) = si_prefix(&v.units);
        (v.value * q, base)
    } else {
        return Err("no Z scale".into());
    };
    let k = scale / 256f64.powi(qbpp);
    let mut z = Vec::with_capacity(nx * ny);
    for j in 0..ny {
        let row = ny - 1 - j; // stored bottom row first
        for i in 0..nx {
            let o = off + bpp * (row * nx + i);
            let raw = if bpp == 4 {
                i32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]) as f64
            } else {
                i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64
            };
            z.push(raw * k);
        }
    }
    Ok(si_field(nx, ny, xreal * xq, z, &zunit, &xbase))
}

// ---------------------------------------------------------------- Igor binary wave (Asylum Research)

/// The text note of an Igor wave v5: instrument settings as "key: value" lines.
pub fn ibw_note(bytes: &[u8]) -> Result<String, String> {
    let bad = || "not an Igor binary wave version 5".to_string();
    let le = *bytes.first().ok_or_else(bad)? != 0;
    let u32_at = |o: usize| -> Option<usize> {
        let b: [u8; 4] = bytes.get(o..o + 4)?.try_into().ok()?;
        Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as usize)
    };
    if bytes.get(..2) != Some(if le { &[5, 0] } else { &[0, 5] }) {
        return Err(bad());
    }
    let (Some(wfm), Some(formula), Some(note)) = (u32_at(4), u32_at(8), u32_at(12)) else { return Err(bad()) };
    let p = wfm.checked_add(64).and_then(|v| v.checked_add(formula)).ok_or_else(bad)?;
    let b = p.checked_add(note).and_then(|e| bytes.get(p..e)).ok_or_else(bad)?;
    Ok(b.iter().map(|&c| c as char).collect())
}

/// Igor Pro binary wave version 5 (.ibw), as Asylum Research MFP-3D / Cypher save images: one
/// wave of x × y × channels, channel names from the third dimension's labels, units from the
/// wave note ("<name>Unit") or the name. The first stored row is the bottom of the image.
pub fn read_ibw(bytes: &[u8]) -> Result<Vec<Scan>, String> {
    if bytes.len() < 384 {
        return Err("the file is too short for an Igor wave".into());
    }
    let le = bytes[0] != 0;
    let u16_at = |o: usize| if le { u16::from_le_bytes([bytes[o], bytes[o + 1]]) } else { u16::from_be_bytes([bytes[o], bytes[o + 1]]) };
    let u32_at = |o: usize| {
        let b = [bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]];
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    };
    let f64_at = |o: usize| {
        let mut b = [0u8; 8];
        b.copy_from_slice(&bytes[o..o + 8]);
        if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }
    };
    let version = u16_at(0);
    if version != 5 {
        return Err(format!("Igor wave version {version}; only version 5 (2-D images) is read"));
    }
    let sum = (0..192).fold(0u32, |a, i| a.wrapping_add(u16_at(2 * i) as u32)) & 0xffff;
    if sum != 0 {
        return Err("the Igor wave header checksum is wrong".into());
    }
    let wfm = u32_at(4) as usize;
    let formula = u32_at(8) as usize;
    let note = u32_at(12) as usize;
    let data_e = u32_at(16) as usize;
    let dim_e: Vec<usize> = (0..4).map(|i| u32_at(20 + 4 * i) as usize).collect();
    let dim_lab: Vec<usize> = (0..4).map(|i| u32_at(36 + 4 * i) as usize).collect();
    let w = 64; // wave header
    let npts = u32_at(w + 12) as usize;
    let typ = u16_at(w + 16);
    let ndim: Vec<usize> = (0..4).map(|i| u32_at(w + 68 + 4 * i) as usize).collect();
    let sfa: Vec<f64> = (0..4).map(|i| f64_at(w + 84 + 8 * i)).collect();
    let cstr = |o: usize, n: usize| -> String {
        let s = &bytes[o..o + n];
        String::from_utf8_lossy(s.split(|&c| c == 0).next().unwrap_or(&[])).trim().to_string()
    };
    let data_units = cstr(w + 148, 4);
    let x_units = cstr(w + 152, 4);
    let (nx, ny) = (ndim[0], ndim[1]);
    let nch = ndim[2].max(1);
    if nx == 0 || ny == 0 || ndim[3] != 0 {
        return Err("only 2-D image waves are read (force curves are not)".into());
    }
    let size = match typ {
        0x02 | 0x20 | 0x60 => 4,
        0x04 => 8,
        0x10 | 0x50 => 2,
        0x08 | 0x48 => 1,
        _ => return Err(format!("Igor data type {typ:#x} is not read")),
    };
    if nx.checked_mul(ny).and_then(|v| v.checked_mul(nch)) != Some(npts) || grid_dims(nx as f64, ny as f64).is_err() || 384 + npts * size > bytes.len() || wfm < 320 {
        return Err("the wave size does not match the data in the file".into());
    }
    // after the data: formula, note, extended units, dimension labels
    let mut p = 384 + (wfm - 320);
    p += formula;
    let note_txt = bytes.get(p..p + note).map(|b| b.iter().map(|&c| c as char).collect::<String>()).unwrap_or_default();
    p += note + data_e + dim_e.iter().sum::<usize>() + dim_lab[0] + dim_lab[1];
    let labels: Vec<String> = (0..dim_lab[2] / 32).filter_map(|i| bytes.get(p + 32 * i..p + 32 * i + 32)).map(|b| String::from_utf8_lossy(b.split(|&c| c == 0).next().unwrap_or(&[])).to_string()).collect();
    let note_get = |k: &str| {
        note_txt.split(['\r', '\n']).find_map(|l| {
            let (a, b) = l.split_once(':')?;
            a.trim().eq_ignore_ascii_case(k).then(|| b.trim().to_string())
        })
    };
    let asylum = bytes.ends_with(b"MFP3D") || bytes.ends_with(b"Force") || !note_txt.is_empty();
    let (xq, xbase) = si_prefix(&x_units);
    let xreal = sfa[0] * nx as f64 * xq;
    let mut out = vec![];
    for c in 0..nch {
        let title = labels.get(c + 1).cloned().filter(|t| !t.is_empty()).unwrap_or_else(|| if nch > 1 { format!("channel {}", c + 1) } else { "Height".into() });
        let base = title.trim_end_matches("Retrace").trim_end_matches("Trace").to_string();
        let unit = if asylum {
            note_get(&format!("{base}Unit")).unwrap_or_else(|| {
                let b = base.trim_start_matches("DAC");
                if ["Height", "ZSensor", "Deflection", "Amplitude"].iter().any(|p| b.starts_with(p)) {
                    "m".into()
                } else if b.starts_with("Phase") {
                    "deg".into()
                } else if b.starts_with("Current") {
                    "A".into()
                } else if b.starts_with("Frequency") {
                    "Hz".into()
                } else {
                    "V".into()
                }
            })
        } else {
            data_units.clone()
        };
        let (zq, zbase) = si_prefix(&unit);
        let start = 384 + c * nx * ny * size;
        let val = |i: usize| -> f64 {
            let o = start + i * size;
            let b = &bytes[o..o + size];
            match (typ, le) {
                (0x02, _) => f32::from_bits(u32_at(o)) as f64,
                (0x04, _) => f64_at(o),
                (0x20, _) => u32_at(o) as i32 as f64,
                (0x60, _) => u32_at(o) as f64,
                (0x10, _) => u16_at(o) as i16 as f64,
                (0x50, _) => u16_at(o) as f64,
                (0x08, _) => b[0] as i8 as f64,
                _ => b[0] as f64,
            }
        };
        let mut z = Vec::with_capacity(nx * ny);
        for j in 0..ny {
            let row = ny - 1 - j;
            z.extend((0..nx).map(|i| val(row * nx + i) * zq));
        }
        let title = if title.ends_with("Retrace") { format!("{base} (retrace)") } else { base };
        out.push(Scan { name: title, field: si_field(nx, ny, xreal, z, &zbase, &xbase) });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {

    /// Reads synthetic HDF5 files made by target/tmp/make_h5.py (h5py), when VANTERA_H5_DIR points there.
    #[test]
    fn h5_files_from_h5py() {
        let Ok(dir) = std::env::var("VANTERA_H5_DIR") else { return };
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            let r = read_scans(&std::fs::read(&p).unwrap());
            match &r {
                Ok(v) => {
                    for s in v {
                        let f = &s.field;
                        let (lo, hi) = f.range();
                        println!("{}: {} {}x{} dx={} {} z {}..{} {}", p.display(), s.name, f.nx, f.ny, f.dx, f.xy_unit, lo, hi, f.z_unit);
                    }
                }
                Err(e) => println!("{}: ERROR {e}", p.display()),
            }
            assert!(r.is_ok(), "{}", p.display());
        }
    }

    use super::*;

    // ---- small writers for synthetic test files (layouts as described above)
    fn ifd_entry(out: &mut Vec<u8>, tag: u16, typ: u16, count: u32, val: [u8; 4]) {
        out.extend(tag.to_le_bytes());
        out.extend(typ.to_le_bytes());
        out.extend(count.to_le_bytes());
        out.extend(val);
    }

    /// A little-endian JPK-like TIFF: IFD0 with the grid (doubles), IFD1 a 32-bit signed channel.
    fn jpk_file(nx: u32, ny: u32, raw: &[i32], mult: f64, off: f64) -> Vec<u8> {
        let mut b = b"II*\0".to_vec();
        b.extend(8u32.to_le_bytes());
        // extra data area after the two IFDs
        let n0 = 3u16;
        let n1 = 17u16;
        let ifd0 = 8usize;
        let ifd1 = ifd0 + 2 + 12 * n0 as usize + 4;
        let extra = ifd1 + 2 + 12 * n1 as usize + 4;
        let mut ex: Vec<u8> = vec![];
        let mut put = |bytes: &[u8]| -> u32 {
            let at = extra + ex.len();
            ex.extend_from_slice(bytes);
            at as u32
        };
        let ul = put(&20e-6f64.to_le_bytes());
        let vl = put(&20e-6f64.to_le_bytes());
        let name = put(b"Height (measured)\0");
        let slot = put(b"nominal\0");
        let s1 = put(b"nominal\0");
        let lin = put(b"LinearScaling\0");
        let m = put(&mult.to_le_bytes());
        let o = put(&off.to_le_bytes());
        let data: Vec<u8> = raw.iter().flat_map(|v| v.to_le_bytes()).collect();
        let d = put(&data);
        b.extend(n0.to_le_bytes());
        ifd_entry(&mut b, JPK_GRID_ULENGTH, 12, 1, ul.to_le_bytes());
        ifd_entry(&mut b, JPK_GRID_VLENGTH, 12, 1, vl.to_le_bytes());
        ifd_entry(&mut b, 262, 3, 1, [2, 0, 0, 0]); // the RGB thumbnail stand-in
        b.extend((ifd1 as u32).to_le_bytes());
        b.extend(n1.to_le_bytes());
        ifd_entry(&mut b, 256, 4, 1, nx.to_le_bytes());
        ifd_entry(&mut b, 257, 4, 1, ny.to_le_bytes());
        ifd_entry(&mut b, 258, 3, 1, [32, 0, 0, 0]);
        ifd_entry(&mut b, 259, 3, 1, [1, 0, 0, 0]);
        ifd_entry(&mut b, 262, 3, 1, [1, 0, 0, 0]);
        ifd_entry(&mut b, 273, 4, 1, d.to_le_bytes());
        ifd_entry(&mut b, 279, 4, 1, (data.len() as u32).to_le_bytes());
        ifd_entry(&mut b, 339, 3, 1, [2, 0, 0, 0]);
        ifd_entry(&mut b, JPK_CHANNEL_FANCY, 2, 18, name.to_le_bytes());
        ifd_entry(&mut b, JPK_NR_SLOTS, 4, 1, 2u32.to_le_bytes());
        ifd_entry(&mut b, JPK_DEFAULT_SLOT, 2, 8, slot.to_le_bytes());
        ifd_entry(&mut b, jpk_slot(JPK_SLOT_NAME, 0), 2, 4, *b"raw\0"); // 4 bytes or fewer sit inline
        ifd_entry(&mut b, jpk_slot(JPK_SLOT_NAME, 1), 2, 8, s1.to_le_bytes());
        ifd_entry(&mut b, jpk_slot(JPK_SCALING_TYPE, 1), 2, 14, lin.to_le_bytes());
        ifd_entry(&mut b, jpk_slot(JPK_ENCODER_UNIT, 1), 2, 2, [b'm', 0, 0, 0]);
        ifd_entry(&mut b, jpk_slot(JPK_SCALING_MULTIPLY, 1), 12, 1, m.to_le_bytes());
        ifd_entry(&mut b, jpk_slot(JPK_SCALING_OFFSET, 1), 12, 1, o.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        assert_eq!(b.len(), extra);
        b.extend(ex);
        b
    }

    #[test]
    fn jpk_scaled_and_flipped() {
        // 3 × 2, rows stored bottom first
        let raw = [1, 2, 3, 10, 20, 30];
        let mut f = jpk_file(3, 2, &raw, 1e-9, 2e-9);
        let s = read_scans(&f).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].name, "Height (measured)");
        let fl = &s[0].field;
        assert_eq!((fl.nx, fl.ny), (3, 2));
        assert!((fl.dx - 20.0 / 3.0).abs() < 1e-9 && fl.xy_unit == "µm");
        // top row is the last stored row; raw · 1e-9 + 2e-9 m → nm
        assert_eq!(fl.z_unit, "nm");
        assert!((fl.z[0] - 12.0).abs() < 1e-6 && (fl.z[3] - 3.0).abs() < 1e-6, "{:?}", fl.z);
        f[0] = b'X';
        assert!(read_scans(&f).is_err());
    }

    fn gwy_string(o: &mut Vec<u8>, s: &str) {
        o.extend(s.as_bytes());
        o.push(0);
    }
    fn gwy_obj(class: &str, body: &[u8]) -> Vec<u8> {
        let mut o = vec![];
        gwy_string(&mut o, class);
        o.extend((body.len() as u32).to_le_bytes());
        o.extend(body);
        o
    }
    fn unit_obj(u: &str) -> Vec<u8> {
        let mut b = vec![];
        gwy_string(&mut b, "unitstr");
        b.push(b's');
        gwy_string(&mut b, u);
        gwy_obj("GwySIUnit", &b)
    }

    #[test]
    fn gwy_round_trip() {
        let file = gwy_file(2, 2);
        let s = read_scans(&file).unwrap();
        assert_eq!(s[0].name, "Height");
        let f = &s[0].field;
        assert_eq!((f.nx, f.ny, f.z_unit.as_str(), f.xy_unit.as_str()), (2, 2, "nm", "µm"));
        assert!((f.dx - 2.0).abs() < 1e-12 && (f.z[3] - 4.0).abs() < 1e-9);
        // cut short → error, not a panic
        assert!(read_scans(&file[..file.len() - 5]).is_err());
    }

    /// A .gwy file with one 4-value data field that declares xres × yres.
    fn gwy_file(xres: i32, yres: i32) -> Vec<u8> {
        let mut df = vec![];
        for (k, v) in [("xres", xres), ("yres", yres)] {
            gwy_string(&mut df, k);
            df.push(b'i');
            df.extend(v.to_le_bytes());
        }
        for (k, v) in [("xreal", 4e-6f64), ("yreal", 4e-6)] {
            gwy_string(&mut df, k);
            df.push(b'd');
            df.extend(v.to_le_bytes());
        }
        gwy_string(&mut df, "si_unit_xy");
        df.push(b'o');
        df.extend(unit_obj("m"));
        gwy_string(&mut df, "si_unit_z");
        df.push(b'o');
        df.extend(unit_obj("m"));
        gwy_string(&mut df, "data");
        df.push(b'D');
        df.extend(4u32.to_le_bytes());
        for v in [1e-9f64, 2e-9, 3e-9, 4e-9] {
            df.extend(v.to_le_bytes());
        }
        let mut top = vec![];
        gwy_string(&mut top, "/0/data/title");
        top.push(b's');
        gwy_string(&mut top, "Height");
        gwy_string(&mut top, "/0/data");
        top.push(b'o');
        top.extend(gwy_obj("GwyDataField", &df));
        let mut file = b"GWYP".to_vec();
        file.extend(gwy_obj("GwyContainer", &top));
        file
    }

    #[test]
    fn sxm_both_directions() {
        let s = read_scans(&sxm_file("2       2")).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].name, "Z (forward)");
        assert!((s[0].field.z[1] - 2.0).abs() < 1e-6);
        // backward is mirrored left-right
        assert!((s[1].field.z[0] - 6.0).abs() < 1e-6);
        assert!((s[0].field.dx - 0.5).abs() < 1e-9);
        assert_eq!(default_pick(&s), vec![true, false]);
    }

    fn sxm_file(pixels: &str) -> Vec<u8> {
        let mut h = String::from(":NANONIS_VERSION:\n2\n:SCANIT_TYPE:\n              FLOAT            MSBFIRST\n");
        h += &format!(":SCAN_PIXELS:\n       {pixels}\n:SCAN_RANGE:\n           1.000000E-6           1.000000E-6\n:SCAN_DIR:\ndown\n");
        h += ":DATA_INFO:\n\tChannel\tName\tUnit\tDirection\tCalibration\tOffset\n\t14\tZ\tm\tboth\t1.0E+0\t0.0E+0\n\n:SCANIT_END:\n\n\n";
        let mut b = h.into_bytes();
        b.extend([0x1a, 0x04]);
        for v in [1e-9f32, 2e-9, 3e-9, 4e-9, 5e-9, 6e-9, 7e-9, 8e-9] {
            b.extend(v.to_be_bytes());
        }
        b
    }

    #[test]
    fn plain_tiff_16bit() {
        // 3 × 2, 16-bit unsigned, one strip
        let (nx, ny) = (3u32, 2u32);
        let mut b = b"II*\0".to_vec();
        b.extend(8u32.to_le_bytes());
        let n = 8u16;
        let data_at = 8 + 2 + 12 * n as u32 + 4;
        b.extend(n.to_le_bytes());
        ifd_entry(&mut b, 256, 4, 1, nx.to_le_bytes());
        ifd_entry(&mut b, 257, 4, 1, ny.to_le_bytes());
        ifd_entry(&mut b, 258, 3, 1, [16, 0, 0, 0]);
        ifd_entry(&mut b, 259, 3, 1, [1, 0, 0, 0]);
        ifd_entry(&mut b, 262, 3, 1, [1, 0, 0, 0]);
        ifd_entry(&mut b, 273, 4, 1, data_at.to_le_bytes());
        ifd_entry(&mut b, 277, 3, 1, [1, 0, 0, 0]);
        ifd_entry(&mut b, 279, 4, 1, (nx * ny * 2).to_le_bytes());
        b.extend(0u32.to_le_bytes());
        for v in [10u16, 20, 30, 40, 50, 60000] {
            b.extend(v.to_le_bytes());
        }
        assert!(is_height_tiff(&b));
        let s = read_scans(&b).unwrap();
        assert_eq!(s.len(), 1);
        let f = &s[0].field;
        assert_eq!((f.nx, f.ny, f.z_unit.as_str()), (3, 2, "raw"));
        assert_eq!(f.z, vec![10.0, 20.0, 30.0, 40.0, 50.0, 60000.0]);
    }

    /// A NanoScope file in the layout of Gwyddion's nanoscope.c: 2 × 2, 16-bit, Z scale via
    /// a soft scale ("Sens. Zsens") from the scanner list.
    fn spm_file(raw: &[i16]) -> Vec<u8> {
        let mut h = String::new();
        h += "\\*File list\r\n\\Version: 0x05120000\r\n";
        h += "\\*Scanner list\r\n\\@Sens. Zsens: V 20.00000 nm/V\r\n";
        h += "\\*Ciao scan list\r\n\\Scan size: 1000 1000 nm\r\n";
        h += "\\*Ciao image list\r\n\\Data offset: 4096\r\n\\Data length: 8\r\n\\Bytes/pixel: 2\r\n";
        h += "\\Samps/line: 2\r\n\\Number of lines: 2\r\n\\Scan size: 1000 1000 nm\r\n\\Line Direction: Trace\r\n";
        h += "\\@2:Image Data: S [Height] \"Height\"\r\n\\@2:Z scale: V [Sens. Zsens] (0.0003750000 V/LSB) 24.57600 V\r\n";
        h += "\\*File list end\r\n";
        let mut b = h.into_bytes();
        b.resize(4096, 0);
        b.extend(raw.iter().flat_map(|v| v.to_le_bytes()));
        b
    }

    #[test]
    fn nanoscope_height() {
        let b = spm_file(&[0, 256, 512, -256]);
        let s = read_scans(&b).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].name, "Height");
        let f = &s[0].field;
        assert_eq!((f.nx, f.ny, f.z_unit.as_str(), f.xy_unit.as_str()), (2, 2, "nm", "µm"));
        assert!((f.dx - 0.5).abs() < 1e-9);
        // k = 24.576 V · 20 nm/V / 65536 per raw unit; rows flipped (first stored row = bottom)
        let k = 24.576 * 20.0 / 65536.0;
        assert!((f.z[0] - 512.0 * k).abs() < 1e-9 && (f.z[3] - 256.0 * k).abs() < 1e-9 && (f.z[1] + 256.0 * k).abs() < 1e-9);
        assert!(read_scans(&b[..b.len() - 3]).is_err());
        let mut force = b.clone();
        force.splice(0..12, b"\\*Force file".iter().copied());
        assert!(read_scans(&force).is_err());
    }

    /// An Asylum-style Igor wave v5: 2 × 2 × 2 f32, labels HeightTrace / PhaseTrace.
    fn ibw_file(vals: &[f32]) -> Vec<u8> {
        let labels: Vec<u8> = ["", "HeightTrace", "PhaseTrace"].iter().flat_map(|l| {
            let mut v = l.as_bytes().to_vec();
            v.resize(32, 0);
            v
        }).collect();
        let note = b"ScanSize:1e-6\rHeightUnit:m\r";
        let mut b = vec![0u8; 384];
        b[0..2].copy_from_slice(&5u16.to_le_bytes());
        let put32 = |b: &mut Vec<u8>, o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
        put32(&mut b, 4, 320 + 4 * vals.len() as u32);
        put32(&mut b, 12, note.len() as u32);
        put32(&mut b, 36 + 8, labels.len() as u32); // dimLabelsSize[2]
        let w = 64;
        put32(&mut b, w + 12, vals.len() as u32);
        b[w + 16..w + 18].copy_from_slice(&2u16.to_le_bytes());
        put32(&mut b, w + 68, 2);
        put32(&mut b, w + 72, 2);
        put32(&mut b, w + 76, 2);
        b[w + 84..w + 92].copy_from_slice(&0.5e-6f64.to_le_bytes());
        b[w + 92..w + 100].copy_from_slice(&0.5e-6f64.to_le_bytes());
        b[w + 152] = b'm';
        let sum = (0..192).fold(0u16, |a, i| a.wrapping_add(u16::from_le_bytes([b[2 * i], b[2 * i + 1]])));
        b[2..4].copy_from_slice(&0u16.wrapping_sub(sum).to_le_bytes());
        b.extend(vals.iter().flat_map(|v| v.to_le_bytes()));
        b.extend(note);
        b.extend(labels);
        b.extend(b"MFP3D");
        b
    }

    #[test]
    fn ibw_asylum() {
        let b = ibw_file(&[1e-9, 2e-9, 3e-9, 4e-9, 10.0, 20.0, 30.0, 40.0]);
        let s = read_scans(&b).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].name.as_str(), s[1].name.as_str()), ("Height", "Phase"));
        let f = &s[0].field;
        assert_eq!((f.z_unit.as_str(), f.xy_unit.as_str()), ("nm", "µm"));
        assert!((f.dx - 0.5).abs() < 1e-9);
        assert!((f.z[0] - 3.0).abs() < 1e-6 && (f.z[3] - 2.0).abs() < 1e-6);
        assert_eq!(s[1].field.z_unit, "deg");
        let mut bad = b.clone();
        bad[100] ^= 1;
        assert!(read_scans(&bad).is_err());
    }

    /// A one-strip TIFF whose header declares width × height (LONG8 when either needs 64 bits).
    fn tiff_declaring(w: u64, h: u64, data: &[u8]) -> Vec<u8> {
        let mut b = b"II*\0".to_vec();
        b.extend(8u32.to_le_bytes());
        let n = 8u16;
        let data_at = 8 + 2 + 12 * n as u32 + 4;
        b.extend(n.to_le_bytes());
        let dim = |b: &mut Vec<u8>, tag: u16, v: u64| match u32::try_from(v) {
            Ok(v) => ifd_entry(b, tag, 4, 1, v.to_le_bytes()),
            Err(_) => ifd_entry(b, tag, 9, 1, (v as u32).to_le_bytes()), // SLONG: may read negative
        };
        dim(&mut b, 256, w);
        dim(&mut b, 257, h);
        ifd_entry(&mut b, 258, 3, 1, [32, 0, 0, 0]);
        ifd_entry(&mut b, 259, 3, 1, [1, 0, 0, 0]);
        ifd_entry(&mut b, 262, 3, 1, [1, 0, 0, 0]);
        ifd_entry(&mut b, 273, 4, 1, data_at.to_le_bytes());
        ifd_entry(&mut b, 277, 3, 1, [1, 0, 0, 0]);
        ifd_entry(&mut b, 279, 4, 1, (data.len() as u32).to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(data);
        b
    }

    /// Every importer, fed with the given bytes: it may fail, but must not panic, and any field
    /// it returns must be consistent.
    fn feed(bytes: &[u8]) -> Result<(), String> {
        let r = std::panic::catch_unwind(|| {
            let mut fields = vec![];
            for read in [read_scans, read_jpk, read_gwy, read_sxm, read_plain_tiff, read_nanoscope, read_ibw, read_ar_h5] {
                if let Ok(s) = read(bytes) {
                    fields.extend(s.into_iter().map(|s| s.field));
                }
            }
            let _ = is_jpk_tiff(bytes) || is_height_tiff(bytes);
            if let Ok(f) = crate::engine::afm::parse_gsf(bytes) {
                fields.push(f);
            }
            let text = String::from_utf8_lossy(bytes);
            if let Ok(f) = crate::engine::afm::parse_text(&text) {
                fields.push(f);
            }
            let _ = crate::engine::vamas::parse(&text);
            let _ = crate::data::import_ascii("fuzz", &text);
            let _ = crate::spectro::load_map(&text);
            let _ = crate::engine::xps::parse_rsf(&text);
            fields.iter().try_for_each(|f| f.check())
        });
        r.map_err(|_| "panicked".to_string())?
    }

    #[test]
    fn hostile_files_fail_cleanly() {
        const BIG: u64 = 1 << 32;
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("TIFF 100000²", tiff_declaring(100_000, 100_000, &[0; 64])),
            ("TIFF 2^32²", tiff_declaring(BIG, BIG, &[0; 64])),
            ("TIFF negative", tiff_declaring(0xFFFF_FFFF, 4, &[0; 64])),
            ("TIFF 0 wide", tiff_declaring(0, 4, &[0; 64])),
            ("TIFF 1 wide", tiff_declaring(1, 4, &[0; 16])),
            ("sxm 2^32²", sxm_file("4294967296 4294967296")),
            ("sxm 0×10", sxm_file("0 10")),
            ("sxm NaN", sxm_file("nan 2")),
            ("gwy 2^31²", gwy_file(i32::MAX, i32::MAX)),
            ("gwy negative", gwy_file(-2, 2)),
            ("gsf 2^32²", b"Gwyddion Simple Field 1.0\nXRes=4294967296\nYRes=4294967296\n\0\0\0\0\0\0\0\0".to_vec()),
            ("spm µ value", {
                let mut b = spm_file(&[0, 1, 2, 3]);
                let at = b.windows(9).position(|w| w == b"Z scale: ").unwrap() + 9;
                b.splice(at..at + 1, "µ".bytes());
                b
            }),
            ("spm 2^32 samples", {
                let b = String::from_utf8_lossy(&spm_file(&[0, 1, 2, 3])).replace("Samps/line: 2", "Samps/line: 4294967296").replace("Number of lines: 2", "Number of lines: 4294967296");
                b.into_bytes()
            }),
            ("spm huge offset", String::from_utf8_lossy(&spm_file(&[0, 1, 2, 3])).replace("Data offset: 4096", "Data offset: 1e30").into_bytes()),
            ("TIFF IFD loop", {
                let mut b = tiff_declaring(2, 2, &[0; 16]);
                let next = 8 + 2 + 12 * 8;
                b[next..next + 4].copy_from_slice(&8u32.to_le_bytes());
                b
            }),
            ("ascii wide header", {
                let mut t = (0..20_000).map(|i| format!("h{i}")).collect::<Vec<_>>().join(" ");
                t += &"\n1 2".repeat(20_000);
                t.into_bytes()
            }),
        ];
        let bad: Vec<String> = cases.iter().filter_map(|(n, b)| feed(b).err().map(|e| format!("{n}: {e}"))).collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn mutated_files_fail_cleanly() {
        let seeds = [gwy_file(2, 2), sxm_file("2 2"), spm_file(&[0, 256, 512, -256]), ibw_file(&[1.0; 8]), jpk_file(2, 2, &[1, 2, 3, 4], 1.0, 0.0), tiff_declaring(2, 2, &[7; 16])];
        // xorshift: reproducible
        let mut st = 0x9E37_79B9_7F4A_7C15u64;
        let mut rnd = move || {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            st
        };
        let mut bad = vec![];
        for (k, seed) in seeds.iter().enumerate() {
            for case in 0..400 {
                let mut b = seed.clone();
                match case % 4 {
                    0 => b.truncate(rnd() as usize % (b.len() + 1)),
                    1 => {
                        for _ in 0..1 + rnd() % 8 {
                            let i = rnd() as usize % b.len();
                            b[i] = rnd() as u8;
                        }
                    }
                    2 => {
                        // a 4-byte field set to an extreme value
                        let i = rnd() as usize % b.len().saturating_sub(4).max(1);
                        let v = [0u32, 1, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF][rnd() as usize % 5];
                        if i + 4 <= b.len() {
                            b[i..i + 4].copy_from_slice(&v.to_le_bytes());
                        }
                    }
                    _ => {
                        let i = rnd() as usize % b.len();
                        let n = (rnd() % 64) as usize;
                        b.splice(i..i, (0..n).map(|_| rnd() as u8));
                    }
                }
                if let Err(e) = feed(&b) {
                    bad.push(format!("seed {k} case {case}: {e}"));
                }
            }
        }
        assert!(bad.is_empty(), "{} of 2400 failed: {:#?}", bad.len(), &bad[..bad.len().min(10)]);
    }
}
