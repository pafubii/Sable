//! Core document model: layers, selections, blending and the undo history.
#![allow(dead_code)] // reusable helpers kept for completeness and tests

use std::sync::Arc;

use image::{Rgba, RgbaImage};

/// Hard limits that keep the editor responsive on ordinary machines.
pub const MAX_DIM: u32 = 8192;
pub const MAX_PIXELS: u64 = 30_000_000;
pub const HISTORY_LIMIT: usize = 60;
/// Default animation playback speed (frames per second).
pub const DEFAULT_FPS: u32 = 12;
/// Highest playback speed the timeline allows.
pub const MAX_FPS: u32 = 60;
/// Frame ids restored from disk start here, clear of the layer id counter.
pub const FRAME_ID_BASE: u64 = 1 << 62;

// ---------------------------------------------------------------------------
// Blend modes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendMode {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    Add,
    Difference,
    // Appended after the original eight so `.sbl` blend indices stay stable.
    ColorDodge,
    ColorBurn,
    LinearBurn,
    HardLight,
    SoftLight,
    VividLight,
    LinearLight,
    PinLight,
    Subtract,
    Divide,
    Exclusion,
}

impl BlendMode {
    pub const ALL: [BlendMode; 19] = [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
        BlendMode::Add,
        BlendMode::Difference,
        BlendMode::ColorDodge,
        BlendMode::ColorBurn,
        BlendMode::LinearBurn,
        BlendMode::HardLight,
        BlendMode::SoftLight,
        BlendMode::VividLight,
        BlendMode::LinearLight,
        BlendMode::PinLight,
        BlendMode::Subtract,
        BlendMode::Divide,
        BlendMode::Exclusion,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BlendMode::Normal => "Normal",
            BlendMode::Multiply => "Multiply",
            BlendMode::Screen => "Screen",
            BlendMode::Overlay => "Overlay",
            BlendMode::Darken => "Darken",
            BlendMode::Lighten => "Lighten",
            BlendMode::Add => "Add",
            BlendMode::Difference => "Difference",
            BlendMode::ColorDodge => "Color Dodge",
            BlendMode::ColorBurn => "Color Burn",
            BlendMode::LinearBurn => "Linear Burn",
            BlendMode::HardLight => "Hard Light",
            BlendMode::SoftLight => "Soft Light",
            BlendMode::VividLight => "Vivid Light",
            BlendMode::LinearLight => "Linear Light",
            BlendMode::PinLight => "Pin Light",
            BlendMode::Subtract => "Subtract",
            BlendMode::Divide => "Divide",
            BlendMode::Exclusion => "Exclusion",
        }
    }

    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|m| *m == self).unwrap_or(0) as u8
    }

    pub fn from_index(i: u8) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or(BlendMode::Normal)
    }
}

#[inline]
fn blend_channel(mode: BlendMode, b: f32, s: f32) -> f32 {
    match mode {
        BlendMode::Normal => s,
        BlendMode::Multiply => b * s,
        BlendMode::Screen => b + s - b * s,
        BlendMode::Overlay => {
            if b < 0.5 {
                2.0 * b * s
            } else {
                1.0 - 2.0 * (1.0 - b) * (1.0 - s)
            }
        }
        BlendMode::Darken => b.min(s),
        BlendMode::Lighten => b.max(s),
        BlendMode::Add => (b + s).min(1.0),
        BlendMode::Difference => (b - s).abs(),
        // Separable modes follow the Photoshop/W3C compositing formulas, with
        // backdrop `b` and source `s` in 0..1.
        BlendMode::ColorDodge => {
            if s >= 1.0 {
                1.0
            } else {
                (b / (1.0 - s)).min(1.0)
            }
        }
        BlendMode::ColorBurn => {
            if s <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - b) / s).min(1.0)
            }
        }
        BlendMode::LinearBurn => (b + s - 1.0).max(0.0),
        BlendMode::HardLight => {
            if s < 0.5 {
                2.0 * b * s
            } else {
                1.0 - 2.0 * (1.0 - b) * (1.0 - s)
            }
        }
        BlendMode::SoftLight => {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
                b + (2.0 * s - 1.0) * (d - b)
            }
        }
        BlendMode::VividLight => {
            if s <= 0.5 {
                // Color burn with the source doubled.
                let s2 = 2.0 * s;
                if s2 <= 0.0 {
                    0.0
                } else {
                    1.0 - ((1.0 - b) / s2).min(1.0)
                }
            } else {
                // Color dodge with the source doubled and inverted.
                let s2 = 2.0 * (1.0 - s);
                if s2 <= 0.0 {
                    1.0
                } else {
                    (b / s2).min(1.0)
                }
            }
        }
        BlendMode::LinearLight => (b + 2.0 * s - 1.0).max(0.0),
        BlendMode::PinLight => {
            if s < 0.5 {
                b.min(2.0 * s)
            } else {
                b.max(2.0 * s - 1.0)
            }
        }
        BlendMode::Subtract => (b - s).max(0.0),
        BlendMode::Divide => {
            if s <= 0.0 {
                1.0
            } else {
                (b / s).min(1.0)
            }
        }
        BlendMode::Exclusion => b + s - 2.0 * b * s,
    }
}

