/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! GPUI translation of Ren Browser's `src/ui/theme.rs` (MPL-2.0).
//!
//! Each workspace has a hue; the window background is a soft gradient in
//! that hue, the way Zen colours its workspaces. Colour maths stays in plain
//! `f32`/`u8` so it can be unit tested without a GPUI window.

use std::borrow::Cow;

/// Tessera Zen-glass sidebar geometry, in logical points (measured from
/// `prototype/tessera-gpui/src/theme.rs`). Only the sidebar adopts these;
/// the page card and overlays keep Ren's palette and metrics.
pub const SIDEBAR_WIDTH: f32 = 271.0;
/// Outer margin around the page card, in logical points.
pub const MARGIN: f32 = 8.0;
/// Corner radius of the page card, in logical points.
pub const CARD_RADIUS: u8 = 10;
/// Embedded font family used by the restyled sidebar (SIL OFL 1.1).
pub const GEIST_FONT: &str = "Geist";
/// Preferred UI font for the untouched Ren surfaces (Windows Segoe UI).
pub const FONT_FAMILY: &str = "Segoe UI";

/// Sidebar inner padding left (the column is flush to the window edge).
pub const SIDEBAR_PAD_LEFT: f32 = 7.0;
/// Sidebar inner padding right.
pub const SIDEBAR_PAD_RIGHT: f32 = 4.0;

/// Sidebar header row height.
pub const HEADER_HEIGHT: f32 = 42.0;
/// Toolbar button edge length (header, URL actions, footer).
pub const TOOLBAR_BUTTON: f32 = 28.0;
/// Header toolbar button edge length.
pub const HEADER_BUTTON: f32 = TOOLBAR_BUTTON;
/// Window control edge length inside the width-capped sidebar header.
pub const WINDOW_CONTROL_BUTTON: f32 = 24.0;
/// Gap between header toolbar buttons.
pub const HEADER_GAP: f32 = 8.0;

/// Search / URL pill height.
pub const URLBAR_HEIGHT: f32 = 36.0;
/// Search / URL pill corner radius.
pub const URLBAR_RADIUS: f32 = 6.5;
/// Search / URL pill inner padding left.
pub const URLBAR_PAD_LEFT: f32 = 9.0;
/// Search / URL pill inner padding right.
pub const URLBAR_PAD_RIGHT: f32 = 8.0;
/// Gap between the URL pill's icon, host text, Shield and Star.
pub const URLBAR_ICON_GAP: f32 = 12.0;

/// Essentials tile height.
pub const ESSENTIAL_TILE_HEIGHT: f32 = 37.0;
/// Gap between equal-width Essentials tiles.
pub const ESSENTIAL_TILE_GAP: f32 = 7.0;
/// Essentials tile corner radius.
pub const ESSENTIAL_TILE_RADIUS: f32 = 6.5;
/// Gap from the URL pill (or extension action row) to Essentials.
pub const URLBAR_TO_TILES_GAP: f32 = 7.0;
/// Gap from the URL pill to the Space label when there are no tiles.
pub const URLBAR_TO_SPACE_GAP: f32 = 21.0;
/// Gap from Essentials tiles to the Space label.
pub const TILES_TO_SPACE_GAP: f32 = 23.0;
/// Gap from the Space label (or tiles) to the New Tab row.
pub const SPACE_TO_FIRST_ROW_GAP: f32 = 15.0;

/// Tab row height.
pub const TAB_ROW_HEIGHT: f32 = 36.0;
/// Tab row inner padding left.
pub const TAB_PAD_LEFT: f32 = 8.0;
/// Tab avatar slot edge length.
pub const TAB_FAVICON_SIZE: f32 = 16.0;
/// Gap between tab row avatar, title and affordances.
pub const TAB_ICON_GAP: f32 = 10.0;
/// Gap between consecutive tab rows.
pub const TAB_ROW_GAP: f32 = 4.0;
/// Gap from the New Tab row to its hairline divider.
pub const TAB_TO_DIVIDER_GAP: f32 = 13.0;
/// Gap below the hairline divider before the tab list.
pub const DIVIDER_TO_NEWTAB_GAP: f32 = 24.0;

/// Sidebar footer height.
pub const FOOTER_HEIGHT: f32 = 38.0;
/// Footer bottom padding.
pub const FOOTER_PAD_BOTTOM: f32 = 11.0;
/// Space dot hit-button edge length.
pub const FOOTER_BUTTON: f32 = 24.0;
/// Footer inner padding left.
pub const FOOTER_EDGE_LEFT: f32 = 4.0;
/// Footer inner padding right.
pub const FOOTER_EDGE_RIGHT: f32 = 6.0;

