//! Tessera browser library: core session/settings/storage/vault,
//! the CEF engine, and platform glue.
//!
//! The shipping shell is GPUI (`prototype/tessera-gpui`), which also
//! provides the sandbox bundle's `RunWinMain` entry point and
//! threads CEF's bootstrap `sandbox_info` through this crate's
//! engine. The egui shell that used to live here was retired
//! 2026-12-21 (owner decision); its source remains in git history.

#![deny(unsafe_code)]

pub mod core;
pub mod engine;
pub mod platform;

/// WebExtension runtime (ported Ren stack, MPL-2.0 edition-2024 crate).
pub use tessera_extensions as extensions;

pub use engine::UserEvent;
