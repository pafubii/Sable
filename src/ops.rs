//! Raster operations used by the tools: brush, eraser, bucket, gradient,
//! shapes, text and simple geometric transforms.
#![allow(dead_code)] // reusable helpers kept for completeness and tests

use ab_glyph::{Font, FontArc, ScaleFont};
use image::{Rgba, RgbaImage};

use crate::doc::{blend_straight, selected, to_u8, IRect, Selection};

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    if (e1 - e0).abs() < 1e-6 {
        return if x >= e1 { 1.0 } else { 0.0 };
    }
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn norm_color(color: [u8; 3]) -> (f32, f32, f32) {
    (color[0] as f32 / 255.0, color[1] as f32 / 255.0, color[2] as f32 / 255.0)
}

#[inline]
fn put(layer: &mut RgbaImage, x: u32, y: u32, cov: f32, opacity: f32, color: [u8; 3], sel: Option<&Selection>) -> bool {
    let a = cov * opacity;
    if a <= 0.0005 || !selected(sel, x, y) {
        return false;
    }
    let (r, g, b) = norm_color(color);
    let p = layer.get_pixel_mut(x, y);
    blend_straight(p, r, g, b, a);
    true
}

// ---------------------------------------------------------------------------
// Brush / eraser
// ---------------------------------------------------------------------------