/// Row / button corner radius.
pub const RADIUS_ROW: f32 = 6.5;
/// Essentials tile corner radius.
pub const RADIUS_TILE: f32 = 6.5;
/// Floating panel (compact sidebar) corner radius.
pub const RADIUS_PANEL: f32 = 12.0;

/// Dark Zen-glass sidebar tokens (`0xRRGGBBAA`), measured from
/// `prototype/tessera-gpui/src/theme.rs`.
pub const BG_SIDEBAR_OPAQUE: u32 = 0x131313FF;
/// Translucent dark glass used by the flush sidebar over the workspace ground.
pub const BG_SIDEBAR_GLASS: u32 = 0x24271D5C;
/// Opaque dark page-card fallback (opaque backdrop mode).
pub const BG_CARD_OPAQUE: u32 = 0x1F1F1FFF;
/// Translucent page-card glass over the OS backdrop.
pub const BG_CARD_GLASS: u32 = 0xFFFFFF1A;
/// Search / URL pill surface.
pub const SURFACE_URLBAR: u32 = 0xFFFFFF1D;
/// Inactive Essentials tile surface.
pub const SURFACE_TILE: u32 = 0xFFFFFF1A;
/// Active Essentials tile / active tab row surface.
pub const SURFACE_TAB_ACTIVE: u32 = 0xFFFFFF21;
/// Hairline dividers and compact panel edge.
pub const SURFACE_DIVIDER: u32 = 0xFFFFFF1A;
/// Hover wash for rows, tiles and buttons.
pub const HOVER_WASH: u32 = 0xFFFFFF10;
/// Pressed wash token (kept for parity with the design system).
pub const PRESSED_WASH: u32 = 0xFFFFFF24;
/// Primary sidebar text.
pub const TEXT_PRIMARY: u32 = 0xCBD0D4FF;
/// Secondary sidebar text.
pub const TEXT_SECONDARY: u32 = 0xC8CDD1FF;
/// Muted sidebar text and icons (placeholder, labels, affordances).
pub const TEXT_MUTED: u32 = 0x929598FF;
/// Micro text token (kept for parity with the design system).
pub const TEXT_MICRO: u32 = 0x6E7072FF;
/// Warm accent used by the caret.
pub const ACCENT: u32 = 0xFF8A5CFF;
/// Space dot: Amber.
pub const SPACE_AMBER: u32 = 0xFF9F0AFF;
/// Space dot: Teal.
pub const SPACE_TEAL: u32 = 0x30D158FF;
/// Space dot: Violet.
pub const SPACE_VIOLET: u32 = 0x5E5CE6FF;

use std::sync::atomic::{AtomicBool, Ordering};

/// Straight-alpha RGBA8 colour matching egui's `Color32` channel layout.
///
/// Unlike egui's `Color32`, the channels are not premultiplied by alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Color32 {
    /// Red channel, `0..=255`.
    pub r: u8,
    /// Green channel, `0..=255`.
    pub g: u8,
    /// Blue channel, `0..=255`.
    pub b: u8,
    /// Straight alpha channel, `0..=255`.
    pub a: u8,
}

impl Color32 {
    /// Fully transparent black.
    pub const TRANSPARENT: Self = Self::from_rgba(0, 0, 0, 0);
    /// Opaque white.
    pub const WHITE: Self = Self::from_rgb(255, 255, 255);

