//! Top-level frame: window chrome, global shortcuts and the central canvas.

use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, Context, CursorIcon, Frame, Key, Layout, Margin, Modifiers, PointerButton, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, TopBottomPanel, CentralPanel, SidePanel, RichText, Vec2, ViewportCommand, pos2, vec2,
};

use crate::app::{Dialog, Drag, MenuId, Pending, Sable, Tool};
use crate::doc::{SelShape, Selection};
use crate::icons::{paint_icon, Icon};
use crate::panels;
use crate::theme::*;

impl eframe::App for Sable {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.now = ctx.input(|i| i.time);
        if !self.window_fitted {
            self.window_fitted = true;
            crate::platform::fit_window(ctx);
        }
        self.before_frame(ctx);
        self.handle_close_request(ctx);
        self.handle_window_edges(ctx);
        self.handle_shortcuts(ctx);
        self.ensure_cache(ctx);
        self.ensure_thumbs(ctx);

        TopBottomPanel::top("chrome")
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(0)))
            .show_separator_line(false)
            .show(ctx, |ui| {
                self.header(ui);
                self.options_bar(ui);
            });
        TopBottomPanel::bottom("status")
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(16, 0)))
            .exact_height(28.0)
            .show_separator_line(false)
            .show(ctx, |ui| self.status_bar(ui));
        SidePanel::left("tools")
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 8, right: 8, top: 8, bottom: 8 }))
            .exact_width(58.0)
            .resizable(false)
            .show_separator_line(false)
            .show(ctx, |ui| self.tools_panel(ui));
        SidePanel::right("inspector")
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 4, right: 12, top: 8, bottom: 10 }))
            .exact_width(306.0)
            .resizable(false)
            .show_separator_line(false)
            .show(ctx, |ui| self.sidebar(ui));
        CentralPanel::default()
            .frame(Frame::new().fill(CANVAS).inner_margin(Margin::same(0)))
            .show(ctx, |ui| self.canvas(ui));

        self.menu_overlay(ctx);
        self.dialog_overlay(ctx);

        // Keep the native window title in sync (shown in the taskbar / Alt+Tab).
        let title = format!("{}{} — Sable", self.doc.title, if self.doc.dirty { " •" } else { "" });
        if title != self.last_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }
}

impl Sable {
    fn before_frame(&mut self, ctx: &Context) {
        if self.layer_edit.is_some() && !ctx.input(|i| i.pointer.any_down()) {
            self.finish_layer_edit();
        }
    }

