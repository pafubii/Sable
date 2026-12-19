//! Destructive image adjustments and filters.
#![allow(dead_code)] // reusable helpers kept for completeness and tests

use image::{Rgba, RgbaImage};

use crate::doc::{to_u8, Selection};

/// Apply a filter to a layer, limited to the active selection when there is one.
/// The whole layer is filtered into a scratch copy so effects near the selection
/// edge (blur, vignette, pixelate...) blend naturally, then only the selected
/// pixels are written back.
pub fn apply_with_selection(kind: &FilterKind, px: &mut RgbaImage, sel: Option<&Selection>) {
    let Some(sel) = sel else {
        kind.apply(px);
        return;
    };
    let (w, h) = px.dimensions();
    let rect = sel.pixel_bounds(w, h);
    if rect.is_empty() {
        return;
    }
    let mut filtered = px.clone();
    kind.apply(&mut filtered);
    for y in rect.y0..rect.y1 {
        for x in rect.x0..rect.x1 {
            if sel.contains(x as f32 + 0.5, y as f32 + 0.5) {
                px.put_pixel(x, y, *filtered.get_pixel(x, y));
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FilterKind {
    Desaturate,
    Invert,
    BrightnessContrast { brightness: f32, contrast: f32 },
    Blur { radius: f32 },
    Sharpen { amount: f32 },
    Noise { amount: f32 },
    Vignette { strength: f32 },
    Pixelate { size: u32 },
    Threshold { level: f32 },
    Posterize { levels: u32 },
}

impl FilterKind {
    pub fn brightness_contrast() -> Self {
        FilterKind::BrightnessContrast { brightness: 0.0, contrast: 0.0 }
    }

    pub fn blur() -> Self {
        FilterKind::Blur { radius: 6.0 }
    }

    pub fn sharpen() -> Self {
        FilterKind::Sharpen { amount: 80.0 }
    }

    pub fn noise() -> Self {
        FilterKind::Noise { amount: 15.0 }
    }

    pub fn vignette() -> Self {
        FilterKind::Vignette { strength: 55.0 }
    }

    pub fn pixelate() -> Self {
        FilterKind::Pixelate { size: 12 }
    }

    pub fn threshold() -> Self {
        FilterKind::Threshold { level: 128.0 }
    }

    pub fn posterize() -> Self {
        FilterKind::Posterize { levels: 5 }
    }

    pub fn title(&self) -> &'static str {
        match self {
            FilterKind::Desaturate => "Desaturate",
            FilterKind::Invert => "Invert",
            FilterKind::BrightnessContrast { .. } => "Brightness & Contrast",
            FilterKind::Blur { .. } => "Gaussian Blur",
            FilterKind::Sharpen { .. } => "Unsharp Mask (Sharpen)",
            FilterKind::Noise { .. } => "Add Noise",
            FilterKind::Vignette { .. } => "Vignette",
            FilterKind::Pixelate { .. } => "Pixelate",
            FilterKind::Threshold { .. } => "Threshold",
            FilterKind::Posterize { .. } => "Posterize",
        }
    }

    /// Filters that apply immediately without a dialog.
    pub fn instant(&self) -> bool {
        matches!(self, FilterKind::Desaturate | FilterKind::Invert)
    }

    pub fn apply(&self, px: &mut RgbaImage) {
        let (w, h) = (px.width() as usize, px.height() as usize);
        if w == 0 || h == 0 {
            return;
        }
        match *self {
            FilterKind::Desaturate => {
                for p in px.pixels_mut() {
                    let l = luma(p.0[0], p.0[1], p.0[2]);
                    p.0[0] = l;
                    p.0[1] = l;
                    p.0[2] = l;
                }
            }
            FilterKind::Invert => {
                for p in px.pixels_mut() {
                    p.0[0] = 255 - p.0[0];
                    p.0[1] = 255 - p.0[1];
                    p.0[2] = 255 - p.0[2];
                }
            }
            FilterKind::BrightnessContrast { brightness, contrast } => {
                let b = brightness * 2.55;
                let c = contrast * 2.55;
                let f = (259.0 * (c + 255.0)) / (255.0 * (259.0 - c));
                for p in px.pixels_mut() {
                    for ch in 0..3 {
                        let v = p.0[ch] as f32 + b;
                        p.0[ch] = to_u8((f * (v - 128.0) + 128.0) / 255.0);
                    }
                }
            }
            FilterKind::Blur { radius } => {
                let r = radius.round() as usize;
                if r == 0 {
                    return;
                }
                let premul = to_premul(px);
                let blurred = blur_premul(&premul, w, h, r);
                from_premul_into(px, &blurred);
            }
            FilterKind::Sharpen { amount } => {
                let premul = to_premul(px);
                let blurred = blur_premul(&premul, w, h, 2);
                let k = (amount / 100.0) * 1.4;
                let out: Vec<[f32; 4]> = premul
                    .iter()
                    .zip(blurred.iter())
                    .map(|(p, b)| {
                        [
                            (p[0] + k * (p[0] - b[0])).max(0.0),
                            (p[1] + k * (p[1] - b[1])).max(0.0),
                            (p[2] + k * (p[2] - b[2])).max(0.0),
                            p[3],
                        ]
                    })
                    .collect();
                from_premul_into(px, &out);
            }
            FilterKind::Noise { amount } => {
                let mut seed: u32 = 0x9E37_79B9;
                let amp = amount * 2.55;
                for p in px.pixels_mut() {
                    // xorshift32 keeps the grain deterministic for the same input.
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let n = (seed as f32 / u32::MAX as f32 - 0.5) * 2.0 * amp;
                    for ch in 0..3 {
                        p.0[ch] = (p.0[ch] as f32 + n).clamp(0.0, 255.0).round() as u8;
                    }
                }
            }
            FilterKind::Vignette { strength } => {
                let s = strength / 100.0;
                let cx = (w as f32 - 1.0) * 0.5;
                let cy = (h as f32 - 1.0) * 0.5;
                let hw = (w as f32 * 0.5).max(1.0);
                let hh = (h as f32 * 0.5).max(1.0);
                for (x, y, p) in px.enumerate_pixels_mut() {
                    let nx = (x as f32 - cx) / hw;
                    let ny = (y as f32 - cy) / hh;
                    let d = (nx * nx + ny * ny).sqrt() / std::f32::consts::SQRT_2;
                    let t = smoothstep(0.35, 1.0, d);
                    let f = 1.0 - s * t;
                    for ch in 0..3 {
                        p.0[ch] = (p.0[ch] as f32 * f).clamp(0.0, 255.0).round() as u8;
                    }
                }
            }
            FilterKind::Pixelate { size } => {
                let s = (size.max(1)) as usize;
                let premul = to_premul(px);
                let mut out = premul.clone();
                let mut by = 0;
                while by < h {
                    let mut bx = 0;
                    while bx < w {
                        let x1 = (bx + s).min(w);
                        let y1 = (by + s).min(h);
                        let mut sum = [0.0f32; 4];
                        let mut count = 0.0f32;
                        for y in by..y1 {
                            for x in bx..x1 {
                                let p = premul[y * w + x];
                                for c in 0..4 {
                                    sum[c] += p[c];
                                }
                                count += 1.0;
                            }
                        }
                        for c in 0..4 {
                            sum[c] /= count.max(1.0);
                        }
                        for y in by..y1 {
                            for x in bx..x1 {
                                out[y * w + x] = sum;
                            }
                        }
                        bx = x1;
                    }
                    by = (by + s).min(h);
                }
                from_premul_into(px, &out);
            }
            FilterKind::Threshold { level } => {
                for p in px.pixels_mut() {
                    let l = luma(p.0[0], p.0[1], p.0[2]) as f32;
                    let v = if l >= level { 255 } else { 0 };
                    p.0[0] = v;
                    p.0[1] = v;
                    p.0[2] = v;
                }
            }
            FilterKind::Posterize { levels } => {
                let n = levels.clamp(2, 32) as f32;
                for p in px.pixels_mut() {
                    for ch in 0..3 {
                        let v = p.0[ch] as f32 / 255.0;
                        let q = (v * (n - 1.0)).round() / (n - 1.0);
                        p.0[ch] = (q * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
}

#[inline]
pub fn luma(r: u8, g: u8, b: u8) -> u8 {
    (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32).round().clamp(0.0, 255.0) as u8
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn to_premul(px: &RgbaImage) -> Vec<[f32; 4]> {
    px.pixels()
        .map(|p| {
            let a = p.0[3] as f32 / 255.0;
            [p.0[0] as f32 / 255.0 * a, p.0[1] as f32 / 255.0 * a, p.0[2] as f32 / 255.0 * a, a]
        })
        .collect()
}

fn from_premul_into(px: &mut RgbaImage, buf: &[[f32; 4]]) {
    let raw: &mut [u8] = &mut *px;
    for (i, p) in buf.iter().enumerate() {
        let a = p[3].clamp(0.0, 1.0);
        let (r, g, b) = if a > 1e-4 {
            (p[0] / a, p[1] / a, p[2] / a)
        } else {
            (0.0, 0.0, 0.0)
        };
        raw[i * 4] = to_u8(r);
        raw[i * 4 + 1] = to_u8(g);
        raw[i * 4 + 2] = to_u8(b);
        raw[i * 4 + 3] = to_u8(a);
    }
}

/// Three box-blur passes approximate a gaussian blur in O(pixels) time.
fn blur_premul(buf: &[[f32; 4]], w: usize, h: usize, r: usize) -> Vec<[f32; 4]> {
    let mut cur = buf.to_vec();
    let mut tmp = vec![[0.0f32; 4]; buf.len()];
    for _ in 0..3 {
        box_h(&cur, &mut tmp, w, h, r);
        box_v(&tmp, &mut cur, w, h, r);
    }
    cur
}

fn box_h(src: &[[f32; 4]], dst: &mut [[f32; 4]], w: usize, h: usize, r: usize) {
    if w == 0 {
        return;
    }
    let r = r.min(w.saturating_sub(1).max(0));
    let inv = 1.0 / (2 * r + 1) as f32;
    let last = w as isize - 1;
    for y in 0..h {
        let row = y * w;
        let mut sum = [0.0f32; 4];
        for k in -(r as isize)..=(r as isize) {
            let x = k.clamp(0, last) as usize;
            for c in 0..4 {
                sum[c] += src[row + x][c];
            }
        }
        for x in 0..w {
            dst[row + x] = [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
            let out_x = (x as isize - r as isize).clamp(0, last) as usize;
            let in_x = (x as isize + r as isize + 1).clamp(0, last) as usize;
            for c in 0..4 {
                sum[c] += src[row + in_x][c] - src[row + out_x][c];
            }
        }
    }
}

fn box_v(src: &[[f32; 4]], dst: &mut [[f32; 4]], w: usize, h: usize, r: usize) {
    if h == 0 {
        return;
    }
    let r = r.min(h.saturating_sub(1));
    let inv = 1.0 / (2 * r + 1) as f32;
    let last = h as isize - 1;
    for x in 0..w {
        let mut sum = [0.0f32; 4];
        for k in -(r as isize)..=(r as isize) {
            let y = k.clamp(0, last) as usize;
            for c in 0..4 {
                sum[c] += src[y * w + x][c];
            }
        }
        for y in 0..h {
            dst[y * w + x] = [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
            let out_y = (y as isize - r as isize).clamp(0, last) as usize;
            let in_y = (y as isize + r as isize + 1).clamp(0, last) as usize;
            for c in 0..4 {
                sum[c] += src[in_y * w + x][c] - src[out_y * w + x][c];
            }
        }
    }
}

#[allow(dead_code)]
fn _unused(_: Rgba<u8>) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels() -> RgbaImage {
        let mut img = RgbaImage::new(8, 8);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = Rgba([(x * 30) as u8, (y * 30) as u8, 100, 255]);
        }
        img
    }

    #[test]
    fn desaturate_makes_gray() {
        let mut img = RgbaImage::from_pixel(2, 2, Rgba([200, 100, 50, 255]));
        FilterKind::Desaturate.apply(&mut img);
        let p = img.get_pixel(0, 0).0;
        assert!(p[0] == p[1] && p[1] == p[2]);
    }

    #[test]
    fn invert_roundtrip() {
        let mut img = pixels();
        let orig = img.clone();
        FilterKind::Invert.apply(&mut img);
        FilterKind::Invert.apply(&mut img);
        assert_eq!(img, orig);
    }

    #[test]
    fn blur_keeps_flat_color() {
        let mut img = RgbaImage::from_pixel(12, 10, Rgba([80, 160, 200, 255]));
        FilterKind::Blur { radius: 4.0 }.apply(&mut img);
        for p in img.pixels() {
            assert_eq!(p.0, [80, 160, 200, 255]);
        }
    }

    #[test]
    fn blur_softens_edges() {
        let mut img = RgbaImage::from_pixel(20, 20, Rgba([0, 0, 0, 255]));
        for y in 0..20 {
            for x in 10..20 {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        FilterKind::Blur { radius: 3.0 }.apply(&mut img);
        let edge = img.get_pixel(10, 10).0[0];
        assert!(edge > 20 && edge < 235, "edge was {edge}");
        assert_eq!(img.get_pixel(0, 10).0[0], 0);
    }

    #[test]
    fn threshold_binarizes() {
        let mut img = pixels();
        FilterKind::Threshold { level: 128.0 }.apply(&mut img);
        for p in img.pixels() {
            assert!(p.0[0] == 0 || p.0[0] == 255);
        }
    }

    #[test]
    fn pixelate_blocks_are_uniform() {
        let mut img = pixels();
        FilterKind::Pixelate { size: 4 }.apply(&mut img);
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(img.get_pixel(x, y), img.get_pixel(0, 0));
            }
        }
    }
}
