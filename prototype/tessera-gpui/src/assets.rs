//! Asset source seam for the GPUI spike.
//!
//! The spike shell uses GPUI Kit's bundled icon set for now; this
//! passthrough wrapper is the single place a later task can serve
//! Tessera-owned assets (icons/fonts) without changing `main`.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

/// Delegates every lookup to GPUI Kit's default bundled assets.
pub struct TesseraAssets {
    inner: gpui_kit::assets::Assets,
}

impl TesseraAssets {
    pub fn new() -> Self {
        Self {
            inner: gpui_kit::assets::Assets,
        }
    }
}

impl Default for TesseraAssets {
    fn default() -> Self {
        Self::new()
    }
}

impl AssetSource for TesseraAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        self.inner.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        self.inner.list(path)
    }
}
