//! Zen glass theme for the GPUI shell (light + dark).
//!
//! Palettes are Zen's transparent-glass values (owner screenshots
//! plus `desktop-dev` tokens): a dark translucent chrome; the
//! sidebar and window ground are translucent dark tints, the page
//! ground is a deeper tint, and popovers are near-opaque dark
//! panels. Raw values live only here.
//!
//! Blur is window-level, not per-panel: the run entry selects a
//! `WindowBackgroundAppearance` (Acrylic by default, Mica/Mica Alt
//! via `TESSERA_BACKDROP`), and `window_ground` makes the root
//! transparent while that backdrop is active so the OS blur shows
//! through the chrome and page inset. GPUI has no per-element
//! backdrop-blur filter; panels use translucent tints over the
//! window backdrop. In opaque mode the themed ground remains the
//! fallback.
//!
//! Zen metrics: urlbar 36 px pill, workspaces 30 px buttons.
//! Toolbox padding 5-6 px; tab rows ~32 px; essentials tiles
//! 32 px icon-only in the tab column.
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::{rgba, App, Hsla};
use tessera_browser::core::SpaceColor;

/// Measured Zen chrome metrics (logical px; see
/// `ZEN_UI_IMPLEMENTATION_GUIDE.md`). The sidebar owns navigation and
/// the search/URL pill; there is no separate top toolbar strip.
pub const SIDEBAR_WIDTH: f32 = 271.;
pub const SIDEBAR_PAD_LEFT: f32 = 7.;
pub const SIDEBAR_PAD_RIGHT: f32 = 8.;
pub const SIDEBAR_PAD_TOP: f32 = 0.;
pub const SIDEBAR_PAD_BOTTOM: f32 = 0.;
#[allow(dead_code)] // kept for the floating-card geometry option.
pub const SIDEBAR_MARGIN: f32 = 0.;

pub const HEADER_HEIGHT: f32 = 42.;
pub const HEADER_BUTTON: f32 = 28.;
/// Inter-button gap in the 42px sidebar header (row must fill the
/// 271px sidebar exactly once Min/Max/Close are included).
pub const HEADER_GAP: f32 = 8.;

pub const URLBAR_HEIGHT: f32 = 36.;
pub const URLBAR_RADIUS: f32 = 6.5;
pub const URLBAR_PAD_LEFT: f32 = 9.;
pub const URLBAR_PAD_RIGHT: f32 = 8.;
pub const URLBAR_ICON_GAP: f32 = 12.;

pub const ESSENTIAL_TILE_HEIGHT: f32 = 37.;
pub const ESSENTIAL_TILE_GAP: f32 = 7.;
pub const ESSENTIAL_TILE_RADIUS: f32 = 6.5;
pub const URLBAR_TO_TILES_GAP: f32 = 7.;
pub const URLBAR_TO_SPACE_GAP: f32 = 21.;
pub const TILES_TO_SPACE_GAP: f32 = 23.;
pub const SPACE_TO_FIRST_ROW_GAP: f32 = 15.;
pub const FOLDER_PAD_LEFT: f32 = 11.;
pub const FOLDER_ICON_W: f32 = 24.;
pub const FOLDER_ICON_H: f32 = 17.;
pub const FOLDER_ICON_GAP: f32 = 6.;
pub const FOLDER_TO_TAB_GAP: f32 = 14.;

#[allow(dead_code)] // Comfortable measured row height; density_metrics owns live values.
pub const TAB_ROW_HEIGHT: f32 = 36.;
pub const TAB_CHILD_INDENT: f32 = 14.;
pub const TAB_PAD_LEFT: f32 = 8.;
pub const TAB_FAVICON_SIZE: f32 = 16.;
pub const TAB_ICON_GAP: f32 = 10.;
pub const TAB_ROW_GAP: f32 = 4.;
pub const TAB_TO_DIVIDER_GAP: f32 = 13.;
pub const DIVIDER_TO_NEWTAB_GAP: f32 = 24.;

pub const FOOTER_HEIGHT: f32 = 38.;
pub const FOOTER_PAD_BOTTOM: f32 = 11.;
pub const FOOTER_BUTTON: f32 = 24.;

pub const RADIUS_ROW: f32 = 6.5;
pub const RADIUS_TILE: f32 = 6.5;
pub const RADIUS_PANEL: f32 = 12.;
pub const RADIUS_CARD: f32 = 5.;
/// Gap of glass around the page card on top/right/bottom (Zen's inset
/// canvas). The left gap is handled by the caller.
pub const PAGE_INSET: f32 = 8.;
pub const WORKSPACE_BUTTON: f32 = 24.;
/// Top strip removed; kept as a named zero so call sites and tests can
/// assert the single-chrome layout explicitly.
pub const TOOLBAR_HEIGHT: f32 = 0.;
pub const ESSENTIAL_TILE: f32 = ESSENTIAL_TILE_HEIGHT;

