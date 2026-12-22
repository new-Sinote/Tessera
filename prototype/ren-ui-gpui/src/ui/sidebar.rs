/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! The sidebar: window controls, navigation, the address bar, extension
//! buttons, Essentials, pinned tabs, tabs, and the workspace switcher.
//!
//! Ported from Ren Browser's `src/ui/sidebar.rs` to GPUI's immediate-mode
//! canvas painter. Every control registers a [`HitRegion`] instead of an egui
//! response; the root view dispatches clicks from those regions.

use crate::model::{display_url, format_bytes, Tab, TabKind};

use super::icons::Icon;
use super::paint::{CursorKind, HitRegion, Painter, UiRect, WindowControlRects};
use super::state::{AppState, EditField, UiAction};
use super::theme::{ICON_BUTTON, MARGIN, ROW_HEIGHT};

/// Geometry recorded by the sidebar paint pass.
#[derive(Clone, Debug, Default)]
pub struct SidebarLayout {
    pub tab_list_rect: UiRect,
    pub tab_list_max_scroll: f32,
    pub footer_rect: UiRect,
    pub window_controls: WindowControlRects,
    pub drag_strips: Vec<UiRect>,
    pub action_rects: Vec<(String, UiRect)>,
    pub animating: bool,
}

/// Paints the sidebar into `rect`. `compact` draws it as a floating panel
/// sliding in over the page (Ren's compact mode).
pub fn draw(painter: &mut Painter, state: &AppState, rect: UiRect, compact: bool) -> SidebarLayout {
    let palette = painter.palette;
    let mut out = SidebarLayout::default();

    if compact {
        painter.shadow(rect, 12.0, 90);
        painter.rect(rect, 12.0, palette.panel);
        painter.stroke(rect, 12.0, 1.0, palette.panel_border);
    }

    // The empty parts of the sidebar move the window, like a title bar.
    let mut background = HitRegion::new(rect);
    background.drag_window = true;
    painter.register(background);

    let inner = rect.shrink2(MARGIN, MARGIN);
    let mut y = inner.y;

    // Header: navigation on the left, window controls on the right.
    let header = UiRect::new(inner.x, y, inner.w, ICON_BUTTON);
    let active = state.tabs.active();
    let can_back = active.is_some_and(|tab| tab.can_go_back);
    let can_forward = active.is_some_and(|tab| tab.can_go_forward);
    let mut x = header.x;
    if icon_button(
        painter,
        UiRect::new(x, header.y, ICON_BUTTON, ICON_BUTTON),
        Icon::Back,
        can_back,
        Some(UiAction::Back),
    ) {
        // Click is registered inside `icon_button`; nothing to collect here.
    }
    x += ICON_BUTTON + 2.0;
    let _ = icon_button(
        painter,
        UiRect::new(x, header.y, ICON_BUTTON, ICON_BUTTON),
        Icon::Forward,
        can_forward,
        Some(UiAction::Forward),
    );
    x += ICON_BUTTON + 2.0;
    let _ = icon_button(
        painter,
        UiRect::new(x, header.y, ICON_BUTTON, ICON_BUTTON),
        Icon::Reload,
        active.is_some(),
        Some(UiAction::Reload),
    );

    let mut wx = header.right() - ICON_BUTTON;
    let close = UiRect::new(wx, header.y, ICON_BUTTON, ICON_BUTTON);
    window_button(painter, close, Icon::Close, true, UiAction::WindowClose);
    wx -= ICON_BUTTON + 2.0;
    let max_icon = if state.maximized {
        Icon::Restore
    } else {
        Icon::Maximize
    };
    let max = UiRect::new(wx, header.y, ICON_BUTTON, ICON_BUTTON);
    window_button(
        painter,
        max,
        max_icon,
        false,
        UiAction::WindowToggleMaximize,
    );
    wx -= ICON_BUTTON + 2.0;
    let min = UiRect::new(wx, header.y, ICON_BUTTON, ICON_BUTTON);
    window_button(
        painter,
        min,
        Icon::Minimize,
        false,
        UiAction::WindowMinimize,
    );
    out.window_controls = WindowControlRects {
        minimize: Some(min),
        maximize: Some(max),
        close: Some(close),
    };
    // Native drag regions for the empty parts of the sidebar header and the
    // top margin (same `WindowControlArea::Drag` approach as `tessera-gpui`).
    // The manual `start_window_move` fallback is a no-op on Windows, so the
    // window would otherwise only move from the native control hitboxes.
    let drag_left = x + ICON_BUTTON + 2.0;
    let drag_right = min.x - 2.0;
    if drag_right > drag_left + 8.0 {
        out.drag_strips.push(UiRect::new(
            drag_left,
            header.y,
            drag_right - drag_left,
            ICON_BUTTON,
        ));
    }
    if MARGIN > 0.0 && inner.w > 0.0 {
        out.drag_strips.push(UiRect::new(
            inner.x,
            rect.y,
            inner.w,
            (inner.y - rect.y).max(MARGIN),
        ));
    }
    y += ICON_BUTTON + 8.0;

    // Address bar.
    let url_rect = UiRect::new(inner.x, y, inner.w, 36.0);
    address_bar(painter, state, url_rect);
    y += 36.0 + 8.0;

    // Extension buttons.
    if !state.action_buttons.is_empty() {
        let mut x = inner.x;
        for button in &state.action_buttons {
            if x + ICON_BUTTON > inner.right() {
                break;
            }
            let r = UiRect::new(x, y, ICON_BUTTON, ICON_BUTTON);
            let hovered = painter.hovered(r);
            if hovered {
                painter.rect(r, 8.0, palette.hover);
            }
            let icon_rect = UiRect::from_center_size(r.center_x(), r.center_y(), 18.0, 18.0);
            let color = if button.enabled {
                palette.text_dim
            } else {
                palette.text_faint.gamma_multiply(0.6)
            };
            painter.paint_icon(icon_rect, Icon::Puzzle, color);
            if !button.badge.is_empty() {
                let text_w = painter.text_width(&button.badge, 9.0, false);
                let size_w = text_w.max(8.0) + 6.0;
                let badge = UiRect::new(r.right() - size_w, r.bottom() - 12.0, size_w, 12.0);
                painter.rect(badge, 6.0, button.badge_color);
                painter.text_cc(
                    badge.center_x(),
                    badge.center_y(),
                    &button.badge,
                    9.0,
                    super::theme::Color32::WHITE,
                    false,
                );
            }
            painter.register(
                HitRegion::new(r)
                    .click(UiAction::ExtensionAction(button.ext_id.clone()))
                    .tooltip(button.title.clone())
                    .cursor(CursorKind::PointingHand),
            );
            out.action_rects.push((button.ext_id.clone(), r));
            x += ICON_BUTTON + 4.0;
        }
        y += ICON_BUTTON + 8.0;
    }

    // Footer with the workspace switcher.
    let footer_height = 34.0;
    let footer = UiRect::from_min_max(
        inner.x,
        inner.bottom() - footer_height,
        inner.right(),
        inner.bottom(),
    );
    out.footer_rect = footer;

    // Essentials grid.
    let essentials: Vec<&Tab> = state.tabs.essentials().collect();
    let active_id = state.tabs.active_id();
    if !essentials.is_empty() {
        let columns = 3usize;
        let gap = 6.0;
        let tile_w = (inner.w - gap * (columns as f32 - 1.0)) / columns as f32;
        let tile_h = 44.0;
        for (i, tab) in essentials.iter().enumerate() {
            let col = (i % columns) as f32;
            let row = (i / columns) as f32;
            let r = UiRect::new(
                inner.x + col * (tile_w + gap),
                y + row * (tile_h + gap),
                tile_w,
                tile_h,
            );
            let is_active = active_id == Some(tab.id);
            let hovered = painter.hovered(r);
            let fill = if is_active {
                palette.active
            } else if hovered {
                palette.field.gamma_multiply(1.4)
            } else {
                palette.field
            };
            painter.rect(r, 10.0, fill);
            if is_active {
                painter.stroke(r, 10.0, 1.0, palette.accent.gamma_multiply(0.7));
            }
            let icon = UiRect::from_center_size(r.center_x(), r.center_y(), 18.0, 18.0);
            let tint = if tab.is_loaded() {
                palette.text
            } else {
                palette.text_faint
            };
            paint_favicon(painter, icon, tint);
            painter.register(
                HitRegion::new(r)
                    .click(UiAction::Activate(tab.id))
                    .middle(UiAction::Close(tab.id))
                    .right(UiAction::OpenTabMenu(tab.id))
                    .tooltip(tab.title.clone())
                    .cursor(CursorKind::PointingHand),
            );
        }
        let rows = essentials.len().div_ceil(columns) as f32;
        y += rows * (tile_h + gap) + 6.0;
    }

    // Workspace name.
    if let Some(workspace) = state.tabs.current_workspace() {
        let label = format!("{}  {}", workspace.icon, workspace.name);
        painter.text_lc(
            inner.x + 6.0,
            y + 10.0,
            &label,
            12.5,
            palette.text_dim,
            false,
        );
    }
    y += 24.0;

    // Pinned and normal tabs, scrollable.
    let list_rect = UiRect::from_min_max(inner.x, y, inner.right(), footer.y - 6.0);
    let tab_list_height = list_rect.h.max(1.0);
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

    // Same spacing rhythm as Ren's egui vertical layout (2 px item spacing).
    let mut content_h = 0.0f32;
    for _ in &pinned {
        content_h += ROW_HEIGHT + 2.0;
    }
    if !pinned.is_empty() {
        content_h += 9.0 + 2.0;
    }
    content_h += ROW_HEIGHT + 2.0;
    for _ in &normals {
        content_h += ROW_HEIGHT + 2.0;
    }
    let max_scroll = (content_h - tab_list_height).max(0.0);
    let scroll = state.ui.tab_scroll.clamp(0.0, max_scroll);
    out.tab_list_rect = list_rect;
    out.tab_list_max_scroll = max_scroll;

    let list_rect_clip = list_rect;
    painter.with_clip(list_rect, |p| {
        let mut row_y = list_rect.y - scroll;
        for tab in &pinned {
            tab_row(
                p,
                state,
                tab,
                active_id == Some(tab.id),
                row_y,
                inner.w,
                list_rect_clip,
                &mut out.animating,
            );
            row_y += ROW_HEIGHT + 2.0;
        }
        if !pinned.is_empty() {
            let sep_y = row_y + 4.5;
            p.line(
                inner.x + 6.0,
                sep_y,
                inner.right() - 6.0,
                sep_y,
                1.0,
                palette.separator,
            );
            row_y += 9.0 + 2.0;
        }
        // "New tab" row, like Zen's.
        let new_tab = UiRect::new(inner.x, row_y, inner.w, ROW_HEIGHT);
        if p.hovered(new_tab) {
            p.rect(new_tab, 8.0, palette.hover);
        }
        p.paint_icon(
            UiRect::from_center_size(new_tab.x + 18.0, new_tab.center_y(), 20.0, 20.0),
            Icon::Plus,
            palette.text_dim,
        );
        p.text_lc(
            new_tab.x + 36.0,
            new_tab.center_y(),
            "New Tab",
            13.5,
            palette.text_dim,
            false,
        );
        p.register_clipped(
            HitRegion::new(new_tab)
                .click(UiAction::OpenCommandBar)
                .cursor(CursorKind::PointingHand),
            list_rect_clip,
        );
        row_y += ROW_HEIGHT + 2.0;
        for tab in &normals {
            tab_row(
                p,
                state,
                tab,
                active_id == Some(tab.id),
                row_y,
                inner.w,
                list_rect_clip,
                &mut out.animating,
            );
            row_y += ROW_HEIGHT + 2.0;
        }
    });

    footer_bar(painter, state, footer);
    out
}

