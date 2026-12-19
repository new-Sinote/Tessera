//! Tessera binary entry point.
//!
//! Without the `sandbox` feature this is the real executable and runs
//! the app directly. With the feature, the shipped executable is CEF's
//! `bootstrap.exe` (see `bundle-cef-app` in the cef crate), which loads
//! `tessera_browser.dll` and calls its exported `RunWinMain`; this
//! binary then only exists so `cargo build` has a bin target matching
//! the package name, exactly like the cefsimple example.

#![cfg_attr(
    all(not(debug_assertions), not(feature = "sandbox")),
    windows_subsystem = "windows"
)]

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(feature = "sandbox")]
    {
        Err("sandbox build: launch via bootstrap.exe + tessera_browser.dll (docs/prototype/bundle-sandbox.ps1), not this binary".into())
    }
    #[cfg(not(feature = "sandbox"))]
    {
        tessera_browser::run_app(std::ptr::null_mut())
    }
}
