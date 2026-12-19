//! Small platform-specific touches: a dark standard Windows title bar (with
//! the normal minimise / maximise / close buttons) and a starting window size
//! that always fits the screen.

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

#[allow(unused_variables)]
pub fn round_window(cc: &eframe::CreationContext<'_>) {
    #[cfg(target_os = "windows")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

        if let Ok(handle) = cc.window_handle() {
            if let RawWindowHandle::Win32(h) = handle.as_raw() {
                let hwnd = h.hwnd.get() as *mut core::ffi::c_void;
                unsafe {
                    // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2 (Windows 11+)
                    let pref: i32 = 2;
                    let _ = DwmSetWindowAttribute(hwnd, 33, &pref as *const i32 as *const _, 4);
                    // DWMWA_USE_IMMERSIVE_DARK_MODE = 20
                    let dark: i32 = 1;
                    let _ = DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const _, 4);
                    // DWMWA_BORDER_COLOR = 34, COLORREF is 0x00BBGGRR (#2C2C31)
                    let border: u32 = 0x0031_2C2C;
                    let _ = DwmSetWindowAttribute(hwnd, 34, &border as *const u32 as *const _, 4);
                }
            }
        }
    }
}
