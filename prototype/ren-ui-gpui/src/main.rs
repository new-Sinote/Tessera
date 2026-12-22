//! Entry point for the standalone Ren UI → GPUI prototype.
//!
//! This binary is a **local UI prototype**, not a browser: it renders an
//! adapted version of Ren Browser's five egui UI files with GPUI and drives a
//! small in-memory model. No web engine, network access, or extension runtime
//! is attached.

fn main() {
    ren_ui_gpui::run();
}
