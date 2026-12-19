//! Top-level frame: window chrome, global shortcuts and the central canvas.

use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, Context, CursorIcon, Frame, Key, Layout, Margin, Modifiers, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, TopBottomPanel, CentralPanel, SidePanel, RichText, Vec2, ViewportCommand, pos2, vec2,
};

use crate::app::{Dialog, Drag, MenuId, Pending, Sable, Tool};
use crate::doc::{SelShape, Selection};
use crate::icons::{paint_icon, Icon};
use crate::panels;
use crate::platform::shortcut_label;
use crate::theme;

impl eframe::App for Sable {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.now = ctx.input(|i| i.time);
        // Re-style everything if the user switched between dark and light mode.
        if self.styled_theme != theme::current() {
            self.styled_theme = theme::current();
            theme::install(ctx);
            crate::platform::set_titlebar_light(ctx, frame, theme::is_light());
        }
        if !self.window_fitted {
            self.window_fitted = true;
            crate::platform::fit_window(ctx);
        }
        self.before_frame(ctx);
        self.handle_close_request(ctx);
        self.tick_playback(ctx);
        self.handle_shortcuts(ctx);
        self.ensure_cache(ctx);
        self.ensure_thumbs(ctx);
        self.ensure_onion(ctx);
        if self.show_timeline {
            self.ensure_frame_thumbs(ctx);
        }

        TopBottomPanel::top("chrome")
            .frame(Frame::new().fill(theme::bg()).inner_margin(Margin::same(0)))
            .show_separator_line(false)
            .show(ctx, |ui| {
                self.header(ui);
                self.options_bar(ui);
            });
        TopBottomPanel::bottom("status")
            .frame(Frame::new().fill(theme::bg()).inner_margin(Margin::symmetric(16, 0)))
            .exact_height(28.0)
            .show_separator_line(false)
            .show(ctx, |ui| self.status_bar(ui));
        if self.show_timeline {
            TopBottomPanel::bottom("timeline")
                .frame(Frame::new().fill(theme::bg()).inner_margin(Margin::same(0)))
                .exact_height(94.0)
                .resizable(false)
                .show_separator_line(false)
                .show(ctx, |ui| self.timeline_panel(ui));
        }
        SidePanel::left("tools")
            .frame(Frame::new().fill(theme::bg()).inner_margin(Margin { left: 8, right: 8, top: 8, bottom: 8 }))
            .exact_width(58.0)
            .resizable(false)
            .show_separator_line(false)
            .show(ctx, |ui| self.tools_panel(ui));
        SidePanel::right("inspector")
            .frame(Frame::new().fill(theme::bg()).inner_margin(Margin { left: 4, right: 12, top: 8, bottom: 10 }))
            .exact_width(306.0)
            .resizable(false)
            .show_separator_line(false)
            .show(ctx, |ui| self.sidebar(ui));
        CentralPanel::default()
            .frame(Frame::new().fill(theme::canvas()).inner_margin(Margin::same(0)))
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

