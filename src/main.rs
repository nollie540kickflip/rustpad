#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod editor;
mod platform;
mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Rustpad")
            .with_inner_size([1100.0, 750.0])
            .with_min_inner_size([600.0, 400.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "Rustpad",
        options,
        Box::new(|cc| {
            let loaded_font = platform::fonts::configure_japanese_fonts(&cc.egui_ctx);
            Ok(Box::new(app::EditorApp::new(loaded_font)))
        }),
    )
}
