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
        let sel = Selection::new(crate::doc::SelShape::Rect, 0.0, 0.0, 16.0, 32.0, false);
        paint_stamp(&mut img, 16.0, 16.0, 6.0, 1.0, [0, 0, 0], 1.0, false, Some(&sel));
        assert_eq!(img.get_pixel(17, 16).0, [255, 255, 255, 255]);
        assert_eq!(img.get_pixel(14, 16).0, [0, 0, 0, 255]);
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
