//! Application state and all non-visual editor logic (tools, history, files).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use ab_glyph::FontArc;
use eframe::egui::{self, Color32, ColorImage, Context, Pos2, Rect, TextureHandle, TextureOptions, Vec2, vec2};
use image::{Rgba, RgbaImage};

use crate::doc::{
    extract_region, Edit, History, IRect, SelShape, Selection, BlendMode, DocState, Document, Layer, MAX_DIM, MAX_PIXELS,
};
use crate::filters::FilterKind;
use crate::icons::Icon;
use crate::ops;
use crate::project;

// ---------------------------------------------------------------------------
// Tools, menus and dialogs
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Move,
    RectSelect,
    EllipseSelect,
    Brush,
    Eraser,
    Bucket,
    Gradient,
    Line,
    Rect,
    Ellipse,
    Text,
    Eyedropper,
    Hand,
    Zoom,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Tool::Move => "Move",
            Tool::RectSelect => "Rectangular Marquee",
            Tool::EllipseSelect => "Elliptical Marquee",
            Tool::Brush => "Brush",
            Tool::Eraser => "Eraser",
            Tool::Bucket => "Paint Bucket",
            Tool::Gradient => "Gradient",
            Tool::Line => "Line",
            Tool::Rect => "Rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::Text => "Text",
            Tool::Eyedropper => "Eyedropper",
            Tool::Hand => "Hand",
            Tool::Zoom => "Zoom",
        }
    }

    pub fn shortcut(self) -> &'static str {
        match self {
            Tool::Move => "V",
            Tool::RectSelect => "M",
            Tool::EllipseSelect => "Shift+M",
            Tool::Brush => "B",
            Tool::Eraser => "E",
            Tool::Bucket => "K",
            Tool::Gradient => "G",
            Tool::Line => "U",
            Tool::Rect => "Shift+U",
            Tool::Ellipse => "Shift+U",
            Tool::Text => "T",
            Tool::Eyedropper => "I",
            Tool::Hand => "H",
            Tool::Zoom => "Z",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Tool::Move => Icon::Move,
            Tool::RectSelect => Icon::SelectRect,
            Tool::EllipseSelect => Icon::SelectEllipse,
            Tool::Brush => Icon::Brush,
            Tool::Eraser => Icon::Eraser,
            Tool::Bucket => Icon::Bucket,
            Tool::Gradient => Icon::Gradient,
            Tool::Line => Icon::Line,
            Tool::Rect => Icon::Rect,
            Tool::Ellipse => Icon::Ellipse,
            Tool::Text => Icon::Text,
            Tool::Eyedropper => Icon::Eyedropper,
            Tool::Hand => Icon::Hand,
            Tool::Zoom => Icon::Zoom,
        }
    }

    /// One-line help shown in the status bar.
    pub fn hint(self, space_down: bool) -> &'static str {
        if space_down {
            return "Hold Space and drag to pan. Ctrl + scroll to zoom.";
        }
        match self {
            Tool::Move => "Drag to move the active layer. Arrow keys nudge it by one pixel.",
            Tool::RectSelect | Tool::EllipseSelect => {
                "Drag to select. Edit menu: Select All, Deselect, Invert Selection. Most tools and filters respect the selection."
            }
            Tool::Brush => "Drag to paint with the foreground color (or press X to swap black / white).",
            Tool::Eraser => "Drag to erase pixels from the active layer.",
            Tool::Bucket => "Click to flood fill similar pixels. Raise Tolerance for softer edges; respects the selection.",
            Tool::Gradient => "Drag from the foreground color to the background color. Release to apply.",
            Tool::Line => "Drag to draw a line in the foreground color.",
            Tool::Rect => "Drag to draw a rectangle. Switch between Fill and Outline above.",
            Tool::Ellipse => "Drag to draw an ellipse. Switch between Fill and Outline above.",
            Tool::Text => "Set the words and size above, then click on the canvas to place them on a new layer.",
            Tool::Eyedropper => "Click to pick the foreground color. Right-click or Shift+click picks the background color.",
            Tool::Hand => "Drag to pan. Ctrl + scroll to zoom.",
            Tool::Zoom => "Click to zoom in, Alt+click to zoom out.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuId {
    File,
    Edit,
    Image,
    Layer,
    View,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    New,
    Open,
    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSlot {
    Fg,
    Bg,
}

pub enum Dialog {
    New {
        width: u32,
        height: u32,
        transparent: bool,
    },
    Resize {
        width: u32,
        height: u32,
        keep: bool,
        orig_w: u32,
        orig_h: u32,
        before: DocState,
    },
    Filter {
        kind: FilterKind,
        before: DocState,
        layer_id: u64,
    },
    Confirm {
        pending: Pending,
    },
}

pub struct Clipboard {
    pub pixels: RgbaImage,
    pub x: u32,
    pub y: u32,
}

pub enum Drag {
    Pan,
    Move {
        before: DocState,
        layer_id: u64,
        base: Arc<RgbaImage>,
        start: (f32, f32),
        accum: (i32, i32),
    },
    Select {
        shape: SelShape,
        start: (f32, f32),
        current: (f32, f32),
    },
    Brush {
        layer_id: u64,
        before: RgbaImage,
        dirty: Option<IRect>,
        last: (f32, f32),
        erase: bool,
    },
    Gradient {
        start: (f32, f32),
        current: (f32, f32),
    },
    Shape {
        tool: Tool,
        start: (f32, f32),
        current: (f32, f32),
    },
    Eyedrop,
}

// ---------------------------------------------------------------------------
// Application
// ---------------------------------------------------------------------------

pub struct Sable {
    pub doc: Document,
    pub history: History,

    // Tools and their options
    pub tool: Tool,
    pub fg: [u8; 3],
    pub bg: [u8; 3],
    pub brush_size: f32,
    pub brush_opacity: f32,
    pub hardness: f32,
    pub tolerance: f32,
    pub shape_fill: bool,
    pub shape_width: f32,
    pub text_value: String,
    pub text_size: f32,
    pub eyedrop_bg: bool,

    // View
    pub zoom: f32,
    pub fit_mode: bool,
    pub pan: Vec2,
    pub show_grid: bool,
    pub canvas_rect: Rect,

    // Transient UI state
    pub menu: Option<MenuId>,
    pub menu_anchor: Pos2,
    pub menu_opened_at: f64,
    pub dialog: Option<Dialog>,
    pub color_slot: Option<ColorSlot>,
    pub drag: Option<Drag>,
    pub middle_panning: bool,
    pub rename: Option<(u64, String)>,
    pub layer_edit: Option<DocState>,
    pub status: String,
    pub status_until: f64,
    pub now: f64,
    pub exit_allowed: bool,
    pub window_fitted: bool,
    pub last_title: String,
    pub clipboard: Option<Clipboard>,
    pub space_down: bool,

    // GPU caches
    pub texture: Option<TextureHandle>,
    pub cache_img: Option<ColorImage>,
    pub built_rev: u64,
    pub cache_rev: u64,
    pub built_nearest: bool,
    pub cache_has_alpha: bool,
    pub thumbs: HashMap<u64, TextureHandle>,
    pub thumbs_rev: u64,
    pub built_thumbs_rev: u64,

    // Canvas text rendering font
    pub font: Option<FontArc>,
}

impl Sable {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::install(&cc.egui_ctx);
        crate::platform::round_window(cc);
        let mut app = Self {
            doc: Document::blank(1280, 800, false),
            history: History::new(),
            tool: Tool::Brush,
            fg: [17, 17, 19],
            bg: [255, 255, 255],
            brush_size: 28.0,
            brush_opacity: 1.0,
            hardness: 0.8,
            tolerance: 0.12,
            shape_fill: false,
            shape_width: 4.0,
            text_value: "Hello, Sable".into(),
            text_size: 72.0,
            eyedrop_bg: false,
            zoom: 1.0,
            fit_mode: true,
            pan: Vec2::ZERO,
            show_grid: false,
            canvas_rect: Rect::NOTHING,
            menu: None,
            menu_anchor: Pos2::ZERO,
            menu_opened_at: -1.0,
            dialog: None,
            color_slot: None,
            drag: None,
            middle_panning: false,
            rename: None,
            layer_edit: None,
            status: "Welcome to Sable".into(),
            status_until: 6.0,
            now: 0.0,
            exit_allowed: false,
            window_fitted: false,
            last_title: String::new(),
            clipboard: None,
            space_down: false,
            texture: None,
            cache_img: None,
            built_rev: 0,
            cache_rev: 1,
            built_nearest: false,
            cache_has_alpha: false,
            thumbs: HashMap::new(),
            thumbs_rev: 1,
            built_thumbs_rev: 0,
            font: load_system_font(),
        };
        app.set_status("Welcome to Sable — lightweight, monochrome image editing.");
        app
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_until = self.now + 5.0;
    }

    // -----------------------------------------------------------------------
    // History helpers
    // -----------------------------------------------------------------------

    pub(crate) fn commit_snapshot(&mut self, before: DocState, label: &'static str, pixels: bool) {
        let after = self.doc.state.clone();
        self.history.push(Edit::Snapshot { before, after, label, pixels });
        if pixels {
            self.doc.dirty = true;
            self.cache_rev += 1;
            self.thumbs_rev += 1;
        }
    }

    fn commit_pixels(&mut self, layer_id: u64, rect: IRect, before: &RgbaImage, label: &'static str) {
        let Some(idx) = self.doc.state.layer_index(layer_id) else { return };
        let after_data = extract_region(&self.doc.state.layers[idx].pixels, rect);
        let before_data = extract_region(before, rect);
        if before_data == after_data {
            return;
        }
        self.history.push(Edit::Pixels { layer: layer_id, rect, before: before_data, after: after_data, label });
        self.doc.dirty = true;
        self.cache_rev += 1;
        self.thumbs_rev += 1;
    }

    pub fn undo(&mut self) {
        let Some(edit) = self.history.pop_undo() else {
            self.set_status("Nothing to undo");
            return;
        };
        let label = edit.label();
        self.doc.apply_edit(&edit, false);
        self.after_history_step(&edit);
        self.history.push_redo(edit);
        self.set_status(format!("Undo: {label}"));
    }

    pub fn redo(&mut self) {
        let Some(edit) = self.history.pop_redo() else {
            self.set_status("Nothing to redo");
            return;
        };
        let label = edit.label();
        self.doc.apply_edit(&edit, true);
        self.after_history_step(&edit);
        self.history.push_undo(edit);
        self.set_status(format!("Redo: {label}"));
    }

    fn after_history_step(&mut self, edit: &Edit) {
        self.drag = None;
        self.layer_edit = None;
        self.rename = None;
        if edit.affects_pixels() {
            self.doc.dirty = true;
            self.cache_rev += 1;
            self.thumbs_rev += 1;
        }
    }

    // -----------------------------------------------------------------------
    // Layers
    // -----------------------------------------------------------------------

    pub fn add_layer(&mut self) {
        let before = self.doc.state.clone();
        let id = self.doc.alloc_id();
        let name = format!("Layer {}", self.doc.state.layers.len() + 1);
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let idx = (self.doc.state.active + 1).min(self.doc.state.layers.len());
        self.doc.state.layers.insert(idx, Layer::new(id, name.clone(), RgbaImage::new(w, h)));
        self.doc.state.active = idx;
        self.commit_snapshot(before, "New Layer", true);
        self.set_status(format!("Added {name}"));
    }

    pub fn duplicate_layer(&mut self) {
        let before = self.doc.state.clone();
        let id = self.doc.alloc_id();
        let idx = self.doc.state.active.min(self.doc.state.layers.len() - 1);
        let mut copy = self.doc.state.layers[idx].clone();
        copy.id = id;
        copy.name = format!("{} copy", copy.name);
        self.doc.state.layers.insert(idx + 1, copy);
        self.doc.state.active = idx + 1;
        self.commit_snapshot(before, "Duplicate Layer", true);
        self.set_status("Layer duplicated");
    }

    pub fn delete_layer(&mut self) {
        if self.doc.state.layers.len() <= 1 {
            self.set_status("An image needs at least one layer");
            return;
        }
        let before = self.doc.state.clone();
        let idx = self.doc.state.active.min(self.doc.state.layers.len() - 1);
        self.doc.state.layers.remove(idx);
        self.doc.state.active = idx.min(self.doc.state.layers.len() - 1);
        self.commit_snapshot(before, "Delete Layer", true);
        self.set_status("Layer deleted");
    }

    pub fn merge_down(&mut self) {
        let idx = self.doc.state.active;
        if idx == 0 {
            self.set_status("No layer below to merge into");
            return;
        }
        let before = self.doc.state.clone();
        let upper = self.doc.state.layers[idx].clone();
        let lower = &self.doc.state.layers[idx - 1];
        let mut merged = (*lower.pixels).clone();
        if upper.visible {
            for y in 0..merged.height() {
                for x in 0..merged.width() {
                    let s = upper.pixels.get_pixel(x, y).0;
                    if s[3] == 0 {
                        continue;
                    }
                    let d = merged.get_pixel_mut(x, y);
                    d.0 = crate::doc::blended(d.0, s, upper.opacity, upper.blend);
                }
            }
        }
        let lower = &mut self.doc.state.layers[idx - 1];
        lower.pixels = Arc::new(merged);
        self.doc.state.layers.remove(idx);
        self.doc.state.active = idx - 1;
        self.commit_snapshot(before, "Merge Down", true);
        self.set_status("Layers merged");
    }

    pub fn move_layer(&mut self, delta: i32) {
        let idx = self.doc.state.active as i32;
        let target = idx + delta;
        if target < 0 || target >= self.doc.state.layers.len() as i32 {
            return;
        }
        let before = self.doc.state.clone();
        self.doc.state.layers.swap(idx as usize, target as usize);
        self.doc.state.active = target as usize;
        self.commit_snapshot(before, "Move Layer Order", true);
    }

    pub fn flatten_image(&mut self) {
        if self.doc.state.layers.len() == 1 {
            self.set_status("Already a single layer");
            return;
        }
        let before = self.doc.state.clone();
        let flat = self.doc.state.flatten();
        let id = self.doc.alloc_id();
        self.doc.state.layers = vec![Layer::new(id, "Background", flat)];
        self.doc.state.active = 0;
        self.commit_snapshot(before, "Flatten Image", true);
        self.set_status("Image flattened");
    }

    pub fn toggle_visibility(&mut self, idx: usize) {
        if idx >= self.doc.state.layers.len() {
            return;
        }
        let before = self.doc.state.clone();
        self.doc.state.layers[idx].visible = !self.doc.state.layers[idx].visible;
        let now_visible = self.doc.state.layers[idx].visible;
        self.commit_snapshot(before, "Toggle Visibility", true);
        self.set_status(if now_visible { "Layer shown" } else { "Layer hidden" });
    }

    pub fn set_blend(&mut self, blend: BlendMode) {
        let idx = self.doc.state.active;
        if self.doc.state.layers[idx].blend == blend {
            return;
        }
        let before = self.doc.state.clone();
        self.doc.state.layers[idx].blend = blend;
        self.commit_snapshot(before, "Blend Mode", true);
    }

    pub fn finish_layer_edit(&mut self) {
        if let Some(before) = self.layer_edit.take() {
            let idx = self.doc.state.active.min(self.doc.state.layers.len() - 1);
            if let (Some(b), Some(a)) = (before.layers.get(idx), self.doc.state.layers.get(idx)) {
                if (b.opacity - a.opacity).abs() > 1e-4 {
                    self.commit_snapshot(before, "Layer Opacity", true);
                }
            }
        }
    }

    pub fn apply_rename(&mut self, id: u64, name: String) {
        let name = name.trim().to_string();
        let Some(idx) = self.doc.state.layer_index(id) else { return };
        if name.is_empty() || self.doc.state.layers[idx].name == name {
            return;
        }
        let before = self.doc.state.clone();
        self.doc.state.layers[idx].name = name;
        self.commit_snapshot(before, "Rename Layer", true);
    }

    // -----------------------------------------------------------------------
    // Selection
    // -----------------------------------------------------------------------

    pub fn select_all(&mut self) {
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let new = Some(Selection::new(SelShape::Rect, 0.0, 0.0, w as f32, h as f32, false));
        self.set_selection(new, "Select All");
    }

    pub fn deselect(&mut self) {
        if self.doc.state.selection.is_none() {
            self.set_status("Nothing is selected");
            return;
        }
        self.set_selection(None, "Deselect");
    }

    pub fn invert_selection(&mut self) {
        let mut sel = self.doc.state.selection.unwrap_or(Selection::new(
            SelShape::Rect,
            0.0,
            0.0,
            self.doc.state.width as f32,
            self.doc.state.height as f32,
            false,
        ));
        sel.inverted = !sel.inverted;
        self.set_selection(Some(sel), "Invert Selection");
    }

    fn set_selection(&mut self, new: Option<Selection>, label: &'static str) {
        if self.doc.state.selection == new {
            return;
        }
        let before = self.doc.state.clone();
        self.doc.state.selection = new;
        self.commit_snapshot(before, label, false);
        self.set_status(label);
    }

    // -----------------------------------------------------------------------
    // Edit menu: copy / cut / paste / clear
    // -----------------------------------------------------------------------

    pub fn copy_selection(&mut self) {
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let rect = match self.doc.state.selection {
            Some(s) => s.pixel_bounds(w, h),
            None => IRect::new(0, 0, w, h),
        };
        if rect.is_empty() {
            self.set_status("Nothing to copy");
            return;
        }
        let layer = self.doc.active();
        let mut out = RgbaImage::new(rect.width(), rect.height());
        let sel = self.doc.state.selection;
        let mut any = false;
        for y in rect.y0..rect.y1 {
            for x in rect.x0..rect.x1 {
                if crate::doc::selected(sel.as_ref(), x, y) {
                    let p = *layer.pixels.get_pixel(x, y);
                    if p.0[3] > 0 {
                        any = true;
                    }
                    out.put_pixel(x - rect.x0, y - rect.y0, p);
                }
            }
        }
        if !any {
            self.set_status("The selected area is empty");
            return;
        }
        let cw = out.width();
        let ch = out.height();
        self.clipboard = Some(Clipboard { pixels: out, x: rect.x0, y: rect.y0 });
        self.set_status(format!("Copied {cw} × {ch} px from “{}”", self.doc.active().name));
    }

    pub fn cut_selection(&mut self) {
        self.copy_selection();
        if self.clipboard.is_none() {
            return;
        }
        self.clear_selected("Cut");
    }

    pub fn clear_selected(&mut self, label: &'static str) {
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let Some(sel) = self.doc.state.selection else {
            self.set_status("Make a selection first (M), then press Delete to clear it");
            return;
        };
        let rect = sel.pixel_bounds(w, h);
        if rect.is_empty() {
            return;
        }
        let before = self.doc.state.clone();
        let idx = self.doc.state.active;
        let px = Arc::make_mut(&mut self.doc.state.layers[idx].pixels);
        let mut any = false;
        for y in rect.y0..rect.y1 {
            for x in rect.x0..rect.x1 {
                if sel.contains(x as f32 + 0.5, y as f32 + 0.5) {
                    let p = px.get_pixel_mut(x, y);
                    if p.0[3] != 0 {
                        p.0 = [0, 0, 0, 0];
                        any = true;
                    }
                }
            }
        }
        if any {
            self.commit_snapshot(before, label, true);
            self.set_status(format!("{label}: cleared the selected pixels"));
        } else {
            self.set_status("The selected area was already empty");
        }
    }

    pub fn paste_clipboard(&mut self) {
        let Some(clip) = self.clipboard.take() else {
            self.set_status("Clipboard is empty — copy something first");
            return;
        };
        let before = self.doc.state.clone();
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let mut canvas = RgbaImage::new(w, h);
        for y in 0..clip.pixels.height() {
            for x in 0..clip.pixels.width() {
                let dx = clip.x + x;
                let dy = clip.y + y;
                if dx < w && dy < h {
                    let p = *clip.pixels.get_pixel(x, y);
                    if p.0[3] > 0 {
                        canvas.put_pixel(dx, dy, p);
                    }
                }
            }
        }
        let id = self.doc.alloc_id();
        let idx = (self.doc.state.active + 1).min(self.doc.state.layers.len());
        self.doc.state.layers.insert(idx, Layer::new(id, "Pasted", canvas));
        self.doc.state.active = idx;
        self.commit_snapshot(before, "Paste", true);
        self.set_status("Pasted as a new layer");
        self.clipboard = Some(clip);
    }

    // -----------------------------------------------------------------------
    // Image menu
    // -----------------------------------------------------------------------

    pub fn apply_instant_filter(&mut self, kind: FilterKind) {
        let before = self.doc.state.clone();
        let idx = self.doc.state.active;
        let sel = before.selection;
        let px = Arc::make_mut(&mut self.doc.state.layers[idx].pixels);
        crate::filters::apply_with_selection(&kind, px, sel.as_ref());
        let label = if matches!(kind, FilterKind::Invert) { "Invert" } else { "Desaturate" };
        self.commit_snapshot(before, label, true);
        self.set_status(format!("{label} applied to “{}”", self.doc.state.layers[idx].name));
    }

    pub fn open_filter_dialog(&mut self, kind: FilterKind) {
        self.finish_layer_edit();
        let before = self.doc.state.clone();
        let layer_id = self.doc.state.active_layer().id;
        self.dialog = Some(Dialog::Filter { kind, before: before.clone(), layer_id });
        self.preview_filter();
    }

    /// Recompute the live preview from the snapshot taken when the dialog opened.
    pub fn preview_filter(&mut self) {
        let Some(Dialog::Filter { kind, before, layer_id }) = &self.dialog else { return };
        let kind = *kind;
        let mut state = before.clone();
        let layer_id = *layer_id;
        let sel = state.selection;
        if let Some(idx) = state.layer_index(layer_id) {
            let px = Arc::make_mut(&mut state.layers[idx].pixels);
            crate::filters::apply_with_selection(&kind, px, sel.as_ref());
            self.doc.state = state;
            self.cache_rev += 1;
            self.thumbs_rev += 1;
        }
    }

    pub fn cancel_filter(&mut self) {
        if let Some(Dialog::Filter { before, .. }) = &self.dialog {
            self.doc.state = before.clone();
        }
        self.dialog = None;
        self.cache_rev += 1;
        self.thumbs_rev += 1;
    }

    pub fn apply_filter(&mut self) {
        let Some(Dialog::Filter { kind, before, .. }) = self.dialog.take() else { return };
        let title = kind.title();
        let before_state = before;
        // doc.state already holds the previewed result
        self.commit_snapshot(before_state, "Filter", true);
        self.set_status(format!("{title} applied"));
    }

    pub fn flip_canvas(&mut self, horizontal: bool) {
        let before = self.doc.state.clone();
        for layer in &mut self.doc.state.layers {
            let px = Arc::make_mut(&mut layer.pixels);
            *px = if horizontal { ops::flip_horizontal(px) } else { ops::flip_vertical(px) };
        }
        self.commit_snapshot(before, if horizontal { "Flip Canvas Horizontal" } else { "Flip Canvas Vertical" }, true);
        self.set_status("Canvas flipped");
    }

    pub fn flip_layer(&mut self, horizontal: bool) {
        let before = self.doc.state.clone();
        let idx = self.doc.state.active;
        let px = Arc::make_mut(&mut self.doc.state.layers[idx].pixels);
        *px = if horizontal { ops::flip_horizontal(px) } else { ops::flip_vertical(px) };
        self.commit_snapshot(before, if horizontal { "Flip Layer Horizontal" } else { "Flip Layer Vertical" }, true);
        self.set_status("Layer flipped");
    }

    pub fn rotate_canvas(&mut self, clockwise: bool) {
        let before = self.doc.state.clone();
        for layer in &mut self.doc.state.layers {
            let px = Arc::make_mut(&mut layer.pixels);
            *px = if clockwise { ops::rotate_cw(px) } else { ops::rotate_ccw(px) };
        }
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        self.doc.state.width = h;
        self.doc.state.height = w;
        self.doc.state.selection = None;
        self.commit_snapshot(before, if clockwise { "Rotate 90° Clockwise" } else { "Rotate 90° Counter-clockwise" }, true);
        self.fit_mode = true;
        self.set_status("Canvas rotated 90°");
    }

    pub fn crop_to_selection(&mut self) {
        let Some(sel) = self.doc.state.selection else {
            self.set_status("Make a rectangular or elliptical selection first, then choose Crop to Selection");
            return;
        };
        if sel.inverted {
            self.set_status("Crop needs a normal (not inverted) selection");
            return;
        }
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let rect = sel.pixel_bounds(w, h);
        if rect.is_empty() || (rect.width() == w && rect.height() == h) {
            self.set_status("The selection already covers the whole canvas");
            return;
        }
        let before = self.doc.state.clone();
        for layer in &mut self.doc.state.layers {
            let cropped = image::imageops::crop_imm(&*layer.pixels, rect.x0, rect.y0, rect.width(), rect.height()).to_image();
            layer.pixels = Arc::new(cropped);
        }
        self.doc.state.width = rect.width();
        self.doc.state.height = rect.height();
        self.doc.state.selection = None;
        self.commit_snapshot(before, "Crop", true);
        self.fit_mode = true;
        self.pan = Vec2::ZERO;
        self.set_status(format!("Cropped to {} × {}", rect.width(), rect.height()));
    }

    pub fn open_resize_dialog(&mut self) {
        self.finish_layer_edit();
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        self.dialog = Some(Dialog::Resize {
            width: w,
            height: h,
            keep: true,
            orig_w: w,
            orig_h: h,
            before: self.doc.state.clone(),
        });
    }

    pub fn apply_resize(&mut self) {
        let Some(Dialog::Resize { width, height, before, .. }) = self.dialog.take() else { return };
        let (nw, nh) = (width.clamp(1, MAX_DIM), height.clamp(1, MAX_DIM));
        if nw == before.width && nh == before.height {
            self.set_status("Image size unchanged");
            return;
        }
        let mut state = before.clone();
        for layer in &mut state.layers {
            let resized = image::imageops::resize(&*layer.pixels, nw, nh, image::imageops::FilterType::Lanczos3);
            layer.pixels = Arc::new(resized);
        }
        state.width = nw;
        state.height = nh;
        state.selection = None;
        self.doc.state = state;
        self.commit_snapshot(before, "Image Size", true);
        self.fit_mode = true;
        self.pan = Vec2::ZERO;
        self.set_status(format!("Image resized to {nw} × {nh}"));
    }

    // -----------------------------------------------------------------------
    // Documents and files
    // -----------------------------------------------------------------------

    pub fn replace_doc(&mut self, doc: Document) {
        self.doc = doc;
        self.history = History::new();
        self.drag = None;
        self.dialog = None;
        self.rename = None;
        self.layer_edit = None;
        self.color_slot = None;
        self.fit_mode = true;
        self.pan = Vec2::ZERO;
        self.zoom = 1.0;
        self.texture = None;
        self.cache_img = None;
        self.cache_rev = 1;
        self.built_rev = 0;
        self.thumbs.clear();
        self.thumbs_rev += 1;
        self.built_thumbs_rev = 0;
    }

    pub fn new_document(&mut self, w: u32, h: u32, transparent: bool) {
        self.replace_doc(Document::blank(w, h, transparent));
        self.set_status(format!("New {w} × {h} document"));
    }

    /// Run a pending action that needs the current document closed first.
    pub fn confirm_if_dirty(&mut self, pending: Pending) {
        if self.doc.dirty {
            self.dialog = Some(Dialog::Confirm { pending });
        } else {
            self.perform_pending(pending);
        }
    }

    pub fn perform_pending(&mut self, pending: Pending) {
        match pending {
            Pending::New => {
                self.dialog = Some(Dialog::New { width: 1280, height: 800, transparent: false });
            }
            Pending::Open => self.open_dialog(),
            Pending::Exit => {
                self.doc.dirty = false;
                self.exit_allowed = true;
            }
        }
    }

    pub fn open_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Open Image or Project")
            .add_filter("Images and Sable projects", &["sbl", "png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp", "ico"])
            .add_filter("Sable project", &["sbl"])
            .add_filter("Images", &["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"])
            .pick_file();
        if let Some(path) = picked {
            self.open_path(&path);
        }
    }

    pub fn open_path(&mut self, path: &PathBuf) {
        let ext = path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
        if ext == "sbl" {
            match project::load_project(path) {
                Ok(doc) => {
                    let name = doc.title.clone();
                    self.replace_doc(doc);
                    self.set_status(format!("Opened project {name}"));
                }
                Err(e) => self.set_status(format!("Could not open project — {e}")),
            }
            return;
        }
        match image::open(path) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                if w > MAX_DIM || h > MAX_DIM || w as u64 * h as u64 > MAX_PIXELS {
                    self.set_status(format!("Image is too large ({w} × {h}). Limit: {MAX_DIM} px per side and {MAX_PIXELS} pixels."));
                    return;
                }
                let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into());
                let doc = Document::from_image(rgba, name.clone());
                self.replace_doc(doc);
                self.set_status(format!("Opened {name} ({w} × {h}) as a flattened layer"));
            }
            Err(e) => self.set_status(format!("Could not open image — {e}")),
        }
    }

    /// Save the layered project. Returns true when the file was written.
    pub fn save_project(&mut self) -> bool {
        let Some(path) = self.doc.path.clone() else {
            return self.save_project_as();
        };
        match project::save_project(&self.doc, &path) {
            Ok(()) => {
                self.doc.dirty = false;
                let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                self.set_status(format!("Saved project {name}"));
                true
            }
            Err(e) => {
                self.set_status(format!("Save failed — {e}"));
                false
            }
        }
    }

    fn project_stem(&self) -> String {
        let title = &self.doc.title;
        title.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_else(|| title.clone())
    }

    pub fn save_project_as(&mut self) -> bool {
        let picked = rfd::FileDialog::new()
            .set_title("Save Sable Project")
            .add_filter("Sable project", &["sbl"])
            .set_file_name(format!("{}.sbl", self.project_stem()))
            .save_file();
        let Some(mut path) = picked else { return false };
        if path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref() != Some("sbl") {
            path.set_extension("sbl");
        }
        match project::save_project(&self.doc, &path) {
            Ok(()) => {
                self.doc.path = Some(path.clone());
                self.doc.title = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                self.doc.dirty = false;
                let name = self.doc.title.clone();
                self.set_status(format!("Saved project {name}"));
                true
            }
            Err(e) => {
                self.set_status(format!("Save failed — {e}"));
                false
            }
        }
    }

    pub fn export_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Export Flattened Image")
            .add_filter("PNG image", &["png"])
            .add_filter("JPEG image", &["jpg", "jpeg"])
            .add_filter("BMP image", &["bmp"])
            .add_filter("TIFF image", &["tif", "tiff"])
            .set_file_name(format!("{}.png", self.project_stem()))
            .save_file();
        let Some(mut path) = picked else { return };
        let ext = path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
        if !project::is_export_path(&path) {
            path.set_extension(if ext.is_empty() { "png" } else { "png" });
        }
        match project::export_image(&self.doc, &path) {
            Ok(()) => {
                let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let _ = self.doc.title.clone();
                self.set_status(format!("Exported {name}"));
            }
            Err(e) => self.set_status(format!("Export failed — {e}")),
        }
    }

    // -----------------------------------------------------------------------
    // View helpers
    // -----------------------------------------------------------------------

    pub fn fit_zoom(&self, view: Rect) -> f32 {
        let (w, h) = (self.doc.state.width as f32, self.doc.state.height as f32);
        let pad = 72.0;
        let zx = ((view.width() - pad) / w).max(0.01);
        let zy = ((view.height() - pad) / h).max(0.01);
        zx.min(zy).clamp(0.02, 8.0)
    }

    pub fn fit_view(&mut self) {
        self.fit_mode = true;
        self.pan = Vec2::ZERO;
    }

    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(0.02, 32.0);
        self.fit_mode = false;
    }

    pub fn zoom_step(&mut self, factor: f32) {
        let new = (self.zoom * factor).clamp(0.02, 32.0);
        self.set_zoom(new);
    }

    pub fn screen_to_doc_unclamped(&self, p: Pos2) -> (f32, f32) {
        let z = self.zoom.max(1e-6);
        ((p.x - self.img_rect().min.x) / z, (p.y - self.img_rect().min.y) / z)
    }

    pub fn img_rect(&self) -> Rect {
        let size = vec2(self.doc.state.width as f32, self.doc.state.height as f32) * self.zoom;
        Rect::from_center_size(self.canvas_rect.center() + self.pan, size)
    }

    pub fn doc_pixel_at(&self, p: Pos2) -> Option<(u32, u32)> {
        let (x, y) = self.screen_to_doc_unclamped(p);
        if x < 0.0 || y < 0.0 {
            return None;
        }
        let (x, y) = (x.floor() as u32, y.floor() as u32);
        if x < self.doc.state.width && y < self.doc.state.height {
            Some((x, y))
        } else {
            None
        }
    }

    fn zoom_about(&mut self, doc_pt: (f32, f32), screen_pt: Pos2, new_zoom: f32) {
        self.zoom = new_zoom.clamp(0.02, 32.0);
        self.fit_mode = false;
        let doc_center = vec2(self.doc.state.width as f32 * 0.5, self.doc.state.height as f32 * 0.5);
        self.pan = screen_pt - self.canvas_rect.center() - (vec2(doc_pt.0, doc_pt.1) - doc_center) * self.zoom;
    }

    // -----------------------------------------------------------------------
    // GPU caches
    // -----------------------------------------------------------------------

    pub fn desired_nearest(&self) -> bool {
        self.zoom >= 3.0
    }

    pub fn ensure_cache(&mut self, ctx: &Context) {
        let (w, h) = (self.doc.state.width as usize, self.doc.state.height as usize);
        let nearest = self.desired_nearest();
        let size_ok = self.cache_img.as_ref().map(|c| c.size == [w, h]).unwrap_or(false);
        let need = self.texture.is_none() || self.built_rev != self.cache_rev || self.built_nearest != nearest || !size_ok;
        if !need {
            return;
        }
        let flat = self.doc.state.flatten();
        self.cache_has_alpha = flat.as_raw().chunks_exact(4).any(|p| p[3] < 255);
        let img = ColorImage::from_rgba_unmultiplied([w, h], flat.as_raw());
        let opts = if nearest { TextureOptions::NEAREST } else { TextureOptions::LINEAR };
        match &mut self.texture {
            Some(t) => t.set(img.clone(), opts),
            None => self.texture = Some(ctx.load_texture("sable-canvas", img.clone(), opts)),
        }
        self.cache_img = Some(img);
        self.built_rev = self.cache_rev;
        self.built_nearest = nearest;
    }

    /// Re-composite a single rect and upload only that part of the texture.
    fn partial_update(&mut self, rect: IRect) {
        let (x0, x1) = (rect.x0, rect.x1);
        let (y0, y1) = (rect.y0, rect.y1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        if x1 > self.doc.state.width || y1 > self.doc.state.height {
            return;
        }
        let region = self.doc.state.composite_region(rect);
        let (rw, rh) = (rect.width() as usize, rect.height() as usize);
        let img = ColorImage::from_rgba_unmultiplied([rw, rh], region.as_raw());
        let opts = if self.built_nearest { TextureOptions::NEAREST } else { TextureOptions::LINEAR };
        if let (Some(tex), Some(cache)) = (&mut self.texture, &mut self.cache_img) {
            if cache.size != [self.doc.state.width as usize, self.doc.state.height as usize] {
                return;
            }
            let cw = cache.size[0];
            for row in 0..rh {
                let src = &img.pixels[row * rw..(row + 1) * rw];
                let di = (y0 as usize + row) * cw + x0 as usize;
                cache.pixels[di..di + rw].copy_from_slice(src);
            }
            tex.set_partial([x0 as usize, y0 as usize], img, opts);
        }
    }

    pub fn ensure_thumbs(&mut self, ctx: &Context) {
        let ids: Vec<u64> = self.doc.state.layers.iter().map(|l| l.id).collect();
        let same_ids = ids.len() == self.thumbs.len() && ids.iter().all(|id| self.thumbs.contains_key(id));
        if self.built_thumbs_rev == self.thumbs_rev && same_ids {
            return;
        }
        let (tw, th) = (52usize, 40usize);
        self.thumbs.clear();
        for layer in &self.doc.state.layers {
            let (w, h) = layer.pixels.dimensions();
            let mut img = ColorImage::new([tw, th], Color32::TRANSPARENT);
            if w > 0 && h > 0 {
                let scale = (tw as f32 / w as f32).min(th as f32 / h as f32);
                let rw = ((w as f32 * scale).round() as usize).clamp(1, tw);
                let rh = ((h as f32 * scale).round() as usize).clamp(1, th);
                let small = image::imageops::resize(&*layer.pixels, rw as u32, rh as u32, image::imageops::FilterType::Triangle);
                let ox = (tw - rw) / 2;
                let oy = (th - rh) / 2;
                for y in 0..rh {
                    for x in 0..rw {
                        let p = small.get_pixel(x as u32, y as u32).0;
                        img.pixels[(oy + y) * tw + ox + x] =
                            Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]);
                    }
                }
            }
            let tex = ctx.load_texture(format!("sable-thumb-{}-{}", layer.id, self.thumbs_rev), img, TextureOptions::LINEAR);
            self.thumbs.insert(layer.id, tex);
        }
        self.built_thumbs_rev = self.thumbs_rev;
    }

    // -----------------------------------------------------------------------
    // Canvas interaction
    // -----------------------------------------------------------------------

    pub fn canvas_interaction(&mut self, ui: &egui::Ui, hovered: bool, pointer: Option<Pos2>) {
        if self.dialog.is_some() {
            return;
        }
        let (primary_pressed, primary_down, primary_released, delta, space_down, middle_down, middle_released, alt_down, shift_down, scroll, zoom_mod) =
            ui.input(|i| {
                (
                    i.pointer.button_pressed(egui::PointerButton::Primary),
                    i.pointer.primary_down(),
                    i.pointer.primary_released(),
                    i.pointer.delta(),
                    i.key_down(egui::Key::Space),
                    i.pointer.middle_down(),
                    i.pointer.button_released(egui::PointerButton::Middle),
                    i.modifiers.alt,
                    i.modifiers.shift,
                    i.smooth_scroll_delta,
                    i.modifiers.command || i.modifiers.ctrl,
                )
            });
        self.space_down = space_down;

        if self.fit_mode {
            self.zoom = self.fit_zoom(self.canvas_rect);
            self.pan = Vec2::ZERO;
        }

        // Wheel: zoom around the pointer with Ctrl/Cmd, otherwise pan.
        if hovered && self.drag.is_none() {
            if let Some(p) = pointer {
                if zoom_mod && scroll.y.abs() > 0.01 {
                    let doc_pt = self.screen_to_doc_unclamped(p);
                    let new_zoom = self.zoom * (scroll.y * 0.0018).exp();
                    self.zoom_about(doc_pt, p, new_zoom);
                } else if scroll != Vec2::ZERO {
                    self.fit_mode = false;
                    self.pan += scroll;
                }
            }
        }

        // Middle-button drag pans.
        if self.drag.is_none() {
            if middle_down && (hovered || self.middle_panning) {
                self.middle_panning = true;
                self.fit_mode = false;
                self.pan += delta;
            }
            if middle_released || !middle_down {
                self.middle_panning = false;
            }
        }

        if primary_pressed && hovered && self.drag.is_none() {
            if space_down || self.tool == Tool::Hand {
                self.drag = Some(Drag::Pan);
            } else if let Some(p) = pointer {
                self.begin_primary(p, alt_down, shift_down);
            }
        }

        if primary_down {
            if let Some(p) = pointer {
                if self.drag.is_some() {
                    let mut dirty_update: Option<IRect> = None;
                    self.update_drag(p, delta, &mut dirty_update, shift_down);
                    if let Some(r) = dirty_update {
                        self.partial_update(r);
                    }
                }
            }
        }

        if primary_released {
            if let Some(drag) = self.drag.take() {
                self.finish_drag(drag);
            }
        }
    }

    fn begin_primary(&mut self, pointer: Pos2, alt_down: bool, _shift_down: bool) {
        let raw = self.screen_to_doc_unclamped(pointer);
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let inside = raw.0 >= 0.0 && raw.1 >= 0.0 && raw.0 < w as f32 && raw.1 < h as f32;
        let clamped = (raw.0.clamp(0.0, w as f32), raw.1.clamp(0.0, h as f32));
        let idx = self.doc.state.active.min(self.doc.state.layers.len() - 1);
        let layer_id = self.doc.state.layers[idx].id;

        match self.tool {
            Tool::Move => {
                let before = self.doc.state.clone();
                let base = self.doc.state.layers[idx].pixels.clone();
                self.drag = Some(Drag::Move { before, layer_id, base, start: raw, accum: (0, 0) });
            }
            Tool::RectSelect | Tool::EllipseSelect => {
                let shape = if self.tool == Tool::RectSelect { SelShape::Rect } else { SelShape::Ellipse };
                self.drag = Some(Drag::Select { shape, start: clamped, current: clamped });
            }
            Tool::Brush | Tool::Eraser => {
                let erase = self.tool == Tool::Eraser;
                let before = (*self.doc.state.layers[idx].pixels).clone();
                let sel = self.doc.state.selection;
                let radius = self.brush_size * 0.5;
                let color = self.fg;
                let hardness = self.hardness;
                let opacity = self.brush_opacity;
                let layer = &mut self.doc.state.layers[idx];
                let px = Arc::make_mut(&mut layer.pixels);
                let dirty = ops::paint_stamp(px, raw.0, raw.1, radius, hardness, color, opacity, erase, sel.as_ref());
                if let Some(r) = dirty {
                    self.partial_update(r);
                }
                self.drag = Some(Drag::Brush { layer_id, before, dirty, last: raw, erase });
            }
            Tool::Bucket => {
                if !inside {
                    return;
                }
                let before = self.doc.state.clone();
                let sel = self.doc.state.selection;
                let color = self.fg;
                let tol = self.tolerance;
                let layer = &mut self.doc.state.layers[idx];
                let px = Arc::make_mut(&mut layer.pixels);
                let start = (raw.0.floor() as u32, raw.1.floor() as u32);
                match ops::flood_fill(px, sel.as_ref(), start, [color[0], color[1], color[2], 255], tol) {
                    Some(_) => {
                        self.commit_snapshot(before, "Paint Bucket", true);
                        self.set_status("Filled with the foreground color");
                    }
                    None => self.set_status("Nothing to fill here — try clicking another area or raising Tolerance"),
                }
            }
            Tool::Gradient => {
                self.drag = Some(Drag::Gradient { start: clamped, current: clamped });
            }
            Tool::Line | Tool::Rect | Tool::Ellipse => {
                self.drag = Some(Drag::Shape { tool: self.tool, start: clamped, current: clamped });
            }
            Tool::Text => {
                if inside {
                    self.add_text_layer(raw);
                } else {
                    self.set_status("Click inside the canvas to place the text");
                }
            }
            Tool::Eyedropper => {
                let slot = if alt_down || self.eyedrop_bg { ColorSlot::Bg } else { ColorSlot::Fg };
                self.sample_at(pointer, slot);
                self.drag = Some(Drag::Eyedrop);
            }
            Tool::Zoom => {
                let factor = if alt_down { 1.0 / 1.4 } else { 1.4 };
                self.zoom_about(raw, pointer, self.zoom * factor);
            }
            Tool::Hand => {
                self.drag = Some(Drag::Pan);
            }
        }
        let _ = layer_id;
    }

    fn sample_at(&mut self, pointer: Pos2, slot: ColorSlot) {
        let Some((x, y)) = self.doc_pixel_at(pointer) else { return };
        let idx = self.doc.state.active;
        let p = *self.doc.state.layers[idx].pixels.get_pixel(x, y);
        if p.0[3] == 0 {
            self.set_status("That pixel is transparent — nothing to pick");
            return;
        }
        let color = [p.0[0], p.0[1], p.0[2]];
        match slot {
            ColorSlot::Fg => self.fg = color,
            ColorSlot::Bg => self.bg = color,
        }
        let c = Color32::from_rgb(color[0], color[1], color[2]);
        let data = ui_color_hex(c);
        self.set_status(format!("Picked {data} as the {} color", if slot == ColorSlot::Fg { "foreground" } else { "background" }));
    }

    fn add_text_layer(&mut self, at: (f32, f32)) {
        let Some(font) = self.font.clone() else {
            self.set_status("No system font was found, so the Text tool is unavailable on this machine");
            return;
        };
        let text = self.text_value.clone();
        if text.trim().is_empty() {
            self.set_status("Type some words in the Text field above first");
            return;
        }
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let Some(rendered) = ops::render_text(&font, &text, self.text_size, self.fg, w, h, at) else {
            self.set_status("Text did not produce any visible pixels there");
            return;
        };
        let before = self.doc.state.clone();
        let id = self.doc.alloc_id();
        let flat: String = text.replace('\n', " ");
        let mut short: String = flat.chars().take(16).collect();
        if flat.chars().count() > 16 {
            short.push('…');
        }
        let idx = (self.doc.state.active + 1).min(self.doc.state.layers.len());
        self.doc.state.layers.insert(idx, Layer::new(id, format!("Text: {short}"), rendered));
        self.doc.state.active = idx;
        self.commit_snapshot(before, "Add Text", true);
        self.set_status(format!("Added text layer “{short}”"));
    }

    fn update_drag(&mut self, pointer: Pos2, delta: Vec2, dirty_update: &mut Option<IRect>, shift_down: bool) {
        let cur_raw = self.screen_to_doc_unclamped(pointer);
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let cur_clamped = (cur_raw.0.clamp(0.0, w as f32), cur_raw.1.clamp(0.0, h as f32));
        let sel = self.doc.state.selection;
        let sampled = self.doc_pixel_at(pointer).map(|(x, y)| {
            let idx = self.doc.state.active;
            let p = self.doc.state.layers[idx].pixels.get_pixel(x, y).0;
            (p, x, y)
        });
        let Some(drag) = self.drag.as_mut() else { return };
        match drag {
            Drag::Pan => {
                self.pan += delta;
                self.fit_mode = false;
            }
            Drag::Move { layer_id, base, start, accum, .. } => {
                let tx = (cur_raw.0 - start.0).round() as i32;
                let ty = (cur_raw.1 - start.1).round() as i32;
                if (tx, ty) != *accum {
                    *accum = (tx, ty);
                    let shifted = ops::shift_pixels(base, tx, ty);
                    if let Some(i) = self.doc.state.layer_index(*layer_id) {
                        self.doc.state.layers[i].pixels = Arc::new(shifted);
                        self.doc.dirty = true;
                        self.thumbs_rev += 1;
                        self.cache_rev += 1;
                    }
                }
            }
            Drag::Select { current, .. } => {
                *current = cur_clamped;
            }
            Drag::Brush { layer_id, dirty, last, erase, .. } => {
                if (cur_raw.0 - last.0).abs() < 0.02 && (cur_raw.1 - last.1).abs() < 0.02 {
                    return;
                }
                let from = *last;
                *last = cur_raw;
                let Some(i) = self.doc.state.layer_index(*layer_id) else { return };
                let color = self.fg;
                let radius = self.brush_size * 0.5;
                let hardness = self.hardness;
                let opacity = self.brush_opacity;
                let layer = &mut self.doc.state.layers[i];
                let px = Arc::make_mut(&mut layer.pixels);
                if let Some(r) = ops::paint_line(px, from, cur_raw, radius, hardness, color, opacity, *erase, sel.as_ref()) {
                    *dirty = Some(IRect::union(*dirty, r));
                    *dirty_update = Some(r);
                }
            }
            Drag::Gradient { current, .. } => {
                *current = cur_clamped;
            }
            Drag::Shape { current, .. } => {
                *current = cur_clamped;
            }
            Drag::Eyedrop => {
                if let Some((p, _, _)) = sampled {
                    if p[3] > 0 {
                        let color = [p[0], p[1], p[2]];
                        if shift_down || self.eyedrop_bg {
                            self.bg = color;
                        } else {
                            self.fg = color;
                        }
                    }
                }
            }
        }
    }

    fn finish_drag(&mut self, drag: Drag) {
        match drag {
            Drag::Pan | Drag::Eyedrop => {}
            Drag::Move { before, accum, .. } => {
                if accum != (0, 0) {
                    self.commit_snapshot(before, "Move Layer", true);
                    self.set_status(format!("Layer moved by {}, {} px", accum.0, accum.1));
                }
            }
            Drag::Select { shape, start, current } => {
                let (w, h) = (self.doc.state.width, self.doc.state.height);
                let new = Selection::from_drag(shape, start, current, w, h);
                let sel = if new.is_tiny() { None } else { Some(new) };
                let before = self.doc.state.clone();
                if before.selection != sel {
                    self.doc.state.selection = sel;
                    self.commit_snapshot(before, "Selection", false);
                    match sel {
                        Some(s) => self.set_status(format!(
                            "Selected {} × {} px — filters, brush, bucket and Move respect the selection",
                            (s.x1 - s.x0).round(),
                            (s.y1 - s.y0).round()
                        )),
                        None => self.set_status("Deselected"),
                    }
                }
            }
            Drag::Brush { layer_id, before, dirty, erase, .. } => {
                if let Some(rect) = dirty {
                    self.commit_pixels(layer_id, rect, &before, if erase { "Eraser" } else { "Brush" });
                }
            }
            Drag::Gradient { start, current } => {
                if (current.0 - start.0).abs() < 1.0 && (current.1 - start.1).abs() < 1.0 {
                    return;
                }
                if self.fg == self.bg {
                    self.set_status("Foreground and background are the same — gradient skipped");
                    return;
                }
                let idx = self.doc.state.active;
                let before = self.doc.state.clone();
                let fg = self.fg;
                let bg = self.bg;
                let opacity = self.brush_opacity;
                let sel = before.selection;
                let layer = &mut self.doc.state.layers[idx];
                let px = Arc::make_mut(&mut layer.pixels);
                if ops::gradient(px, sel.as_ref(), start, current, fg, bg, opacity).is_some() {
                    self.commit_snapshot(before, "Gradient", true);
                    self.set_status("Gradient applied");
                }
            }
            Drag::Shape { tool, start, current } => {
                if (current.0 - start.0).abs() < 1.0 && (current.1 - start.1).abs() < 1.0 {
                    return;
                }
                let idx = self.doc.state.active;
                let before = self.doc.state.clone();
                let color = self.fg;
                let opacity = self.brush_opacity;
                let sel = before.selection;
                let fill = self.shape_fill;
                let width = self.shape_width.max(1.0);
                let layer = &mut self.doc.state.layers[idx];
                let px = Arc::make_mut(&mut layer.pixels);
                let (res, label) = match tool {
                    Tool::Line => (ops::draw_line(px, sel.as_ref(), start, current, width, color, opacity), "Line"),
                    Tool::Rect => (ops::draw_rect(px, sel.as_ref(), start, current, width, fill, color, opacity), "Rectangle"),
                    _ => (ops::draw_ellipse(px, sel.as_ref(), start, current, width, fill, color, opacity), "Ellipse"),
                };
                if res.is_some() {
                    self.commit_snapshot(before, label, true);
                    self.set_status(format!("{label} drawn"));
                }
            }
        }
    }

}

fn load_system_font() -> Option<FontArc> {
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\calibri.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "/Library/Fonts/Arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(font) = FontArc::try_from_vec(bytes) {
                return Some(font);
            }
        }
    }
    None
}

pub fn ui_color_hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

#[allow(dead_code)]
fn _keep(_: Rgba<u8>) {}
