//! GIMP XCF project files: layered read and write.
//!
//! The reader understands RGB, grayscale and indexed XCF files (versions 0–26)
//! with 8-bit precision, 32- or 64-bit pointers, uncompressed / RLE / zlib
//! tiles, layer masks and layer groups (flattened, masks applied).
//! The writer produces a plain version-0 RGB file ("gimp xcf file") with
//! RLE-compressed tiles, layer names, offsets, blend mode, opacity and
//! visibility.

use std::io::Read;

use flate2::read::ZlibDecoder;
use image::RgbaImage;

use crate::doc::{BlendMode, DocState, Document, Layer, MAX_DIM, MAX_PIXELS};

const TILE: u32 = 64;
const MAX_LAYERS: usize = 512;
const MAX_NAME: usize = 2048;

// Property ids (app/xcf/xcf-private.h).
const PROP_END: u32 = 0;
const PROP_COLORMAP: u32 = 1;
const PROP_ACTIVE_LAYER: u32 = 2;
const PROP_OPACITY: u32 = 6;
const PROP_MODE: u32 = 7;
const PROP_VISIBLE: u32 = 8;
const PROP_APPLY_MASK: u32 = 11;
const PROP_OFFSETS: u32 = 15;
const PROP_COMPRESSION: u32 = 17;
const PROP_GROUP_ITEM: u32 = 29;
const PROP_FLOAT_OPACITY: u32 = 33;

// ---------------------------------------------------------------------------
// Blend modes
// ---------------------------------------------------------------------------

fn mode_to_xcf(m: BlendMode) -> u32 {
    match m {
        BlendMode::Normal => 28,
        BlendMode::Multiply => 30,
        BlendMode::Screen => 31,
        BlendMode::Overlay => 23,
        BlendMode::Darken => 35,
        BlendMode::Lighten => 36,
        BlendMode::Add => 33,
        BlendMode::Difference => 32,
        BlendMode::Subtract => 34,
        BlendMode::Divide => 41,
        BlendMode::ColorDodge => 42,
        BlendMode::ColorBurn => 43,
        BlendMode::HardLight => 44,
        BlendMode::SoftLight => 45,
        BlendMode::VividLight => 48,
        BlendMode::PinLight => 49,
        BlendMode::LinearLight => 50,
        BlendMode::Exclusion => 52,
        BlendMode::LinearBurn => 53,
    }
}

fn mode_from_xcf(v: u32) -> BlendMode {
    match v {
        30 | 3 => BlendMode::Multiply,
        31 | 4 => BlendMode::Screen,
        23 | 5 => BlendMode::Overlay,
        35 | 9 => BlendMode::Darken,
        36 | 10 => BlendMode::Lighten,
        33 | 7 => BlendMode::Add,
        32 | 6 => BlendMode::Difference,
        34 | 8 => BlendMode::Subtract,
        41 | 15 => BlendMode::Divide,
        42 | 16 => BlendMode::ColorDodge,
        43 | 17 => BlendMode::ColorBurn,
        44 | 18 => BlendMode::HardLight,
        45 | 19 => BlendMode::SoftLight,
        48 => BlendMode::VividLight,
        49 => BlendMode::PinLight,
        50 => BlendMode::LinearLight,
        52 => BlendMode::Exclusion,
        53 => BlendMode::LinearBurn,
        _ => BlendMode::Normal,
    }
}

// ---------------------------------------------------------------------------
// Byte helpers
// ---------------------------------------------------------------------------

fn put_u32(o: &mut Vec<u8>, v: u32) {
    o.extend_from_slice(&v.to_be_bytes());
}