#[inline]
pub fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Source-over composite of straight-alpha RGBA pixels with a blend mode.
#[inline]
pub fn blended(dst: [u8; 4], src: [u8; 4], opacity: f32, mode: BlendMode) -> [u8; 4] {
    let sa = src[3] as f32 / 255.0 * opacity;
    if sa <= 0.0 {
        return dst;
    }
    if sa >= 1.0 && mode == BlendMode::Normal {
        return [src[0], src[1], src[2], 255];
    }
    let da = dst[3] as f32 / 255.0;
    if sa >= 1.0 && da <= 0.0 {
        return src;
    }
    let sr = src[0] as f32 / 255.0;
    let sg = src[1] as f32 / 255.0;
    let sb = src[2] as f32 / 255.0;
    let dr = dst[0] as f32 / 255.0;
    let dg = dst[1] as f32 / 255.0;
    let db = dst[2] as f32 / 255.0;

    // Where the backdrop is transparent the blend mode fades out so that
    // semi-transparent layer edges do not pick up a dark fringe.
    let mix = |b: f32, s: f32| (1.0 - da) * s + da * blend_channel(mode, b, s);
    let cr = mix(dr, sr);
    let cg = mix(dg, sg);
    let cb = mix(db, sb);

    let oa = sa + da * (1.0 - sa);
    if oa <= 0.0 {
        return [0, 0, 0, 0];
    }
    let back = da * (1.0 - sa);
    let or = (sa * cr + back * dr) / oa;
    let og = (sa * cg + back * dg) / oa;
    let ob = (sa * cb + back * db) / oa;
    [to_u8(or), to_u8(og), to_u8(ob), to_u8(oa)]
}

/// Blend a source pixel with *straight* colour and alpha over a destination pixel.
#[inline]
pub fn blend_straight(dst: &mut Rgba<u8>, r: f32, g: f32, b: f32, a: f32) {
    let res = blended(dst.0, [to_u8(r), to_u8(g), to_u8(b), to_u8(a)], 1.0, BlendMode::Normal);
    dst.0 = res;
}

// ---------------------------------------------------------------------------
// Integer rectangles
// ---------------------------------------------------------------------------

/// Half-open pixel rectangle: x in x0..x1, y in y0..y1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IRect {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl IRect {
    pub fn new(x0: u32, y0: u32, x1: u32, y1: u32) -> Self {
        Self {
            x0: x0.min(x1),
            y0: y0.min(y1),
            x1: x0.max(x1),
            y1: y0.max(y1),
        }
    }

    pub fn width(&self) -> u32 {
        self.x1.saturating_sub(self.x0)
    }

    pub fn height(&self) -> u32 {
        self.y1.saturating_sub(self.y0)
    }

    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub fn area(&self) -> u64 {
        self.width() as u64 * self.height() as u64
    }

    /// Smallest pixel rect covering the float rectangle, clamped to the document.
    pub fn from_f32_clamped(xa: f32, ya: f32, xb: f32, yb: f32, w: u32, h: u32) -> Self {
        let a = xa.min(xb).floor().clamp(0.0, w as f32) as u32;
        let b = xa.max(xb).ceil().clamp(0.0, w as f32) as u32;
        let c = ya.min(yb).floor().clamp(0.0, h as f32) as u32;
        let d = ya.max(yb).ceil().clamp(0.0, h as f32) as u32;
        Self { x0: a, y0: c, x1: b, y1: d }
    }

    pub fn expand(&self, margin: i32, w: u32, h: u32) -> Self {
        let x0 = (self.x0 as i32 - margin).clamp(0, w as i32) as u32;
        let y0 = (self.y0 as i32 - margin).clamp(0, h as i32) as u32;
        let x1 = (self.x1 as i32 + margin).clamp(0, w as i32) as u32;
        let y1 = (self.y1 as i32 + margin).clamp(0, h as i32) as u32;
        Self { x0, y0, x1, y1 }
    }

    pub fn intersect(&self, other: &IRect) -> Option<IRect> {
        let r = IRect {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        };
        if r.is_empty() {
            None
        } else {
            Some(r)
        }
    }

    pub fn union(a: Option<IRect>, b: IRect) -> IRect {
        if b.is_empty() {
            return a.unwrap_or(b);
        }
        match a {
            Some(a) if !a.is_empty() => IRect {
                x0: a.x0.min(b.x0),
                y0: a.y0.min(b.y0),
                x1: a.x1.max(b.x1),
                y1: a.y1.max(b.y1),
            },
            _ => b,
        }
    }
}

pub fn extract_region(img: &RgbaImage, rect: IRect) -> Vec<u8> {
    let rw = rect.width() as usize;
    let rh = rect.height() as usize;
    let mut out = Vec::with_capacity(rw * rh * 4);
    if rect.is_empty() {
        return out;
    }
    let raw = img.as_raw();
    let stride = img.width() as usize * 4;
    for y in rect.y0..rect.y1 {
        let start = y as usize * stride + rect.x0 as usize * 4;
        out.extend_from_slice(&raw[start..start + rw * 4]);
    }
    out
}

pub fn write_region(img: &mut RgbaImage, rect: IRect, data: &[u8]) {
    if rect.is_empty() {
        return;
    }
    let rw = rect.width() as usize;
    let rh = rect.height() as usize;
    if data.len() < rw * rh * 4 {
        return;
    }
    let stride = img.width() as usize * 4;
    let raw: &mut [u8] = &mut *img;
    for (row, y) in (rect.y0..rect.y1).enumerate() {
        let start = y as usize * stride + rect.x0 as usize * 4;
        raw[start..start + rw * 4].copy_from_slice(&data[row * rw * 4..(row + 1) * rw * 4]);
    }
}

// ---------------------------------------------------------------------------
// Selection
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelShape {
    Rect,
    Ellipse,
}

/// A pixel-mask selection with a cached outline. Rectangular, elliptical,
/// lasso and magic-wand selections all share this representation, so every
/// tool, filter and history snapshot can treat them the same way.
#[derive(Clone, Debug)]
pub struct Selection {
    w: u32,
    h: u32,
    bounds: IRect,
    mask: Arc<Vec<u8>>,
    count: u64,
    outline: Arc<Vec<[(f32, f32); 2]>>,
}

impl PartialEq for Selection {
    fn eq(&self, other: &Self) -> bool {
        self.w == other.w && self.h == other.h && self.bounds == other.bounds && Arc::ptr_eq(&self.mask, &other.mask)
    }
}

const MAX_OUTLINE_SEGMENTS: usize = 60_000;

