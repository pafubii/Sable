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

#[derive(Clone, Debug, PartialEq)]
pub enum FilterKind {
    Desaturate,
    Invert,
    AutoContrast,
    Emboss,
    FindEdges,
    BrightnessContrast { brightness: f32, contrast: f32 },
    Levels { in_black: f32, gamma: f32, in_white: f32, out_black: f32, out_white: f32 },
    Curves { points: Vec<(f32, f32)> },
    HueSaturation { hue: f32, saturation: f32, lightness: f32 },
    Blur { radius: f32 },
    Sharpen { amount: f32 },
    Noise { amount: f32 },
    Vignette { strength: f32 },
    Pixelate { size: u32 },
    Threshold { level: f32 },
    Posterize { levels: u32 },
    Exposure { exposure: f32, offset: f32 },
    Vibrance { vibrance: f32, saturation: f32 },
    ColorBalance { red: f32, green: f32, blue: f32 },
    MotionBlur { distance: f32, angle: f32 },
    RadialBlur { amount: f32 },
    Twirl { angle: f32 },
    Ripple { strength: f32 },
    HighPass { radius: f32 },
}

impl FilterKind {
    pub fn brightness_contrast() -> Self {
        FilterKind::BrightnessContrast { brightness: 0.0, contrast: 0.0 }
    }

    pub fn levels() -> Self {
        FilterKind::Levels { in_black: 0.0, gamma: 1.0, in_white: 255.0, out_black: 0.0, out_white: 255.0 }
    }

    pub fn curves() -> Self {
        FilterKind::Curves { points: vec![(0.0, 0.0), (255.0, 255.0)] }
    }

