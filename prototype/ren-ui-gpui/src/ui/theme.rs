/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! GPUI translation of Ren Browser's `src/ui/theme.rs` (MPL-2.0).
//!
//! Each workspace has a hue; the window background is a soft gradient in
//! that hue, the way Zen colours its workspaces. Colour maths stays in plain
//! `f32`/`u8` so it can be unit tested without a GPUI window.

use std::borrow::Cow;

/// Layout constants, in logical points.
pub const SIDEBAR_WIDTH: f32 = 248.0;
/// Outer margin around the page card, in logical points.
pub const MARGIN: f32 = 8.0;
/// Corner radius of the page card, in logical points.
pub const CARD_RADIUS: u8 = 10;
/// Height of a sidebar row, in logical points.
pub const ROW_HEIGHT: f32 = 34.0;
/// Edge length of a square icon button, in logical points.
pub const ICON_BUTTON: f32 = 28.0;
/// Preferred UI font when the Windows system fonts are registered.
pub const FONT_FAMILY: &str = "Segoe UI";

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

/// Registers Windows' Segoe UI fonts with GPUI when present on disk.
///
/// Fonts are read from the system, never bundled. Missing files are ignored
/// and failures are logged to stderr; this function never panics.
pub fn register_fonts(cx: &mut gpui::App) {
    let candidates: &[&str] = if cfg!(windows) {
        &[
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "C:\\Windows\\Fonts\\seguisym.ttf",
        ]
    } else {
        &[]
    };

    let mut fonts: Vec<Cow<'static, [u8]>> = Vec::new();
    for &path in candidates {
        match std::fs::read(path) {
            Ok(bytes) => fonts.push(Cow::Owned(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => eprintln!("ren-ui: failed to read system font {path}: {error}"),
        }
    }
    if fonts.is_empty() {
        return;
    }
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("ren-ui: failed to register system fonts: {error}");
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
}
