//! Orbit-style glass theme for the GPUI spike (light + dark).
//!
//! Raw color values live only in this file. The palettes are defined
//! by *roles* observed in Orbit's glass language — reimplemented
//! independently, no Orbit code or assets:
//!
//! - translucent glass surfaces (white at low alpha on dark, higher
//!   alpha on light) over a Space-tinted backdrop,
//! - a near-opaque menu ground for popovers/menus,
//! - a hairline stroke,
//! - a brighter top-edge highlight (wired to the strong-edge fields;
//!   GPUI Kit has no dedicated top-edge token),
//! - restrained shadow (`Theme::shadow`),
//! - text / text_dim / text_faint tiers,
//! - a neutral selection wash.
//!
//! Tessera's Pure Black ramp is intentionally not carried into this
//! spike. Semantic danger/success/info/chart colors are left at the
//! GPUI Kit dark/light configuration defaults; only glass roles are
//! overridden.

use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::{rgba, App, Hsla};
use tessera_browser::core::SpaceColor;

/// Per-Space window tint (Orbit `render_backdrop` pattern, adapted):
/// a muted wash of the active Space's colour behind the glass
/// chrome. Colours live here with every other raw value; light
/// mode gets pale washes so text contrast is preserved.
pub fn space_backdrop(color: SpaceColor, dark: bool) -> Hsla {
    let value = match (color, dark) {
        (SpaceColor::Amber, true) => 0x2B2118FF,
        (SpaceColor::Teal, true) => 0x12262BFF,
        (SpaceColor::Violet, true) => 0x1E1C33FF,
        (SpaceColor::Amber, false) => 0xF2E7CFFF,
        (SpaceColor::Teal, false) => 0xD8EBEEFF,
        (SpaceColor::Violet, false) => 0xE3DEF4FF,
    };
    rgba(value).into()
}

/// Space colour dot shown beside each Space row (mode-independent
/// mid-tone, readable on either glass ground).
pub fn space_dot(color: SpaceColor) -> Hsla {
    let value = match color {
        SpaceColor::Amber => 0xD9A441FF,
        SpaceColor::Teal => 0x2FA8A0FF,
        SpaceColor::Violet => 0x8B7FD9FF,
    };
    rgba(value).into()
}

/// One glass palette expressed as roles, mapped onto `ThemeColor`
/// fields by [`edit_roles`].
struct GlassRoles {
    /// Window ground behind the glass; carries the Space tint.
    backdrop: Hsla,
    /// Translucent glass surface (sidebar, tabs, controls).
    glass: Hsla,
    /// Raised translucent glass (active tab, popovers' base layer).
    glass_elevated: Hsla,
    /// Near-opaque ground for menus/popovers.
    menu_ground: Hsla,
    /// 1px hairline stroke around glass surfaces.
    hairline: Hsla,
    /// Bright top-edge highlight on raised surfaces.
    top_edge: Hsla,
    /// Primary text.
    text: Hsla,
    /// Secondary (dim) text.
    text_dim: Hsla,
    /// Tertiary (faint) text and idle icons.
    text_faint: Hsla,
    /// Neutral selection wash.
    selection_wash: Hsla,
    /// Hover wash over glass.
    hover_wash: Hsla,
    /// Primary button ground (frosted white on dark, slate on light).
    primary_ground: Hsla,
    primary_ground_hover: Hsla,
    primary_ground_active: Hsla,
    /// Text on the primary ground.
    primary_text: Hsla,
    /// Keyboard focus ring.
    focus_ring: Hsla,
    /// Modal scrim.
    scrim: Hsla,
}

fn dark_roles() -> GlassRoles {
    GlassRoles {
        backdrop: rgba(0x0E1424FF).into(),
        glass: rgba(0xFFFFFF17).into(),
        glass_elevated: rgba(0xFFFFFF26).into(),
        menu_ground: rgba(0x1B2233F5).into(),
        hairline: rgba(0xFFFFFF1F).into(),
        top_edge: rgba(0xFFFFFF40).into(),
        text: rgba(0xF2F4F8FF).into(),
        text_dim: rgba(0xFFFFFFA8).into(),
        text_faint: rgba(0xFFFFFF59).into(),
        selection_wash: rgba(0xFFFFFF29).into(),
        hover_wash: rgba(0xFFFFFF1F).into(),
        primary_ground: rgba(0xFFFFFF33).into(),
        primary_ground_hover: rgba(0xFFFFFF40).into(),
        primary_ground_active: rgba(0xFFFFFF4D).into(),
        primary_text: rgba(0xF2F4F8FF).into(),
        focus_ring: rgba(0xFFFFFFCC).into(),
        scrim: rgba(0x05070D99).into(),
    }
}

fn light_roles() -> GlassRoles {
    GlassRoles {
        backdrop: rgba(0xE9EDF4FF).into(),
        glass: rgba(0xFFFFFFA6).into(),
        glass_elevated: rgba(0xFFFFFFD9).into(),
        menu_ground: rgba(0xF8FAFCF5).into(),
        hairline: rgba(0x111A2B14).into(),
        top_edge: rgba(0xFFFFFFFF).into(),
        text: rgba(0x151B29FF).into(),
        text_dim: rgba(0x151B29A8).into(),
        text_faint: rgba(0x151B2959).into(),
        selection_wash: rgba(0x151B2914).into(),
        hover_wash: rgba(0x151B290D).into(),
        primary_ground: rgba(0x151B29E6).into(),
        primary_ground_hover: rgba(0x151B29CC).into(),
        primary_ground_active: rgba(0x151B29B3).into(),
        primary_text: rgba(0xF5F7FAFF).into(),
        focus_ring: rgba(0x151B29CC).into(),
        scrim: rgba(0x1E283840).into(),
    }
}

