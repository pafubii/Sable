//! Monochrome visual theme with a dark and a light appearance: soft rounded
//! corners, frosted cards and a single accent colour (white in dark mode,
//! near-black in light mode). Nothing else is coloured.
//!
//! Colours are looked up through the accessor functions below so the palette
//! can change at runtime when the user switches appearance.

use std::sync::atomic::{AtomicU8, Ordering};

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

impl Theme {
    pub fn label(self) -> &'static str {
        match self {
            Theme::Dark => "Dark",
            Theme::Light => "Light",
        }
    }

    fn index(self) -> u8 {
        match self {
            Theme::Dark => 0,
            Theme::Light => 1,
        }
    }
}

struct Palette {
    bg: Color32,
    card: Color32,
    card_hi: Color32,
    hover: Color32,
    pressed: Color32,
    inset: Color32,
    line: Color32,
    line_hi: Color32,
    text: Color32,
    text_dim: Color32,
    text_faint: Color32,
    canvas: Color32,
    /// Primary accent (white in dark mode, near-black in light mode).
    accent: Color32,
    /// Ink drawn on top of the accent.
    on_accent: Color32,
    menu_hover: Color32,
    dialog_bg: Color32,
    checker_a: Color32,
    checker_b: Color32,
    thumb_bg: Color32,
    primary_disabled: Color32,
    primary_hover: Color32,
    primary_pressed: Color32,
    swatch_ring: [u8; 4],
    graph_axis: [u8; 4],
    graph_fill: [u8; 4],
    graph_grid: [u8; 4],
    hist_fill: [u8; 4],
    ants_a: [u8; 4],
    ants_b: [u8; 4],
    backdrop: [u8; 4],
}

const DARK: Palette = Palette {
    bg: Color32::from_rgb(0x17, 0x17, 0x19),
    card: Color32::from_rgb(0x1E, 0x1E, 0x21),
    card_hi: Color32::from_rgb(0x25, 0x25, 0x29),
    hover: Color32::from_rgb(0x2D, 0x2D, 0x32),
    pressed: Color32::from_rgb(0x3A, 0x3A, 0x40),
    inset: Color32::from_rgb(0x12, 0x12, 0x14),
    line: Color32::from_rgb(0x2C, 0x2C, 0x31),
    line_hi: Color32::from_rgb(0x48, 0x48, 0x50),
    text: Color32::from_rgb(0xED, 0xED, 0xF0),
    text_dim: Color32::from_rgb(0xA8, 0xA8, 0xB0),
    text_faint: Color32::from_rgb(0x78, 0x78, 0x80),
    canvas: Color32::from_rgb(0x0C, 0x0C, 0x0E),
    accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    on_accent: Color32::from_rgb(0x0B, 0x0B, 0x0D),
    menu_hover: Color32::from_rgb(0x23, 0x23, 0x27),
    dialog_bg: Color32::from_rgb(0x20, 0x20, 0x24),
    checker_a: Color32::from_rgb(0x1B, 0x1B, 0x1F),
    checker_b: Color32::from_rgb(0x27, 0x27, 0x2C),
    thumb_bg: Color32::from_rgb(0x14, 0x14, 0x16),
    primary_disabled: Color32::from_rgb(0x4A, 0x4A, 0x50),
    primary_hover: Color32::from_rgb(0xE9, 0xE9, 0xED),
    primary_pressed: Color32::from_rgb(0xC9, 0xC9, 0xCF),
    swatch_ring: [255, 255, 255, 40],
    graph_axis: [255, 255, 255, 40],
    graph_fill: [255, 255, 255, 22],
    graph_grid: [255, 255, 255, 18],
    hist_fill: [255, 255, 255, 70],
    ants_a: [0xF2, 0xF2, 0xF4, 255],
    ants_b: [0, 0, 0, 230],
    backdrop: [0, 0, 0, 128],
};

