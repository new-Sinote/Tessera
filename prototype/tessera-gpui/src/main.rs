//! Tessera GPUI shell — plain-binary entry point (no CEF sandbox
//! bootstrap; `no_sandbox = 1` in this build mode).
//!
//! All startup/hardening logic lives in the library's `run`
//! (`src/lib.rs`), shared with the sandbox-bundle `RunWinMain`
//! entry. The Zen-chrome shell itself is feature-complete against
//! the egui parity surface (M0–M7); cutover of the shipping bundle
//! from the egui entry to this shell's entry awaits the owner's
//! review of the live build (M8, `docs/research/GPUI_UI_REPLICATION.md`
//! §12) — the egui shell remains the production bundle until then.

fn main() {
    let code = tessera_gpui::run(std::ptr::null_mut());
    if code != 0 {
        std::process::exit(code);
    }
}