    pub fn hue_saturation() -> Self {
        FilterKind::HueSaturation { hue: 0.0, saturation: 0.0, lightness: 0.0 }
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

    pub fn exposure() -> Self {
        FilterKind::Exposure { exposure: 0.0, offset: 0.0 }
    }

    pub fn vibrance() -> Self {
        FilterKind::Vibrance { vibrance: 0.0, saturation: 0.0 }
    }

    pub fn color_balance() -> Self {
        FilterKind::ColorBalance { red: 0.0, green: 0.0, blue: 0.0 }
    }

    pub fn motion_blur() -> Self {
        FilterKind::MotionBlur { distance: 24.0, angle: 0.0 }
    }

    pub fn radial_blur() -> Self {
        FilterKind::RadialBlur { amount: 20.0 }
    }

    pub fn twirl() -> Self {
        FilterKind::Twirl { angle: 90.0 }
    }

    pub fn ripple() -> Self {
        FilterKind::Ripple { strength: 12.0 }
    }

    pub fn high_pass() -> Self {
        FilterKind::HighPass { radius: 4.0 }
    }

    pub fn title(&self) -> &'static str {
        match self {
            FilterKind::Desaturate => "Desaturate",
            FilterKind::Invert => "Invert",
            FilterKind::AutoContrast => "Auto Contrast",
            FilterKind::Emboss => "Emboss",
            FilterKind::FindEdges => "Find Edges",
            FilterKind::BrightnessContrast { .. } => "Brightness & Contrast",
            FilterKind::Levels { .. } => "Levels",
            FilterKind::Curves { .. } => "Curves",
            FilterKind::HueSaturation { .. } => "Hue / Saturation",
            FilterKind::Blur { .. } => "Gaussian Blur",
            FilterKind::Sharpen { .. } => "Unsharp Mask (Sharpen)",
            FilterKind::Noise { .. } => "Add Noise",
            FilterKind::Vignette { .. } => "Vignette",
            FilterKind::Pixelate { .. } => "Pixelate",
            FilterKind::Threshold { .. } => "Threshold",
            FilterKind::Posterize { .. } => "Posterize",
            FilterKind::Exposure { .. } => "Exposure",
            FilterKind::Vibrance { .. } => "Vibrance",
            FilterKind::ColorBalance { .. } => "Color Balance",
            FilterKind::MotionBlur { .. } => "Motion Blur",
            FilterKind::RadialBlur { .. } => "Radial Blur (Zoom)",
            FilterKind::Twirl { .. } => "Twirl",
            FilterKind::Ripple { .. } => "Ripple",
            FilterKind::HighPass { .. } => "High Pass",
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
            FilterKind::AutoContrast => {
                let mut lo = 255u8;
                let mut hi = 0u8;
                for p in px.pixels() {
                    if p.0[3] == 0 {
                        continue;
                    }
                    let l = luma(p.0[0], p.0[1], p.0[2]);
                    lo = lo.min(l);
                    hi = hi.max(l);
                }
                if hi <= lo {
                    return;
                }
                let span = (hi - lo) as f32;
                let lut: [u8; 256] = std::array::from_fn(|i| {
                    (((i as f32 - lo as f32) / span).clamp(0.0, 1.0) * 255.0).round() as u8
                });
                for p in px.pixels_mut() {
                    for ch in 0..3 {
                        p.0[ch] = lut[p.0[ch] as usize];
                    }
                }
            }
            FilterKind::Levels { in_black, gamma, in_white, out_black, out_white } => {
                let ib = in_black.clamp(0.0, 254.0);
                let iw = in_white.clamp(ib + 1.0, 255.0);
                let g = gamma.clamp(0.05, 10.0);
                let ob = out_black.clamp(0.0, 255.0);
                let ow = out_white.clamp(0.0, 255.0);
                let lut: [u8; 256] = std::array::from_fn(|i| {
                    let t = ((i as f32 - ib) / (iw - ib)).clamp(0.0, 1.0);
                    let v = ob + (ow - ob) * t.powf(1.0 / g);
                    v.round().clamp(0.0, 255.0) as u8
                });
                for p in px.pixels_mut() {
                    for ch in 0..3 {
                        p.0[ch] = lut[p.0[ch] as usize];
                    }
                }
            }
            FilterKind::Curves { ref points } => {
                let lut = curve_lut(points);
                for p in px.pixels_mut() {
                    for ch in 0..3 {
                        p.0[ch] = lut[p.0[ch] as usize];
                    }
                }
            }
            FilterKind::HueSaturation { hue, saturation, lightness } => {
                let sat_f = 1.0 + saturation.clamp(-100.0, 100.0) / 100.0;
                let light = lightness.clamp(-100.0, 100.0) / 100.0;
                for p in px.pixels_mut() {
                    if p.0[3] == 0 {
                        continue;
                    }
                    let (mut h, mut s, mut l) = rgb_to_hsl(p.0[0], p.0[1], p.0[2]);
                    h = (h + hue).rem_euclid(360.0);
                    s = (s * sat_f).clamp(0.0, 1.0);
                    l = if light >= 0.0 { l + (1.0 - l) * light } else { l * (1.0 + light) };
                    let (r, g, b) = hsl_to_rgb(h, s, l.clamp(0.0, 1.0));
                    p.0[0] = to_u8(r);
                    p.0[1] = to_u8(g);
                    p.0[2] = to_u8(b);
                }
            }
            FilterKind::Emboss => {
                let src: Vec<u8> = px.pixels().map(|p| luma(p.0[0], p.0[1], p.0[2])).collect();
                let mut out = vec![0u8; w * h];
                for y in 0..h {
                    for x in 0..w {
                        let xm = x.saturating_sub(1);
                        let ym = y.saturating_sub(1);
                        let xp = (x + 1).min(w - 1);
                        let yp = (y + 1).min(h - 1);
                        let a = src[ym * w + xm] as f32;
                        let b = src[yp * w + xp] as f32;
                        out[y * w + x] = (128.0 + (a - b) * 1.6).clamp(0.0, 255.0).round() as u8;
                    }
                }
                for (i, p) in px.pixels_mut().enumerate() {
                    let v = out[i];
                    p.0[0] = v;
                    p.0[1] = v;
                    p.0[2] = v;
                }
            }
            FilterKind::FindEdges => {
                let src: Vec<f32> = px.pixels().map(|p| luma(p.0[0], p.0[1], p.0[2]) as f32).collect();
                let mut out = vec![255u8; w * h];
                let at = |x: isize, y: isize| -> f32 {
                    let cx = x.clamp(0, w as isize - 1) as usize;
                    let cy = y.clamp(0, h as isize - 1) as usize;
                    src[cy * w + cx]
                };
                for y in 0..h {
                    for x in 0..w {
                        let xi = x as isize;
                        let yi = y as isize;
                        let gx = -at(xi - 1, yi - 1) - 2.0 * at(xi - 1, yi) - at(xi - 1, yi + 1)
                            + at(xi + 1, yi - 1)
                            + 2.0 * at(xi + 1, yi)
                            + at(xi + 1, yi + 1);
                        let gy = -at(xi - 1, yi - 1) - 2.0 * at(xi, yi - 1) - at(xi + 1, yi - 1)
                            + at(xi - 1, yi + 1)
                            + 2.0 * at(xi, yi + 1)
                            + at(xi + 1, yi + 1);
                        let mag = (gx * gx + gy * gy).sqrt().min(255.0);
                        out[y * w + x] = (255.0 - mag).round() as u8;
                    }
                }
                for (i, p) in px.pixels_mut().enumerate() {
                    let v = out[i];
                    p.0[0] = v;
                    p.0[1] = v;
                    p.0[2] = v;
                }
            }
            FilterKind::Exposure { exposure, offset } => {
                let f = 2f32.powf(exposure.clamp(-5.0, 5.0));
                let off = offset / 255.0;
                for p in px.pixels_mut() {
                    if p.0[3] == 0 {
                        continue;
                    }
                    for ch in 0..3 {
                        p.0[ch] = to_u8(p.0[ch] as f32 / 255.0 * f + off);
                    }
                }
            }
            FilterKind::Vibrance { vibrance, saturation } => {
                let sat = saturation.clamp(-100.0, 100.0) / 100.0;
                let vib = vibrance.clamp(-100.0, 100.0) / 100.0;
                for p in px.pixels_mut() {
                    if p.0[3] == 0 {
                        continue;
                    }
                    let (h, s, l) = rgb_to_hsl(p.0[0], p.0[1], p.0[2]);
                    // Vibrance boosts muted colours more than already saturated ones.
                    let boost = sat + vib * (1.0 - s).max(0.0);
                    let s2 = (s * (1.0 + boost)).clamp(0.0, 1.0);
                    let (r, g, b) = hsl_to_rgb(h, s2, l);
                    p.0[0] = to_u8(r);
                    p.0[1] = to_u8(g);
                    p.0[2] = to_u8(b);
                }
            }
            FilterKind::ColorBalance { red, green, blue } => {
                // Photo-style colour balance weighted toward the midtones.
                let d = [red.clamp(-100.0, 100.0) * 0.005, green.clamp(-100.0, 100.0) * 0.005, blue.clamp(-100.0, 100.0) * 0.005];
                for p in px.pixels_mut() {
                    if p.0[3] == 0 {
                        continue;
                    }
                    let l = luma(p.0[0], p.0[1], p.0[2]) as f32 / 255.0;
                    let w = (4.0 * l * (1.0 - l)).clamp(0.0, 1.0);
                    for ch in 0..3 {
                        p.0[ch] = to_u8(p.0[ch] as f32 / 255.0 + d[ch] * w);
                    }
                }
            }
            FilterKind::MotionBlur { distance, angle } => {
                let n = distance.round().max(1.0) as usize;
                if n <= 1 {
                    return;
                }
                let premul = to_premul(px);
                let (sin, cos) = angle.to_radians().sin_cos();
                let half = (n as f32 - 1.0) * 0.5;
                let inv = 1.0 / n as f32;
                let mut out = vec![[0.0f32; 4]; w * h];
                for y in 0..h {
                    for x in 0..w {
                        let mut sum = [0.0f32; 4];
                        for i in 0..n {
                            let t = i as f32 - half;
                            let sx = (x as f32 + t * cos).round().clamp(0.0, (w - 1) as f32) as usize;
                            let sy = (y as f32 + t * sin).round().clamp(0.0, (h - 1) as f32) as usize;
                            let p = premul[sy * w + sx];
                            for c in 0..4 {
                                sum[c] += p[c];
                            }
                        }
                        out[y * w + x] = [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
                    }
                }
                from_premul_into(px, &out);
            }
            FilterKind::RadialBlur { amount } => {
                let k = amount.clamp(0.0, 100.0) / 100.0 * 0.5;
                if k <= 0.001 {
                    return;
                }
                let premul = to_premul(px);
                let cx = (w as f32 - 1.0) * 0.5;
                let cy = (h as f32 - 1.0) * 0.5;
                let steps = 14usize;
                let inv = 1.0 / steps as f32;
                let mut out = vec![[0.0f32; 4]; w * h];
                for y in 0..h {
                    for x in 0..w {
                        let dx = x as f32 - cx;
                        let dy = y as f32 - cy;
                        let mut sum = [0.0f32; 4];
                        for i in 0..steps {
                            // Sample progressively further toward the centre (zoom).
                            let t = i as f32 * inv * k;
                            let p = sample_premul(&premul, w, h, cx + dx * (1.0 - t), cy + dy * (1.0 - t));
                            for c in 0..4 {
                                sum[c] += p[c];
                            }
                        }
                        out[y * w + x] = [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
                    }
                }
                from_premul_into(px, &out);
            }
            FilterKind::Twirl { angle } => {
                let ang = angle.to_radians();
                if ang.abs() < 1e-4 {
                    return;
                }
                let premul = to_premul(px);
                let cx = (w as f32 - 1.0) * 0.5;
                let cy = (h as f32 - 1.0) * 0.5;
                let rmax = (w.min(h) as f32) * 0.5;
                let mut out = vec![[0.0f32; 4]; w * h];
                for y in 0..h {
                    for x in 0..w {
                        let dx = x as f32 - cx;
                        let dy = y as f32 - cy;
                        let r = (dx * dx + dy * dy).sqrt();
                        if r >= rmax || rmax <= 0.0 {
                            out[y * w + x] = premul[y * w + x];
                            continue;
                        }
                        // Rotation falls off smoothly toward the edge of the circle.
                        let a = ang * (1.0 - r / rmax).powi(2);
                        let (sin, cos) = a.sin_cos();
                        let sx = cx + dx * cos + dy * sin;
                        let sy = cy - dx * sin + dy * cos;
                        out[y * w + x] = sample_premul(&premul, w, h, sx, sy);
                    }
                }
                from_premul_into(px, &out);
            }
            FilterKind::Ripple { strength } => {
                let amp = strength.clamp(-60.0, 60.0);
                if amp.abs() < 0.01 {
                    return;
                }
                let premul = to_premul(px);
                let lambda = 32.0f32;
                let tau = std::f32::consts::TAU;
                let mut out = vec![[0.0f32; 4]; w * h];
                for y in 0..h {
                    for x in 0..w {
                        let fx = x as f32;
                        let fy = y as f32;
                        let dx = amp * (tau * fy / lambda).sin();
                        let dy = amp * (tau * fx / lambda).cos();
                        out[y * w + x] = sample_premul(&premul, w, h, fx + dx, fy + dy);
                    }
                }
                from_premul_into(px, &out);
            }
            FilterKind::HighPass { radius } => {
                let r = radius.round().max(1.0) as usize;
                let premul = to_premul(px);
                let blurred = blur_premul(&premul, w, h, r);
                let mut out = vec![[0.0f32; 4]; w * h];
                for i in 0..w * h {
                    let a = premul[i][3];
                    for c in 0..3 {
                        // Mid-grey plus the detail the blur removed.
                        out[i][c] = (0.5 * a + (premul[i][c] - blurred[i][c])).clamp(0.0, a);
                    }
                    out[i][3] = a;
                }
                from_premul_into(px, &out);
            }
        }
    }
}

/// Bilinear sample of a premultiplied buffer with edge clamping.
fn sample_premul(buf: &[[f32; 4]], w: usize, h: usize, x: f32, y: f32) -> [f32; 4] {
    if w == 0 || h == 0 {
        return [0.0; 4];
    }
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = buf[y0 * w + x0][c] * (1.0 - fx) + buf[y0 * w + x1][c] * fx;
        let bot = buf[y1 * w + x0][c] * (1.0 - fx) + buf[y1 * w + x1][c] * fx;
        out[c] = top * (1.0 - fy) + bot * fy;
    }
    out
}

/// Build a 256-entry tone curve from sorted control points using a monotone
/// cubic Hermite spline, so the curve never overshoots between points.
pub fn curve_lut(points: &[(f32, f32)]) -> [u8; 256] {
    let mut pts: Vec<(f32, f32)> = points.iter().map(|&(x, y)| (x.clamp(0.0, 255.0), y.clamp(0.0, 255.0))).collect();
    pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    pts.dedup_by(|a, b| (a.0 - b.0).abs() < 0.5);
    if pts.len() < 2 {
        return std::array::from_fn(|i| i as u8);
    }
    let n = pts.len();
    let mut d = vec![0.0f32; n - 1];
    for i in 0..n - 1 {
        let dx = (pts[i + 1].0 - pts[i].0).max(1e-3);
        d[i] = (pts[i + 1].1 - pts[i].1) / dx;
    }
    let mut m = vec![0.0f32; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..n - 1 {
        if d[i - 1] * d[i] <= 0.0 {
            m[i] = 0.0;
        } else {
            m[i] = (d[i - 1] + d[i]) * 0.5;
        }
    }
    for i in 0..n - 1 {
        if d[i].abs() < 1e-6 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let a = m[i] / d[i];
            let b = m[i + 1] / d[i];
            let s = a * a + b * b;
            if s > 9.0 {
                let t = 3.0 / s.sqrt();
                m[i] = t * a * d[i];
                m[i + 1] = t * b * d[i];
            }
        }
    }
    std::array::from_fn(|i| {
        let x = i as f32;
        if x <= pts[0].0 {
            return pts[0].1.round().clamp(0.0, 255.0) as u8;
        }
        if x >= pts[n - 1].0 {
            return pts[n - 1].1.round().clamp(0.0, 255.0) as u8;
        }
        let mut k = 0;
        while k + 1 < n - 1 && x > pts[k + 1].0 {
            k += 1;
        }
        let (x0, y0) = pts[k];
        let (x1, y1) = pts[k + 1];
        let h = (x1 - x0).max(1e-3);
        let t = (x - x0) / h;
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        let y = h00 * y0 + h10 * h * m[k] + h01 * y1 + h11 * h * m[k + 1];
        y.round().clamp(0.0, 255.0) as u8
    })
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let r = r as f32 / 255.0;
    let g = g as f32 / 255.0;
    let b = b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < 1e-6 {
        return (0.0, 0.0, l);
    }
    let delta = max - min;
    let s = if l > 0.5 { delta / (2.0 - max - min) } else { delta / (max + min) };
    let h = if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s <= 1e-6 {
        return (l, l, l);
    }
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    (r + m, g + m, b + m)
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
    fn levels_applies_black_white_and_gamma() {
        let mut img = RgbaImage::new(3, 1);
        img.put_pixel(0, 0, Rgba([50, 50, 50, 255]));
        img.put_pixel(1, 0, Rgba([64, 64, 64, 255]));
        img.put_pixel(2, 0, Rgba([192, 192, 192, 255]));
        let k = FilterKind::Levels { in_black: 50.0, gamma: 1.0, in_white: 200.0, out_black: 0.0, out_white: 255.0 };
        k.apply(&mut img);
        assert_eq!(img.get_pixel(0, 0).0[0], 0);
        // 64 -> (64-50)/150 = 0.0933 -> 24
        assert!((img.get_pixel(1, 0).0[0] as i32 - 24).abs() <= 1, "got {:?}", img.get_pixel(1, 0).0);
        // 192 -> (192-50)/150 = 0.9467 -> 241
        assert!((img.get_pixel(2, 0).0[0] as i32 - 241).abs() <= 1, "got {:?}", img.get_pixel(2, 0).0);
        // Gamma > 1 brightens midtones.
        let mut img2 = RgbaImage::from_pixel(1, 1, Rgba([128, 128, 128, 255]));
        FilterKind::Levels { in_black: 0.0, gamma: 2.0, in_white: 255.0, out_black: 0.0, out_white: 255.0 }.apply(&mut img2);
        assert!(img2.get_pixel(0, 0).0[0] > 160);
    }

    #[test]
    fn curves_identity_and_inversion() {
        let lut = curve_lut(&[(0.0, 0.0), (255.0, 255.0)]);
        for (i, v) in lut.iter().enumerate() {
            assert_eq!(*v as usize, i);
        }
        let inv = curve_lut(&[(0.0, 255.0), (255.0, 0.0)]);
        assert!(inv[0] > 250);
        assert!(inv[255] < 5);
        // A lifted midpoint brightens the midtones and stays monotone.
        let lifted = curve_lut(&[(0.0, 0.0), (128.0, 190.0), (255.0, 255.0)]);
        assert!(lifted[128] >= 185 && lifted[128] <= 195);
        assert!(lifted.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn hue_saturation_desaturates_and_rotates() {
        let mut img = RgbaImage::from_pixel(1, 1, Rgba([255, 0, 0, 255]));
        FilterKind::HueSaturation { hue: 0.0, saturation: -100.0, lightness: 0.0 }.apply(&mut img);
        let p = img.get_pixel(0, 0).0;
        assert!(p[0] == p[1] && p[1] == p[2], "got {p:?}");
        let mut img = RgbaImage::from_pixel(1, 1, Rgba([255, 0, 0, 255]));
        FilterKind::HueSaturation { hue: 120.0, saturation: 0.0, lightness: 0.0 }.apply(&mut img);
        let p = img.get_pixel(0, 0).0;
        assert_eq!(p, [0, 255, 0, 255]);
    }

    #[test]
    fn emboss_and_find_edges_keep_alpha() {
        let mut img = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 255]));
        for y in 0..10 {
            for x in 5..10 {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let mut e = img.clone();
        FilterKind::FindEdges.apply(&mut e);
        // Flat areas become white, the edge between black and white becomes dark.
        assert_eq!(e.get_pixel(1, 1).0[0], 255);
        assert!(e.get_pixel(5, 5).0[0] < 60, "edge pixel {}", e.get_pixel(5, 5).0[0]);
        FilterKind::Emboss.apply(&mut img);
        assert_eq!(img.get_pixel(0, 0).0[3], 255);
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
    #[test]
    fn exposure_doubles_with_one_stop() {
        let mut img = RgbaImage::from_pixel(2, 1, Rgba([60, 30, 10, 255]));
        FilterKind::Exposure { exposure: 0.0, offset: 0.0 }.apply(&mut img);
        assert_eq!(img.get_pixel(0, 0).0, [60, 30, 10, 255]);
        FilterKind::Exposure { exposure: 1.0, offset: 0.0 }.apply(&mut img);
        let p = img.get_pixel(0, 0).0;
        assert!((p[0] as i32 - 120).abs() <= 1 && (p[1] as i32 - 60).abs() <= 1, "got {p:?}");
        FilterKind::Exposure { exposure: -1.0, offset: 40.0 }.apply(&mut img);
        assert!(img.get_pixel(0, 0).0[0] > 60, "offset lifts the shadows");
    }

    #[test]
    fn vibrance_is_neutral_at_zero_and_toned_down_at_minus_100() {
        let mut img = RgbaImage::from_pixel(2, 1, Rgba([200, 100, 50, 255]));
        let orig = img.clone();
        FilterKind::Vibrance { vibrance: 0.0, saturation: 0.0 }.apply(&mut img);
        assert_eq!(img, orig);
        FilterKind::Vibrance { vibrance: 0.0, saturation: -100.0 }.apply(&mut img);
        let p = img.get_pixel(0, 0).0;
        assert!((p[0] as i32 - p[2] as i32).abs() < 10, "fully desaturated, got {p:?}");
        // On an already saturated colour, Vibrance boosts less than Saturation.
        let mut a = RgbaImage::from_pixel(1, 1, Rgba([230, 60, 60, 255]));
        let mut b = a.clone();
        FilterKind::Vibrance { vibrance: 100.0, saturation: 0.0 }.apply(&mut a);
        FilterKind::Vibrance { vibrance: 0.0, saturation: 100.0 }.apply(&mut b);
        let spread = |i: &RgbaImage| {
            let p = i.get_pixel(0, 0).0;
            p[0] as i32 - p[2] as i32
        };
        let base = spread(&RgbaImage::from_pixel(1, 1, Rgba([230, 60, 60, 255])));
        assert!(spread(&a) > base && spread(&a) < spread(&b), "vibrance {} saturation {} base {base}", spread(&a), spread(&b));
    }

    #[test]
    fn color_balance_shifts_midtones() {
        let mut img = RgbaImage::from_pixel(2, 1, Rgba([128, 128, 128, 255]));
        FilterKind::ColorBalance { red: 100.0, green: 0.0, blue: -100.0 }.apply(&mut img);
        let p = img.get_pixel(0, 0).0;
        assert_eq!(p[0], 255);
        assert_eq!(p[1], 128);
        assert!(p[2] <= 1, "blue should drop to black, got {}", p[2]);
        // Pure black and white have no midtone weight.
        let mut img = RgbaImage::from_pixel(2, 1, Rgba([0, 0, 0, 255]));
        FilterKind::ColorBalance { red: 100.0, green: 100.0, blue: 100.0 }.apply(&mut img);
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0, 255]);
    }

    #[test]
    fn motion_blur_smears_along_its_axis() {
        let mut img = RgbaImage::from_pixel(30, 10, Rgba([0, 0, 0, 255]));
        for y in 0..10 {
            for x in 15..30 {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let orig = img.clone();
        FilterKind::MotionBlur { distance: 1.0, angle: 45.0 }.apply(&mut img);
        assert_eq!(img, orig, "a 1 px motion blur is a no-op");
        FilterKind::MotionBlur { distance: 21.0, angle: 0.0 }.apply(&mut img);
        let edge = img.get_pixel(15, 5).0[0];
        assert!(edge > 40 && edge < 160, "vertical edge should soften, got {edge}");
        assert_eq!(img.get_pixel(2, 5).0[0], 0, "far pixels stay black");
        assert_eq!(img.get_pixel(27, 5).0[0], 255, "far pixels stay white");
    }

    #[test]
    fn radial_blur_keeps_flat_colour_and_centre() {
        let mut flat = RgbaImage::from_pixel(16, 16, Rgba([80, 160, 200, 255]));
        FilterKind::RadialBlur { amount: 40.0 }.apply(&mut flat);
        for p in flat.pixels() {
            assert_eq!(p.0, [80, 160, 200, 255]);
        }
        let mut img = pixels();
        let orig = img.clone();
        FilterKind::RadialBlur { amount: 0.0 }.apply(&mut img);
        assert_eq!(img, orig, "zero amount is a no-op");
        FilterKind::RadialBlur { amount: 50.0 }.apply(&mut img);
        assert_eq!(img.get_pixel(0, 0).0[3], 255);
    }

    #[test]
    fn twirl_and_ripple_are_neutral_at_zero_and_keep_flat_colour() {
        let mut img = pixels();
        let orig = img.clone();
        FilterKind::Twirl { angle: 0.0 }.apply(&mut img);
        FilterKind::Ripple { strength: 0.0 }.apply(&mut img);
        assert_eq!(img, orig);
        let mut flat = RgbaImage::from_pixel(24, 24, Rgba([30, 90, 150, 255]));
        FilterKind::Twirl { angle: 180.0 }.apply(&mut flat);
        FilterKind::Ripple { strength: 8.0 }.apply(&mut flat);
        for (x, y, p) in flat.enumerate_pixels() {
            assert!((p.0[0] as i32 - 30).abs() <= 1 && (p.0[2] as i32 - 150).abs() <= 1, "at {x},{y}: {:?}", p.0);
        }
        // Twirl actually moves pixels: corners of the inner square rotate.
        let mut img = pixels();
        FilterKind::Twirl { angle: 120.0 }.apply(&mut img);
        assert_ne!(img, orig);
        let mut img = pixels();
        FilterKind::Ripple { strength: 6.0 }.apply(&mut img);
        assert_ne!(img, orig);
    }

    #[test]
    fn high_pass_turns_flat_areas_mid_grey_and_keeps_edges() {
        let mut flat = RgbaImage::from_pixel(20, 20, Rgba([200, 100, 50, 255]));
        FilterKind::HighPass { radius: 4.0 }.apply(&mut flat);
        for p in flat.pixels() {
            assert_eq!(p.0, [128, 128, 128, 255]);
        }
        let mut img = RgbaImage::from_pixel(30, 30, Rgba([100, 100, 100, 255]));
        for y in 0..30 {
            for x in 15..30 {
                img.put_pixel(x, y, Rgba([220, 220, 220, 255]));
            }
        }
        FilterKind::HighPass { radius: 3.0 }.apply(&mut img);
        assert!(img.get_pixel(15, 15).0[0] > 140, "bright side of the edge lifts: {:?}", img.get_pixel(15, 15).0);
        assert!(img.get_pixel(14, 15).0[0] < 116, "dark side of the edge dips: {:?}", img.get_pixel(14, 15).0);
        assert!((img.get_pixel(2, 15).0[0] as i32 - 128).abs() <= 2);
    }
}
