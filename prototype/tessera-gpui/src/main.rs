//! Tessera GPUI Kit spike — isolated shell prototype.
//!
//! The egui shell under `prototype/tessera-browser` stays untouched
//! until this spike passes its exit criteria. Current state: the
//! Tarn-pattern shell frame (floating sidebar, classic toolbar,
//! origin chip) is live-wired to Tessera's `Session`, and the CEF
//! child HWND bridge is landed — a real page loads in the native
//! child under the GPUI-owned parent window. The spike is therefore
//! live-capable, but the cutover verdict remains CONDITIONAL NO-GO
//! (see `docs/research/GPUI_UI_REPLICATION.md` §9): Forward, CJK IME,
//! live page-click/dialog checks, and sandbox bundle mode are still
//! unproven.

mod assets;
mod shell;
mod tarn_icon;
mod theme;

use std::borrow::Cow;

use gpui_kit::{AppContext, TaskExt, TitlebarOptions, WindowOptions};

/// Bundled Geist weights (SIL OFL 1.1), registered with GPUI's text
/// system at startup. Bytes are borrowed from the egui shell's assets
/// so the spike ships the same faces without duplicating font files.
const GEIST_FONTS: &[&[u8]] = &[
    include_bytes!("../../tessera-browser/assets/fonts/Geist-Regular.ttf"),
    include_bytes!("../../tessera-browser/assets/fonts/Geist-Medium.ttf"),
    include_bytes!("../../tessera-browser/assets/fonts/Geist-SemiBold.ttf"),
    include_bytes!("../../tessera-browser/assets/fonts/GeistMono-Regular.ttf"),
];

fn main() {
    // Startup hardening parity with the egui shell's `run_app`
    // (final-review Important 3): DLL search-path hardening first,
    // then the CEF helper-process exit, then the single-instance
    // gate, DLL-beside-exe scan, and kill-on-close job. Helpers are
    // this same executable relaunched with `--type=...` and must
    // exit at preflight, before any GPUI window or event loop exists
    // and before touching the single-instance mutex.
    tessera_browser::platform::dll_hardening::apply();
    if let Some(code) = tessera_browser::engine::cef::preflight() {
        std::process::exit(code);
    }
    if let Err(message) = tessera_browser::engine::validate_engine_selection() {
        eprintln!("tessera-gpui-spike: {message}");
        std::process::exit(1);
    }

    // Single-instance gate (same named mutex as the egui shell):
    // a secondary launch activates the existing window and exits
    // before CEF initialization, so the spike can never run beside
    // the egui shell against the shared CEF cache. Parity over
    // convenience — spike + egui simultaneously is no longer
    // possible. The guard binding lives until main returns
    // (process lifetime).
    let _instance_guard = match tessera_browser::platform::single_instance::acquire() {
        Ok(tessera_browser::platform::single_instance::AcquireOutcome::Primary(guard)) => guard,
        Ok(tessera_browser::platform::single_instance::AcquireOutcome::Secondary) => {
            if !tessera_browser::platform::single_instance::activate_existing_instance() {
                eprintln!("tessera-gpui-spike: another instance is already running");
            }
            return;
        }
        Err(message) => {
            eprintln!("tessera-gpui-spike: {message}");
            std::process::exit(1);
        }
    };

    // Report (never block) any unexpected DLL beside the exe.
    // Primary instance only — helpers exited via preflight above.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            tessera_browser::platform::dll_hardening::scan_beside_exe(dir);
        }
    }

    // Kill-on-close job: if this process dies by any means
    // (including force-kill), the kernel reaps CEF helpers too.
    // The binding lives until main returns (process lifetime).
    let _job_guard = tessera_browser::platform::job_object::enter_kill_on_close_job();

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

            theme::apply_system_tarn(cx);

            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Tessera".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| shell::BrowserShell::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
