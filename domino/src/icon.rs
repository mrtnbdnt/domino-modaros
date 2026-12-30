//! The app icon, drawn in code: a domino tile on a blue glass square.
//! Shared by the app (window icon) and the installer (writes `domino.ico`).

fn inside_rounded(u: f32, v: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    if u < x0 || u > x1 || v < y0 || v > y1 {
        return false;
    }
    let cx = u.clamp(x0 + r, x1 - r);
    let cy = v.clamp(y0 + r, y1 - r);
    (u - cx).powi(2) + (v - cy).powi(2) <= r * r
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Colour (straight alpha, 0..1) at normalised position (u, v).
fn sample(u: f32, v: f32) -> [f32; 4] {
    let ink = [0.08, 0.22, 0.42, 1.0];
    // Domino tile.
    if inside_rounded(u, v, 0.30, 0.12, 0.70, 0.88, 0.07) {
        if (v - 0.5).abs() < 0.014 && (0.36..=0.64).contains(&u) {
            return ink;
        }
        let pips = [(0.41, 0.25), (0.59, 0.39), (0.41, 0.61), (0.50, 0.70), (0.59, 0.79)];
        if pips.iter().any(|&(x, y)| (u - x).powi(2) + (v - y).powi(2) <= 0.045 * 0.045) {
            return ink;
        }
        return [0.97, 0.98, 1.0, 1.0];
    }
    // Glass square with a soft top sheen.
    if inside_rounded(u, v, 0.04, 0.04, 0.96, 0.96, 0.20) {
        let mut c = [lerp(0.10, 0.22, v), lerp(0.42, 0.76, v), lerp(0.78, 0.90, v), 1.0];
        if v < 0.45 {
            let k = 0.18 * (1.0 - v / 0.45);
            for ch in c.iter_mut().take(3) {
                *ch = lerp(*ch, 1.0, k);
            }
        }
        return c;
    }
    [0.0; 4]
}

/// RGBA pixels (straight alpha), `n` × `n`, rows top to bottom.
pub fn rgba(n: usize) -> Vec<u8> {
    const S: usize = 4; // supersampling per axis
    let mut out = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let mut acc = [0.0f32; 4];
            for sy in 0..S {
                for sx in 0..S {
                    let u = (x as f32 + (sx as f32 + 0.5) / S as f32) / n as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / S as f32) / n as f32;
                    let c = sample(u, v);
                    for k in 0..3 {
                        acc[k] += c[k] * c[3];
                    }
                    acc[3] += c[3];
                }
            }
            let i = (y * n + x) * 4;
            if acc[3] > 0.0 {
                for k in 0..3 {
                    out[i + k] = (acc[k] / acc[3] * 255.0).round() as u8;
                }
                out[i + 3] = (acc[3] / (S * S) as f32 * 255.0).round() as u8;
            }
        }
    }
    out
}

/// A Windows .ico file with 32-bit images of the given sizes (each ≤ 256).
#[allow(dead_code)] // used by the installer only
pub fn ico(sizes: &[usize]) -> Vec<u8> {
    let mut images: Vec<Vec<u8>> = Vec::new();
    for &n in sizes {
        let px = rgba(n);
        let mut img = Vec::new();
        // BITMAPINFOHEADER; height is doubled to include the AND mask.
        for v in [40u32, n as u32, (2 * n) as u32] {
            img.extend_from_slice(&v.to_le_bytes());
        }
        img.extend_from_slice(&1u16.to_le_bytes());
        img.extend_from_slice(&32u16.to_le_bytes());
        img.extend_from_slice(&[0u8; 24]);
        for y in (0..n).rev() {
            for x in 0..n {
                let i = (y * n + x) * 4;
                img.extend_from_slice(&[px[i + 2], px[i + 1], px[i], px[i + 3]]);
            }
        }
        let mask_row = n.div_ceil(32) * 4;
        img.extend(std::iter::repeat_n(0u8, mask_row * n));
        images.push(img);
    }
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len();
    for (&n, img) in sizes.iter().zip(&images) {
        let d = if n >= 256 { 0 } else { n as u8 };
        out.extend_from_slice(&[d, d, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(img.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += img.len();
    }
    for img in images {
        out.extend(img);
    }
    out
}
