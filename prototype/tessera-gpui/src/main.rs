//! Tessera GPUI Kit spike — isolated shell prototype.
//!
//! The egui shell under `prototype/tessera-browser` stays untouched
//! until this spike passes its exit criteria. This binary proves the
//! GPUI Kit window + Orbit-style glass theme seam first; sidebar,
//! tabs and the CEF child HWND arrive in later tasks.

mod assets;
mod theme;

use std::borrow::Cow;

use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::{
    div, AppContext, Context, ParentElement, Render, Styled, TaskExt, Window, WindowOptions,
};

/// Bundled Geist weights (SIL OFL 1.1), registered with GPUI's text
/// system at startup. Bytes are borrowed from the egui shell's assets
/// so the spike ships the same faces without duplicating font files.
const GEIST_FONTS: &[&[u8]] = &[
    include_bytes!("../../tessera-browser/assets/fonts/Geist-Regular.ttf"),
    include_bytes!("../../tessera-browser/assets/fonts/Geist-Medium.ttf"),
    include_bytes!("../../tessera-browser/assets/fonts/Geist-SemiBold.ttf"),
    include_bytes!("../../tessera-browser/assets/fonts/GeistMono-Regular.ttf"),
];

/// Empty shell view: the glass backdrop proving window + theme.
struct SpikeView;

impl Render for SpikeView {
    fn render(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        div()
            .flex()
            .size_full()
            .items_center()
            .justify_center()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child("Tessera GPUI spike")
    }
}

fn main() {
    // CEF helper processes are this same executable relaunched with
    // `--type=...`; they must exit here, before any GPUI window or
    // event loop exists. Mirrors the egui shell's startup order.
    if let Some(code) = tessera_browser::engine::cef::preflight() {
        std::process::exit(code);
    }
    if let Err(message) = tessera_browser::engine::validate_engine_selection() {
        eprintln!("tessera-gpui-spike: {message}");
        std::process::exit(1);
    }

    gpui_kit::application()
        .with_assets(assets::TesseraAssets::new())
        .run(|cx| {
            gpui_kit::init(cx);

            // Register Geist before applying the theme's font families.
            // Failure is non-fatal for the spike: GPUI falls back to
            // the platform font and the failure is logged.
            let fonts: Vec<Cow<'static, [u8]>> = GEIST_FONTS
                .iter()
                .map(|bytes| Cow::Borrowed(*bytes))
                .collect();
            if let Err(err) = cx.text_system().add_fonts(fonts) {
                eprintln!("tessera-gpui-spike: Geist font registration failed: {err}");
            }

            theme::apply_system_glass(cx);

            gpui_kit::open_window(WindowOptions::default(), cx, |_window, cx| {
                cx.new(|_| SpikeView)
            })
            .detach_and_log_err(cx);
        });
}