    /// Opaque colour from 8-bit RGB channels.
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Colour from 8-bit RGBA channels with straight alpha.
    pub const fn from_rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Compatibility constructor mirroring Ren's port; stores the fields
    /// unchanged, since this type keeps straight-alpha channels.
    pub const fn from_rgba_premultiplied(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// White with the given alpha.
    pub const fn from_white_alpha(a: u8) -> Self {
        Self {
            r: 255,
            g: 255,
            b: 255,
            a,
        }
    }

    /// Black with the given alpha.
    pub const fn from_black_alpha(a: u8) -> Self {
        Self {
            r: 0,
            g: 0,
            b: 0,
            a,
        }
    }

    /// Opaque gray from a single 8-bit channel value.
    pub const fn from_gray(value: u8) -> Self {
        Self {
            r: value,
            g: value,
            b: value,
            a: 255,
        }
    }

    /// Multiplies every straight channel (including alpha) by `factor`, then
    /// rounds and clamps to `0..=255`.
    ///
    /// This is a simple sRGB-space scale rather than egui's premultiplied
    /// `gamma_multiply`; non-finite values saturate to zero.
    pub fn gamma_multiply(self, factor: f32) -> Self {
        let scale = |channel: u8| (channel as f32 * factor).round().clamp(0.0, 255.0) as u8;
        Self {
            r: scale(self.r),
            g: scale(self.g),
            b: scale(self.b),
            a: scale(self.a),
        }
    }

    /// Converts to GPUI's straight-alpha `Rgba` with channels in `0.0..=1.0`.
    pub fn to_rgba(self) -> gpui::Rgba {
        gpui::Rgba {
            r: self.r as f32 / 255.0,
            g: self.g as f32 / 255.0,
            b: self.b as f32 / 255.0,
            a: self.a as f32 / 255.0,
        }
    }
}

impl From<Color32> for gpui::Rgba {
    fn from(color: Color32) -> Self {
        color.to_rgba()
    }
}

impl From<Color32> for gpui::Hsla {
    fn from(color: Color32) -> Self {
        gpui::Hsla::from(color.to_rgba())
    }
}

impl From<Color32> for gpui::Background {
    fn from(color: Color32) -> Self {
        gpui::Background::from(color.to_rgba())
    }
}

impl From<Color32> for gpui::Fill {
    fn from(color: Color32) -> Self {
        gpui::Fill::from(color.to_rgba())
    }
}

/// Converts a `0xRRGGBBAA` design token into straight-alpha [`Color32`].
pub const fn rgba_u32(hex: u32) -> Color32 {
    Color32::from_rgba(
        (hex >> 24) as u8,
        (hex >> 16) as u8,
        (hex >> 8) as u8,
        hex as u8,
    )
}

const fn mix_channel(base: u8, tint: u8, percent: u32) -> u8 {
    ((base as u32 * (100 - percent) + tint as u32 * percent) / 100) as u8
}

/// Mixes `tint` into `base` by `percent` (floor rounding, matching
/// Tessera's Space backdrop maths) while keeping `base.a` unchanged.
pub const fn mix_rgb(base: Color32, tint: Color32, percent: u8) -> Color32 {
    let p = if percent > 100 { 100 } else { percent } as u32;
    Color32::from_rgba(
        mix_channel(base.r, tint.r, p),
        mix_channel(base.g, tint.g, p),
        mix_channel(base.b, tint.b, p),
        base.a,
    )
}

/// Deterministic Space dot colour for a workspace position: Amber, Teal,
/// Violet cycling in sidebar order.
pub const fn space_dot_color(index: usize) -> Color32 {
    match index % 3 {
        0 => rgba_u32(SPACE_AMBER),
        1 => rgba_u32(SPACE_TEAL),
        _ => rgba_u32(SPACE_VIOLET),
    }
}

/// Scales a colour's straight alpha channel by `factor` without changing its
/// RGB channels (used for dimmed rows, inactive Space dots and disabled glyphs).
pub fn scale_alpha(color: Color32, factor: f32) -> Color32 {
    let a = (color.a as f32 * factor).round().clamp(0.0, 255.0) as u8;
    Color32 { a, ..color }
}

/// Sidebar ground for the workspace at `space_index`.
///
/// The flush sidebar uses the translucent dark glass token with 6% Space
/// tint (as in Tessera's measured glass composite) while an OS backdrop is
/// active; opaque mode and the floating compact panel use the opaque token
/// (still tinted 6%) so nothing behind can wash out the text.
pub fn sidebar_ground(space_index: usize, compact: bool) -> Color32 {
    let base = if compact || !is_glass_active() {
        rgba_u32(BG_SIDEBAR_OPAQUE)
    } else {
        rgba_u32(BG_SIDEBAR_GLASS)
    };
    mix_rgb(base, space_dot_color(space_index), 6)
}

static GLASS_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Records whether an OS backdrop (Acrylic/Mica) shows through the window.
pub fn set_glass_active(on: bool) {
    GLASS_ACTIVE.store(on, Ordering::Relaxed);
}

/// Whether an OS backdrop is active. Set once at startup in `lib.rs`
/// before the first render; the default is glass (Acrylic) on.
pub fn is_glass_active() -> bool {
    GLASS_ACTIVE.load(Ordering::Relaxed)
}

/// Window/page ground: clear (backdrop shows through) in glass mode,
/// otherwise the opaque themed card token.
pub fn page_ground() -> Color32 {
    if is_glass_active() {
        Color32::TRANSPARENT
    } else {
        rgba_u32(BG_CARD_OPAQUE)
    }
}

/// Workspace palette derived from a hue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Background gradient corners: top-left, top-right, bottom-left, bottom-right.
    pub bg: [Color32; 4],
    /// Primary text colour.
    pub text: Color32,
    /// Dimmed secondary text colour.
    pub text_dim: Color32,
    /// Faint tertiary text colour.
    pub text_faint: Color32,
    /// Hover wash.
    pub hover: Color32,
    /// Active/pressed wash.
    pub active: Color32,
    /// Hue-driven accent colour.
    pub accent: Color32,
    /// Input field fill.
    pub field: Color32,
    /// Page card border.
    pub card_border: Color32,
    /// Panel fill.
    pub panel: Color32,
    /// Panel border.
    pub panel_border: Color32,
    /// Separator hairline.
    pub separator: Color32,
    /// Destructive/danger colour.
    pub danger: Color32,
}