fn roles_for(mode: ThemeMode) -> GlassRoles {
    match mode {
        ThemeMode::Dark => dark_roles(),
        ThemeMode::Light => light_roles(),
    }
}

/// Writes one palette's roles into the global theme. Callers must
/// already have switched mode: loading a mode replaces the colors,
/// so edits land in a second `Theme::update` after
/// `Theme::change` (see `Theme::update` docs in gpui-component).
fn edit_roles(cx: &mut App, roles: GlassRoles) {
    Theme::update(cx, |theme| {
        // Backdrop and glass surfaces.
        theme.background = roles.backdrop;
        theme.foreground = roles.text;
        theme.popover = roles.menu_ground;
        theme.popover_foreground = roles.text;
        theme.sidebar = roles.glass;
        theme.sidebar_foreground = roles.text;
        theme.sidebar_primary = roles.glass_elevated;
        theme.sidebar_primary_foreground = roles.text;
        theme.sidebar_accent = roles.hover_wash;
        theme.sidebar_accent_foreground = roles.text;
        theme.title_bar = roles.glass;
        theme.tab_bar = roles.glass;
        theme.status_bar = roles.glass;
        // theme.list (ListSettings) shadows ThemeColor::list via Deref,
        // so List surfaces keep the config values for now.
        theme.list_head = roles.glass;
        theme.table = roles.glass;
        theme.table_head = roles.glass;
        theme.table_head_foreground = roles.text_dim;
        theme.table_foot = roles.glass;
        theme.table_foot_foreground = roles.text_dim;

        // Controls.
        theme.secondary = roles.glass;
        theme.secondary_hover = roles.hover_wash;
        theme.secondary_active = roles.glass_elevated;
        theme.secondary_foreground = roles.text;
        theme.primary = roles.primary_ground;
        theme.primary_hover = roles.primary_ground_hover;
        theme.primary_active = roles.primary_ground_active;
        theme.primary_foreground = roles.primary_text;
        theme.button = roles.glass;
        theme.button_hover = roles.hover_wash;
        theme.button_active = roles.glass_elevated;
        theme.button_foreground = roles.text;
        theme.button_secondary = roles.glass;
        theme.button_secondary_hover = roles.hover_wash;
        theme.button_secondary_active = roles.glass_elevated;
        theme.button_secondary_foreground = roles.text;
        theme.button_primary = roles.primary_ground;
        theme.button_primary_hover = roles.primary_ground_hover;
        theme.button_primary_active = roles.primary_ground_active;
        theme.button_primary_foreground = roles.primary_text;
        theme.caret = roles.text;

        // Hover/accent and selection washes.
        theme.accent = roles.hover_wash;
        theme.accent_foreground = roles.text;
        theme.muted = roles.glass;
        theme.muted_foreground = roles.text_dim;
        theme.selection = roles.selection_wash;
        theme.list_hover = roles.hover_wash;
        theme.list_active = roles.glass_elevated;
        theme.table_hover = roles.hover_wash;
        theme.table_active = roles.glass_elevated;
        theme.tab = roles.glass;
        theme.tab_active = roles.glass_elevated;
        theme.tab_active_foreground = roles.text;
        theme.tab_foreground = roles.text_faint;
        theme.skeleton = roles.glass;
        theme.switch = roles.glass;
        theme.slider_bar = roles.text_dim;
        theme.slider_thumb = roles.text;
        theme.progress_bar = roles.text;
        theme.scrollbar = roles.glass;
        theme.scrollbar_thumb = roles.text_faint;
        theme.scrollbar_thumb_hover = roles.text_dim;

        // Hairline stroke, top-edge highlight on strong edges, focus ring.
        theme.border = roles.hairline;
        theme.input = roles.hairline;
        theme.sidebar_border = roles.hairline;
        theme.title_bar_border = roles.hairline;
        theme.status_bar_border = roles.hairline;
        theme.table_row_border = roles.hairline;
        theme.window_border = roles.hairline;
        theme.list_active_border = roles.top_edge;
        theme.table_active_border = roles.top_edge;
        theme.drag_border = roles.top_edge;
        theme.ring = roles.focus_ring;

        // Text tiers, links, misc chrome.
        theme.link = roles.text;
        theme.link_hover = roles.text;
        theme.link_active = roles.text;
        theme.chart_grid = roles.hairline;
        theme.group_box = roles.glass;
        theme.group_box_foreground = roles.text;
        theme.accordion = roles.glass;
        theme.description_list_label = roles.glass;
        theme.description_list_label_foreground = roles.text_faint;
        theme.overlay = roles.scrim;

        // Restrained shadow: GPUI Kit's soft shadows, nothing more.
        theme.shadow = true;

        // Geist families are registered from the bundled TTFs in main
        // before this runs; naming them here makes them the UI fonts.
        theme.font_family = "Geist".into();
        theme.mono_font_family = "Geist Mono".into();
    });
}

/// Switches to `mode`'s registered config, then replaces its colors
/// with the glass palette for that mode.
pub fn apply_glass(cx: &mut App, mode: ThemeMode) {
    Theme::change(mode, None, cx);
    edit_roles(cx, roles_for(mode));
}

/// Applies the glass palette matching the system appearance.
pub fn apply_system_glass(cx: &mut App) {
    Theme::sync_system_appearance(None, cx);
    let mode = Theme::global(cx).mode;
    apply_glass(cx, mode);
}
