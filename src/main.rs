#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod doc;
mod filters;
mod icons;
mod ops;
mod panels;
mod platform;
mod project;
mod theme;
mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(platform::initial_size())
            .with_min_inner_size([960.0, 620.0])
            .with_decorations(false)
            .with_title("Sable")
            .with_app_id("sable"),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Sable",
        options,
        Box::new(|cc| Ok(Box::new(app::Sable::new(cc)))),
    )
}