/// Soft round brush stamp. Returns the dirty pixel rect, if anything was touched.
#[allow(clippy::too_many_arguments)]
pub fn paint_stamp(
    layer: &mut RgbaImage,
    cx: f32,
    cy: f32,
    radius: f32,
    hardness: f32,
    color: [u8; 3],
    opacity: f32,
    erase: bool,
    sel: Option<&Selection>,
) -> Option<IRect> {
    let (w, h) = layer.dimensions();
    let r = radius.max(0.35);
    let x0 = (cx - r - 1.0).floor().clamp(0.0, w as f32) as u32;
    let y0 = (cy - r - 1.0).floor().clamp(0.0, h as f32) as u32;
    let x1 = (cx + r + 1.0).ceil().clamp(0.0, w as f32) as u32;
    let y1 = (cy + r + 1.0).ceil().clamp(0.0, h as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let hard = hardness.clamp(0.0, 1.0) * r * 0.92;
    let (cr, cg, cb) = norm_color(color);
    let mut any = false;
    for y in y0..y1 {
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            if d > r {
                continue;
            }
            let cov = if erase {
                // Hard edge for the eraser, with a one pixel anti-aliased rim.
                (r - d + 0.5).clamp(0.0, 1.0)
            } else {
                1.0 - smoothstep(hard, r, d)
            };
            let a = cov * opacity;
            if a <= 0.0005 {
                continue;
            }
            if !selected(sel, x, y) {
                continue;
            }
            let p = layer.get_pixel_mut(x, y);
            if erase {
                let na = p.0[3] as f32 / 255.0 * (1.0 - a);
                p.0[3] = to_u8(na);
                if p.0[3] == 0 {
                    p.0 = [0, 0, 0, 0];
                }
            } else {
                blend_straight(p, cr, cg, cb, a);
            }
            any = true;
        }
    }
    if any {
        Some(IRect::new(x0, y0, x1, y1))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_line(
    layer: &mut RgbaImage,
    from: (f32, f32),
    to: (f32, f32),
    radius: f32,
    hardness: f32,
    color: [u8; 3],
    opacity: f32,
    erase: bool,
    sel: Option<&Selection>,
) -> Option<IRect> {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let dist = (dx * dx + dy * dy).sqrt();
    let spacing = (radius.max(0.5) * 0.25).clamp(0.4, 3.0);
    let steps = (dist / spacing).ceil().max(1.0) as u32;
    let mut dirty: Option<IRect> = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = from.0 + dx * t;
        let y = from.1 + dy * t;
        if let Some(r) = paint_stamp(layer, x, y, radius, hardness, color, opacity, erase, sel) {
            dirty = Some(IRect::union(dirty, r));
        }
    }
    dirty
}

// ---------------------------------------------------------------------------
// Paint bucket
// ---------------------------------------------------------------------------

#[inline]
fn premultiplied(p: [u8; 4]) -> [f32; 4] {
    let a = p[3] as f32 / 255.0;
    [p[0] as f32 / 255.0 * a, p[1] as f32 / 255.0 * a, p[2] as f32 / 255.0 * a, a]
}

/// Contiguous flood fill (4-connected) with a tolerance from 0.0 to 1.0.
pub fn flood_fill(
    layer: &mut RgbaImage,
    sel: Option<&Selection>,
    start: (u32, u32),
    fill: [u8; 4],
    tolerance: f32,
) -> Option<IRect> {
    let (w, h) = layer.dimensions();
    if start.0 >= w || start.1 >= h {
        return None;
    }
    if let Some(s) = sel {
        if !s.contains(start.0 as f32 + 0.5, start.1 as f32 + 0.5) {
            return None;
        }
    }
    let target = layer.get_pixel(start.0, start.1).0;
    if target == fill {
        return None;
    }
    let tp = premultiplied(target);
    let tol = tolerance.clamp(0.0, 1.0);
    let matches = |p: [u8; 4]| -> bool {
        let q = premultiplied(p);
        let mut d = 0.0f32;
        for i in 0..4 {
            d = d.max((q[i] - tp[i]).abs());
        }
        d <= tol
    };
    let wu = w as usize;
    let mut visited = vec![false; wu * h as usize];
    let mut stack: Vec<(u32, u32)> = Vec::new();
    stack.push(start);
    visited[start.1 as usize * wu + start.0 as usize] = true;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (start.0, start.1, start.0, start.1);
    let mut any = false;
    while let Some((x, y)) = stack.pop() {
        let cur = layer.get_pixel(x, y).0;
        if !matches(cur) {
            continue;
        }
        layer.put_pixel(x, y, Rgba(fill));
        any = true;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
        let neighbors = [
            (x.wrapping_sub(1), y, x > 0),
            (x + 1, y, x + 1 < w),
            (x, y.wrapping_sub(1), y > 0),
            (x, y + 1, y + 1 < h),
        ];
        for (nx, ny, ok) in neighbors {
            if !ok {
                continue;
            }
            let vi = ny as usize * wu + nx as usize;
            if visited[vi] {
                continue;
            }
            if !selected(sel, nx, ny) {
                continue;
            }
            visited[vi] = true;
            if matches(layer.get_pixel(nx, ny).0) {
                stack.push((nx, ny));
            }
        }
    }
    if any {
        Some(IRect::new(min_x, min_y, max_x + 1, max_y + 1))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Gradient
// ---------------------------------------------------------------------------

/// Linear gradient from `a` to `b`; the colour fades from `fg` at `a` to `bg` at `b`.
#[allow(clippy::too_many_arguments)]
pub fn gradient(
    layer: &mut RgbaImage,
    sel: Option<&Selection>,
    a: (f32, f32),
    b: (f32, f32),
    fg: [u8; 3],
    bg: [u8; 3],
    opacity: f32,
) -> Option<IRect> {
    let (w, h) = layer.dimensions();
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len2 = dx * dx + dy * dy;
    if len2 < 1e-4 {
        return None;
    }
    let rect = match sel {
        Some(s) => s.pixel_bounds(w, h),
        None => IRect::new(0, 0, w, h),
    };
    if rect.is_empty() {
        return None;
    }
    let ca = norm_color(fg);
    let cb = norm_color(bg);
    // Pixel centres sit half a pixel inside the ramp; stretch so the first and
    // last pixel along the line land exactly on the foreground / background.
    let len = len2.sqrt();
    let inset = 0.5 / len;
    for y in rect.y0..rect.y1 {
        for x in rect.x0..rect.x1 {
            if !selected(sel, x, y) {
                continue;
            }
            let px = x as f32 + 0.5 - a.0;
            let py = y as f32 + 0.5 - a.1;
            let raw_t = ((px * dx + py * dy) / len2).clamp(0.0, 1.0);
            let t = if len > 1.0 {
                ((raw_t - inset) / (1.0 - 2.0 * inset)).clamp(0.0, 1.0)
            } else {
                raw_t
            };
            let (r, g, bl) = (ca.0 + (cb.0 - ca.0) * t, ca.1 + (cb.1 - ca.1) * t, ca.2 + (cb.2 - ca.2) * t);
            let p = layer.get_pixel_mut(x, y);
            blend_straight(p, r, g, bl, opacity.clamp(0.0, 1.0));
        }
    }
    Some(rect)
}

// ---------------------------------------------------------------------------
// Shapes (anti-aliased via signed distance fields)
// ---------------------------------------------------------------------------

fn shape_bounds(a: (f32, f32), b: (f32, f32), pad: f32, w: u32, h: u32) -> Option<IRect> {
    let x0 = (a.0.min(b.0) - pad).floor().clamp(0.0, w as f32) as u32;
    let y0 = (a.1.min(b.1) - pad).floor().clamp(0.0, h as f32) as u32;
    let x1 = (a.0.max(b.0) + pad).ceil().clamp(0.0, w as f32) as u32;
    let y1 = (a.1.max(b.1) + pad).ceil().clamp(0.0, h as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        None
    } else {
        Some(IRect::new(x0, y0, x1, y1))
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_line(
    layer: &mut RgbaImage,
    sel: Option<&Selection>,
    a: (f32, f32),
    b: (f32, f32),
    thickness: f32,
    color: [u8; 3],
    opacity: f32,
) -> Option<IRect> {
    let (w, h) = layer.dimensions();
    let half = (thickness * 0.5).max(0.5);
    let rect = shape_bounds(a, b, half + 2.0, w, h)?;
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len2 = (dx * dx + dy * dy).max(1e-6);
    for y in rect.y0..rect.y1 {
        for x in rect.x0..rect.x1 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let t = (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0);
            let cx = a.0 + dx * t;
            let cy = a.1 + dy * t;
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            let cov = (half + 0.5 - d).clamp(0.0, 1.0);
            put(layer, x, y, cov, opacity, color, sel);
        }
    }
    Some(rect)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_rect(
    layer: &mut RgbaImage,
    sel: Option<&Selection>,
    a: (f32, f32),
    b: (f32, f32),
    thickness: f32,
    filled: bool,
    color: [u8; 3],
    opacity: f32,
) -> Option<IRect> {
    let (w, h) = layer.dimensions();
    let half = (thickness * 0.5).max(0.5);
    let rect = shape_bounds(a, b, if filled { 2.0 } else { half + 2.0 }, w, h)?;
    let cx = (a.0 + b.0) * 0.5;
    let cy = (a.1 + b.1) * 0.5;
    let hw = (b.0 - a.0).abs() * 0.5;
    let hh = (b.1 - a.1).abs() * 0.5;
    for y in rect.y0..rect.y1 {
        for x in rect.x0..rect.x1 {
            let qx = (x as f32 + 0.5 - cx).abs() - hw;
            let qy = (y as f32 + 0.5 - cy).abs() - hh;
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            let inside = qx.max(qy).min(0.0);
            let sd = outside + inside; // negative inside the rectangle
            let cov = if filled {
                (0.5 - sd).clamp(0.0, 1.0)
            } else {
                (half + 0.5 - (sd + half).abs()).clamp(0.0, 1.0)
            };
            put(layer, x, y, cov, opacity, color, sel);
        }
    }
    Some(rect)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_ellipse(
    layer: &mut RgbaImage,
    sel: Option<&Selection>,
    a: (f32, f32),
    b: (f32, f32),
    thickness: f32,
    filled: bool,
    color: [u8; 3],
    opacity: f32,
) -> Option<IRect> {
    let (w, h) = layer.dimensions();
    let half = (thickness * 0.5).max(0.5);
    let rect = shape_bounds(a, b, if filled { 2.0 } else { half + 2.0 }, w, h)?;
    let cx = (a.0 + b.0) * 0.5;
    let cy = (a.1 + b.1) * 0.5;
    let rx = ((b.0 - a.0).abs() * 0.5).max(0.25);
    let ry = ((b.1 - a.1).abs() * 0.5).max(0.25);
    for y in rect.y0..rect.y1 {
        for x in rect.x0..rect.x1 {
            let nx = (x as f32 + 0.5 - cx) / rx;
            let ny = (y as f32 + 0.5 - cy) / ry;
            let k = (nx * nx + ny * ny).sqrt();
            let g = ((nx / rx).powi(2) + (ny / ry).powi(2)).sqrt().max(1e-6);
            // First-order distance estimate to the ellipse boundary.
            let sd = (k - 1.0) * k.max(1e-4) / g;
            let cov = if filled {
                (0.5 - sd).clamp(0.0, 1.0)
            } else {
                (half + 0.5 - (sd + half).abs()).clamp(0.0, 1.0)
            };
            put(layer, x, y, cov, opacity, color, sel);
        }
    }
    Some(rect)
}

// ---------------------------------------------------------------------------
// Text rasterisation
// ---------------------------------------------------------------------------

/// Rasterise text onto a transparent document-sized layer. `origin` is the top-left
/// of the text block in document pixels. Returns `None` when nothing was drawn.
pub fn render_text(
    font: &FontArc,
    text: &str,
    size: f32,
    color: [u8; 3],
    w: u32,
    h: u32,
    origin: (f32, f32),
) -> Option<RgbaImage> {
    if text.is_empty() {
        return None;
    }
    let mut img = RgbaImage::new(w, h);
    let scaled = font.as_scaled(size.max(4.0));
    let ascent = scaled.ascent();
    let line_h = size.max(4.0) * 1.25;
    let mut any = false;
    let mut pen_y = origin.1 + ascent;
    for line in text.split('\n') {
        let mut caret_x = 0.0f32;
        let mut prev: Option<ab_glyph::GlyphId> = None;
        for ch in line.chars() {
            let gid = scaled.glyph_id(ch);
            if let Some(p) = prev {
                caret_x += scaled.kern(p, gid);
            }
            prev = Some(gid);
            let glyph = gid.with_scale_and_position(size.max(4.0), ab_glyph::point(origin.0 + caret_x, pen_y));
            if let Some(g) = scaled.outline_glyph(glyph) {
                let b = g.px_bounds();
                let ox = b.min.x;
                let oy = b.min.y;
                g.draw(|gx, gy, c| {
                    if c <= 0.002 {
                        return;
                    }
                    let x = (ox + gx as f32).floor() as i32;
                    let y = (oy + gy as f32).floor() as i32;
                    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                        return;
                    }
                    let p = img.get_pixel_mut(x as u32, y as u32);
                    let da = p.0[3] as f32 / 255.0;
                    let na = c + da * (1.0 - c);
                    p.0 = [color[0], color[1], color[2], to_u8(na)];
                });
                any = true;
            }
            caret_x += scaled.h_advance(gid);
        }
        pen_y += line_h;
    }
    if any {
        Some(img)
    } else {
        None
    }
}

/// Measure the bounding box (width, height) of text for previews.
pub fn measure_text(font: &FontArc, text: &str, size: f32) -> (f32, f32) {
    let scaled = font.as_scaled(size.max(4.0));
    let mut max_w = 0.0f32;
    let mut lines = 0;
    for line in text.split('\n') {
        lines += 1;
        let mut caret = 0.0f32;
        let mut prev: Option<ab_glyph::GlyphId> = None;
        for ch in line.chars() {
            let gid = scaled.glyph_id(ch);
            if let Some(p) = prev {
                caret += scaled.kern(p, gid);
            }
            prev = Some(gid);
            caret += scaled.h_advance(gid);
        }
        max_w = max_w.max(caret);
    }
    (max_w, lines as f32 * size.max(4.0) * 1.25)
}

// ---------------------------------------------------------------------------
// Whole-buffer transforms
// ---------------------------------------------------------------------------

pub fn shift_pixels(src: &RgbaImage, dx: i32, dy: i32) -> RgbaImage {
    let (w, h) = src.dimensions();
    let mut out = RgbaImage::new(w, h);
    if dx.abs() >= w as i32 || dy.abs() >= h as i32 {
        return out;
    }
    let stride = w as usize * 4;
    let sraw: &[u8] = src.as_raw();
    let draw: &mut [u8] = &mut out;
    let x_start = (-dx).max(0);
    let x_end = (w as i32 - dx).min(w as i32);
    if x_end <= x_start {
        return out;
    }
    let len = (x_end - x_start) as usize * 4;
    for sy in 0..h as i32 {
        let ny = sy + dy;
        if ny < 0 || ny >= h as i32 {
            continue;
        }
        let s = sy as usize * stride + x_start as usize * 4;
        let d = ny as usize * stride + (x_start + dx) as usize * 4;
        draw[d..d + len].copy_from_slice(&sraw[s..s + len]);
    }
    out
}

pub fn flip_horizontal(src: &RgbaImage) -> RgbaImage {
    let (w, h) = src.dimensions();
    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            out.put_pixel(w - 1 - x, y, *src.get_pixel(x, y));
        }
    }
    out
}

pub fn flip_vertical(src: &RgbaImage) -> RgbaImage {
    let (w, h) = src.dimensions();
    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            out.put_pixel(x, h - 1 - y, *src.get_pixel(x, y));
        }
    }
    out
}

/// Rotate 90 degrees clockwise (width and height are swapped).
pub fn rotate_cw(src: &RgbaImage) -> RgbaImage {
    let (w, h) = src.dimensions();
    let mut out = RgbaImage::new(h, w);
    for y in 0..h {
        for x in 0..w {
            out.put_pixel(h - 1 - y, x, *src.get_pixel(x, y));
        }
    }
    out
}

/// Rotate 90 degrees counter-clockwise (width and height are swapped).
pub fn rotate_ccw(src: &RgbaImage) -> RgbaImage {
    let (w, h) = src.dimensions();
    let mut out = RgbaImage::new(h, w);
    for y in 0..h {
        for x in 0..w {
            out.put_pixel(y, w - 1 - x, *src.get_pixel(x, y));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Magic wand
// ---------------------------------------------------------------------------

/// Build a document-sized selection mask of pixels whose premultiplied colour
/// is within `tolerance` of the clicked pixel. Contiguous mode only follows
/// connected pixels; otherwise every similar pixel in the layer is selected.
pub fn magic_wand_mask(layer: &RgbaImage, start: (u32, u32), tolerance: f32, contiguous: bool) -> Option<Vec<u8>> {
    let (w, h) = layer.dimensions();
    if start.0 >= w || start.1 >= h {
        return None;
    }
    let tp = premultiplied(layer.get_pixel(start.0, start.1).0);
    let tol = tolerance.clamp(0.0, 1.0);
    let matches = |p: [u8; 4]| -> bool {
        let q = premultiplied(p);
        let mut d = 0.0f32;
        for i in 0..4 {
            d = d.max((q[i] - tp[i]).abs());
        }
        d <= tol
    };
    let wu = w as usize;
    let mut mask = vec![0u8; wu * h as usize];
    if contiguous {
        let mut stack = vec![start];
        mask[start.1 as usize * wu + start.0 as usize] = 1;
        while let Some((x, y)) = stack.pop() {
            let neighbors = [
                (x.wrapping_sub(1), y, x > 0),
                (x + 1, y, x + 1 < w),
                (x, y.wrapping_sub(1), y > 0),
                (x, y + 1, y + 1 < h),
            ];
            for (nx, ny, ok) in neighbors {
                if !ok {
                    continue;
                }
                let vi = ny as usize * wu + nx as usize;
                if mask[vi] != 0 {
                    continue;
                }
                if matches(layer.get_pixel(nx, ny).0) {
                    mask[vi] = 1;
                    stack.push((nx, ny));
                }
            }
        }
    } else {
        for (x, y, p) in layer.enumerate_pixels() {
            if matches(p.0) {
                mask[y as usize * wu + x as usize] = 1;
            }
        }
    }
    Some(mask)
}

// ---------------------------------------------------------------------------
// Clone stamp
// ---------------------------------------------------------------------------

/// One clone-stamp dab. Pixels are read from `base` (the layer as it was before
/// the stroke) at an offset of `offset` pixels and blended with a soft round
/// brush, so the clone source never feeds back into itself.
#[allow(clippy::too_many_arguments)]
pub fn clone_stamp(
    layer: &mut RgbaImage,
    base: &RgbaImage,
    cx: f32,
    cy: f32,
    offset: (f32, f32),
    radius: f32,
    hardness: f32,
    opacity: f32,
    sel: Option<&Selection>,
) -> Option<IRect> {
    let (w, h) = layer.dimensions();
    let r = radius.max(0.35);
    let x0 = (cx - r - 1.0).floor().clamp(0.0, w as f32) as u32;
    let y0 = (cy - r - 1.0).floor().clamp(0.0, h as f32) as u32;
    let x1 = (cx + r + 1.0).ceil().clamp(0.0, w as f32) as u32;
    let y1 = (cy + r + 1.0).ceil().clamp(0.0, h as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let hard = hardness.clamp(0.0, 1.0) * r * 0.92;
    let mut any = false;
    for y in y0..y1 {
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            if d > r {
                continue;
            }
            let cov = 1.0 - smoothstep(hard, r, d);
            if cov * opacity <= 0.0005 || !selected(sel, x, y) {
                continue;
            }
            let sx = (x as f32 + 0.5 + offset.0).floor() as i64;
            let sy = (y as f32 + 0.5 + offset.1).floor() as i64;
            if sx < 0 || sy < 0 || sx >= base.width() as i64 || sy >= base.height() as i64 {
                continue;
            }
            let s = base.get_pixel(sx as u32, sy as u32).0;
            if s[3] == 0 {
                continue;
            }
            let a = cov * opacity * (s[3] as f32 / 255.0);
            let p = layer.get_pixel_mut(x, y);
            blend_straight(p, s[0] as f32 / 255.0, s[1] as f32 / 255.0, s[2] as f32 / 255.0, a);
            any = true;
        }
    }
    if any {
        Some(IRect::new(x0, y0, x1, y1))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub fn clone_line(
    layer: &mut RgbaImage,
    base: &RgbaImage,
    from: (f32, f32),
    to: (f32, f32),
    offset: (f32, f32),
    radius: f32,
    hardness: f32,
    opacity: f32,
    sel: Option<&Selection>,
) -> Option<IRect> {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let dist = (dx * dx + dy * dy).sqrt();
    let spacing = (radius.max(0.5) * 0.25).clamp(0.4, 3.0);
    let steps = (dist / spacing).ceil().max(1.0) as u32;
    let mut dirty: Option<IRect> = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = from.0 + dx * t;
        let y = from.1 + dy * t;
        if let Some(r) = clone_stamp(layer, base, x, y, offset, radius, hardness, opacity, sel) {
            dirty = Some(IRect::union(dirty, r));
        }
    }
    dirty
}

// ---------------------------------------------------------------------------
// Dodge / burn
// ---------------------------------------------------------------------------

/// Soft round dodge (lighten) or burn (darken) dab.
#[allow(clippy::too_many_arguments)]
pub fn dodge_burn_stamp(
    layer: &mut RgbaImage,
    cx: f32,
    cy: f32,
    radius: f32,
    hardness: f32,
    opacity: f32,
    burn: bool,
    sel: Option<&Selection>,
) -> Option<IRect> {
    let (w, h) = layer.dimensions();
    let r = radius.max(0.35);
    let x0 = (cx - r - 1.0).floor().clamp(0.0, w as f32) as u32;
    let y0 = (cy - r - 1.0).floor().clamp(0.0, h as f32) as u32;
    let x1 = (cx + r + 1.0).ceil().clamp(0.0, w as f32) as u32;
    let y1 = (cy + r + 1.0).ceil().clamp(0.0, h as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let hard = hardness.clamp(0.0, 1.0) * r * 0.92;
    let mut any = false;
    for y in y0..y1 {
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            if d > r {
                continue;
            }
            let cov = 1.0 - smoothstep(hard, r, d);
            let k = cov * opacity * 0.55;
            if k <= 0.0005 || !selected(sel, x, y) {
                continue;
            }
            let p = layer.get_pixel_mut(x, y);
            if p.0[3] == 0 {
                continue;
            }
            for ch in 0..3 {
                let c = p.0[ch] as f32 / 255.0;
                let v = if burn { c * (1.0 - k) } else { c + (1.0 - c) * k };
                p.0[ch] = to_u8(v);
            }
            any = true;
        }
    }
    if any {
        Some(IRect::new(x0, y0, x1, y1))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub fn dodge_burn_line(
    layer: &mut RgbaImage,
    from: (f32, f32),
    to: (f32, f32),
    radius: f32,
    hardness: f32,
    opacity: f32,
    burn: bool,
    sel: Option<&Selection>,
) -> Option<IRect> {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let dist = (dx * dx + dy * dy).sqrt();
    let spacing = (radius.max(0.5) * 0.25).clamp(0.4, 3.0);
    let steps = (dist / spacing).ceil().max(1.0) as u32;
    let mut dirty: Option<IRect> = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = from.0 + dx * t;
        let y = from.1 + dy * t;
        if let Some(r) = dodge_burn_stamp(layer, x, y, radius, hardness, opacity, burn, sel) {
            dirty = Some(IRect::union(dirty, r));
        }
    }
    dirty
}

// ---------------------------------------------------------------------------
// Stroke (outline) along a selection boundary
// ---------------------------------------------------------------------------

/// Paint an anti-aliased outline of `width` pixels centred on the selection
/// boundary. Uses a signed distance transform so any mask (rectangles, lasso
/// shapes, magic-wand selections) gets a smooth stroke.
pub fn stroke_selection(
    layer: &mut RgbaImage,
    sel: &Selection,
    width: f32,
    color: [u8; 3],
    opacity: f32,
) -> Option<IRect> {
    let (w, h) = layer.dimensions();
    let b = sel.bounds();
    if b.is_empty() {
        return None;
    }
    let half = (width * 0.5).max(0.5);
    let pad = half.ceil() as i32 + 2;
    let r = b.expand(pad, w, h);
    let rw = r.width() as usize;
    let rh = r.height() as usize;
    let n = rw * rh;
    if n == 0 {
        return None;
    }
    let inside = |x: i64, y: i64| -> bool {
        x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && sel.inside(x as u32, y as u32)
    };
    const INF: f32 = 1e9;
    let mut dist = vec![INF; n];
    let mut sign = vec![0i8; n];
    for ly in 0..rh {
        for lx in 0..rw {
            let gx = r.x0 as i64 + lx as i64;
            let gy = r.y0 as i64 + ly as i64;
            let ins = inside(gx, gy);
            sign[ly * rw + lx] = if ins { 1 } else { -1 };
            if ins != inside(gx - 1, gy)
                || ins != inside(gx + 1, gy)
                || ins != inside(gx, gy - 1)
                || ins != inside(gx, gy + 1)
            {
                dist[ly * rw + lx] = 0.0;
            }
        }
    }
    // Two-pass chamfer distance transform (3-4 style with exact square root of 2).
    let d1 = 1.0f32;
    let d2 = std::f32::consts::SQRT_2;
    for ly in 0..rh {
        for lx in 0..rw {
            let mut d = dist[ly * rw + lx];
            if lx > 0 {
                d = d.min(dist[ly * rw + lx - 1] + d1);
            }
            if ly > 0 {
                d = d.min(dist[(ly - 1) * rw + lx] + d1);
                if lx > 0 {
                    d = d.min(dist[(ly - 1) * rw + lx - 1] + d2);
                }
                if lx + 1 < rw {
                    d = d.min(dist[(ly - 1) * rw + lx + 1] + d2);
                }
            }
            dist[ly * rw + lx] = d;
        }
    }
    for ly in (0..rh).rev() {
        for lx in (0..rw).rev() {
            let mut d = dist[ly * rw + lx];
            if lx + 1 < rw {
                d = d.min(dist[ly * rw + lx + 1] + d1);
            }
            if ly + 1 < rh {
                d = d.min(dist[(ly + 1) * rw + lx] + d1);
                if lx + 1 < rw {
                    d = d.min(dist[(ly + 1) * rw + lx + 1] + d2);
                }
                if lx > 0 {
                    d = d.min(dist[(ly + 1) * rw + lx - 1] + d2);
                }
            }
            dist[ly * rw + lx] = d;
        }
    }
    let (cr, cg, cb) = norm_color(color);
    let mut any = false;
    for ly in 0..rh {
        for lx in 0..rw {
            let sd = dist[ly * rw + lx] * sign[ly * rw + lx] as f32; // + inside, - outside
            let cov = (half + 0.5 - sd.abs()).clamp(0.0, 1.0);
            if cov <= 0.0005 {
                continue;
            }
            let p = layer.get_pixel_mut(r.x0 + lx as u32, r.y0 + ly as u32);
            blend_straight(p, cr, cg, cb, cov * opacity);
            any = true;
        }
    }
    if any {
        Some(r)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Free transform
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct TransformParams {
    /// Scale in percent (100 = unchanged).
    pub scale_x: f32,
    pub scale_y: f32,
    /// Clockwise rotation in degrees.
    pub angle_deg: f32,
    /// Translation in pixels.
    pub offset_x: f32,
    pub offset_y: f32,
}

impl TransformParams {
    pub fn identity() -> Self {
        Self { scale_x: 100.0, scale_y: 100.0, angle_deg: 0.0, offset_x: 0.0, offset_y: 0.0 }
    }

    pub fn is_identity(&self) -> bool {
        (self.scale_x - 100.0).abs() < 1e-4
            && (self.scale_y - 100.0).abs() < 1e-4
            && self.angle_deg.abs() < 1e-4
            && self.offset_x.abs() < 1e-4
            && self.offset_y.abs() < 1e-4
    }
}

/// Scale, rotate and move a whole layer around its centre with bilinear
/// resampling. Areas that fall outside the original layer become transparent.
pub fn transform_layer(src: &RgbaImage, p: &TransformParams) -> RgbaImage {
    let (w, h) = src.dimensions();
    if p.is_identity() || w == 0 || h == 0 {
        return src.clone();
    }
    let wu = w as usize;
    let n = wu * h as usize;
    let mut prem = vec![[0f32; 4]; n];
    for (i, px) in src.pixels().enumerate() {
        let a = px.0[3] as f32 / 255.0;
        prem[i] = [
            px.0[0] as f32 / 255.0 * a,
            px.0[1] as f32 / 255.0 * a,
            px.0[2] as f32 / 255.0 * a,
            a,
        ];
    }
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let rad = p.angle_deg.to_radians();
    let (sn, cs) = rad.sin_cos();
    let sx = (p.scale_x / 100.0).max(1e-3);
    let sy = (p.scale_y / 100.0).max(1e-3);
    let sample = |fx: f32, fy: f32| -> [f32; 4] {
        if fx < -1.0 || fy < -1.0 || fx > w as f32 || fy > h as f32 {
            return [0.0; 4];
        }
        let x0 = fx.floor() as i32;
        let y0 = fy.floor() as i32;
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let mut acc = [0f32; 4];
        let taps = [
            (0, 0, (1.0 - tx) * (1.0 - ty)),
            (1, 0, tx * (1.0 - ty)),
            (0, 1, (1.0 - tx) * ty),
            (1, 1, tx * ty),
        ];
        for (dx, dy, wgt) in taps {
            if wgt <= 0.0 {
                continue;
            }
            let xx = x0 + dx;
            let yy = y0 + dy;
            if xx >= 0 && yy >= 0 && xx < w as i32 && yy < h as i32 {
                let s = prem[yy as usize * wu + xx as usize];
                for c in 0..4 {
                    acc[c] += s[c] * wgt;
                }
            }
        }
        acc
    };
    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 + 0.5 - cx - p.offset_x;
            let dy = y as f32 + 0.5 - cy - p.offset_y;
            // Inverse rotation, then inverse scale, around the layer centre.
            let rx = dx * cs + dy * sn;
            let ry = -dx * sn + dy * cs;
            let src_x = rx / sx + cx - 0.5;
            let src_y = ry / sy + cy - 0.5;
            let s = sample(src_x, src_y);
            let a = s[3].clamp(0.0, 1.0);
            let (r, g, b) = if a > 1e-4 {
                ((s[0] / a).clamp(0.0, 1.0), (s[1] / a).clamp(0.0, 1.0), (s[2] / a).clamp(0.0, 1.0))
            } else {
                (0.0, 0.0, 0.0)
            };
            out.put_pixel(x, y, Rgba([to_u8(r), to_u8(g), to_u8(b), to_u8(a)]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]))
    }

    #[test]
    fn brush_center_is_opaque_black() {
        let mut img = blank(32, 32);
        let r = paint_stamp(&mut img, 16.0, 16.0, 5.0, 1.0, [0, 0, 0], 1.0, false, None);
        assert!(r.is_some());
        assert_eq!(img.get_pixel(16, 16).0, [0, 0, 0, 255]);
        assert_eq!(img.get_pixel(0, 0).0, [255, 255, 255, 255]);
    }

    #[test]
    fn brush_respects_selection() {
        let mut img = blank(32, 32);
        let sel = Selection::rect(0.0, 0.0, 16.0, 32.0, 32, 32).unwrap();
        paint_stamp(&mut img, 16.0, 16.0, 6.0, 1.0, [0, 0, 0], 1.0, false, Some(&sel));
        assert_eq!(img.get_pixel(17, 16).0, [255, 255, 255, 255]);
        assert_eq!(img.get_pixel(14, 16).0, [0, 0, 0, 255]);
    }

    #[test]
    fn magic_wand_selects_similar_region() {
        let mut img = RgbaImage::from_pixel(10, 10, Rgba([255, 255, 255, 255]));
        for y in 2..6 {
            for x in 2..6 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        let mask = magic_wand_mask(&img, (3, 3), 0.05, true).unwrap();
        let count = mask.iter().filter(|m| **m != 0).count();
        assert_eq!(count, 16);
        // Non-contiguous mode also picks up nothing extra here.
        let all = magic_wand_mask(&img, (0, 0), 0.05, false).unwrap();
        assert_eq!(all.iter().filter(|m| **m != 0).count(), 84);
    }

    #[test]
    fn clone_stamp_copies_offset_pixels() {
        let mut layer = blank(20, 20);
        layer.put_pixel(2, 2, Rgba([0, 0, 0, 255]));
        let base = layer.clone();
        clone_stamp(&mut layer, &base, 12.5, 12.5, (-10.0, -10.0), 1.5, 1.0, 1.0, None);
        assert_eq!(layer.get_pixel(12, 12).0, [0, 0, 0, 255]);
    }

    #[test]
    fn dodge_and_burn_lighten_and_darken() {
        let mut img = RgbaImage::from_pixel(16, 16, Rgba([120, 120, 120, 255]));
        dodge_burn_stamp(&mut img, 8.0, 8.0, 5.0, 1.0, 1.0, false, None);
        let d = img.get_pixel(8, 8).0[0];
        assert!(d > 120, "dodged to {d}");
        let mut img2 = RgbaImage::from_pixel(16, 16, Rgba([120, 120, 120, 255]));
        dodge_burn_stamp(&mut img2, 8.0, 8.0, 5.0, 1.0, 1.0, true, None);
        let b = img2.get_pixel(8, 8).0[0];
        assert!(b < 120, "burned to {b}");
    }

    #[test]
    fn stroke_selection_outlines_mask() {
        let mut img = blank(24, 24);
        let sel = Selection::rect(6.0, 6.0, 18.0, 18.0, 24, 24).unwrap();
        stroke_selection(&mut img, &sel, 2.0, [0, 0, 0], 1.0);
        // On the edge: painted; just inside the middle or far outside: untouched.
        assert!(img.get_pixel(6, 6).0[0] < 128);
        assert_eq!(img.get_pixel(12, 12).0, [255, 255, 255, 255]);
        assert_eq!(img.get_pixel(2, 12).0, [255, 255, 255, 255]);
    }

    #[test]
    fn transform_scales_and_rotates() {
        let mut src = RgbaImage::new(20, 20);
        for y in 0..20 {
            for x in 0..20 {
                src.put_pixel(x, y, Rgba([10, 10, 10, 255]));
            }
        }
        // Shrink to 50%: corners become transparent, centre stays.
        let p = TransformParams { scale_x: 50.0, scale_y: 50.0, angle_deg: 0.0, offset_x: 0.0, offset_y: 0.0 };
        let out = transform_layer(&src, &p);
        assert_eq!(out.get_pixel(0, 0).0[3], 0);
        assert_eq!(out.get_pixel(10, 10).0[3], 255);
        // Move right by 5 px.
        let p2 = TransformParams { offset_x: 5.0, ..TransformParams::identity() };
        let moved = transform_layer(&src, &p2);
        assert_eq!(moved.get_pixel(2, 10).0[3], 0);
        assert_eq!(moved.get_pixel(18, 10).0[3], 255);
        // 180 degree rotation keeps a symmetric image centred.
        let p3 = TransformParams { angle_deg: 180.0, ..TransformParams::identity() };
        let rot = transform_layer(&src, &p3);
        assert_eq!(rot.get_pixel(10, 10).0[3], 255);
    }

    #[test]
    fn eraser_removes_alpha() {
        let mut img = blank(16, 16);
        paint_stamp(&mut img, 8.0, 8.0, 4.0, 1.0, [0, 0, 0], 1.0, true, None);
        assert_eq!(img.get_pixel(8, 8).0[3], 0);
    }

    #[test]
    fn paint_line_connects_points() {
        let mut img = blank(64, 64);
        paint_line(&mut img, (8.0, 8.0), (56.0, 56.0), 2.0, 1.0, [0, 0, 0], 1.0, false, None);
        assert!(img.get_pixel(32, 32).0[0] < 40);
        assert_eq!(img.get_pixel(32, 8).0[0], 255);
    }

    #[test]
    fn flood_fill_region() {
        let mut img = blank(16, 16);
        for y in 0..16 {
            img.put_pixel(8, y, Rgba([0, 0, 0, 255]));
        }
        let r = flood_fill(&mut img, None, (2, 2), [0, 0, 0, 255], 0.05).unwrap();
        assert_eq!(r, IRect::new(0, 0, 8, 16));
        assert_eq!(img.get_pixel(7, 7).0, [0, 0, 0, 255]);
        assert_eq!(img.get_pixel(8, 7).0, [0, 0, 0, 255]);
        assert_eq!(img.get_pixel(9, 7).0, [255, 255, 255, 255]);
    }

    #[test]
    fn flood_fill_tolerance() {
        let mut img = RgbaImage::from_pixel(6, 6, Rgba([100, 100, 100, 255]));
        img.put_pixel(3, 3, Rgba([120, 100, 100, 255]));
        img.put_pixel(4, 3, Rgba([250, 250, 250, 255]));
        let r = flood_fill(&mut img, None, (0, 0), [0, 0, 0, 255], 0.1).unwrap();
        // The lone bright pixel blocks nothing else, so the fill wraps around it.
        assert_eq!(r, IRect::new(0, 0, 6, 6));
        assert_eq!(img.get_pixel(3, 3).0, [0, 0, 0, 255]);
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(img.get_pixel(4, 3).0, [250, 250, 250, 255]);
    }

    #[test]
    fn gradient_endpoints() {
        let mut img = blank(10, 1);
        gradient(&mut img, None, (0.0, 0.5), (10.0, 0.5), [0, 0, 0], [255, 255, 255], 1.0).unwrap();
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(img.get_pixel(9, 0).0, [255, 255, 255, 255]);
        let mid = img.get_pixel(5, 0).0[0];
        assert!((100..=155).contains(&mid));
    }

    #[test]
    fn shapes_draw() {
        let mut img = RgbaImage::new(40, 40);
        draw_rect(&mut img, None, (5.0, 5.0), (35.0, 35.0), 1.0, false, [0, 0, 0], 1.0).unwrap();
        assert_eq!(img.get_pixel(5, 20).0[3], 255);
        assert_eq!(img.get_pixel(20, 20).0[3], 0);
        draw_ellipse(&mut img, None, (10.0, 10.0), (30.0, 30.0), 1.0, true, [0, 0, 0], 1.0).unwrap();
        assert_eq!(img.get_pixel(20, 20).0, [0, 0, 0, 255]);
        assert_eq!(img.get_pixel(11, 11).0[3], 0);
    }

    #[test]
    fn line_and_shifts() {
        let mut img = RgbaImage::new(40, 40);
        draw_line(&mut img, None, (4.0, 20.0), (36.0, 20.0), 3.0, [0, 0, 0], 1.0).unwrap();
        assert_eq!(img.get_pixel(20, 20).0, [0, 0, 0, 255]);
        assert_eq!(img.get_pixel(20, 10).0[3], 0);
        let shifted = shift_pixels(&img, 5, -3);
        assert_eq!(shifted.get_pixel(25, 17).0, [0, 0, 0, 255]);
        assert_eq!(shifted.get_pixel(2, 17).0[3], 0);
    }

    #[test]
    fn rotations_and_flips() {
        let mut img = RgbaImage::new(3, 2);
        img.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        let cw = rotate_cw(&img);
        assert_eq!(cw.dimensions(), (2, 3));
        assert_eq!(cw.get_pixel(1, 0).0, [255, 0, 0, 255]);
        let ccw = rotate_ccw(&img);
        assert_eq!(ccw.dimensions(), (2, 3));
        assert_eq!(ccw.get_pixel(0, 2).0, [255, 0, 0, 255]);
        let back = rotate_ccw(&cw);
        assert_eq!(back.get_pixel(0, 0).0, [255, 0, 0, 255]);
        let f = flip_horizontal(&img);
        assert_eq!(f.get_pixel(2, 0).0, [255, 0, 0, 255]);
        let v = flip_vertical(&img);
        assert_eq!(v.get_pixel(0, 1).0, [255, 0, 0, 255]);
    }
}