    fn handle_close_request(&mut self, ctx: &Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested && !self.exit_allowed {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.dialog.is_none() {
                if self.doc.dirty {
                    self.dialog = Some(Dialog::Confirm { pending: Pending::Exit });
                } else {
                    self.exit_allowed = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    /// Undecorated windows need their own resize grips along the outer edges.
    fn handle_window_edges(&mut self, ctx: &Context) {
        if self.dialog.is_some() {
            return;
        }
        let screen = ctx.screen_rect();
        let Some(p) = ctx.pointer_hover_pos() else { return };
        let e = 5.0;
        let c = 14.0;
        let l = p.x <= screen.left() + e;
        let r = p.x >= screen.right() - e;
        let t = p.y <= screen.top() + e;
        let b = p.y >= screen.bottom() - e;
        let cl = p.x <= screen.left() + c;
        let cr = p.x >= screen.right() - c;
        let ct = p.y <= screen.top() + c;
        let cb = p.y >= screen.bottom() - c;
        let dir = if (cl || cr) && (ct || cb) {
            if cl && ct {
                Some(egui::viewport::ResizeDirection::NorthWest)
            } else if cr && ct {
                Some(egui::viewport::ResizeDirection::NorthEast)
            } else if cl && cb {
                Some(egui::viewport::ResizeDirection::SouthWest)
            } else {
                Some(egui::viewport::ResizeDirection::SouthEast)
            }
        } else if l {
            Some(egui::viewport::ResizeDirection::West)
        } else if r {
            Some(egui::viewport::ResizeDirection::East)
        } else if t {
            Some(egui::viewport::ResizeDirection::North)
        } else if b {
            Some(egui::viewport::ResizeDirection::South)
        } else {
            None
        };
        if let Some(dir) = dir {
            use egui::viewport::ResizeDirection as D;
            ctx.set_cursor_icon(match dir {
                D::North | D::South => CursorIcon::ResizeVertical,
                D::East | D::West => CursorIcon::ResizeHorizontal,
                D::NorthEast | D::SouthWest => CursorIcon::ResizeNeSw,
                _ => CursorIcon::ResizeNwSe,
            });
            if ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        if ctx.wants_keyboard_input() || self.dialog.is_some() || self.drag.is_some() {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.menu = None;
        }
        let cmd = Modifiers::COMMAND;
        let cs = Modifiers { command: true, shift: true, ..Modifiers::NONE };
        let ca = Modifiers { command: true, alt: true, ..Modifiers::NONE };
        let none = Modifiers::NONE;
        let shift = ctx.input(|i| i.modifiers.shift);

        let consume = |mods: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(mods, key));

        if consume(cs, Key::S) {
            self.save_project_as();
            return;
        }
        if consume(cs, Key::E) {
            self.export_dialog();
            return;
        }
        if consume(ca, Key::S) {
            self.export_dialog();
            return;
        }
        if consume(cmd, Key::S) {
            self.save_project();
            return;
        }
        if consume(cmd, Key::O) {
            self.confirm_if_dirty(Pending::Open);
            return;
        }
        if consume(cmd, Key::N) {
            self.confirm_if_dirty(Pending::New);
            return;
        }
        if consume(cs, Key::Z) || consume(cmd, Key::Y) {
            self.redo();
            return;
        }
        if consume(cmd, Key::Z) {
            self.undo();
            return;
        }
        if consume(cmd, Key::A) {
            self.select_all();
            return;
        }
        if consume(cmd, Key::D) {
            self.deselect();
            return;
        }
        if consume(cs, Key::I) {
            self.invert_selection();
            return;
        }
        if consume(cmd, Key::C) {
            self.copy_selection();
            return;
        }
        if consume(cmd, Key::X) {
            self.cut_selection();
            return;
        }
        if consume(cmd, Key::V) {
            self.paste_clipboard();
            return;
        }
        if consume(cmd, Key::Equals) || consume(cmd, Key::Plus) {
            self.zoom_step(1.25);
            return;
        }
        if consume(cmd, Key::Minus) {
            self.zoom_step(0.8);
            return;
        }
        if consume(cmd, Key::Num0) {
            self.fit_view();
            return;
        }
        if consume(cmd, Key::Num1) {
            self.set_zoom(1.0);
            self.pan = Vec2::ZERO;
            return;
        }
        if consume(none, Key::Delete) || consume(none, Key::Backspace) {
            self.clear_selected("Clear");
            return;
        }
        // Arrow keys nudge the active layer while the Move tool is in use.
        if self.tool == Tool::Move {
            let step = if shift { 10 } else { 1 };
            let mut d = (0i32, 0i32);
            if consume(none, Key::ArrowLeft) {
                d = (-step, 0);
            } else if consume(none, Key::ArrowRight) {
                d = (step, 0);
            } else if consume(none, Key::ArrowUp) {
                d = (0, -step);
            } else if consume(none, Key::ArrowDown) {
                d = (0, step);
            }
            if d != (0, 0) {
                self.nudge_layer(d.0, d.1);
                return;
            }
        }
        // Tool letters
        let pick = |key: Key, tool: Tool, s: &mut Self| -> bool {
            if s.ctx_consume(ctx, none, key) {
                if s.tool != tool {
                    s.tool = tool;
                }
                true
            } else {
                false
            }
        };
        if pick(Key::V, Tool::Move, self) {
            return;
        }
        if consume(none, Key::M) {
            self.tool = if shift && self.tool == Tool::RectSelect { Tool::EllipseSelect } else { Tool::RectSelect };
            return;
        }
        if pick(Key::B, Tool::Brush, self) || pick(Key::E, Tool::Eraser, self) || pick(Key::K, Tool::Bucket, self) || pick(Key::G, Tool::Gradient, self) || pick(Key::T, Tool::Text, self) || pick(Key::I, Tool::Eyedropper, self) || pick(Key::H, Tool::Hand, self) || pick(Key::Z, Tool::Zoom, self) {
            return;
        }
        if consume(none, Key::U) {
            self.tool = match (shift, self.tool) {
                (true, Tool::Line) => Tool::Rect,
                (true, Tool::Rect) => Tool::Ellipse,
                _ => Tool::Line,
            };
            return;
        }
        if consume(none, Key::X) {
            std::mem::swap(&mut self.fg, &mut self.bg);
            self.set_status("Swapped foreground and background colors");
            return;
        }
        if consume(none, Key::D) {
            self.fg = [11, 11, 13];
            self.bg = [255, 255, 255];
            self.set_status("Reset colors: black foreground, white background");
            return;
        }
        if consume(none, Key::OpenBracket) {
            self.brush_size = (self.brush_size - 4.0).max(1.0);
            return;
        }
        if consume(none, Key::CloseBracket) {
            self.brush_size = (self.brush_size + 4.0).min(180.0);
            return;
        }
    }

    fn ctx_consume(&self, ctx: &Context, mods: Modifiers, key: Key) -> bool {
        ctx.input_mut(|i| i.consume_key(mods, key))
    }

    fn nudge_layer(&mut self, dx: i32, dy: i32) {
        let after = {
            let idx = self.doc.state.active;
            crate::ops::shift_pixels(&self.doc.state.layers[idx].pixels, dx, dy)
        };
        let before = self.doc.state.clone();
        self.doc.state.layers[self.doc.state.active].pixels = std::sync::Arc::new(after);
        self.commit_snapshot(before, "Nudge Layer", true);
        self.set_status(format!("Layer nudged by {dx}, {dy} px"));
    }

    // -----------------------------------------------------------------------
    // Header (custom title bar with traffic lights and menus)
    // -----------------------------------------------------------------------

    fn header(&mut self, ui: &mut egui::Ui) {
        let full = ui.available_rect_before_wrap();
        let rect = Rect::from_min_size(full.min, vec2(full.width(), 46.0));
        ui.allocate_rect(rect, Sense::hover());
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0_f32, LINE));

        // Monochrome traffic lights: close, minimize, maximize.
        let mut x = rect.left() + 20.0;
        for (i, _) in [0, 1, 2].iter().enumerate() {
            let center = pos2(x + 6.5, rect.center().y);
            let hit = Rect::from_center_size(center, vec2(20.0, 20.0));
            let resp = ui.interact(hit, ui.id().with(("traffic", i)), Sense::click());
            let hovered = resp.hovered();
            let fill = if hovered { Color32::from_gray(0xD0) } else { Color32::from_gray(0x4C) };
            ui.painter().circle_filled(center, 6.5, fill);
            if hovered {
                let g = Stroke::new(1.4_f32, Color32::from_gray(0x18));
                match i {
                    0 => {
                        ui.painter().line_segment([center + vec2(-2.6, -2.6), center + vec2(2.6, 2.6)], g);
                        ui.painter().line_segment([center + vec2(2.6, -2.6), center + vec2(-2.6, 2.6)], g);
                    }
                    1 => {
                        ui.painter().line_segment([center + vec2(-3.0, 0.0), center + vec2(3.0, 0.0)], g);
                    }
                    _ => {
                        ui.painter().line_segment([center + vec2(-2.8, -2.8), center + vec2(2.8, 2.8)], g);
                        ui.painter().line_segment([center + vec2(2.8, -2.8), center + vec2(-2.8, 2.8)], g);
                    }
                }
            }
            if resp.clicked() {
                match i {
                    0 => {
                        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                    }
                    1 => {
                        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                    _ => {
                        let max = ui.input(|inp| inp.viewport().maximized.unwrap_or(false));
                        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max));
                    }
                }
            }
            x += 19.0;
        }

        // Window drag region (the empty middle band between menus and actions).
        let drag_rect = Rect::from_min_max(
            pos2(rect.left() + 430.0, rect.top()),
            pos2(rect.right() - 330.0, rect.bottom()),
        );
        if drag_rect.width() > 40.0 {
            let dresp = ui.interact(drag_rect, ui.id().with("title-drag"), Sense::click_and_drag());
            if dresp.drag_started_by(PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if dresp.double_clicked() {
                let max = ui.input(|inp| inp.viewport().maximized.unwrap_or(false));
                ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max));
            }
        }

        // Left cluster: logo, name, menus.
        let mut left = ui.new_child(
            egui::UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)),
        );
        left.add_space(92.0);
        let (mark_rect, _) = left.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
        left.painter().rect_filled(mark_rect, 7.0, WHITE);
        paint_icon(left.painter(), mark_rect.shrink(4.5), Icon::Brush, BLACK, 1.7);
        left.add_space(1.0);
        left.label(RichText::new("Sable").size(14.5).color(WHITE).strong());
        left.add_space(8.0);
        for (id, label) in [
            (MenuId::File, "File"),
            (MenuId::Edit, "Edit"),
            (MenuId::Image, "Image"),
            (MenuId::Layer, "Layer"),
            (MenuId::View, "View"),
        ] {
            self.menu_chip(&mut left, id, label);
        }

        // Right cluster: quick actions.
        let mut right = ui.new_child(
            egui::UiBuilder::new().max_rect(rect).layout(Layout::right_to_left(Align::Center)),
        );
        right.add_space(12.0);
        if panels::icon_button(&mut right, Icon::Export, 32.0, false, "Export flattened image  (Ctrl+Shift+E)").clicked() {
            self.export_dialog();
        }
        if panels::icon_button(&mut right, Icon::Save, 32.0, false, "Save project  (Ctrl+S)").clicked() {
            self.save_project();
        }
        if panels::icon_button(&mut right, Icon::Open, 32.0, false, "Open image or project  (Ctrl+O)").clicked() {
            self.confirm_if_dirty(Pending::Open);
        }
        if panels::icon_button(&mut right, Icon::New, 32.0, false, "New image  (Ctrl+N)").clicked() {
            self.confirm_if_dirty(Pending::New);
        }
        right.add_space(2.0);
        panels::vsep(&mut right);
        right.add_space(2.0);
        let redo_tip = match self.history.redo_label() {
            Some(l) => format!("Redo: {l}  (Ctrl+Shift+Z)"),
            None => "Redo  (Ctrl+Shift+Z)".to_string(),
        };
        if panels::icon_button(&mut right, Icon::Redo, 32.0, false, &redo_tip).clicked() {
            self.redo();
        }
        let undo_tip = match self.history.undo_label() {
            Some(l) => format!("Undo: {l}  (Ctrl+Z)"),
            None => "Undo  (Ctrl+Z)".to_string(),
        };
        if panels::icon_button(&mut right, Icon::Undo, 32.0, false, &undo_tip).clicked() {
            self.undo();
        }

        // Document title, centered in the header when there is room.
        if rect.width() >= 1180.0 {
            let title = format!(
                "{}{}   ·   {} × {}",
                self.doc.title,
                if self.doc.dirty { " •" } else { "" },
                self.doc.state.width,
                self.doc.state.height
            );
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, title, egui::FontId::proportional(12.0), TEXT_FAINT);
        }
    }

    // -----------------------------------------------------------------------
    // Canvas
    // -----------------------------------------------------------------------

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        self.canvas_rect = rect;
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let hovered = response.hovered();
        let pointer = ui.input(|i| i.pointer.latest_pos());

        if self.fit_mode {
            self.zoom = self.fit_zoom(rect);
            self.pan = Vec2::ZERO;
        }

        {
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0.0, CANVAS);

            let img = self.img_rect();
            // Soft stacked shadow below the image gives the floating "mat" look.
            for i in 0..4 {
                let g = i as f32 * 4.0;
                let r = Rect::from_min_max(img.min + vec2(-g, -g + 12.0), img.max + vec2(g, g + 12.0));
                painter.rect_filled(r, 12.0 + g, Color32::from_black_alpha(14));
            }

            // Transparency checkerboard (only when the composite actually has alpha).
            if self.cache_has_alpha {
                let cell = 14.0f32;
                let cols = (img.width() / cell).ceil() as i32;
                let rows = (img.height() / cell).ceil() as i32;
                painter.rect_filled(img, 0.0, Color32::from_rgb(0x1B, 0x1B, 0x1F));
                if cols as i64 * rows as i64 <= 9000 {
                    for cy in 0..rows {
                        for cx in 0..cols {
                            if (cx + cy) % 2 == 0 {
                                let r = Rect::from_min_max(
                                    pos2(img.left() + cx as f32 * cell, img.top() + cy as f32 * cell),
                                    pos2(img.left() + (cx + 1) as f32 * cell, img.top() + (cy + 1) as f32 * cell),
                                );
                                painter.rect_filled(r.intersect(img), 0.0, Color32::from_rgb(0x27, 0x27, 0x2C));
                            }
                        }
                    }
                }
            }

            if let Some(tex) = &self.texture {
                painter.image(
                    tex.id(),
                    img,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            painter.rect_stroke(img, 3.0, Stroke::new(1.0_f32, Color32::from_white_alpha(24)), StrokeKind::Outside);

            // Rule-of-thirds guides.
            if self.show_grid {
                let g = Stroke::new(1.0_f32, Color32::from_white_alpha(70));
                for i in 1..3 {
                    let fx = img.left() + img.width() * i as f32 / 3.0;
                    let fy = img.top() + img.height() * i as f32 / 3.0;
                    painter.line_segment([pos2(fx, img.top()), pos2(fx, img.bottom())], g);
                    painter.line_segment([pos2(img.left(), fy), pos2(img.right(), fy)], g);
                }
            }

            // Selection with marching ants.
            let phase = ((self.now * 16.0) % 10.0) as f32;
            if let Some(sel) = &self.doc.state.selection {
                paint_selection(&painter, img, self.zoom, sel, phase, self.drag.is_none());
                ui.ctx().request_repaint_after(Duration::from_millis(90));
            }

            self.paint_drag_preview(&painter, img);

            // Brush ring cursor.
            let space = ui.input(|i| i.key_down(Key::Space));
            if hovered && self.drag.is_none() && self.dialog.is_none() && !space {
                if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                    if matches!(self.tool, Tool::Brush | Tool::Eraser) && img.contains(p) {
                        let r = (self.brush_size * 0.5 * self.zoom).max(1.5);
                        painter.circle_stroke(p, r + 1.0, Stroke::new(1.6_f32, Color32::from_black_alpha(130)));
                        painter.circle_stroke(p, r, Stroke::new(1.2_f32, Color32::from_white_alpha(220)));
                        if self.tool == Tool::Brush {
                            painter.circle_filled(p, 1.4, Color32::from_white_alpha(200));
                        }
                    }
                }
            }

            // Tool cursor.
            if hovered && self.dialog.is_none() && self.drag.is_none() {
                let cursor = if space || self.tool == Tool::Hand {
                    if ui.input(|i| i.pointer.primary_down()) { CursorIcon::Grabbing } else { CursorIcon::Grab }
                } else {
                    match self.tool {
                        Tool::Move => CursorIcon::Move,
                        Tool::RectSelect | Tool::EllipseSelect | Tool::Line | Tool::Rect | Tool::Ellipse => CursorIcon::Crosshair,
                        Tool::Brush | Tool::Eraser => CursorIcon::Crosshair,
                        Tool::Bucket | Tool::Gradient | Tool::Text | Tool::Eyedropper => CursorIcon::Crosshair,
                        Tool::Zoom => CursorIcon::ZoomIn,
                        Tool::Hand => CursorIcon::Grab,
                    }
                };
                ui.ctx().set_cursor_icon(cursor);
            }
        }

        self.canvas_interaction(ui, hovered, pointer);
        if self.drag.is_some() {
            ui.ctx().request_repaint();
        }
    }

    fn paint_drag_preview(&self, painter: &egui::Painter, img: Rect) {
        let to_screen = |p: (f32, f32)| img.min + vec2(p.0, p.1) * self.zoom;
        match &self.drag {
            Some(Drag::Select { shape, start, current }) => {
                let sel = Selection::from_drag(*shape, *start, *current, self.doc.state.width, self.doc.state.height);
                if !sel.is_tiny() {
                    let a = to_screen((sel.x0, sel.y0));
                    let b = to_screen((sel.x1, sel.y1));
                    let r = Rect::from_min_max(a, b);
                    let under = Stroke::new(2.6_f32, Color32::from_black_alpha(120));
                    let over = Stroke::new(1.4_f32, WHITE);
                    match shape {
                        SelShape::Rect => {
                            painter.rect_stroke(r, 0.0, under, StrokeKind::Middle);
                            painter.rect_stroke(r, 0.0, over, StrokeKind::Middle);
                        }
                        SelShape::Ellipse => {
                            let c = r.center();
                            let rad = r.size() * 0.5;
                            painter.add(Shape::ellipse_stroke(c, rad, under));
                            painter.add(Shape::ellipse_stroke(c, rad, over));
                        }
                    }
                }
            }
            Some(Drag::Gradient { start, current }) => {
                let a = to_screen(*start);
                let b = to_screen(*current);
                painter.line_segment([a, b], Stroke::new(4.0_f32, Color32::from_black_alpha(150)));
                painter.line_segment([a, b], Stroke::new(1.8_f32, WHITE));
                painter.circle_stroke(a, 6.0, Stroke::new(2.0_f32, WHITE));
                painter.circle_stroke(b, 6.0, Stroke::new(2.0_f32, WHITE));
                painter.circle_filled(b, 2.6, WHITE);
            }
            Some(Drag::Shape { tool, start, current }) => {
                let a = to_screen(*start);
                let b = to_screen(*current);
                let under = Stroke::new(3.0_f32, Color32::from_black_alpha(120));
                let over = Stroke::new(1.6_f32, WHITE);
                match tool {
                    Tool::Line => {
                        let w = (self.shape_width * self.zoom).clamp(2.0, 22.0);
                        painter.line_segment([a, b], Stroke::new(w + 2.0, Color32::from_black_alpha(110)));
                        painter.line_segment([a, b], Stroke::new(w, Color32::from_white_alpha(225)));
                    }
                    Tool::Rect => {
                        let r = Rect::from_two_pos(a, b);
                        painter.rect_stroke(r, 0.0, under, StrokeKind::Middle);
                        painter.rect_stroke(r, 0.0, over, StrokeKind::Middle);
                    }
                    _ => {
                        let r = Rect::from_two_pos(a, b);
                        let c = r.center();
                        let rad = r.size() * 0.5;
                        painter.add(Shape::ellipse_stroke(c, rad, under));
                        painter.add(Shape::ellipse_stroke(c, rad, over));
                    }
                }
            }
            _ => {}
        }
    }
}

