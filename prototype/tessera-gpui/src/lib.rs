//! Tessera GPUI shell library: the Zen-chrome `BrowserShell` plus two
//! entry points — [`run`] for the plain binary (`main.rs`, no sandbox)
//! and the exported `RunWinMain` for the CEF sandbox bundle
//! (`bootstrap.exe` + this crate's cdylib). This is the shipping
//! shell and bundle entry since the egui retirement (2026-12-21);
//! the bundle entry threads CEF's bootstrap `sandbox_info` into the
//! shared engine in `tessera-browser`.

#![deny(unsafe_code)]

pub mod assets;
pub mod shell;
mod tarn_icon;
pub mod theme;
pub mod window_clip;

use std::borrow::Cow;

use gpui_kit::{AppContext, TaskExt, TitlebarOptions, WindowBackgroundAppearance, WindowOptions};

/// Dev switch for comparing backdrops: `TESSERA_BACKDROP=opaque|mica|mica-alt`.
/// The default is Acrylic (`Blurred`).
fn backdrop_from_env() -> WindowBackgroundAppearance {
    match std::env::var("TESSERA_BACKDROP").as_deref() {
        Ok("opaque") => WindowBackgroundAppearance::Opaque,
        Ok("mica") => WindowBackgroundAppearance::MicaBackdrop,
        Ok("mica-alt") => WindowBackgroundAppearance::MicaAltBackdrop,
        _ => WindowBackgroundAppearance::Blurred,
    }
}

/// Bundled Geist weights (SIL OFL 1.1), registered with GPUI's text
/// system at startup. Bytes are borrowed from the shell's assets
/// so the GPUI shell ships the same faces without duplicating files.
const GEIST_FONTS: &[&[u8]] = &[
    include_bytes!("../../tessera-browser/assets/fonts/Geist-Regular.ttf"),
    include_bytes!("../../tessera-browser/assets/fonts/Geist-Medium.ttf"),
    include_bytes!("../../tessera-browser/assets/fonts/Geist-SemiBold.ttf"),
    include_bytes!("../../tessera-browser/assets/fonts/GeistMono-Regular.ttf"),
];

/// Main-window options: native Windows title bar hidden
/// (`appears_transparent`) while the window text stays "Tessera" for the
/// taskbar/Alt-Tab label. Custom controls are drawn by the shell chrome.
fn main_window_options(backdrop: WindowBackgroundAppearance) -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Tessera".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_background: backdrop,
        ..Default::default()
    }
}

/// Runs the GPUI shell to completion and returns a process exit code
/// (0 = clean quit). `sandbox_info` is the bootstrap-owned CEF
/// sandbox context in bundle mode, null in plain-binary mode.
///
/// Startup mirrors the shell's `run_app` (and the plain-binary
/// `main` this replaces): DLL search-path hardening first, then the
/// CEF helper-process exit, then the single-instance gate,
/// DLL-beside-exe scan, and the kill-on-close job. Helpers are this
/// executable relaunched with `--type=...` and must exit at
/// preflight, before any GPUI window or event loop exists and before
/// touching the single-instance mutex.
pub fn run(sandbox_info: *mut u8) -> i32 {
    tessera_browser::platform::dll_hardening::apply();
    tessera_browser::engine::cef::set_sandbox_info(sandbox_info);
    if let Some(code) = tessera_browser::engine::cef::preflight() {
        return code;
    }
    if let Err(message) = tessera_browser::engine::validate_engine_selection() {
        eprintln!("tessera-gpui: {message}");
        return 1;
    }

    // Single-instance gate (same named mutex as the shell): a
    // secondary launch activates the existing window and exits
    // before CEF initialization, so the GPUI shell can never run
    // beside another shell against the shared CEF cache. The guard
    // binding lives until `run` returns (process lifetime).
    let _instance_guard = match tessera_browser::platform::single_instance::acquire() {
        Ok(tessera_browser::platform::single_instance::AcquireOutcome::Primary(guard)) => guard,
        Ok(tessera_browser::platform::single_instance::AcquireOutcome::Secondary) => {
            if !tessera_browser::platform::single_instance::activate_existing_instance() {
                eprintln!("tessera-gpui: another instance is already running");
            }
            return 0;
        }
        Err(message) => {
            eprintln!("tessera-gpui: {message}");
            return 1;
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
    // (including force-kill), the kernel reaps CEF helpers too. The
    // binding lives until `run` returns (process lifetime).
    let _job_guard = tessera_browser::platform::job_object::enter_kill_on_close_job();

    gpui_kit::application()
        .with_assets(assets::TesseraAssets::new())
        .run(|cx| {
            gpui_kit::init(cx);

            // Register Geist before applying the theme's font
            // families. Failure is non-fatal: GPUI falls back to the
            // platform font and the failure is logged.
            let fonts: Vec<Cow<'static, [u8]>> = GEIST_FONTS
                .iter()
                .map(|bytes| Cow::Borrowed(*bytes))
                .collect();
            if let Err(err) = cx.text_system().add_fonts(fonts) {
                eprintln!("tessera-gpui: Geist font registration failed: {err}");
            }

            let backdrop = backdrop_from_env();
            theme::set_glass_active(!matches!(backdrop, WindowBackgroundAppearance::Opaque));
            theme::apply_system_glass(cx);

            let options = main_window_options(backdrop);
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| shell::BrowserShell::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
    0
}

/// CEF Windows sandbox bootstrap entry point for the GPUI bundle:
/// called by `bootstrap.exe` in every process it launches (browser
/// and helpers); `sandbox_info` is bootstrap-owned and valid for
/// the process lifetime. Only compiled under `--features sandbox`;
/// the bundle DLL exports exactly this one `RunWinMain` (the egui
/// shell's entry was retired with the shell, 2026-12-21).
///
/// # Safety
/// Called by CEF's bootstrap with its documented argument/pointer
/// conventions (`instance` is the process HINSTANCE, `sandbox_info`
/// is bootstrap-owned and valid for the process lifetime). This
/// function only stores the pointer for later CEF calls on this
/// thread and otherwise runs ordinary safe startup code.
#[cfg(all(windows, feature = "sandbox"))]
#[no_mangle]
#[allow(unsafe_code)] // Approved CEF sandbox entry point; # Safety contract above.
pub unsafe extern "C" fn RunWinMain(
    _instance: *mut std::ffi::c_void,
    _command_line: *const u8,
    _command_show: i32,
    sandbox_info: *mut u8,
) -> i32 {
    run(sandbox_info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_window_keeps_title_but_hides_native_bar() {
        let options = main_window_options(WindowBackgroundAppearance::Blurred);
        let titlebar = options.titlebar.expect("titlebar options present");
        assert!(titlebar.appears_transparent, "native bar must be hidden");
        assert_eq!(
            titlebar.title.as_deref(),
            Some("Tessera"),
            "taskbar label preserved"
        );
    }
}