/// Trace the boundary of a mask as axis-aligned segments. Horizontal runs are
/// merged so a rectangular selection is just four segments.
fn outline_segments(bounds: IRect, bm: &[u8]) -> Vec<[(f32, f32); 2]> {
    let bw = bounds.width() as i64;
    let bh = bounds.height() as i64;
    let bx = bounds.x0 as i64;
    let by = bounds.y0 as i64;
    let inside = |x: i64, y: i64| -> bool {
        let lx = x - bx;
        let ly = y - by;
        lx >= 0 && ly >= 0 && lx < bw && ly < bh && bm[(ly * bw + lx) as usize] != 0
    };
    let mut segs = Vec::new();
    for y in by..=by + bh {
        let mut run: Option<i64> = None;
        for x in bx..=bx + bw {
            let diff = x < bx + bw && inside(x, y - 1) != inside(x, y);
            match (diff, run) {
                (true, None) => run = Some(x),
                (false, Some(s)) => {
                    segs.push([(s as f32, y as f32), (x as f32, y as f32)]);
                    run = None;
                    if segs.len() >= MAX_OUTLINE_SEGMENTS {
                        return segs;
                    }
                }
                _ => {}
            }
        }
    }
    for x in bx..=bx + bw {
        let mut run: Option<i64> = None;
        for y in by..=by + bh {
            let diff = y < by + bh && inside(x - 1, y) != inside(x, y);
            match (diff, run) {
                (true, None) => run = Some(y),
                (false, Some(s)) => {
                    segs.push([(x as f32, s as f32), (x as f32, y as f32)]);
                    run = None;
                    if segs.len() >= MAX_OUTLINE_SEGMENTS {
                        return segs;
                    }
                }
                _ => {}
            }
        }
    }
    segs
}

fn union_rect(a: IRect, b: IRect) -> IRect {
    IRect::new(a.x0.min(b.x0), a.y0.min(b.y0), a.x1.max(b.x1), a.y1.max(b.y1))
}

impl Selection {
    fn from_bounds_mask(w: u32, h: u32, bounds: IRect, mask: Vec<u8>) -> Option<Self> {
        let bounds = bounds.intersect(&IRect::new(0, 0, w, h))?;
        if mask.len() != bounds.area() as usize {
            return None;
        }
        let count = mask.iter().filter(|b| **b != 0).count() as u64;
        if count == 0 {
            return None;
        }
        let outline = outline_segments(bounds, &mask);
        Some(Self { w, h, bounds, mask: Arc::new(mask), count, outline: Arc::new(outline) })
    }

