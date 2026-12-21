//! Tessera browser library: shell, engine bindings, and the CEF
//! sandbox-bootstrap entry point.
//!
//! Layout mirrors the cef-rs `cefsimple` sandbox example: the binary
//! (`main.rs`) is a thin placeholder, and under
//! `--features sandbox` CEF's `bootstrap.exe` loads this library
//! (`tessera_browser.dll`) and calls the exported `RunWinMain`.

#![deny(unsafe_code)]

pub mod app;
pub mod core;
pub mod engine;
pub mod gl_context;
pub mod overlay_spike;
pub mod platform;
pub mod theme;
pub mod ui;

pub use app::{run_app, UserEvent};

/// CEF Windows sandbox bootstrap entry point. `bootstrap.exe` (copied
/// as the application exe by `bundle-cef-app`) loads this DLL and calls
/// `RunWinMain` in every process it launches (browser and helpers);
/// `sandbox_info` is threaded through `cef_execute_process` and
/// `cef_initialize` so Chromium's sandbox token reaches CEF.
///
/// # Safety
/// Called by CEF's bootstrap with its documented argument/pointer
/// conventions (`instance` is the process HINSTANCE, `sandbox_info`
/// is bootstrap-owned and valid for the process lifetime). This
/// function only stores the pointer for later CEF calls on this
/// thread and otherwise runs ordinary safe startup code.
#[cfg(all(windows, feature = "sandbox", not(feature = "gpui-shell")))]
#[allow(unsafe_code)]
#[no_mangle]
pub unsafe extern "C" fn RunWinMain(
    _instance: *mut std::ffi::c_void,
    _command_line: *const u8,
    _command_show: i32,
    sandbox_info: *mut u8,
) -> i32 {
    match app::run_app(sandbox_info) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("tessera: fatal: {error}");
            1
        }
    }
}
