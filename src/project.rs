//! Layered project file (`.sbl`) and flattened image export.

use std::fs::File;
use std::io::{BufWriter, Cursor, Read, Write};
use std::path::Path;
use std::sync::Arc;

use image::codecs::png::PngEncoder;
use image::{DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat};

use crate::doc::{BlendMode, DocState, Document, Layer, MAX_DIM, MAX_PIXELS};

const MAGIC: &[u8; 8] = b"SABLEPJ1";
const MAX_LAYERS: u32 = 128;

fn err<E: std::fmt::Display>(context: &str, e: E) -> String {
    format!("{context}: {e}")
}

fn extension(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default()
}

/// True for every layered format Sable can open and save: `.sbl`, `.psd`/`.psb`
/// and GIMP `.xcf`.
pub fn is_layered_path(path: &Path) -> bool {
    matches!(extension(path).as_str(), "sbl" | "psd" | "psb" | "xcf")
}

/// Human-readable name of the layered format a path refers to.
pub fn format_label(path: &Path) -> Option<&'static str> {
    match extension(path).as_str() {
        "sbl" => Some("Sable project"),
        "psd" | "psb" => Some("Photoshop document"),
        "xcf" => Some("GIMP project"),
        _ => None,
    }
}

/// Save the layered document in the format implied by the file extension:
/// `.psd` writes a Photoshop file, `.xcf` a GIMP file, anything else `.sbl`.
pub fn save_project(doc: &Document, path: &Path) -> Result<(), String> {
    match extension(path).as_str() {
        "psd" => {
            let bytes = crate::psd::encode(doc)?;
            std::fs::write(path, bytes).map_err(|e| err("write failed", e))
        }
        "xcf" => {
            let bytes = crate::xcf::encode(doc);
            std::fs::write(path, bytes).map_err(|e| err("write failed", e))
        }
        _ => save_sbl(doc, path),
    }
}

/// Load a layered `.sbl`, `.psd`/`.psb` or `.xcf` document.
pub fn load_project(path: &Path) -> Result<Document, String> {
    let ext = extension(path);
    if ext == "psd" || ext == "psb" || ext == "xcf" {
        let bytes = std::fs::read(path).map_err(|e| err("could not read file", e))?;
        let mut doc = if ext == "xcf" { crate::xcf::decode(&bytes)? } else { crate::psd::decode(&bytes)? };
        doc.title = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into());
        doc.path = Some(path.to_path_buf());
        doc.dirty = false;
        return Ok(doc);
    }
    load_sbl(path)
}

