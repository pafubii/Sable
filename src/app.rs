//! Application state and all non-visual editor logic (tools, history, files).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use ab_glyph::FontArc;
use eframe::egui::{self, Color32, ColorImage, Context, Pos2, Rect, TextureHandle, TextureOptions, Vec2, vec2};
use image::{Rgba, RgbaImage};

use crate::doc::{
    extract_region, Edit, Frame, History, IRect, SelShape, Selection, BlendMode, DocState, Document, Layer, Snapshot,
    MAX_DIM, MAX_FPS, MAX_PIXELS,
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
    Lasso,
    MagicWand,
    Brush,
    CloneStamp,
    Eraser,
    DodgeBurn,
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
    /// Every tool in toolbar order (used by the metadata test and docs).
    #[allow(dead_code)]
    pub const ALL: [Tool; 18] = [
        Tool::Move,
        Tool::RectSelect,
        Tool::EllipseSelect,
        Tool::Lasso,
        Tool::MagicWand,
        Tool::Brush,
        Tool::CloneStamp,
        Tool::Eraser,
        Tool::DodgeBurn,
        Tool::Bucket,
        Tool::Gradient,
        Tool::Line,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Text,
        Tool::Eyedropper,
        Tool::Hand,
        Tool::Zoom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Move => "Move",
            Tool::RectSelect => "Rectangular Marquee",
            Tool::EllipseSelect => "Elliptical Marquee",
            Tool::Lasso => "Lasso",
            Tool::MagicWand => "Magic Wand",
            Tool::Brush => "Brush",
            Tool::CloneStamp => "Clone Stamp",
            Tool::Eraser => "Eraser",
            Tool::DodgeBurn => "Dodge / Burn",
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
            Tool::Lasso => "L",
            Tool::MagicWand => "W",
            Tool::Brush => "B",
            Tool::CloneStamp => "S",
            Tool::Eraser => "E",
            Tool::DodgeBurn => "O",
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
            Tool::Lasso => Icon::Lasso,
            Tool::MagicWand => Icon::Wand,
            Tool::Brush => Icon::Brush,
            Tool::CloneStamp => Icon::CloneStamp,
            Tool::Eraser => Icon::Eraser,
            Tool::DodgeBurn => Icon::DodgeBurn,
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
                "Drag to select. Shift adds to the selection, Alt subtracts, a plain click deselects. Most tools and filters respect the selection."
            }
            Tool::Lasso => "Drag to draw a freehand selection. Shift adds to the selection, Alt subtracts from it.",
            Tool::MagicWand => "Click to select similar pixels. Shift adds, Alt subtracts; raise Tolerance for a looser match.",
            Tool::Brush => "Drag to paint with the foreground color (or press X to swap black / white).",
            Tool::CloneStamp => "Alt+click to set the clone source, then paint over the area you want to replace.",
            Tool::Eraser => "Drag to erase pixels from the active layer.",
            Tool::DodgeBurn => "Drag to lighten (Dodge) or darken (Burn). Switch between them above.",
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
    Filter,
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
        before: Snapshot,
    },
    Filter {
        kind: FilterKind,
        before: Snapshot,
        layer_id: u64,
    },
    /// Free Transform: live preview of scale / rotation / offset on one layer.
    Transform {
        scale_x: f32,
        scale_y: f32,
        angle: f32,
        offset_x: f32,
        offset_y: f32,
        before: Snapshot,
        layer_id: u64,
    },
    /// Canvas Size: grows or shrinks the canvas without scaling the layers.
    Canvas {
        width: u32,
        height: u32,
        anchor: usize,
        before: Snapshot,
    },
    /// Stroke (outline) the active selection.
    Stroke {
        width: f32,
        opacity: f32,
        use_bg: bool,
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
        before: Snapshot,
        layer_id: u64,
        base: Arc<RgbaImage>,
        start: (f32, f32),
        accum: (i32, i32),
    },
    Select {
        shape: SelShape,
        start: (f32, f32),
        current: (f32, f32),
        /// 0 = replace, 1 = add to the existing selection, 2 = subtract.
        mode: i8,
    },
    Lasso {
        points: Vec<(f32, f32)>,
        /// 0 = replace, 1 = add to the existing selection, 2 = subtract.
        mode: i8,
    },
    Brush {
        layer_id: u64,
        before: RgbaImage,
        dirty: Option<IRect>,
        last: (f32, f32),
        erase: bool,
    },
    Clone {
        layer_id: u64,
        before: RgbaImage,
        dirty: Option<IRect>,
        last: (f32, f32),
        offset: (f32, f32),
    },
    DodgeBurn {
        layer_id: u64,
        before: RgbaImage,
        dirty: Option<IRect>,
        last: (f32, f32),
        burn: bool,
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
    /// Clone source position in document coordinates (set with Alt+click).
    pub clone_src: Option<(f32, f32)>,
    /// Magic wand: follow connected pixels only (off = select similar everywhere).
    pub wand_contiguous: bool,
    /// Dodge / Burn: true = burn (darken), false = dodge (lighten).
    pub dodge_burn_mode: bool,

    // View
    pub zoom: f32,
    pub fit_mode: bool,
    pub pan: Vec2,
    pub show_grid: bool,
    pub canvas_rect: Rect,
    /// Appearance the UI was last styled with (to detect a switch).
    pub styled_theme: crate::theme::Theme,

    // Transient UI state
    pub menu: Option<MenuId>,
    pub menu_anchor: Pos2,
    pub menu_opened_at: f64,
    pub dialog: Option<Dialog>,
    pub color_slot: Option<ColorSlot>,
    pub drag: Option<Drag>,
    pub middle_panning: bool,
    pub rename: Option<(u64, String)>,
    pub layer_edit: Option<Snapshot>,

    // Animation
    /// Timeline visibility (View menu).
    pub show_timeline: bool,
    /// Playing back the frame strip.
    pub playing: bool,
    /// Playback clock: context time and frame index when play started.
    pub play_started: f64,
    pub play_from: usize,
    /// Onion skin: faint previous / next frame over the canvas.
    pub onion: bool,
    /// Cache key the onion textures were built for.
    pub onion_built: u64,
    pub onion_tex: [Option<TextureHandle>; 2],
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
    /// Timeline thumbnails: one per frame, in frame order, with the content
    /// signature each texture was built from.
    pub frame_thumbs: Vec<(u64, TextureHandle)>,
    pub frame_thumb_sigs: Vec<u64>,
    /// `thumbs_rev` value the active frame's thumbnail was last built at.
    pub frame_thumbs_rev: u64,
    /// Frame the timeline strip last scrolled to. When the active frame differs
    /// (add, duplicate, delete, undo, step, playback) the strip scrolls to it;
    /// otherwise the user's own scroll position is left alone.
    pub timeline_follow: Option<usize>,

    // Canvas text rendering font
    pub font: Option<FontArc>,
}

impl Sable {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::set(crate::theme::load_saved());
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
            clone_src: None,
            wand_contiguous: true,
            dodge_burn_mode: false,
            zoom: 1.0,
            fit_mode: true,
            pan: Vec2::ZERO,
            show_grid: false,
            styled_theme: crate::theme::current(),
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
            show_timeline: false,
            playing: false,
            play_started: 0.0,
            play_from: 0,
            onion: false,
            onion_built: 0,
            onion_tex: [None, None],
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
            frame_thumbs: Vec::new(),
            frame_thumb_sigs: Vec::new(),
            frame_thumbs_rev: 0,
            timeline_follow: None,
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

