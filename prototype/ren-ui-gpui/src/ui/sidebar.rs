/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! The sidebar: window controls, navigation, the search / URL pill,
//! extension action buttons, Essentials tiles, pinned and normal tabs,
//! and the workspace switcher footer.
//!
//! The sidebar layout and dark tokens follow Tessera's Zen-glass / Tarn
//! Solid design system (measured in `prototype/tessera-gpui`); the page
//! card, overlays and their palette remain Ren-styled. Every control
//! registers a [`HitRegion`] instead of an egui response; the root view
//! dispatches clicks from those regions.

use gpui::FontWeight;

use crate::model::{host_label, Tab, TabKind};

use super::icons::Icon;
use super::paint::{CursorKind, HitRegion, Painter, UiRect, WindowControlRects};
use super::state::{AppState, EditField, Panel, UiAction};
use super::theme::{
    rgba_u32, scale_alpha, sidebar_ground, space_dot_color, Color32, ACCENT, DIVIDER_TO_NEWTAB_GAP,
    ESSENTIAL_TILE_GAP, ESSENTIAL_TILE_HEIGHT, ESSENTIAL_TILE_RADIUS, FOOTER_BUTTON,
    FOOTER_EDGE_LEFT, FOOTER_EDGE_RIGHT, FOOTER_HEIGHT, FOOTER_PAD_BOTTOM, GEIST_FONT, HEADER_GAP,
    HEADER_HEIGHT, HOVER_WASH, RADIUS_PANEL, RADIUS_ROW, SIDEBAR_PAD_LEFT, SIDEBAR_PAD_RIGHT,
    SPACE_TO_FIRST_ROW_GAP, SURFACE_DIVIDER, SURFACE_TAB_ACTIVE, SURFACE_TILE, SURFACE_URLBAR,
    TAB_FAVICON_SIZE, TAB_ICON_GAP, TAB_PAD_LEFT, TAB_ROW_GAP, TAB_ROW_HEIGHT, TAB_TO_DIVIDER_GAP,
    TEXT_MUTED, TEXT_PRIMARY, TILES_TO_SPACE_GAP, TOOLBAR_BUTTON, URLBAR_HEIGHT, URLBAR_ICON_GAP,
    URLBAR_PAD_LEFT, URLBAR_PAD_RIGHT, URLBAR_RADIUS, URLBAR_TO_SPACE_GAP, URLBAR_TO_TILES_GAP,
    WINDOW_CONTROL_BUTTON,
};

/// Glyph rect sides passed to [`Painter::paint_icon`] (which draws the
/// glyph at 60% of the rect) so the painted icons land near Tessera's
/// 16/14/12/11 px icon boxes.
const GLYPH_TOOLBAR: f32 = 32.0;
const GLYPH_SEARCH: f32 = 34.0;
const GLYPH_URL_ACTION: f32 = 28.0;
const GLYPH_PIN: f32 = 36.0;
const GLYPH_CLOSE: f32 = 31.0;
const GLYPH_ACTION_BUTTON: f32 = 30.0;
const GLYPH_FOOTER: f32 = 32.0;
const GLYPH_SMALL_PLUS: f32 = 24.0;

/// Gap in the footer's Space dot / add-button row.
const FOOTER_GAP: f32 = 4.0;
/// Gap between extension action buttons.
const ACTION_BUTTON_GAP: f32 = 4.0;
/// Opacity applied to unloaded (discarded-equivalent) tab rows.
const UNLOADED_ROW_FADE: f32 = 0.55;
/// Alpha multiplier for inactive Space dots.
const INACTIVE_DOT_ALPHA: f32 = 0.45;
/// Alpha of the Space-tinted tab avatar tile (25%).
const AVATAR_TILE_ALPHA: u8 = 64;

/// Geometry recorded by the sidebar paint pass.
#[derive(Clone, Debug, Default)]
pub struct SidebarLayout {
    pub tab_list_rect: UiRect,
    pub tab_list_max_scroll: f32,
    pub footer_rect: UiRect,
    pub header_menu_rect: UiRect,
    pub window_controls: WindowControlRects,
    pub drag_strips: Vec<UiRect>,
    pub action_rects: Vec<(String, UiRect)>,
    pub animating: bool,
}

/// Rects of the sidebar header controls, in window points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeaderControls {
    pub menu: UiRect,
    pub sidebar_toggle: UiRect,
    pub back: UiRect,
    pub forward: UiRect,
    pub reload: UiRect,
    pub minimize: UiRect,
    pub maximize: UiRect,
    pub close: UiRect,
    pub drag_between: Option<UiRect>,
}

