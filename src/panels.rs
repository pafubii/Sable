//! Panels and custom widgets: toolbar, options bar, status bar, inspector,
//! menus and modal dialogs.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align, Align2, Color32, ComboBox, Context, DragValue, FontId, Frame, Id, Key, Label, Layout, Margin, Order,
    Pos2, Rect, Response, RichText, ScrollArea, Sense, Shape, Slider, Stroke, StrokeKind, TextEdit, Ui, UiBuilder,
    Vec2, ViewportCommand, pos2, vec2,
};

use crate::app::{ColorSlot, Dialog, MenuId, Pending, Sable, Tool};
use crate::doc::{BlendMode, Document, MAX_DIM, MAX_FPS};
use crate::filters::FilterKind;
use crate::icons::{paint_icon, Icon};
use crate::platform::shortcut_label;
use crate::theme;

// ---------------------------------------------------------------------------
// Reusable widgets
// ---------------------------------------------------------------------------

pub fn vsep(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 22.0), Sense::hover());
    let y = rect.center().y;
    ui.painter().vline(rect.center().x, egui::Rangef::new(y - 9.0, y + 9.0), Stroke::new(1.0_f32, theme::line()));
}

pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, active: bool, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let radius = (size * 0.26).clamp(7.0, 11.0);
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, radius, theme::white());
    } else if pressed {
        painter.rect_filled(rect, radius, theme::pressed());
    } else if hovered {
        painter.rect_filled(rect, radius, theme::hover());
    }
    let color = if active {
        theme::black()
    } else if hovered || pressed {
        theme::white()
    } else {
        theme::text_dim()
    };
    let icon_size = (size * 0.58).clamp(15.0, 20.0);
    let weight = if size < 30.0 { 1.45 } else { 1.6 };
    paint_icon(painter, Rect::from_center_size(rect.center(), Vec2::splat(icon_size)), icon, color, weight);
    resp.on_hover_text(tip)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Secondary,
    Ghost,
}

pub fn pill_button(ui: &mut Ui, text: &str, kind: BtnKind, enabled: bool) -> Response {
    let font = FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    let text_w = galley.size().x;
    let w = (text_w + if kind == BtnKind::Primary { 36.0 } else { 28.0 }).max(72.0);
    let h = 32.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let painter = ui.painter();
    let (fill, stroke, text_col) = match kind {
        BtnKind::Primary => {
            let fill = if !enabled {
                theme::primary_disabled()
            } else if pressed {
                theme::primary_pressed()
            } else if hovered {
                theme::primary_hover()
            } else {
                theme::white()
            };
            (fill, Stroke::NONE, theme::black())
        }
        BtnKind::Secondary => {
            let fill = if !enabled {
                theme::card()
            } else if pressed {
                theme::pressed()
            } else if hovered {
                theme::hover()
            } else {
                theme::card_hi()
            };
            let stroke = Stroke::new(1.0_f32, if hovered { theme::line_hi() } else { theme::line() });
            (fill, stroke, if !enabled { theme::text_faint() } else if hovered { theme::white() } else { theme::text() })
        }
        BtnKind::Ghost => {
            let fill = if !enabled {
                Color32::TRANSPARENT
            } else if pressed {
                theme::pressed()
            } else if hovered {
                theme::hover()
            } else {
                Color32::TRANSPARENT
            };
            (fill, Stroke::NONE, if !enabled { theme::text_faint() } else if hovered { theme::white() } else { theme::text_dim() })
        }
    };
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, 16.0, fill);
    }
    if stroke != Stroke::NONE {
        painter.rect_stroke(rect, 16.0, stroke, StrokeKind::Inside);
    }
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, text_col);
    resp
}

pub fn text_chip(ui: &mut Ui, label: &str) -> Response {
    let font = FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 18.0, 24.0), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, 8.0, theme::hover());
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if hovered { theme::white() } else { theme::text_dim() },
    );
    resp
}

/// Small pill with an icon that stays lit while its panel is open (status bar toggles).
fn toggle_chip(ui: &mut Ui, icon: Icon, label: &str, active: bool, tip: &str) -> Response {
    let font = FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 38.0, 24.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, 8.0, theme::white());
    } else if hovered {
        painter.rect_filled(rect, 8.0, theme::hover());
    }
    let col = if active { theme::black() } else if hovered { theme::white() } else { theme::text_dim() };
    paint_icon(painter, Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), Vec2::splat(13.0)), icon, col, 1.45);
    painter.text(pos2(rect.left() + 25.0, rect.center().y), Align2::LEFT_CENTER, label, font, col);
    resp.on_hover_text(tip)
}

fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(theme::card())
        .stroke(Stroke::new(1.0_f32, theme::line()))
        .corner_radius(16)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Labelled slider with a monospace value readout on the right.
pub fn param_slider(ui: &mut Ui, label: &str, value: &mut f32, range: RangeInclusive<f32>, fmt: impl Fn(f32) -> String) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(theme::text_dim()));
        let resp = ui.add(Slider::new(value, range).show_value(false).trailing_fill(true));
        let txt = fmt(*value);
        ui.add_sized(
            [46.0, 18.0],
            Label::new(RichText::new(txt).size(11.5).color(theme::text()).monospace()),
        );
        resp.changed()
    })
    .inner
}

pub fn segmented(ui: &mut Ui, options: &[&str], selected: &mut usize) -> bool {
    let font = FontId::proportional(12.0);
    let widths: Vec<f32> = options
        .iter()
        .map(|o| ui.painter().layout_no_wrap((*o).to_owned(), font.clone(), Color32::WHITE).size().x + 22.0)
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let h = 28.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, h), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 14.0, theme::inset());
    painter.rect_stroke(rect, 14.0, Stroke::new(1.0_f32, theme::line()), StrokeKind::Inside);
    let mut changed = false;
    let mut x = rect.left() + 3.0;
    for (i, o) in options.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(widths[i], h - 6.0));
        let resp = ui.interact(r, ui.id().with(("segment", i, options.len())), Sense::click());
        if *selected == i {
            painter.rect_filled(r, 11.0, theme::white());
        } else if resp.hovered() {
            painter.rect_filled(r, 11.0, theme::card_hi());
        }
        let col = if *selected == i { theme::black() } else { theme::text_dim() };
        painter.text(r.center(), Align2::CENTER_CENTER, *o, font.clone(), col);
        if resp.clicked() && *selected != i {
            *selected = i;
            changed = true;
        }
        x += widths[i];
    }
    changed
}

/// Animated dashed outline ("marching ants") along a polyline.
#[allow(dead_code)]
pub fn ants_path(painter: &egui::Painter, pts: &[Pos2], phase: f32, closed: bool) {
    if pts.len() < 2 {
        return;
    }
    let dash = 5.0f32;
    let period = dash * 2.0;
    let mut t = phase.rem_euclid(period);
    let n = pts.len();
    let seg_count = if closed { n } else { n - 1 };
    let mut cur = pts[0];
    let mut i = 0;
    let mut guard = 0;
    while i < seg_count && guard < 4096 {
        guard += 1;
        let next = pts[(i + 1) % n];
        let seg_len = (next - cur).length();
        if seg_len <= 1e-4 {
            i += 1;
            cur = next;
            continue;
        }
        let dir = (next - cur) / seg_len;
        let to_boundary = if t < dash { dash - t } else { period - t };
        let step = seg_len.min(to_boundary);
        let end = cur + dir * step;
        let col = if t < dash { theme::ants_a() } else { theme::ants_b() };
        painter.line_segment([cur, end], Stroke::new(1.4_f32, col));
        t = (t + step).rem_euclid(period);
        cur = end;
        if step >= seg_len - 1e-4 {
            i += 1;
            cur = next;
        }
    }
}

/// Marching-ants dashes along one straight segment (used by the mask-based
/// selection outline, which can have thousands of short boundary segments).
pub fn ants_line(painter: &egui::Painter, a: Pos2, b: Pos2, phase: f32) {
    let dash = 5.0f32;
    let period = dash * 2.0;
    let len = (b - a).length();
    if len <= 1e-4 {
        return;
    }
    let dir = (b - a) / len;
    let mut pos = 0.0f32;
    let mut t = phase.rem_euclid(period);
    let mut guard = 0;
    while pos < len - 1e-4 && guard < 8192 {
        guard += 1;
        let to_boundary = if t < dash { dash - t } else { period - t };
        let step = (len - pos).min(to_boundary);
        let s = a + dir * pos;
        let e = a + dir * (pos + step);
        let col = if t < dash { theme::ants_a() } else { theme::ants_b() };
        painter.line_segment([s, e], Stroke::new(1.4_f32, col));
        t = (t + step).rem_euclid(period);
        pos += step;
    }
}

fn menu_item(ui: &mut Ui, icon: Option<Icon>, label: &str, shortcut: &str, enabled: bool) -> Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), if enabled { Sense::click() } else { Sense::hover() });
    let painter = ui.painter().clone();
    if enabled && resp.hovered() {
        painter.rect_filled(rect, 8.0, theme::menu_hover());
    }
    let col = if !enabled {
        theme::text_faint()
    } else if resp.hovered() {
        theme::white()
    } else {
        theme::text()
    };
    let mut x = rect.left() + 10.0;
    if let Some(ic) = icon {
        let r = Rect::from_center_size(pos2(x + 8.0, rect.center().y), Vec2::splat(16.0));
        paint_icon(&painter, r, ic, col, 1.5);
        x += 26.0;
    } else {
        x += 4.0;
    }
    painter.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(13.0), col);
    if !shortcut.is_empty() {
        painter.text(
            pos2(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            shortcut_label(shortcut),
            FontId::proportional(11.5),
            theme::text_faint(),
        );
    }
    resp
}

fn menu_sep(ui: &mut Ui) {
    ui.add_space(3.0);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0_f32, theme::line()));
    ui.add_space(3.0);
}

fn field_caption(ui: &mut Ui, text: &str) {
    ui.add_space(2.0);
    ui.label(RichText::new(text).size(10.5).color(theme::text_faint()).strong());
}

fn dialog_title(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(19.0).color(theme::white()).strong());
    ui.add_space(2.0);
    ui.add(Label::new(RichText::new(subtitle).size(12.0).color(theme::text_dim())).wrap());
    ui.add_space(10.0);
}

fn dialog_buttons(ui: &mut Ui, cancel: &str, primary: &str, primary_enabled: bool) -> Option<bool> {
    let mut out = None;
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if pill_button(ui, primary, BtnKind::Primary, primary_enabled).clicked() {
                out = Some(true);
            }
            ui.add_space(2.0);
            if pill_button(ui, cancel, BtnKind::Secondary, true).clicked() {
                out = Some(false);
            }
        });
    });
    out
}

// ---------------------------------------------------------------------------
// Options chosen from a menu
// ---------------------------------------------------------------------------

enum Act {
    New,
    Open,
    Save,
    SaveAs,
    Export,
    ExportGif,
    ExportSequence,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Deselect,
    InvertSel,
    ClearSelection,
    FillFg,
    FillBg,
    StrokeSel,
    FreeTransform,
    CanvasSize,
    MergeVisible,
    Desaturate,
    InvertFilter,
    Filter(FilterKind),
    CropToSel,
    ResizeImage,
    Flatten,
    FlipCanvasH,
    FlipCanvasV,
    RotateCW,
    RotateCCW,
    AddLayer,
    DupLayer,
    DelLayer,
    MergeDown,
    LayerUp,
    LayerDown,
    FlipLayerH,
    FlipLayerV,
    ZoomIn,
    ZoomOut,
    Fit,
    Actual,
    ToggleGrid,
    ToggleOnion,
    ToggleTimeline,
    TogglePlayback,
    PrevFrame,
    NextFrame,
    NewFrame,
    DupFrame,
    DelFrame,
    SetTheme(theme::Theme),
}

enum LayerAct {
    Add,
    Dup,
    Del,
    Up,
    Down,
    Merge,
}

enum Outcome {
    Cancel,
    Apply,
    ConfirmSave,
    ConfirmDiscard,
}

const GRAYS: [u8; 11] = [0, 26, 51, 77, 102, 128, 153, 179, 204, 230, 255];

// ---------------------------------------------------------------------------
// Panels
// ---------------------------------------------------------------------------

impl Sable {
    // ----- status bar ------------------------------------------------------

