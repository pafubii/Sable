//! Monochrome visual theme: a near-black frosted dark surface, soft rounded
//! corners and a single white accent. Nothing else is coloured.

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle, vec2};

pub const BG: Color32 = Color32::from_rgb(0x17, 0x17, 0x19);
pub const CARD: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x21);
pub const CARD_HI: Color32 = Color32::from_rgb(0x25, 0x25, 0x29);
pub const HOVER: Color32 = Color32::from_rgb(0x2D, 0x2D, 0x32);
pub const PRESSED: Color32 = Color32::from_rgb(0x3A, 0x3A, 0x40);
pub const INSET: Color32 = Color32::from_rgb(0x12, 0x12, 0x14);
pub const LINE: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x31);
pub const LINE_HI: Color32 = Color32::from_rgb(0x48, 0x48, 0x50);
pub const TEXT: Color32 = Color32::from_rgb(0xED, 0xED, 0xF0);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0xA8, 0xA8, 0xB0);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x78, 0x78, 0x80);
pub const CANVAS: Color32 = Color32::from_rgb(0x0C, 0x0C, 0x0E);
pub const WHITE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const BLACK: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0D);

pub fn install(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    let v = &mut style.visuals;
    v.override_text_color = Some(TEXT);
    v.panel_fill = BG;
    v.window_fill = CARD_HI;
    v.window_stroke = Stroke::new(1.0_f32, LINE_HI);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(12);
    v.extreme_bg_color = INSET;
    v.faint_bg_color = CARD;
    v.code_bg_color = INSET;
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 44);
    v.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 170));
    v.hyperlink_color = TEXT;

    let widgets = &mut v.widgets;
    widgets.noninteractive.bg_fill = CARD;
    widgets.noninteractive.weak_bg_fill = CARD;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.noninteractive.corner_radius = CornerRadius::same(8);
    widgets.noninteractive.expansion = 0.0;

    widgets.inactive.bg_fill = CARD_HI;
    widgets.inactive.weak_bg_fill = CARD_HI;
    widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
    widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.inactive.corner_radius = CornerRadius::same(8);
    widgets.inactive.expansion = 0.0;

    widgets.hovered.bg_fill = HOVER;
    widgets.hovered.weak_bg_fill = HOVER;
    widgets.hovered.bg_stroke = Stroke::new(1.0_f32, LINE_HI);
    widgets.hovered.fg_stroke = Stroke::new(1.0_f32, WHITE);
    widgets.hovered.corner_radius = CornerRadius::same(8);
    widgets.hovered.expansion = 0.0;

    widgets.active.bg_fill = PRESSED;
    widgets.active.weak_bg_fill = PRESSED;
    widgets.active.bg_stroke = Stroke::new(1.0_f32, LINE_HI);
    widgets.active.fg_stroke = Stroke::new(1.0_f32, WHITE);
    widgets.active.corner_radius = CornerRadius::same(8);
    widgets.active.expansion = 0.0;

    widgets.open.bg_fill = CARD_HI;
    widgets.open.weak_bg_fill = CARD_HI;
    widgets.open.bg_stroke = Stroke::new(1.0_f32, LINE_HI);
    widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.open.corner_radius = CornerRadius::same(8);
    widgets.open.expansion = 0.0;

    v.window_shadow = egui::Shadow {
        offset: [0, 14],
        blur: 36,
        spread: 0,
        color: Color32::from_black_alpha(130),
    };
    v.popup_shadow = egui::Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };

    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(10.0, 6.0);
    style.spacing.interact_size = vec2(34.0, 30.0);
    style.spacing.slider_width = 120.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.handle_min_length = 24.0;
    style.spacing.scroll.bar_inner_margin = 2.0;

    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(16.0));
    ctx.set_style(style);
}
