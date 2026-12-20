//! Design tokens, pure-black palette, Geist typography and egui style.
//!
//! The Pure Black edition follows one neutral ramp only: `#000000` canvas,
//! `#090909` and `#101010` surfaces, `#171717` hover, `#1C1C1C` hairlines,
//! `#EEEEEE` primary text, `#858585` secondary text and `#484848` disabled
//! text. There are no accent hues, gradients, glows or coloured shadows.
//!
//! Fonts: Geist (Regular, Medium, SemiBold) and Geist Mono Regular are
//! bundled under the SIL Open Font License 1.1; see `assets/fonts/OFL.txt`.
//! egui's default fonts remain as glyph fallbacks.

use crate::core::settings::Density;
use egui::{
    self, Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Stroke, Visuals,
};
use std::sync::Arc;

pub const SEMIBOLD_FAMILY: &str = "tessera-geist-semibold";
pub const MEDIUM_FAMILY: &str = "tessera-geist-medium";

#[derive(Debug, Clone)]
pub struct Palette {
    /// Primary background: `#000000`.
    pub bg: Color32,
    /// Secondary surfaces (inputs, settings rows): `#090909`.
    pub surface: Color32,
    /// Elevated surfaces (active tab, selected segment): `#101010`.
    pub elevated: Color32,
    /// Hover surfaces: `#171717`.
    pub hover: Color32,
    /// Subtle borders and hairlines: `#1C1C1C`.
    pub border: Color32,
    /// Derived neutral border for selected controls and focus-adjacent edges.
    pub border_strong: Color32,
    /// Primary text: `#EEEEEE`.
    pub text_primary: Color32,
    /// Secondary text and idle icons: `#858585`.
    pub text_secondary: Color32,
    /// Disabled text and icons: `#484848`.
    pub text_disabled: Color32,
    /// Text selection wash (neutral).
    pub selection: Color32,
}

#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    /// Height of the merged title + tab bar.
    pub title_h: f32,
    pub toolbar_h: f32,
    pub sidebar_w: f32,
    pub compact: bool,
}

impl Metrics {
    pub fn from_density(density: Density) -> Self {
        match density {
            Density::Comfortable => Self {
                title_h: 46.0,
                toolbar_h: 42.0,
                sidebar_w: 236.0,
                compact: false,
            },
            Density::Compact => Self {
                title_h: 38.0,
                toolbar_h: 36.0,
                sidebar_w: 212.0,
                compact: true,
            },
        }
    }

    pub fn row_h(&self, comfortable: f32, compact: f32) -> f32 {
        if self.compact {
            compact
        } else {
            comfortable
        }
    }
}

pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Palette {
    /// The single Pure Black palette.
    pub const fn pure_black() -> Self {
        Self {
            bg: rgb(0x00, 0x00, 0x00),
            surface: rgb(0x09, 0x09, 0x09),
            elevated: rgb(0x10, 0x10, 0x10),
            hover: rgb(0x17, 0x17, 0x17),
            border: rgb(0x1C, 0x1C, 0x1C),
            border_strong: rgb(0x2E, 0x2E, 0x2E),
            text_primary: rgb(0xEE, 0xEE, 0xEE),
            text_secondary: rgb(0x85, 0x85, 0x85),
            text_disabled: rgb(0x48, 0x48, 0x48),
            selection: rgb(0x2A, 0x2A, 0x2A),
        }
    }

    /// F5 high-contrast palette (OS high-contrast on): maximum-contrast
    /// neutral ramp; disabled text raised to >=4.5:1 on the window bg.
    pub const fn high_contrast() -> Self {
        Self {
            bg: rgb(0x00, 0x00, 0x00),
            surface: rgb(0x00, 0x00, 0x00),
            elevated: rgb(0x1A, 0x1A, 0x1A),
            hover: rgb(0x2E, 0x2E, 0x2E),
            border: rgb(0x66, 0x66, 0x66),
            border_strong: rgb(0xFF, 0xFF, 0xFF),
            text_primary: rgb(0xFF, 0xFF, 0xFF),
            text_secondary: rgb(0xFF, 0xFF, 0xFF),
            text_disabled: rgb(0xAA, 0xAA, 0xAA),
            selection: rgb(0xFF, 0xFF, 0xFF),
        }
    }
}

/// Converts a token color to a translucent variant.
pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

/// Linear interpolation between two colors, used for short hover transitions.
pub fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| -> u8 {
        let value = f32::from(a) + (f32::from(b) - f32::from(a)) * t;
        value.round().clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
        channel(from.a(), to.a()),
    )
}

/// Semibold Geist family for page titles and headings.
pub fn semibold_family() -> FontFamily {
    FontFamily::Name(SEMIBOLD_FAMILY.into())
}

