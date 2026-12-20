//! Stub replacing `gpui_platform_web` 0.3.0 for the Windows-native
//! GPUI spike.
//!
//! Why this exists: gpui-kit's `gpui-pre` feature activates its
//! `gpui_web` dependency (package `gpui_platform_web`, wasm-only) for
//! every target's version resolution, and that crate pins
//! `unicode-properties = "=0.1.3"`. The egui stack in
//! `tessera-browser` needs `unicode-properties ^0.1.5`. Both ranges
//! sit in the same 0.1.x compatibility bucket, so Cargo must unify
//! them into one version — and disjoint ranges cannot unify.
//!
//! This stub has the same package name and version (0.3.0, which
//! satisfies gpui-kit's `=0.3.0` requirement) but no dependencies, so
//! resolution settles on `unicode-properties 0.1.5` from crates.io.
//! The real crate is target-gated to `cfg(target_family = "wasm")`
//! in gpui-kit, so it is never compiled for the Windows target this
//! spike builds. A wasm build would fail against this stub; remove
//! the patch (and deal with the pin) before ever targeting wasm.