    pub(crate) fn commit_snapshot(&mut self, before: Snapshot, label: &'static str, pixels: bool) {
        let after = self.doc.snapshot();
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
        self.history.push(Edit::Pixels { frame: self.doc.frame_id(), layer: layer_id, rect, before: before_data, after: after_data, label });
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
        let frame_before = self.doc.active_frame;
        self.doc.apply_edit(&edit, false);
        let switched = self.doc.active_frame != frame_before;
        self.after_history_step(&edit, switched);
        self.history.push_redo(edit);
        self.set_status(format!("Undo: {label}"));
    }

    pub fn redo(&mut self) {
        let Some(edit) = self.history.pop_redo() else {
            self.set_status("Nothing to redo");
            return;
        };
        let label = edit.label();
        let frame_before = self.doc.active_frame;
        self.doc.apply_edit(&edit, true);
        let switched = self.doc.active_frame != frame_before;
        self.after_history_step(&edit, switched);
        self.history.push_undo(edit);
        self.set_status(format!("Redo: {label}"));
    }

    fn after_history_step(&mut self, edit: &Edit, frame_switched: bool) {
        self.playing = false;
        self.drag = None;
        self.layer_edit = None;
        self.rename = None;
        if edit.affects_pixels() {
            self.doc.dirty = true;
        }
        if edit.affects_pixels() || frame_switched {
            self.cache_rev += 1;
            self.thumbs_rev += 1;
        }
    }

    // -----------------------------------------------------------------------
    // Layers
    // -----------------------------------------------------------------------

    pub fn add_layer(&mut self) {
        let before = self.doc.snapshot();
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
        let before = self.doc.snapshot();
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
        let before = self.doc.snapshot();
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
        let before = self.doc.snapshot();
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
        let before = self.doc.snapshot();
        self.doc.state.layers.swap(idx as usize, target as usize);
        self.doc.state.active = target as usize;
        self.commit_snapshot(before, "Move Layer Order", true);
    }

    pub fn flatten_image(&mut self) {
        if self.doc.state.layers.len() == 1 {
            self.set_status("Already a single layer");
            return;
        }
        let before = self.doc.snapshot();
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
        let before = self.doc.snapshot();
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
        let before = self.doc.snapshot();
        self.doc.state.layers[idx].blend = blend;
        self.commit_snapshot(before, "Blend Mode", true);
    }