/// Computes the header button rects for a sidebar whose inner content spans
/// `inner_x..inner_right` starting at `header_y`.
///
/// Left: Ellipsis 28, gap 8, Sidebar toggle 28. Right: Back 28, gap 8,
/// Forward 28, gap 8, Reload 28, then Min/Max/Close 24 each with no gaps.
/// The remaining middle span is the native drag strip.
pub fn header_controls(inner_x: f32, inner_right: f32, header_y: f32) -> HeaderControls {
    let button_y = header_y + (HEADER_HEIGHT - TOOLBAR_BUTTON) / 2.0;
    let control_y = header_y + (HEADER_HEIGHT - WINDOW_CONTROL_BUTTON) / 2.0;

    let menu = UiRect::new(inner_x, button_y, TOOLBAR_BUTTON, TOOLBAR_BUTTON);
    let sidebar_toggle = UiRect::new(
        menu.right() + HEADER_GAP,
        button_y,
        TOOLBAR_BUTTON,
        TOOLBAR_BUTTON,
    );

    let close = UiRect::new(
        inner_right - WINDOW_CONTROL_BUTTON,
        control_y,
        WINDOW_CONTROL_BUTTON,
        WINDOW_CONTROL_BUTTON,
    );
    let maximize = UiRect::new(
        close.x - WINDOW_CONTROL_BUTTON,
        control_y,
        WINDOW_CONTROL_BUTTON,
        WINDOW_CONTROL_BUTTON,
    );
    let minimize = UiRect::new(
        maximize.x - WINDOW_CONTROL_BUTTON,
        control_y,
        WINDOW_CONTROL_BUTTON,
        WINDOW_CONTROL_BUTTON,
    );

    let reload = UiRect::new(
        minimize.x - TOOLBAR_BUTTON,
        button_y,
        TOOLBAR_BUTTON,
        TOOLBAR_BUTTON,
    );
    let forward = UiRect::new(
        reload.x - HEADER_GAP - TOOLBAR_BUTTON,
        button_y,
        TOOLBAR_BUTTON,
        TOOLBAR_BUTTON,
    );
    let back = UiRect::new(
        forward.x - HEADER_GAP - TOOLBAR_BUTTON,
        button_y,
        TOOLBAR_BUTTON,
        TOOLBAR_BUTTON,
    );

    let drag_left = sidebar_toggle.right();
    let drag_w = back.x - drag_left;
    let drag_between =
        (drag_w > 8.0).then(|| UiRect::new(drag_left, header_y, drag_w, HEADER_HEIGHT));

    HeaderControls {
        menu,
        sidebar_toggle,
        back,
        forward,
        reload,
        minimize,
        maximize,
        close,
        drag_between,
    }
}

/// Rects of the sidebar footer controls, in window points.
#[derive(Clone, Debug, PartialEq)]
pub struct FooterControls {
    pub center_y: f32,
    pub gear: UiRect,
    pub workspaces: Vec<UiRect>,
    pub add: UiRect,
    pub downloads: UiRect,
}

/// Computes the footer control rects: gear on the left, Space dots plus
/// add button centred in the padded content box, downloads on the right.
pub fn footer_controls(footer: UiRect, workspace_count: usize) -> FooterControls {
    let center_y = footer.y + (FOOTER_HEIGHT - FOOTER_PAD_BOTTOM) / 2.0;
    let gear = UiRect::from_center_size(
        footer.x + FOOTER_EDGE_LEFT + TOOLBAR_BUTTON / 2.0,
        center_y,
        TOOLBAR_BUTTON,
        TOOLBAR_BUTTON,
    );
    let downloads = UiRect::from_center_size(
        footer.right() - FOOTER_EDGE_RIGHT - TOOLBAR_BUTTON / 2.0,
        center_y,
        TOOLBAR_BUTTON,
        TOOLBAR_BUTTON,
    );

    let content_left = footer.x + FOOTER_EDGE_LEFT;
    let content_right = footer.right() - FOOTER_EDGE_RIGHT;
    let total_w = workspace_count as f32 * (FOOTER_BUTTON + FOOTER_GAP) + TOOLBAR_BUTTON;
    let mut x = content_left + ((content_right - content_left - total_w) / 2.0).max(0.0);

    let mut workspaces = Vec::with_capacity(workspace_count);
    for _ in 0..workspace_count {
        workspaces.push(UiRect::from_center_size(
            x + FOOTER_BUTTON / 2.0,
            center_y,
            FOOTER_BUTTON,
            FOOTER_BUTTON,
        ));
        x += FOOTER_BUTTON + FOOTER_GAP;
    }
    let add = UiRect::from_center_size(
        x + TOOLBAR_BUTTON / 2.0,
        center_y,
        TOOLBAR_BUTTON,
        TOOLBAR_BUTTON,
    );

    FooterControls {
        center_y,
        gear,
        workspaces,
        add,
        downloads,
    }
}

/// Vertical plan for the scrollable pinned/normal tab list.
#[derive(Clone, Debug, PartialEq)]
pub struct TabListPlan {
    pub pinned_tops: Vec<f32>,
    pub separator_y: Option<f32>,
    pub normal_tops: Vec<f32>,
    pub content_height: f32,
}

/// Lays out pinned rows, an optional pinned/normal hairline separator, and
/// normal rows from `list_y`. Row tops are at scroll offset zero.
pub fn plan_tab_list(list_y: f32, pinned_count: usize, normal_count: usize) -> TabListPlan {
    let mut cursor = list_y + TAB_ROW_GAP;
    let mut pinned_tops = Vec::with_capacity(pinned_count);
    for _ in 0..pinned_count {
        pinned_tops.push(cursor);
        cursor += TAB_ROW_HEIGHT + TAB_ROW_GAP;
    }

    let mut separator_y = None;
    if pinned_count > 0 && normal_count > 0 {
        let last_pinned_bottom = cursor - TAB_ROW_GAP;
        let sep_y = last_pinned_bottom + TAB_TO_DIVIDER_GAP;
        separator_y = Some(sep_y);
        cursor = sep_y + 1.0 + TAB_TO_DIVIDER_GAP + TAB_ROW_GAP;
    }

    let mut normal_tops = Vec::with_capacity(normal_count);
    for _ in 0..normal_count {
        normal_tops.push(cursor);
        cursor += TAB_ROW_HEIGHT + TAB_ROW_GAP;
    }

    let content_height = if pinned_tops.is_empty() && normal_tops.is_empty() {
        0.0
    } else {
        (cursor - TAB_ROW_GAP - list_y).max(0.0)
    };

    TabListPlan {
        pinned_tops,
        separator_y,
        normal_tops,
        content_height,
    }
}