/// Medium Geist family for tabs, labels and controls.
pub fn medium_family() -> FontFamily {
    FontFamily::Name(MEDIUM_FAMILY.into())
}

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, medium_family())
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, semibold_family())
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Registers bundled Geist fonts (SIL OFL 1.1) with egui fallbacks.
pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let default_proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    fonts.font_data.insert(
        "geist-regular".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Geist-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "geist-medium".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Geist-Medium.ttf"
        ))),
    );
    fonts.font_data.insert(
        "geist-semibold".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Geist-SemiBold.ttf"
        ))),
    );
    fonts.font_data.insert(
        "geist-mono".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/GeistMono-Regular.ttf"
        ))),
    );

    let mut proportional = vec!["geist-regular".to_owned()];
    proportional.extend(default_proportional.clone());
    fonts
        .families
        .insert(FontFamily::Proportional, proportional);

    let mut medium = vec!["geist-medium".to_owned()];
    medium.extend(default_proportional.clone());
    fonts.families.insert(medium_family(), medium);

    let mut semibold = vec!["geist-semibold".to_owned()];
    semibold.extend(default_proportional);
    fonts.families.insert(semibold_family(), semibold);

    let mut mono = vec!["geist-mono".to_owned()];
    mono.extend(default_mono);
    fonts.families.insert(FontFamily::Monospace, mono);

    ctx.set_fonts(fonts);
}

/// Installs a style that matches the Pure Black palette and motion preference.
pub fn apply_style(ctx: &Context, palette: &Palette, reduce_motion: bool) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = palette.bg;
    visuals.window_fill = palette.elevated;
    visuals.extreme_bg_color = palette.elevated;
    visuals.faint_bg_color = palette.hover;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.window_corner_radius = egui::CornerRadius::same(10);
    visuals.hyperlink_color = palette.text_primary;
    visuals.selection.bg_fill = palette.selection;
    visuals.selection.stroke = Stroke::new(1.0, palette.text_secondary);

    visuals.widgets.noninteractive.bg_fill = palette.surface;
    visuals.widgets.noninteractive.weak_bg_fill = palette.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text_primary);
    visuals.widgets.inactive.bg_fill = palette.elevated;
    visuals.widgets.inactive.weak_bg_fill = palette.elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text_primary);
    visuals.widgets.hovered.bg_fill = palette.hover;
    visuals.widgets.hovered.weak_bg_fill = palette.hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.text_primary);
    visuals.widgets.active.bg_fill = palette.hover;
    visuals.widgets.active.weak_bg_fill = palette.hover;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette.text_secondary);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, palette.text_primary);

    let animation_time = if reduce_motion { 0.0 } else { 0.16 };
    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.animation_time = animation_time;
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(10.0, 6.0);
        style.spacing.window_margin = egui::Margin::same(10);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color32) -> f32 {
        let channel = |v: u8| {
            let s = f32::from(v) / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let la = luminance(a);
        let lb = luminance(b);
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn pure_black_palette_matches_the_design_tokens() {
        let p = Palette::pure_black();
        assert_eq!(p.bg, rgb(0x00, 0x00, 0x00));
        assert_eq!(p.surface, rgb(0x09, 0x09, 0x09));
        assert_eq!(p.elevated, rgb(0x10, 0x10, 0x10));
        assert_eq!(p.border, rgb(0x1C, 0x1C, 0x1C));
        assert_eq!(p.hover, rgb(0x17, 0x17, 0x17));
        assert_eq!(p.text_primary, rgb(0xEE, 0xEE, 0xEE));
        assert_eq!(p.text_secondary, rgb(0x85, 0x85, 0x85));
        assert_eq!(p.text_disabled, rgb(0x48, 0x48, 0x48));
        // Neutral ramp only: every token has equal red, green and blue channels.
        for token in [
            p.bg,
            p.surface,
            p.elevated,
            p.hover,
            p.border,
            p.border_strong,
            p.text_primary,
            p.text_secondary,
            p.text_disabled,
            p.selection,
        ] {
            assert!(token.r() == token.g() && token.g() == token.b());
        }
    }

    #[test]
    fn text_contrast_meets_readability_on_pure_black() {
        let p = Palette::pure_black();
        // Body text exceeds WCAG AA 4.5:1; secondary text also clears it.
        assert!(contrast(p.text_primary, p.bg) >= 4.5);
        assert!(contrast(p.text_secondary, p.bg) >= 4.5);
        assert!(contrast(p.text_primary, p.surface) >= 4.5);
        assert!(contrast(p.text_secondary, p.surface) >= 4.5);
        // Disabled text is intentionally below body contrast but still visible.
        assert!(contrast(p.text_disabled, p.bg) > 2.0);
    }

    #[test]
    fn high_contrast_palette_is_neutral_and_readable() {
        // F5: OS high-contrast palette stays neutral-only and every
        // text token clears WCAG AA on its backgrounds.
        let p = Palette::high_contrast();
        for token in [
            p.bg,
            p.surface,
            p.elevated,
            p.hover,
            p.border,
            p.border_strong,
            p.text_primary,
            p.text_secondary,
            p.text_disabled,
            p.selection,
        ] {
            assert!(
                token.r() == token.g() && token.g() == token.b(),
                "neutral ramp"
            );
        }
        assert!(contrast(p.text_primary, p.bg) >= 7.0);
        assert!(contrast(p.text_secondary, p.bg) >= 7.0);
        assert!(contrast(p.text_disabled, p.bg) >= 4.5);
        assert!(contrast(p.text_primary, p.elevated) >= 4.5);
    }

    #[test]
    fn metrics_shrink_in_compact_mode() {
        let comfortable = Metrics::from_density(Density::Comfortable);
        let compact = Metrics::from_density(Density::Compact);
        assert!(compact.title_h < comfortable.title_h);
        assert!(compact.toolbar_h < comfortable.toolbar_h);
        assert!(compact.sidebar_w < comfortable.sidebar_w);
        assert!(compact.compact);
        assert!(!comfortable.compact);
    }
}
