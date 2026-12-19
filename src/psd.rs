//! Adobe Photoshop PSD / PSB project files, read and written with `ag-psd`.
//!
//! Layers keep their name, blend mode, opacity, visibility and position.
//! Layer groups and masks are flattened on import (a mask is applied to the
//! layer's alpha); adjustment, text and smart-object layers without pixels are
//! skipped. Files are always written as 8-bit RGB PSDs with a merged preview.

use ag_psd::psd::{
    BlendMode as PsdBlend, ColorMode, Layer as PsdLayer, LayerMaskData, PixelData, Psd, ReadOptions,
    WriteOptions,
};
use ag_psd::{read_psd, write_psd};
use image::RgbaImage;

use crate::doc::{BlendMode, DocState, Document, Layer, MAX_DIM, MAX_PIXELS};

fn blend_from_psd(b: PsdBlend) -> BlendMode {
    match b {
        PsdBlend::Multiply => BlendMode::Multiply,
        PsdBlend::Screen => BlendMode::Screen,
        PsdBlend::Overlay => BlendMode::Overlay,
        PsdBlend::Darken | PsdBlend::DarkerColor => BlendMode::Darken,
        PsdBlend::Lighten | PsdBlend::LighterColor => BlendMode::Lighten,
        PsdBlend::LinearDodge => BlendMode::Add,
        PsdBlend::Difference => BlendMode::Difference,
        PsdBlend::ColorDodge => BlendMode::ColorDodge,
        PsdBlend::ColorBurn => BlendMode::ColorBurn,
        PsdBlend::LinearBurn => BlendMode::LinearBurn,
        PsdBlend::HardLight => BlendMode::HardLight,
        PsdBlend::SoftLight => BlendMode::SoftLight,
        PsdBlend::VividLight => BlendMode::VividLight,
        PsdBlend::LinearLight => BlendMode::LinearLight,
        PsdBlend::PinLight => BlendMode::PinLight,
        PsdBlend::Subtract => BlendMode::Subtract,
        PsdBlend::Divide => BlendMode::Divide,
        PsdBlend::Exclusion => BlendMode::Exclusion,
        _ => BlendMode::Normal,
    }
}

fn blend_to_psd(b: BlendMode) -> PsdBlend {
    match b {
        BlendMode::Normal => PsdBlend::Normal,
        BlendMode::Multiply => PsdBlend::Multiply,
        BlendMode::Screen => PsdBlend::Screen,
        BlendMode::Overlay => PsdBlend::Overlay,
        BlendMode::Darken => PsdBlend::Darken,
        BlendMode::Lighten => PsdBlend::Lighten,
        BlendMode::Add => PsdBlend::LinearDodge,
        BlendMode::Difference => PsdBlend::Difference,
        BlendMode::ColorDodge => PsdBlend::ColorDodge,
        BlendMode::ColorBurn => PsdBlend::ColorBurn,
        BlendMode::LinearBurn => PsdBlend::LinearBurn,
        BlendMode::HardLight => PsdBlend::HardLight,
        BlendMode::SoftLight => PsdBlend::SoftLight,
        BlendMode::VividLight => PsdBlend::VividLight,
        BlendMode::LinearLight => PsdBlend::LinearLight,
        BlendMode::PinLight => PsdBlend::PinLight,
        BlendMode::Subtract => PsdBlend::Subtract,
        BlendMode::Divide => PsdBlend::Divide,
        BlendMode::Exclusion => PsdBlend::Exclusion,
    }
}

/// Expand a pixel buffer to RGBA8 no matter whether it has 1, 3 or 4 channels.
fn as_rgba(data: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let n = w as usize * h as usize;
    match data.len().checked_sub(n * 4) {
        Some(0) => Some(data.to_vec()),
        _ if data.len() == n * 3 => {
            let mut out = Vec::with_capacity(n * 4);
            for px in data.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            Some(out)
        }
        _ if data.len() == n => Some(data.iter().flat_map(|v| [*v, *v, *v, 255]).collect()),
        _ => None,
    }
}

