//! Small platform-specific touches: a standard title bar that follows the
//! dark / light appearance (Windows DWM attributes on Windows, the native
//! window appearance on macOS and the colour-scheme hint on Wayland) and a
//! starting window size that always fits the screen.

use eframe::egui;

/// Choose a comfortable starting window size. [`fit_window`] refines this once
/// egui knows the real scale factor, so this only needs to be a sane default.
pub fn initial_size() -> [f32; 2] {
    [1280.0, 820.0]
}

/// Shrink the window (if needed) so it fits inside the primary monitor's usable
/// area, then centre it. Runs once at start-up using egui's own scale factor.
pub fn fit_window(ctx: &egui::Context) {
    use egui::{pos2, vec2, ViewportCommand};

    // Monitor size in egui points. Windows asks the OS directly (the primary
    // screen); elsewhere the windowing backend's report is used, which may not
    // be available on the very first frame — then the window keeps its default.
    #[cfg(target_os = "windows")]
    let monitor = {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        // Called from the first update(), when egui already knows the window's
        // real scale factor (in CreationContext it is still the 1.0 placeholder).
        let ppp = ctx.pixels_per_point().max(1.0);
        unsafe {
            Some(vec2(
                GetSystemMetrics(SM_CXSCREEN) as f32 / ppp,
                GetSystemMetrics(SM_CYSCREEN) as f32 / ppp,
            ))
        }
    };
    #[cfg(not(target_os = "windows"))]
    let monitor: Option<egui::Vec2> = ctx.input(|i| i.viewport().monitor_size);

    let Some(m) = monitor else { return };
    if m.x < 320.0 || m.y < 240.0 {
        return;
    }
    // Leave a little breathing room for the taskbar, menu bar or dock.
    let w = (m.x - 48.0).clamp(960.0, 1440.0);
    let h = (m.y - 104.0).clamp(620.0, 900.0);
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(w, h)));
    let x = ((m.x - w) * 0.5).max(0.0);
    let y = ((m.y - h) * 0.5 - 12.0).max(0.0);
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(x, y)));
}

/// Paint the standard Windows title bar dark or light (plus the rounded
/// window corners and a matching hairline border on Windows 11).
#[cfg(target_os = "windows")]
fn apply_dwm(hwnd: *mut core::ffi::c_void, light: bool) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    unsafe {
        // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2 (Windows 11+)
        let pref: i32 = 2;
        let _ = DwmSetWindowAttribute(hwnd, 33, &pref as *const i32 as *const _, 4);
        // DWMWA_USE_IMMERSIVE_DARK_MODE = 20 (19 on older Windows 10 builds)
        let dark: i32 = if light { 0 } else { 1 };
        let _ = DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const _, 4);
        // DWMWA_BORDER_COLOR = 34, COLORREF is 0x00BBGGRR
        let border: u32 = if light { 0x00E0_DADA } else { 0x0031_2C2C };
        let _ = DwmSetWindowAttribute(hwnd, 34, &border as *const u32 as *const _, 4);
        // Windows 11: also colour the caption and its text explicitly, so the
        // title bar really flips between dark and light while the app runs.
        let (caption, caption_text): (u32, u32) = if light {
            (0x00F4_F2F2, 0x001E_1A1A)
        } else {
            (0x0019_1717, 0x00F0_EDED)
        };
        let _ = DwmSetWindowAttribute(hwnd, 35, &caption as *const u32 as *const _, 4);
        let _ = DwmSetWindowAttribute(hwnd, 36, &caption_text as *const u32 as *const _, 4);
    }
}

/// Ask the windowing system for a dark or light window frame. On macOS this
/// switches the native title bar (NSAppearance); on Wayland compositors that
/// honour the colour-scheme hint it flips the server-side decorations.
#[cfg(not(target_os = "windows"))]
fn set_window_theme(ctx: &egui::Context, light: bool) {
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if light {
        egui::SystemTheme::Light
    } else {
        egui::SystemTheme::Dark
    }));
}

pub fn round_window(cc: &eframe::CreationContext<'_>) {
    #[cfg(target_os = "windows")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = cc.window_handle() {
            if let RawWindowHandle::Win32(h) = handle.as_raw() {
                apply_dwm(h.hwnd.get() as *mut core::ffi::c_void, crate::theme::is_light());
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        set_window_theme(&cc.egui_ctx, crate::theme::is_light());
    }
}

/// Apply the title bar appearance after the user switches theme.
pub fn set_titlebar_light(ctx: &egui::Context, frame: &eframe::Frame, light: bool) {
    #[cfg(target_os = "windows")]
    {
        let _ = ctx;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = frame.window_handle() {
            if let RawWindowHandle::Win32(h) = handle.as_raw() {
                apply_dwm(h.hwnd.get() as *mut core::ffi::c_void, light);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = frame;
        set_window_theme(ctx, light);
    }
}

/// Translate a shortcut label for the current platform's conventions. On macOS
/// `Ctrl+Shift+Z` is shown as `⇧⌘Z`; everywhere else the text is kept as-is.
pub fn shortcut_label(text: &str) -> String {
    shortcut_label_for(text, cfg!(target_os = "macos"))
}

fn shortcut_label_for(text: &str, mac: bool) -> String {
    if !mac {
        return text.to_string();
    }
    // Combined modifiers first so their glyphs come out in Apple's order
    // (control, option, shift, command), then the single modifiers.
    text.replace("Ctrl+Shift+", "⇧⌘")
        .replace("Ctrl+Alt+", "⌥⌘")
        .replace("Ctrl+", "⌘")
        .replace("Alt+", "⌥")
}

#[cfg(test)]
mod tests {
    use super::shortcut_label_for;

    #[test]
    fn mac_shortcut_glyphs() {
        assert_eq!(shortcut_label_for("Ctrl+Z", true), "⌘Z");
        assert_eq!(shortcut_label_for("Ctrl+Shift+Z", true), "⇧⌘Z");
        assert_eq!(shortcut_label_for("Ctrl+Alt+S", true), "⌥⌘S");
        assert_eq!(shortcut_label_for("Ctrl+Shift+Enter", true), "⇧⌘Enter");
        assert_eq!(shortcut_label_for("Alt+Del", true), "⌥Del");
        assert_eq!(shortcut_label_for("Alt+click to set the source", true), "⌥click to set the source");
        assert_eq!(shortcut_label_for("Delete", true), "Delete");
    }

    #[test]
    fn other_platforms_keep_ctrl_labels() {
        for label in ["Ctrl+Z", "Ctrl+Shift+Z", "Alt+Del", "Delete", ""] {
            assert_eq!(shortcut_label_for(label, false), label);
        }
    }
}