/// Equal-width Essentials tile rects in one row, starting at `top`.
pub fn tile_rects(inner_x: f32, inner_w: f32, top: f32, count: usize) -> Vec<UiRect> {
    if count == 0 {
        return Vec::new();
    }
    let gap = ESSENTIAL_TILE_GAP;
    let tile_w = ((inner_w - gap * (count as f32 - 1.0)) / count as f32).max(0.0);
    (0..count)
        .map(|i| {
            UiRect::new(
                inner_x + i as f32 * (tile_w + gap),
                top,
                tile_w,
                ESSENTIAL_TILE_HEIGHT,
            )
        })
        .collect()
}

/// First character of a title, uppercased, for Essentials tiles and tab
/// avatar fallbacks.
pub fn initial_letter(title: &str) -> String {
    title
        .trim()
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_default()
}

fn active_space_index(state: &AppState) -> usize {
    let id = state.tabs.active_workspace;
    state
        .tabs
        .workspaces
        .iter()
        .position(|workspace| workspace.id == id)
        .unwrap_or(0)
}

fn avatar_tile_bg(dot: Color32) -> Color32 {
    Color32 {
        a: AVATAR_TILE_ALPHA,
        ..dot
    }
}

fn paint_glyph(painter: &mut Painter, cx: f32, cy: f32, side: f32, icon: Icon, color: Color32) {
    painter.paint_icon(UiRect::from_center_size(cx, cy, side, side), icon, color);
}

fn hovered_in_clip(painter: &Painter, rect: UiRect, clip: UiRect) -> bool {
    painter.hovered(rect)
        && painter
            .hover_pointer
            .is_some_and(|(x, y)| clip.contains(x, y))
}