    fn handle_shortcuts(&mut self, ctx: &Context) {
        if ctx.wants_keyboard_input() || self.dialog.is_some() || self.drag.is_some() {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.playing {
                self.stop_playback();
                self.set_status("Playback stopped");
                return;
            }
            self.menu = None;
        }
        // Comma / period step through animation frames (like most animation apps).
        if self.menu.is_none() && self.dialog.is_none() {
            if self.ctx_consume(ctx, Modifiers::NONE, Key::Comma) {
                self.step_frame(-1);
                return;
            }
            if self.ctx_consume(ctx, Modifiers::NONE, Key::Period) {
                self.step_frame(1);
                return;
            }
        }
        let cmd = Modifiers::COMMAND;
        let cs = Modifiers { command: true, shift: true, ..Modifiers::NONE };
        let ca = Modifiers { command: true, alt: true, ..Modifiers::NONE };
        let none = Modifiers::NONE;
        let alt = Modifiers::ALT;
        let shift_only = Modifiers::SHIFT;
        let shift = ctx.input(|i| i.modifiers.shift);

        // Exact matching: extra Shift/Alt on the pressed combo never counts as a
        // match, so Ctrl+Shift+N does not also fire the Ctrl+N shortcut.
        let consume = |mods: Modifiers, key: Key| ctx.input_mut(|i| consume_exact(i, mods, key));
        // Plain-letter shortcuts (tools, colours, brackets) also accept a held
        // Shift, e.g. Shift+M switches back to the rectangular marquee.
        let letter = |key: Key| consume(none, key) || consume(shift_only, key);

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
        if consume(cmd, Key::T) {
            self.open_transform_dialog();
            return;
        }
        if consume(cs, Key::N) {
            self.add_layer();
            return;
        }
        // Note: Ctrl+Shift+Delete can't be used here — egui-winit turns Shift+Delete
        // into a Cut event on Windows before the app ever sees the key. Photoshop's
        // Alt+Delete (foreground) and Ctrl+Delete (background) work fine instead.
        if consume(alt, Key::Delete) || consume(alt, Key::Backspace) || consume(ca, Key::D) {
            self.fill_selected(self.fg, "Fill");
            return;
        }
        if consume(cmd, Key::Delete) || consume(cs, Key::Backspace) || consume(ca, Key::Backspace) {
            self.fill_selected(self.bg, "Fill");
            return;
        }
        if consume(cs, Key::Enter) {
            self.stroke_default();
            return;
        }
        if consume(none, Key::Delete) || consume(none, Key::Backspace) {
            self.clear_selected("Clear");
            return;
        }
        // Arrow keys nudge the active layer while the Move tool is in use.
        if self.tool == Tool::Move {
            let step = if shift { 10 } else { 1 };
            let arrow_mods = if shift { shift_only } else { none };
            let mut d = (0i32, 0i32);
            if consume(arrow_mods, Key::ArrowLeft) {
                d = (-step, 0);
            } else if consume(arrow_mods, Key::ArrowRight) {
                d = (step, 0);
            } else if consume(arrow_mods, Key::ArrowUp) {
                d = (0, -step);
            } else if consume(arrow_mods, Key::ArrowDown) {
                d = (0, step);
            }
            if d != (0, 0) {
                self.nudge_layer(d.0, d.1);
                return;
            }
        }
        // Tool letters
        let pick = |key: Key, tool: Tool, s: &mut Self| -> bool {
            if s.ctx_consume(ctx, none, key) || s.ctx_consume(ctx, shift_only, key) {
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
        if letter(Key::M) {
            self.tool = if shift && self.tool == Tool::RectSelect { Tool::EllipseSelect } else { Tool::RectSelect };
            return;
        }
        if pick(Key::L, Tool::Lasso, self) || pick(Key::W, Tool::MagicWand, self) || pick(Key::S, Tool::CloneStamp, self) || pick(Key::O, Tool::DodgeBurn, self) {
            return;
        }
        if pick(Key::B, Tool::Brush, self) || pick(Key::E, Tool::Eraser, self) || pick(Key::K, Tool::Bucket, self) || pick(Key::G, Tool::Gradient, self) || pick(Key::T, Tool::Text, self) || pick(Key::I, Tool::Eyedropper, self) || pick(Key::H, Tool::Hand, self) || pick(Key::Z, Tool::Zoom, self) {
            return;
        }
        if letter(Key::U) {
            self.tool = match (shift, self.tool) {
                (true, Tool::Line) => Tool::Rect,
                (true, Tool::Rect) => Tool::Ellipse,
                _ => Tool::Line,
            };
            return;
        }
        if letter(Key::X) {
            std::mem::swap(&mut self.fg, &mut self.bg);
            self.set_status("Swapped foreground and background colors");
            return;
        }
        if letter(Key::D) {
            self.fg = [11, 11, 13];
            self.bg = [255, 255, 255];
            self.set_status("Reset colors: black foreground, white background");
            return;
        }
        if letter(Key::OpenBracket) {
            self.brush_size = (self.brush_size - 4.0).max(1.0);
            return;
        }
        if letter(Key::CloseBracket) {
            self.brush_size = (self.brush_size + 4.0).min(180.0);
            return;
        }
    }

    fn ctx_consume(&self, ctx: &Context, mods: Modifiers, key: Key) -> bool {
        ctx.input_mut(|i| consume_exact(i, mods, key))
    }

    fn nudge_layer(&mut self, dx: i32, dy: i32) {
        let after = {
            let idx = self.doc.state.active;
            crate::ops::shift_pixels(&self.doc.state.layers[idx].pixels, dx, dy)
        };
        let before = self.doc.snapshot();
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
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0_f32, theme::line()));

        // Left cluster: logo, name, menus. The window controls are the native
        // Windows title-bar buttons now, so the menus start right at the edge.
        let mut left = ui.new_child(
            egui::UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)),
        );
        left.add_space(14.0);
        let (mark_rect, _) = left.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
        left.painter().rect_filled(mark_rect, 7.0, theme::white());
        paint_icon(left.painter(), mark_rect.shrink(4.5), Icon::Brush, theme::black(), 1.7);
        left.add_space(1.0);
        left.label(RichText::new("Sable").size(14.5).color(theme::white()).strong());
        left.add_space(8.0);
        for (id, label) in [
            (MenuId::File, "File"),
            (MenuId::Edit, "Edit"),
            (MenuId::Image, "Image"),
            (MenuId::Layer, "Layer"),
            (MenuId::Filter, "Filter"),
            (MenuId::View, "View"),
        ] {
            self.menu_chip(&mut left, id, label);
        }

        // Right cluster: quick actions.
        let mut right = ui.new_child(
            egui::UiBuilder::new().max_rect(rect).layout(Layout::right_to_left(Align::Center)),
        );
        right.add_space(12.0);
        if panels::icon_button(&mut right, Icon::Export, 32.0, false, &shortcut_label("Export flattened image  (Ctrl+Shift+E)")).clicked() {
            self.export_dialog();
        }
        if panels::icon_button(&mut right, Icon::Save, 32.0, false, &shortcut_label("Save project  (Ctrl+S)")).clicked() {
            self.save_project();
        }
        if panels::icon_button(&mut right, Icon::Open, 32.0, false, &shortcut_label("Open image or project  (Ctrl+O)")).clicked() {
            self.confirm_if_dirty(Pending::Open);
        }
        if panels::icon_button(&mut right, Icon::New, 32.0, false, &shortcut_label("New image  (Ctrl+N)")).clicked() {
            self.confirm_if_dirty(Pending::New);
        }
        right.add_space(2.0);
        panels::vsep(&mut right);
        right.add_space(2.0);
        let redo_tip = match self.history.redo_label() {
            Some(l) => shortcut_label(&format!("Redo: {l}  (Ctrl+Shift+Z)")),
            None => shortcut_label("Redo  (Ctrl+Shift+Z)"),
        };
        if panels::icon_button(&mut right, Icon::Redo, 32.0, false, &redo_tip).clicked() {
            self.redo();
        }
        let undo_tip = match self.history.undo_label() {
            Some(l) => shortcut_label(&format!("Undo: {l}  (Ctrl+Z)")),
            None => shortcut_label("Undo  (Ctrl+Z)"),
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
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, title, egui::FontId::proportional(12.0), theme::text_faint());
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
            painter.rect_filled(rect, 0.0, theme::canvas());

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
                painter.rect_filled(img, 0.0, theme::checker_a());
                if cols as i64 * rows as i64 <= 9000 {
                    for cy in 0..rows {
                        for cx in 0..cols {
                            if (cx + cy) % 2 == 0 {
                                let r = Rect::from_min_max(
                                    pos2(img.left() + cx as f32 * cell, img.top() + cy as f32 * cell),
                                    pos2(img.left() + (cx + 1) as f32 * cell, img.top() + (cy + 1) as f32 * cell),
                                );
                                painter.rect_filled(r.intersect(img), 0.0, theme::checker_b());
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
            // Onion skin: neighbours of the current frame ghosted over the canvas.
            if self.onion && !self.playing {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                // Previous frame a little stronger than the next one.
                if let Some(tex) = &self.onion_tex[0] {
                    painter.image(tex.id(), img, uv, Color32::from_white_alpha(64));
                }
                if let Some(tex) = &self.onion_tex[1] {
                    painter.image(tex.id(), img, uv, Color32::from_white_alpha(40));
                }
            }
            painter.rect_stroke(img, 3.0, Stroke::new(1.0_f32, theme::graph_grid()), StrokeKind::Outside);

            // Rule-of-thirds guides.
            if self.show_grid {
                let g = Stroke::new(1.0_f32, theme::graph_axis());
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
                    let paints = matches!(self.tool, Tool::Brush | Tool::Eraser | Tool::CloneStamp | Tool::DodgeBurn);
                    if paints && img.contains(p) {
                        let r = (self.brush_size * 0.5 * self.zoom).max(1.5);
                        let ring = if theme::is_light() { theme::black() } else { Color32::WHITE };
                        let halo = if theme::is_light() { Color32::from_white_alpha(200) } else { Color32::from_black_alpha(130) };
                        painter.circle_stroke(p, r + 1.0, Stroke::new(1.6_f32, halo));
                        painter.circle_stroke(p, r, Stroke::new(1.2_f32, Color32::from_white_alpha(220)));
                        let _ = ring;
                        if self.tool == Tool::Brush {
                            painter.circle_filled(p, 1.4, Color32::from_white_alpha(200));
                        }
                        if self.tool == Tool::CloneStamp {
                            // Crosshair at the current clone source point.
                            let alt = ui.input(|i| i.modifiers.alt);
                            let doc = self.screen_to_doc_unclamped(p);
                            if let Some(src) = self.clone_src {
                                let off = if alt { doc } else { (src.0 - doc.0, src.1 - doc.1) };
                                let sp = img.min + vec2((doc.0 + off.0) * self.zoom, (doc.1 + off.1) * self.zoom);
                                let col = Color32::from_white_alpha(210);
                                painter.circle_stroke(sp, 5.0, Stroke::new(1.3_f32, Color32::from_black_alpha(150)));
                                painter.line_segment([sp - vec2(8.0, 0.0), sp + vec2(8.0, 0.0)], Stroke::new(1.2_f32, col));
                                painter.line_segment([sp - vec2(0.0, 8.0), sp + vec2(0.0, 8.0)], Stroke::new(1.2_f32, col));
                            }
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
                        Tool::Hand => CursorIcon::Grab,
                        Tool::Zoom => CursorIcon::ZoomIn,
                        _ => CursorIcon::Crosshair,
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
            Some(Drag::Select { shape, start, current, .. }) => {
                let (w, h) = (self.doc.state.width, self.doc.state.height);
                let (a, b) = (to_screen(*start), to_screen(*current));
                let r = Rect::from_two_pos(a, b);
                let under = Stroke::new(2.6_f32, Color32::from_black_alpha(120));
                let over = Stroke::new(1.4_f32, theme::white());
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
                let _ = (w, h);
            }
            Some(Drag::Lasso { points, mode }) => {
                if points.len() >= 2 {
                    let pts: Vec<Pos2> = points.iter().map(|p| to_screen(*p)).collect();
                    let col = if *mode == 2 { if theme::is_light() { Color32::from_gray(0x50) } else { Color32::from_gray(0xB8) } } else { theme::white() };
                    painter.add(Shape::line(pts.clone(), Stroke::new(2.6_f32, Color32::from_black_alpha(120))));
                    painter.add(Shape::line(pts.clone(), Stroke::new(1.4_f32, col)));
                    let first = pts[0];
                    let last = *pts.last().unwrap();
                    // Dashed rubber band back to the starting point.
                    let d = last - first;
                    let len = d.length();
                    if len > 2.0 {
                        let dir = d / len;
                        let n = (len / 7.0) as i32;
                        for k in (0..n).step_by(2) {
                            let s = first + dir * (k as f32 * 7.0);
                            let e = first + dir * ((k as f32 + 1.0) * 7.0).min(len);
                            painter.line_segment([s, e], Stroke::new(1.3_f32, theme::accent_alpha(190)));
                        }
                    }
                }
            }
            Some(Drag::Gradient { start, current }) => {
                let a = to_screen(*start);
                let b = to_screen(*current);
                painter.line_segment([a, b], Stroke::new(4.0_f32, Color32::from_black_alpha(150)));
                painter.line_segment([a, b], Stroke::new(1.8_f32, theme::white()));
                painter.circle_stroke(a, 6.0, Stroke::new(2.0_f32, theme::white()));
                painter.circle_stroke(b, 6.0, Stroke::new(2.0_f32, theme::white()));
                painter.circle_filled(b, 2.6, theme::white());
            }
            Some(Drag::Shape { tool, start, current }) => {
                let a = to_screen(*start);
                let b = to_screen(*current);
                let under = Stroke::new(3.0_f32, Color32::from_black_alpha(120));
                let over = Stroke::new(1.6_f32, theme::white());
                match tool {
                    Tool::Line => {
                        let w = (self.shape_width * self.zoom).clamp(2.0, 22.0);
                        painter.line_segment([a, b], Stroke::new(w + 2.0, Color32::from_black_alpha(110)));
                        painter.line_segment([a, b], Stroke::new(w, theme::accent_alpha(225)));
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

/// Like `InputState::consume_key`, but the pressed modifiers must match the
/// pattern exactly (including Shift and Alt). egui's own `consume_key` ignores
/// extra Shift/Alt, which would let Ctrl+N swallow Ctrl+Shift+N.
fn consume_exact(input: &mut egui::InputState, mods: Modifiers, key: Key) -> bool {
    let before = input.events.len();
    input.events.retain(|ev| {
        !matches!(
            ev,
            egui::Event::Key { key: k, modifiers: m, pressed: true, .. } if *k == key && m.matches_exact(mods)
        )
    });
    input.events.len() != before
}

fn sel_screen(img: Rect, x: f32, y: f32, zoom: f32) -> Pos2 {
    img.min + vec2(x * zoom, y * zoom)
}

fn paint_selection(painter: &egui::Painter, img: Rect, zoom: f32, sel: &Selection, phase: f32, handles: bool) {
    let b = sel.bounds();
    let rect = Rect::from_min_max(sel_screen(img, b.x0 as f32, b.y0 as f32, zoom), sel_screen(img, b.x1 as f32, b.y1 as f32, zoom));
    let under = Stroke::new(2.4_f32, if theme::is_light() { Color32::from_white_alpha(150) } else { Color32::from_black_alpha(110) });
    let segs = sel.outline();
    let clip = painter.with_clip_rect(img.expand(1.0));
    // Dark under-stroke first so the ants stay visible on both light and dark pixels.
    for s in segs {
        let a = img.min + vec2(s[0].0, s[0].1) * zoom;
        let c = img.min + vec2(s[1].0, s[1].1) * zoom;
        clip.line_segment([a, c], under);
    }
    for s in segs {
        let a = img.min + vec2(s[0].0, s[0].1) * zoom;
        let c = img.min + vec2(s[1].0, s[1].1) * zoom;
        panels::ants_line(&clip, a, c, phase);
    }
    if handles && !sel.is_full() && rect.width() > 20.0 && rect.height() > 20.0 && segs.len() <= 8 {
        // Simple rectangular / elliptical selections get resize-style handles.
        let pts = if segs.len() <= 4 {
            vec![
                rect.left_top(),
                rect.center_top(),
                rect.right_top(),
                rect.right_center(),
                rect.right_bottom(),
                rect.center_bottom(),
                rect.left_bottom(),
                rect.left_center(),
            ]
        } else {
            vec![
                pos2(rect.center().x, rect.top()),
                pos2(rect.right(), rect.center().y),
                pos2(rect.center().x, rect.bottom()),
                pos2(rect.left(), rect.center().y),
            ]
        };
        let hs = 7.0;
        for p in pts {
            let r = Rect::from_center_size(p, Vec2::splat(hs));
            painter.rect_filled(r, 2.5, theme::white());
            painter.rect_stroke(r, 2.5, Stroke::new(1.0_f32, theme::black()), StrokeKind::Outside);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    #[test]
    fn consume_exact_requires_exact_shift_and_alt() {
        let mut input = egui::InputState::default();
        let cs = Modifiers { command: true, shift: true, ..Modifiers::NONE };
        // Ctrl+N must not swallow Ctrl+Shift+N (New Layer) ...
        input.events.push(press(Key::N, cs));
        assert!(!consume_exact(&mut input, Modifiers::COMMAND, Key::N));
        assert_eq!(input.events.len(), 1);
        // ... and Ctrl+D must not swallow Ctrl+Alt+D (fill with foreground).
        input.events.push(press(Key::D, Modifiers { command: true, alt: true, ..Modifiers::NONE }));
        assert!(!consume_exact(&mut input, Modifiers::COMMAND, Key::D));
        // The exact combos do match, and a press is only consumed once.
        assert!(consume_exact(&mut input, cs, Key::N));
        assert!(!consume_exact(&mut input, cs, Key::N));
        assert_eq!(input.events.len(), 1);
        assert!(consume_exact(&mut input, Modifiers { command: true, alt: true, ..Modifiers::NONE }, Key::D));
        assert!(input.events.is_empty());
    }
}
