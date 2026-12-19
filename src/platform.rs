//! Small platform-specific touches: a standard Windows title bar that follows
//! the dark / light appearance (with the normal minimise / maximise / close
//! buttons) and a starting window size that always fits the screen.

/// Choose a comfortable starting window size. [`fit_window`] refines this once
/// egui knows the real scale factor, so this only needs to be a sane default.
pub fn initial_size() -> [f32; 2] {
    [1280.0, 820.0]
}

/// Shrink the window (if needed) so it fits inside the primary monitor's usable
/// area, then centre it. Runs once at start-up using egui's own scale factor.
#[allow(unused_variables)]
pub fn fit_window(ctx: &eframe::egui::Context) {
    #[cfg(target_os = "windows")]
    {
        use eframe::egui::{pos2, vec2, ViewportCommand};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

        // Called from the first update(), when egui already knows the window's
        // real scale factor (in CreationContext it is still the 1.0 placeholder).
        let ppp = ctx.pixels_per_point().max(1.0);
        let (sw, sh) = unsafe {
            (
                GetSystemMetrics(SM_CXSCREEN) as f32 / ppp,
                GetSystemMetrics(SM_CYSCREEN) as f32 / ppp,
            )
        };
        // Leave a little breathing room for the taskbar and screen edges.
        let w = (sw - 48.0).clamp(960.0, 1440.0);
        let h = (sh - 104.0).clamp(620.0, 900.0);
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(w, h)));
        let x = ((sw - w) * 0.5).max(0.0);
        let y = ((sh - h) * 0.5 - 12.0).max(0.0);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(x, y)));
    }
}

/// Paint the standard Windows title bar dark or light (plus the rounded
/// window corners and a matching hairline border on Windows 11).
#[allow(unused_variables)]
fn apply_dwm(hwnd: *mut core::ffi::c_void, light: bool) {
    #[cfg(target_os = "windows")]
    {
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
}

#[allow(unused_variables)]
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
}

/// Re-apply the title bar appearance after the user switches theme.
#[allow(unused_variables)]
pub fn set_titlebar_light(frame: &eframe::Frame, light: bool) {
    #[cfg(target_os = "windows")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = frame.window_handle() {
            if let RawWindowHandle::Win32(h) = handle.as_raw() {
                apply_dwm(h.hwnd.get() as *mut core::ffi::c_void, light);
            }
        }
    }
}