/// Paints the sidebar into `rect`. `compact` draws it as a floating panel
/// sliding in over the page card (Ren's compact mode).
pub fn draw(painter: &mut Painter, state: &AppState, rect: UiRect, compact: bool) -> SidebarLayout {
    let mut out = SidebarLayout::default();
    let space_index = active_space_index(state);
    let space_dot = space_dot_color(space_index);
    let ground = sidebar_ground(space_index, compact);

    if compact {
        painter.shadow(rect, RADIUS_PANEL, 90);
        painter.rect(rect, RADIUS_PANEL, ground);
        painter.stroke(rect, RADIUS_PANEL, 1.0, rgba_u32(SURFACE_DIVIDER));
    } else {
        painter.rect(rect, 0.0, ground);
    }

    // The empty parts of the sidebar move the window, like a title bar.
    let mut background = HitRegion::new(rect);
    background.drag_window = true;
    painter.register(background);

    let inner_x = rect.x + SIDEBAR_PAD_LEFT;
    let inner_right = rect.right() - SIDEBAR_PAD_RIGHT;
    let inner_w = (inner_right - inner_x).max(0.0);
    let header_y = rect.y;
    let header = header_controls(inner_x, inner_right, header_y);
    let active = state.tabs.active();
    let can_back = active.is_some_and(|tab| tab.can_go_back);
    let can_forward = active.is_some_and(|tab| tab.can_go_forward);

    if let Some(drag) = header.drag_between {
        out.drag_strips.push(drag);
    }
    toolbar_button(
        painter,
        header.menu,
        Icon::Ellipsis,
        true,
        UiAction::TogglePanel(Panel::Settings),
        "Settings",
        GLYPH_TOOLBAR,
    );
    toolbar_button(
        painter,
        header.sidebar_toggle,
        Icon::Sidebar,
        true,
        UiAction::ToggleCompact,
        "Toggle compact mode",
        GLYPH_TOOLBAR,
    );
    toolbar_button(
        painter,
        header.back,
        Icon::Back,
        can_back,
        UiAction::Back,
        "Back",
        GLYPH_TOOLBAR,
    );
    toolbar_button(
        painter,
        header.forward,
        Icon::Forward,
        can_forward,
        UiAction::Forward,
        "Forward",
        GLYPH_TOOLBAR,
    );
    toolbar_button(
        painter,
        header.reload,
        Icon::Reload,
        active.is_some(),
        UiAction::Reload,
        "Reload",
        GLYPH_TOOLBAR,
    );

    window_button(
        painter,
        header.minimize,
        Icon::Minimize,
        UiAction::WindowMinimize,
    );
    let max_icon = if state.maximized {
        Icon::Restore
    } else {
        Icon::Maximize
    };
    window_button(
        painter,
        header.maximize,
        max_icon,
        UiAction::WindowToggleMaximize,
    );
    window_button(painter, header.close, Icon::Close, UiAction::WindowClose);
    out.window_controls = WindowControlRects {
        minimize: Some(header.minimize),
        maximize: Some(header.maximize),
        close: Some(header.close),
    };
    out.header_menu_rect = header.menu;

    // Search / URL pill.
    let pill = UiRect::new(inner_x, header_y + HEADER_HEIGHT, inner_w, URLBAR_HEIGHT);
    address_bar(painter, state, pill);
    let mut y = pill.bottom();

    // Extension action buttons (compact fixture row kept for popup anchoring).
    if !state.action_buttons.is_empty() {
        y += URLBAR_TO_TILES_GAP;
        let mut x = inner_x;
        for button in &state.action_buttons {
            if x + TOOLBAR_BUTTON > inner_right {
                break;
            }
            let r = UiRect::new(x, y, TOOLBAR_BUTTON, TOOLBAR_BUTTON);
            if painter.hovered(r) {
                painter.rect(r, RADIUS_ROW, rgba_u32(HOVER_WASH));
            }
            let color = if button.enabled {
                rgba_u32(TEXT_PRIMARY)
            } else {
                scale_alpha(rgba_u32(TEXT_MUTED), 0.4)
            };
            paint_glyph(
                painter,
                r.center_x(),
                r.center_y(),
                GLYPH_ACTION_BUTTON,
                Icon::Puzzle,
                color,
            );
            if !button.badge.is_empty() {
                let text_w =
                    painter.text_width_font(&button.badge, 9.0, GEIST_FONT, FontWeight::SEMIBOLD);
                let size_w = text_w.max(8.0) + 6.0;
                let badge = UiRect::new(r.right() - size_w, r.bottom() - 12.0, size_w, 12.0);
                painter.rect(badge, 5.0, button.badge_color);
                painter.text_cc_font(
                    badge.center_x(),
                    badge.center_y(),
                    &button.badge,
                    9.0,
                    Color32::WHITE,
                    GEIST_FONT,
                    FontWeight::SEMIBOLD,
                );
            }
            painter.register(
                HitRegion::new(r)
                    .click(UiAction::ExtensionAction(button.ext_id.clone()))
                    .tooltip(button.title.clone())
                    .cursor(CursorKind::PointingHand),
            );
            out.action_rects.push((button.ext_id.clone(), r));
            x += TOOLBAR_BUTTON + ACTION_BUTTON_GAP;
        }
        y += TOOLBAR_BUTTON;
    }

    let active_id = state.tabs.active_id();

    // Essentials tiles: one equal-width row, global to every workspace.
    let essentials: Vec<&Tab> = state.tabs.essentials().collect();
    let has_tiles = !essentials.is_empty();
    if has_tiles {
        y += URLBAR_TO_TILES_GAP;
        let rects = tile_rects(inner_x, inner_w, y, essentials.len());
        for (tab, tile) in essentials.iter().zip(rects) {
            let is_active = active_id == Some(tab.id);
            let hovered = painter.hovered(tile);
            // Hover replaces the tile colour (shipping behaviour); stacking
            // both washes made active tiles too bright.
            let bg = if hovered {
                HOVER_WASH
            } else if is_active {
                SURFACE_TAB_ACTIVE
            } else {
                SURFACE_TILE
            };
            painter.rect(tile, ESSENTIAL_TILE_RADIUS, rgba_u32(bg));
            painter.text_cc_font(
                tile.center_x(),
                tile.center_y(),
                &initial_letter(&tab.title),
                12.0,
                space_dot,
                GEIST_FONT,
                FontWeight::SEMIBOLD,
            );
            painter.register(
                HitRegion::new(tile)
                    .click(UiAction::Activate(tab.id))
                    .middle(UiAction::Close(tab.id))
                    .right(UiAction::OpenTabMenu(tab.id))
                    .tooltip(tab.title.clone())
                    .cursor(CursorKind::PointingHand),
            );
        }
        y += ESSENTIAL_TILE_HEIGHT;
    }

    // Named Space label: the current workspace name.
    let workspace = state.tabs.current_workspace();
    let has_label = workspace.is_some();
    if let Some(workspace) = workspace {
        y += if has_tiles {
            TILES_TO_SPACE_GAP
        } else {
            URLBAR_TO_SPACE_GAP
        };
        let label_h = 12.0 * 1.3;
        let label = UiRect::new(inner_x, y, inner_w, label_h);
        painter.text_clipped_font(
            label,
            inner_x + 9.0,
            label.center_y(),
            &workspace.name,
            12.0,
            rgba_u32(TEXT_MUTED),
            GEIST_FONT,
            FontWeight::MEDIUM,
        );
        y += label_h;
    }

    // New Tab row above the tab list.
    y += if has_tiles || has_label {
        SPACE_TO_FIRST_ROW_GAP
    } else {
        URLBAR_TO_SPACE_GAP
    };
    let new_tab = UiRect::new(inner_x, y, inner_w, TAB_ROW_HEIGHT);
    if painter.hovered(new_tab) {
        painter.rect(new_tab, RADIUS_ROW, rgba_u32(HOVER_WASH));
    }
    paint_glyph(
        painter,
        new_tab.x + 12.0 + 6.0,
        new_tab.center_y(),
        GLYPH_SMALL_PLUS,
        Icon::Plus,
        rgba_u32(TEXT_MUTED),
    );
    painter.text_lc_font(
        new_tab.x + 12.0 + 12.0 + 12.0,
        new_tab.center_y(),
        "New Tab",
        13.0,
        rgba_u32(TEXT_MUTED),
        GEIST_FONT,
        FontWeight::NORMAL,
    );
    painter.register(
        HitRegion::new(new_tab)
            .click(UiAction::OpenCommandBar)
            .cursor(CursorKind::PointingHand),
    );
    y = new_tab.bottom();

    // Hairline divider: mt 13, h 1, mb 24.
    let divider_y = y + TAB_TO_DIVIDER_GAP;
    painter.rect(
        UiRect::new(inner_x, divider_y, inner_w, 1.0),
        0.0,
        rgba_u32(SURFACE_DIVIDER),
    );
    let list_top = divider_y + 1.0 + DIVIDER_TO_NEWTAB_GAP;

    // Footer box (fixed at the bottom of the sidebar).
    let footer = UiRect::new(
        inner_x,
        rect.bottom() - FOOTER_HEIGHT,
        inner_w,
        FOOTER_HEIGHT,
    );
    out.footer_rect = footer;

    // Pinned and normal tabs, scrollable.
    let pinned: Vec<&Tab> = state
        .tabs
        .workspace_tabs()
        .filter(|tab| tab.kind == TabKind::Pinned)
        .collect();
    let normals: Vec<&Tab> = state
        .tabs
        .workspace_tabs()
        .filter(|tab| tab.kind == TabKind::Normal)
        .collect();
    let plan = plan_tab_list(list_top, pinned.len(), normals.len());
    let list_rect = UiRect::new(
        inner_x,
        list_top,
        inner_w,
        (footer.y - 6.0 - list_top).max(0.0),
    );
    let max_scroll = (plan.content_height - list_rect.h).max(0.0);
    let scroll = state.ui.tab_scroll.clamp(0.0, max_scroll);
    out.tab_list_rect = list_rect;
    out.tab_list_max_scroll = max_scroll;

    if list_rect.h > 0.0 {
        painter.with_clip(list_rect, |p| {
            if let Some(sep_y) = plan.separator_y {
                let sep = UiRect::new(list_rect.x, sep_y - scroll, list_rect.w, 1.0);
                if sep.bottom() > list_rect.y && sep.y < list_rect.bottom() {
                    p.rect(sep, 0.0, rgba_u32(SURFACE_DIVIDER));
                }
            }
            for (tab, top) in pinned.iter().zip(plan.pinned_tops.iter()) {
                tab_row(
                    p,
                    tab,
                    active_id == Some(tab.id),
                    top - scroll,
                    list_rect,
                    space_dot,
                    state.time,
                );
            }
            for (tab, top) in normals.iter().zip(plan.normal_tops.iter()) {
                tab_row(
                    p,
                    tab,
                    active_id == Some(tab.id),
                    top - scroll,
                    list_rect,
                    space_dot,
                    state.time,
                );
            }
        });
    }

    out.animating = essentials
        .iter()
        .chain(pinned.iter())
        .chain(normals.iter())
        .any(|tab| tab.is_loading());

    footer_bar(painter, state, footer);
    out
}