/// HSL to sRGB. `h` in degrees, `s` and `l` in `0..=1`.
pub fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let h = h.rem_euclid(360.0) / 360.0;
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |mut t: f32| {
        t = t.rem_euclid(1.0);
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    Color32::from_rgb(channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0))
}

impl Palette {
    /// Builds the workspace palette for `hue` in degrees.
    pub fn for_hue(hue: f32) -> Self {
        Self {
            bg: [
                hsl(hue, 0.30, 0.17),
                hsl(hue + 25.0, 0.26, 0.14),
                hsl(hue - 20.0, 0.24, 0.12),
                hsl(hue + 45.0, 0.28, 0.15),
            ],
            text: Color32::from_rgb(0xEC, 0xEC, 0xF1),
            text_dim: Color32::from_rgb(0xA9, 0xAB, 0xB8),
            text_faint: Color32::from_rgb(0x74, 0x77, 0x86),
            hover: Color32::from_white_alpha(14),
            active: Color32::from_white_alpha(30),
            accent: hsl(hue, 0.70, 0.68),
            field: Color32::from_white_alpha(16),
            card_border: Color32::from_white_alpha(18),
            panel: hsl(hue, 0.16, 0.13),
            panel_border: Color32::from_white_alpha(22),
            separator: Color32::from_white_alpha(20),
            danger: Color32::from_rgb(0xF0, 0x6A, 0x6A),
        }
    }

    /// The background colour at normalised gradient coordinates `(u, v)`,
    /// both clamped to `0..=1`.
    pub fn bg_at_uv(&self, u: f32, v: f32) -> Color32 {
        let u = u.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let top = lerp_color(self.bg[0], self.bg[1], u);
        let bottom = lerp_color(self.bg[2], self.bg[3], u);
        lerp_color(top, bottom, v)
    }

    /// The background colour at `pos` inside `screen`, matching
    /// [`paint_background`].
    pub fn bg_at(
        &self,
        screen: gpui::Bounds<gpui::Pixels>,
        pos: gpui::Point<gpui::Pixels>,
    ) -> Color32 {
        let width = screen.size.width.as_f32().max(1.0);
        let height = screen.size.height.as_f32().max(1.0);
        let u = ((pos.x.as_f32() - screen.origin.x.as_f32()) / width).clamp(0.0, 1.0);
        let v = ((pos.y.as_f32() - screen.origin.y.as_f32()) / height).clamp(0.0, 1.0);
        self.bg_at_uv(u, v)
    }
}

/// Linearly interpolates all four straight RGBA channels, rounding each.
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a))
}

/// Blends two palettes (for the workspace-switch animation).
///
/// The four background corners, `accent`, and `panel` are interpolated;
/// every other field is copied from `b`, matching Ren's port.
pub fn lerp_palette(a: &Palette, b: &Palette, t: f32) -> Palette {
    let mut out = *b;
    for (corner, (from, to)) in out.bg.iter_mut().zip(a.bg.iter().zip(b.bg.iter())) {
        *corner = lerp_color(*from, *to, t);
    }
    out.accent = lerp_color(a.accent, b.accent, t);
    out.panel = lerp_color(a.panel, b.panel, t);
    out
}

/// Fills `bounds` with the palette's gradient as a `6 x 6` grid of solid
/// quads, each coloured at its cell centre.
///
/// A small grid keeps it close to a true bilinear gradient, so
/// [`Palette::bg_at`] matches what is on screen (used for the card's
/// corners). The last column and row use the exact right/bottom edge so the
/// fill never leaves a seam.
pub fn paint_background(
    window: &mut gpui::Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    palette: &Palette,
) {
    const STEPS: usize = 6;
    let origin_x = bounds.origin.x.as_f32();
    let origin_y = bounds.origin.y.as_f32();
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    let right = origin_x + width;
    let bottom = origin_y + height;

    for row in 0..STEPS {
        let y0 = if row == 0 {
            origin_y
        } else {
            origin_y + height * row as f32 / STEPS as f32
        };
        let y1 = if row + 1 == STEPS {
            bottom
        } else {
            origin_y + height * (row + 1) as f32 / STEPS as f32
        };
        let v = (row as f32 + 0.5) / STEPS as f32;
        for col in 0..STEPS {
            let x0 = if col == 0 {
                origin_x
            } else {
                origin_x + width * col as f32 / STEPS as f32
            };
            let x1 = if col + 1 == STEPS {
                right
            } else {
                origin_x + width * (col + 1) as f32 / STEPS as f32
            };
            let u = (col as f32 + 0.5) / STEPS as f32;
            let color = palette.bg_at_uv(u, v);
            let cell = gpui::Bounds::from_corners(
                gpui::point(gpui::px(x0), gpui::px(y0)),
                gpui::point(gpui::px(x1), gpui::px(y1)),
            );
            window.paint_quad(gpui::fill(cell, color));
        }
    }
}