    pub(crate) fn status_bar(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        let painter = ui.painter().clone();
        let right_w = 372.0;
        let clip = Rect::from_min_max(rect.min, pos2((rect.right() - right_w).max(rect.left() + 60.0), rect.bottom()));
        let (msg, col) = if self.now < self.status_until {
            (self.status.clone(), theme::text())
        } else {
            (self.tool.hint(self.space_down).to_string(), theme::text_dim())
        };
        painter.with_clip_rect(clip).text(
            pos2(rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            msg,
            FontId::proportional(11.5),
            col,
        );

        let mut right = ui.new_child(
            UiBuilder::new().max_rect(rect).layout(Layout::right_to_left(Align::Center)),
        );
        if icon_button(&mut right, Icon::Fit, 24.0, self.fit_mode, &shortcut_label("Fit to window  (Ctrl+0)")).clicked() {
            self.fit_view();
        }
        let zoom_txt = format!("{:.0}%", self.zoom * 100.0);
        let (zr, zresp) = right.allocate_exact_size(vec2(48.0, 22.0), Sense::click());
        let zh = zresp.hovered();
        if zh {
            right.painter().rect_filled(zr, 7.0, theme::hover());
        }
        right.painter().text(
            zr.center(),
            Align2::CENTER_CENTER,
            zoom_txt,
            FontId::monospace(11.5),
            if zh { theme::white() } else { theme::text() },
        );
        if zresp.on_hover_text(shortcut_label("Zoom percentage — click for actual size  (Ctrl+1)")).clicked() {
            self.set_zoom(1.0);
            self.pan = Vec2::ZERO;
        }
        if icon_button(&mut right, Icon::Plus, 24.0, false, &shortcut_label("Zoom in  (Ctrl+=)")).clicked() {
            self.zoom_step(1.25);
        }
        if icon_button(&mut right, Icon::Minus, 24.0, false, &shortcut_label("Zoom out  (Ctrl+-)")).clicked() {
            self.zoom_step(0.8);
        }
        right.add_space(4.0);
        vsep(&mut right);
        right.add_space(4.0);
        let info = format!(
            "{} × {} px   ·   {} layer{}",
            self.doc.state.width,
            self.doc.state.height,
            self.doc.state.layers.len(),
            if self.doc.state.layers.len() == 1 { "" } else { "s" }
        );
        right.label(RichText::new(info).size(11.5).color(theme::text_dim()));
        if self.doc.state.selection.is_some() {
            right.label(RichText::new("·  Selection active").size(11.5).color(theme::text_faint()));
        }
        // Animation timeline switch: hidden by default so the window is just a canvas.
        right.add_space(4.0);
        let tl_tip = if self.show_timeline {
            "Hide the animation timeline  (also View → Show Timeline, or the × on the timeline)"
        } else {
            "Show the animation timeline to draw frame-by-frame  (also View → Show Timeline)"
        };
        let tl_label = if self.show_timeline { "Frames".to_string() } else { format!("Frames ({})", self.doc.frames.len()) };
        if toggle_chip(&mut right, Icon::Onion, &tl_label, self.show_timeline, tl_tip).clicked() {
            self.toggle_timeline();
        }
    }

    // ----- timeline (animation frames) --------------------------------------

    pub(crate) fn timeline_panel(&mut self, ui: &mut Ui) {
        let full = ui.available_rect_before_wrap();
        let rect = Rect::from_min_size(full.min, vec2(full.width(), 94.0));
        ui.allocate_rect(rect, Sense::hover());
        ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0_f32, theme::line()));
        let inner = Rect::from_min_max(rect.min + vec2(16.0, 0.0), rect.max - vec2(16.0, 0.0));

        let n = self.doc.frames.len();
        let active = self.doc.active_frame.min(n - 1);
        let mut act: Option<Act> = None;
        let mut select: Option<usize> = None;
        // Scroll the active frame into view whenever the selection moved (new,
        // duplicated or deleted frame, undo, stepping, playback), so the strip
        // still shows the frame being edited in a long animation.
        let follow_active = self.timeline_follow != Some(active);

        // Fixed regions: transport on the left, close button pinned to the right
        // edge, speed / onion / counter just left of it, and the frame strip in
        // whatever space is left between them. Explicit rects stop the strip from
        // pushing the close button off the end of the bar.
        const LEFT_W: f32 = 96.0;
        const CLOSE_W: f32 = 24.0;
        const RIGHT_W: f32 = 272.0;
        let close_rect = Rect::from_min_size(pos2(inner.right() - CLOSE_W, rect.top() + 9.0), vec2(CLOSE_W, CLOSE_W));
        let right_rect = Rect::from_min_size(pos2(close_rect.left() - 10.0 - RIGHT_W, rect.top()), vec2(RIGHT_W, 78.0));
        let strip_x = inner.left() + LEFT_W + 22.0;
        let strip_rect = Rect::from_min_size(
            pos2(strip_x, rect.top() + 8.0),
            vec2((right_rect.left() - 12.0 - strip_x).max(60.0), 78.0),
        );
        let sep = |x: f32| {
            ui.painter().vline(
                x,
                egui::Rangef::new(rect.top() + 28.0, rect.top() + 60.0),
                Stroke::new(1.0_f32, theme::line()),
            );
        };
        sep(inner.left() + LEFT_W + 8.0);
        sep(right_rect.left() - 7.0);