const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xF2, 0xF2, 0xF4),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    card_hi: Color32::from_rgb(0xE8, 0xE8, 0xEC),
    hover: Color32::from_rgb(0xE0, 0xE0, 0xE6),
    pressed: Color32::from_rgb(0xD0, 0xD0, 0xD8),
    inset: Color32::from_rgb(0xE6, 0xE6, 0xEA),
    line: Color32::from_rgb(0xDA, 0xDA, 0xE0),
    line_hi: Color32::from_rgb(0xB0, 0xB0, 0xBA),
    text: Color32::from_rgb(0x1A, 0x1A, 0x1E),
    text_dim: Color32::from_rgb(0x54, 0x54, 0x5E),
    text_faint: Color32::from_rgb(0x86, 0x86, 0x92),
    canvas: Color32::from_rgb(0xD6, 0xD6, 0xDC),
    accent: Color32::from_rgb(0x1A, 0x1A, 0x1E),
    on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    menu_hover: Color32::from_rgb(0xDE, 0xDE, 0xE4),
    dialog_bg: Color32::from_rgb(0xFC, 0xFC, 0xFD),
    checker_a: Color32::from_rgb(0xD8, 0xD8, 0xDD),
    checker_b: Color32::from_rgb(0xF2, 0xF2, 0xF4),
    thumb_bg: Color32::from_rgb(0xE2, 0xE2, 0xE7),
    primary_disabled: Color32::from_rgb(0xC2, 0xC2, 0xCA),
    primary_hover: Color32::from_rgb(0x3A, 0x3A, 0x42),
    primary_pressed: Color32::from_rgb(0x0C, 0x0C, 0x0E),
    swatch_ring: [0, 0, 0, 46],
    graph_axis: [0x1A, 0x1A, 0x1E, 66],
    graph_fill: [0x1A, 0x1A, 0x1E, 26],
    graph_grid: [0x1A, 0x1A, 0x1E, 20],
    hist_fill: [0x1A, 0x1A, 0x1E, 84],
    ants_a: [0x1A, 0x1A, 0x1E, 255],
    ants_b: [255, 255, 255, 240],
    backdrop: [0x1A, 0x1A, 0x1E, 92],
};

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Theme {
    if CURRENT.load(Ordering::Relaxed) == 1 {
        Theme::Light
    } else {
        Theme::Dark
    }
}

fn pal() -> &'static Palette {
    match current() {
        Theme::Dark => &DARK,
        Theme::Light => &LIGHT,
    }
}

/// Switch the active palette. Call [`install`] afterwards to restyle egui.
pub fn set(theme: Theme) {
    CURRENT.store(theme.index(), Ordering::Relaxed);
}