    fn from_full(w: u32, h: u32, full: Vec<u8>) -> Option<Self> {
        if full.len() != (w as usize) * (h as usize) {
            return None;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
        for y in 0..h {
            let row = y as usize * w as usize;
            for x in 0..w {
                if full[row + x as usize] != 0 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let bounds = IRect::new(x0, y0, x1, y1);
        let mut mask = Vec::with_capacity(bounds.area() as usize);
        for y in y0..y1 {
            let row = y as usize * w as usize;
            mask.extend_from_slice(&full[row + x0 as usize..row + x1 as usize]);
        }
        Self::from_bounds_mask(w, h, bounds, mask)
    }

    /// Rectangular selection from two opposite corners (clamped to the canvas).
    pub fn rect(xa: f32, ya: f32, xb: f32, yb: f32, w: u32, h: u32) -> Option<Self> {
        let r = IRect::from_f32_clamped(xa, ya, xb, yb, w, h);
        if r.is_empty() {
            return None;
        }
        Self::from_bounds_mask(w, h, r, vec![1u8; r.area() as usize])
    }

    /// Elliptical selection inscribed in the float rectangle.
    pub fn ellipse(xa: f32, ya: f32, xb: f32, yb: f32, w: u32, h: u32) -> Option<Self> {
        let r = IRect::from_f32_clamped(xa, ya, xb, yb, w, h);
        if r.is_empty() {
            return None;
        }
        let (x0, x1) = (xa.min(xb), xa.max(xb));
        let (y0, y1) = (ya.min(yb), ya.max(yb));
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let rx = ((x1 - x0) * 0.5).max(1e-4);
        let ry = ((y1 - y0) * 0.5).max(1e-4);
        let mut mask = vec![0u8; r.area() as usize];
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                let dx = (x as f32 + 0.5 - cx) / rx;
                let dy = (y as f32 + 0.5 - cy) / ry;
                if dx * dx + dy * dy <= 1.0 {
                    mask[((y - r.y0) * r.width() + (x - r.x0)) as usize] = 1;
                }
            }
        }
        Self::from_bounds_mask(w, h, r, mask)
    }

    /// Free-form polygon selection (even-odd rule) used by the Lasso tool.
    pub fn polygon(points: &[(f32, f32)], w: u32, h: u32) -> Option<Self> {
        if points.len() < 3 {
            return None;
        }
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in points {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let r = IRect::from_f32_clamped(min_x, min_y, max_x, max_y, w, h);
        if r.is_empty() {
            return None;
        }
        let mut mask = vec![0u8; r.area() as usize];
        let n = points.len();
        for y in r.y0..r.y1 {
            let py = y as f32 + 0.5;
            for x in r.x0..r.x1 {
                let px = x as f32 + 0.5;
                let mut inside = false;
                let mut j = n - 1;
                for i in 0..n {
                    let (xi, yi) = points[i];
                    let (xj, yj) = points[j];
                    if (yi > py) != (yj > py) {
                        let x_int = (xj - xi) * (py - yi) / (yj - yi) + xi;
                        if px < x_int {
                            inside = !inside;
                        }
                    }
                    j = i;
                }
                if inside {
                    mask[((y - r.y0) * r.width() + (x - r.x0)) as usize] = 1;
                }
            }
        }
        Self::from_bounds_mask(w, h, r, mask)
    }

    /// Build from a document-sized mask where non-zero bytes are selected.
    pub fn from_mask(full: Vec<u8>, w: u32, h: u32) -> Option<Self> {
        Self::from_full(w, h, full)
    }

    /// A selection covering the entire canvas.
    pub fn whole(w: u32, h: u32) -> Self {
        Self::from_bounds_mask(w, h, IRect::new(0, 0, w, h), vec![1u8; (w as usize) * (h as usize)])
            .expect("a canvas has at least one pixel")
    }

    pub fn width(&self) -> u32 {
        self.w
    }

    pub fn height(&self) -> u32 {
        self.h
    }

    pub fn bounds(&self) -> IRect {
        self.bounds
    }

    pub fn outline(&self) -> &[[(f32, f32); 2]] {
        &self.outline
    }

    pub fn count(&self) -> u64 {
        self.count
    }

    pub fn is_full(&self) -> bool {
        self.count == self.w as u64 * self.h as u64
    }

    #[inline]
    pub fn inside(&self, x: u32, y: u32) -> bool {
        let b = &self.bounds;
        if x < b.x0 || y < b.y0 || x >= b.x1 || y >= b.y1 {
            return false;
        }
        self.mask[((y - b.y0) * b.width() + (x - b.x0)) as usize] != 0
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        if x < 0.0 || y < 0.0 {
            return false;
        }
        self.inside(x.floor() as u32, y.floor() as u32)
    }

    /// Pixel bounds touched by the selection.
    pub fn pixel_bounds(&self, _w: u32, _h: u32) -> IRect {
        self.bounds
    }

    /// Everything that is not selected.
    pub fn invert(&self) -> Option<Self> {
        let (w, h) = (self.w, self.h);
        let mut full = vec![1u8; w as usize * h as usize];
        for y in self.bounds.y0..self.bounds.y1 {
            let row = y as usize * w as usize;
            for x in self.bounds.x0..self.bounds.x1 {
                if self.inside(x, y) {
                    full[row + x as usize] = 0;
                }
            }
        }
        Self::from_full(w, h, full)
    }

    /// Combine with another selection of the same document: union when `add`
    /// is true, otherwise subtract `other` from this selection.
    pub fn combine(&self, other: &Selection, add: bool) -> Option<Self> {
        if self.w != other.w || self.h != other.h {
            return None;
        }
        let union = union_rect(self.bounds, other.bounds);
        let bw = union.width() as usize;
        let mut mask = vec![0u8; bw * union.height() as usize];
        for y in union.y0..union.y1 {
            for x in union.x0..union.x1 {
                let a = self.inside(x, y);
                let b = other.inside(x, y);
                let keep = if add { a || b } else { a && !b };
                if keep {
                    mask[(y - union.y0) as usize * bw + (x - union.x0) as usize] = 1;
                }
            }
        }
        Self::from_bounds_mask(self.w, self.h, union, mask)
    }
}

#[inline]
pub fn selected(sel: Option<&Selection>, x: u32, y: u32) -> bool {
    match sel {
        Some(s) => s.inside(x, y),
        None => true,
    }
}

// ---------------------------------------------------------------------------
// Layers and document state
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub pixels: Arc<RgbaImage>,
    pub visible: bool,
    pub opacity: f32,
    pub blend: BlendMode,
}

impl Layer {
    pub fn new(id: u64, name: impl Into<String>, pixels: RgbaImage) -> Self {
        Self {
            id,
            name: name.into(),
            pixels: Arc::new(pixels),
            visible: true,
            opacity: 1.0,
            blend: BlendMode::Normal,
        }
    }
}

#[derive(Clone)]
pub struct DocState {
    pub width: u32,
    pub height: u32,
    pub layers: Vec<Layer>,
    pub active: usize,
    pub selection: Option<Selection>,
}

fn composite_layers_region(layers: &[Layer], width: u32, height: u32, rect: IRect, out: &mut RgbaImage) {
    let rw = rect.width() as usize;
    let out_raw: &mut [u8] = &mut *out;
    let stride = width as usize * 4;
    for layer in layers {
        if !layer.visible || layer.opacity <= 0.0 {
            continue;
        }
        if layer.pixels.width() != width || layer.pixels.height() != height {
            continue;
        }
        let src: &[u8] = layer.pixels.as_raw();
        let opacity = layer.opacity;
        let mode = layer.blend;
        let fast_normal = mode == BlendMode::Normal && opacity >= 1.0;
        for (row, y) in (rect.y0..rect.y1).enumerate() {
            let srow = y as usize * stride;
            let drow = row * rw * 4;
            for col in 0..rw {
                let si = srow + (rect.x0 as usize + col) * 4;
                let sa = src[si + 3];
                if sa == 0 {
                    continue;
                }
                let di = drow + col * 4;
                let dst = [out_raw[di], out_raw[di + 1], out_raw[di + 2], out_raw[di + 3]];
                if fast_normal && sa == 255 {
                    out_raw[di..di + 4].copy_from_slice(&src[si..si + 4]);
                } else {
                    let res = blended(dst, [src[si], src[si + 1], src[si + 2], sa], opacity, mode);
                    out_raw[di..di + 4].copy_from_slice(&res);
                }
            }
        }
    }
    let _ = height;
}

impl DocState {
    pub fn active_layer(&self) -> &Layer {
        &self.layers[self.active.min(self.layers.len() - 1)]
    }

    pub fn active_layer_mut(&mut self) -> &mut Layer {
        let i = self.active.min(self.layers.len() - 1);
        &mut self.layers[i]
    }

    pub fn layer_index(&self, id: u64) -> Option<usize> {
        self.layers.iter().position(|l| l.id == id)
    }

    /// Flatten every visible layer into a single RGBA image.
    pub fn flatten(&self) -> RgbaImage {
        let rect = IRect::new(0, 0, self.width, self.height);
        let mut out = RgbaImage::new(self.width, self.height);
        composite_layers_region(&self.layers, self.width, self.height, rect, &mut out);
        out
    }