/// Multiply a layer-local image's alpha by a PSD layer mask (mask pixels are
/// gray RGBA buffers positioned in document coordinates). Disabled masks are
/// ignored; areas outside the mask rectangle take the mask's default colour.
fn apply_mask(img: &mut RgbaImage, ox: i64, oy: i64, mask: &Option<LayerMaskData>) {
    let Some(mask) = mask.as_ref() else { return };
    if mask.disabled.unwrap_or(false) {
        return;
    }
    let Some(m) = mask.image_data.as_ref().or(mask.canvas.as_ref()) else { return };
    let (mw, mh) = (m.width as i64, m.height as i64);
    if mw == 0 || mh == 0 || m.data.len() < (mw * mh * 4) as usize {
        return;
    }
    let mx0 = mask.left.map(|v| v.round() as i64).unwrap_or(ox);
    let my0 = mask.top.map(|v| v.round() as i64).unwrap_or(oy);
    let outside = mask.default_color.unwrap_or(0.0).clamp(0.0, 255.0) as u32;
    for (x, y, px) in img.enumerate_pixels_mut() {
        let mx = ox + x as i64 - mx0;
        let my = oy + y as i64 - my0;
        let v = if mx >= 0 && my >= 0 && mx < mw && my < mh {
            let i = ((my * mw + mx) * 4) as usize;
            let (r, g, b) = (m.data[i] as u32, m.data[i + 1] as u32, m.data[i + 2] as u32);
            // Mask buffers are gray; tolerate data stored in any channel.
            if m.data[i + 3] == 0 && r == 0 && g == 0 && b != 0 { b } else { r }
        } else {
            outside
        };
        px.0[3] = ((px.0[3] as u32 * v + 127) / 255) as u8;
    }
}

/// Visit every pixel-carrying leaf layer, bottom-most first.
fn collect_layers<'a>(layers: &'a [PsdLayer], out: &mut Vec<&'a PsdLayer>) {
    for l in layers {
        if let Some(children) = &l.children {
            if !children.is_empty() {
                collect_layers(children, out);
                continue;
            }
        }
        if l.image_data.is_some() || l.additional_info.adjustment.is_none() {
            out.push(l);
        }
    }
}

