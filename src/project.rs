//! Layered project file (`.sbl`) and flattened image export.

use std::fs::File;
use std::io::{BufWriter, Cursor, Read, Write};
use std::path::Path;
use std::sync::Arc;

use image::codecs::gif::{GifEncoder, Repeat};
use image::codecs::png::PngEncoder;
use image::{Delay, DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, RgbaImage};

use crate::doc::{BlendMode, DocState, Document, Frame, Layer, DEFAULT_FPS, FRAME_ID_BASE, MAX_DIM, MAX_FPS, MAX_PIXELS};

/// Single-frame project (the original format).
const MAGIC: &[u8; 8] = b"SABLEPJ1";
/// Animated project: the same layer records, repeated for every animation frame.
const MAGIC_ANIM: &[u8; 8] = b"SABLEPJ2";
const MAX_LAYERS: u32 = 128;
const MAX_FRAMES: u32 = 512;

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

fn u32le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn u64le(b: &[u8]) -> u64 {
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

/// One layer record: id, name, visibility, opacity, blend mode and a PNG of its pixels.
fn write_layer<W: Write>(w: &mut W, layer: &Layer) -> Result<(), String> {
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
    Ok(())
}

/// One frame record: the active layer index followed by its layers.
fn write_frame<W: Write>(w: &mut W, st: &DocState) -> Result<(), String> {
    w.write_all(&(st.active as u32).to_le_bytes()).map_err(|e| err("write failed", e))?;
    w.write_all(&(st.layers.len() as u32).to_le_bytes()).map_err(|e| err("write failed", e))?;
    for layer in &st.layers {
        write_layer(w, layer)?;
    }
    Ok(())
}

/// Read one frame record (active layer index, layer count, layers).
fn read_frame(read: &mut impl FnMut(usize) -> Result<Vec<u8>, String>, w: u32, h: u32, active: usize) -> Result<DocState, String> {
    let count = u32le(&read(4)?);
    if count == 0 || count > MAX_LAYERS {
        return Err("invalid layer count".into());
    }
    let mut layers = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let id = u64le(&read(8)?);
        let name_len = u32le(&read(4)?) as usize;
        if name_len > 1024 {
            return Err("invalid layer name".into());
        }
        let name = String::from_utf8_lossy(&read(name_len)?).to_string();
        let visible = read(1)?[0] != 0;
        let opacity = f32::from_bits(u32le(&read(4)?)).clamp(0.0, 1.0);
        let blend = BlendMode::from_index(read(1)?[0]);
        let png_len = u32le(&read(4)?) as usize;
        if png_len > 512 * 1024 * 1024 {
            return Err("invalid layer data".into());
        }
        let png = read(png_len)?;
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
    let active = active.min(layers.len() - 1);
    Ok(DocState { width: w, height: h, layers, active, selection: None })
}

/// Save the document as `.sbl`. A single-frame document is written in the
/// original format (`SABLEPJ1`); animations use `SABLEPJ2`, which stores every
/// frame's layers, the frame rate and the selected frame.
fn save_sbl(doc: &Document, path: &Path) -> Result<(), String> {
    let snap = doc.snapshot();
    let st = &snap.state;
    let io = || -> Result<(), String> {
        let file = File::create(path).map_err(|e| err("could not create file", e))?;
        let mut w = BufWriter::new(file);
        if snap.frames.len() <= 1 {
            w.write_all(MAGIC).map_err(|e| err("write failed", e))?;
            w.write_all(&st.width.to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(&st.height.to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(&(st.active as u32).to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(&doc.next_id.to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(&(st.layers.len() as u32).to_le_bytes()).map_err(|e| err("write failed", e))?;
            for layer in &st.layers {
                write_layer(&mut w, layer)?;
            }
        } else {
            w.write_all(MAGIC_ANIM).map_err(|e| err("write failed", e))?;
            w.write_all(&st.width.to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(&st.height.to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(&doc.next_id.to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(&doc.fps.clamp(1, MAX_FPS).to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(&(snap.active_frame as u32).to_le_bytes()).map_err(|e| err("write failed", e))?;
            w.write_all(&(snap.frames.len() as u32).to_le_bytes()).map_err(|e| err("write failed", e))?;
            for frame in &snap.frames {
                write_frame(&mut w, &frame.state)?;
            }
        }
        w.flush().map_err(|e| err("write failed", e))?;
        Ok(())
    };
    io()
}

/// Load a layered `.sbl` project (single frame or animation). Returns the document or a readable error.
fn load_sbl(path: &Path) -> Result<Document, String> {
    let bytes = std::fs::read(path).map_err(|e| err("could not read file", e))?;
    let mut r = Cursor::new(bytes.as_slice());

    let mut read_exact = |n: usize| -> Result<Vec<u8>, String> {
        let mut buf = vec![0u8; n];
        r.read_exact(&mut buf).map_err(|_| "the project file is incomplete or damaged".to_string())?;
        Ok(buf)
    };
    let magic = read_exact(8)?;
    let animated = if magic.as_slice() == MAGIC {
        false
    } else if magic.as_slice() == MAGIC_ANIM {
        true
    } else {
        return Err("not a Sable project file".into());
    };
    let w = u32le(&read_exact(4)?);
    let h = u32le(&read_exact(4)?);
    if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM || w as u64 * h as u64 > MAX_PIXELS {
        return Err(format!("unsupported document size {w} x {h}"));
    }
    let (states, active_frame, fps, next_id) = if !animated {
        let active = u32le(&read_exact(4)?) as usize;
        let next_id = u64le(&read_exact(8)?);
        let st = read_frame(&mut read_exact, w, h, active)?;
        (vec![st], 0usize, DEFAULT_FPS, next_id)
    } else {
        let next_id = u64le(&read_exact(8)?);
        let fps = u32le(&read_exact(4)?).clamp(1, MAX_FPS);
        let active_frame = u32le(&read_exact(4)?) as usize;
        let frame_count = u32le(&read_exact(4)?);
        if frame_count == 0 || frame_count > MAX_FRAMES {
            return Err("invalid frame count".into());
        }
        let mut states = Vec::with_capacity(frame_count as usize);
        for _ in 0..frame_count {
            let active = u32le(&read_exact(4)?) as usize;
            states.push(read_frame(&mut read_exact, w, h, active)?);
        }
        (states, active_frame, fps, next_id)
    };
    let max_layer_id = states.iter().flat_map(|s| s.layers.iter()).map(|l| l.id).max().unwrap_or(0);
    let mut frames = Vec::with_capacity(states.len());
    // Frame ids only need to be unique inside this session, so they come from
    // a separate high range and never disturb the persisted layer id counter.
    for (i, st) in states.into_iter().enumerate() {
        frames.push(Frame { id: FRAME_ID_BASE | i as u64, state: st });
    }
    let active_frame = active_frame.min(frames.len() - 1);
    let state = frames[active_frame].state.clone();
    Ok(Document {
        state,
        title: path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into()),
        path: Some(path.to_path_buf()),
        dirty: false,
        next_id: next_id.max(max_layer_id + 1),
        frames,
        active_frame,
        fps,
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

/// Frames normally share the document size; if one was resized on its own,
/// scale it to the canvas so every exported frame lines up.
fn fit_to_canvas(img: RgbaImage, w: u32, h: u32) -> RgbaImage {
    if img.width() == w && img.height() == h {
        return img;
    }
    image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle)
}

/// Write every frame of the document as one looping animated GIF, using the
/// timeline's frame rate.
pub fn export_gif(doc: &Document, path: &Path) -> Result<(), String> {
    let (w, h) = (doc.state.width, doc.state.height);
    if w == 0 || h == 0 {
        return Err("the document is empty".into());
    }
    let fps = doc.fps.clamp(1, MAX_FPS);
    let file = File::create(path).map_err(|e| err("could not create file", e))?;
    let mut writer = BufWriter::new(file);
    {
        let mut enc = GifEncoder::new_with_speed(&mut writer, 10);
        enc.set_repeat(Repeat::Infinite).map_err(|e| err("GIF export failed", e))?;
        let delay = Delay::from_numer_denom_ms(1000, fps);
        for i in 0..doc.frames.len() {
            let flat = fit_to_canvas(doc.frame_image(i), w, h);
            enc.encode_frame(image::Frame::from_parts(flat, 0, 0, delay))
                .map_err(|e| err("GIF export failed", e))?;
        }
    }
    writer.flush().map_err(|e| err("write failed", e))?;
    Ok(())
}

/// Write every frame as `name_0001.png`, `name_0002.png`, … into `dir`.
/// Returns the number of files written.
pub fn export_png_sequence(doc: &Document, dir: &Path) -> Result<usize, String> {
    let (w, h) = (doc.state.width, doc.state.height);
    if w == 0 || h == 0 {
        return Err("the document is empty".into());
    }
    let stem = doc.title.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_else(|| doc.title.clone());
    let stem: String = stem.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect();
    let stem = if stem.trim().is_empty() { "frame".to_string() } else { stem };
    let n = doc.frames.len();
    for i in 0..n {
        let flat = fit_to_canvas(doc.frame_image(i), w, h);
        let path = dir.join(format!("{stem}_{:04}.png", i + 1));
        DynamicImage::ImageRgba8(flat).save(&path).map_err(|e| err("export failed", e))?;
    }
    Ok(n)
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

    /// Build a three-frame 6x4 document with distinct colours per frame.
    fn animated_doc() -> Document {
        let mut doc = Document::blank(6, 4, true);
        let colours = [[10u8, 20, 30, 255], [40, 50, 60, 255], [70, 80, 90, 255]];
        for (i, c) in colours.iter().enumerate() {
            if i > 0 {
                let id = doc.alloc_id();
                let fid = doc.alloc_id();
                doc.frames.push(Frame {
                    id: fid,
                    state: DocState {
                        width: 6,
                        height: 4,
                        layers: vec![Layer::new(id, format!("Cel {i}"), RgbaImage::from_pixel(6, 4, image::Rgba(*c)))],
                        active: 0,
                        selection: None,
                    },
                });
            } else {
                let px = Arc::new(RgbaImage::from_pixel(6, 4, image::Rgba(*c)));
                doc.state.layers[0].pixels = px.clone();
                doc.frames[0].state.layers[0].pixels = px;
            }
        }
        doc.fps = 24;
        doc.active_frame = 1;
        doc.state = doc.frames[1].state.clone();
        doc
    }

    #[test]
    fn single_frame_projects_keep_the_original_format() {
        let doc = Document::blank(4, 4, false);
        let path = std::env::temp_dir().join(format!("sable-v1-{}.sbl", std::process::id()));
        save_project(&doc, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(&bytes[..8], b"SABLEPJ1");
    }

    #[test]
    fn animated_project_roundtrip() {
        let mut doc = animated_doc();
        // The live frame differs from its strip copy: saving must use the live pixels.
        Arc::make_mut(&mut doc.state.layers[0].pixels).put_pixel(5, 3, image::Rgba([1, 2, 3, 255]));
        let path = std::env::temp_dir().join(format!("sable-anim-{}.sbl", std::process::id()));
        save_project(&doc, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], b"SABLEPJ2");
        let loaded = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.state.width, 6);
        assert_eq!(loaded.state.height, 4);
        assert_eq!(loaded.frames.len(), 3);
        assert_eq!(loaded.active_frame, 1);
        assert_eq!(loaded.fps, 24);
        assert_eq!(loaded.frame_image(0).get_pixel(1, 1).0, [10, 20, 30, 255]);
        assert_eq!(loaded.frame_image(1).get_pixel(0, 0).0, [40, 50, 60, 255]);
        assert_eq!(loaded.frame_image(1).get_pixel(5, 3).0, [1, 2, 3, 255]);
        assert_eq!(loaded.frame_image(2).get_pixel(2, 2).0, [70, 80, 90, 255]);
        assert_eq!(loaded.state.layers[0].name, "Cel 1");
        // All layer and frame ids stay unique so editing keeps working after loading.
        let mut ids: Vec<u64> = loaded.frames.iter().flat_map(|f| f.state.layers.iter().map(|l| l.id)).collect();
        ids.extend(loaded.frames.iter().map(|f| f.id));
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total);
        assert!(loaded.frames.iter().all(|f| f.id >= 1));
    }

    #[test]
    fn gif_export_contains_every_frame() {
        let doc = animated_doc();
        let path = std::env::temp_dir().join(format!("sable-anim-{}.gif", std::process::id()));
        export_gif(&doc, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(bytes.starts_with(b"GIF89a"));
        use image::AnimationDecoder;
        let opts = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&bytes)).unwrap();
        let frames: Vec<_> = opts.into_frames().collect::<Result<Vec<_>, _>>().unwrap();
        assert_eq!(frames.len(), 3);
        let first = frames[0].buffer();
        assert_eq!((first.width(), first.height()), (6, 4));
        let p = first.get_pixel(1, 1).0;
        assert!(p[0] < 40 && p[1] < 50, "first frame should be the near-black cel, got {p:?}");
        // Delay follows the frame rate: 24 fps -> 41.67 ms (rounded to GIF's 10 ms units).
        let delay = frames[0].delay();
        let ms = delay.numer_denom_ms();
        let d = ms.0 as f64 / ms.1 as f64;
        assert!((d - 1000.0 / 24.0).abs() <= 10.0, "delay {d} ms");
    }

    #[test]
    fn png_sequence_export_writes_numbered_files() {
        let doc = animated_doc();
        let dir = std::env::temp_dir().join(format!("sable-seq-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let n = export_png_sequence(&doc, &dir).unwrap();
        assert_eq!(n, 3);
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        assert_eq!(names, vec!["Untitled_0001.png", "Untitled_0002.png", "Untitled_0003.png"]);
        let third = image::open(dir.join("Untitled_0003.png")).unwrap().to_rgba8();
        assert_eq!(third.get_pixel(0, 0).0, [70, 80, 90, 255]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