    /// Composite only a sub-rectangle of the document (used for live brush updates).
    pub fn composite_region(&self, rect: IRect) -> RgbaImage {
        let mut out = RgbaImage::new(rect.width(), rect.height());
        composite_layers_region(&self.layers, self.width, self.height, rect, &mut out);
        out
    }
}

// ---------------------------------------------------------------------------
// Animation frames
// ---------------------------------------------------------------------------

/// One animation frame: a complete document state with its own layers.
#[derive(Clone)]
pub struct Frame {
    pub id: u64,
    pub state: DocState,
}

/// A complete undo point: the live state plus the whole frame strip.
#[derive(Clone)]
pub struct Snapshot {
    pub state: DocState,
    pub frames: Vec<Frame>,
    pub active_frame: usize,
}

// ---------------------------------------------------------------------------
// History
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub enum Edit {
    /// A rectangular change inside one layer of one frame (brush strokes and shapes).
    Pixels {
        /// Id of the frame the change belongs to.
        frame: u64,
        layer: u64,
        rect: IRect,
        before: Vec<u8>,
        after: Vec<u8>,
        label: &'static str,
    },
    /// A complete document-state change (cheap thanks to shared pixel buffers).
    Snapshot {
        before: Snapshot,
        after: Snapshot,
        label: &'static str,
        pixels: bool,
    },
}

impl Edit {
    pub fn label(&self) -> &'static str {
        match self {
            Edit::Pixels { label, .. } => label,
            Edit::Snapshot { label, .. } => label,
        }
    }

    pub fn affects_pixels(&self) -> bool {
        match self {
            Edit::Pixels { .. } => true,
            Edit::Snapshot { pixels, .. } => *pixels,
        }
    }

    fn byte_size(&self) -> usize {
        match self {
            Edit::Pixels { before, after, .. } => before.len() + after.len(),
            Edit::Snapshot { before, after, pixels, .. } => {
                // Only count the layer buffers that this edit keeps alive.
                let mut n = 0usize;
                if *pixels {
                    n += changed_layer_bytes(&before.state.layers, &after.state.layers);
                    for (b, a) in before.frames.iter().zip(after.frames.iter()) {
                        n += changed_layer_bytes(&b.state.layers, &a.state.layers);
                    }
                    let extra_frames = before.frames.len().saturating_sub(after.frames.len())
                        + after.frames.len().saturating_sub(before.frames.len());
                    n += extra_frames * 2_000_000;
                }
                n
            }
        }
    }
}

/// Rough size of the layer buffers that differ between two layer lists.
fn changed_layer_bytes(before: &[Layer], after: &[Layer]) -> usize {
    let mut n = 0usize;
    for (b, a) in before.iter().zip(after.iter()) {
        if !Arc::ptr_eq(&b.pixels, &a.pixels) {
            n += b.pixels.as_raw().len() + a.pixels.as_raw().len();
        }
    }
    let extra = before.len().saturating_sub(after.len()) + after.len().saturating_sub(before.len());
    n + extra * 1_000_000
}

pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    limit: usize,
}

impl History {
    pub fn new() -> Self {
        Self { undo: Vec::new(), redo: Vec::new(), limit: HISTORY_LIMIT }
    }

    pub fn push(&mut self, edit: Edit) {
        self.undo.push(edit);
        self.redo.clear();
        // Drop the oldest edits when the stack grows past the limit or uses
        // too much memory (~512 MB budget), always keeping the latest edit.
        loop {
            let too_many = self.undo.len() > self.limit;
            let too_big = self.undo.len() > 1 && self.undo.iter().map(Edit::byte_size).sum::<usize>() > 512 * 1024 * 1024;
            if too_many || too_big {
                self.undo.remove(0);
            } else {
                break;
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&'static str> {
        self.undo.last().map(Edit::label)
    }

    pub fn redo_label(&self) -> Option<&'static str> {
        self.redo.last().map(Edit::label)
    }

    pub fn pop_undo(&mut self) -> Option<Edit> {
        self.undo.pop()
    }

    pub fn pop_redo(&mut self) -> Option<Edit> {
        self.redo.pop()
    }

    pub fn push_redo(&mut self, edit: Edit) {
        self.redo.push(edit);
    }

    pub fn push_undo(&mut self, edit: Edit) {
        self.undo.push(edit);
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    /// Labels of the undo stack, oldest first.
    pub fn undo_labels(&self) -> Vec<&'static str> {
        self.undo.iter().map(Edit::label).collect()
    }

    /// Labels of the redo stack, next redo first.
    pub fn redo_labels(&self) -> Vec<&'static str> {
        self.redo.iter().rev().map(Edit::label).collect()
    }
}

// ---------------------------------------------------------------------------
// Document
// ---------------------------------------------------------------------------

pub struct Document {
    pub state: DocState,
    /// Display name, e.g. "Untitled" or "photo.png".
    pub title: String,
    /// Path of the layered project file, if the document was saved as `.sbl`.
    pub path: Option<std::path::PathBuf>,
    pub dirty: bool,
    pub next_id: u64,
    /// Animation frames. The active frame is live in `state`; its entry in this
    /// strip is refreshed whenever the live frame is left or a snapshot is taken.
    pub frames: Vec<Frame>,
    pub active_frame: usize,
    /// Playback speed in frames per second.
    pub fps: u32,
}

impl Document {
    fn base_state(width: u32, height: u32, layers: Vec<Layer>, active: usize) -> DocState {
        DocState { width, height, layers, active, selection: None }
    }

    /// Build a single-frame document around an existing state.
    pub fn with_state(state: DocState) -> Self {
        let frame = Frame { id: 1, state: state.clone() };
        Self {
            state,
            title: "Untitled".into(),
            path: None,
            dirty: false,
            next_id: 2,
            frames: vec![frame],
            active_frame: 0,
            fps: DEFAULT_FPS,
        }
    }

    pub fn blank(width: u32, height: u32, transparent: bool) -> Self {
        let pixels = if transparent {
            RgbaImage::new(width, height)
        } else {
            RgbaImage::from_pixel(width, height, Rgba([255, 255, 255, 255]))
        };
        let layer = Layer::new(1, "Background", pixels);
        Self::with_state(Self::base_state(width, height, vec![layer], 0))
    }

