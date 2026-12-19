#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod doc;
mod filters;
mod icons;
mod ops;
mod panels;
mod platform;
mod project;
mod psd;
mod theme;
mod ui;
mod xcf;

use eframe::egui;

/// The Sable mark as window / taskbar icon data. On Windows the same icon is
/// also embedded in the executable by `build.rs`; this covers the live window
/// (taskbar, Alt-Tab, X11 / Wayland `_NET_WM_ICON`) and the macOS dock.
fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png")).ok()?.to_rgba8();
    Some(egui::IconData { rgba: img.as_raw().clone(), width: img.width(), height: img.height() })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(platform::initial_size())
        .with_min_inner_size([960.0, 620.0])
        .with_title("Sable")
        .with_app_id("sable");
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Sable",
        options,
        Box::new(|cc| Ok(Box::new(app::Sable::new(cc)))),
    )
}