        // Transport and frame actions.
        let mut left = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(pos2(inner.left(), rect.top()), vec2(LEFT_W, 78.0)))
                .layout(Layout::top_down(Align::LEFT)),
        );
        left.add_space(10.0);
        left.spacing_mut().item_spacing = vec2(4.0, 4.0);
        left.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if icon_button(ui, Icon::StepBack, 28.0, false, &shortcut_label("Previous frame  (,)")).clicked() {
                act = Some(Act::PrevFrame);
            }
            let play_tip = if self.playing { "Pause playback  (Esc)".to_string() } else { format!("Play the animation at {} fps", self.doc.fps) };
            if icon_button(ui, if self.playing { Icon::Pause } else { Icon::Play }, 32.0, self.playing, &play_tip).clicked() {
                act = Some(Act::TogglePlayback);
            }
            if icon_button(ui, Icon::StepForward, 28.0, false, &shortcut_label("Next frame  (.)")).clicked() {
                act = Some(Act::NextFrame);
            }
        });
        left.add_space(4.0);
        left.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if icon_button(ui, Icon::Plus, 26.0, false, "New empty frame after the current one").clicked() {
                act = Some(Act::NewFrame);
            }
            if icon_button(ui, Icon::Duplicate, 26.0, false, "Duplicate the current frame").clicked() {
                act = Some(Act::DupFrame);
            }
            if icon_button(ui, Icon::Trash, 26.0, false, "Delete the current frame").clicked() {
                act = Some(Act::DelFrame);
            }
        });

        // Frame thumbnails.
        ui.scope_builder(UiBuilder::new().max_rect(strip_rect), |ui| {
            ScrollArea::horizontal()
                .id_salt("timeline-scroll")
                .max_width(strip_rect.width())
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                        for i in 0..n {
                            let is_active = i == active;
                            let (cell, resp) = ui.allocate_exact_size(vec2(84.0, 76.0), Sense::click());
                            if follow_active && is_active {
                                ui.scroll_to_rect(cell, Some(Align::Center));
                            }
                            let p = ui.painter();
                            let th = Rect::from_min_max(cell.min + vec2(4.0, 4.0), cell.max - vec2(4.0, 22.0));
                            // Light checker "paper" so transparent cels and dark or
                            // white strokes all stay readable at thumbnail size.
                            let (paper_a, paper_b) = theme::frame_thumb_paper();
                            p.rect_filled(th, 8.0, paper_a);
                            // Inset the checker a touch so its square cells stay inside the rounded paper.
                            let chk = th.shrink(2.0);
                            let cell_sz = 5.0;
                            let cols = (chk.width() / cell_sz).ceil() as i32;
                            let rows = (chk.height() / cell_sz).ceil() as i32;
                            for cy in 0..rows {
                                for cx in 0..cols {
                                    if (cx + cy) % 2 == 0 {
                                        let r = Rect::from_min_max(
                                            pos2(chk.left() + cx as f32 * cell_sz, chk.top() + cy as f32 * cell_sz),
                                            pos2(chk.left() + (cx + 1) as f32 * cell_sz, chk.top() + (cy + 1) as f32 * cell_sz),
                                        );
                                        p.rect_filled(r.intersect(chk), 0.0, paper_b);
                                    }
                                }
                            }
                            if let Some((_, tex)) = self.frame_thumbs.get(i) {
                                p.image(tex.id(), th, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                            }
                            let border = if is_active {
                                theme::white()
                            } else if resp.hovered() {
                                theme::line_hi()
                            } else {
                                theme::swatch_ring()
                            };
                            p.rect_stroke(
                                th,
                                8.0,
                                Stroke::new(if is_active { 2.0_f32 } else { 1.0_f32 }, border),
                                StrokeKind::Outside,
                            );
                            let col = if is_active {
                                theme::white()
                            } else if resp.hovered() {
                                theme::text()
                            } else {
                                theme::text_dim()
                            };
                            p.text(
                                pos2(cell.center().x, cell.bottom() - 8.0),
                                Align2::CENTER_CENTER,
                                format!("{}", i + 1),
                                FontId::monospace(10.5),
                                col,
                            );
                            if resp.clicked() && !is_active {
                                select = Some(i);
                            }
                        }
                    });
                });
        });
        self.timeline_follow = Some(active);

        // Speed, onion skin toggle and the frame counter.
        let mut fps = self.doc.fps;
        let mut fps_changed = false;
        let onion_on = self.onion;
        let mut right = ui.new_child(UiBuilder::new().max_rect(right_rect).layout(Layout::top_down(Align::LEFT)));
        right.spacing_mut().slider_width = 104.0;
        right.add_space(11.0);
        right.horizontal(|ui| {
            ui.label(RichText::new("FPS").size(11.0).color(theme::text_dim()));
            if ui.add(Slider::new(&mut fps, 1..=MAX_FPS).show_value(false).trailing_fill(true)).changed() {
                fps_changed = true;
            }
            ui.add_sized(
                [24.0, 18.0],
                Label::new(RichText::new(format!("{fps}")).size(11.5).color(theme::text()).monospace()),
            );
        });
        right.add_space(6.0);
        right.horizontal(|ui| {
            if icon_button(ui, Icon::Onion, 28.0, onion_on, "Onion skin — show the previous and next frames faintly over the canvas").clicked() {
                act = Some(Act::ToggleOnion);
            }
            ui.label(RichText::new("Onion").size(12.0).color(if onion_on { theme::white() } else { theme::text_dim() }));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("Frame {} / {}", active + 1, n))
                        .size(11.5)
                        .color(theme::text_dim())
                        .monospace(),
                );
            });
        });

        // Close button: tuck the whole timeline away for plain painting.
        let mut closer = ui.new_child(UiBuilder::new().max_rect(close_rect).layout(Layout::top_down(Align::LEFT)));
        if icon_button(&mut closer, Icon::Close, CLOSE_W, false, "Hide the timeline — bring it back with the Frames chip or View → Show Timeline").clicked() {
            act = Some(Act::ToggleTimeline);
        }

        if fps_changed {
            self.set_fps(fps);
        }
        match act {
            Some(Act::PrevFrame) => self.step_frame(-1),
            Some(Act::NextFrame) => self.step_frame(1),
            Some(Act::TogglePlayback) => self.toggle_playback(),
            Some(Act::NewFrame) => self.add_frame(false),
            Some(Act::DupFrame) => self.duplicate_frame(),
            Some(Act::DelFrame) => self.delete_frame(),
            Some(Act::ToggleOnion) => self.toggle_onion(),
            Some(Act::ToggleTimeline) => self.toggle_timeline(),
            _ => {}
        }
        if let Some(i) = select {
            self.select_frame(i);
        }
    }

    // ----- contextual options bar -----------------------------------------

    pub(crate) fn options_bar(&mut self, ui: &mut Ui) {
        let full = ui.available_rect_before_wrap();
        let rect = Rect::from_min_size(full.min, vec2(full.width(), 44.0));
        ui.allocate_rect(rect, Sense::hover());
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0_f32, theme::line()));
        let inner = Rect::from_min_max(rect.min + vec2(16.0, 0.0), rect.max - vec2(16.0, 0.0));
        let mut bar = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));

        let (badge, _) = bar.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
        bar.painter().rect_filled(badge, 9.0, theme::card_hi());
        paint_icon(bar.painter(), badge.shrink(6.0), self.tool.icon(), theme::text(), 1.6);
        bar.add_space(2.0);
        bar.label(RichText::new(self.tool.name()).size(13.0).color(theme::white()));
        bar.add_space(4.0);
        vsep(&mut bar);
        bar.add_space(4.0);

        let px = |v: f32| format!("{:.0} px", v);
        let pct = |v: f32| format!("{:.0}%", v * 100.0);

        match self.tool {
            Tool::Brush | Tool::Eraser | Tool::CloneStamp => {
                param_slider(&mut bar, "Size", &mut self.brush_size, 1.0..=180.0, px);
                param_slider(&mut bar, "Opacity", &mut self.brush_opacity, 0.05..=1.0, pct);
                param_slider(&mut bar, "Hardness", &mut self.hardness, 0.0..=1.0, pct);
                bar.add_space(6.0);
                vsep(&mut bar);
                bar.add_space(6.0);
                let tip = match self.tool {
                    Tool::Brush => "Foreground color. Click a swatch on the right to change it.".to_string(),
                    Tool::Eraser => "Erases the active layer to transparency".to_string(),
                    _ => match self.clone_src {
                        Some((x, y)) => shortcut_label(&format!("Clone source: {x:.0}, {y:.0}  ·  Alt+click to move it")),
                        None => shortcut_label("Alt+click a clean area to set the clone source, then paint"),
                    },
                };
                bar.label(RichText::new(tip).size(12.0).color(theme::text_dim()));
            }
            Tool::DodgeBurn => {
                let mut mode = if self.dodge_burn_mode { 1usize } else { 0usize };
                if segmented(&mut bar, &["Dodge (lighten)", "Burn (darken)"], &mut mode) {
                    self.dodge_burn_mode = mode == 1;
                }
                bar.add_space(8.0);
                param_slider(&mut bar, "Size", &mut self.brush_size, 1.0..=180.0, px);
                param_slider(&mut bar, "Opacity", &mut self.brush_opacity, 0.05..=1.0, pct);
                bar.add_space(6.0);
                bar.label(RichText::new("Paints over midtones with a soft round brush").size(12.0).color(theme::text_dim()));
            }
            Tool::Lasso => {
                if text_chip(&mut bar, "Select All").on_hover_text(shortcut_label("Ctrl+A")).clicked() {
                    self.select_all();
                }
                if text_chip(&mut bar, "Deselect").on_hover_text(shortcut_label("Ctrl+D")).clicked() {
                    self.deselect();
                }
                if text_chip(&mut bar, "Invert").on_hover_text(shortcut_label("Ctrl+Shift+I")).clicked() {
                    self.invert_selection();
                }
                bar.add_space(4.0);
                bar.label(RichText::new("Drag to draw a freehand outline; release to close it. Shift adds, Alt subtracts.").size(12.0).color(theme::text_dim()));
            }
            Tool::MagicWand => {
                param_slider(&mut bar, "Tolerance", &mut self.tolerance, 0.0..=1.0, pct);
                bar.add_space(6.0);
                let mut contig = if self.wand_contiguous { 0usize } else { 1usize };
                if segmented(&mut bar, &["Contiguous", "Global"], &mut contig) {
                    self.wand_contiguous = contig == 0;
                }
                bar.add_space(6.0);
                if text_chip(&mut bar, "Deselect").on_hover_text(shortcut_label("Ctrl+D")).clicked() {
                    self.deselect();
                }
                if text_chip(&mut bar, "Invert").on_hover_text(shortcut_label("Ctrl+Shift+I")).clicked() {
                    self.invert_selection();
                }
            }
            Tool::Bucket => {
                param_slider(&mut bar, "Tolerance", &mut self.tolerance, 0.0..=1.0, pct);
                bar.add_space(6.0);
                bar.label(
                    RichText::new("Fills connected pixels that match the clicked color within the tolerance.")
                        .size(12.0)
                        .color(theme::text_dim()),
                );
            }
            Tool::Gradient => {
                param_slider(&mut bar, "Opacity", &mut self.brush_opacity, 0.05..=1.0, pct);
                bar.add_space(6.0);
                bar.label(RichText::new("Linear gradient: foreground color at the start, background color at the end.").size(12.0).color(theme::text_dim()));
            }
            Tool::Line | Tool::Rect | Tool::Ellipse => {
                if self.tool != Tool::Line {
                    let mut mode = if self.shape_fill { 1usize } else { 0usize };
                    if segmented(&mut bar, &["Outline", "Fill"], &mut mode) {
                        self.shape_fill = mode == 1;
                    }
                    bar.add_space(8.0);
                }
                param_slider(&mut bar, "Width", &mut self.shape_width, 1.0..=80.0, px);
                param_slider(&mut bar, "Opacity", &mut self.brush_opacity, 0.05..=1.0, pct);
                bar.add_space(4.0);
                bar.label(RichText::new("Drawn with the foreground color").size(12.0).color(theme::text_dim()));
            }
            Tool::Text => {
                let te = bar.add(
                    TextEdit::singleline(&mut self.text_value)
                        .desired_width(210.0)
                        .font(FontId::proportional(13.0))
                        .hint_text("Type your text…")
                        .margin(Margin::symmetric(10, 6)),
                );
                let _ = te;
                bar.add_space(4.0);
                param_slider(&mut bar, "Size", &mut self.text_size, 8.0..=400.0, px);
                bar.add_space(4.0);
                bar.label(
                    RichText::new(if self.font.is_some() {
                        "Then click on the canvas to place it on a new layer"
                    } else {
                        "No system font found — text is unavailable"
                    })
                    .size(12.0)
                    .color(theme::text_dim()),
                );
            }
            Tool::RectSelect | Tool::EllipseSelect => {
                if text_chip(&mut bar, "Select All").on_hover_text(shortcut_label("Ctrl+A")).clicked() {
                    self.select_all();
                }
                if text_chip(&mut bar, "Deselect").on_hover_text(shortcut_label("Ctrl+D")).clicked() {
                    self.deselect();
                }
                if text_chip(&mut bar, "Invert").on_hover_text(shortcut_label("Ctrl+Shift+I")).clicked() {
                    self.invert_selection();
                }
                bar.add_space(4.0);
                bar.label(RichText::new("Drag on the canvas to make a selection").size(12.0).color(theme::text_dim()));
            }
            Tool::Eyedropper => {
                let mut slot = if self.eyedrop_bg { 1usize } else { 0usize };
                if segmented(&mut bar, &["Pick Foreground", "Pick Background"], &mut slot) {
                    self.eyedrop_bg = slot == 1;
                }
                bar.add_space(6.0);
                bar.label(RichText::new("Click the canvas to sample the active layer").size(12.0).color(theme::text_dim()));
            }
            Tool::Move => {
                bar.label(
                    RichText::new("Drags the whole active layer. Use arrow keys to nudge (Shift = 10 px).")
                        .size(12.0)
                        .color(theme::text_dim()),
                );
            }
            Tool::Hand => {
                bar.label(RichText::new("Drag to pan around the image. Ctrl + scroll zooms.").size(12.0).color(theme::text_dim()));
            }
            Tool::Zoom => {
                bar.label(
                    RichText::new(shortcut_label("Click to zoom in · Alt+click to zoom out · Ctrl+scroll anywhere on the canvas"))
                        .size(12.0)
                        .color(theme::text_dim()),
                );
            }
        }
    }

    // ----- left toolbar ----------------------------------------------------

    pub(crate) fn tools_panel(&mut self, ui: &mut Ui) {
        let groups: [&[Tool]; 6] = [
            &[Tool::Move],
            &[Tool::RectSelect, Tool::EllipseSelect, Tool::Lasso, Tool::MagicWand],
            &[Tool::Brush, Tool::CloneStamp, Tool::DodgeBurn, Tool::Eraser, Tool::Bucket, Tool::Gradient],
            &[Tool::Line, Tool::Rect, Tool::Ellipse],
            &[Tool::Text, Tool::Eyedropper],
            &[Tool::Hand, Tool::Zoom],
        ];
        ScrollArea::vertical()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([true, true])
            .show(ui, |ui| {
                // 34 px buttons with tight spacing so all 18 tools fit on a
                // default-sized window without scrolling (they still scroll on
                // very short windows).
                ui.spacing_mut().item_spacing.y = 2.0;
                for (gi, group) in groups.iter().enumerate() {
                    if gi > 0 {
                        let (r, _) = ui.allocate_exact_size(vec2(38.0, 6.0), Sense::hover());
                        ui.painter().hline(
                            (r.left() + 4.0)..=(r.right() - 4.0),
                            r.center().y,
                            Stroke::new(1.0_f32, theme::line()),
                        );
                    }
                    for tool in group.iter() {
                        let tip = format!("{}  ({})", tool.name(), tool.shortcut());
                        if icon_button(ui, tool.icon(), 34.0, self.tool == *tool, &tip).clicked() {
                            self.tool = *tool;
                        }
                    }
                }
            });
    }

    // ----- right inspector -------------------------------------------------

    pub(crate) fn sidebar(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.color_card(ui);
                ui.add_space(10.0);
                self.layers_card(ui);
                ui.add_space(10.0);
                self.history_card(ui);
            });
    }

    // ----- history card ----------------------------------------------------

    fn history_card(&mut self, ui: &mut Ui) {
        let mut jump: Option<usize> = None;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("HISTORY").size(10.5).color(theme::text_faint()).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} step{}", self.history.undo_len(), if self.history.undo_len() == 1 { "" } else { "s" }))
                            .size(11.0)
                            .color(theme::text_faint()),
                    );
                });
            });
            ui.add_space(6.0);
            let done = self.history.undo_len();
            let undo_labels: Vec<&'static str> = self.history.undo_labels();
            let redo_labels: Vec<&'static str> = self.history.redo_labels();
            let rows = 1 + undo_labels.len() + redo_labels.len();
            let max_h: f32 = 190.0;
            let wanted_h = rows as f32 * 27.0 + 2.0;
            ScrollArea::vertical()
                .max_height(max_h.min(wanted_h))
                .auto_shrink([false, true])
                .id_salt("history-scroll")
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.set_width(ui.available_width());
                    // Row 0: the document as it was opened / created.
                    let entries: Vec<(usize, &'static str, bool)> = std::iter::once((0usize, "Initial state", true))
                        .chain(undo_labels.iter().enumerate().map(|(i, l)| (i + 1, *l, true)))
                        .chain(redo_labels.iter().enumerate().map(move |(i, l)| (done + 1 + i, *l, false)))
                        .collect();
                    for (target, label, is_done) in entries {
                        let current = is_done && target == done;
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click());
                        let p = ui.painter();
                        if current {
                            p.rect_filled(rect, 8.0, theme::white());
                        } else if resp.hovered() {
                            p.rect_filled(rect, 8.0, theme::hover());
                        }
                        let num = format!("{target}");
                        let col = if current {
                            theme::black()
                        } else if is_done {
                            if resp.hovered() { theme::white() } else { theme::text() }
                        } else {
                            theme::text_faint()
                        };
                        p.text(pos2(rect.left() + 12.0, rect.center().y), Align2::LEFT_CENTER, num, FontId::monospace(10.5), if current { theme::black() } else { theme::text_faint() });
                        p.text(pos2(rect.left() + 40.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(12.0), col);
                        if resp.clicked() && !current {
                            jump = Some(target);
                        }
                    }
                });
            ui.add_space(4.0);
            ui.add(
                Label::new(RichText::new("Click any step to jump back or forward. Up to 60 steps are kept.")
                    .size(11.0)
                    .color(theme::text_faint()))
                .wrap(),
            );
        });
        if let Some(t) = jump {
            self.jump_history(t);
        }
    }

    fn color_card(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("COLOR").size(10.5).color(theme::text_faint()).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if text_chip(ui, "Reset").on_hover_text("Black foreground, white background  (D)").clicked() {
                        self.fg = [11, 11, 13];
                        self.bg = [255, 255, 255];
                    }
                    if text_chip(ui, "Swap").on_hover_text("Swap foreground and background  (X)").clicked() {
                        std::mem::swap(&mut self.fg, &mut self.bg);
                    }
                });
            });
            ui.add_space(6.0);
            let slot = self.color_slot.unwrap_or(ColorSlot::Fg);
            let fg = self.fg;
            let bg = self.bg;
            ui.horizontal(|ui| {
                if swatch_circle(ui, fg, 40.0, slot == ColorSlot::Fg, "Foreground color — click, then pick from the palette below").clicked() {
                    self.color_slot = Some(ColorSlot::Fg);
                }
                ui.add_space(6.0);
                if swatch_circle(ui, bg, 40.0, slot == ColorSlot::Bg, "Background color — click, then pick from the palette below").clicked() {
                    self.color_slot = Some(ColorSlot::Bg);
                }
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(if slot == ColorSlot::Fg { "Foreground" } else { "Background" })
                            .size(12.5)
                            .color(theme::text()),
                    );
                    let c = if slot == ColorSlot::Fg { fg } else { bg };
                    ui.label(
                        RichText::new(crate::app::ui_color_hex(Color32::from_rgb(c[0], c[1], c[2])))
                            .size(11.5)
                            .color(theme::text_faint())
                            .monospace(),
                    );
                });
            });
            ui.add_space(6.0);
            // 11-step monochrome ramp
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
            let sw = 20.0;
            let gap = ((rect.width() - 11.0 * sw) / 10.0).max(0.0);
            let painter = ui.painter().clone();
            for (i, v) in GRAYS.iter().enumerate() {
                let c = pos2(rect.left() + sw * 0.5 + i as f32 * (sw + gap), rect.center().y);
                let r = Rect::from_center_size(c, Vec2::splat(sw));
                let resp = ui.interact(r, ui.id().with(("gray", i)), Sense::click());
                painter.circle_filled(c, 8.5, Color32::from_rgb(*v, *v, *v));
                let stroke = if resp.hovered() {
                    Stroke::new(2.0_f32, theme::white())
                } else {
                    Stroke::new(1.0_f32, theme::swatch_ring())
                };
                painter.circle_stroke(c, 8.5, stroke);
                if resp.clicked() {
                    match slot {
                        ColorSlot::Fg => self.fg = [*v, *v, *v],
                        ColorSlot::Bg => self.bg = [*v, *v, *v],
                    }
                }
            }
            ui.add_space(4.0);
            ui.add(
                Label::new(
                    RichText::new("X swaps the colors, D resets them. Brush, shapes, text and bucket use the foreground.")
                        .size(11.0)
                        .color(theme::text_faint()),
                )
                .wrap(),
            );
        });
    }

    fn layers_card(&mut self, ui: &mut Ui) {
        let mut act: Option<LayerAct> = None;
        let mut ren = self.rename.take();
        let mut commit_rename: Option<(u64, String)> = None;
        let mut cancel_rename = false;

        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("LAYERS").size(10.5).color(theme::text_faint()).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, Icon::Trash, 26.0, false, "Delete layer").clicked() {
                        act = Some(LayerAct::Del);
                    }
                    if icon_button(ui, Icon::ArrowDown, 26.0, false, "Send layer backward").clicked() {
                        act = Some(LayerAct::Down);
                    }
                    if icon_button(ui, Icon::ArrowUp, 26.0, false, "Bring layer forward").clicked() {
                        act = Some(LayerAct::Up);
                    }
                    if icon_button(ui, Icon::Duplicate, 26.0, false, "Duplicate layer").clicked() {
                        act = Some(LayerAct::Dup);
                    }
                    if icon_button(ui, Icon::Plus, 26.0, false, "New empty layer").clicked() {
                        act = Some(LayerAct::Add);
                    }
                });
            });
            ui.add_space(6.0);

            let n = self.doc.state.layers.len();
            let active_idx = self.doc.state.active.min(n - 1);
            let cur_blend = self.doc.state.layers[active_idx].blend;
            let mut chosen: Option<BlendMode> = None;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Blend").size(12.0).color(theme::text_dim()));
                ComboBox::from_id_salt("blend-combo")
                    .selected_text(RichText::new(cur_blend.label()).color(theme::text()))
                    .width(112.0)
                    .height(330.0)
                    .show_ui(ui, |ui| {
                        for m in BlendMode::ALL {
                            if ui.selectable_label(m == cur_blend, m.label()).clicked() {
                                chosen = Some(m);
                            }
                        }
                    });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if text_chip(ui, "Merge down").on_hover_text("Merge this layer into the one below").clicked() {
                        act = Some(LayerAct::Merge);
                    }
                });
            });
            if let Some(m) = chosen {
                self.set_blend(m);
            }

            ui.add_space(2.0);
            let mut opacity = self.doc.state.layers[active_idx].opacity;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Opacity").size(12.0).color(theme::text_dim()));
                let resp = ui.add(Slider::new(&mut opacity, 0.0..=1.0).show_value(false).trailing_fill(true));
                ui.add_sized(
                    [40.0, 18.0],
                    Label::new(
                        RichText::new(format!("{:.0}%", opacity * 100.0))
                            .size(11.5)
                            .color(theme::text())
                            .monospace(),
                    ),
                );
                if resp.changed() {
                    if self.layer_edit.is_none() {
                        self.layer_edit = Some(self.doc.snapshot());
                    }
                    let idx = self.doc.state.active;
                    self.doc.state.layers[idx].opacity = opacity;
                    self.doc.dirty = true;
                    self.cache_rev += 1;
                    self.thumbs_rev += 1;
                    if !resp.is_pointer_button_down_on() {
                        self.finish_layer_edit();
                    }
                }
                if resp.drag_stopped() {
                    self.finish_layer_edit();
                }
            });

            ui.add_space(6.0);
            let mut toggle_idx: Option<usize> = None;
            let mut select_idx: Option<usize> = None;
            let list_h = (n as f32 * 53.0 - 5.0).clamp(48.0, 238.0);

            ScrollArea::vertical()
                .max_height(list_h)
                .auto_shrink([false, false])
                .id_salt("layers-scroll")
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.set_width(ui.available_width());
                    for idx in (0..n).rev() {
                        let layer_id = self.doc.state.layers[idx].id;
                        let layer_name = self.doc.state.layers[idx].name.clone();
                        let visible = self.doc.state.layers[idx].visible;
                        let layer_opacity = self.doc.state.layers[idx].opacity;
                        let layer_blend = self.doc.state.layers[idx].blend;
                        let selected = idx == self.doc.state.active;
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
                        let painter = ui.painter().clone();
                        let hov = resp.hovered();
                        if selected {
                            painter.rect_filled(rect, 12.0, theme::card_hi());
                            painter.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, theme::line_hi()), StrokeKind::Inside);
                        } else if hov {
                            painter.rect_filled(rect, 12.0, theme::hover());
                        }

                        // visibility toggle
                        let eye_rect = Rect::from_center_size(pos2(rect.left() + 19.0, rect.center().y), Vec2::splat(24.0));
                        let eye_resp = ui.interact(eye_rect, ui.id().with(("eye", layer_id)), Sense::click());
                        if eye_resp.hovered() {
                            painter.rect_filled(eye_rect, 7.0, theme::hover());
                        }
                        paint_icon(
                            &painter,
                            eye_rect.shrink(4.5),
                            if visible { Icon::Eye } else { Icon::EyeOff },
                            if visible { theme::text() } else { theme::text_faint() },
                            1.5,
                        );
                        if eye_resp.clicked() {
                            toggle_idx = Some(idx);
                        }

                        // thumbnail
                        let th_rect = Rect::from_min_size(pos2(rect.left() + 36.0, rect.top() + 5.0), vec2(52.0, 38.0));
                        painter.rect_filled(th_rect, 7.0, theme::thumb_bg());
                        if let Some(tex) = self.thumbs.get(&layer_id) {
                            painter.image(
                                tex.id(),
                                th_rect,
                                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                if visible { Color32::WHITE } else { Color32::from_white_alpha(80) },
                            );
                        }
                        painter.rect_stroke(th_rect, 7.0, Stroke::new(1.0_f32, theme::swatch_ring()), StrokeKind::Inside);

                        let text_x = th_rect.right() + 10.0;
                        let text_w = (rect.right() - text_x - 8.0).max(24.0);
                        let renaming_this = ren.as_ref().map(|(rid, _)| *rid == layer_id).unwrap_or(false);
                        if renaming_this {
                            if let Some((_, text)) = ren.as_mut() {
                                let te_rect = Rect::from_min_size(pos2(text_x - 6.0, rect.top() + 9.0), vec2(text_w + 6.0, 28.0));
                                let te = ui.put(
                                    te_rect,
                                    TextEdit::singleline(text)
                                        .font(FontId::proportional(12.5))
                                        .margin(Margin::symmetric(8, 5)),
                                );
                                if !te.has_focus() {
                                    te.request_focus();
                                }
                                if te.lost_focus() {
                                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                                        cancel_rename = true;
                                    } else {
                                        commit_rename = Some((layer_id, text.clone()));
                                    }
                                } else if te.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                    commit_rename = Some((layer_id, text.clone()));
                                }
                            }
                        } else {
                            let mut name = layer_name.clone();
                            if name.chars().count() > 20 {
                                name = name.chars().take(19).collect::<String>() + "…";
                            }
                            painter.text(
                                pos2(text_x, rect.top() + 17.0),
                                Align2::LEFT_CENTER,
                                name,
                                FontId::proportional(12.5),
                                if visible { theme::text() } else { theme::text_faint() },
                            );
                            let sub = format!("{:.0}% · {}", (layer_opacity * 100.0).round(), layer_blend.label());
                            painter.text(
                                pos2(text_x, rect.top() + 33.0),
                                Align2::LEFT_CENTER,
                                sub,
                                FontId::proportional(10.5),
                                theme::text_faint(),
                            );
                            if resp.double_clicked() {
                                ren = Some((layer_id, layer_name.clone()));
                            } else if resp.clicked() {
                                select_idx = Some(idx);
                            }
                        }
                    }
                });

            if let Some(i) = toggle_idx {
                self.toggle_visibility(i);
            }
            if let Some(i) = select_idx {
                self.doc.state.active = i.min(self.doc.state.layers.len() - 1);
            }
            ui.add_space(2.0);
            ui.add(
                Label::new(
                    RichText::new("Double-click a name to rename it. The top row is drawn on top.")
                        .size(11.0)
                        .color(theme::text_faint()),
                )
                .wrap(),
            );
        });

        if let Some((id, name)) = commit_rename {
            ren = None;
            self.apply_rename(id, name);
        } else if cancel_rename {
            ren = None;
        }
        self.rename = ren;

        match act {
            Some(LayerAct::Add) => self.add_layer(),
            Some(LayerAct::Dup) => self.duplicate_layer(),
            Some(LayerAct::Del) => self.delete_layer(),
            Some(LayerAct::Up) => self.move_layer(1),
            Some(LayerAct::Down) => self.move_layer(-1),
            Some(LayerAct::Merge) => self.merge_down(),
            None => {}
        }
    }

    // ----- menus -----------------------------------------------------------

    pub(crate) fn menu_chip(&mut self, ui: &mut Ui, id: MenuId, label: &str) {
        let open = self.menu == Some(id);
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), FontId::proportional(13.0), Color32::WHITE);
        let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 22.0, 28.0), Sense::click());
        let hovered = resp.hovered();
        if open {
            ui.painter().rect_filled(rect, 9.0, theme::card_hi());
        } else if hovered {
            ui.painter().rect_filled(rect, 9.0, theme::menu_hover());
        }
        let col = if open || hovered { theme::white() } else { theme::text_dim() };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.0), col);
        let anchor = pos2(rect.left() - 4.0, rect.bottom() + 8.0);
        if resp.clicked() {
            // A press over this chip while another menu was open already switched
            // to it (see below) and stamped menu_opened_at; this click must then
            // keep the menu open rather than toggle it shut.
            if open && self.now > self.menu_opened_at + 0.001 {
                self.menu = None;
            } else {
                self.menu = Some(id);
                self.menu_opened_at = self.now;
                self.menu_anchor = anchor;
            }
        } else if hovered && self.menu.is_some() && !open && ui.input(|i| i.pointer.any_down()) {
            self.menu = Some(id);
            self.menu_opened_at = self.now;
            self.menu_anchor = anchor;
        }
    }

    pub(crate) fn menu_overlay(&mut self, ctx: &Context) {
        let Some(menu) = self.menu else { return };
        let anchor = self.menu_anchor;
        let mut act: Option<Act> = None;
        let has_sel = self.doc.state.selection.is_some();
        let crop_ok = matches!(&self.doc.state.selection, Some(s) if !s.is_full());
        let multi_layer = self.doc.state.layers.len() > 1;
        let active = self.doc.state.active;
        let layer_count = self.doc.state.layers.len();
        let undo_label = self.history.undo_label().map(|s| format!("Undo {s}")).unwrap_or_else(|| "Undo".into());
        let redo_label = self.history.redo_label().map(|s| format!("Redo {s}")).unwrap_or_else(|| "Redo".into());
        let can_undo = self.history.can_undo();
        let can_redo = self.history.can_redo();

        let area = egui::Area::new(Id::new("sable-menu"))
            .order(Order::Foreground)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(theme::card_hi())
                    .stroke(Stroke::new(1.0_f32, theme::line_hi()))
                    .corner_radius(14)
                    .inner_margin(Margin::same(6))
                    .shadow(ctx.style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(272.0);
                        ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
                        let hit = |r: Response, a: Act, act: &mut Option<Act>| {
                            if r.clicked() {
                                *act = Some(a);
                            }
                        };
                        match menu {
                            MenuId::File => {
                                hit(menu_item(ui, Some(Icon::New), "New Image…", "Ctrl+N", true), Act::New, &mut act);
                                hit(menu_item(ui, Some(Icon::Open), "Open…", "Ctrl+O", true), Act::Open, &mut act);
                                menu_sep(ui);
                                hit(menu_item(ui, Some(Icon::Save), "Save Project", "Ctrl+S", true), Act::Save, &mut act);
                                hit(menu_item(ui, Some(Icon::Save), "Save Project As…", "Ctrl+Shift+S", true), Act::SaveAs, &mut act);
                                hit(menu_item(ui, Some(Icon::Export), "Export Image…", "Ctrl+Shift+E", true), Act::Export, &mut act);
                                hit(menu_item(ui, None, "Export Animated GIF…", "", true), Act::ExportGif, &mut act);
                                hit(menu_item(ui, None, "Export PNG Sequence…", "", true), Act::ExportSequence, &mut act);
                            }
                            MenuId::Edit => {
                                hit(menu_item(ui, Some(Icon::Undo), &undo_label, "Ctrl+Z", can_undo), Act::Undo, &mut act);
                                hit(menu_item(ui, Some(Icon::Redo), &redo_label, "Ctrl+Shift+Z", can_redo), Act::Redo, &mut act);
                                menu_sep(ui);
                                hit(menu_item(ui, None, "Cut", "Ctrl+X", true), Act::Cut, &mut act);
                                hit(menu_item(ui, None, "Copy", "Ctrl+C", true), Act::Copy, &mut act);
                                hit(menu_item(ui, None, "Paste as New Layer", "Ctrl+V", true), Act::Paste, &mut act);
                                menu_sep(ui);
                                hit(menu_item(ui, None, "Select All", "Ctrl+A", true), Act::SelectAll, &mut act);
                                hit(menu_item(ui, None, "Deselect", "Ctrl+D", has_sel), Act::Deselect, &mut act);
                                hit(menu_item(ui, None, "Invert Selection", "Ctrl+Shift+I", true), Act::InvertSel, &mut act);
                                hit(menu_item(ui, Some(Icon::Trash), "Clear Selection Contents", "Delete", has_sel), Act::ClearSelection, &mut act);
                                menu_sep(ui);
                                hit(menu_item(ui, None, "Fill with Foreground", "Alt+Del", true), Act::FillFg, &mut act);
                                hit(menu_item(ui, None, "Fill with Background", "Ctrl+Del", true), Act::FillBg, &mut act);
                                hit(menu_item(ui, None, "Stroke Selection…", "Ctrl+Shift+Enter", has_sel), Act::StrokeSel, &mut act);
                                menu_sep(ui);
                                hit(menu_item(ui, None, "Free Transform…", "Ctrl+T", true), Act::FreeTransform, &mut act);
                            }
                            MenuId::Image => {
                                hit(menu_item(ui, None, "Desaturate", "", true), Act::Desaturate, &mut act);
                                hit(menu_item(ui, None, "Invert", "", true), Act::InvertFilter, &mut act);
                                hit(menu_item(ui, None, "Auto Contrast", "", true), Act::Filter(FilterKind::AutoContrast), &mut act);
                                menu_sep(ui);
                                hit(menu_item(ui, None, "Levels…", "", true), Act::Filter(FilterKind::levels()), &mut act);
                                hit(menu_item(ui, None, "Curves…", "", true), Act::Filter(FilterKind::curves()), &mut act);
                                hit(menu_item(ui, None, "Hue / Saturation…", "", true), Act::Filter(FilterKind::hue_saturation()), &mut act);
                                hit(menu_item(ui, None, "Brightness & Contrast…", "", true), Act::Filter(FilterKind::brightness_contrast()), &mut act);
                                hit(menu_item(ui, None, "Exposure…", "", true), Act::Filter(FilterKind::exposure()), &mut act);
                                hit(menu_item(ui, None, "Vibrance…", "", true), Act::Filter(FilterKind::vibrance()), &mut act);
                                hit(menu_item(ui, None, "Color Balance…", "", true), Act::Filter(FilterKind::color_balance()), &mut act);
                                menu_sep(ui);
                                hit(menu_item(ui, None, "Crop to Selection", "", crop_ok), Act::CropToSel, &mut act);
                                hit(menu_item(ui, None, "Image Size…", "", true), Act::ResizeImage, &mut act);
                                hit(menu_item(ui, None, "Canvas Size…", "", true), Act::CanvasSize, &mut act);
                                hit(menu_item(ui, None, "Flatten Image", "", multi_layer), Act::Flatten, &mut act);
                                menu_sep(ui);
                                hit(menu_item(ui, None, "Flip Canvas Horizontal", "", true), Act::FlipCanvasH, &mut act);
                                hit(menu_item(ui, None, "Flip Canvas Vertical", "", true), Act::FlipCanvasV, &mut act);
                                hit(menu_item(ui, None, "Rotate 90° Clockwise", "", true), Act::RotateCW, &mut act);
                                hit(menu_item(ui, None, "Rotate 90° Counter-clockwise", "", true), Act::RotateCCW, &mut act);
                            }
                            MenuId::Filter => {
                                hit(menu_item(ui, None, "Gaussian Blur…", "", true), Act::Filter(FilterKind::blur()), &mut act);
                                hit(menu_item(ui, None, "Unsharp Mask (Sharpen)…", "", true), Act::Filter(FilterKind::sharpen()), &mut act);
                                hit(menu_item(ui, None, "Add Noise…", "", true), Act::Filter(FilterKind::noise()), &mut act);
                                hit(menu_item(ui, None, "Motion Blur…", "", true), Act::Filter(FilterKind::motion_blur()), &mut act);
                                hit(menu_item(ui, None, "Radial Blur (Zoom)…", "", true), Act::Filter(FilterKind::radial_blur()), &mut act);
                                hit(menu_item(ui, None, "Twirl…", "", true), Act::Filter(FilterKind::twirl()), &mut act);
                                hit(menu_item(ui, None, "Ripple…", "", true), Act::Filter(FilterKind::ripple()), &mut act);
                                menu_sep(ui);
                                hit(menu_item(ui, None, "High Pass…", "", true), Act::Filter(FilterKind::high_pass()), &mut act);
                                hit(menu_item(ui, None, "Emboss", "", true), Act::Filter(FilterKind::Emboss), &mut act);
                                hit(menu_item(ui, None, "Find Edges", "", true), Act::Filter(FilterKind::FindEdges), &mut act);
                                hit(menu_item(ui, None, "Vignette…", "", true), Act::Filter(FilterKind::vignette()), &mut act);
                                hit(menu_item(ui, None, "Pixelate…", "", true), Act::Filter(FilterKind::pixelate()), &mut act);
                                hit(menu_item(ui, None, "Threshold…", "", true), Act::Filter(FilterKind::threshold()), &mut act);
                                hit(menu_item(ui, None, "Posterize…", "", true), Act::Filter(FilterKind::posterize()), &mut act);
                            }
                            MenuId::Layer => {
                                hit(menu_item(ui, Some(Icon::Plus), "New Layer", "", true), Act::AddLayer, &mut act);
                                hit(menu_item(ui, Some(Icon::Duplicate), "Duplicate Layer", "", true), Act::DupLayer, &mut act);
                                hit(menu_item(ui, Some(Icon::Trash), "Delete Layer", "", layer_count > 1), Act::DelLayer, &mut act);
                                hit(menu_item(ui, Some(Icon::MergeDown), "Merge Down", "", active > 0), Act::MergeDown, &mut act);
                                hit(menu_item(ui, None, "Merge Visible", "", layer_count > 1), Act::MergeVisible, &mut act);
                                menu_sep(ui);
                                hit(menu_item(ui, Some(Icon::ArrowUp), "Bring Layer Forward", "", active + 1 < layer_count), Act::LayerUp, &mut act);
                                hit(menu_item(ui, Some(Icon::ArrowDown), "Send Layer Backward", "", active > 0), Act::LayerDown, &mut act);
                                menu_sep(ui);
                                hit(menu_item(ui, None, "Flip Layer Horizontal", "", true), Act::FlipLayerH, &mut act);
                                hit(menu_item(ui, None, "Flip Layer Vertical", "", true), Act::FlipLayerV, &mut act);
                            }
                            MenuId::View => {
                                hit(menu_item(ui, Some(Icon::ZoomIn), "Zoom In", "Ctrl+=", true), Act::ZoomIn, &mut act);
                                hit(menu_item(ui, Some(Icon::ZoomOut), "Zoom Out", "Ctrl+-", true), Act::ZoomOut, &mut act);
                                hit(menu_item(ui, Some(Icon::Fit), "Fit to Window", "Ctrl+0", true), Act::Fit, &mut act);
                                hit(menu_item(ui, None, "Actual Size (100%)", "Ctrl+1", true), Act::Actual, &mut act);
                                menu_sep(ui);
                                hit(
                                    menu_item(
                                        ui,
                                        if self.show_grid { Some(Icon::Check) } else { None },
                                        "Show Guides (thirds)",
                                        "",
                                        true,
                                    ),
                                    Act::ToggleGrid,
                                    &mut act,
                                );
                                hit(
                                    menu_item(
                                        ui,
                                        if self.show_timeline { Some(Icon::Check) } else { None },
                                        "Show Timeline",
                                        "",
                                        true,
                                    ),
                                    Act::ToggleTimeline,
                                    &mut act,
                                );
                                menu_sep(ui);
                                hit(
                                    menu_item(
                                        ui,
                                        Some(if self.playing { Icon::Pause } else { Icon::Play }),
                                        if self.playing { "Pause Animation" } else { "Play Animation" },
                                        "",
                                        self.doc.frames.len() > 1,
                                    ),
                                    Act::TogglePlayback,
                                    &mut act,
                                );
                                hit(
                                    menu_item(
                                        ui,
                                        if self.onion { Some(Icon::Check) } else { None },
                                        "Onion Skin",
                                        "",
                                        true,
                                    ),
                                    Act::ToggleOnion,
                                    &mut act,
                                );
                                menu_sep(ui);
                                let cur = theme::current();
                                hit(
                                    menu_item(ui, if cur == theme::Theme::Dark { Some(Icon::Check) } else { None }, "Dark Appearance", "", true),
                                    Act::SetTheme(theme::Theme::Dark),
                                    &mut act,
                                );
                                hit(
                                    menu_item(ui, if cur == theme::Theme::Light { Some(Icon::Check) } else { None }, "Light Appearance", "", true),
                                    Act::SetTheme(theme::Theme::Light),
                                    &mut act,
                                );
                            }
                        }
                    })
            });

        let clicked_outside = ctx.input(|i| i.pointer.any_click()) && !area.response.contains_pointer();
        if let Some(a) = act {
            self.menu = None;
            self.run_action(ctx, a);
        } else if clicked_outside && self.now > self.menu_opened_at + 0.001 {
            self.menu = None;
        }
    }

    fn run_action(&mut self, ctx: &Context, act: Act) {
        match act {
            Act::New => self.confirm_if_dirty(Pending::New),
            Act::Open => self.confirm_if_dirty(Pending::Open),
            Act::Save => {
                self.save_project();
            }
            Act::SaveAs => {
                self.save_project_as();
            }
            Act::Export => self.export_dialog(),
            Act::ExportGif => self.export_gif_dialog(),
            Act::ExportSequence => self.export_sequence_dialog(),
            Act::Undo => self.undo(),
            Act::Redo => self.redo(),
            Act::Cut => self.cut_selection(),
            Act::Copy => self.copy_selection(),
            Act::Paste => self.paste_clipboard(),
            Act::SelectAll => self.select_all(),
            Act::Deselect => self.deselect(),
            Act::InvertSel => self.invert_selection(),
            Act::ClearSelection => self.clear_selected("Clear"),
            Act::FillFg => self.fill_selected(self.fg, "Fill"),
            Act::FillBg => self.fill_selected(self.bg, "Fill"),
            Act::StrokeSel => self.open_stroke_dialog(),
            Act::FreeTransform => self.open_transform_dialog(),
            Act::CanvasSize => self.open_canvas_dialog(),
            Act::MergeVisible => self.merge_visible(),
            Act::Desaturate => self.apply_instant_filter(FilterKind::Desaturate),
            Act::InvertFilter => self.apply_instant_filter(FilterKind::Invert),
            Act::Filter(kind) => self.open_filter_dialog(kind),
            Act::CropToSel => self.crop_to_selection(),
            Act::ResizeImage => self.open_resize_dialog(),
            Act::Flatten => self.flatten_image(),
            Act::FlipCanvasH => self.flip_canvas(true),
            Act::FlipCanvasV => self.flip_canvas(false),
            Act::RotateCW => self.rotate_canvas(true),
            Act::RotateCCW => self.rotate_canvas(false),
            Act::AddLayer => self.add_layer(),
            Act::DupLayer => self.duplicate_layer(),
            Act::DelLayer => self.delete_layer(),
            Act::MergeDown => self.merge_down(),
            Act::LayerUp => self.move_layer(1),
            Act::LayerDown => self.move_layer(-1),
            Act::FlipLayerH => self.flip_layer(true),
            Act::FlipLayerV => self.flip_layer(false),
            Act::ZoomIn => self.zoom_step(1.25),
            Act::ZoomOut => self.zoom_step(0.8),
            Act::Fit => self.fit_view(),
            Act::Actual => {
                self.set_zoom(1.0);
                self.pan = Vec2::ZERO;
            }
            Act::ToggleGrid => {
                self.show_grid = !self.show_grid;
                let _ = ctx;
            }
            Act::ToggleOnion => self.toggle_onion(),
            Act::ToggleTimeline => self.toggle_timeline(),
            Act::TogglePlayback => self.toggle_playback(),
            Act::PrevFrame => self.step_frame(-1),
            Act::NextFrame => self.step_frame(1),
            Act::NewFrame => self.add_frame(false),
            Act::DupFrame => self.duplicate_frame(),
            Act::DelFrame => self.delete_frame(),
            Act::SetTheme(t) => {
                theme::set(t);
                theme::save(t);
                self.set_status(&format!("{} appearance", t.label()));
            }
        }
    }

    // ----- dialogs ---------------------------------------------------------

    pub(crate) fn dialog_overlay(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let screen = ctx.screen_rect();
        let mut outcome: Option<Outcome> = None;
        let mut preview_changed = false;

        // Dimmed click-blocking backdrop.
        egui::Area::new(Id::new("sable-dialog-backdrop"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
                ui.painter().rect_filled(rect, 0.0, theme::backdrop());
            });

        let is_confirm = matches!(dialog, Dialog::Confirm { .. });
        egui::Area::new(Id::new("sable-dialog"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                Frame::new()
                    .fill(theme::dialog_bg())
                    .stroke(Stroke::new(1.0_f32, theme::line_hi()))
                    .corner_radius(18)
                    .inner_margin(Margin::same(24))
                    .shadow(egui::Shadow {
                        offset: [0, 18],
                        blur: 48,
                        spread: 0,
                        color: Color32::from_black_alpha(if theme::is_light() { 54 } else { 170 }),
                    })
                    .show(ui, |ui| {
                        ui.set_width(396.0);
                        match &mut dialog {
                            Dialog::New { width, height, transparent } => {
                                dialog_title(ui, "New Image", "Create a blank canvas to work on.");
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        field_caption(ui, "WIDTH");
                                        ui.add_sized(
                                            [118.0, 30.0],
                                            DragValue::new(width).range(1..=MAX_DIM).speed(1.0).suffix(" px"),
                                        );
                                    });
                                    ui.add_space(10.0);
                                    ui.vertical(|ui| {
                                        field_caption(ui, "HEIGHT");
                                        ui.add_sized(
                                            [118.0, 30.0],
                                            DragValue::new(height).range(1..=MAX_DIM).speed(1.0).suffix(" px"),
                                        );
                                    });
                                });
                                ui.add_space(8.0);
                                field_caption(ui, "PRESETS");
                                ui.horizontal(|ui| {
                                    if text_chip(ui, "1280 × 800").clicked() {
                                        *width = 1280;
                                        *height = 800;
                                    }
                                    if text_chip(ui, "1920 × 1080").clicked() {
                                        *width = 1920;
                                        *height = 1080;
                                    }
                                    if text_chip(ui, "1080 × 1080").clicked() {
                                        *width = 1080;
                                        *height = 1080;
                                    }
                                });
                                ui.add_space(8.0);
                                field_caption(ui, "BACKGROUND");
                                let mut bg = if *transparent { 1usize } else { 0usize };
                                if segmented(ui, &["White", "Transparent"], &mut bg) {
                                    *transparent = bg == 1;
                                }
                                ui.add_space(6.0);
                                ui.add(
                                    Label::new(
                                        RichText::new("Up to 8192 px per side. Everything you create stays monochrome.")
                                            .size(11.5)
                                            .color(theme::text_faint()),
                                    )
                                    .wrap(),
                                );
                                if let Some(ok) = dialog_buttons(ui, "Cancel", "Create", true) {
                                    outcome = Some(if ok { Outcome::Apply } else { Outcome::Cancel });
                                }
                            }
                            Dialog::Resize { width, height, keep, orig_w, orig_h, .. } => {
                                dialog_title(ui, "Image Size", "Resize the canvas and every layer. Uses smooth Lanczos resampling.");
                                let prev_w = *width;
                                let prev_h = *height;
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        field_caption(ui, "WIDTH");
                                        ui.add_sized(
                                            [118.0, 30.0],
                                            DragValue::new(width).range(1..=MAX_DIM).speed(1.0).suffix(" px"),
                                        );
                                    });
                                    ui.add_space(10.0);
                                    ui.vertical(|ui| {
                                        field_caption(ui, "HEIGHT");
                                        ui.add_sized(
                                            [118.0, 30.0],
                                            DragValue::new(height).range(1..=MAX_DIM).speed(1.0).suffix(" px"),
                                        );
                                    });
                                });
                                if *keep {
                                    if *width != prev_w {
                                        *height = ((*width as f32) * (*orig_h as f32 / *orig_w as f32))
                                            .round()
                                            .clamp(1.0, MAX_DIM as f32) as u32;
                                    } else if *height != prev_h {
                                        *width = ((*height as f32) * (*orig_w as f32 / *orig_h as f32))
                                            .round()
                                            .clamp(1.0, MAX_DIM as f32) as u32;
                                    }
                                }
                                ui.add_space(10.0);
                                ui.checkbox(keep, RichText::new("Keep proportions").size(12.5).color(theme::text()));
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(format!("Current size: {orig_w} × {orig_h} px"))
                                        .size(11.5)
                                        .color(theme::text_faint()),
                                );
                                if let Some(ok) = dialog_buttons(ui, "Cancel", "Resize", true) {
                                    outcome = Some(if ok { Outcome::Apply } else { Outcome::Cancel });
                                }
                            }
                            Dialog::Filter { kind, before, layer_id } => {
                                let title = kind.title().to_string();
                                let layer_name = before
                                    .state
                                    .layer_index(*layer_id)
                                    .map(|i| before.state.layers[i].name.clone())
                                    .unwrap_or_else(|| "layer".into());
                                dialog_title(ui, &title, &format!("Live preview on layer “{layer_name}”. Nothing is final until you click Apply."));
                                ui.add_space(2.0);
                                match kind {
                                    FilterKind::BrightnessContrast { brightness, contrast } => {
                                        preview_changed |= param_slider(ui, "Brightness", brightness, -100.0..=100.0, |v| format!("{v:+.0}"));
                                        preview_changed |= param_slider(ui, "Contrast", contrast, -100.0..=100.0, |v| format!("{v:+.0}"));
                                    }
                                    FilterKind::Blur { radius } => {
                                        preview_changed |= param_slider(ui, "Radius", radius, 0.0..=40.0, |v| format!("{v:.1} px"));
                                    }
                                    FilterKind::Sharpen { amount } => {
                                        preview_changed |= param_slider(ui, "Amount", amount, 0.0..=250.0, |v| format!("{v:.0}%"));
                                    }
                                    FilterKind::Noise { amount } => {
                                        preview_changed |= param_slider(ui, "Amount", amount, 0.0..=100.0, |v| format!("{v:.0}"));
                                    }
                                    FilterKind::Vignette { strength } => {
                                        preview_changed |= param_slider(ui, "Strength", strength, 0.0..=100.0, |v| format!("{v:.0}"));
                                    }
                                    FilterKind::Pixelate { size } => {
                                        let mut s = *size as f32;
                                        if param_slider(ui, "Cell size", &mut s, 2.0..=80.0, |v| format!("{v:.0} px")) {
                                            *size = s.round().max(2.0) as u32;
                                            preview_changed = true;
                                        }
                                    }
                                    FilterKind::Threshold { level } => {
                                        preview_changed |= param_slider(ui, "Level", level, 0.0..=255.0, |v| format!("{v:.0}"));
                                    }
                                    FilterKind::Posterize { levels } => {
                                        let mut s = *levels as f32;
                                        if param_slider(ui, "Levels", &mut s, 2.0..=16.0, |v| format!("{v:.0}")) {
                                            *levels = s.round().clamp(2.0, 16.0) as u32;
                                            preview_changed = true;
                                        }
                                    }
                                    FilterKind::Levels { in_black, gamma, in_white, out_black, out_white } => {
                                        if let Some(idx) = before.state.layer_index(*layer_id) {
                                            let hist = histogram_of(&before.state.layers[idx].pixels);
                                            hist_strip(ui, &hist, 0);
                                        }
                                        preview_changed |= param_slider(ui, "Input black", in_black, 0.0..=250.0, |v| format!("{v:.0}"));
                                        preview_changed |= param_slider(ui, "Gamma", gamma, 0.10..=5.0, |v| format!("{v:.2}"));
                                        preview_changed |= param_slider(ui, "Input white", in_white, 5.0..=255.0, |v| format!("{v:.0}"));
                                        preview_changed |= param_slider(ui, "Output black", out_black, 0.0..=255.0, |v| format!("{v:.0}"));
                                        preview_changed |= param_slider(ui, "Output white", out_white, 0.0..=255.0, |v| format!("{v:.0}"));
                                        if *in_white < *in_black + 1.0 {
                                            *in_white = *in_black + 1.0;
                                        }
                                        if ui.horizontal(|ui| {
                                            let mut r = false;
                                            if text_chip(ui, "Auto levels").on_hover_text("Stretch the histogram to full black / white").clicked() {
                                                if let Some(idx) = before.state.layer_index(*layer_id) {
                                                    let (lo, hi) = hist_range(&before.state.layers[idx].pixels);
                                                    *in_black = lo;
                                                    *in_white = hi.max(lo + 1.0);
                                                    *gamma = 1.0;
                                                    *out_black = 0.0;
                                                    *out_white = 255.0;
                                                    r = true;
                                                }
                                            }
                                            if text_chip(ui, "Reset").clicked() {
                                                *in_black = 0.0;
                                                *gamma = 1.0;
                                                *in_white = 255.0;
                                                *out_black = 0.0;
                                                *out_white = 255.0;
                                                r = true;
                                            }
                                            r
                                        }).inner {
                                            preview_changed = true;
                                        }
                                    }
                                    FilterKind::Curves { points } => {
                                        if let Some(idx) = before.state.layer_index(*layer_id) {
                                            let hist = histogram_of(&before.state.layers[idx].pixels);
                                            let (changed, reset) = curves_editor(ui, points, &hist);
                                            preview_changed |= changed;
                                            if reset {
                                                *points = vec![(0.0, 0.0), (255.0, 255.0)];
                                                preview_changed = true;
                                            }
                                        }
                                        ui.add_space(4.0);
                                        ui.label(RichText::new("Click to add a point, drag to bend the curve, double-click a point to remove it.").size(11.5).color(theme::text_faint()));
                                        if ui.horizontal(|ui| {
                                            let mut r = false;
                                            if text_chip(ui, "Brighten midtones").clicked() {
                                                *points = vec![(0.0, 0.0), (64.0, 88.0), (128.0, 165.0), (192.0, 218.0), (255.0, 255.0)];
                                                r = true;
                                            }
                                            if text_chip(ui, "Darken midtones").clicked() {
                                                *points = vec![(0.0, 0.0), (64.0, 40.0), (128.0, 92.0), (192.0, 160.0), (255.0, 255.0)];
                                                r = true;
                                            }
                                            if text_chip(ui, "S-curve").clicked() {
                                                *points = vec![(0.0, 0.0), (64.0, 46.0), (128.0, 128.0), (192.0, 212.0), (255.0, 255.0)];
                                                r = true;
                                            }
                                            if text_chip(ui, "Reset").clicked() {
                                                *points = vec![(0.0, 0.0), (255.0, 255.0)];
                                                r = true;
                                            }
                                            r
                                        }).inner {
                                            preview_changed = true;
                                        }
                                    }
                                    FilterKind::HueSaturation { hue, saturation, lightness } => {
                                        preview_changed |= param_slider(ui, "Hue", hue, -180.0..=180.0, |v| format!("{v:+.0}°"));
                                        preview_changed |= param_slider(ui, "Saturation", saturation, -100.0..=100.0, |v| format!("{v:+.0}"));
                                        preview_changed |= param_slider(ui, "Lightness", lightness, -100.0..=100.0, |v| format!("{v:+.0}"));
                                        if ui.horizontal(|ui| {
                                            if text_chip(ui, "Reset").clicked() {
                                                *hue = 0.0;
                                                *saturation = 0.0;
                                                *lightness = 0.0;
                                                true
                                            } else {
                                                false
                                            }
                                        }).inner {
                                            preview_changed = true;
                                        }
                                    }
                                    FilterKind::Exposure { exposure, offset } => {
                                        preview_changed |= param_slider(ui, "Exposure", exposure, -2.0..=2.0, |v| format!("{v:+.2} EV"));
                                        preview_changed |= param_slider(ui, "Offset", offset, -100.0..=100.0, |v| format!("{v:+.0}"));
                                        if ui.horizontal(|ui| {
                                            if text_chip(ui, "Reset").clicked() {
                                                *exposure = 0.0;
                                                *offset = 0.0;
                                                true
                                            } else {
                                                false
                                            }
                                        }).inner {
                                            preview_changed = true;
                                        }
                                    }
                                    FilterKind::Vibrance { vibrance, saturation } => {
                                        preview_changed |= param_slider(ui, "Vibrance", vibrance, -100.0..=100.0, |v| format!("{v:+.0}"));
                                        preview_changed |= param_slider(ui, "Saturation", saturation, -100.0..=100.0, |v| format!("{v:+.0}"));
                                        if ui.horizontal(|ui| {
                                            if text_chip(ui, "Reset").clicked() {
                                                *vibrance = 0.0;
                                                *saturation = 0.0;
                                                true
                                            } else {
                                                false
                                            }
                                        }).inner {
                                            preview_changed = true;
                                        }
                                    }
                                    FilterKind::ColorBalance { red, green, blue } => {
                                        preview_changed |= param_slider(ui, "Cyan / Red", red, -100.0..=100.0, |v| format!("{v:+.0}"));
                                        preview_changed |= param_slider(ui, "Magenta / Green", green, -100.0..=100.0, |v| format!("{v:+.0}"));
                                        preview_changed |= param_slider(ui, "Yellow / Blue", blue, -100.0..=100.0, |v| format!("{v:+.0}"));
                                        if ui.horizontal(|ui| {
                                            if text_chip(ui, "Reset").clicked() {
                                                *red = 0.0;
                                                *green = 0.0;
                                                *blue = 0.0;
                                                true
                                            } else {
                                                false
                                            }
                                        }).inner {
                                            preview_changed = true;
                                        }
                                    }
                                    FilterKind::MotionBlur { distance, angle } => {
                                        preview_changed |= param_slider(ui, "Distance", distance, 1.0..=100.0, |v| format!("{v:.0} px"));
                                        preview_changed |= param_slider(ui, "Angle", angle, -180.0..=180.0, |v| format!("{v:+.0}°"));
                                    }
                                    FilterKind::RadialBlur { amount } => {
                                        preview_changed |= param_slider(ui, "Amount", amount, 0.0..=100.0, |v| format!("{v:.0}%"));
                                    }
                                    FilterKind::Twirl { angle } => {
                                        preview_changed |= param_slider(ui, "Angle", angle, -360.0..=360.0, |v| format!("{v:+.0}°"));
                                    }
                                    FilterKind::Ripple { strength } => {
                                        preview_changed |= param_slider(ui, "Strength", strength, 0.0..=40.0, |v| format!("{v:.1} px"));
                                    }
                                    FilterKind::HighPass { radius } => {
                                        preview_changed |= param_slider(ui, "Radius", radius, 1.0..=40.0, |v| format!("{v:.0} px"));
                                    }
                                    _ => {}
                                }
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("Tip: make a selection first to limit a filter to that area. Undo restores the whole layer.")
                                        .size(11.5)
                                        .color(theme::text_faint()),
                                );
                                if let Some(ok) = dialog_buttons(ui, "Cancel", "Apply", true) {
                                    outcome = Some(if ok { Outcome::Apply } else { Outcome::Cancel });
                                }
                            }
                            Dialog::Transform { scale_x, scale_y, angle, offset_x, offset_y, .. } => {
                                dialog_title(ui, "Free Transform", "Scale, rotate and move the active layer around its centre. The preview updates live.");
                                preview_changed |= param_slider(ui, "Width", scale_x, 10.0..=400.0, |v| format!("{v:.0}%"));
                                preview_changed |= param_slider(ui, "Height", scale_y, 10.0..=400.0, |v| format!("{v:.0}%"));
                                preview_changed |= param_slider(ui, "Angle", angle, -180.0..=180.0, |v| format!("{v:+.0}°"));
                                preview_changed |= param_slider(ui, "Move X", offset_x, -2000.0..=2000.0, |v| format!("{v:+.0} px"));
                                preview_changed |= param_slider(ui, "Move Y", offset_y, -2000.0..=2000.0, |v| format!("{v:+.0} px"));
                                ui.add_space(4.0);
                                if ui.horizontal(|ui| {
                                    let mut r = false;
                                    if text_chip(ui, "Rotate 90° left").clicked() {
                                        *angle = (*angle - 90.0).rem_euclid(360.0);
                                        if *angle > 180.0 {
                                            *angle -= 360.0;
                                        }
                                        r = true;
                                    }
                                    if text_chip(ui, "Rotate 90° right").clicked() {
                                        *angle = (*angle + 90.0).rem_euclid(360.0);
                                        if *angle > 180.0 {
                                            *angle -= 360.0;
                                        }
                                        r = true;
                                    }
                                    if text_chip(ui, "Reset").clicked() {
                                        *scale_x = 100.0;
                                        *scale_y = 100.0;
                                        *angle = 0.0;
                                        *offset_x = 0.0;
                                        *offset_y = 0.0;
                                        r = true;
                                    }
                                    r
                                }).inner {
                                    preview_changed = true;
                                }
                                ui.add_space(4.0);
                                ui.label(RichText::new("Pixels that rotate or shrink past the layer edge become transparent; the layer is resampled smoothly.").size(11.5).color(theme::text_faint()));
                                if let Some(ok) = dialog_buttons(ui, "Cancel", "Apply", true) {
                                    outcome = Some(if ok { Outcome::Apply } else { Outcome::Cancel });
                                }
                            }
                            Dialog::Canvas { width, height, anchor, before } => {
                                dialog_title(ui, "Canvas Size", "Grow or crop the canvas. Layers keep their pixel size and are re-anchored.");
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        field_caption(ui, "WIDTH");
                                        ui.add_sized([118.0, 30.0], DragValue::new(width).range(1..=MAX_DIM).speed(1.0).suffix(" px"));
                                    });
                                    ui.add_space(10.0);
                                    ui.vertical(|ui| {
                                        field_caption(ui, "HEIGHT");
                                        ui.add_sized([118.0, 30.0], DragValue::new(height).range(1..=MAX_DIM).speed(1.0).suffix(" px"));
                                    });
                                });
                                if text_chip(ui, "Swap orientation").clicked() {
                                    std::mem::swap(width, height);
                                }
                                ui.add_space(8.0);
                                field_caption(ui, "ANCHOR");
                                ui.horizontal(|ui| {
                                    for ay in 0..3usize {
                                        for ax in 0..3usize {
                                            let idx = ay * 3 + ax;
                                            let (r, resp) = ui.allocate_exact_size(vec2(34.0, 30.0), Sense::click());
                                            let p = ui.painter();
                                            let on = *anchor == idx;
                                            if on {
                                                p.rect_filled(r, 9.0, theme::white());
                                            } else if resp.hovered() {
                                                p.rect_filled(r, 9.0, theme::hover());
                                            } else {
                                                p.rect_filled(r, 9.0, theme::inset());
                                            }
                                            let c = r.center();
                                            p.circle_filled(c, 3.2, if on { theme::black() } else if resp.hovered() { theme::white() } else { theme::text_dim() });
                                            if resp.clicked() {
                                                *anchor = idx;
                                            }
                                        }
                                        ui.add_space(3.0);
                                        if ay < 2 {
                                            // next row
                                        }
                                    }
                                });
                                ui.add_space(4.0);
                                ui.label(RichText::new(format!("Current canvas: {} × {} px", before.state.width, before.state.height)).size(11.5).color(theme::text_faint()));
                                if let Some(ok) = dialog_buttons(ui, "Cancel", "Apply", true) {
                                    outcome = Some(if ok { Outcome::Apply } else { Outcome::Cancel });
                                }
                            }
                            Dialog::Stroke { width, opacity, use_bg } => {
                                dialog_title(ui, "Stroke Selection", "Outline the current selection with a smooth, anti-aliased border.");
                                param_slider(ui, "Width", width, 1.0..=80.0, |v| format!("{v:.1} px"));
                                param_slider(ui, "Opacity", opacity, 0.05..=1.0, |v| format!("{:.0}%", v * 100.0));
                                ui.add_space(6.0);
                                field_caption(ui, "COLOR");
                                let mut slot = if *use_bg { 1usize } else { 0usize };
                                if segmented(ui, &["Foreground", "Background"], &mut slot) {
                                    *use_bg = slot == 1;
                                }
                                ui.add_space(8.0);
                                ui.label(RichText::new("The stroke is centred on the selection edge and works with rectangles, ellipses, lasso shapes and Magic Wand selections.").size(11.5).color(theme::text_faint()));
                                if let Some(ok) = dialog_buttons(ui, "Cancel", "Apply", true) {
                                    outcome = Some(if ok { Outcome::Apply } else { Outcome::Cancel });
                                }
                            }
                            Dialog::Confirm { pending } => {
                                let (title, subject) = match pending {
                                    Pending::New => ("New Image", "create a new image"),
                                    Pending::Open => ("Open Another File", "open another file"),
                                    Pending::Exit => ("Quit Sable", "quit Sable"),
                                };
                                dialog_title(
                                    ui,
                                    "Save changes?",
                                    &format!(
                                        "You're about to {subject}. Save your changes to “{}” first?",
                                        self.doc.title
                                    ),
                                );
                                let _ = title;
                                ui.add_space(14.0);
                                ui.horizontal(|ui| {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if pill_button(ui, "Save", BtnKind::Primary, true)
                                            .on_hover_text("Save the project, then continue")
                                            .clicked()
                                        {
                                            outcome = Some(Outcome::ConfirmSave);
                                        }
                                        ui.add_space(2.0);
                                        if pill_button(ui, "Don't Save", BtnKind::Secondary, true).clicked() {
                                            outcome = Some(Outcome::ConfirmDiscard);
                                        }
                                        ui.add_space(2.0);
                                        if pill_button(ui, "Cancel", BtnKind::Ghost, true).clicked() {
                                            outcome = Some(Outcome::Cancel);
                                        }
                                    });
                                });
                            }
                        }
                    });
            });

        // Keyboard: Esc cancels, Enter confirms the primary action.
        let (esc, enter) = ctx.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Enter)));
        if outcome.is_none() {
            if esc {
                outcome = Some(Outcome::Cancel);
            } else if enter && !ctx.wants_keyboard_input() {
                outcome = Some(if is_confirm { Outcome::ConfirmSave } else { Outcome::Apply });
            }
        }

        match outcome {
            None => {
                let is_transform = matches!(dialog, Dialog::Transform { .. });
                self.dialog = Some(dialog);
                if preview_changed {
                    if is_transform {
                        self.preview_transform();
                    } else {
                        self.preview_filter();
                    }
                }
            }
            Some(Outcome::Cancel) => match &dialog {
                Dialog::Filter { .. } => {
                    self.dialog = Some(dialog);
                    self.cancel_filter();
                    self.set_status("Filter cancelled");
                }
                Dialog::Transform { .. } => {
                    self.dialog = Some(dialog);
                    self.cancel_transform();
                    self.set_status("Transform cancelled");
                }
                _ => {
                    self.dialog = None;
                }
            },
            Some(Outcome::Apply) => match &dialog {
                Dialog::New { width, height, transparent } => {
                    let (w, h, t) = (*width, *height, *transparent);
                    self.dialog = None;
                    self.new_document(w.clamp(1, MAX_DIM), h.clamp(1, MAX_DIM), t);
                }
                Dialog::Resize { .. } => {
                    self.dialog = Some(dialog);
                    self.apply_resize();
                }
                Dialog::Filter { .. } => {
                    self.dialog = Some(dialog);
                    self.apply_filter();
                }
                Dialog::Transform { .. } => {
                    self.dialog = Some(dialog);
                    self.apply_transform();
                }
                Dialog::Canvas { .. } => {
                    self.dialog = Some(dialog);
                    self.apply_canvas_size();
                }
                Dialog::Stroke { .. } => {
                    self.dialog = Some(dialog);
                    self.apply_stroke();
                }
                Dialog::Confirm { .. } => {}
            },
            Some(Outcome::ConfirmSave) => {
                let pending = match &dialog {
                    Dialog::Confirm { pending } => *pending,
                    _ => Pending::Exit,
                };
                self.dialog = None;
                if self.save_project() {
                    self.perform_pending(pending);
                    if pending == Pending::Exit {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                } else {
                    // Save was cancelled or failed: back out of the action.
                }
            }
            Some(Outcome::ConfirmDiscard) => {
                let pending = match &dialog {
                    Dialog::Confirm { pending } => *pending,
                    _ => Pending::Exit,
                };
                self.dialog = None;
                self.doc.dirty = false;
                self.perform_pending(pending);
                if pending == Pending::Exit {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }
}

/// 256-bin luminance histogram of the opaque pixels in a layer.
fn histogram_of(img: &image::RgbaImage) -> [u32; 256] {
    let mut hist = [0u32; 256];
    for p in img.pixels() {
        if p.0[3] == 0 {
            continue;
        }
        let l = crate::filters::luma(p.0[0], p.0[1], p.0[2]);
        hist[l as usize] += 1;
    }
    hist
}

/// 0.5th and 99.5th percentile luminance, used by "Auto levels".
fn hist_range(img: &image::RgbaImage) -> (f32, f32) {
    let hist = histogram_of(img);
    let total: u32 = hist.iter().sum();
    if total == 0 {
        return (0.0, 255.0);
    }
    let low = (total as f32 * 0.005) as u32;
    let high = (total as f32 * 0.995) as u32;
    let mut acc = 0u32;
    let mut lo = 0usize;
    let mut hi = 255usize;
    for (i, c) in hist.iter().enumerate() {
        acc += *c;
        if acc >= low {
            lo = i;
            break;
        }
    }
    acc = 0;
    for (i, c) in hist.iter().enumerate() {
        acc += *c;
        if acc >= high {
            hi = i;
            break;
        }
    }
    if hi <= lo {
        hi = (lo + 1).min(255);
    }
    (lo as f32, hi as f32)
}

/// A compact histogram strip (log-ish scaled) drawn inside dialog cards.
fn hist_strip(ui: &mut Ui, hist: &[u32; 256], _channel: u8) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 10.0, theme::inset());
    p.rect_stroke(rect, 10.0, Stroke::new(1.0_f32, theme::line()), StrokeKind::Inside);
    let inner = rect.shrink2(vec2(6.0, 6.0));
    let max = hist.iter().copied().max().unwrap_or(1).max(1) as f32;
    for i in 0..256 {
        let v = hist[i] as f32;
        if v <= 0.0 {
            continue;
        }
        let h = ((v + 1.0).ln() / (max + 1.0).ln()).clamp(0.0, 1.0);
        let x0 = inner.left() + i as f32 / 256.0 * inner.width();
        let x1 = inner.left() + (i + 1) as f32 / 256.0 * inner.width();
        let r = Rect::from_min_max(pos2(x0, inner.bottom() - h * inner.height()), pos2(x1.max(x0 + 1.0), inner.bottom()));
        p.rect_filled(r, 0.0, theme::hist_fill());
    }
}

