//! Zen glass theme for the GPUI shell (light + dark).
//!
//! Palettes are Zen's transparent-glass values (owner screenshots
//! plus `desktop-dev` tokens): a dark translucent chrome; the
//! sidebar and window ground are translucent dark tints over the
//! desktop, the page ground is a deeper tint, and popovers are
//! near-opaque dark panels. Raw values live only here. gpui-kit
//! has no backdrop blur, so translucency is layered alpha fills
//! over the window ground (documented deviation, GPUI_UI_REPLICATION §11).
//!
//! Zen metrics: urlbar 36 px pill, workspaces 30 px buttons.
//! Toolbox padding 5-6 px; tab rows ~32 px; essentials tiles
//! 32 px icon-only in the tab column.
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::{rgba, App, Hsla};
use tessera_browser::core::SpaceColor;

/// Zen chrome metrics.
pub const TOOLBAR_HEIGHT: f32 = 44.;
pub const SIDEBAR_WIDTH: f32 = 280.;
#[allow(dead_code)] // kept for the floating-card geometry option.
pub const SIDEBAR_MARGIN: f32 = 0.;
#[allow(dead_code)] // Comfortable-density row height; density_metrics owns live values (M7).
pub const TAB_ROW_HEIGHT: f32 = 32.;
pub const RADIUS_ROW: f32 = 8.;
#[allow(dead_code)]
pub const RADIUS_TILE: f32 = 10.;
pub const RADIUS_PANEL: f32 = 12.;
pub const HEADER_HEIGHT: f32 = 32.;
pub const URLBAR_HEIGHT: f32 = 36.;
pub const WORKSPACE_BUTTON: f32 = 30.;
pub const ESSENTIAL_TILE: f32 = 32.;

/// Space colours (Zen workspace accent dots; Tessera's three).
fn profile_color(color: SpaceColor) -> u32 {
    match color {
        SpaceColor::Amber => 0xff9f0a,
        SpaceColor::Teal => 0x30d158,
        SpaceColor::Violet => 0x5e5ce6,
    }
}

/// Workspace dot colour: full colour when active, desaturated
/// when inactive (Zen grayscale→colour workspace model is handled
/// by the shell dimming inactive dots; this stays saturated).
pub fn space_dot(color: SpaceColor) -> Hsla {
    rgba((profile_color(color) << 8) | 0xff).into()
}

/// Sidebar ground wash for a Space: the glass tint mixed toward
/// the Space colour (Zen's themed toolbox), kept translucent.
pub fn space_backdrop(color: SpaceColor, dark: bool) -> Hsla {
    let ground = if dark { 0x1c1a18 } else { 0xf4f4f6 };
    let tint = profile_color(color);
    let mix = |shift: u32| -> u32 {
        let g = (ground >> shift) & 0xff;
        let t = (tint >> shift) & 0xff;
        (g * 88 + t * 12) / 100
    };
    let rgb = (mix(16) << 16) | (mix(8) << 8) | mix(0);
    let alpha = if dark { 0x99 } else { 0xf2 };
    rgba((rgb << 8) | alpha).into()
}

/// Page-area ground (deeper glass tint than the sidebar).
pub fn page(dark: bool) -> Hsla {
    rgba(if dark { 0x2a2320b3 } else { 0xffffff }).into()
}

/// One glass palette mapped onto `ThemeColor` fields.
struct GlassRoles {
    backdrop: Hsla,
    sidebar: Hsla,
    panel: Hsla,
    #[allow(dead_code)]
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

fn dark_roles() -> GlassRoles {
    GlassRoles {
        backdrop: rgba(0x2a2320b3).into(),
        sidebar: rgba(0x1c1a1899).into(),
        panel: rgba(0x1c1b19f2).into(),
        panel_row: rgba(0x2b2b33ff).into(),
        control: rgba(0xffffff14).into(),
        selected: rgba(0xffffff21).into(),
        hover: rgba(0xffffff10).into(),
        pressed: rgba(0xffffff24).into(),
        hairline: rgba(0xffffff1a).into(),
        sidebar_edge: rgba(0xffffff14).into(),
        lit: rgba(0xffffff26).into(),
        text: rgba(0xf2ede8ff).into(),
        muted: rgba(0xc9bbaecc).into(),
        faint: rgba(0xc9bbaeb3).into(),
        accent: rgba(0xff8a5cff).into(),
        on_accent: rgba(0x1c1a18ff).into(),
        scrim: rgba(0x00000080).into(),
    }
}

fn light_roles() -> GlassRoles {
    GlassRoles {
        backdrop: rgba(0xf1f4f7ff).into(),
        sidebar: rgba(0xf4f4f6f2).into(),
        panel: rgba(0xffffffff).into(),
        panel_row: rgba(0xffffffff).into(),
        control: rgba(0x0000000d).into(),
        selected: rgba(0x00000014).into(),
        hover: rgba(0x0000000d).into(),
        pressed: rgba(0x0000001f).into(),
        hairline: rgba(0x0000001a).into(),
        sidebar_edge: rgba(0x00000014).into(),
        lit: rgba(0xffffffff).into(),
        text: rgba(0x1c1c1eff).into(),
        muted: rgba(0x3c3c43cc).into(),
        faint: rgba(0x3c3c43b3).into(),
        accent: rgba(0x2563c4ff).into(),
        on_accent: rgba(0xffffffff).into(),
        scrim: rgba(0x00000040).into(),
    }
}

fn roles_for(mode: ThemeMode) -> GlassRoles {
    match mode {
        ThemeMode::Dark => dark_roles(),
        ThemeMode::Light => light_roles(),
    }
}

/// Writes one glass palette into the global theme.
fn edit_roles(cx: &mut App, roles: GlassRoles) {
    Theme::update(cx, |theme| {
        theme.background = roles.backdrop;
        theme.foreground = roles.text;
        theme.popover = roles.panel;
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

/// Switches mode, then applies the Zen glass palette.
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