fn address_bar(painter: &mut Painter, state: &AppState, rect: UiRect) {
    let active = state.tabs.active();
    let editing = state.ui.url_editing;
    painter.rect(rect, URLBAR_RADIUS, rgba_u32(SURFACE_URLBAR));

    let search_cx = rect.x + URLBAR_PAD_LEFT + 7.0;
    paint_glyph(
        painter,
        search_cx,
        rect.center_y(),
        GLYPH_SEARCH,
        Icon::Search,
        rgba_u32(TEXT_MUTED),
    );

    // Register the pill click region first so the Shield/Star buttons on top
    // win the reverse hit test.
    let pill_action = if editing {
        UiAction::FocusField(EditField::Address)
    } else {
        UiAction::EditUrl
    };
    painter.register(
        HitRegion::new(rect)
            .click(pill_action)
            .cursor(CursorKind::Text),
    );

    let mut text_right = rect.right() - URLBAR_PAD_RIGHT;
    if !editing {
        let star = UiRect::new(
            rect.right() - URLBAR_PAD_RIGHT - TOOLBAR_BUTTON,
            rect.center_y() - TOOLBAR_BUTTON / 2.0,
            TOOLBAR_BUTTON,
            TOOLBAR_BUTTON,
        );
        let shield = UiRect::new(
            star.x - URLBAR_ICON_GAP - TOOLBAR_BUTTON,
            star.y,
            TOOLBAR_BUTTON,
            TOOLBAR_BUTTON,
        );

        let blocked = active.map_or(0, |tab| tab.blocked_requests);
        let shield_notice = if blocked > 0 {
            format!("Shield: {blocked} request(s) blocked on this page")
        } else {
            "Shield: No blocked requests on this page".to_owned()
        };
        if painter.hovered(shield) {
            painter.rect(shield, RADIUS_ROW, rgba_u32(HOVER_WASH));
        }
        paint_glyph(
            painter,
            shield.center_x(),
            shield.center_y(),
            GLYPH_URL_ACTION,
            Icon::Shield,
            rgba_u32(TEXT_MUTED),
        );
        painter.register(
            HitRegion::new(shield)
                .click(UiAction::LocalNotice(shield_notice.clone()))
                .tooltip(shield_notice)
                .cursor(CursorKind::PointingHand),
        );

        let star_notice = "Bookmarks are not part of this prototype";
        if painter.hovered(star) {
            painter.rect(star, RADIUS_ROW, rgba_u32(HOVER_WASH));
        }
        paint_glyph(
            painter,
            star.center_x(),
            star.center_y(),
            GLYPH_URL_ACTION,
            Icon::Star,
            rgba_u32(TEXT_MUTED),
        );
        painter.register(
            HitRegion::new(star)
                .click(UiAction::LocalNotice(star_notice.to_owned()))
                .tooltip(star_notice)
                .cursor(CursorKind::PointingHand),
        );

        text_right = shield.x - URLBAR_ICON_GAP;
    }

    let text_x = rect.x + URLBAR_PAD_LEFT + 14.0 + URLBAR_ICON_GAP;
    let text_rect = UiRect::from_min_max(text_x, rect.y, text_right.max(text_x), rect.bottom());
    let cy = rect.center_y();
    if editing {
        let empty = state.ui.url_text.is_empty();
        let shown = if empty {
            "Search or enter address"
        } else {
            state.ui.url_text.as_str()
        };
        let color = if empty {
            rgba_u32(TEXT_MUTED)
        } else {
            rgba_u32(TEXT_PRIMARY)
        };
        if !empty && state.ui.url_select_all {
            let shown_w = painter.text_width_font(shown, 13.0, GEIST_FONT, FontWeight::NORMAL);
            let hl_w = shown_w.min((text_rect.right() - text_x).max(0.0));
            if hl_w > 0.0 {
                painter.rect(
                    UiRect::new(text_x - 1.0, cy - 9.0, hl_w + 2.0, 18.0),
                    3.0,
                    rgba_u32(SURFACE_TAB_ACTIVE),
                );
            }
        }
        painter.text_clipped_font(
            text_rect,
            text_x,
            cy,
            shown,
            13.0,
            color,
            GEIST_FONT,
            FontWeight::NORMAL,
        );
        if state.ui.active_field == Some(EditField::Address) {
            let prefix: String = state.ui.url_text.chars().take(state.ui.caret).collect();
            let prefix_w = painter.text_width_font(&prefix, 13.0, GEIST_FONT, FontWeight::NORMAL);
            let max_x = (text_rect.right() - 1.0).max(text_x);
            let caret_x = (text_x + prefix_w).clamp(text_x, max_x);
            painter.line(caret_x, cy - 9.0, caret_x, cy + 9.0, 1.5, rgba_u32(ACCENT));
        }
    } else {
        let placeholder = active.is_none();
        let shown = active
            .map(|tab| host_label(&tab.url))
            .unwrap_or_else(|| "Search or enter address".to_owned());
        let color = if placeholder {
            rgba_u32(TEXT_MUTED)
        } else {
            rgba_u32(TEXT_PRIMARY)
        };
        painter.text_clipped_font(
            text_rect,
            text_x,
            cy,
            &shown,
            13.0,
            color,
            GEIST_FONT,
            FontWeight::NORMAL,
        );
    }
}

