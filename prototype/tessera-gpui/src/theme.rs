//! Tarn Solid theme for the GPUI spike (light + dark), copied
//! from Tarn's `browser-core` `Tokens` palettes and `ui` metrics
//! (owner-directed code copy; snapshot top-level LICENSE
//! authoritative). Raw color values live only in this file.
//!
//! Tarn's Liquid Glass style needs its vendored GPUI's native
//! backdrop painting (`window.paint_glass`), which gpui-kit does
//! not expose; this shell uses Tarn's Solid style values verbatim
//! (the opaque style in Tarn's own screenshots).

use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::{rgba, App, Hsla};
use tessera_browser::core::SpaceColor;

/// Tarn chrome metrics (`crates/ui/src/theme.rs` +
/// `crates/app/src/sidebar.rs`): toolbar height, floating
/// sidebar card width/margin, tab row height, corner radii
/// (small 6 / row 9 / group 12 / tile 14 / panel 12 / card 16).
pub const TOOLBAR_HEIGHT: f32 = 46.;
pub const SIDEBAR_WIDTH: f32 = 256.;
pub const SIDEBAR_MARGIN: f32 = 6.;
pub const TAB_ROW_HEIGHT: f32 = 30.;
pub const RADIUS_ROW: f32 = 9.;
pub const RADIUS_TILE: f32 = 14.;
pub const RADIUS_PANEL: f32 = 12.;
pub const HEADER_HEIGHT: f32 = 40.;

/// Tarn profile colours (`PROFILE_COLORS` in `crates/ui/src/theme.rs`),
/// reduced to Tessera's three Space colours.
fn profile_color(color: SpaceColor) -> u32 {
    match color {
        SpaceColor::Amber => 0xff9f0a,
        SpaceColor::Teal => 0x30d158,
        SpaceColor::Violet => 0x5e5ce6,
    }
}

/// Space colour dot (Tarn `space_mark`): the profile colour.
pub fn space_dot(color: SpaceColor) -> Hsla {
    rgba((profile_color(color) << 8) | 0xff).into()
}

/// Sidebar tint for a Space (Tarn
/// `Theme::sidebar_tinted_gradient`): the sidebar ground mixed
/// toward the Space colour (10% — Tarn's tint is a whisper over
/// the sidebar gradient, not a wash). Pure; distinct per Space
/// and per mode.
pub fn space_backdrop(color: SpaceColor, dark: bool) -> Hsla {
    let ground = if dark { 0x131a24 } else { 0xf5f7fa };
    let tint = profile_color(color);
    let mix = |shift: u32| -> u32 {
        let g = (ground >> shift) & 0xff;
        let t = (tint >> shift) & 0xff;
        (g * 90 + t * 10) / 100
    };
    let rgb = (mix(16) << 16) | (mix(8) << 8) | mix(0);
    rgba((rgb << 8) | 0xff).into()
}

/// Page-area ground (`Tokens.page`).
pub fn page(dark: bool) -> Hsla {
    rgba(if dark { 0x0d1218ff } else { 0xf8f9fbff }).into()
}

/// One Tarn palette, mapped onto `ThemeColor` fields by
/// [`edit_roles`]. Values are Tarn `Tokens` verbatim.
struct TarnRoles {
    backdrop: Hsla,
    sidebar: Hsla,
    panel: Hsla,
    panel_row: Hsla,
    control: Hsla,
    selected: Hsla,
    hover: Hsla,
    pressed: Hsla,
    hairline: Hsla,
    sidebar_edge: Hsla,
    lit: Hsla,
    text: Hsla,
    muted: Hsla,
    faint: Hsla,
    accent: Hsla,
    on_accent: Hsla,
    scrim: Hsla,
}

fn dark_roles() -> TarnRoles {
    TarnRoles {
        backdrop: rgba(0x0f141bff).into(),
        sidebar: rgba(0x131a24ff).into(),
        panel: rgba(0x121820ff).into(),
        panel_row: rgba(0x1a222dff).into(),
        control: rgba(0xb4cdeb17).into(),
        selected: rgba(0xb4cdeb21).into(),
        hover: rgba(0xb4cdeb10).into(),
        pressed: rgba(0xb4cdeb24).into(),
        hairline: rgba(0xb4cdeb17).into(),
        sidebar_edge: rgba(0xb4cdeb14).into(),
        lit: rgba(0xffffff17).into(),
        text: rgba(0xe8eef5ff).into(),
        muted: rgba(0xc8d3e0cc).into(),
        faint: rgba(0xc8d3e0c2).into(),
        accent: rgba(0x336ccdff).into(),
        on_accent: rgba(0xffffffff).into(),
        scrim: rgba(0x00000073).into(),
    }
}