/// Save all layers, blend settings, opacity and the active layer to a `.sbl` file.
fn save_sbl(doc: &Document, path: &Path) -> Result<(), String> {
    let io = || -> Result<(), String> {
        let file = File::create(path).map_err(|e| err("could not create file", e))?;
        let mut w = BufWriter::new(file);
        let st = &doc.state;
        w.write_all(MAGIC).map_err(|e| err("write failed", e))?;
        w.write_all(&st.width.to_le_bytes()).map_err(|e| err("write failed", e))?;
        w.write_all(&st.height.to_le_bytes()).map_err(|e| err("write failed", e))?;
        w.write_all(&(st.active as u32).to_le_bytes()).map_err(|e| err("write failed", e))?;
        w.write_all(&doc.next_id.to_le_bytes()).map_err(|e| err("write failed", e))?;
        w.write_all(&(st.layers.len() as u32).to_le_bytes()).map_err(|e| err("write failed", e))?;
        for layer in &st.layers {
            w.write_all(&layer.id.to_le_bytes()).map_err(|e| err("write failed", e))?;
            let name = layer.name.as_bytes();
            w.write_all(&(name.len() as u32).to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(name).map_err(|e| err("write failed", e))?;
            w.write_all(&[layer.visible as u8]).map_err(|e| err("write failed", e))?;
            w.write_all(&layer.opacity.clamp(0.0, 1.0).to_bits().to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(&[layer.blend.index()]).map_err(|e| err("write failed", e))?;
            let mut png = Vec::new();
            let enc = PngEncoder::new(&mut png);
            enc.write_image(
                layer.pixels.as_raw(),
                layer.pixels.width(),
                layer.pixels.height(),
                ExtendedColorType::Rgba8,
            )
            .map_err(|e| err("layer compression failed", e))?;
            w.write_all(&(png.len() as u32).to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(&png).map_err(|e| err("write failed", e))?;
        }
        w.flush().map_err(|e| err("write failed", e))?;
        Ok(())
    };
    io()
}

/// Load a layered `.sbl` project. Returns the document or a readable error.
fn load_sbl(path: &Path) -> Result<Document, String> {
    let bytes = std::fs::read(path).map_err(|e| err("could not read file", e))?;
    let mut r = Cursor::new(bytes.as_slice());

    let mut read_exact = |n: usize| -> Result<Vec<u8>, String> {
        let mut buf = vec![0u8; n];
        r.read_exact(&mut buf).map_err(|_| "the project file is incomplete or damaged".to_string())?;
        Ok(buf)
    };
    let magic = read_exact(8)?;
    if magic.as_slice() != MAGIC {
        return Err("not a Sable project file".into());
    }
    let u32le = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let w = u32le(&read_exact(4)?);
    let h = u32le(&read_exact(4)?);
    if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM || w as u64 * h as u64 > MAX_PIXELS {
        return Err(format!("unsupported document size {w} x {h}"));
    }
    let active = u32le(&read_exact(4)?) as usize;
    let idb = read_exact(8)?;
    let next_id = u64::from_le_bytes([idb[0], idb[1], idb[2], idb[3], idb[4], idb[5], idb[6], idb[7]]);
    let count = u32le(&read_exact(4)?);
    if count == 0 || count > MAX_LAYERS {
        return Err("invalid layer count".into());
    }
    let mut layers = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let idb = read_exact(8)?;
        let id = u64::from_le_bytes([idb[0], idb[1], idb[2], idb[3], idb[4], idb[5], idb[6], idb[7]]);
        let name_len = u32le(&read_exact(4)?) as usize;
        if name_len > 1024 {
            return Err("invalid layer name".into());
        }
        let name = String::from_utf8_lossy(&read_exact(name_len)?).to_string();
        let visible = read_exact(1)?[0] != 0;
        let opacity = f32::from_bits(u32le(&read_exact(4)?)).clamp(0.0, 1.0);
        let blend = BlendMode::from_index(read_exact(1)?[0]);
        let png_len = u32le(&read_exact(4)?) as usize;
        if png_len > 512 * 1024 * 1024 {
            return Err("invalid layer data".into());
        }
        let png = read_exact(png_len)?;
        let img = image::load_from_memory_with_format(&png, ImageFormat::Png)
            .map_err(|e| err("layer data is corrupted", e))?
            .to_rgba8();
        if img.width() != w || img.height() != h {
            return Err("layer size does not match the document".into());
        }
        layers.push(Layer {
            id,
            name,
            pixels: Arc::new(img),
            visible,
            opacity,
            blend,
        });
    }
    let max_id = layers.iter().map(|l| l.id).max().unwrap_or(0);
    let active = active.min(layers.len() - 1);
    Ok(Document {
        state: DocState { width: w, height: h, layers, active, selection: None },
        title: path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into()),
        path: Some(path.to_path_buf()),
        dirty: false,
        next_id: next_id.max(max_id + 1),
    })
}

/// Visible layer count (exported images are flattened from visible layers).
pub fn is_export_path(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("png") | Some("jpg") | Some("jpeg") | Some("bmp") | Some("tif") | Some("tiff")
    )
}