fn tab_row(
    painter: &mut Painter,
    tab: &Tab,
    is_active: bool,
    top: f32,
    clip: UiRect,
    space_dot: Color32,
    time: f64,
) {
    let r = UiRect::new(clip.x, top, clip.w, TAB_ROW_HEIGHT);
    if r.bottom() <= clip.y || r.y >= clip.bottom() {
        return;
    }

    let unloaded = !tab.is_loaded() && !tab.is_loading();
    let row_alpha = if unloaded { UNLOADED_ROW_FADE } else { 1.0 };
    let hovered = hovered_in_clip(painter, r, clip);
    // Hover replaces the active colour (shipping behaviour), and unloaded
    // rows fade their background too.
    if hovered {
        painter.rect(r, RADIUS_ROW, scale_alpha(rgba_u32(HOVER_WASH), row_alpha));
    } else if is_active {
        painter.rect(
            r,
            RADIUS_ROW,
            scale_alpha(rgba_u32(SURFACE_TAB_ACTIVE), row_alpha),
        );
    }

    // Avatar slot: rotating spinner while loading, else the Space-tinted
    // initial tile.
    let avatar = UiRect::new(
        r.x + TAB_PAD_LEFT,
        r.center_y() - TAB_FAVICON_SIZE / 2.0,
        TAB_FAVICON_SIZE,
        TAB_FAVICON_SIZE,
    );
    if tab.is_loading() {
        painter.paint_spinner(
            UiRect::from_center_size(avatar.center_x(), avatar.center_y(), 28.0, 28.0),
            scale_alpha(rgba_u32(TEXT_MUTED), row_alpha),
            time,
        );
    } else {
        painter.rect(
            avatar,
            5.0,
            scale_alpha(avatar_tile_bg(space_dot), row_alpha),
        );
        let initial = initial_letter(&tab.title);
        if !initial.is_empty() {
            painter.text_cc_font(
                avatar.center_x(),
                avatar.center_y(),
                &initial,
                10.0,
                scale_alpha(space_dot, row_alpha),
                GEIST_FONT,
                FontWeight::NORMAL,
            );
        }
    }

    // Right-hand affordances: optional pin, always-visible close button.
    let close = UiRect::new(r.right() - 4.0 - 18.0, r.center_y() - 9.0, 18.0, 18.0);
    let mut content_right = close.x - TAB_ICON_GAP;
    if tab.kind == TabKind::Pinned {
        let pin = UiRect::new(content_right - 12.0, r.center_y() - 6.0, 12.0, 12.0);
        paint_glyph(
            painter,
            pin.center_x(),
            pin.center_y(),
            GLYPH_PIN,
            Icon::Pin,
            scale_alpha(rgba_u32(TEXT_MUTED), row_alpha),
        );
        content_right = pin.x - TAB_ICON_GAP;
    }

    let title_x = avatar.right() + TAB_ICON_GAP;
    let title_rect = UiRect::from_min_max(title_x, r.y, content_right.max(title_x), r.bottom());
    painter.text_clipped_font(
        title_rect,
        title_x,
        r.center_y(),
        &tab.title,
        13.0,
        scale_alpha(rgba_u32(TEXT_PRIMARY), row_alpha),
        GEIST_FONT,
        FontWeight::NORMAL,
    );

    // Row-level interactions first; the close button is registered after so
    // it sits on top.
    painter.register_clipped(
        HitRegion::new(r)
            .click(UiAction::Activate(tab.id))
            .middle(UiAction::Close(tab.id))
            .right(UiAction::OpenTabMenu(tab.id))
            .tooltip(tab.title.clone())
            .cursor(CursorKind::PointingHand),
        clip,
    );

    if hovered_in_clip(painter, close, clip) {
        painter.rect(close, 5.0, scale_alpha(rgba_u32(HOVER_WASH), row_alpha));
    }
    paint_glyph(
        painter,
        close.center_x(),
        close.center_y(),
        GLYPH_CLOSE,
        Icon::Close,
        scale_alpha(rgba_u32(TEXT_MUTED), row_alpha),
    );
    painter.register_clipped(
        HitRegion::new(close)
            .click(UiAction::Close(tab.id))
            .cursor(CursorKind::PointingHand),
        clip,
    );
}