fn light_roles() -> TarnRoles {
    TarnRoles {
        backdrop: rgba(0xf1f4f7ff).into(),
        sidebar: rgba(0xf5f7faff).into(),
        panel: rgba(0xf4f6f9ff).into(),
        panel_row: rgba(0xffffffff).into(),
        control: rgba(0x1428460d).into(),
        selected: rgba(0x14284614).into(),
        hover: rgba(0x1428460d).into(),
        pressed: rgba(0x1428461f).into(),
        hairline: rgba(0x1428461a).into(),
        sidebar_edge: rgba(0x14284617).into(),
        lit: rgba(0xffffffe6).into(),
        text: rgba(0x0f1b28ff).into(),
        muted: rgba(0x17263acc).into(),
        faint: rgba(0x17263ab3).into(),
        accent: rgba(0x2563c4ff).into(),
        on_accent: rgba(0xffffffff).into(),
        scrim: rgba(0x1428461f).into(),
    }
}

fn roles_for(mode: ThemeMode) -> TarnRoles {
    match mode {
        ThemeMode::Dark => dark_roles(),
        ThemeMode::Light => light_roles(),
    }
}

/// Writes one Tarn palette into the global theme. Callers must
/// already have switched mode (see `Theme::update` docs).
fn edit_roles(cx: &mut App, roles: TarnRoles) {
    Theme::update(cx, |theme| {
        theme.background = roles.backdrop;
        theme.foreground = roles.text;
        theme.popover = roles.panel_row;
        theme.popover_foreground = roles.text;
        theme.sidebar = roles.sidebar;
        theme.sidebar_foreground = roles.text;
        theme.sidebar_primary = roles.selected;
        theme.sidebar_primary_foreground = roles.text;
        theme.sidebar_accent = roles.hover;
        theme.sidebar_accent_foreground = roles.text;
        theme.title_bar = roles.backdrop;
        theme.tab_bar = roles.sidebar;
        theme.status_bar = roles.sidebar;
        theme.list_head = roles.control;
        theme.table = roles.panel;
        theme.table_head = roles.control;
        theme.table_head_foreground = roles.muted;
        theme.table_foot = roles.control;
        theme.table_foot_foreground = roles.muted;

        theme.secondary = roles.control;
        theme.secondary_hover = roles.hover;
        theme.secondary_active = roles.pressed;
        theme.secondary_foreground = roles.text;
        theme.primary = roles.accent;
        theme.primary_hover = roles.accent;
        theme.primary_active = roles.accent;
        theme.primary_foreground = roles.on_accent;
        theme.button = roles.control;
        theme.button_hover = roles.hover;
        theme.button_active = roles.pressed;
        theme.button_foreground = roles.text;
        theme.button_secondary = roles.control;
        theme.button_secondary_hover = roles.hover;
        theme.button_secondary_active = roles.pressed;
        theme.button_secondary_foreground = roles.text;
        theme.button_primary = roles.accent;
        theme.button_primary_hover = roles.accent;
        theme.button_primary_active = roles.accent;
        theme.button_primary_foreground = roles.on_accent;
        theme.caret = roles.text;

        theme.accent = roles.selected;
        theme.accent_foreground = roles.text;
        theme.muted = roles.control;
        theme.muted_foreground = roles.muted;
        theme.selection = roles.selected;
        theme.list_hover = roles.hover;
        theme.list_active = roles.selected;
        theme.table_hover = roles.hover;
        theme.table_active = roles.selected;
        theme.tab = roles.control;
        theme.tab_active = roles.selected;
        theme.tab_active_foreground = roles.text;
        theme.tab_foreground = roles.faint;
        theme.skeleton = roles.control;
        theme.switch = roles.control;
        theme.slider_bar = roles.muted;
        theme.slider_thumb = roles.text;
        theme.progress_bar = roles.accent;
        theme.scrollbar = roles.control;
        theme.scrollbar_thumb = roles.faint;
        theme.scrollbar_thumb_hover = roles.muted;

        theme.border = roles.hairline;
        theme.input = roles.hairline;
        theme.sidebar_border = roles.sidebar_edge;
        theme.title_bar_border = roles.hairline;
        theme.status_bar_border = roles.hairline;
        theme.table_row_border = roles.hairline;
        theme.window_border = roles.hairline;
        theme.list_active_border = roles.lit;
        theme.table_active_border = roles.lit;
        theme.drag_border = roles.lit;
        theme.ring = roles.accent;

        theme.link = roles.accent;
        theme.link_hover = roles.accent;
        theme.link_active = roles.accent;
        theme.chart_grid = roles.hairline;
        theme.group_box = roles.control;
        theme.group_box_foreground = roles.text;
        theme.accordion = roles.control;
        theme.description_list_label = roles.muted;
        theme.overlay = roles.scrim;

        theme.shadow = true;
        theme.font_family = "Geist".into();
        theme.mono_font_family = "Geist Mono".into();
    });
}

/// Switches to `mode`'s registered config, then applies Tarn's
/// Solid palette for that mode.
pub fn apply_tarn(cx: &mut App, mode: ThemeMode) {
    Theme::change(mode, None, cx);
    edit_roles(cx, roles_for(mode));
}

/// Applies the Tarn palette matching the system appearance.
pub fn apply_system_tarn(cx: &mut App) {
    Theme::sync_system_appearance(None, cx);
    let mode = Theme::global(cx).mode;
    apply_tarn(cx, mode);
}
