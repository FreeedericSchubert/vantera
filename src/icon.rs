//! The Vantera icon, drawn in code so the window, the Linux packages and the macOS bundle all
//! use the same picture without shipping image files: a rounded blue square with a white
//! spectrum of two peaks over a faint baseline.

/// RGBA pixels of a `size`×`size` icon (4×4 supersampled for smooth edges).
pub fn rgba(size: u32) -> Vec<u8> {
    let n = size as usize;
    let mut out = vec![0u8; n * n * 4];
    const SS: usize = 4;
    for py in 0..n {
        for px in 0..n {
            let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f32 + (sx as f32 + 0.5) / SS as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SS as f32) / size as f32;
                    if let Some((cr, cg, cb)) = sample(x, y) {
                        r += cr;
                        g += cg;
                        b += cb;
                        a += 1.0;
                    }
                }
            }
            let k = (py * n + px) * 4;
            if a > 0.0 {
                out[k] = (r / a * 255.0).round() as u8;
                out[k + 1] = (g / a * 255.0).round() as u8;
                out[k + 2] = (b / a * 255.0).round() as u8;
                out[k + 3] = (a / (SS * SS) as f32 * 255.0).round() as u8;
            }
        }
    }
    out
}

/// Colour at (x, y) in 0..1, or None outside the rounded square.
fn sample(x: f32, y: f32) -> Option<(f32, f32, f32)> {
    // rounded square with a margin, as macOS icons expect
    let (m, rad) = (0.08, 0.2);
    let (lo, hi) = (m, 1.0 - m);
    if x < lo || x > hi || y < lo || y > hi {
        return None;
    }
    let cx = x.clamp(lo + rad, hi - rad);
    let cy = y.clamp(lo + rad, hi - rad);
    if (x - cx).powi(2) + (y - cy).powi(2) > rad * rad {
        return None;
    }
    // vertical gradient of the accent blue
    let t = (y - lo) / (hi - lo);
    let bg = (lerp(0.42, 0.20, t), lerp(0.58, 0.36, t), lerp(1.0, 0.86, t));
    // the spectrum: baseline plus two Lorentzian-like peaks
    let u = (x - lo) / (hi - lo);
    let peak = |c: f32, w: f32, h: f32| h / (1.0 + ((u - c) / w).powi(2));
    let curve = 0.78 - peak(0.36, 0.05, 0.42) - peak(0.66, 0.07, 0.26);
    let yy = (y - lo) / (hi - lo);
    let d = (yy - curve).abs();
    let inside = u > 0.1 && u < 0.9;
    if inside && d < 0.035 {
        return Some((1.0, 1.0, 1.0));
    }
    if inside && yy > curve && yy < 0.8 {
        // light fill under the curve
        return Some((lerp(bg.0, 1.0, 0.18), lerp(bg.1, 1.0, 0.18), lerp(bg.2, 1.0, 0.18)));
    }
    Some(bg)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_has_opaque_centre_and_clear_corner() {
        let n = 64;
        let px = super::rgba(n);
        assert_eq!(px.len(), (n * n * 4) as usize);
        assert_eq!(px[3], 0, "corner is transparent");
        let c = ((n / 2 * n + n / 2) * 4) as usize;
        assert_eq!(px[c + 3], 255, "centre is opaque");
    }
}
