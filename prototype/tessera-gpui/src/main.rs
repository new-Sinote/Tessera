//! Tessera GPUI shell — plain-binary entry point (no CEF sandbox
//! bootstrap; `no_sandbox = 1` in this build mode).
//!
//! All startup/hardening logic lives in the library's `run`
//! (`src/lib.rs`), shared with the sandbox-bundle `RunWinMain`
//! entry. This GPUI shell is the production shell since the egui
//! retirement (owner decision, 2026-12-21; parity record in
//! `docs/research/GPUI_UI_REPLICATION.md` §12).

fn main() {
    let code = tessera_gpui::run(std::ptr::null_mut());
    if code != 0 {
        std::process::exit(code);
    }
}