/// Registers the bundled Geist weights (SIL OFL 1.1, used by the restyled
/// sidebar) and Windows' Segoe UI fonts (used by the untouched Ren surfaces)
/// with GPUI.
///
/// Geist bytes are embedded from `assets/fonts/`; Segoe is read from the
/// system when present. Missing system files are ignored and failures are
/// logged to stderr; this function never panics.
pub fn register_fonts(cx: &mut gpui::App) {
    const GEIST_FONTS: [&[u8]; 3] = [
        include_bytes!("../../assets/fonts/Geist-Regular.ttf"),
        include_bytes!("../../assets/fonts/Geist-Medium.ttf"),
        include_bytes!("../../assets/fonts/Geist-SemiBold.ttf"),
    ];

    let mut fonts: Vec<Cow<'static, [u8]>> = GEIST_FONTS
        .iter()
        .map(|bytes| Cow::Borrowed(*bytes))
        .collect();
    let candidates: &[&str] = if cfg!(windows) {
        &[
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "C:\\Windows\\Fonts\\seguisym.ttf",
        ]
    } else {
        &[]
    };
    for &path in candidates {
        match std::fs::read(path) {
            Ok(bytes) => fonts.push(Cow::Owned(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => eprintln!("ren-ui: failed to read system font {path}: {error}"),
        }
    }
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("ren-ui: failed to register fonts: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f32, expected: f32, tolerance: f32) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "expected {expected} +/- {tolerance}, got {actual}"
        );
    }

    fn screen_bounds() -> gpui::Bounds<gpui::Pixels> {
        gpui::Bounds::from_corners(
            gpui::point(gpui::px(10.0), gpui::px(20.0)),
            gpui::point(gpui::px(210.0), gpui::px(120.0)),
        )
    }

    #[test]
    fn hsl_primaries_grays_and_wrap() {
        assert_eq!(hsl(0.0, 1.0, 0.5), Color32::from_rgb(255, 0, 0));
        assert_eq!(hsl(120.0, 1.0, 0.5), Color32::from_rgb(0, 255, 0));
        assert_eq!(hsl(240.0, 1.0, 0.5), Color32::from_rgb(0, 0, 255));
        assert_eq!(hsl(360.0, 1.0, 0.5), hsl(0.0, 1.0, 0.5));
        assert_eq!(hsl(-120.0, 1.0, 0.5), hsl(240.0, 1.0, 0.5));
        assert_eq!(hsl(45.0, 0.0, 0.5), Color32::from_gray(128));
        assert_eq!(hsl(200.0, 0.0, 0.0), Color32::from_rgb(0, 0, 0));
        assert_eq!(hsl(200.0, 0.0, 1.0), Color32::from_rgb(255, 255, 255));
    }

    #[test]
    fn palette_for_hue_is_dark_and_uses_hue_accent() {
        let hue = 205.0;
        let palette = Palette::for_hue(hue);
        for corner in palette.bg {
            let mean = (corner.r as f32 + corner.g as f32 + corner.b as f32) / (3.0 * 255.0);
            assert!(
                (0.1..0.2).contains(&mean),
                "background corner {corner:?} has mean channel {mean}, expected a dark tone"
            );
            assert_eq!(corner.a, 255);
        }
        assert_eq!(palette.bg[0], hsl(hue, 0.30, 0.17));
        assert_eq!(palette.bg[1], hsl(hue + 25.0, 0.26, 0.14));
        assert_eq!(palette.bg[2], hsl(hue - 20.0, 0.24, 0.12));
        assert_eq!(palette.bg[3], hsl(hue + 45.0, 0.28, 0.15));
        assert_eq!(palette.accent, hsl(hue, 0.70, 0.68));
        assert_eq!(palette.panel, hsl(hue, 0.16, 0.13));

        assert_eq!(palette.text, Color32::from_rgb(0xEC, 0xEC, 0xF1));
        assert_eq!(palette.text_dim, Color32::from_rgb(0xA9, 0xAB, 0xB8));
        assert_eq!(palette.text_faint, Color32::from_rgb(0x74, 0x77, 0x86));
        assert_eq!(palette.hover, Color32::from_white_alpha(14));
        assert_eq!(palette.active, Color32::from_white_alpha(30));
        assert_eq!(palette.field, Color32::from_white_alpha(16));
        assert_eq!(palette.card_border, Color32::from_white_alpha(18));
        assert_eq!(palette.panel_border, Color32::from_white_alpha(22));
        assert_eq!(palette.separator, Color32::from_white_alpha(20));
        assert_eq!(palette.danger, Color32::from_rgb(0xF0, 0x6A, 0x6A));
    }

    #[test]
    fn bg_at_corners_match_palette_and_clamp_outside() {
        let palette = Palette::for_hue(270.0);
        let screen = screen_bounds();
        let at = |x: f32, y: f32| palette.bg_at(screen, gpui::point(gpui::px(x), gpui::px(y)));

        assert_eq!(at(10.0, 20.0), palette.bg[0]);
        assert_eq!(at(210.0, 20.0), palette.bg[1]);
        assert_eq!(at(10.0, 120.0), palette.bg[2]);
        assert_eq!(at(210.0, 120.0), palette.bg[3]);

        assert_eq!(at(-500.0, -500.0), palette.bg[0]);
        assert_eq!(at(9999.0, -500.0), palette.bg[1]);
        assert_eq!(at(-500.0, 9999.0), palette.bg[2]);
        assert_eq!(at(9999.0, 9999.0), palette.bg[3]);

        assert_eq!(palette.bg_at_uv(-1.0, -1.0), palette.bg[0]);
        assert_eq!(palette.bg_at_uv(2.0, 2.0), palette.bg[3]);

        let zero = gpui::Bounds::from_corners(
            gpui::point(gpui::px(5.0), gpui::px(5.0)),
            gpui::point(gpui::px(5.0), gpui::px(5.0)),
        );
        assert_eq!(
            palette.bg_at(zero, gpui::point(gpui::px(5.0), gpui::px(5.0))),
            palette.bg[0]
        );
    }

    #[test]
    fn bg_at_uv_matches_bilinear_gradient() {
        let palette = Palette::for_hue(140.0);
        let (u, v) = (0.25, 0.75);
        let top = lerp_color(palette.bg[0], palette.bg[1], u);
        let bottom = lerp_color(palette.bg[2], palette.bg[3], u);
        let expected = lerp_color(top, bottom, v);
        assert_eq!(palette.bg_at_uv(u, v), expected);
        assert_eq!(palette.bg_at_uv(0.0, 0.0), palette.bg[0]);
        assert_eq!(palette.bg_at_uv(1.0, 0.0), palette.bg[1]);
        assert_eq!(palette.bg_at_uv(0.0, 1.0), palette.bg[2]);
        assert_eq!(palette.bg_at_uv(1.0, 1.0), palette.bg[3]);
    }

    #[test]
    fn lerp_color_endpoints_midpoint_and_alpha() {
        let a = Color32::from_rgba(0, 100, 200, 10);
        let b = Color32::from_rgba(100, 200, 0, 250);
        assert_eq!(lerp_color(a, b, 0.0), a);
        assert_eq!(lerp_color(a, b, 1.0), b);
        assert_eq!(lerp_color(a, b, 0.5), Color32::from_rgba(50, 150, 100, 130));
        assert_eq!(lerp_color(a, b, 0.25), Color32::from_rgba(25, 125, 150, 70));
    }

    #[test]
    fn lerp_palette_endpoints_midpoint_and_copied_fields() {
        let a = Palette::for_hue(30.0);
        let mut b = Palette::for_hue(220.0);
        b.text = Color32::from_rgb(1, 2, 3);
        b.separator = Color32::from_white_alpha(99);

        let start = lerp_palette(&a, &b, 0.0);
        for (actual, expected) in start.bg.iter().zip(a.bg.iter()) {
            assert_eq!(*actual, *expected);
        }
        assert_eq!(start.accent, a.accent);
        assert_eq!(start.panel, a.panel);
        assert_eq!(start.text, b.text);
        assert_eq!(start.separator, b.separator);

        let end = lerp_palette(&a, &b, 1.0);
        assert_eq!(end, b);

        let mid = lerp_palette(&a, &b, 0.5);
        for ((actual, from), to) in mid.bg.iter().zip(a.bg.iter()).zip(b.bg.iter()) {
            assert_eq!(*actual, lerp_color(*from, *to, 0.5));
        }
        assert_eq!(mid.accent, lerp_color(a.accent, b.accent, 0.5));
        assert_eq!(mid.panel, lerp_color(a.panel, b.panel, 0.5));
        assert_eq!(mid.text, b.text);
        assert_eq!(mid.danger, b.danger);
    }

    #[test]
    fn color_constructors_and_gamma_multiply() {
        assert_eq!(Color32::TRANSPARENT, Color32::from_rgba(0, 0, 0, 0));
        assert_eq!(Color32::default(), Color32::TRANSPARENT);
        assert_eq!(Color32::WHITE, Color32::from_rgb(255, 255, 255));
        assert_eq!(
            Color32::from_white_alpha(14),
            Color32::from_rgba(255, 255, 255, 14)
        );
        assert_eq!(
            Color32::from_black_alpha(20),
            Color32::from_rgba(0, 0, 0, 20)
        );
        assert_eq!(
            Color32::from_gray(0x80),
            Color32::from_rgba(0x80, 0x80, 0x80, 255)
        );
        assert_eq!(
            Color32::from_rgba_premultiplied(1, 2, 3, 4),
            Color32::from_rgba(1, 2, 3, 4)
        );

        let color = Color32::from_rgb(200, 100, 50);
        assert_eq!(
            color.gamma_multiply(0.5),
            Color32::from_rgba(100, 50, 25, 128)
        );
        assert_eq!(color.gamma_multiply(2.0), Color32::from_rgb(255, 200, 100));
        assert_eq!(color.gamma_multiply(0.0), Color32::TRANSPARENT);
        assert_eq!(color.gamma_multiply(-1.0), Color32::TRANSPARENT);

        let with_alpha = Color32::from_rgba(100, 100, 100, 200);
        assert_eq!(
            with_alpha.gamma_multiply(0.5),
            Color32::from_rgba(50, 50, 50, 100)
        );
    }

    #[test]
    fn color32_converts_to_gpui_rgba_and_hsla() {
        let color = Color32::from_rgba(255, 128, 0, 64);
        let rgba = color.to_rgba();
        assert_close(rgba.r, 1.0, 1e-6);
        assert_close(rgba.g, 128.0 / 255.0, 1e-6);
        assert_close(rgba.b, 0.0, 1e-6);
        assert_close(rgba.a, 64.0 / 255.0, 1e-6);
        let via_from: gpui::Rgba = color.into();
        assert_eq!(via_from, rgba);

        let red_hsla: gpui::Hsla = Color32::from_rgb(255, 0, 0).into();
        assert_close(red_hsla.h, 0.0, 1e-5);
        assert_close(red_hsla.s, 1.0, 1e-5);
        assert_close(red_hsla.l, 0.5, 1e-5);
        assert_close(red_hsla.a, 1.0, 1e-5);
        let red_back = gpui::Rgba::from(red_hsla);
        assert_close(red_back.r, 1.0, 1e-4);
        assert_close(red_back.g, 0.0, 1e-4);
        assert_close(red_back.b, 0.0, 1e-4);
        assert_close(red_back.a, 1.0, 1e-5);

        let blue_hsla: gpui::Hsla = Color32::from_rgb(0, 0, 255).into();
        assert_close(blue_hsla.h, 2.0 / 3.0, 1e-5);
        assert_close(blue_hsla.s, 1.0, 1e-5);
        assert_close(blue_hsla.l, 0.5, 1e-5);
        assert_close(blue_hsla.a, 1.0, 1e-5);
        let blue_back = gpui::Rgba::from(blue_hsla);
        assert_close(blue_back.r, 0.0, 1e-4);
        assert_close(blue_back.g, 0.0, 1e-4);
        assert_close(blue_back.b, 1.0, 1e-4);
        assert_close(blue_back.a, 1.0, 1e-5);

        let solid = Color32::from_rgb(10, 20, 30);
        assert_eq!(
            gpui::Background::from(solid),
            gpui::Background::from(solid.to_rgba())
        );
        assert_eq!(gpui::Fill::from(solid), gpui::Fill::from(solid.to_rgba()));
    }

    #[test]
    fn tessera_sidebar_metrics_match_design_system() {
        assert_eq!(SIDEBAR_WIDTH, 271.0);
        assert_eq!(SIDEBAR_PAD_LEFT, 7.0);
        assert_eq!(SIDEBAR_PAD_RIGHT, 4.0);
        assert_eq!(HEADER_HEIGHT, 42.0);
        assert_eq!(HEADER_BUTTON, 28.0);
        assert_eq!(WINDOW_CONTROL_BUTTON, 24.0);
        assert_eq!(HEADER_GAP, 8.0);
        assert_eq!(URLBAR_HEIGHT, 36.0);
        assert_eq!(URLBAR_RADIUS, 6.5);
        assert_eq!(URLBAR_ICON_GAP, 12.0);
        assert_eq!(ESSENTIAL_TILE_HEIGHT, 37.0);
        assert_eq!(ESSENTIAL_TILE_GAP, 7.0);
        assert_eq!(ESSENTIAL_TILE_RADIUS, 6.5);
        assert_eq!(TAB_ROW_HEIGHT, 36.0);
        assert_eq!(TAB_FAVICON_SIZE, 16.0);
        assert_eq!(TAB_ICON_GAP, 10.0);
        assert_eq!(FOOTER_HEIGHT, 38.0);
        assert_eq!(FOOTER_PAD_BOTTOM, 11.0);
        assert_eq!(RADIUS_ROW, 6.5);
        assert_eq!(RADIUS_PANEL, 12.0);
        assert_eq!(GEIST_FONT, "Geist");
    }

    #[test]
    fn tessera_dark_glass_tokens_decode() {
        assert_eq!(
            rgba_u32(BG_SIDEBAR_GLASS),
            Color32::from_rgba(0x24, 0x27, 0x1D, 0x5C)
        );
        assert_eq!(
            rgba_u32(BG_SIDEBAR_OPAQUE),
            Color32::from_rgb(0x13, 0x13, 0x13)
        );
        assert_eq!(rgba_u32(SURFACE_URLBAR), Color32::from_white_alpha(0x1D));
        assert_eq!(rgba_u32(SURFACE_TILE), Color32::from_white_alpha(0x1A));
        assert_eq!(
            rgba_u32(SURFACE_TAB_ACTIVE),
            Color32::from_white_alpha(0x21)
        );
        assert_eq!(rgba_u32(SURFACE_DIVIDER), Color32::from_white_alpha(0x1A));
        assert_eq!(rgba_u32(HOVER_WASH), Color32::from_white_alpha(0x10));
        assert_eq!(rgba_u32(PRESSED_WASH), Color32::from_white_alpha(0x24));
        assert_eq!(rgba_u32(TEXT_PRIMARY), Color32::from_rgb(0xCB, 0xD0, 0xD4));
        assert_eq!(
            rgba_u32(TEXT_SECONDARY),
            Color32::from_rgb(0xC8, 0xCD, 0xD1)
        );
        assert_eq!(rgba_u32(TEXT_MUTED), Color32::from_rgb(0x92, 0x95, 0x98));
        assert_eq!(rgba_u32(TEXT_MICRO), Color32::from_rgb(0x6E, 0x70, 0x72));
        assert_eq!(rgba_u32(ACCENT), Color32::from_rgb(0xFF, 0x8A, 0x5C));
    }

    #[test]
    fn space_dots_cycle_amber_teal_violet() {
        assert_eq!(space_dot_color(0), Color32::from_rgb(0xFF, 0x9F, 0x0A));
        assert_eq!(space_dot_color(1), Color32::from_rgb(0x30, 0xD1, 0x58));
        assert_eq!(space_dot_color(2), Color32::from_rgb(0x5E, 0x5C, 0xE6));
        assert_eq!(space_dot_color(0), space_dot_color(3));
        assert_eq!(space_dot_color(1), space_dot_color(4));
        assert_eq!(space_dot_color(2), space_dot_color(5));
    }

    #[test]
    fn space_tint_mixes_six_percent_and_preserves_alpha() {
        set_glass_active(true);
        // 0x24271D mixed 6% toward amber 0xFF9F0A (floor rounding):
        // r = (36*94 + 255*6)/100 = 49, g = (39*94 + 159*6)/100 = 46,
        // b = (29*94 + 10*6)/100 = 27.
        let glass = sidebar_ground(0, false);
        assert_eq!(glass, Color32::from_rgba(49, 46, 27, 0x5C));
        let opaque = sidebar_ground(0, true);
        // 0x131313 mixed 6% toward amber: (19*94 + 255*6)/100 = 33,
        // g = (19*94 + 159*6)/100 = 27, b = (19*94 + 10*6)/100 = 18.
        assert_eq!(opaque, Color32::from_rgb(33, 27, 18));
        assert_eq!(opaque.a, 255);

        let clamped = mix_rgb(
            Color32::from_rgba(100, 100, 100, 128),
            Color32::from_rgb(255, 255, 255),
            250,
        );
        assert_eq!(clamped, Color32::from_rgba(255, 255, 255, 128));
        assert_eq!(sidebar_ground(1, false).a, 0x5C);
        assert_ne!(sidebar_ground(1, false), sidebar_ground(2, false));

        // Opaque mode: flush ground falls back to the opaque token even
        // without the compact panel, and the page ground is solid.
        set_glass_active(false);
        assert_eq!(sidebar_ground(0, false).a, 0xFF);
        assert_eq!(page_ground(), rgba_u32(BG_CARD_OPAQUE));
        set_glass_active(true);
        assert_eq!(page_ground(), Color32::TRANSPARENT);
    }
}