/// Decode a PSD or PSB file into a document (title and path are left for the caller).
pub fn decode(bytes: &[u8]) -> Result<Document, String> {
    let opts = ReadOptions { use_image_data: Some(true), ..Default::default() };
    let psd = read_psd(bytes, &opts).map_err(|e| format!("could not read PSD: {e}"))?;
    let w = psd.width.round().max(0.0) as u32;
    let h = psd.height.round().max(0.0) as u32;
    if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM || w as u64 * h as u64 > MAX_PIXELS {
        return Err(format!("unsupported document size {w} x {h}"));
    }

    let mut leaves: Vec<&PsdLayer> = Vec::new();
    if let Some(children) = &psd.children {
        collect_layers(children, &mut leaves);
    }

    let mut layers: Vec<Layer> = Vec::new();
    for (i, l) in leaves.iter().enumerate() {
        let Some(pix) = l.image_data.as_ref().or(l.canvas.as_ref()) else { continue };
        let (lw, lh) = (pix.width, pix.height);
        if lw == 0 || lh == 0 {
            continue;
        }
        let Some(rgba) = as_rgba(&pix.data, lw, lh) else { continue };
        let Some(mut img) = RgbaImage::from_raw(lw, lh, rgba) else { continue };
        let ox = l.left.unwrap_or(0.0).round() as i64;
        let oy = l.top.unwrap_or(0.0).round() as i64;

        // Fold layer masks (and vector/real masks) into the layer's alpha.
        apply_mask(&mut img, ox, oy, &l.additional_info.mask);
        apply_mask(&mut img, ox, oy, &l.additional_info.real_mask);

        // PSD layers may be smaller than the canvas and sit anywhere (even
        // partly outside it). Composite the layer onto a full-canvas buffer.
        // Layer masks are already folded into the layer's alpha channel.
        let full = if lw == w && lh == h && ox == 0 && oy == 0 {
            img
        } else {
            let mut canvas = RgbaImage::new(w, h);
            let sx0 = (-ox).max(0) as i64;
            let sy0 = (-oy).max(0) as i64;
            let dx0 = ox.max(0) as i64;
            let dy0 = oy.max(0) as i64;
            let cw = (lw as i64 - sx0).min(w as i64 - dx0);
            let ch = (lh as i64 - sy0).min(h as i64 - dy0);
            if cw > 0 && ch > 0 {
                for y in 0..ch {
                    let src_row = ((sy0 + y) as u32 * lw + sx0 as u32) as usize * 4;
                    let dst_row = ((dy0 + y) as u32 * w + dx0 as u32) as usize * 4;
                    let n = cw as usize * 4;
                    let src = &img.as_raw()[src_row..src_row + n];
                    canvas.as_mut()[dst_row..dst_row + n].copy_from_slice(src);
                }
            }
            canvas
        };

        let name = l.additional_info.name.clone().unwrap_or_default();
        let name = name.trim_matches('\0').trim();
        let name = if name.is_empty() { format!("Layer {}", i + 1) } else { name.to_string() };
        let mut layer = Layer::new(i as u64 + 1, name, full);
        layer.opacity = l.opacity.unwrap_or(1.0).clamp(0.0, 1.0) as f32;
        layer.visible = !l.hidden.unwrap_or(false);
        layer.blend = l.blend_mode.map(blend_from_psd).unwrap_or(BlendMode::Normal);
        layers.push(layer);
    }

    // Flattened PSD (no layer records): fall back to the merged image.
    if layers.is_empty() {
        let merged = psd
            .image_data
            .as_ref()
            .or(psd.canvas.as_ref())
            .and_then(|p| {
                let data = as_rgba(&p.data, w, h)?;
                RgbaImage::from_raw(w, h, data)
            })
            .ok_or("the PSD file contains no layer or image data")?;
        layers.push(Layer::new(1, "Background", merged));
    }

    let next_id = layers.iter().map(|l| l.id).max().unwrap_or(0) + 1;
    let active = layers.len() - 1;
    Ok(Document {
        state: DocState { width: w, height: h, layers, active, selection: None },
        title: "Untitled".into(),
        path: None,
        dirty: false,
        next_id,
    })
}