/// Interactive tone-curve editor. Returns `(curve_changed, reset_requested)`.
fn curves_editor(ui: &mut Ui, points: &mut Vec<(f32, f32)>, hist: &[u32; 256]) -> (bool, bool) {
    let w = ui.available_width().clamp(200.0, 400.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 250.0), Sense::click_and_drag());
    let p = ui.painter().clone();
    p.rect_filled(rect, 12.0, theme::inset());
    p.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, theme::line()), StrokeKind::Inside);
    let inner = rect.shrink(12.0);
    let to_scr = |x: f32, y: f32| pos2(inner.left() + x / 255.0 * inner.width(), inner.bottom() - y / 255.0 * inner.height());
    let to_val = |pos: Pos2| {
        (
            ((pos.x - inner.left()) / inner.width() * 255.0).clamp(0.0, 255.0),
            ((inner.bottom() - pos.y) / inner.height() * 255.0).clamp(0.0, 255.0),
        )
    };
    // Histogram behind the curve.
    let max = hist.iter().copied().max().unwrap_or(1).max(1) as f32;
    for i in 0..256 {
        let v = hist[i] as f32;
        if v <= 0.0 {
            continue;
        }
        let h = ((v + 1.0).ln() / (max + 1.0).ln()).clamp(0.0, 1.0);
        let x0 = inner.left() + i as f32 / 256.0 * inner.width();
        let x1 = inner.left() + (i + 1) as f32 / 256.0 * inner.width();
        let r = Rect::from_min_max(pos2(x0, inner.bottom() - h * inner.height()), pos2(x1.max(x0 + 1.0), inner.bottom()));
        p.rect_filled(r, 0.0, theme::graph_fill());
    }
    // Grid + identity diagonal.
    let grid = Stroke::new(1.0_f32, theme::graph_grid());
    for k in 1..4 {
        let f = k as f32 / 4.0;
        p.line_segment([pos2(inner.left() + inner.width() * f, inner.top()), pos2(inner.left() + inner.width() * f, inner.bottom())], grid);
        p.line_segment([pos2(inner.left(), inner.top() + inner.height() * f), pos2(inner.right(), inner.top() + inner.height() * f)], grid);
    }
    p.line_segment([to_scr(0.0, 0.0), to_scr(255.0, 255.0)], Stroke::new(1.0_f32, theme::graph_axis()));

    // Keep the control points ordered by input value; endpoints stay at x = 0 and x = 255.
    points.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    if points.is_empty() {
        *points = vec![(0.0, 0.0), (255.0, 255.0)];
    }
    points[0].0 = 0.0;
    let last = points.len() - 1;
    points[last].0 = 255.0;
    let near = |pts: &[(f32, f32)], pos: Pos2| -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (i, &(x, y)) in pts.iter().enumerate() {
            let d = (to_scr(x, y) - pos).length();
            if d <= 16.0 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((i, d));
            }
        }
        best.map(|(i, _)| i)
    };
    let insert_at = |pts: &mut Vec<(f32, f32)>, x: f32, y: f32| -> usize {
        let mut idx = pts.len();
        for (i, &(px, _)) in pts.iter().enumerate() {
            if x < px {
                idx = i;
                break;
            }
        }
        let idx = idx.clamp(1, pts.len());
        pts.insert(idx, (x, y));
        idx
    };

    let mut changed = false;
    let mut reset = false;
    let mem = ui.id().with("curves-drag");
    let mut drag: Option<usize> = ui.memory(|m| m.data.get_temp(mem));
    let ptr = resp.interact_pointer_pos();

    if resp.double_clicked() {
        if let Some(i) = ptr.and_then(|pos| near(points, pos)) {
            if i > 0 && i + 1 < points.len() {
                points.remove(i);
                changed = true;
            }
        }
        drag = None;
    } else if resp.dragged() {
        if drag.is_none() {
            if let Some(pos) = ptr {
                // Drag the nearest point, or pull a brand-new point out of the curve.
                drag = Some(match near(points, pos) {
                    Some(i) => i,
                    None => {
                        let (x, y) = to_val(pos);
                        let idx = insert_at(points, x, y);
                        changed = true;
                        idx
                    }
                });
            }
        }
        if let (Some(i), Some(pos)) = (drag, ptr) {
            if i < points.len() {
                let (x, y) = to_val(pos);
                let mut nx = x;
                let mut ny = y;
                if i == 0 {
                    nx = 0.0;
                } else if i + 1 == points.len() {
                    nx = 255.0;
                } else {
                    nx = nx.clamp(points[i - 1].0 + 1.0, points[i + 1].0 - 1.0);
                }
                ny = ny.clamp(0.0, 255.0);
                if (nx - points[i].0).abs() > 1e-3 || (ny - points[i].1).abs() > 1e-3 {
                    points[i] = (nx, ny);
                    changed = true;
                }
            }
        }
    } else if resp.clicked() {
        if let Some(pos) = ptr {
            if near(points, pos).is_none() {
                let (x, y) = to_val(pos);
                // Ignore clicks that land on top of the two fixed endpoints.
                if x > 3.0 && x < 252.0 {
                    insert_at(points, x, y);
                    changed = true;
                }
            }
        }
        drag = None;
    }
    if resp.drag_stopped() {
        drag = None;
    }
    ui.memory_mut(|m| m.data.insert_temp(mem, drag));

    // Curve, sampled through the same LUT the filter uses.
    let lut = crate::filters::curve_lut(points);
    let mut prev = to_scr(0.0, lut[0] as f32);
    for (i, v) in lut.iter().enumerate().skip(1) {
        let c = to_scr(i as f32, *v as f32);
        p.line_segment([prev, c], Stroke::new(2.0_f32, theme::white()));
        prev = c;
    }
    // Control points.
    for (i, &(x, y)) in points.iter().enumerate() {
        let c = to_scr(x, y);
        let r = if drag == Some(i) { 6.0 } else { 4.6 };
        p.circle_filled(c, r, theme::white());
        p.circle_stroke(c, r, Stroke::new(1.2_f32, theme::black()));
    }
    let _ = &mut reset;
    (changed, reset)
}

fn swatch_circle(ui: &mut Ui, color: [u8; 3], size: f32, selected: bool, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 8.0), Sense::click());
    let c = rect.center();
    let painter = ui.painter();
    if selected {
        painter.circle_stroke(c, size * 0.5 + 3.5, Stroke::new(1.6_f32, theme::white()));
    } else if resp.hovered() {
        painter.circle_stroke(c, size * 0.5 + 3.5, Stroke::new(1.2_f32, theme::line_hi()));
    }
    painter.circle_filled(c, size * 0.5, Color32::from_rgb(color[0], color[1], color[2]));
    painter.circle_stroke(c, size * 0.5, Stroke::new(1.0_f32, theme::swatch_ring()));
    resp.on_hover_text(tip)
}

#[allow(dead_code)]
fn _unused(_: &Document, _: Pos2, _: Shape) {}