pub fn bg() -> Color32 {
    pal().bg
}
pub fn card() -> Color32 {
    pal().card
}
pub fn card_hi() -> Color32 {
    pal().card_hi
}
pub fn hover() -> Color32 {
    pal().hover
}
pub fn pressed() -> Color32 {
    pal().pressed
}
pub fn inset() -> Color32 {
    pal().inset
}
pub fn line() -> Color32 {
    pal().line
}
pub fn line_hi() -> Color32 {
    pal().line_hi
}
pub fn text() -> Color32 {
    pal().text
}
pub fn text_dim() -> Color32 {
    pal().text_dim
}
pub fn text_faint() -> Color32 {
    pal().text_faint
}
pub fn canvas() -> Color32 {
    pal().canvas
}
/// The primary accent colour (replaces the old constant `WHITE`).
pub fn white() -> Color32 {
    pal().accent
}
/// Ink drawn on top of the accent (replaces the old constant `BLACK`).
pub fn black() -> Color32 {
    pal().on_accent
}
pub fn menu_hover() -> Color32 {
    pal().menu_hover
}
pub fn dialog_bg() -> Color32 {
    pal().dialog_bg
}
pub fn checker_a() -> Color32 {
    pal().checker_a
}
pub fn checker_b() -> Color32 {
    pal().checker_b
}
pub fn thumb_bg() -> Color32 {
    pal().thumb_bg
}
/// Light "paper" checker behind timeline frame thumbnails. It is deliberately
/// the same in both appearances: a transparent cel usually holds dark strokes,
/// and those would vanish on the dark checker used for the canvas.
pub fn frame_thumb_paper() -> (Color32, Color32) {
    (Color32::from_rgb(0xC9, 0xC9, 0xCE), Color32::from_rgb(0xE6, 0xE6, 0xEA))
}
pub fn primary_disabled() -> Color32 {
    pal().primary_disabled
}
pub fn primary_hover() -> Color32 {
    pal().primary_hover
}
pub fn primary_pressed() -> Color32 {
    pal().primary_pressed
}
pub fn swatch_ring() -> Color32 {
    let c = pal().swatch_ring;
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
pub fn graph_axis() -> Color32 {
    let c = pal().graph_axis;
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
pub fn graph_fill() -> Color32 {
    let c = pal().graph_fill;
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
pub fn graph_grid() -> Color32 {
    let c = pal().graph_grid;
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
pub fn hist_fill() -> Color32 {
    let c = pal().hist_fill;
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
pub fn ants_a() -> Color32 {
    let c = pal().ants_a;
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
pub fn ants_b() -> Color32 {
    let c = pal().ants_b;
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
/// Translucent dimmer behind modal dialogs.
pub fn backdrop() -> Color32 {
    let c = pal().backdrop;
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
pub fn is_light() -> bool {
    current() == Theme::Light
}

// ---------------------------------------------------------------------------
// Saved preference
// ---------------------------------------------------------------------------

/// Where the appearance preference lives, following each platform's convention:
/// `%APPDATA%\Sable\settings.ini` on Windows,
/// `~/Library/Application Support/Sable/settings.ini` on macOS and
/// `$XDG_CONFIG_HOME/sable/settings.ini` (or `~/.config/sable/settings.ini`) on Linux.
fn settings_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return Some(
                std::path::PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("Sable")
                    .join("settings.ini"),
            );
        }
    }
    if let Some(dir) = std::env::var_os("APPDATA") {
        return Some(std::path::PathBuf::from(dir).join("Sable").join("settings.ini"));
    }
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        return Some(std::path::PathBuf::from(dir).join("sable").join("settings.ini"));
    }
    std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config").join("sable").join("settings.ini"))
}

/// Read the saved appearance preference (defaults to dark).
pub fn load_saved() -> Theme {
    let Some(path) = settings_path() else { return Theme::Dark };
    match std::fs::read_to_string(path) {
        Ok(text) => {
            if text.lines().any(|l| l.trim().eq_ignore_ascii_case("theme=light")) {
                Theme::Light
            } else {
                Theme::Dark
            }
        }
        Err(_) => Theme::Dark,
    }
}

/// Persist the appearance preference. Failures are ignored: the theme still
/// applies for this session.
pub fn save(theme: Theme) {
    let Some(path) = settings_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let value = match theme {
        Theme::Dark => "theme=dark\n",
        Theme::Light => "theme=light\n",
    };
    let _ = std::fs::write(path, value);
}

// ---------------------------------------------------------------------------
// egui style
// ---------------------------------------------------------------------------

pub fn install(ctx: &egui::Context) {
    let p = pal();
    let light = current() == Theme::Light;
    let mut style = (*ctx.style()).clone();
    style.visuals = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    let v = &mut style.visuals;
    v.override_text_color = Some(p.text);
    v.panel_fill = p.bg;
    v.window_fill = p.dialog_bg;
    v.window_stroke = Stroke::new(1.0_f32, p.line_hi);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(12);
    v.extreme_bg_color = p.inset;
    v.faint_bg_color = p.card;
    v.code_bg_color = p.inset;
    v.selection.bg_fill = accent_alpha(if light { 48 } else { 44 });
    v.selection.stroke = Stroke::new(1.0_f32, accent_alpha(170));
    v.hyperlink_color = p.text;
    if light {
        // The default light visuals tint widgets blue; keep everything monochrome.
        v.widgets.noninteractive.bg_fill = p.card;
        v.widgets.inactive.bg_fill = p.card;
        v.widgets.hovered.bg_fill = p.hover;
        v.widgets.active.bg_fill = p.pressed;
        v.widgets.open.bg_fill = p.card_hi;
    }

    let widgets = &mut v.widgets;
    widgets.noninteractive.bg_fill = p.card;
    widgets.noninteractive.weak_bg_fill = p.card;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    widgets.noninteractive.corner_radius = CornerRadius::same(8);
    widgets.noninteractive.expansion = 0.0;

    widgets.inactive.bg_fill = p.card_hi;
    widgets.inactive.weak_bg_fill = p.card_hi;
    widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.line);
    widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    widgets.inactive.corner_radius = CornerRadius::same(8);
    widgets.inactive.expansion = 0.0;

    widgets.hovered.bg_fill = p.hover;
    widgets.hovered.weak_bg_fill = p.hover;
    widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.line_hi);
    widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.accent);
    widgets.hovered.corner_radius = CornerRadius::same(8);
    widgets.hovered.expansion = 0.0;

    widgets.active.bg_fill = p.pressed;
    widgets.active.weak_bg_fill = p.pressed;
    widgets.active.bg_stroke = Stroke::new(1.0_f32, p.line_hi);
    widgets.active.fg_stroke = Stroke::new(1.0_f32, p.accent);
    widgets.active.corner_radius = CornerRadius::same(8);
    widgets.active.expansion = 0.0;

    widgets.open.bg_fill = p.card_hi;
    widgets.open.weak_bg_fill = p.card_hi;
    widgets.open.bg_stroke = Stroke::new(1.0_f32, p.line_hi);
    widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text);
    widgets.open.corner_radius = CornerRadius::same(8);
    widgets.open.expansion = 0.0;

    v.window_shadow = egui::Shadow {
        offset: [0, 14],
        blur: 36,
        spread: 0,
        color: Color32::from_black_alpha(if light { 46 } else { 130 }),
    };
    v.popup_shadow = egui::Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(if light { 36 } else { 120 }),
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

/// Translucent version of the accent colour, for graph fills and hover tints.
pub fn accent_alpha(alpha: u8) -> Color32 {
    let c = pal().accent;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}