/// Encode the document as an 8-bit RGB PSD with all layers and a merged preview.
pub fn encode(doc: &Document) -> Result<Vec<u8>, String> {
    let st = &doc.state;
    let (w, h) = (st.width, st.height);
    if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM {
        return Err(format!("unsupported document size {w} x {h}"));
    }
    let composite = st.flatten();
    let mut children: Vec<PsdLayer> = Vec::with_capacity(st.layers.len());
    for layer in &st.layers {
        let mut l = PsdLayer::default();
        l.additional_info.name = Some(layer.name.clone());
        l.top = Some(0.0);
        l.left = Some(0.0);
        l.bottom = Some(h as f64);
        l.right = Some(w as f64);
        l.opacity = Some(layer.opacity.clamp(0.0, 1.0) as f64);
        l.blend_mode = Some(blend_to_psd(layer.blend));
        l.hidden = Some(!layer.visible);
        l.image_data = Some(PixelData { width: w, height: h, data: layer.pixels.as_raw().clone() });
        children.push(l);
    }
    let psd = Psd {
        width: w as f64,
        height: h as f64,
        channels: Some(4.0),
        bits_per_channel: Some(8.0),
        color_mode: Some(ColorMode::Rgb),
        children: if children.is_empty() { None } else { Some(children) },
        image_data: Some(PixelData { width: w, height: h, data: composite.as_raw().clone() }),
        ..Default::default()
    };
    let opts = WriteOptions {
        generate_thumbnail: Some(false),
        trim_image_data: Some(false),
        no_background: Some(true),
        compress: Some(false),
        ..Default::default()
    };
    Ok(write_psd(&psd, &opts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use image::Rgba;

    fn sample() -> Document {
        let mut doc = Document::blank(96, 64, true);
        {
            let bg = Arc::make_mut(&mut doc.state.layers[0].pixels);
            for (x, y, p) in bg.enumerate_pixels_mut() {
                *p = Rgba([(x * 2) as u8, (y * 3) as u8, 40, 255]);
            }
        }
        let mut top = RgbaImage::new(96, 64);
        for (x, y, p) in top.enumerate_pixels_mut() {
            if x > 10 && y > 10 {
                *p = Rgba([220, 30, 60, 190]);
            }
        }
        let mut l = Layer::new(2, "Crimson \u{2726}", top);
        l.opacity = 0.5;
        l.blend = BlendMode::Multiply;
        doc.state.layers.push(l);
        let mut hidden = Layer::new(3, "Hidden", RgbaImage::from_pixel(96, 64, Rgba([9, 8, 7, 255])));
        hidden.visible = false;
        hidden.blend = BlendMode::Screen;
        doc.state.layers.push(hidden);
        doc.state.active = 1;
        doc
    }

    #[test]
    fn psd_roundtrip() {
        let doc = sample();
        let bytes = encode(&doc).unwrap();
        assert_eq!(&bytes[..4], b"8BPS");
        let loaded = decode(&bytes).unwrap();
        assert_eq!(loaded.state.width, 96);
        assert_eq!(loaded.state.height, 64);
        assert_eq!(loaded.state.layers.len(), 3);
        assert_eq!(loaded.state.active, 2);
        for (a, b) in doc.state.layers.iter().zip(loaded.state.layers.iter()) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.visible, b.visible);
            assert_eq!(a.blend, b.blend);
            assert!((a.opacity - b.opacity).abs() < 0.01);
            assert_eq!(a.pixels.as_raw(), b.pixels.as_raw(), "pixels of {}", a.name);
        }
    }

    #[test]
    fn mask_is_applied_to_layer_alpha() {
        use ag_psd::psd::{LayerMaskData, Psd as Model};
        let (w, h) = (40u32, 30u32);
        let mut layer = PsdLayer::default();
        layer.additional_info.name = Some("Masked".into());
        layer.left = Some(0.0);
        layer.top = Some(0.0);
        layer.right = Some(w as f64);
        layer.bottom = Some(h as f64);
        layer.image_data = Some(PixelData { width: w, height: h, data: [200, 10, 20, 255].repeat((w * h) as usize) });
        // Mask covers the right half of the canvas only; left half is outside.
        let (mw, mh) = (w / 2, h);
        let mut mdata = Vec::with_capacity((mw * mh * 4) as usize);
        for y in 0..mh {
            for x in 0..mw {
                let v = if y < h / 2 { 255 } else { 0 };
                mdata.extend_from_slice(&[v, v, v, 255]);
                let _ = x;
            }
        }
        layer.additional_info.mask = Some(LayerMaskData {
            left: Some((w / 2) as f64),
            top: Some(0.0),
            right: Some(w as f64),
            bottom: Some(h as f64),
            default_color: Some(0.0),
            image_data: Some(PixelData { width: mw, height: mh, data: mdata }),
            ..Default::default()
        });
        let model = Model {
            width: w as f64,
            height: h as f64,
            channels: Some(4.0),
            bits_per_channel: Some(8.0),
            color_mode: Some(ColorMode::Rgb),
            children: Some(vec![layer]),
            image_data: Some(PixelData { width: w, height: h, data: [200, 10, 20, 255].repeat((w * h) as usize) }),
            ..Default::default()
        };
        let bytes = write_psd(&model, &WriteOptions { generate_thumbnail: Some(false), ..Default::default() });
        let doc = decode(&bytes).unwrap();
        let img = &doc.state.layers[0].pixels;
        let a = |x: u32, y: u32| img.get_pixel(x, y).0[3];
        assert_eq!(a(5, 5), 0, "outside the mask");
        assert_eq!(a(30, 5), 255, "inside the white half of the mask");
        assert_eq!(a(30, 25), 0, "inside the black half of the mask");
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode(b"not a psd").is_err());
        let mut bad = encode(&sample()).unwrap();
        bad.truncate(bad.len() / 3);
        assert!(decode(&bad).is_err());
    }
}
