//! Asset source seam for the GPUI spike.
//!
//! Tarn's copied icon set (`icons/<glyph>.svg`, embedded from
//! `assets/icons/`) is served first; every other lookup delegates
//! to GPUI Kit's bundled assets.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

use crate::tarn_icon;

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
        if let Some(bytes) = tarn_icon::bytes(path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        self.inner.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut out = self.inner.list(path)?;
        for icon in tarn_icon::Icon::ALL {
            let icon_path = icon.path();
            if icon_path.starts_with(path) {
                out.push(SharedString::from(icon_path));
            }
        }
        Ok(out)
    }
}
