//! Tessera WebExtension runtime.
//!
//! Ported from Ren Browser's extension stack (`ren-ext-core`,
//! `ren-ext-bridge`, `ren-ext-host`; MPL-2.0 — see `LICENSE` beside
//! this crate and per-file headers). CEF 158 exposes no extension
//! APIs, so this crate is the extension runtime; `tessera-browser`
//! hosts it on CEF through the host's `BrowserOps` trait.
//!
//! Edition 2024 is required: the ported code uses let-chains.

pub mod bridge;
pub mod core;
pub mod host;
