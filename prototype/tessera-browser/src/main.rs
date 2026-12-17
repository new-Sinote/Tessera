//! Tessera browser shell prototype (Phase 2).
//!
//! This binary is a Servo-ready browser *shell*: custom window chrome, tabs,
//! Spaces, omnibox, internal pages and settings. No web engine is attached yet.
//! See `docs/prototype/DEVELOPMENT_REPORT.md` for verified scope and limits.

// Release builds are windowed desktop apps: no console window is spawned.
// Debug builds keep the console so development diagnostics stay visible.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod engine;
mod platform;
mod theme;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    let viewport = egui::ViewportBuilder::default()
        .with_title("Tessera")
        .with_app_id("Tessera")
        .with_inner_size([1440.0, 920.0])
        .with_min_inner_size([1040.0, 680.0])
        .with_decorations(false)
        .with_resizable(true);

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "Tessera",
        options,
        Box::new(|cc| {
            // Lucide icons ship as inline SVG data; register egui's SVG image
            // loader before the first frame rasterises any icon.
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(ui::TesseraApp::new(cc)))
        }),
    )
}