fn toolbar_button(
    painter: &mut Painter,
    rect: UiRect,
    icon: Icon,
    enabled: bool,
    action: UiAction,
    tooltip: &str,
    glyph_side: f32,
) {
    let hovered = painter.hovered(rect);
    if enabled && hovered {
        painter.rect(rect, RADIUS_ROW, rgba_u32(HOVER_WASH));
    }
    let color = if enabled {
        rgba_u32(TEXT_PRIMARY)
    } else {
        scale_alpha(rgba_u32(TEXT_MUTED), 0.4)
    };
    paint_glyph(
        painter,
        rect.center_x(),
        rect.center_y(),
        glyph_side,
        icon,
        color,
    );
    if enabled {
        painter.register(
            HitRegion::new(rect)
                .click(action)
                .tooltip(tooltip)
                .cursor(CursorKind::PointingHand),
        );
    }
}

fn window_button(painter: &mut Painter, rect: UiRect, icon: Icon, action: UiAction) {
    if painter.hovered(rect) {
        painter.rect(rect, RADIUS_ROW, rgba_u32(HOVER_WASH));
    }
    // Per-glyph sides so each lands near Tessera's box (16px min/close,
    // ~9px maximize box, ~11px restore field) despite differing extents.
    let glyph_side = match icon {
        Icon::Minimize => 38.0,
        Icon::Maximize => 24.0,
        Icon::Restore => 26.0,
        Icon::Close => 36.0,
        _ => 24.0,
    };
    paint_glyph(
        painter,
        rect.center_x(),
        rect.center_y(),
        glyph_side,
        icon,
        rgba_u32(TEXT_MUTED),
    );
    painter.register(
        HitRegion::new(rect)
            .click(action)
            .cursor(CursorKind::PointingHand),
    );
}