    pub fn finish_layer_edit(&mut self) {
        if let Some(before) = self.layer_edit.take() {
            let idx = self.doc.state.active.min(self.doc.state.layers.len() - 1);
            if let (Some(b), Some(a)) = (before.state.layers.get(idx), self.doc.state.layers.get(idx)) {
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
        let before = self.doc.snapshot();
        self.doc.state.layers[idx].name = name;
        self.commit_snapshot(before, "Rename Layer", true);
    }

    // -----------------------------------------------------------------------
    // Selection
    // -----------------------------------------------------------------------

    pub fn select_all(&mut self) {
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let new = Some(Selection::whole(w, h));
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
        let Some(sel) = self.doc.state.selection.clone() else {
            self.set_status("Make a selection first, then invert it");
            return;
        };
        match sel.invert() {
            Some(inv) => self.set_selection(Some(inv), "Invert Selection"),
            None => {
                // Everything was selected, so the inverted selection is empty.
                self.set_selection(None, "Invert Selection");
                self.set_status("Selection inverted — nothing is selected now");
            }
        }
    }

    /// Move through history so that `target` undo steps remain (0 = initial state).
    pub fn jump_history(&mut self, target: usize) {
        self.finish_layer_edit();
        while self.history.undo_len() > target {
            let before = self.history.undo_len();
            self.undo();
            if self.history.undo_len() == before {
                break;
            }
        }
        while self.history.undo_len() < target && self.history.can_redo() {
            self.redo();
        }
        let label = if target == 0 { "initial state".to_string() } else { format!("step {target}") };
        self.set_status(format!("History: jumped to {label}"));
    }

    fn set_selection(&mut self, new: Option<Selection>, label: &'static str) {
        if self.doc.state.selection == new {
            return;
        }
        let before = self.doc.snapshot();
        self.doc.state.selection = new;
        self.commit_snapshot(before, label, false);
        self.set_status(label);
    }

    // -----------------------------------------------------------------------
    // Edit menu: copy / cut / paste / clear
    // -----------------------------------------------------------------------

    pub fn copy_selection(&mut self) {
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let sel = self.doc.state.selection.clone();
        let rect = match &sel {
            Some(s) => s.pixel_bounds(w, h),
            None => IRect::new(0, 0, w, h),
        };
        if rect.is_empty() {
            self.set_status("Nothing to copy");
            return;
        }
        let layer = self.doc.active();
        let mut out = RgbaImage::new(rect.width(), rect.height());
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
        let Some(sel) = self.doc.state.selection.clone() else {
            self.set_status("Make a selection first (M), then press Delete to clear it");
            return;
        };
        let rect = sel.pixel_bounds(w, h);
        if rect.is_empty() {
            return;
        }
        let before = self.doc.snapshot();
        let idx = self.doc.state.active;
        let px = Arc::make_mut(&mut self.doc.state.layers[idx].pixels);
        let mut any = false;
        for y in rect.y0..rect.y1 {
            for x in rect.x0..rect.x1 {
                if sel.inside(x, y) {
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
        let before = self.doc.snapshot();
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
        let before = self.doc.snapshot();
        let idx = self.doc.state.active;
        let sel = before.state.selection.clone();
        let px = Arc::make_mut(&mut self.doc.state.layers[idx].pixels);
        crate::filters::apply_with_selection(&kind, px, sel.as_ref());
        let label = kind.title();
        self.commit_snapshot(before, label, true);
        self.set_status(format!("{label} applied to “{}”", self.doc.state.layers[idx].name));
    }

    pub fn open_filter_dialog(&mut self, kind: FilterKind) {
        self.finish_layer_edit();
        let before = self.doc.snapshot();
        let layer_id = self.doc.state.active_layer().id;
        self.dialog = Some(Dialog::Filter { kind, before, layer_id });
        self.preview_filter();
    }

    /// Recompute the live preview from the snapshot taken when the dialog opened.
    pub fn preview_filter(&mut self) {
        let Some(Dialog::Filter { kind, before, layer_id }) = &self.dialog else { return };
        let kind = kind.clone();
        let mut state = before.state.clone();
        let layer_id = *layer_id;
        let sel = state.selection.clone();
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
            self.doc.state = before.state.clone();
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

    // -----------------------------------------------------------------------
    // Free Transform, Canvas Size, Stroke, Fill
    // -----------------------------------------------------------------------

    pub fn open_transform_dialog(&mut self) {
        self.finish_layer_edit();
        let before = self.doc.snapshot();
        let layer_id = self.doc.state.active_layer().id;
        self.dialog = Some(Dialog::Transform {
            scale_x: 100.0,
            scale_y: 100.0,
            angle: 0.0,
            offset_x: 0.0,
            offset_y: 0.0,
            before,
            layer_id,
        });
    }

    /// Recompute the Free Transform live preview from the snapshot taken when the dialog opened.
    pub fn preview_transform(&mut self) {
        let Some(Dialog::Transform { scale_x, scale_y, angle, offset_x, offset_y, before, layer_id }) = &self.dialog else {
            return;
        };
        let params = ops::TransformParams {
            scale_x: *scale_x,
            scale_y: *scale_y,
            angle_deg: *angle,
            offset_x: *offset_x,
            offset_y: *offset_y,
        };
        let mut state = before.state.clone();
        let layer_id = *layer_id;
        if let Some(idx) = state.layer_index(layer_id) {
            let src = state.layers[idx].pixels.clone();
            let moved = if params.is_identity() { (*src).clone() } else { ops::transform_layer(&src, &params) };
            state.layers[idx].pixels = Arc::new(moved);
            self.doc.state = state;
            self.cache_rev += 1;
            self.thumbs_rev += 1;
        }
    }

    pub fn cancel_transform(&mut self) {
        if let Some(Dialog::Transform { before, .. }) = &self.dialog {
            self.doc.state = before.state.clone();
        }
        self.dialog = None;
        self.cache_rev += 1;
        self.thumbs_rev += 1;
    }

    pub fn apply_transform(&mut self) {
        let Some(Dialog::Transform { scale_x, scale_y, angle, offset_x, offset_y, before, .. }) = self.dialog.take() else {
            return;
        };
        let params = ops::TransformParams { scale_x, scale_y, angle_deg: angle, offset_x, offset_y };
        if params.is_identity() {
            self.doc.state = before.state.clone();
            self.cache_rev += 1;
            self.thumbs_rev += 1;
            self.set_status("Transform unchanged");
            return;
        }
        self.commit_snapshot(before, "Free Transform", true);
        self.set_status("Free Transform applied");
    }

    pub fn open_canvas_dialog(&mut self) {
        self.finish_layer_edit();
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        self.dialog = Some(Dialog::Canvas { width: w, height: h, anchor: 4, before: self.doc.snapshot() });
    }

    /// Canvas Size applies to every frame, so the whole animation keeps one size.
    pub fn apply_canvas_size(&mut self) {
        let Some(Dialog::Canvas { width, height, anchor, before }) = self.dialog.take() else { return };
        let (nw, nh) = (width.clamp(1, MAX_DIM), height.clamp(1, MAX_DIM));
        if (nw as u64) * (nh as u64) > MAX_PIXELS {
            self.set_status("That canvas would exceed the 30 megapixel limit");
            self.doc.restore(&before);
            self.cache_rev += 1;
            return;
        }
        self.doc.map_all_frames(|st| {
            let (fw, fh) = (st.width as i64, st.height as i64);
            let off_x = match anchor % 3 {
                0 => 0,
                1 => (nw as i64 - fw) / 2,
                _ => nw as i64 - fw,
            };
            let off_y = match anchor / 3 {
                0 => 0,
                1 => (nh as i64 - fh) / 2,
                _ => nh as i64 - fh,
            };
            for layer in &mut st.layers {
                let mut canvas = RgbaImage::new(nw, nh);
                image::imageops::overlay(&mut canvas, &*layer.pixels, off_x, off_y);
                layer.pixels = Arc::new(canvas);
            }
            st.width = nw;
            st.height = nh;
            st.selection = None;
        });
        self.commit_snapshot(before, "Canvas Size", true);
        self.fit_mode = true;
        self.pan = Vec2::ZERO;
        self.set_status(format!("Canvas resized to {nw} × {nh} on every frame"));
    }

    /// Fill the current selection (or the whole layer when nothing is selected).
    pub fn fill_selected(&mut self, color: [u8; 3], label: &'static str) {
        let before = self.doc.snapshot();
        let sel = before.state.selection.clone();
        let idx = self.doc.state.active;
        let px = Arc::make_mut(&mut self.doc.state.layers[idx].pixels);
        match &sel {
            Some(s) => {
                let r = s.pixel_bounds(px.width(), px.height());
                for y in r.y0..r.y1 {
                    for x in r.x0..r.x1 {
                        if s.inside(x, y) {
                            px.put_pixel(x, y, Rgba([color[0], color[1], color[2], 255]));
                        }
                    }
                }
            }
            None => {
                for p in px.pixels_mut() {
                    p.0 = [color[0], color[1], color[2], 255];
                }
            }
        }
        self.commit_snapshot(before, label, true);
        self.set_status(if sel.is_some() {
            format!("{label}: filled the selection")
        } else {
            format!("{label}: filled the whole layer")
        });
    }

    pub fn open_stroke_dialog(&mut self) {
        if self.doc.state.selection.is_none() {
            self.set_status("Make a selection first, then stroke it");
            return;
        }
        self.finish_layer_edit();
        self.dialog = Some(Dialog::Stroke { width: 6.0, opacity: 1.0, use_bg: false });
    }

    /// Quick 2 px foreground outline of the selection (Ctrl+Shift+Enter).
    pub fn stroke_default(&mut self) {
        if self.doc.state.selection.is_none() {
            self.set_status("Make a selection first, then press Ctrl+Shift+Enter to outline it");
            return;
        }
        let before = self.doc.snapshot();
        let Some(sel) = before.state.selection.clone() else { return };
        let color = self.fg;
        let idx = self.doc.state.active;
        let px = Arc::make_mut(&mut self.doc.state.layers[idx].pixels);
        match ops::stroke_selection(px, &sel, 2.0, color, 1.0) {
            Some(_) => {
                self.commit_snapshot(before, "Stroke", true);
                self.set_status("Selection outlined (2 px) — Edit > Stroke Selection for more options");
            }
            None => self.set_status("Nothing to stroke"),
        }
    }

    pub fn apply_stroke(&mut self) {
        let Some(Dialog::Stroke { width, opacity, use_bg }) = self.dialog.take() else { return };
        let before = self.doc.snapshot();
        let Some(sel) = before.state.selection.clone() else {
            self.set_status("Make a selection first, then stroke it");
            return;
        };
        let color = if use_bg { self.bg } else { self.fg };
        let idx = self.doc.state.active;
        let px = Arc::make_mut(&mut self.doc.state.layers[idx].pixels);
        match ops::stroke_selection(px, &sel, width, color, opacity) {
            Some(_) => {
                self.commit_snapshot(before, "Stroke", true);
                self.set_status("Selection outlined");
            }
            None => self.set_status("Nothing to stroke"),
        }
    }

    pub fn merge_visible(&mut self) {
        let visible = self.doc.state.layers.iter().filter(|l| l.visible).count();
        if visible < 2 {
            self.set_status("Need at least two visible layers to merge");
            return;
        }
        let before = self.doc.snapshot();
        let composite = self.doc.state.flatten();
        let mut layers: Vec<Layer> = self.doc.state.layers.iter().filter(|l| !l.visible).cloned().collect();
        let id = self.doc.alloc_id();
        layers.push(Layer::new(id, "Merged", composite));
        self.doc.state.layers = layers;
        self.doc.state.active = self.doc.state.layers.len() - 1;
        self.commit_snapshot(before, "Merge Visible", true);
        self.set_status("Visible layers merged");
    }

    /// Flip every frame of the animation.
    pub fn flip_canvas(&mut self, horizontal: bool) {
        let before = self.doc.snapshot();
        self.doc.map_all_frames(|st| {
            for layer in &mut st.layers {
                let px = Arc::make_mut(&mut layer.pixels);
                *px = if horizontal { ops::flip_horizontal(px) } else { ops::flip_vertical(px) };
            }
        });
        self.commit_snapshot(before, if horizontal { "Flip Canvas Horizontal" } else { "Flip Canvas Vertical" }, true);
        self.set_status("Canvas flipped on every frame");
    }

    pub fn flip_layer(&mut self, horizontal: bool) {
        let before = self.doc.snapshot();
        let idx = self.doc.state.active;
        let px = Arc::make_mut(&mut self.doc.state.layers[idx].pixels);
        *px = if horizontal { ops::flip_horizontal(px) } else { ops::flip_vertical(px) };
        self.commit_snapshot(before, if horizontal { "Flip Layer Horizontal" } else { "Flip Layer Vertical" }, true);
        self.set_status("Layer flipped");
    }

    /// Rotate every frame of the animation by 90°.
    pub fn rotate_canvas(&mut self, clockwise: bool) {
        let before = self.doc.snapshot();
        self.doc.map_all_frames(|st| {
            for layer in &mut st.layers {
                let px = Arc::make_mut(&mut layer.pixels);
                *px = if clockwise { ops::rotate_cw(px) } else { ops::rotate_ccw(px) };
            }
            std::mem::swap(&mut st.width, &mut st.height);
            st.selection = None;
        });
        self.commit_snapshot(before, if clockwise { "Rotate 90° Clockwise" } else { "Rotate 90° Counter-clockwise" }, true);
        self.fit_mode = true;
        self.set_status("Canvas rotated 90° on every frame");
    }

    pub fn crop_to_selection(&mut self) {
        let Some(sel) = self.doc.state.selection.clone() else {
            self.set_status("Make a selection first, then choose Crop to Selection");
            return;
        };
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        if sel.is_full() {
            self.set_status("The selection already covers the whole canvas");
            return;
        }
        let rect = sel.pixel_bounds(w, h);
        if rect.is_empty() || (rect.width() == w && rect.height() == h) {
            self.set_status("The selection already covers the whole canvas");
            return;
        }
        let before = self.doc.snapshot();
        self.doc.map_all_frames(|st| {
            let (fw, fh) = (st.width, st.height);
            let x0 = rect.x0.min(fw.saturating_sub(1));
            let y0 = rect.y0.min(fh.saturating_sub(1));
            let cw = rect.width().min(fw - x0).max(1);
            let ch = rect.height().min(fh - y0).max(1);
            for layer in &mut st.layers {
                let cropped = image::imageops::crop_imm(&*layer.pixels, x0, y0, cw, ch).to_image();
                layer.pixels = Arc::new(cropped);
            }
            st.width = cw;
            st.height = ch;
            st.selection = None;
        });
        self.commit_snapshot(before, "Crop", true);
        self.fit_mode = true;
        self.pan = Vec2::ZERO;
        self.set_status(format!("Cropped every frame to {} × {}", rect.width(), rect.height()));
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
            before: self.doc.snapshot(),
        });
    }

    /// Image Size scales every frame of the animation to the new dimensions.
    pub fn apply_resize(&mut self) {
        let Some(Dialog::Resize { width, height, before, .. }) = self.dialog.take() else { return };
        let (nw, nh) = (width.clamp(1, MAX_DIM), height.clamp(1, MAX_DIM));
        if nw == before.state.width && nh == before.state.height {
            self.set_status("Image size unchanged");
            return;
        }
        self.doc.map_all_frames(|st| {
            for layer in &mut st.layers {
                let resized = image::imageops::resize(&*layer.pixels, nw, nh, image::imageops::FilterType::Lanczos3);
                layer.pixels = Arc::new(resized);
            }
            st.width = nw;
            st.height = nh;
            st.selection = None;
        });
        self.commit_snapshot(before, "Image Size", true);
        self.fit_mode = true;
        self.pan = Vec2::ZERO;
        self.set_status(format!("Image resized to {nw} × {nh} on every frame"));
    }

    // -----------------------------------------------------------------------
    // Animation: frames and playback
    // -----------------------------------------------------------------------

    /// Show or hide the animation timeline along the bottom of the window.
    /// Hiding it stops playback and hands the space back to the canvas.
    pub fn toggle_timeline(&mut self) {
        self.show_timeline = !self.show_timeline;
        if self.show_timeline {
            self.set_status("Timeline shown — click the × on it to hide it again");
        } else {
            self.stop_playback();
            self.onion_tex = [None, None];
            self.onion_built = 0;
            self.set_status("Timeline hidden — View → Show Timeline or the Frames chip brings it back");
        }
    }

    /// Jump to a frame picked in the timeline (stops playback).
    pub fn select_frame(&mut self, idx: usize) {
        self.stop_playback();
        if self.doc.switch_frame(idx) {
            self.on_frame_changed();
        }
    }

    /// Step to the previous / next frame, wrapping around at the ends.
    pub fn step_frame(&mut self, delta: i32) {
        let n = self.doc.frames.len();
        if n <= 1 {
            self.set_status("This document has one frame — add a frame in the timeline first");
            return;
        }
        self.stop_playback();
        let next = (self.doc.active_frame as i32 + delta).rem_euclid(n as i32) as usize;
        if self.doc.switch_frame(next) {
            self.on_frame_changed();
        }
        self.set_status(format!("Frame {} of {n}", next + 1));
    }

    /// Reset caches and transient state after the active frame changed.
    fn on_frame_changed(&mut self) {
        self.drag = None;
        self.layer_edit = None;
        self.rename = None;
        self.cache_rev += 1;
        self.thumbs_rev += 1;
    }

    /// Insert a new frame after the current one. `duplicate` copies the current
    /// frame (the copy gets fresh layer ids); otherwise the new frame is a blank
    /// transparent cel.
    pub fn add_frame(&mut self, duplicate: bool) {
        self.finish_layer_edit();
        self.stop_playback();
        self.show_timeline = true;
        let before = self.doc.snapshot();
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let state = if duplicate {
            let mut copy = self.doc.state.clone();
            copy.selection = None;
            for layer in &mut copy.layers {
                layer.id = self.doc.alloc_id();
            }
            copy
        } else {
            let id = self.doc.alloc_id();
            let name = format!("Layer {}", self.doc.frames.len() + 1);
            let pixels = RgbaImage::new(w, h);
            DocState { width: w, height: h, layers: vec![Layer::new(id, name, pixels)], active: 0, selection: None }
        };
        let fid = self.doc.alloc_id();
        let insert_at = (self.doc.active_frame + 1).min(self.doc.frames.len());
        self.doc.frames.insert(insert_at, Frame { id: fid, state });
        self.doc.switch_frame(insert_at);
        let label = if duplicate { "Duplicate Frame" } else { "New Frame" };
        self.commit_snapshot(before, label, true);
        let n = self.doc.frames.len();
        self.set_status(format!("{label} — frame {} of {n}", insert_at + 1));
    }

    pub fn duplicate_frame(&mut self) {
        self.add_frame(true);
    }

    pub fn delete_frame(&mut self) {
        if self.doc.frames.len() <= 1 {
            self.set_status("An animation needs at least one frame");
            return;
        }
        self.finish_layer_edit();
        self.stop_playback();
        let before = self.doc.snapshot();
        let idx = self.doc.active_frame.min(self.doc.frames.len() - 1);
        self.doc.frames.remove(idx);
        let next = idx.min(self.doc.frames.len() - 1);
        self.doc.active_frame = next;
        self.doc.state = self.doc.frames[next].state.clone();
        self.commit_snapshot(before, "Delete Frame", true);
        let n = self.doc.frames.len();
        self.set_status(format!("Frame deleted — {n} frame{} left", if n == 1 { "" } else { "s" }));
    }

    pub fn set_fps(&mut self, fps: u32) {
        let fps = fps.clamp(1, MAX_FPS);
        if self.doc.fps == fps {
            return;
        }
        self.doc.fps = fps;
        self.doc.dirty = true;
        if self.playing {
            // Keep the current frame on screen for a full interval at the new speed.
            self.play_started = self.now;
            self.play_from = self.doc.active_frame;
        }
    }

    pub fn toggle_playback(&mut self) {
        if self.playing {
            self.stop_playback();
            self.set_status("Playback paused");
            return;
        }
        let n = self.doc.frames.len();
        if n <= 1 {
            self.set_status("Add another frame to play an animation");
            return;
        }
        self.finish_layer_edit();
        self.playing = true;
        self.play_started = self.now;
        self.play_from = self.doc.active_frame;
        self.set_status(format!("Playing {n} frames at {} fps — click Pause or press Esc to stop", self.doc.fps));
    }

    pub fn stop_playback(&mut self) {
        self.playing = false;
    }

    /// Advance playback to the frame that matches the clock (called every update).
    pub fn tick_playback(&mut self, ctx: &Context) {
        if !self.playing {
            return;
        }
        let n = self.doc.frames.len();
        if n <= 1 {
            self.playing = false;
            return;
        }
        let fps = self.doc.fps.clamp(1, MAX_FPS) as f64;
        let elapsed = (self.now - self.play_started).max(0.0);
        let steps = (elapsed * fps).floor() as usize;
        let target = (self.play_from + steps) % n;
        if target != self.doc.active_frame && self.doc.switch_frame(target) {
            self.on_frame_changed();
        }
        let next_step = (steps as f64 + 1.0) / fps;
        let wait = (next_step - elapsed).max(0.001);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    }

    pub fn toggle_onion(&mut self) {
        self.onion = !self.onion;
        self.set_status(if self.onion {
            "Onion skin on — the previous and next frames show faintly over the canvas"
        } else {
            "Onion skin off"
        });
    }

    // -----------------------------------------------------------------------
    // Documents and files
    // -----------------------------------------------------------------------

    pub fn replace_doc(&mut self, doc: Document) {
        // Plain pictures stay a pure canvas; a multi-frame project opens with its timeline out.
        if doc.frames.len() > 1 {
            self.show_timeline = true;
        }
        self.doc = doc;
        self.history = History::new();
        self.drag = None;
        self.dialog = None;
        self.rename = None;
        self.layer_edit = None;
        self.color_slot = None;
        self.playing = false;
        self.play_started = 0.0;
        self.play_from = 0;
        self.onion_tex = [None, None];
        self.onion_built = 0;
        self.frame_thumbs.clear();
        self.frame_thumb_sigs.clear();
        self.frame_thumbs_rev = 0;
        self.timeline_follow = None;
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
            .add_filter(
                "Images and layered projects",
                &["sbl", "psd", "psb", "xcf", "png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp", "ico"],
            )
            .add_filter("Sable project", &["sbl"])
            .add_filter("Photoshop document", &["psd", "psb"])
            .add_filter("GIMP project", &["xcf"])
            .add_filter("Images", &["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"])
            .pick_file();
        if let Some(path) = picked {
            self.open_path(&path);
        }
    }

    pub fn open_path(&mut self, path: &PathBuf) {
        if project::is_layered_path(path) {
            let label = project::format_label(path).unwrap_or("project");
            match project::load_project(path) {
                Ok(doc) => {
                    let name = doc.title.clone();
                    let count = doc.state.layers.len();
                    self.replace_doc(doc);
                    self.set_status(format!("Opened {label} {name} ({count} layer{})", if count == 1 { "" } else { "s" }));
                }
                Err(e) => self.set_status(format!("Could not open {label} — {e}")),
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
        self.finish_layer_edit();
        match project::save_project(&self.doc, &path) {
            Ok(()) => {
                self.doc.dirty = false;
                let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let label = project::format_label(&path).unwrap_or("project");
                let note = self.partial_format_note(&path);
                self.set_status(format!("Saved {label} {name}{note}"));
                true
            }
            Err(e) => {
                self.set_status(format!("Save failed — {e}"));
                false
            }
        }
    }

    /// PSD and XCF hold a single canvas, so only the current frame is written there.
    fn partial_format_note(&self, path: &std::path::Path) -> String {
        let ext = path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
        if ext != "sbl" && self.doc.frames.len() > 1 {
            " (only the current frame — use .sbl to keep the animation)".to_string()
        } else {
            String::new()
        }
    }

    fn project_stem(&self) -> String {
        let title = &self.doc.title;
        title.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_else(|| title.clone())
    }

    pub fn save_project_as(&mut self) -> bool {
        let picked = rfd::FileDialog::new()
            .set_title("Save Project")
            .add_filter("Sable project", &["sbl"])
            .add_filter("Photoshop document", &["psd"])
            .add_filter("GIMP project", &["xcf"])
            .set_file_name(format!("{}.sbl", self.project_stem()))
            .save_file();
        let Some(mut path) = picked else { return false };
        let picked_ext = path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
        if !matches!(picked_ext.as_str(), "sbl" | "psd" | "xcf") {
            path.set_extension("sbl");
        }
        self.finish_layer_edit();
        match project::save_project(&self.doc, &path) {
            Ok(()) => {
                self.doc.path = Some(path.clone());
                self.doc.title = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                self.doc.dirty = false;
                let name = self.doc.title.clone();
                let label = project::format_label(&path).unwrap_or("project");
                let note = self.partial_format_note(&path);
                self.set_status(format!("Saved {label} {name}{note}"));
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

    /// Export every frame as one animated GIF at the timeline's frame rate.
    pub fn export_gif_dialog(&mut self) {
        let n = self.doc.frames.len();
        let picked = rfd::FileDialog::new()
            .set_title("Export Animated GIF")
            .add_filter("Animated GIF", &["gif"])
            .set_file_name(format!("{}.gif", self.project_stem()))
            .save_file();
        let Some(mut path) = picked else { return };
        if path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref() != Some("gif") {
            path.set_extension("gif");
        }
        self.finish_layer_edit();
        match project::export_gif(&self.doc, &path) {
            Ok(()) => {
                let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                self.set_status(format!("Exported {name} — {n} frame{} at {} fps", if n == 1 { "" } else { "s" }, self.doc.fps));
            }
            Err(e) => self.set_status(format!("GIF export failed — {e}")),
        }
    }

    /// Write every frame as `name_0001.png`, `name_0002.png`, … into a folder.
    pub fn export_sequence_dialog(&mut self) {
        let Some(dir) = rfd::FileDialog::new().set_title("Choose a Folder for the PNG Sequence").pick_folder() else { return };
        self.finish_layer_edit();
        match project::export_png_sequence(&self.doc, &dir) {
            Ok(count) => self.set_status(format!(
                "Exported {count} PNG frame{} to {}",
                if count == 1 { "" } else { "s" },
                dir.display()
            )),
            Err(e) => self.set_status(format!("PNG sequence export failed — {e}")),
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

    /// Upload faint composites of the previous / next frame for onion skinning.
    pub fn ensure_onion(&mut self, ctx: &Context) {
        if !self.onion || self.playing {
            return;
        }
        let key = self.cache_rev.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (self.doc.active_frame as u64);
        if self.onion_built == key {
            return;
        }
        self.onion_built = key;
        let (w, h) = (self.doc.state.width as usize, self.doc.state.height as usize);
        let active = self.doc.active_frame;
        let n = self.doc.frames.len();
        for slot in 0..2 {
            let idx = if slot == 0 { active.checked_sub(1) } else { Some(active + 1) };
            let Some(idx) = idx.filter(|i| *i < n) else {
                self.onion_tex[slot] = None;
                continue;
            };
            let flat = self.doc.frame_image(idx);
            if flat.width() as usize != w || flat.height() as usize != h {
                self.onion_tex[slot] = None;
                continue;
            }
            let img = ColorImage::from_rgba_unmultiplied([w, h], flat.as_raw());
            match &mut self.onion_tex[slot] {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => {
                    let name = if slot == 0 { "sable-onion-prev" } else { "sable-onion-next" };
                    self.onion_tex[slot] = Some(ctx.load_texture(name, img, TextureOptions::LINEAR));
                }
            }
        }
    }

    /// Keep one small composite thumbnail per timeline frame.
    pub fn ensure_frame_thumbs(&mut self, ctx: &Context) {
        let changed = refresh_frame_thumbs(
            &self.doc,
            &mut self.frame_thumbs,
            &mut self.frame_thumb_sigs,
            self.thumbs_rev,
            &mut self.frame_thumbs_rev,
            ctx,
        );
        // The texture upload lands at the end of this frame, so ask for one more
        // paint or the new thumbnail would not show until the next mouse move.
        if changed {
            ctx.request_repaint();
        }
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

    fn begin_primary(&mut self, pointer: Pos2, alt_down: bool, shift_down: bool) {
        // Editing always happens on a paused frame.
        self.stop_playback();
        let raw = self.screen_to_doc_unclamped(pointer);
        let (w, h) = (self.doc.state.width, self.doc.state.height);
        let inside = raw.0 >= 0.0 && raw.1 >= 0.0 && raw.0 < w as f32 && raw.1 < h as f32;
        let clamped = (raw.0.clamp(0.0, w as f32), raw.1.clamp(0.0, h as f32));
        let idx = self.doc.state.active.min(self.doc.state.layers.len() - 1);
        let layer_id = self.doc.state.layers[idx].id;
        // 0 = replace, 1 = add to selection, 2 = subtract from selection.
        let sel_mode: i8 = if shift_down { 1 } else if alt_down { 2 } else { 0 };

        match self.tool {
            Tool::Move => {
                let before = self.doc.snapshot();
                let base = self.doc.state.layers[idx].pixels.clone();
                self.drag = Some(Drag::Move { before, layer_id, base, start: raw, accum: (0, 0) });
            }
            Tool::RectSelect | Tool::EllipseSelect => {
                let shape = if self.tool == Tool::RectSelect { SelShape::Rect } else { SelShape::Ellipse };
                self.drag = Some(Drag::Select { shape, start: clamped, current: clamped, mode: sel_mode });
            }
            Tool::Lasso => {
                self.drag = Some(Drag::Lasso { points: vec![clamped], mode: sel_mode });
            }
            Tool::MagicWand => {
                if !inside {
                    self.set_status("Click inside the canvas to select similar pixels");
                    return;
                }
                let tol = self.tolerance;
                let contiguous = self.wand_contiguous;
                let pixels = self.doc.state.layers[idx].pixels.clone();
                let start = (raw.0.floor() as u32, raw.1.floor() as u32);
                let Some(mask) = ops::magic_wand_mask(&pixels, start, tol, contiguous) else { return };
                let new = Selection::from_mask(mask, w, h);
                let current = self.doc.state.selection.clone();
                let combined = combine_selection(current, new, sel_mode);
                match &combined {
                    Some(s) => {
                        let msg = format!("Magic Wand selected {} px — Shift adds, Alt subtracts, Ctrl+D deselects", s.count());
                        self.set_selection(combined, "Magic Wand");
                        self.set_status(msg);
                    }
                    None => self.set_status("Magic Wand: nothing selected there"),
                }
            }
            Tool::Brush | Tool::Eraser => {
                let erase = self.tool == Tool::Eraser;
                let before = (*self.doc.state.layers[idx].pixels).clone();
                let sel = self.doc.state.selection.clone();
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
            Tool::CloneStamp => {
                if alt_down {
                    let Some((px_x, px_y)) = self.doc_pixel_at(pointer) else { return };
                    let src = (px_x as f32 + 0.5, px_y as f32 + 0.5);
                    self.clone_src = Some(src);
                    self.set_status(format!("Clone source set at {:.0}, {:.0} — now paint where it should be copied to", src.0, src.1));
                    self.drag = Some(Drag::Eyedrop);
                    return;
                }
                let Some(src) = self.clone_src else {
                    self.set_status("Alt+click on the canvas first to set the clone source, then paint");
                    return;
                };
                let offset = (src.0 - clamped.0, src.1 - clamped.1);
                let before = (*self.doc.state.layers[idx].pixels).clone();
                let sel = self.doc.state.selection.clone();
                let radius = self.brush_size * 0.5;
                let hardness = self.hardness;
                let opacity = self.brush_opacity;
                let layer = &mut self.doc.state.layers[idx];
                let px = Arc::make_mut(&mut layer.pixels);
                let dirty = ops::clone_stamp(px, &before, raw.0, raw.1, offset, radius, hardness, opacity, sel.as_ref());
                if let Some(r) = dirty {
                    self.partial_update(r);
                }
                self.drag = Some(Drag::Clone { layer_id, before, dirty, last: raw, offset });
            }
            Tool::DodgeBurn => {
                let burn = self.dodge_burn_mode;
                let before = (*self.doc.state.layers[idx].pixels).clone();
                let sel = self.doc.state.selection.clone();
                let radius = self.brush_size * 0.5;
                let hardness = self.hardness;
                let opacity = self.brush_opacity;
                let layer = &mut self.doc.state.layers[idx];
                let px = Arc::make_mut(&mut layer.pixels);
                let dirty = ops::dodge_burn_stamp(px, raw.0, raw.1, radius, hardness, opacity, burn, sel.as_ref());
                if let Some(r) = dirty {
                    self.partial_update(r);
                }
                self.drag = Some(Drag::DodgeBurn { layer_id, before, dirty, last: raw, burn });
            }
            Tool::Bucket => {
                if !inside {
                    return;
                }
                let before = self.doc.snapshot();
                let sel = self.doc.state.selection.clone();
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
        let before = self.doc.snapshot();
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
        let sel = self.doc.state.selection.clone();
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
            Drag::Lasso { points, .. } => {
                let last = points.last().copied().unwrap_or(cur_clamped);
                if (cur_clamped.0 - last.0).hypot(cur_clamped.1 - last.1) >= 1.5 && points.len() < 20_000 {
                    points.push(cur_clamped);
                }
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
            Drag::Clone { layer_id, before, dirty, last, offset } => {
                if (cur_raw.0 - last.0).abs() < 0.02 && (cur_raw.1 - last.1).abs() < 0.02 {
                    return;
                }
                let from = *last;
                *last = cur_raw;
                let Some(i) = self.doc.state.layer_index(*layer_id) else { return };
                let radius = self.brush_size * 0.5;
                let hardness = self.hardness;
                let opacity = self.brush_opacity;
                let layer = &mut self.doc.state.layers[i];
                let px = Arc::make_mut(&mut layer.pixels);
                if let Some(r) = ops::clone_line(px, before, from, cur_raw, *offset, radius, hardness, opacity, sel.as_ref()) {
                    *dirty = Some(IRect::union(*dirty, r));
                    *dirty_update = Some(r);
                }
            }
            Drag::DodgeBurn { layer_id, dirty, last, burn, .. } => {
                if (cur_raw.0 - last.0).abs() < 0.02 && (cur_raw.1 - last.1).abs() < 0.02 {
                    return;
                }
                let from = *last;
                *last = cur_raw;
                let Some(i) = self.doc.state.layer_index(*layer_id) else { return };
                let radius = self.brush_size * 0.5;
                let hardness = self.hardness;
                let opacity = self.brush_opacity;
                let layer = &mut self.doc.state.layers[i];
                let px = Arc::make_mut(&mut layer.pixels);
                if let Some(r) = ops::dodge_burn_line(px, from, cur_raw, radius, hardness, opacity, *burn, sel.as_ref()) {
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
            Drag::Select { shape, start, current, mode } => {
                let (w, h) = (self.doc.state.width, self.doc.state.height);
                let tiny = (current.0 - start.0).abs() < 1.5 || (current.1 - start.1).abs() < 1.5;
                if tiny && mode == 0 {
                    // A plain click with a marquee tool clears the selection.
                    self.commit_new_selection(None, "Selection");
                } else if !tiny {
                    let new = match shape {
                        SelShape::Rect => Selection::rect(start.0, start.1, current.0, current.1, w, h),
                        SelShape::Ellipse => Selection::ellipse(start.0, start.1, current.0, current.1, w, h),
                    };
                    let combined = combine_selection(self.doc.state.selection.clone(), new, mode);
                    self.commit_new_selection(combined, "Selection");
                }
            }
            Drag::Lasso { points, mode } => {
                let (w, h) = (self.doc.state.width, self.doc.state.height);
                let new = Selection::polygon(&points, w, h);
                if mode == 0 || new.is_some() {
                    let combined = combine_selection(self.doc.state.selection.clone(), new, mode);
                    self.commit_new_selection(combined, "Lasso Selection");
                }
            }
            Drag::Brush { layer_id, before, dirty, erase, .. } => {
                if let Some(rect) = dirty {
                    self.commit_pixels(layer_id, rect, &before, if erase { "Eraser" } else { "Brush" });
                }
            }
            Drag::Clone { layer_id, before, dirty, .. } => {
                if let Some(rect) = dirty {
                    self.commit_pixels(layer_id, rect, &before, "Clone Stamp");
                }
            }
            Drag::DodgeBurn { layer_id, before, dirty, burn, .. } => {
                if let Some(rect) = dirty {
                    self.commit_pixels(layer_id, rect, &before, if burn { "Burn" } else { "Dodge" });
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
                let before = self.doc.snapshot();
                let fg = self.fg;
                let bg = self.bg;
                let opacity = self.brush_opacity;
                let sel = before.state.selection.clone();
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
                let before = self.doc.snapshot();
                let color = self.fg;
                let opacity = self.brush_opacity;
                let sel = before.state.selection.clone();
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

    fn commit_new_selection(&mut self, new: Option<Selection>, label: &'static str) {
        let before = self.doc.snapshot();
        if before.state.selection != new {
            let msg = match &new {
                Some(s) => format!(
                    "Selected {} px — filters, brush, bucket, Move and Stroke respect the selection",
                    s.count()
                ),
                None => "Deselected".to_string(),
            };
            self.doc.state.selection = new;
            self.commit_snapshot(before, label, false);
            self.set_status(msg);
        }
    }
}

/// Timeline thumbnail size in pixels.
const FRAME_THUMB_W: usize = 100;
const FRAME_THUMB_H: usize = 64;

/// Keep the per-frame timeline thumbnails in sync with the document.
///
/// Slots are reused by index. A slot is redrawn when its frame id changed, when
/// its layer buffers changed identity (undo, image-wide ops, a fresh document),
/// or — for the frame being edited — whenever `thumbs_rev` moved. The revision
/// check matters because a stroke committed to a uniquely owned layer buffer
/// mutates it in place, leaving `state_signature` unchanged.
///
/// Returns true when any texture was updated.
fn refresh_frame_thumbs(
    doc: &Document,
    thumbs: &mut Vec<(u64, TextureHandle)>,
    sigs: &mut Vec<u64>,
    thumbs_rev: u64,
    built_rev: &mut u64,
    ctx: &Context,
) -> bool {
    let n = doc.frames.len();
    thumbs.truncate(n);
    sigs.truncate(n);
    while thumbs.len() < n {
        let i = thumbs.len();
        let id = doc.frames[i].id;
        let tex = ctx.load_texture(format!("sable-frame-slot-{i}"), ColorImage::new([1, 1], Color32::TRANSPARENT), TextureOptions::LINEAR);
        thumbs.push((id, tex));
        sigs.push(0);
    }
    let active_dirty = *built_rev != thumbs_rev;
    let active = doc.active_frame;
    let mut changed = false;
    for i in 0..n {
        let sig = state_signature(doc.frame_state(i));
        let same_frame = thumbs[i].0 == doc.frames[i].id;
        let stale = !same_frame || sigs[i] != sig || (active_dirty && i == active);
        if !stale {
            continue;
        }
        let flat = doc.frame_image(i);
        let img = frame_thumb_image(&flat, FRAME_THUMB_W, FRAME_THUMB_H);
        thumbs[i].1.set(img, TextureOptions::LINEAR);
        thumbs[i].0 = doc.frames[i].id;
        sigs[i] = sig;
        changed = true;
    }
    *built_rev = thumbs_rev;
    changed
}

/// Small letterboxed copy of a flattened frame for the timeline strip.
fn frame_thumb_image(flat: &RgbaImage, tw: usize, th: usize) -> ColorImage {
    let (w, h) = flat.dimensions();
    let mut img = ColorImage::new([tw, th], Color32::TRANSPARENT);
    if w == 0 || h == 0 {
        return img;
    }
    let scale = (tw as f32 / w as f32).min(th as f32 / h as f32);
    let rw = ((w as f32 * scale).round() as usize).clamp(1, tw);
    let rh = ((h as f32 * scale).round() as usize).clamp(1, th);
    let small = image::imageops::resize(flat, rw as u32, rh as u32, image::imageops::FilterType::Triangle);
    let ox = (tw - rw) / 2;
    let oy = (th - rh) / 2;
    for y in 0..rh {
        for x in 0..rw {
            let p = small.get_pixel(x as u32, y as u32).0;
            img.pixels[(oy + y) * tw + ox + x] = Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]);
        }
    }
    img
}

/// Cheap content fingerprint of a frame state: pixel buffers are shared copy-on-write,
/// so an untouched layer keeps its pointer while an edited (or undone) one changes it.
fn state_signature(st: &DocState) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ ((st.width as u64) << 32) ^ (st.height as u64);
    for l in &st.layers {
        let ptr = Arc::as_ptr(&l.pixels) as usize as u64;
        h = (h ^ ptr).wrapping_mul(0x100_0000_01b3);
        let bits = (l.opacity.to_bits() as u64).rotate_left(17)
            ^ ((l.visible as u64) << 40)
            ^ ((l.blend.index() as u64) << 48)
            ^ (l.id << 8);
        h = (h ^ bits).wrapping_mul(0x100_0000_01b3);
    }
    h ^ (st.layers.len() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// Combine a freshly drawn selection with the existing one: `mode` 0 replaces,
/// 1 adds (Shift) and 2 subtracts (Alt). With nothing selected before, adding
/// or subtracting simply yields the new shape.
fn combine_selection(current: Option<Selection>, new: Option<Selection>, mode: i8) -> Option<Selection> {
    match (current, new, mode) {
        (Some(cur), Some(n), 1) => cur.combine(&n, true),
        (Some(cur), Some(n), 2) => cur.combine(&n, false),
        (None, Some(n), _) => Some(n),
        (Some(cur), None, _) => Some(cur),
        (None, None, _) => None,
        (_, Some(n), _) => Some(n),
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
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/TTF/NotoSans-Regular.ttf",
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_thumbnail_shows_the_composited_drawing() {
        // A big white canvas with a wide black bar across the middle: the small
        // timeline thumbnail must carry that bar, not come out blank.
        let mut doc = Document::blank(1280, 800, false);
        {
            let layer = &mut doc.state.layers[0];
            let px = Arc::make_mut(&mut layer.pixels);
            for y in 380..420 {
                for x in 200..1080 {
                    px.put_pixel(x, y, Rgba([11, 11, 13, 255]));
                }
            }
        }
        let flat = doc.frame_image(0);
        assert_eq!(flat.get_pixel(640, 400).0, [11, 11, 13, 255], "composite has the bar");
        let img = frame_thumb_image(&flat, FRAME_THUMB_W, FRAME_THUMB_H);
        assert_eq!(img.size, [FRAME_THUMB_W, FRAME_THUMB_H]);
        // Bar centre in the thumbnail: x 640/1280*100 = 50, y ~ 400/800*62.5 = 31.
        let p = img.pixels[31 * FRAME_THUMB_W + 50];
        assert!(p.r() < 100 && p.g() < 100, "thumbnail centre should be dark, got {p:?}");
        // Corners stay the white background.
        let corner = img.pixels[8 * FRAME_THUMB_W + 10];
        assert!(corner.r() > 200 && corner.g() > 200, "corner should be white, got {corner:?}");
    }

    #[test]
    fn frame_thumbnail_refreshes_when_pixels_change_in_place() {
        // Regression test for the "thumbnail only shows the first dab" bug:
        // once a layer buffer is uniquely owned, painting mutates it in place,
        // so its address (and state_signature) stays the same across strokes.
        let ctx = egui::Context::default();
        let mut doc = Document::blank(128, 128, false);
        let mut thumbs: Vec<(u64, TextureHandle)> = Vec::new();
        let mut sigs: Vec<u64> = Vec::new();
        let mut built_rev = 0u64;
        let mut rev = 1u64;

        // Drain pending texture deltas for the thumbnail's texture id.
        fn uploaded(ctx: &egui::Context, id: egui::TextureId) -> Option<ColorImage> {
            let tm = ctx.tex_manager();
            let mut mgr = tm.write();
            let delta = mgr.take_delta();
            let mut found = None;
            for (tid, d) in delta.set {
                if tid == id {
                    if let egui::epaint::ImageData::Color(img) = d.image {
                        found = Some((*img).clone());
                    }
                }
            }
            found
        }

        assert!(refresh_frame_thumbs(&doc, &mut thumbs, &mut sigs, rev, &mut built_rev, &ctx));
        let id = thumbs[0].1.id();
        let first = uploaded(&ctx, id).expect("thumbnail uploaded on first build");
        assert_eq!(first.size, [FRAME_THUMB_W, FRAME_THUMB_H]);
        // Nothing changed: a second pass must not upload anything.
        assert!(!refresh_frame_thumbs(&doc, &mut thumbs, &mut sigs, rev, &mut built_rev, &ctx));
        assert!(uploaded(&ctx, id).is_none(), "idle pass must not re-upload");

        let paint_bar = |doc: &mut Document, y0: u32, y1: u32| {
            let px = Arc::make_mut(&mut doc.state.layers[0].pixels);
            for y in y0..y1 {
                for x in 8..120 {
                    px.put_pixel(x, y, Rgba([11, 11, 13, 255]));
                }
            }
        };

        // First stroke: the buffer is still shared with the frame slot, so
        // make_mut clones it and the pointer changes.
        paint_bar(&mut doc, 12, 20);
        rev += 1;
        assert!(refresh_frame_thumbs(&doc, &mut thumbs, &mut sigs, rev, &mut built_rev, &ctx));
        let img = uploaded(&ctx, id).expect("thumbnail re-uploaded after first stroke");
        let ty = ((16.0 / 128.0) * FRAME_THUMB_H as f32) as usize;
        assert!(img.pixels[ty * FRAME_THUMB_W + 50].r() < 100, "first bar visible in thumbnail");

        // Second stroke: the buffer is now uniquely owned and mutated in place.
        let ptr_before = Arc::as_ptr(&doc.state.layers[0].pixels);
        let sig_before = state_signature(doc.frame_state(0));
        paint_bar(&mut doc, 90, 98);
        rev += 1;
        assert_eq!(Arc::as_ptr(&doc.state.layers[0].pixels), ptr_before, "buffer mutated in place");
        assert_eq!(state_signature(doc.frame_state(0)), sig_before, "signature alone cannot see the change");
        assert!(refresh_frame_thumbs(&doc, &mut thumbs, &mut sigs, rev, &mut built_rev, &ctx));
        let img = uploaded(&ctx, id).expect("thumbnail re-uploaded after in-place edit");
        let ty2 = ((94.0 / 128.0) * FRAME_THUMB_H as f32) as usize;
        assert!(img.pixels[ty2 * FRAME_THUMB_W + 50].r() < 100, "second bar visible in thumbnail");
        // The first bar is still there (the new upload is the whole composite, not just the change).
        assert!(img.pixels[ty * FRAME_THUMB_W + 50].r() < 100, "first bar still visible");
        // A further idle pass uploads nothing.
        assert!(!refresh_frame_thumbs(&doc, &mut thumbs, &mut sigs, rev, &mut built_rev, &ctx));
        assert!(uploaded(&ctx, id).is_none());
    }

    #[test]
    fn frame_thumbnail_letterboxes_other_aspects() {
        let flat = RgbaImage::from_pixel(200, 100, Rgba([255, 255, 255, 255]));
        let img = frame_thumb_image(&flat, FRAME_THUMB_W, FRAME_THUMB_H);
        // 200x100 fits as 100x50, centred vertically: rows 0..7 and 57..64 are empty.
        assert_eq!(img.pixels[0].a(), 0);
        assert_eq!(img.pixels[FRAME_THUMB_W * 32 + 50].a(), 255);
        assert_eq!(img.pixels[FRAME_THUMB_W * 63 + 50].a(), 0);
    }

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Selection {
        Selection::rect(x0, y0, x1, y1, 20, 20).unwrap()
    }

    #[test]
    fn tool_metadata_is_complete() {
        let mut icons = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for t in Tool::ALL {
            assert!(!t.name().is_empty());
            assert!(!t.shortcut().is_empty());
            assert!(!t.hint(false).is_empty());
            assert!(icons.insert(t.icon() as usize), "duplicate icon for {}", t.name());
            assert!(names.insert(t.name()), "duplicate name {}", t.name());
        }
        assert_eq!(Tool::ALL.len(), 18);
    }

    #[test]
    fn combine_selection_replace_add_subtract() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        let b = rect(5.0, 5.0, 15.0, 15.0);
        // Replace: only b (or nothing when the drag was tiny).
        let replaced = combine_selection(Some(a.clone()), Some(b.clone()), 0);
        assert_eq!(replaced.unwrap().count(), 100);
        // Add: union of both squares.
        let added = combine_selection(Some(a.clone()), Some(b.clone()), 1).unwrap();
        assert_eq!(added.count(), 175);
        assert!(added.inside(1, 1) && added.inside(14, 14) && added.inside(7, 7));
        // Subtract: a minus the overlap.
        let sub = combine_selection(Some(a.clone()), Some(b.clone()), 2).unwrap();
        assert_eq!(sub.count(), 75);
        assert!(!sub.inside(7, 7) && sub.inside(1, 1));
        // With nothing selected before, add / subtract both yield the new shape.
        assert_eq!(combine_selection(None, Some(b.clone()), 1).unwrap().count(), 100);
        assert_eq!(combine_selection(None, Some(b.clone()), 2).unwrap().count(), 100);
        // A tiny add / subtract drag leaves the previous selection alone.
        assert_eq!(combine_selection(Some(a.clone()), None, 1).unwrap().count(), 100);
        assert_eq!(combine_selection(Some(a), None, 2).unwrap().count(), 100);
        // Subtracting everything leaves nothing selected.
        let full = Selection::whole(20, 20);
        assert!(combine_selection(Some(full), Some(Selection::whole(20, 20)), 2).is_none());
    }
}