fn address_bar(painter: &mut Painter, state: &AppState, rect: UiRect) {
    let palette = painter.palette;
    let active = state.tabs.active();
    let editing = state.ui.url_editing;
    let fill = if editing {
        palette.active
    } else {
        palette.field
    };
    painter.rect(rect, 10.0, fill);
    if editing {
        painter.stroke(rect, 10.0, 1.0, palette.accent.gamma_multiply(0.8));
    }

    let secure = active.is_some_and(|tab| tab.url.scheme() == "https");
    let icon_rect = UiRect::from_center_size(rect.x + 16.0, rect.center_y(), 16.0, 16.0);
    if !editing {
        let icon = if secure { Icon::Lock } else { Icon::Search };
        painter.paint_icon(icon_rect.expand(2.0), icon, palette.text_faint);
    }

    // Requests blocked by extensions on this page.
    let mut text_right = rect.right() - 8.0;
    if let Some(tab) = active.filter(|tab| tab.blocked_requests > 0 && !editing) {
        let label = tab.blocked_requests.to_string();
        let text_w = painter.text_width(&label, 11.0, false);
        let badge = UiRect::new(
            text_right - text_w - 24.0,
            rect.center_y() - 9.0,
            text_w + 22.0,
            18.0,
        );
        painter.paint_icon(
            UiRect::from_center_size(badge.x + 8.0, badge.center_y(), 14.0, 14.0),
            Icon::Shield,
            palette.accent,
        );
        painter.text_lc(
            badge.x + 18.0,
            badge.center_y(),
            &label,
            11.0,
            palette.text_dim,
            false,
        );
        text_right = badge.x - 4.0;
    }

    let text_x = rect.x + if editing { 10.0 } else { 30.0 };
    let text_rect = UiRect::from_min_max(text_x, rect.y, text_right, rect.bottom());
    let cy = rect.center_y();
    if editing {
        let text = if state.ui.url_text.is_empty() {
            "Search or enter address"
        } else {
            state.ui.url_text.as_str()
        };
        let color = if state.ui.url_text.is_empty() {
            palette.text_faint
        } else {
            palette.text
        };
        if state.ui.url_text.is_empty() {
            painter.text_clipped(text_rect, text_x, cy, text, 13.5, color, false);
        } else {
            painter.text_clipped(text_rect, text_x, cy, text, 13.5, color, false);
            if state.ui.active_field == Some(EditField::Address) {
                let prefix: String = state.ui.url_text.chars().take(state.ui.caret).collect();
                let caret_x = text_x + painter.text_width(&prefix, 13.5, false);
                let max_x = text_rect.right() - 1.0;
                let caret_x = caret_x.min(max_x).max(text_x);
                painter.line(caret_x, cy - 9.0, caret_x, cy + 9.0, 1.5, palette.accent);
            }
        }
        painter.register(
            HitRegion::new(rect)
                .click(UiAction::FocusField(EditField::Address))
                .cursor(CursorKind::Text),
        );
    } else {
        let shown = active
            .map(|tab| display_url(&tab.url))
            .unwrap_or_else(|| "Search or enter address".to_owned());
        let color = if active.is_some() {
            palette.text
        } else {
            palette.text_faint
        };
        painter.text_clipped(text_rect, text_x, cy, &shown, 13.5, color, false);
        painter.register(
            HitRegion::new(rect)
                .click(UiAction::EditUrl)
                .cursor(CursorKind::Text),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn tab_row(
    painter: &mut Painter,
    state: &AppState,
    tab: &Tab,
    is_active: bool,
    top: f32,
    width: f32,
    clip: UiRect,
    animating: &mut bool,
) {
    let palette = painter.palette;
    let r = UiRect::new(clip.x, top, width, ROW_HEIGHT);
    if r.bottom() <= clip.y || r.y >= clip.bottom() {
        return;
    }
    let hovered = painter.hovered(r) && clip.contains(r.center_x(), r.center_y());
    if is_active {
        painter.rect(r, 8.0, palette.active);
    } else if hovered {
        painter.rect(r, 8.0, palette.hover);
    }

    let icon = UiRect::from_center_size(r.x + 18.0, r.center_y(), 16.0, 16.0);
    if tab.is_loading() {
        painter.paint_spinner(icon.expand(2.0), palette.accent, state.time);
        *animating = true;
    } else {
        let tint = if tab.is_loaded() {
            palette.text
        } else {
            palette.text_faint
        };
        paint_favicon(painter, icon, tint);
    }

    let show_close = is_active || hovered;
    let close = UiRect::from_center_size(r.right() - 16.0, r.center_y(), 22.0, 22.0);
    let title_right = if show_close {
        close.x - 4.0
    } else {
        r.right() - 8.0
    };
    let color = if tab.is_loaded() {
        palette.text
    } else {
        palette.text_dim
    };
    let text_rect = UiRect::from_min_max(r.x + 34.0, r.y, title_right, r.bottom());
    painter.text_clipped(
        text_rect,
        text_rect.x,
        r.center_y(),
        &tab.title,
        13.5,
        color,
        false,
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

    if show_close {
        if painter.hovered(close) && clip.contains(close.center_x(), close.center_y()) {
            painter.rect(close, 6.0, palette.active);
        }
        painter.paint_icon(close.shrink(3.0), Icon::Close, palette.text_dim);
        painter.register_clipped(
            HitRegion::new(close)
                .click(UiAction::Close(tab.id))
                .cursor(CursorKind::PointingHand),
            clip,
        );
    }
}

fn footer_bar(painter: &mut Painter, state: &AppState, footer: UiRect) {
    let palette = painter.palette;
    let y = footer.center_y() - ICON_BUTTON / 2.0;

    let ext = UiRect::new(footer.x, y, ICON_BUTTON, ICON_BUTTON);
    let _ = icon_button_tip(
        painter,
        ext,
        Icon::Puzzle,
        true,
        Some(UiAction::TogglePanel(super::state::Panel::Extensions)),
        "Extensions",
    );
    let gear = UiRect::new(footer.x + ICON_BUTTON + 2.0, y, ICON_BUTTON, ICON_BUTTON);
    let _ = icon_button_tip(
        painter,
        gear,
        Icon::Gear,
        true,
        Some(UiAction::TogglePanel(super::state::Panel::Settings)),
        "Settings",
    );

    // Memory readout on the right.
    let mut right = footer.right();
    if state.settings.show_memory {
        if let Some(bytes) = state.memory {
            let label = format_bytes(bytes);
            let text_w = painter.text_width(&label, 11.0, false);
            let r = UiRect::new(right - text_w - 4.0, footer.center_y() - 7.0, text_w, 14.0);
            painter.text_lc(
                r.x,
                footer.center_y(),
                &label,
                11.0,
                palette.text_faint,
                false,
            );
            let unloaded = state
                .tabs
                .tabs
                .len()
                .saturating_sub(state.tabs.loaded_count());
            painter.register(HitRegion::new(r.expand(4.0)).tooltip(format!(
                "Memory Ren is using right now.\n{} tab(s) loaded, {} unloaded.",
                state.tabs.loaded_count(),
                unloaded
            )));
            right = r.x - 6.0;
        }
    }

    // Workspace switcher, centred between the buttons and the memory readout.
    let workspaces = &state.tabs.workspaces;
    let count = workspaces.len() as f32 + 1.0;
    let size = 24.0;
    let left = gear.right() + 6.0;
    let total = count * (size + 2.0);
    let mut x = left + ((right - left - total) / 2.0).max(0.0);
    for workspace in workspaces {
        let r = UiRect::new(x, footer.center_y() - size / 2.0, size, size);
        let active = workspace.id == state.tabs.active_workspace;
        let hovered = painter.hovered(r);
        if active {
            painter.rect(r, 7.0, palette.active);
        } else if hovered {
            painter.rect(r, 7.0, palette.hover);
        }
        let color = if active {
            palette.text
        } else {
            palette.text_dim
        };
        if workspace.icon.chars().count() <= 2 {
            painter.symbol_cc(r.center_x(), r.center_y(), &workspace.icon, 13.0, color);
        } else {
            painter.text_cc(
                r.center_x(),
                r.center_y(),
                &workspace.icon,
                13.0,
                color,
                false,
            );
        }
        painter.register(
            HitRegion::new(r)
                .click(UiAction::SwitchWorkspace(workspace.id))
                .right(UiAction::OpenWorkspaceMenu(workspace.id))
                .tooltip(workspace.name.clone())
                .cursor(CursorKind::PointingHand),
        );
        x += size + 2.0;
    }
    let add = UiRect::new(x, footer.center_y() - size / 2.0, size, size);
    let _ = icon_button_tip(
        painter,
        add,
        Icon::Plus,
        true,
        Some(UiAction::AddWorkspace),
        "New workspace",
    );
}

/// A 28-point icon button. Returns whether the pointer is hovering it.
pub fn icon_button(
    painter: &mut Painter,
    rect: UiRect,
    icon: Icon,
    enabled: bool,
    action: Option<UiAction>,
) -> bool {
    icon_button_tip(painter, rect, icon, enabled, action, "")
}

fn icon_button_tip(
    painter: &mut Painter,
    rect: UiRect,
    icon: Icon,
    enabled: bool,
    action: Option<UiAction>,
    tooltip: &str,
) -> bool {
    let palette = painter.palette;
    let hovered = painter.hovered(rect);
    if enabled && hovered {
        painter.rect(rect, 8.0, palette.hover);
    }
    let color = if enabled {
        palette.text_dim
    } else {
        palette.text_faint.gamma_multiply(0.6)
    };
    painter.paint_icon(rect, icon, color);
    if enabled {
        if let Some(action) = action {
            let mut region = HitRegion::new(rect)
                .click(action)
                .cursor(CursorKind::PointingHand);
            if !tooltip.is_empty() {
                region = region.tooltip(tooltip);
            }
            painter.register(region);
        }
    }
    hovered
}

fn window_button(painter: &mut Painter, rect: UiRect, icon: Icon, danger: bool, action: UiAction) {
    let palette = painter.palette;
    let hovered = painter.hovered(rect);
    if hovered {
        let fill = if danger {
            super::theme::Color32::from_rgb(0xC4, 0x2B, 0x1C)
        } else {
            palette.hover
        };
        painter.rect(rect, 8.0, fill);
    }
    let color = if hovered && danger {
        super::theme::Color32::WHITE
    } else {
        palette.text_dim
    };
    painter.paint_icon(rect, icon, color);
    painter.register(
        HitRegion::new(rect)
            .click(action)
            .cursor(CursorKind::PointingHand),
    );
}

/// Paint a favicon placeholder (the prototype has no real favicons): a globe.
pub fn paint_favicon(painter: &mut Painter, rect: UiRect, color: super::theme::Color32) {
    painter.paint_icon(rect.expand(3.0), Icon::Globe, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_width_matches_theme_constant() {
        assert_eq!(super::super::theme::SIDEBAR_WIDTH, 248.0);
    }

    #[test]
    fn sidebar_layout_default_is_empty() {
        let layout = SidebarLayout::default();
        assert_eq!(layout.tab_list_max_scroll, 0.0);
        assert!(layout.action_rects.is_empty());
        assert!(layout.window_controls.minimize.is_none());
    }
}