// Measured colours (`0xRRGGBBAA`). Opaque dark fallback from the
// maximized reference; glass composites from the floating reference.
pub const BG_SIDEBAR_OPAQUE: u32 = 0x131313FF;
pub const BG_CARD_OPAQUE: u32 = 0x1F1F1FFF;
pub const BG_SIDEBAR_GLASS: u32 = 0x24271D5C;
pub const BG_CARD_GLASS: u32 = 0xFFFFFF1A;
pub const SURFACE_URLBAR: u32 = 0xFFFFFF1D;
pub const SURFACE_TILE: u32 = 0xFFFFFF1A;
pub const SURFACE_TAB_ACTIVE: u32 = 0xFFFFFF21;
pub const SURFACE_DIVIDER: u32 = 0xFFFFFF1A;
pub const SHADOW_CARD_EDGE: u32 = 0x00000014;
pub const TEXT_PRIMARY: u32 = 0xCBD0D4FF;
pub const TEXT_SECONDARY: u32 = 0xC8CDD1FF;
pub const TEXT_MUTED: u32 = 0x929598FF;
pub const TEXT_MICRO: u32 = 0x6E7072FF;
pub const ICON_ACTIVE: u32 = 0x979797FF;
pub const ICON_DISABLED: u32 = 0x555555FF;
pub const ICON_FOOTER_ADD: u32 = 0x8C8C8CFF;

static GLASS_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Records whether the selected window backdrop should show through
/// the transparent root ground.
pub fn set_glass_active(on: bool) {
    GLASS_ACTIVE.store(on, Ordering::Relaxed);
}

/// Whether an OS backdrop (Acrylic/Mica) is active. Set once at
/// startup in `lib.rs` before the first render; opaque mode keeps
/// the measured solid grounds.
pub fn is_glass_active() -> bool {
    GLASS_ACTIVE.load(Ordering::Relaxed)
}

/// Window ground: fully clear when an OS backdrop (Acrylic/Mica) is
/// showing through, otherwise the themed ground.
pub fn window_ground(fallback: Hsla) -> Hsla {
    if GLASS_ACTIVE.load(Ordering::Relaxed) {
        rgba(0x00000000).into()
    } else {
        fallback
    }
}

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

/// Sidebar ground: neutral glass composite (or opaque `#131313`).
/// The Space colour is mixed lightly (6%) so the sidebar stays
/// neutral instead of washing heavily brown/orange.
pub fn space_backdrop(color: SpaceColor, dark: bool) -> Hsla {
    if !dark {
        let alpha = if is_glass_active() { 0xB8 } else { 0xFF };
        return rgba((0xF4F4F6 << 8) | alpha).into();
    }
    if !is_glass_active() {
        return rgba(BG_SIDEBAR_OPAQUE).into();
    }
    let ground = 0x24271D_u32;
    let tint = profile_color(color);
    let mix = |shift: u32| -> u32 {
        let g = (ground >> shift) & 0xFF;
        let t = (tint >> shift) & 0xFF;
        (g * 94 + t * 6) / 100
    };
    let rgb = (mix(16) << 16) | (mix(8) << 8) | mix(0);
    rgba((rgb << 8) | 0x5C).into()
}

/// Page-area ground (internal GPUI pages only; CEF is opaque).
pub fn page(dark: bool) -> Hsla {
    if !dark {
        return rgba(0xFFFFFFFF).into();
    }
    rgba(if is_glass_active() {
        BG_CARD_GLASS
    } else {
        BG_CARD_OPAQUE
    })
    .into()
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
    let glass = is_glass_active();
    GlassRoles {
        backdrop: rgba(if glass { BG_CARD_GLASS } else { BG_CARD_OPAQUE }).into(),
        sidebar: rgba(if glass {
            BG_SIDEBAR_GLASS
        } else {
            BG_SIDEBAR_OPAQUE
        })
        .into(),
        panel: rgba(0x1C1B19F2).into(),
        panel_row: rgba(0x2B2B33FF).into(),
        control: rgba(SURFACE_URLBAR).into(),
        selected: rgba(SURFACE_TAB_ACTIVE).into(),
        hover: rgba(0xFFFFFF10).into(),
        pressed: rgba(0xFFFFFF24).into(),
        hairline: rgba(SURFACE_DIVIDER).into(),
        sidebar_edge: rgba(0x00000000).into(),
        lit: rgba(0xFFFFFF26).into(),
        text: rgba(TEXT_PRIMARY).into(),
        muted: rgba(TEXT_MUTED).into(),
        faint: rgba(TEXT_MICRO).into(),
        accent: rgba(0xFF8A5CFF).into(),
        on_accent: rgba(0x131313FF).into(),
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