    pub fn from_image(img: RgbaImage, title: impl Into<String>) -> Self {
        let (w, h) = img.dimensions();
        let layer = Layer::new(1, "Background", img);
        let mut doc = Self::with_state(Self::base_state(w, h, vec![layer], 0));
        doc.title = title.into();
        doc
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn active(&self) -> &Layer {
        self.state.active_layer()
    }

    pub fn active_mut(&mut self) -> &mut Layer {
        self.state.active_layer_mut()
    }

    // ----- animation frames -------------------------------------------------

    /// Id of the frame that is currently being edited.
    pub fn frame_id(&self) -> u64 {
        self.frames.get(self.active_frame).map(|f| f.id).unwrap_or(0)
    }

    /// Complete undo point; the live state is synced into the frame strip first.
    pub fn snapshot(&self) -> Snapshot {
        let mut frames = self.frames.clone();
        if let Some(slot) = frames.get_mut(self.active_frame) {
            slot.state = self.state.clone();
        }
        Snapshot { state: self.state.clone(), frames, active_frame: self.active_frame }
    }

    /// Restore a snapshot (undo / redo).
    pub fn restore(&mut self, snap: &Snapshot) {
        self.state = snap.state.clone();
        self.frames = snap.frames.clone();
        self.active_frame = snap.active_frame.min(self.frames.len().saturating_sub(1));
    }

    /// Store the live state back into the active frame's slot.
    pub fn sync_active_frame(&mut self) {
        if let Some(slot) = self.frames.get_mut(self.active_frame) {
            slot.state = self.state.clone();
        }
    }

    /// Make frame `idx` the one being edited. Returns false when it already is
    /// (or the index is out of range).
    pub fn switch_frame(&mut self, idx: usize) -> bool {
        if idx >= self.frames.len() || idx == self.active_frame {
            return false;
        }
        self.sync_active_frame();
        self.active_frame = idx;
        self.state = self.frames[idx].state.clone();
        true
    }

    /// Switch to the frame with the given id (used by undo / redo).
    fn switch_to_frame_id(&mut self, id: u64) -> bool {
        if self.frame_id() == id {
            return false;
        }
        match self.frames.iter().position(|f| f.id == id) {
            Some(idx) => {
                self.sync_active_frame();
                self.active_frame = idx;
                self.state = self.frames[idx].state.clone();
                true
            }
            None => false,
        }
    }

    /// State of frame `idx` (the live state when it is the active frame).
    pub fn frame_state(&self, idx: usize) -> &DocState {
        if idx == self.active_frame {
            &self.state
        } else {
            &self.frames[idx].state
        }
    }

    /// Flattened composite of frame `idx`.
    pub fn frame_image(&self, idx: usize) -> RgbaImage {
        self.frame_state(idx).flatten()
    }

    /// Run an image-wide operation (resize, canvas size, rotate, flip, crop)
    /// over every frame so the animation stays consistent.
    pub fn map_all_frames(&mut self, mut f: impl FnMut(&mut DocState)) {
        f(&mut self.state);
        for (i, frame) in self.frames.iter_mut().enumerate() {
            if i != self.active_frame {
                f(&mut frame.state);
            }
        }
    }

    /// Apply a recorded edit forwards (redo) or backwards (undo).
    pub fn apply_edit(&mut self, edit: &Edit, forward: bool) {
        match edit {
            Edit::Pixels { frame, layer, rect, before, after, .. } => {
                // An edit may belong to another frame; jump there first.
                self.switch_to_frame_id(*frame);
                if let Some(idx) = self.state.layer_index(*layer) {
                    let layer = &mut self.state.layers[idx];
                    let px = Arc::make_mut(&mut layer.pixels);
                    if px.width() as u32 == self.state.width && px.height() as u32 == self.state.height {
                        write_region(px, *rect, if forward { after } else { before });
                    }
                }
            }
            Edit::Snapshot { before, after, .. } => {
                self.restore(if forward { after } else { before });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_blend_opaque_replaces() {
        let out = blended([10, 20, 30, 255], [200, 100, 50, 255], 1.0, BlendMode::Normal);
        assert_eq!(out, [200, 100, 50, 255]);
    }

    #[test]
    fn multiply_darkens() {
        let out = blended([255, 128, 0, 255], [128, 128, 255, 255], 1.0, BlendMode::Multiply);
        assert_eq!(out, [128, 64, 0, 255]);
    }

    #[test]
    fn half_opacity_over_white() {
        let out = blended([255, 255, 255, 255], [0, 0, 0, 255], 0.5, BlendMode::Normal);
        assert!((out[0] as i32 - 128).abs() <= 1);
        assert_eq!(out[3], 255);
    }

    #[test]
    fn overlay_on_transparent_uses_source() {
        let out = blended([0, 0, 0, 0], [200, 50, 10, 255], 1.0, BlendMode::Overlay);
        assert_eq!(out, [200, 50, 10, 255]);
    }

    #[test]
    fn selection_inversion() {
        let s = Selection::rect(2.0, 2.0, 4.0, 4.0, 10, 10).unwrap().invert().unwrap();
        assert!(!s.contains(3.2, 3.2));
        assert!(s.contains(0.5, 0.5));
        assert_eq!(s.pixel_bounds(10, 10), IRect::new(0, 0, 10, 10));
        assert_eq!(s.count(), 96);
    }

    #[test]
    fn ellipse_selection_contains() {
        let s = Selection::ellipse(0.0, 0.0, 10.0, 10.0, 10, 10).unwrap();
        assert!(s.contains(5.0, 5.0));
        assert!(!s.contains(0.5, 0.5));
    }

    #[test]
    fn rect_selection_outline_is_four_segments() {
        let s = Selection::rect(2.0, 3.0, 6.0, 8.0, 16, 16).unwrap();
        assert_eq!(s.outline().len(), 4);
        assert_eq!(s.bounds(), IRect::new(2, 3, 6, 8));
    }

    #[test]
    fn polygon_selection_and_combine() {
        // Right triangle (0,0)-(10,0)-(0,10): covers roughly half of a 10x10 box.
        let tri = Selection::polygon(&[(0.0, 0.0), (10.0, 0.0), (0.0, 10.0)], 10, 10).unwrap();
        assert!(tri.inside(1, 1));
        assert!(!tri.inside(9, 9));
        assert!(tri.count() > 40 && tri.count() < 60, "count {}", tri.count());
        let rect = Selection::rect(0.0, 0.0, 5.0, 5.0, 10, 10).unwrap();
        let added = tri.combine(&rect, true).unwrap();
        assert!(added.inside(9, 9) == false && added.inside(1, 1));
        let sub = tri.combine(&rect, false).unwrap();
        assert!(!sub.inside(1, 1));
        assert!(sub.inside(6, 1));
    }

    #[test]
    fn regions_roundtrip() {
        let mut img = RgbaImage::from_pixel(8, 8, Rgba([1, 2, 3, 255]));
        let rect = IRect::new(2, 3, 5, 7);
        let data = extract_region(&img, rect);
        assert_eq!(data.len(), 3 * 4 * 4);
        write_region(&mut img, rect, &vec![9u8; data.len()]);
        assert_eq!(img.get_pixel(2, 3).0, [9, 9, 9, 9]);
        assert_eq!(img.get_pixel(1, 3).0, [1, 2, 3, 255]);
        assert_eq!(img.get_pixel(5, 3).0, [1, 2, 3, 255]);
    }

    #[test]
    fn composite_region_matches_flatten() {
        let mut d = Document::blank(16, 12, true);
        let mut top = RgbaImage::from_pixel(16, 12, Rgba([0, 0, 0, 128]));
        top.put_pixel(4, 4, Rgba([255, 255, 255, 255]));
        d.state.layers.push(Layer::new(3, "Top", top));
        let flat = d.state.flatten();
        let rect = IRect::new(2, 2, 9, 8);
        let region = d.state.composite_region(rect);
        for y in rect.y0..rect.y1 {
            for x in rect.x0..rect.x1 {
                assert_eq!(flat.get_pixel(x, y), region.get_pixel(x - rect.x0, y - rect.y0));
            }
        }
    }

    #[test]
    fn history_undo_redo_pixels() {
        let mut doc = Document::blank(4, 4, false);
        let rect = IRect::new(1, 1, 2, 2);
        let before = extract_region(&doc.active().pixels, rect);
        {
            let layer = &mut doc.state.layers[0];
            Arc::make_mut(&mut layer.pixels).put_pixel(1, 1, Rgba([0, 0, 0, 255]));
        }
        let after = extract_region(&doc.active().pixels, rect);
        let edit = Edit::Pixels { frame: doc.frame_id(), layer: doc.active().id, rect, before, after, label: "Brush" };
        doc.apply_edit(&edit, false);
        assert_eq!(doc.active().pixels.get_pixel(1, 1).0, [255, 255, 255, 255]);
        doc.apply_edit(&edit, true);
        assert_eq!(doc.active().pixels.get_pixel(1, 1).0, [0, 0, 0, 255]);
    }

    #[test]
    fn frames_switch_keeps_each_frames_pixels() {
        let mut doc = Document::blank(4, 4, false);
        assert_eq!(doc.frames.len(), 1);
        // Add a second, transparent frame with its own layer id.
        let id = doc.alloc_id();
        let second = DocState {
            width: 4,
            height: 4,
            layers: vec![Layer::new(id, "Layer 2", RgbaImage::new(4, 4))],
            active: 0,
            selection: None,
        };
        let fid = doc.alloc_id();
        doc.frames.push(Frame { id: fid, state: second });
        assert!(doc.switch_frame(1));
        assert!(!doc.switch_frame(1));
        assert_eq!(doc.active_frame, 1);
        assert_eq!(doc.frame_id(), fid);
        assert_eq!(doc.active().pixels.get_pixel(0, 0).0, [0, 0, 0, 0]);
        // Paint on frame 2, go back to frame 1: frame 1 is untouched.
        Arc::make_mut(&mut doc.state.layers[0].pixels).put_pixel(0, 0, Rgba([9, 9, 9, 255]));
        assert!(doc.switch_frame(0));
        assert_eq!(doc.active().pixels.get_pixel(0, 0).0, [255, 255, 255, 255]);
        // Frame 2 kept the painted pixel in the strip.
        assert_eq!(doc.frames[1].state.layers[0].pixels.get_pixel(0, 0).0, [9, 9, 9, 255]);
        assert_eq!(doc.frame_image(1).get_pixel(0, 0).0, [9, 9, 9, 255]);
        assert_eq!(doc.frame_image(0).get_pixel(0, 0).0, [255, 255, 255, 255]);
    }

    #[test]
    fn pixel_edit_undo_lands_on_the_right_frame() {
        let mut doc = Document::blank(2, 2, false);
        let fid1 = doc.frame_id();
        let layer1 = doc.active().id;
        let id = doc.alloc_id();
        let fid2 = doc.alloc_id();
        let transparent = RgbaImage::new(2, 2);
        doc.frames.push(Frame {
            id: fid2,
            state: DocState {
                width: 2,
                height: 2,
                layers: vec![Layer::new(id, "Layer 2", transparent)],
                active: 0,
                selection: None,
            },
        });
        doc.switch_frame(1);
        let rect = IRect::new(0, 0, 1, 1);
        let before = extract_region(&doc.active().pixels, rect);
        Arc::make_mut(&mut doc.state.layers[0].pixels).put_pixel(0, 0, Rgba([1, 2, 3, 255]));
        let after = extract_region(&doc.active().pixels, rect);
        let edit = Edit::Pixels { frame: fid2, layer: id, rect, before, after, label: "Brush" };
        // Undo while frame 1 is showing: it must jump to frame 2 and patch that layer.
        doc.switch_frame(0);
        assert_eq!(doc.frame_id(), fid1);
        doc.apply_edit(&edit, false);
        assert_eq!(doc.frame_id(), fid2);
        assert_eq!(doc.active().pixels.get_pixel(0, 0).0, [0, 0, 0, 0]);
        assert_eq!(doc.frames[0].state.layers[0].pixels.get_pixel(0, 0).0, [255, 255, 255, 255]);
        assert_eq!(doc.frames[0].state.layers[0].id, layer1);
    }

    #[test]
    fn snapshot_restores_frames_added_and_deleted() {
        let mut doc = Document::blank(2, 2, true);
        let before = doc.snapshot();
        let id = doc.alloc_id();
        let fid = doc.alloc_id();
        doc.frames.push(Frame {
            id: fid,
            state: DocState {
                width: 2,
                height: 2,
                layers: vec![Layer::new(id, "Layer 2", RgbaImage::new(2, 2))],
                active: 0,
                selection: None,
            },
        });
        doc.switch_frame(1);
        Arc::make_mut(&mut doc.state.layers[0].pixels).put_pixel(0, 0, Rgba([7, 7, 7, 255]));
        let after = doc.snapshot();
        // Undo the reordering/distribution: the second frame disappears.
        doc.restore(&before);
        assert_eq!(doc.frames.len(), 1);
        assert_eq!(doc.active_frame, 0);
        // Redo brings it back with its painted pixel and selected frame.
        doc.restore(&after);
        assert_eq!(doc.frames.len(), 2);
        assert_eq!(doc.active_frame, 1);
        assert_eq!(doc.frame_image(1).get_pixel(0, 0).0, [7, 7, 7, 255]);
    }

    #[test]
    fn map_all_frames_touches_every_frame() {
        let mut doc = Document::blank(2, 2, false);
        let id = doc.alloc_id();
        let fid = doc.alloc_id();
        doc.frames.push(Frame {
            id: fid,
            state: DocState {
                width: 2,
                height: 2,
                layers: vec![Layer::new(id, "Layer 2", RgbaImage::from_pixel(2, 2, Rgba([1, 1, 1, 255])))],
                active: 0,
                selection: None,
            },
        });
        doc.map_all_frames(|st| {
            for l in &mut st.layers {
                let px = Arc::make_mut(&mut l.pixels);
                *px = crate::ops::flip_horizontal(px);
            }
        });
        assert_eq!(doc.frame_image(0).get_pixel(0, 0).0, [255, 255, 255, 255]);
        assert_eq!(doc.frame_image(1).get_pixel(0, 0).0, [1, 1, 1, 255]);
    }

    #[test]
    fn blend_indices_stay_stable() {
        assert_eq!(BlendMode::ALL.len(), 19);
        // The first eight keep their original `.sbl` indices.
        assert_eq!(BlendMode::from_index(0), BlendMode::Normal);
        assert_eq!(BlendMode::from_index(1), BlendMode::Multiply);
        assert_eq!(BlendMode::from_index(6), BlendMode::Add);
        assert_eq!(BlendMode::from_index(7), BlendMode::Difference);
        for (i, m) in BlendMode::ALL.iter().enumerate() {
            assert_eq!(m.index() as usize, i);
            assert_eq!(BlendMode::from_index(i as u8), *m);
        }
        assert_eq!(BlendMode::from_index(200), BlendMode::Normal);
    }

    #[test]
    fn photoshop_blend_formulas() {
        let b = |mode: BlendMode, d: u8, s: u8| blended([d, d, d, 255], [s, s, s, 255], 1.0, mode)[0];
        // Color Dodge: b / (1 - s); 64 over 128 -> 64 / 0.498 = 128.
        assert!((b(BlendMode::ColorDodge, 64, 128) as i32 - 128).abs() <= 1);
        // Dodge by white saturates; burn by black goes to black.
        assert_eq!(b(BlendMode::ColorDodge, 100, 255), 255);
        assert_eq!(b(BlendMode::ColorBurn, 100, 0), 0);
        // Color Burn: 1 - (1 - b) / s; 128 over 200 -> 1 - 127/200 = 0.365 -> 93.
        assert!((b(BlendMode::ColorBurn, 128, 200) as i32 - 93).abs() <= 1);
        // Hard Light with a 50% source keeps the backdrop.
        assert!((b(BlendMode::HardLight, 90, 128) as i32 - 90).abs() <= 1);
        // Soft Light with a 50% source is neutral.
        assert!((b(BlendMode::SoftLight, 90, 128) as i32 - 90).abs() <= 1);
        // Soft Light brightens for sources above 50%.
        assert!(b(BlendMode::SoftLight, 90, 220) > 90);
        // Linear Light: b + 2s - 1; 128 over 255 clamps to white.
        assert_eq!(b(BlendMode::LinearLight, 128, 255), 255);
        // Pin Light: min(b, 2s) for dark sources.
        assert!(b(BlendMode::PinLight, 200, 40) < 100);
        // Subtract: 200 - 90 = 110.
        assert!((b(BlendMode::Subtract, 200, 90) as i32 - 110).abs() <= 1);
        // Divide: 128 / 64 = 2 -> white; 64 / 128 = 0.5 -> 128.
        assert_eq!(b(BlendMode::Divide, 128, 64), 255);
        assert!((b(BlendMode::Divide, 64, 128) as i32 - 128).abs() <= 1);
        // Exclusion: b + s - 2bs; equal mid values -> 128.
        assert!((b(BlendMode::Exclusion, 128, 128) as i32 - 128).abs() <= 1);
        // Vivid Light with a 50% source is neutral for half of the range.
        assert!(b(BlendMode::VividLight, 100, 240) > 100);
        assert!(b(BlendMode::VividLight, 100, 20) < 100);
        // Linear Burn darkens: b + s - 1 -> 0 for 64/64.
        assert_eq!(b(BlendMode::LinearBurn, 64, 64), 0);
    }
}