fn sel_screen(img: Rect, x: f32, y: f32, zoom: f32) -> Pos2 {
    img.min + vec2(x * zoom, y * zoom)
}

fn paint_selection(painter: &egui::Painter, img: Rect, zoom: f32, sel: &Selection, phase: f32, handles: bool) {
    let a = sel_screen(img, sel.x0, sel.y0, zoom);
    let b = sel_screen(img, sel.x1, sel.y1, zoom);
    let rect = Rect::from_min_max(a, b);
    let under = Stroke::new(2.4_f32, Color32::from_black_alpha(110));
    match sel.shape {
        SelShape::Rect => {
            painter.rect_stroke(rect, 0.0, under, StrokeKind::Middle);
            panels::ants_path(
                painter,
                &[rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()],
                phase,
                true,
            );
        }
        SelShape::Ellipse => {
            let c = rect.center();
            let r = rect.size() * 0.5;
            let pts: Vec<Pos2> = (0..=72)
                .map(|i| {
                    let t = i as f32 / 72.0 * std::f32::consts::TAU;
                    pos2(c.x + t.cos() * r.x, c.y + t.sin() * r.y)
                })
                .collect();
            painter.add(Shape::line(pts.clone(), under));
            panels::ants_path(painter, &pts, phase, true);
        }
    }
    if handles && !sel.inverted {
        let pts: Vec<Pos2> = match sel.shape {
            SelShape::Rect if rect.width() > 26.0 && rect.height() > 26.0 => vec![
                rect.left_top(),
                rect.center_top(),
                rect.right_top(),
                rect.right_center(),
                rect.right_bottom(),
                rect.center_bottom(),
                rect.left_bottom(),
                rect.left_center(),
            ],
            SelShape::Ellipse => vec![
                pos2(rect.center().x, rect.top()),
                pos2(rect.right(), rect.center().y),
                pos2(rect.center().x, rect.bottom()),
                pos2(rect.left(), rect.center().y),
            ],
            _ => vec![],
        };
        let hs = 7.0;
        for p in pts {
            let r = Rect::from_center_size(p, Vec2::splat(hs));
            painter.rect_filled(r, 2.5, WHITE);
            painter.rect_stroke(r, 2.5, Stroke::new(1.0_f32, Color32::from_black_alpha(170)), StrokeKind::Outside);
        }
    }
    if sel.inverted {
        let w = img.width() / zoom.max(1e-6);
        let h = img.height() / zoom.max(1e-6);
        let img_sel = Rect::from_min_max(sel_screen(img, 0.0, 0.0, zoom), sel_screen(img, w, h, zoom));
        panels::ants_path(
            painter,
            &[img_sel.left_top(), img_sel.right_top(), img_sel.right_bottom(), img_sel.left_bottom()],
            phase + 5.0,
            true,
        );
    }
}