/// Flatten the document and write it to an image file (PNG, JPEG, BMP, TIFF).
pub fn export_image(doc: &Document, path: &Path) -> Result<(), String> {
    let flat = doc.state.flatten();
    let ext = path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
    let (w, h) = flat.dimensions();
    if ext == "jpg" || ext == "jpeg" {
        // JPEG has no alpha channel: composite over white first.
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            let row = y as usize * w as usize * 4;
            for x in 0..w {
                let i = row + x as usize * 4;
                let a = flat.as_raw()[i + 3] as u32;
                for c in 0..3 {
                    let v = flat.as_raw()[i + c] as u32;
                    rgb.push(((v * a + 255 * (255 - a) + 127) / 255) as u8);
                }
            }
        }
        let img = image::RgbImage::from_raw(w, h, rgb).ok_or("could not build the JPEG buffer")?;
        let file = File::create(path).map_err(|e| err("could not create file", e))?;
        let mut writer = BufWriter::new(file);
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut writer, 93);
        enc.encode(img.as_raw(), w, h, ExtendedColorType::Rgb8)
            .map_err(|e| err("JPEG export failed", e))?;
        return Ok(());
    }
    DynamicImage::ImageRgba8(flat).save(path).map_err(|e| err("export failed", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_roundtrip() {
        let mut doc = Document::blank(24, 16, false);
        let mut top = image::RgbaImage::new(24, 16);
        top.put_pixel(3, 4, image::Rgba([10, 20, 30, 200]));
        let mut layer = Layer::new(7, "Ink", top);
        layer.opacity = 0.5;
        layer.blend = BlendMode::Multiply;
        layer.visible = false;
        doc.state.layers.push(layer);
        doc.state.active = 1;
        doc.next_id = 9;
        let path = std::env::temp_dir().join(format!("sable-test-{}.sbl", std::process::id()));
        save_project(&doc, &path).unwrap();
        let loaded = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.state.width, 24);
        assert_eq!(loaded.state.height, 16);
        assert_eq!(loaded.state.layers.len(), 2);
        assert_eq!(loaded.state.active, 1);
        assert_eq!(loaded.next_id, 9);
        let l = &loaded.state.layers[1];
        assert_eq!(l.name, "Ink");
        assert_eq!(l.blend, BlendMode::Multiply);
        assert!((l.opacity - 0.5).abs() < 1e-6);
        assert!(!l.visible);
        assert_eq!(l.pixels.get_pixel(3, 4).0, [10, 20, 30, 200]);
    }

    #[test]
    fn project_dispatch_psd_xcf() {
        let mut doc = Document::blank(40, 30, false);
        let mut top = image::RgbaImage::new(40, 30);
        top.put_pixel(5, 6, image::Rgba([200, 100, 50, 128]));
        let mut layer = Layer::new(2, "Top layer", top);
        layer.blend = BlendMode::Overlay;
        layer.opacity = 0.75;
        doc.state.layers.push(layer);
        doc.state.active = 1;
        for ext in ["psd", "xcf"] {
            let path = std::env::temp_dir().join(format!("sable-test-{}.{ext}", std::process::id()));
            save_project(&doc, &path).unwrap();
            assert!(is_layered_path(&path));
            let loaded = load_project(&path).unwrap();
            let _ = std::fs::remove_file(&path);
            assert_eq!(loaded.state.width, 40);
            assert_eq!(loaded.state.layers.len(), 2);
            let l = &loaded.state.layers[1];
            assert_eq!(l.name, "Top layer");
            assert_eq!(l.blend, BlendMode::Overlay);
            assert!((l.opacity - 0.75).abs() < 0.01);
            assert_eq!(l.pixels.get_pixel(5, 6).0, [200, 100, 50, 128]);
            assert_eq!(l.pixels.get_pixel(0, 0).0[3], 0);
            assert_eq!(loaded.state.layers[0].pixels.get_pixel(0, 0).0, [255, 255, 255, 255]);
        }
    }

    #[test]
    fn every_blend_mode_survives_psd_and_xcf() {
        for ext in ["psd", "xcf"] {
            let mut doc = Document::blank(8, 8, false);
            let mut expect = Vec::new();
            for (i, m) in BlendMode::ALL.iter().enumerate() {
                let mut l = Layer::new(i as u64 + 2, format!("Layer {}", m.label()), image::RgbaImage::from_pixel(8, 8, image::Rgba([10, 20, 30, 255])));
                l.blend = *m;
                expect.push(*m);
                doc.state.layers.push(l);
            }
            let path = std::env::temp_dir().join(format!("sable-modes-{}.{ext}", std::process::id()));
            save_project(&doc, &path).unwrap();
            let loaded = load_project(&path).unwrap();
            let _ = std::fs::remove_file(&path);
            let got: Vec<BlendMode> = loaded.state.layers.iter().skip(1).map(|l| l.blend).collect();
            assert_eq!(got, expect, "blend modes through .{ext}");
        }
    }

    #[test]
    fn rejects_garbage() {
        let path = std::env::temp_dir().join(format!("sable-bad-{}.sbl", std::process::id()));
        std::fs::write(&path, b"not a project").unwrap();
        let res = load_project(&path);
        let _ = std::fs::remove_file(&path);
        assert!(res.is_err());
    }
}