fn footer_bar(painter: &mut Painter, state: &AppState, footer: UiRect) {
    let workspaces = &state.tabs.workspaces;
    let controls = footer_controls(footer, workspaces.len());

    toolbar_button(
        painter,
        controls.gear,
        Icon::Gear,
        true,
        UiAction::TogglePanel(Panel::Settings),
        "Settings",
        GLYPH_FOOTER,
    );

    for (index, workspace) in workspaces.iter().enumerate() {
        let Some(button) = controls.workspaces.get(index).copied() else {
            break;
        };
        let active = workspace.id == state.tabs.active_workspace;
        if painter.hovered(button) {
            painter.rect(button, RADIUS_ROW, rgba_u32(HOVER_WASH));
        }
        let mut dot = space_dot_color(index);
        if !active {
            dot = scale_alpha(dot, INACTIVE_DOT_ALPHA);
        }
        painter.circle(button.center_x(), button.center_y(), 4.0, dot);
        painter.register(
            HitRegion::new(button)
                .click(UiAction::SwitchWorkspace(workspace.id))
                .right(UiAction::OpenWorkspaceMenu(workspace.id))
                .tooltip(workspace.name.clone())
                .cursor(CursorKind::PointingHand),
        );
    }

    toolbar_button(
        painter,
        controls.add,
        Icon::Plus,
        true,
        UiAction::AddWorkspace,
        "New workspace",
        GLYPH_TOOLBAR,
    );

    let downloads_tip = "Downloads are not part of this prototype";
    toolbar_button(
        painter,
        controls.downloads,
        Icon::FileDown,
        true,
        UiAction::LocalNotice(downloads_tip.to_owned()),
        downloads_tip,
        GLYPH_FOOTER,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::SIDEBAR_WIDTH;

    #[test]
    fn sidebar_width_matches_theme_constant() {
        assert_eq!(SIDEBAR_WIDTH, 271.0);
    }

    #[test]
    fn sidebar_layout_default_is_empty() {
        let layout = SidebarLayout::default();
        assert_eq!(layout.tab_list_max_scroll, 0.0);
        assert!(layout.action_rects.is_empty());
        assert!(layout.window_controls.minimize.is_none());
    }

    #[test]
    fn header_controls_match_tessera_metrics() {
        let rect = UiRect::new(0.0, 0.0, SIDEBAR_WIDTH, 820.0);
        let inner_x = rect.x + SIDEBAR_PAD_LEFT;
        let inner_right = rect.right() - SIDEBAR_PAD_RIGHT;
        assert_eq!(inner_right - inner_x, 260.0);

        let header = header_controls(inner_x, inner_right, rect.y);
        assert_eq!(header.menu, UiRect::new(7.0, 7.0, 28.0, 28.0));
        assert_eq!(header.sidebar_toggle, UiRect::new(43.0, 7.0, 28.0, 28.0));
        assert_eq!(header.back, UiRect::new(95.0, 7.0, 28.0, 28.0));
        assert_eq!(header.forward, UiRect::new(131.0, 7.0, 28.0, 28.0));
        assert_eq!(header.reload, UiRect::new(167.0, 7.0, 28.0, 28.0));
        assert_eq!(header.minimize, UiRect::new(195.0, 9.0, 24.0, 24.0));
        assert_eq!(header.maximize, UiRect::new(219.0, 9.0, 24.0, 24.0));
        assert_eq!(header.close, UiRect::new(243.0, 9.0, 24.0, 24.0));
        assert_eq!(
            header.drag_between,
            Some(UiRect::new(71.0, 0.0, 24.0, 42.0))
        );

        // Right cluster is flush: Reload touches Minimize, controls have no gaps.
        assert_eq!(header.reload.right(), header.minimize.x);
        assert_eq!(header.minimize.right(), header.maximize.x);
        assert_eq!(header.maximize.right(), header.close.x);
        assert_eq!(header.close.right(), inner_right);
    }

    #[test]
    fn footer_controls_center_dots_between_gear_and_downloads() {
        let footer = UiRect::new(7.0, 820.0 - FOOTER_HEIGHT, 260.0, FOOTER_HEIGHT);
        let controls = footer_controls(footer, 2);
        assert_eq!(controls.center_y, footer.y + 13.5);
        assert_eq!(controls.gear, UiRect::new(11.0, footer.y - 0.5, 28.0, 28.0));
        assert_eq!(
            controls.downloads,
            UiRect::new(233.0, footer.y - 0.5, 28.0, 28.0)
        );
        assert_eq!(controls.workspaces.len(), 2);
        assert_eq!(
            controls.workspaces[0],
            UiRect::new(94.0, footer.y + 1.5, 24.0, 24.0)
        );
        assert_eq!(
            controls.workspaces[1],
            UiRect::new(122.0, footer.y + 1.5, 24.0, 24.0)
        );
        assert_eq!(controls.add, UiRect::new(150.0, footer.y - 0.5, 28.0, 28.0));

        // Dots + add row is centred in the padded content box.
        let group_left = controls.workspaces[0].x;
        let group_right = controls.add.right();
        assert_eq!((group_left + group_right) / 2.0, 136.0);
    }

    #[test]
    fn space_dot_and_avatar_alphas_follow_design_rules() {
        let dot = space_dot_color(1);
        let inactive = scale_alpha(dot, INACTIVE_DOT_ALPHA);
        assert_eq!(inactive.a, 115);
        assert_eq!((inactive.r, inactive.g, inactive.b), (dot.r, dot.g, dot.b));

        let tile = avatar_tile_bg(dot);
        assert_eq!(tile.a, 64);
        assert_eq!((tile.r, tile.g, tile.b), (dot.r, dot.g, dot.b));
    }

    #[test]
    fn tab_list_plan_spaces_pinned_normal_and_separator() {
        let both = plan_tab_list(0.0, 1, 1);
        assert_eq!(both.pinned_tops, vec![4.0]);
        assert_eq!(both.separator_y, Some(53.0));
        assert_eq!(both.normal_tops, vec![71.0]);
        assert_eq!(both.content_height, 107.0);

        let normal_only = plan_tab_list(0.0, 0, 1);
        assert!(normal_only.pinned_tops.is_empty());
        assert_eq!(normal_only.separator_y, None);
        assert_eq!(normal_only.normal_tops, vec![4.0]);
        assert_eq!(normal_only.content_height, 40.0);

        let pinned_only = plan_tab_list(0.0, 2, 0);
        assert_eq!(pinned_only.pinned_tops, vec![4.0, 44.0]);
        assert_eq!(pinned_only.separator_y, None);
        assert!(pinned_only.normal_tops.is_empty());
        assert_eq!(pinned_only.content_height, 80.0);

        assert_eq!(plan_tab_list(0.0, 0, 0).content_height, 0.0);
    }

    #[test]
    fn essentials_tiles_share_one_equal_width_row() {
        let two = tile_rects(7.0, 260.0, 85.0, 2);
        assert_eq!(two.len(), 2);
        assert_eq!(two[0], UiRect::new(7.0, 85.0, 126.5, 37.0));
        assert_eq!(two[1], UiRect::new(140.5, 85.0, 126.5, 37.0));
        assert_eq!(two[1].right(), 267.0);

        let one = tile_rects(7.0, 260.0, 85.0, 1);
        assert_eq!(one, vec![UiRect::new(7.0, 85.0, 260.0, 37.0)]);
        assert!(tile_rects(7.0, 260.0, 85.0, 0).is_empty());
    }

    #[test]
    fn initial_letter_trims_and_uppercases_first_char() {
        assert_eq!(initial_letter("  example Domain"), "E");
        assert_eq!(initial_letter("github"), "G");
        assert_eq!(initial_letter("éclair"), "É");
        assert_eq!(initial_letter("   "), "");
    }
}