fn patch_u32(o: &mut [u8], at: usize, v: u32) {
    o[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

fn put_prop(o: &mut Vec<u8>, kind: u32, payload: &[u8]) {
    put_u32(o, kind);
    put_u32(o, payload.len() as u32);
    o.extend_from_slice(payload);
}

fn put_string(o: &mut Vec<u8>, s: &str) {
    if s.is_empty() {
        put_u32(o, 0);
        return;
    }
    let clean: String = s.chars().filter(|c| *c != '\0').collect();
    put_u32(o, clean.len() as u32 + 1);
    o.extend_from_slice(clean.as_bytes());
    o.push(0);
}

struct Cur<'a> {
    b: &'a [u8],
    psize: usize,
}

impl<'a> Cur<'a> {
    fn take(&self, pos: &mut usize, n: usize) -> Result<&'a [u8], String> {
        let end = pos.checked_add(n).ok_or("damaged XCF file")?;
        if end > self.b.len() {
            return Err("the XCF file is incomplete or damaged".into());
        }
        let s = &self.b[*pos..end];
        *pos = end;
        Ok(s)
    }
    fn u32(&self, pos: &mut usize) -> Result<u32, String> {
        let s = self.take(pos, 4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn ptr(&self, pos: &mut usize) -> Result<u64, String> {
        if self.psize == 8 {
            let s = self.take(pos, 8)?;
            Ok(u64::from_be_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
        } else {
            Ok(self.u32(pos)? as u64)
        }
    }
    fn string(&self, pos: &mut usize) -> Result<String, String> {
        let n = self.u32(pos)? as usize;
        if n == 0 {
            return Ok(String::new());
        }
        if n > MAX_NAME * 4 {
            return Err("invalid layer name in XCF file".into());
        }
        let s = self.take(pos, n)?;
        let s = s.strip_suffix(&[0]).unwrap_or(s);
        Ok(String::from_utf8_lossy(s).into_owned())
    }
    /// Read a property list, calling `f` for each non-end property.
    fn props(&self, pos: &mut usize, mut f: impl FnMut(u32, &'a [u8])) -> Result<(), String> {
        for _ in 0..10_000 {
            let kind = self.u32(pos)?;
            let len = self.u32(pos)? as usize;
            if kind == PROP_END {
                // PROP_END carries no payload; stop regardless of the length word.
                return Ok(());
            }
            let payload = self.take(pos, len)?;
            f(kind, payload);
        }
        Err("too many properties in XCF file".into())
    }
}

// ---------------------------------------------------------------------------
// RLE tiles
// ---------------------------------------------------------------------------

fn rle_plane(p: &[u8], out: &mut Vec<u8>) {
    let n = p.len();
    let mut i = 0;
    while i < n {
        let mut run = 1;
        while i + run < n && p[i + run] == p[i] && run < 127 {
            run += 1;
        }
        if run >= 3 {
            out.push((run - 1) as u8);
            out.push(p[i]);
            i += run;
            continue;
        }
        let start = i;
        let mut lit = 0;
        while i < n && lit < 127 {
            if i > start && i + 2 < n && p[i] == p[i + 1] && p[i] == p[i + 2] {
                break;
            }
            i += 1;
            lit += 1;
        }
        out.push((256 - lit) as u8);
        out.extend_from_slice(&p[start..start + lit]);
    }
}

fn rle_decode_plane(src: &mut &[u8], out: &mut [u8]) -> Result<(), String> {
    let mut o = 0usize;
    let bad = || "corrupt RLE tile in XCF file".to_string();
    while o < out.len() {
        let op = *src.first().ok_or_else(bad)?;
        *src = &src[1..];
        match op {
            0..=126 => {
                let v = *src.first().ok_or_else(bad)?;
                *src = &src[1..];
                let n = op as usize + 1;
                if o + n > out.len() {
                    return Err(bad());
                }
                out[o..o + n].fill(v);
                o += n;
            }
            127 => {
                if src.len() < 3 {
                    return Err(bad());
                }
                let n = src[0] as usize * 256 + src[1] as usize;
                let v = src[2];
                *src = &src[3..];
                if o + n > out.len() {
                    return Err(bad());
                }
                out[o..o + n].fill(v);
                o += n;
            }
            128 => {
                if src.len() < 2 {
                    return Err(bad());
                }
                let n = src[0] as usize * 256 + src[1] as usize;
                *src = &src[2..];
                if src.len() < n || o + n > out.len() {
                    return Err(bad());
                }
                out[o..o + n].copy_from_slice(&src[..n]);
                *src = &src[n..];
                o += n;
            }
            _ => {
                let n = 256 - op as usize;
                if src.len() < n || o + n > out.len() {
                    return Err(bad());
                }
                out[o..o + n].copy_from_slice(&src[..n]);
                *src = &src[n..];
                o += n;
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// Decode an XCF file into a document (title and path are left for the caller).
pub fn decode(b: &[u8]) -> Result<Document, String> {
    if b.len() < 14 || &b[..9] != b"gimp xcf " {
        return Err("not a GIMP XCF file".into());
    }
    let vtag = &b[9..13];
    let version: u32 = if vtag == b"file" {
        0
    } else if vtag[0] == b'v' {
        std::str::from_utf8(&vtag[1..])
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or("unsupported XCF version")?
    } else {
        return Err("unsupported XCF version".into());
    };
    if b[13] != 0 {
        return Err("not a GIMP XCF file".into());
    }
    if version > 26 {
        return Err(format!("unsupported XCF version ({version})"));
    }
    let cur = Cur { b, psize: if version >= 11 { 8 } else { 4 } };
    let mut pos = 14usize;

    let w = cur.u32(&mut pos)?;
    let h = cur.u32(&mut pos)?;
    let base = cur.u32(&mut pos)?;
    if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM || w as u64 * h as u64 > MAX_PIXELS {
        return Err(format!("unsupported document size {w} x {h}"));
    }
    if base > 2 {
        return Err("unsupported XCF color mode".into());
    }
    // Image precision: only 8-bit integer data is supported.
    let precision = if version >= 4 { Some(cur.u32(&mut pos)?) } else { None };
    let ok8 = match (version, precision) {
        (_, None) => true,
        (4, Some(v)) => v == 0,
        (_, Some(v)) => v == 100 || v == 150,
    };
    if !ok8 {
        return Err("only 8-bit XCF files are supported (16/32-bit and floating point are not)".into());
    }

    // Image properties.
    let mut compression = 0u32;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    cur.props(&mut pos, |kind, payload| match kind {
        PROP_COMPRESSION => {
            if let Some(v) = payload.first() {
                compression = *v as u32;
            }
        }
        PROP_COLORMAP => {
            if payload.len() >= 4 {
                let n = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
                for i in 0..n.min(256) {
                    let o = 4 + i * 3;
                    if o + 3 <= payload.len() {
                        palette.push([payload[o], payload[o + 1], payload[o + 2]]);
                    }
                }
            }
        }
        _ => {}
    })?;
    if compression > 2 {
        return Err(format!("unsupported XCF tile compression ({compression})"));
    }

    // Layer pointers, topmost first. Channel (and path) lists are skipped.
    let mut layer_ptrs = Vec::new();
    loop {
        let p = cur.ptr(&mut pos)?;
        if p == 0 {
            break;
        }
        if layer_ptrs.len() >= MAX_LAYERS {
            return Err("too many layers in XCF file".into());
        }
        layer_ptrs.push(p);
    }
    loop {
        let p = cur.ptr(&mut pos)?;
        if p == 0 {
            break;
        }
    }

    let mut layers_top_first: Vec<Layer> = Vec::new();
    let mut active_top: Option<usize> = None;
    for &lp in &layer_ptrs {
        let mut p = usize::try_from(lp).map_err(|_| "invalid layer pointer")?;
        let lw = cur.u32(&mut p)?;
        let lh = cur.u32(&mut p)?;
        let ltype = cur.u32(&mut p)?;
        let name = cur.string(&mut p)?;
        let mut mode = 0u32;
        let mut opacity = 1.0f32;
        let mut visible = true;
        let mut is_active = false;
        let mut is_group = false;
        let mut apply_mask = true;
        let (mut ox, mut oy) = (0i32, 0i32);
        cur.props(&mut p, |k, pl| match k {
            PROP_MODE if pl.len() >= 4 => mode = u32::from_be_bytes([pl[0], pl[1], pl[2], pl[3]]),
            PROP_OPACITY if pl.len() >= 4 => {
                opacity = u32::from_be_bytes([pl[0], pl[1], pl[2], pl[3]]) as f32 / 255.0;
            }
            PROP_FLOAT_OPACITY if pl.len() >= 4 => {
                opacity = f32::from_be_bytes([pl[0], pl[1], pl[2], pl[3]]);
            }
            PROP_VISIBLE if pl.len() >= 4 => {
                visible = u32::from_be_bytes([pl[0], pl[1], pl[2], pl[3]]) != 0;
            }
            PROP_ACTIVE_LAYER => is_active = true,
            PROP_APPLY_MASK if pl.len() >= 4 => {
                apply_mask = u32::from_be_bytes([pl[0], pl[1], pl[2], pl[3]]) != 0;
            }
            PROP_GROUP_ITEM => is_group = true,
            PROP_OFFSETS if pl.len() >= 8 => {
                ox = i32::from_be_bytes([pl[0], pl[1], pl[2], pl[3]]);
                oy = i32::from_be_bytes([pl[4], pl[5], pl[6], pl[7]]);
            }
            _ => {}
        })?;
        let hptr = cur.ptr(&mut p)?;
        let mptr = cur.ptr(&mut p)?;

        // Layer groups are flattened: their children are separate entries in
        // the layer list and the group itself carries no pixels.
        if is_group || hptr == 0 || lw == 0 || lh == 0 {
            continue;
        }
        let (_, _, bpp, raw) = read_drawable(&cur, hptr, compression)?;
        let rgba = to_rgba(&cur, ltype, base, bpp, &raw, &palette)?;
        let mut img = RgbaImage::from_raw(lw, lh, rgba).ok_or("invalid XCF layer data")?;

        // Layer mask: multiplies the layer alpha unless disabled.
        if mptr != 0 && apply_mask {
            let mut mp = usize::try_from(mptr).map_err(|_| "invalid mask pointer")?;
            let _mw = cur.u32(&mut mp)?;
            let _mh = cur.u32(&mut mp)?;
            let _mname = cur.string(&mut mp)?;
            cur.props(&mut mp, |_, _| {})?;
            let mhptr = cur.ptr(&mut mp)?;
            if mhptr != 0 {
                if let Ok((mw, mh, mbpp, mraw)) = read_drawable(&cur, mhptr, compression) {
                    if mbpp >= 1 && mw == lw && mh == lh && mraw.len() >= (mw * mh) as usize {
                        for (i, px) in img.pixels_mut().enumerate() {
                            let m = mraw[i * mbpp as usize] as u16;
                            px.0[3] = ((px.0[3] as u16 * m + 127) / 255) as u8;
                        }
                    }
                }
            }
        }

        // Place the layer on a full-canvas, transparent buffer.
        let full = if lw == w && lh == h && ox == 0 && oy == 0 {
            img
        } else {
            let mut canvas = RgbaImage::new(w, h);
            let dx0 = ox.max(0) as i64;
            let dy0 = oy.max(0) as i64;
            let sx0 = (-ox).max(0) as i64;
            let sy0 = (-oy).max(0) as i64;
            let copy_w = (lw as i64 - sx0).min(w as i64 - dx0);
            let copy_h = (lh as i64 - sy0).min(h as i64 - dy0);
            for y in 0..copy_h.max(0) {
                for x in 0..copy_w.max(0) {
                    let p = *img.get_pixel((sx0 + x) as u32, (sy0 + y) as u32);
                    canvas.put_pixel((dx0 + x) as u32, (dy0 + y) as u32, p);
                }
            }
            canvas
        };

        let clean: String = name.chars().filter(|c| *c != '\0').collect();
        let name = if clean.trim().is_empty() { format!("Layer {}", layers_top_first.len() + 1) } else { clean };
        let id = layers_top_first.len() as u64 + 1;
        let mut layer = Layer::new(id, name, full);
        layer.blend = mode_from_xcf(mode);
        layer.opacity = opacity.clamp(0.0, 1.0);
        layer.visible = visible;
        if is_active && active_top.is_none() {
            active_top = Some(layers_top_first.len());
        }
        layers_top_first.push(layer);
    }

    if layers_top_first.is_empty() {
        return Err("the XCF file has no pixel layers".into());
    }
    let n = layers_top_first.len();
    let active_top = active_top.unwrap_or(0);
    let mut layers: Vec<Layer> = layers_top_first.into_iter().rev().collect(); // bottom first
    let active = n - 1 - active_top;
    let next_id = layers.iter().map(|l| l.id).max().unwrap_or(0) + 1;
    let _ = &mut layers;
    Ok(Document {
        state: DocState { width: w, height: h, layers, active, selection: None },
        title: "Untitled".into(),
        path: None,
        dirty: false,
        next_id,
    })
}

/// Read a hierarchy → level → tiles and return `(width, height, bpp, pixels)`
/// with pixels interleaved channel by channel as stored in the file.
fn read_drawable(cur: &Cur, hptr: u64, compression: u32) -> Result<(u32, u32, u32, Vec<u8>), String> {
    let mut p = usize::try_from(hptr).map_err(|_| "invalid hierarchy pointer")?;
    let w = cur.u32(&mut p)?;
    let h = cur.u32(&mut p)?;
    let bpp = cur.u32(&mut p)?;
    let lptr = cur.ptr(&mut p)?;
    if w == 0 || h == 0 || bpp == 0 || bpp > 16 || w as u64 * h as u64 * bpp as u64 > 2 * MAX_PIXELS * 8 {
        return Err("invalid drawable size in XCF file".into());
    }
    let mut lp = usize::try_from(lptr).map_err(|_| "invalid level pointer")?;
    let lw = cur.u32(&mut lp)?;
    let lh = cur.u32(&mut lp)?;
    if lw != w || lh != h {
        return Err("unsupported reduced-resolution XCF layer".into());
    }
    let tiles_x = w.div_ceil(TILE);
    let tiles_y = h.div_ceil(TILE);
    let tile_bytes = (TILE * TILE * bpp) as usize;
    let mut out = vec![0u8; w as usize * h as usize * bpp as usize];
    let mut scratch: Vec<u8> = Vec::with_capacity(tile_bytes);
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let tptr = cur.ptr(&mut lp)?;
            if tptr == 0 {
                continue; // empty (fully transparent / zero) tile
            }
            let tp = usize::try_from(tptr).map_err(|_| "invalid tile pointer")?;
            let tw = (w - tx * TILE).min(TILE);
            let th = (h - ty * TILE).min(TILE);
            let raw: &[u8] = match compression {
                0 => {
                    let n = (tw * th * bpp) as usize;
                    if tp + n > cur.b.len() {
                        return Err("the XCF file is incomplete or damaged".into());
                    }
                    &cur.b[tp..tp + n]
                }
                1 => {
                    let mut src = cur.b.get(tp..).ok_or("the XCF file is incomplete or damaged")?;
                    scratch.clear();
                    scratch.resize((tw * th * bpp) as usize, 0);
                    let plane = (tw * th) as usize;
                    for c in 0..bpp as usize {
                        rle_decode_plane(&mut src, &mut scratch[c * plane..(c + 1) * plane])?;
                    }
                    // Re-interleave the planar streams.
                    let mut inter = vec![0u8; (tw * th * bpp) as usize];
                    for i in 0..plane {
                        for c in 0..bpp as usize {
                            inter[i * bpp as usize + c] = scratch[c * plane + i];
                        }
                    }
                    scratch = inter;
                    &scratch
                }
                _ => {
                    let mut dec = ZlibDecoder::new(&cur.b[tp.min(cur.b.len())..]);
                    let mut buf = Vec::with_capacity((tw * th * bpp) as usize);
                    dec.read_to_end(&mut buf).map_err(|e| format!("corrupt zlib tile in XCF file: {e}"))?;
                    if buf.len() < (tw * th * bpp) as usize {
                        return Err("corrupt zlib tile in XCF file".into());
                    }
                    scratch = buf;
                    &scratch
                }
            };
            // Scatter the tile into the full drawable buffer.
            let row_bytes = (tw * bpp) as usize;
            for y in 0..th as usize {
                let src = &raw[y * row_bytes..(y + 1) * row_bytes];
                let dst_off = (((ty * TILE) as usize + y) * w as usize + (tx * TILE) as usize) * bpp as usize;
                out[dst_off..dst_off + row_bytes].copy_from_slice(src);
            }
        }
    }
    Ok((w, h, bpp, out))
}

/// Convert raw drawable pixels to RGBA8 using the image color model.
fn to_rgba(cur: &Cur, ltype: u32, base: u32, bpp: u32, raw: &[u8], palette: &[[u8; 3]]) -> Result<Vec<u8>, String> {
    let _ = (cur, ltype);
    let n = raw.len() / bpp.max(1) as usize;
    let mut out = Vec::with_capacity(n * 4);
    match base {
        0 => {
            if bpp == 4 {
                out.extend_from_slice(raw);
            } else if bpp == 3 {
                for px in raw.chunks_exact(3) {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            } else {
                return Err("unsupported RGB layer depth in XCF file".into());
            }
        }
        1 => {
            if bpp == 2 {
                for px in raw.chunks_exact(2) {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
            } else if bpp == 1 {
                for px in raw {
                    out.extend_from_slice(&[*px, *px, *px, 255]);
                }
            } else {
                return Err("unsupported grayscale layer depth in XCF file".into());
            }
        }
        _ => {
            if palette.is_empty() {
                return Err("indexed XCF file without a color map".into());
            }
            let get = |i: u8| palette.get(i as usize).copied().unwrap_or([0, 0, 0]);
            match bpp {
                2 => {
                    for px in raw.chunks_exact(2) {
                        let c = get(px[0]);
                        out.extend_from_slice(&[c[0], c[1], c[2], px[1]]);
                    }
                }
                1 => {
                    for px in raw {
                        let c = get(*px);
                        out.extend_from_slice(&[c[0], c[1], c[2], 255]);
                    }
                }
                _ => return Err("unsupported indexed layer depth in XCF file".into()),
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// Encode the document as an XCF file (version 0 header, RLE tiles).
pub fn encode(doc: &Document) -> Vec<u8> {
    let st = &doc.state;
    let (w, h) = (st.width, st.height);
    let n = st.layers.len();
    let mut o: Vec<u8> = Vec::new();
    o.extend_from_slice(b"gimp xcf file\0");
    put_u32(&mut o, w);
    put_u32(&mut o, h);
    put_u32(&mut o, 0); // base type: RGB
    // Image properties: RLE compression.
    put_prop(&mut o, PROP_COMPRESSION, &[1]);
    put_prop(&mut o, PROP_END, &[]);

    // Layer pointer list, topmost first, then the empty channel list.
    let list_at = o.len();
    for _ in 0..n {
        put_u32(&mut o, 0);
    }
    put_u32(&mut o, 0);
    put_u32(&mut o, 0);

    for (slot, i) in (0..n).rev().enumerate() {
        let layer = &st.layers[i];
        let layer_at = o.len() as u32;
        patch_u32(&mut o, list_at + slot * 4, layer_at);

        put_u32(&mut o, w);
        put_u32(&mut o, h);
        put_u32(&mut o, 1); // RGBA
        put_string(&mut o, &layer.name);
        put_prop(&mut o, PROP_OFFSETS, &[0u8; 8]);
        put_prop(&mut o, PROP_MODE, &mode_to_xcf(layer.blend).to_be_bytes());
        let op = (layer.opacity.clamp(0.0, 1.0) * 255.0).round() as u32;
        put_prop(&mut o, PROP_OPACITY, &op.to_be_bytes());
        put_prop(&mut o, PROP_VISIBLE, &(layer.visible as u32).to_be_bytes());
        if i == st.active {
            put_prop(&mut o, PROP_ACTIVE_LAYER, &[]);
        }
        put_prop(&mut o, PROP_END, &[]);
        let hptr_at = o.len();
        put_u32(&mut o, 0); // hierarchy pointer (patched below)
        put_u32(&mut o, 0); // no layer mask
        put_u32(&mut o, 0); // end of effects list

        // Hierarchy: one real level, no dummy levels.
        let hier_at = o.len() as u32;
        patch_u32(&mut o, hptr_at, hier_at);
        put_u32(&mut o, w);
        put_u32(&mut o, h);
        put_u32(&mut o, 4);
        let lptr_at = o.len();
        put_u32(&mut o, 0);
        put_u32(&mut o, 0); // end of level list

        // Level: tile pointers row-major, then the tile data back to back.
        let level_at = o.len() as u32;
        patch_u32(&mut o, lptr_at, level_at);
        put_u32(&mut o, w);
        put_u32(&mut o, h);
        let tiles_x = w.div_ceil(TILE);
        let tiles_y = h.div_ceil(TILE);
        let tiles_at = o.len();
        for _ in 0..tiles_x * tiles_y {
            put_u32(&mut o, 0);
        }
        put_u32(&mut o, 0); // end of tile list

        let raw = layer.pixels.as_raw();
        let pw = layer.pixels.width();
        let mut k = 0usize;
        let mut plane = Vec::new();
        let mut tile = Vec::new();
        let bpp = 4usize;
        for ty in 0..tiles_y {
            for tx in 0..tiles_x {
                let tpos = o.len() as u32;
                patch_u32(&mut o, tiles_at + k * 4, tpos);
                k += 1;
                let x0 = tx * TILE;
                let y0 = ty * TILE;
                let tw = (w - x0).min(TILE);
                let th = (h - y0).min(TILE);
                let count = (tw * th) as usize;
                tile.clear();
                tile.resize(count * bpp, 0);
                for yy in 0..th {
                    for xx in 0..tw {
                        let sc = ((y0 + yy).min(layer.pixels.height() - 1), (x0 + xx).min(pw - 1));
                        let si = (sc.0 as usize * pw as usize + sc.1 as usize) * 4;
                        let di = (yy * tw + xx) as usize * 4;
                        tile[di..di + 4].copy_from_slice(&raw[si..si + 4]);
                    }
                }
                // RLE: one plane per channel.
                for c in 0..bpp {
                    plane.clear();
                    plane.extend((0..count).map(|i| tile[i * bpp + c]));
                    rle_plane(&plane, &mut o);
                }
            }
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use image::Rgba;

    fn sample() -> Document {
        let mut doc = Document::blank(150, 70, true);
        {
            let st = &mut doc.state;
            let bg = Arc::make_mut(&mut st.layers[0].pixels);
            for (x, y, p) in bg.enumerate_pixels_mut() {
                *p = Rgba([(x * 3) as u8, (y * 5) as u8, ((x + y) * 2) as u8, 255]);
            }
        }
        let mut top = RgbaImage::new(150, 70);
        for (x, y, p) in top.enumerate_pixels_mut() {
            if (x / 7 + y / 5) % 2 == 0 {
                *p = Rgba([200, 40, 90, 180]);
            }
        }
        let mut l = Layer::new(2, "Ink \u{2726} layer", top);
        l.opacity = 0.6;
        l.blend = BlendMode::Multiply;
        doc.state.layers.push(l);
        let mut hidden = Layer::new(3, "Hidden", RgbaImage::from_pixel(150, 70, Rgba([1, 2, 3, 4])));
        hidden.visible = false;
        hidden.blend = BlendMode::Overlay;
        doc.state.layers.push(hidden);
        doc.state.active = 1;
        doc
    }

    #[test]
    fn xcf_roundtrip() {
        let doc = sample();
        let bytes = encode(&doc);
        assert_eq!(&bytes[..14], b"gimp xcf file\0");
        let loaded = decode(&bytes).unwrap();
        assert_eq!(loaded.state.width, 150);
        assert_eq!(loaded.state.height, 70);
        assert_eq!(loaded.state.layers.len(), 3);
        assert_eq!(loaded.state.active, 1);
        for (a, b) in doc.state.layers.iter().zip(loaded.state.layers.iter()) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.visible, b.visible);
            assert_eq!(a.blend, b.blend);
            assert!((a.opacity - b.opacity).abs() < 0.01);
            assert_eq!(a.pixels.as_raw(), b.pixels.as_raw(), "pixels of {}", a.name);
        }
    }

    #[test]
    fn rle_plane_roundtrip() {
        let mut data = Vec::new();
        for i in 0..300usize {
            data.push(if i % 50 < 20 { 7 } else { (i * 37 % 251) as u8 });
        }
        let mut enc = Vec::new();
        rle_plane(&data, &mut enc);
        let mut src = enc.as_slice();
        let mut out = vec![0u8; data.len()];
        rle_decode_plane(&mut src, &mut out).unwrap();
        assert_eq!(data, out);
        assert!(src.is_empty());
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode(b"not an xcf").is_err());
        let mut bad = encode(&sample());
        bad.truncate(bad.len() / 2);
        assert!(decode(&bad).is_err());
    }
}
