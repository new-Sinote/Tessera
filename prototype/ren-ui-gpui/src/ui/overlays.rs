/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Everything that floats over the page: the command bar, panels, menus,
//! dialogs, the extension popup placeholder, toasts, and tooltips.
//!
//! Ported from Ren Browser's `src/ui/overlays.rs`. Servo's popups/dialogs and
//! the egui popup layers become local hit regions and plain quads; the
//! extension popup is an honestly-labelled local fixture because the
//! prototype has no extension runtime or web engine.

use crate::model::{Settings, TabKind, SEARCH_ENGINES};

use super::icons::Icon;
use super::paint::{toast_alpha, CursorKind, HitRegion, Layout, Painter, UiRect};
use super::state::{
    command_suggestions, AppState, DialogKind, EditField, ExtensionEntry, PageMenuItem, Panel,
    Suggestion, UiAction,
};
use super::theme::{lerp_color, Color32, CARD_RADIUS, MARGIN, SIDEBAR_WIDTH};
use super::TOAST_LIFETIME;

/// Draws every overlay in Ren's paint order and records layout rectangles in
/// `layout` plus blocking rects in `overlay_rects`.
pub fn draw(
    painter: &mut Painter,
    state: &AppState,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
    animating: &mut bool,
) {
    popup_placeholder(painter, state, layout, overlay_rects);
    page_menu(painter, state, layout, overlay_rects);
    tab_menu(painter, state, layout, overlay_rects);
    workspace_menu(painter, state, layout, overlay_rects);
    select_popup(painter, state, layout, overlay_rects);
    page_dialog(painter, state, layout, overlay_rects);
    auth_dialog(painter, state, layout, overlay_rects);
    match state.ui.panel {
        Some(Panel::Extensions) => {
            extensions_panel(painter, state, layout, overlay_rects);
        }
        Some(Panel::Settings) => {
            settings_panel(painter, state, layout, overlay_rects);
        }
        None => {}
    }
    command_bar(painter, state, layout, overlay_rects);
    toasts(painter, state, layout, animating);
}

fn pointer_in(painter: &Painter, rect: UiRect) -> bool {
    painter
        .hover_pointer
        .is_some_and(|(x, y)| rect.contains(x, y))
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn settings_changed(state: &AppState, change: impl FnOnce(&mut Settings)) -> UiAction {
    let mut settings = state.settings.clone();
    change(&mut settings);
    UiAction::SettingsChanged(settings)
}

fn panel_frame(painter: &mut Painter, rect: UiRect) {
    let palette = painter.palette;
    painter.shadow(rect, 12.0, 110);
    painter.rect(rect, 12.0, palette.panel);
    painter.stroke(rect, 12.0, 1.0, palette.panel_border);
}

fn wrapped_h(painter: &Painter, text: &str, size: f32, width: f32) -> f32 {
    if text.is_empty() || width <= 0.0 {
        return 0.0;
    }
    painter.measure_wrapped(text, size, false, width).1
}

fn text_button_w(painter: &Painter, label: &str, size: f32) -> f32 {
    painter.text_width(label, size, false) + 20.0
}

fn text_button(
    painter: &mut Painter,
    rect: UiRect,
    label: &str,
    danger: bool,
    action: Option<UiAction>,
) {
    let palette = painter.palette;
    let hovered = pointer_in(painter, rect);
    let fill = if hovered {
        palette.field.gamma_multiply(1.45)
    } else {
        palette.field
    };
    painter.rect(rect, 7.0, fill);
    let color = if danger { palette.danger } else { palette.text };
    painter.text_cc(rect.center_x(), rect.center_y(), label, 12.5, color, false);
    if let Some(action) = action {
        painter.register(
            HitRegion::new(rect)
                .click(action)
                .cursor(CursorKind::PointingHand),
        );
    }
}

fn toggle(painter: &mut Painter, rect: UiRect, on: bool, action: Option<UiAction>) {
    let palette = painter.palette;
    let t = if on { 1.0 } else { 0.0 };
    let fill = lerp_color(palette.field.gamma_multiply(1.8), palette.accent, t);
    painter.rect(rect, rect.h / 2.0, fill);
    let x = lerp(rect.x + 9.0, rect.right() - 9.0, t);
    painter.circle(x, rect.center_y(), 6.5, Color32::WHITE);
    if let Some(action) = action {
        painter.register(
            HitRegion::new(rect.expand(4.0))
                .click(action)
                .cursor(CursorKind::PointingHand),
        );
    }
}

/// A single-line text field with optional caret drawing.
#[allow(clippy::too_many_arguments)]
fn text_field(
    painter: &mut Painter,
    rect: UiRect,
    text: &str,
    placeholder: &str,
    active: bool,
    caret: Option<usize>,
    pad: f32,
    size: f32,
    action: Option<UiAction>,
) {
    let palette = painter.palette;
    painter.rect(rect, 8.0, palette.field);
    if active {
        painter.stroke(rect, 8.0, 1.0, palette.accent.gamma_multiply(0.8));
    }
    let cy = rect.center_y();
    let tx = rect.x + pad;
    let color = if text.is_empty() {
        palette.text_faint
    } else {
        palette.text
    };
    let shown = if text.is_empty() { placeholder } else { text };
    let clip = UiRect::from_min_max(tx, rect.y, rect.right() - 6.0, rect.bottom());
    painter.text_clipped(clip, tx, cy, shown, size, color, false);
    if active && !text.is_empty() {
        if let Some(caret) = caret {
            let prefix: String = text.chars().take(caret).collect();
            let caret_x = (tx + painter.text_width(&prefix, size, false))
                .min(clip.right() - 1.0)
                .max(tx);
            painter.line(caret_x, cy - 9.0, caret_x, cy + 9.0, 1.5, palette.accent);
        }
    } else if active {
        painter.line(tx, cy - 9.0, tx, cy + 9.0, 1.5, palette.accent);
    }
    if let Some(action) = action {
        painter.register(HitRegion::new(rect).click(action).cursor(CursorKind::Text));
    }
}

fn bullet_password(chars: usize) -> String {
    "•".repeat(chars)
}

fn slider_row(
    painter: &mut Painter,
    rect: UiRect,
    fraction: f32,
    label: &str,
    kind: super::state::SliderKind,
) {
    let palette = painter.palette;
    let cy = rect.center_y();
    let track = UiRect::new(rect.x + 7.0, cy - 2.0, (rect.w - 14.0).max(0.0), 4.0);
    painter.rect(track, 2.0, palette.field.gamma_multiply(1.8));
    let fraction = fraction.clamp(0.0, 1.0);
    let knob_x = track.x + track.w * fraction;
    if knob_x > track.x + 2.0 {
        let active_w = (knob_x - track.x).max(0.0);
        painter.rect(
            UiRect::new(track.x, track.y, active_w, track.h),
            2.0,
            palette.accent,
        );
    }
    painter.circle(knob_x, cy, 7.0, Color32::WHITE);
    painter.text_rc(rect.right(), cy, label, 11.5, palette.text_dim, false);
    painter.register(
        HitRegion::new(rect)
            .slider(kind)
            .cursor(CursorKind::PointingHand),
    );
}

// --- Extension popup placeholder -----------------------------------------------------------

fn popup_placeholder(
    painter: &mut Painter,
    state: &AppState,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
) {
    let Some(popup) = &state.popup else {
        return;
    };
    let screen = layout.screen;
    let size = popup.size;
    let mut x = popup.anchor.x;
    let mut y = popup.anchor.bottom() + 6.0;
    x = x.min(screen.right() - size.0 - 8.0).max(screen.x + 4.0);
    y = y.min(screen.bottom() - size.1 - 8.0).max(screen.y + 4.0);
    let rect = UiRect::new(x, y, size.0, size.1);
    let palette = painter.palette;
    painter.shadow(rect, 4.0, 110);
    painter.rect(rect, 4.0, Color32::WHITE);
    painter.stroke(rect, 4.0, 1.0, palette.panel_border);

    let dark = Color32::from_rgb(0x20, 0x20, 0x24);
    let dim = Color32::from_rgb(0x5E, 0x5E, 0x66);
    painter.text_clipped(
        rect.shrink2(36.0, 0.0),
        rect.x + 12.0,
        rect.y + 22.0,
        &popup.title,
        13.0,
        dark,
        true,
    );
    painter.wrapped(
        rect.x + 12.0,
        rect.y + 42.0,
        "Local extension popup fixture. The prototype has no extension runtime, no network, and no page content.",
        12.0,
        dim,
        false,
        rect.w - 24.0,
    );
    let close = UiRect::new(rect.right() - 28.0, rect.y + 6.0, 22.0, 22.0);
    let close_hover = pointer_in(painter, close);
    if close_hover {
        painter.rect(close, 6.0, Color32::from_gray(0xE1));
    }
    painter.paint_icon(close.shrink(3.0), Icon::Close, Color32::from_gray(0x50));
    painter.register(
        HitRegion::new(close)
            .click(UiAction::ClosePopup)
            .cursor(CursorKind::PointingHand),
    );

    layout.popup_rect = Some(rect);
    overlay_rects.push(rect);
    overlay_rects.push(popup.anchor);
}

// --- Command bar ---------------------------------------------------------------------------

fn command_bar(
    painter: &mut Painter,
    state: &AppState,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
) {
    let Some(bar) = &state.ui.command_bar else {
        return;
    };
    let palette = painter.palette;
    let screen = layout.screen;
    let content = layout.content_rect;
    let width = (content.w * 0.6).clamp(420.0, 680.0);
    let x = content.center_x() - width / 2.0;
    let y = content.y + content.h * 0.18;

    // Dim the page behind the bar, as Zen does.
    painter.rect(screen, 0.0, Color32::from_black_alpha(70));

    let suggestions = command_suggestions(&state.tabs, &bar.text);
    let inner_w = width - 16.0;
    let field_h = 32.0;
    let list_h = if suggestions.is_empty() {
        0.0
    } else {
        4.0 + 1.0 + 4.0 + suggestions.len() as f32 * 34.0
    };
    let height = 8.0 + field_h + list_h + 8.0;
    let rect = UiRect::new(x, y, width, height);
    panel_frame(painter, rect);

    let inner_x = x + 8.0;
    let inner_top = y + 8.0;
    let field_cy = inner_top + field_h / 2.0;
    painter.paint_icon(
        UiRect::from_center_size(inner_x + 12.0, field_cy, 20.0, 20.0),
        Icon::Search,
        palette.text_dim,
    );
    let text_x = inner_x + 24.0;
    let text_rect = UiRect::new(text_x, inner_top, inner_w - 24.0, field_h);
    let placeholder = if bar.new_tab {
        "Search or enter address — opens in a new tab"
    } else {
        "Search or enter address"
    };
    let active = state.ui.active_field == Some(EditField::CommandBar);
    text_field(
        painter,
        text_rect,
        &bar.text,
        placeholder,
        active,
        Some(state.ui.caret),
        0.0,
        17.0,
        Some(UiAction::FocusField(EditField::CommandBar)),
    );

    if !suggestions.is_empty() {
        let sep_y = inner_top + field_h + 4.5;
        painter.line(
            inner_x,
            sep_y,
            inner_x + inner_w,
            sep_y,
            1.0,
            palette.separator,
        );
        let mut row_y = inner_top + field_h + 9.0;
        for (i, suggestion) in suggestions.iter().enumerate() {
            let r = UiRect::new(inner_x, row_y, inner_w, 34.0);
            let hovered = pointer_in(painter, r);
            if i == bar.selected {
                painter.rect(r, 8.0, palette.active);
            } else if hovered {
                painter.rect(r, 8.0, palette.hover);
            }
            let (icon, title, detail) = match suggestion {
                Suggestion::Go(url) => (Icon::Globe, url.clone(), "Open"),
                Suggestion::Search(query) => (Icon::Search, query.clone(), "Search"),
                Suggestion::Tab(_, title) => (Icon::Sidebar, title.clone(), "Switch to tab"),
            };
            painter.paint_icon(
                UiRect::from_center_size(r.x + 18.0, r.center_y(), 20.0, 20.0),
                icon,
                palette.text_dim,
            );
            let detail_w = painter.text_width(detail, 12.0, false);
            painter.text_rc(
                r.right() - 10.0,
                r.center_y(),
                detail,
                12.0,
                palette.text_faint,
                false,
            );
            let title_rect =
                UiRect::from_min_max(r.x + 36.0, r.y, r.right() - detail_w - 20.0, r.bottom());
            painter.text_clipped(
                title_rect,
                title_rect.x,
                r.center_y(),
                &title,
                14.0,
                palette.text,
                false,
            );
            painter.register(
                HitRegion::new(r)
                    .click(UiAction::CommandBarChoose(i))
                    .cursor(CursorKind::PointingHand),
            );
            row_y += 34.0;
        }
    }

    layout.command_bar_rect = Some(rect);
    overlay_rects.push(rect);
}

// --- Page menu -----------------------------------------------------------------------------

struct MenuRow {
    label: String,
    action: Option<UiAction>,
    indent: f32,
    header: bool,
}

fn draw_menu(
    painter: &mut Painter,
    pos: (f32, f32),
    inner_w: f32,
    rows: &[Option<MenuRow>],
    screen: UiRect,
) -> UiRect {
    let palette = painter.palette;
    let margin = 5.0;
    let mut inner_h = 0.0f32;
    for row in rows {
        match row {
            Some(row) => {
                inner_h += if row.header { 22.0 } else { 28.0 };
            }
            None => inner_h += 9.0,
        }
    }
    let w = inner_w + margin * 2.0;
    let h = inner_h + margin * 2.0;
    let x = pos.0.min(screen.right() - w - 4.0).max(screen.x + 4.0);
    let y = pos.1.min(screen.bottom() - h - 4.0).max(screen.y + 4.0);
    let rect = UiRect::new(x, y, w, h);
    panel_frame(painter, rect);
    let ix = rect.x + margin;
    let mut cy = rect.y + margin;
    for row in rows {
        match row {
            Some(row) if row.header => {
                let r = UiRect::new(ix, cy, inner_w, 22.0);
                painter.text_lc(
                    r.x + 10.0 + row.indent,
                    r.center_y(),
                    &row.label,
                    11.5,
                    palette.text_faint,
                    false,
                );
                cy += 22.0;
            }
            Some(row) => {
                let r = UiRect::new(ix, cy, inner_w, 28.0);
                let hovered = row.action.is_some() && pointer_in(painter, r);
                if hovered {
                    painter.rect(r, 6.0, palette.hover);
                }
                let color = if row.action.is_some() {
                    palette.text
                } else {
                    palette.text_faint
                };
                painter.text_clipped(
                    r,
                    r.x + 10.0 + row.indent,
                    r.center_y(),
                    &row.label,
                    13.5,
                    color,
                    false,
                );
                if let Some(action) = &row.action {
                    painter.register(
                        HitRegion::new(r)
                            .click(action.clone())
                            .cursor(CursorKind::PointingHand),
                    );
                }
                cy += 28.0;
            }
            None => {
                let line_y = cy + 4.5;
                painter.line(ix, line_y, ix + inner_w, line_y, 1.0, palette.separator);
                cy += 9.0;
            }
        }
    }
    rect
}

fn page_menu(
    painter: &mut Painter,
    state: &AppState,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
) {
    let Some(menu) = &state.ui.page_menu else {
        return;
    };
    let mut rows: Vec<Option<MenuRow>> = Vec::new();
    for item in &menu.items {
        match item {
            PageMenuItem::Item {
                label,
                action,
                enabled,
            } => rows.push(Some(MenuRow {
                label: label.clone(),
                action: enabled.then(|| UiAction::PageCommand(*action)),
                indent: 0.0,
                header: false,
            })),
            PageMenuItem::Separator => rows.push(None),
        }
    }
    if !menu.extension_items.is_empty() {
        rows.push(None);
        for item in &menu.extension_items {
            rows.push(Some(MenuRow {
                label: item.title.clone(),
                action: Some(UiAction::ExtensionMenuItem(
                    item.ext_id.clone(),
                    item.item_id.clone(),
                )),
                indent: 0.0,
                header: false,
            }));
        }
    }
    let rect = draw_menu(painter, menu.pos, 230.0, &rows, layout.screen);
    layout.menu_rect = Some(rect);
    overlay_rects.push(rect);
}

fn tab_menu(
    painter: &mut Painter,
    state: &AppState,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
) {
    let Some(menu) = &state.ui.tab_menu else {
        return;
    };
    let Some(tab) = state.tabs.get(menu.tab_id) else {
        return;
    };
    let id = tab.id;
    let mut rows: Vec<Option<MenuRow>> = Vec::new();
    let item = |label: &str, action: UiAction, rows: &mut Vec<Option<MenuRow>>| {
        rows.push(Some(MenuRow {
            label: label.to_owned(),
            action: Some(action),
            indent: 0.0,
            header: false,
        }));
    };
    item("Reload", UiAction::ReloadTab(id), &mut rows);
    item("Duplicate", UiAction::DuplicateTab(id), &mut rows);
    rows.push(None);
    match tab.kind {
        TabKind::Essential => {
            item(
                "Remove from Essentials",
                UiAction::SetTabKind(id, TabKind::Normal),
                &mut rows,
            );
        }
        TabKind::Pinned => {
            item(
                "Unpin tab",
                UiAction::SetTabKind(id, TabKind::Normal),
                &mut rows,
            );
            item(
                "Add to Essentials",
                UiAction::SetTabKind(id, TabKind::Essential),
                &mut rows,
            );
        }
        TabKind::Normal => {
            item(
                "Pin tab",
                UiAction::SetTabKind(id, TabKind::Pinned),
                &mut rows,
            );
            item(
                "Add to Essentials",
                UiAction::SetTabKind(id, TabKind::Essential),
                &mut rows,
            );
        }
    }
    if tab.kind != TabKind::Essential && state.tabs.workspaces.len() > 1 {
        rows.push(Some(MenuRow {
            label: "Move to workspace".to_owned(),
            action: None,
            indent: 0.0,
            header: true,
        }));
        for workspace in &state.tabs.workspaces {
            if Some(workspace.id) == tab.workspace {
                continue;
            }
            rows.push(Some(MenuRow {
                label: format!("{}  {}", workspace.icon, workspace.name),
                action: Some(UiAction::MoveTabToWorkspace(id, workspace.id)),
                indent: 8.0,
                header: false,
            }));
        }
    }
    rows.push(None);
    if tab.is_loaded() {
        item(
            "Unload tab (free its memory)",
            UiAction::UnloadTab(id),
            &mut rows,
        );
    }
    item("Close other tabs", UiAction::CloseOtherTabs(id), &mut rows);
    item("Close tab", UiAction::Close(id), &mut rows);
    let rect = draw_menu(painter, menu.pos, 200.0, &rows, layout.screen);
    layout.menu_rect = Some(rect);
    overlay_rects.push(rect);
}

fn workspace_menu(
    painter: &mut Painter,
    state: &AppState,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
) {
    let Some(menu) = &state.ui.workspace_menu else {
        return;
    };
    let Some(workspace) = state.tabs.workspace(menu.workspace_id) else {
        return;
    };
    let palette = painter.palette;
    let id = workspace.id;
    let margin = 10.0;
    let inner_w = 230.0;
    let w = inner_w + margin * 2.0;
    let icons = crate::model::WORKSPACE_ICONS;
    let icon_cols = 6usize;
    let icon_gap = 4.0;
    let icon_cell_w = (inner_w - icon_gap * (icon_cols as f32 - 1.0)) / icon_cols as f32;
    let icon_cell_h = 26.0;

    let mut h = margin; // top
    h += 15.0; // "Name" label
    h += 28.0 + 6.0; // text field
    h += 15.0; // "Icon" label
    h += 2.0 * icon_cell_h + icon_gap + 6.0;
    h += 15.0; // "Colour"
    h += 26.0;
    let show_delete = state.tabs.workspaces.len() > 1;
    if show_delete {
        h += 9.0; // separator
        h += 26.0;
    }
    h += margin; // bottom
    let screen = layout.screen;
    let x = menu.pos.0.min(screen.right() - w - 4.0).max(screen.x + 4.0);
    let y = menu
        .pos
        .1
        .min(screen.bottom() - h - 4.0)
        .max(screen.y + 4.0);
    let rect = UiRect::new(x, y, w, h);
    panel_frame(painter, rect);

    let ix = rect.x + margin;
    let ix_right = ix + inner_w;
    let mut cy = rect.y + margin;

    painter.text_lc(ix, cy + 7.5, "Name", 11.5, palette.text_faint, false);
    cy += 15.0;
    let active = state.ui.active_field == Some(EditField::WorkspaceName(id));
    let buffer = state
        .ui
        .renaming_workspace
        .as_ref()
        .filter(|(wid, _)| *wid == id)
        .map_or(workspace.name.as_str(), |(_, buffer)| buffer.as_str());
    text_field(
        painter,
        UiRect::new(ix, cy, inner_w, 28.0),
        buffer,
        "",
        active,
        Some(state.ui.caret),
        8.0,
        13.5,
        Some(UiAction::FocusField(EditField::WorkspaceName(id))),
    );
    cy += 28.0 + 6.0;

    painter.text_lc(ix, cy + 7.5, "Icon", 11.5, palette.text_faint, false);
    cy += 15.0;
    for (i, icon) in icons.iter().enumerate() {
        let col = (i % icon_cols) as f32;
        let row = (i / icon_cols) as f32;
        let r = UiRect::new(
            ix + col * (icon_cell_w + icon_gap),
            cy + row * (icon_cell_h + icon_gap),
            icon_cell_w,
            icon_cell_h,
        );
        let selected = workspace.icon == *icon;
        let hovered = pointer_in(painter, r);
        let fill = if selected {
            palette.active
        } else if hovered {
            palette.hover
        } else {
            palette.field
        };
        painter.rect(r, 6.0, fill);
        if selected {
            painter.stroke(r, 6.0, 1.0, palette.accent.gamma_multiply(0.8));
        }
        let color = if selected {
            palette.text
        } else {
            palette.text_dim
        };
        painter.symbol_cc(r.center_x(), r.center_y(), icon, 14.0, color);
        painter.register(
            HitRegion::new(r)
                .click(UiAction::SetWorkspaceIcon(id, (*icon).to_owned()))
                .cursor(CursorKind::PointingHand),
        );
    }
    cy += 2.0 * icon_cell_h + icon_gap + 6.0;

    painter.text_lc(ix, cy + 7.5, "Colour", 11.5, palette.text_faint, false);
    cy += 15.0;
    let fraction = (workspace.hue / 360.0).clamp(0.0, 1.0);
    slider_row(
        painter,
        UiRect::new(ix, cy, inner_w, 26.0),
        fraction,
        "",
        super::state::SliderKind::WorkspaceHue(id),
    );
    cy += 26.0;

    if show_delete {
        let line_y = cy + 4.5;
        painter.line(ix, line_y, ix_right, line_y, 1.0, palette.separator);
        cy += 9.0;
        let label = "Delete workspace";
        let bw = text_button_w(painter, label, 12.5);
        text_button(
            painter,
            UiRect::new(ix, cy, bw, 26.0),
            label,
            true,
            Some(UiAction::DeleteWorkspace(id)),
        );
    }

    layout.menu_rect = Some(rect);
    overlay_rects.push(rect);
}

// --- Select popup --------------------------------------------------------------------------

fn select_popup(
    painter: &mut Painter,
    state: &AppState,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
) {
    let Some(select) = &state.ui.select else {
        return;
    };
    let palette = painter.palette;
    let screen = layout.screen;
    let pad = 4.0;
    let content_w = select.anchor.w.max(120.0);
    let outer_w = content_w + pad * 2.0;
    let mut inner_h = 0.0f32;
    for entry in &select.entries {
        inner_h += match entry {
            super::state::SelectEntry::Group(_) => 20.0,
            super::state::SelectEntry::Option(_) => 24.0,
        };
    }
    if select.multiple {
        inner_h += 4.0 + 24.0;
    }
    let outer_h = inner_h + pad * 2.0;
    let x = select
        .anchor
        .x
        .min(screen.right() - outer_w - 4.0)
        .max(screen.x + 4.0);
    let y = (select.anchor.bottom() + 2.0)
        .min(screen.bottom() - outer_h - 4.0)
        .max(screen.y + 4.0);
    let rect = UiRect::new(x, y, outer_w, outer_h);
    painter.shadow(rect, 8.0, 60);
    painter.rect(rect, 8.0, Color32::from_gray(250));
    painter.stroke(rect, 8.0, 1.0, Color32::from_gray(200));

    let ix = rect.x + pad;
    let inner_w = content_w;
    let mut cy = rect.y + pad;
    for entry in &select.entries {
        match entry {
            super::state::SelectEntry::Group(label) => {
                let r = UiRect::new(ix, cy, inner_w, 20.0);
                painter.text_lc(
                    r.x + 8.0,
                    r.center_y(),
                    label,
                    12.0,
                    Color32::from_gray(80),
                    true,
                );
                cy += 20.0;
            }
            super::state::SelectEntry::Option(option) => {
                let r = UiRect::new(ix, cy, inner_w, 24.0);
                let is_selected = select.selected.contains(&option.id);
                let hovered = !option.disabled && pointer_in(painter, r);
                if is_selected {
                    painter.rect(r, 4.0, palette.accent.gamma_multiply(0.35));
                } else if hovered {
                    painter.rect(r, 4.0, Color32::from_gray(225));
                }
                let color = if option.disabled {
                    Color32::from_gray(160)
                } else {
                    Color32::from_gray(25)
                };
                painter.text_clipped(
                    r,
                    r.x + 8.0 + option.indent,
                    r.center_y(),
                    &option.label,
                    13.0,
                    color,
                    false,
                );
                if !option.disabled {
                    painter.register(
                        HitRegion::new(r)
                            .click(UiAction::SelectToggle(option.id))
                            .cursor(CursorKind::PointingHand),
                    );
                }
                cy += 24.0;
            }
        }
    }
    if select.multiple {
        cy += 4.0;
        let done = UiRect::new(ix + 4.0, cy, 56.0, 24.0);
        let hovered = pointer_in(painter, done);
        let fill = if hovered {
            Color32::from_gray(225)
        } else {
            Color32::from_gray(238)
        };
        painter.rect(done, 5.0, fill);
        painter.text_cc(
            done.center_x(),
            done.center_y(),
            "Done",
            12.5,
            Color32::from_gray(25),
            false,
        );
        painter.register(
            HitRegion::new(done)
                .click(UiAction::SelectSubmitCurrent)
                .cursor(CursorKind::PointingHand),
        );
    }

    layout.select_rect = Some(rect);
    overlay_rects.push(rect);
}

// --- Page dialogs --------------------------------------------------------------------------

fn page_modal_dim(painter: &mut Painter, layout: &Layout, overlay_rects: &mut Vec<UiRect>) {
    let card = layout.content_rect;
    painter.rect(card, f32::from(CARD_RADIUS), Color32::from_black_alpha(90));
    overlay_rects.push(card);
}

fn page_dialog(
    painter: &mut Painter,
    state: &AppState,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
) {
    let Some(dialog) = &state.ui.dialog else {
        return;
    };
    let palette = painter.palette;
    let card = layout.content_rect;
    let inner_w = 380.0;
    let pad = 16.0;
    let outer_w = inner_w + pad * 2.0;
    let message_h = wrapped_h(painter, &dialog.message, 13.5, inner_w);
    let prompt = dialog.kind == DialogKind::Prompt;
    let mut h = pad;
    h += 15.0 + 6.0; // origin
    h += message_h;
    if prompt {
        h += 6.0 + 28.0;
    }
    h += 10.0 + 28.0 + pad; // buttons
    let x = card.center_x() - outer_w / 2.0;
    let y = card.y + 60.0;
    let rect = UiRect::new(x, y, outer_w, h);
    page_modal_dim(painter, layout, overlay_rects);
    panel_frame(painter, rect);

    let ix = rect.x + pad;
    let mut cy = rect.y + pad;
    let origin = format!("{} says", dialog.origin);
    painter.text_lc(ix, cy + 7.5, &origin, 12.0, palette.text_faint, false);
    cy += 15.0 + 6.0;
    let drawn_h = painter.wrapped(ix, cy, &dialog.message, 13.5, palette.text, false, inner_w);
    cy += drawn_h.max(message_h);
    if prompt {
        cy += 6.0;
        let active = state.ui.active_field == Some(EditField::DialogInput);
        text_field(
            painter,
            UiRect::new(ix, cy, inner_w, 28.0),
            &dialog.input,
            "",
            active,
            Some(state.ui.caret),
            8.0,
            13.5,
            Some(UiAction::FocusField(EditField::DialogInput)),
        );
        cy += 28.0;
    }
    cy += 10.0;
    let ok_label = "  OK  ";
    let ok_w = text_button_w(painter, ok_label.trim(), 12.5).max(64.0);
    let ok_rect = UiRect::new(ix + inner_w - ok_w, cy, ok_w, 28.0);
    text_button(
        painter,
        ok_rect,
        "OK",
        false,
        Some(UiAction::DialogRespond(true)),
    );
    if prompt {
        let cancel_w = text_button_w(painter, "Cancel", 12.5).max(64.0);
        let cancel_rect = UiRect::new(ok_rect.x - 8.0 - cancel_w, cy, cancel_w, 28.0);
        text_button(
            painter,
            cancel_rect,
            "Cancel",
            false,
            Some(UiAction::DialogRespond(false)),
        );
    }

    layout.modal_rect = Some(rect);
    overlay_rects.push(rect);
}

fn auth_dialog(
    painter: &mut Painter,
    state: &AppState,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
) {
    let Some(auth) = &state.ui.auth else {
        return;
    };
    let palette = painter.palette;
    let card = layout.content_rect;
    let inner_w = 380.0;
    let pad = 16.0;
    let outer_w = inner_w + pad * 2.0;
    let host_line = format!("{} is asking for a username and password.", auth.host);
    let host_h = wrapped_h(painter, &host_line, 13.5, inner_w);
    let mut h = pad;
    h += 19.5; // title
    h += host_h;
    h += 8.0 + 17.5 + 28.0; // username label + field
    h += 4.0 + 17.5 + 28.0; // password label + field
    h += 10.0 + 28.0 + pad;
    let x = card.center_x() - outer_w / 2.0;
    let y = card.y + 60.0;
    let rect = UiRect::new(x, y, outer_w, h);
    page_modal_dim(painter, layout, overlay_rects);
    panel_frame(painter, rect);

    let ix = rect.x + pad;
    let mut cy = rect.y + pad;
    painter.text_lc(ix, cy + 9.75, "Sign in", 15.0, palette.text, true);
    cy += 19.5;
    let drawn = painter.wrapped(ix, cy, &host_line, 13.5, palette.text_dim, false, inner_w);
    cy += drawn.max(host_h) + 8.0;

    painter.text_lc(ix, cy + 8.0, "Username", 13.0, palette.text, false);
    cy += 17.5;
    let active_user = state.ui.active_field == Some(EditField::AuthUsername);
    text_field(
        painter,
        UiRect::new(ix, cy, inner_w, 28.0),
        &auth.username,
        "",
        active_user,
        Some(state.ui.caret),
        8.0,
        13.5,
        Some(UiAction::FocusField(EditField::AuthUsername)),
    );
    cy += 28.0 + 4.0;

    painter.text_lc(ix, cy + 8.0, "Password", 13.0, palette.text, false);
    cy += 17.5;
    let active_pass = state.ui.active_field == Some(EditField::AuthPassword);
    let masked = bullet_password(auth.password.chars().count());
    text_field(
        painter,
        UiRect::new(ix, cy, inner_w, 28.0),
        &masked,
        "",
        active_pass,
        Some(state.ui.caret),
        8.0,
        13.5,
        Some(UiAction::FocusField(EditField::AuthPassword)),
    );
    cy += 28.0 + 10.0;

    let sign_in_w = text_button_w(painter, "Sign in", 12.5).max(72.0);
    let sign_in = UiRect::new(ix + inner_w - sign_in_w, cy, sign_in_w, 28.0);
    text_button(
        painter,
        sign_in,
        "Sign in",
        false,
        Some(UiAction::AuthRespond(Some((
            auth.username.clone(),
            auth.password.clone(),
        )))),
    );
    let cancel_w = text_button_w(painter, "Cancel", 12.5).max(72.0);
    let cancel = UiRect::new(sign_in.x - 8.0 - cancel_w, cy, cancel_w, 28.0);
    text_button(
        painter,
        cancel,
        "Cancel",
        false,
        Some(UiAction::AuthRespond(None)),
    );

    layout.modal_rect = Some(rect);
    overlay_rects.push(rect);
}

// --- Panels --------------------------------------------------------------------------------

fn panel_x(layout: &Layout) -> f32 {
    let screen = layout.screen;
    let x = if layout.content_rect.x > SIDEBAR_WIDTH * 0.5 {
        MARGIN
    } else {
        MARGIN * 2.0
    };
    screen.x + x
}

struct ExtCardMetrics {
    desc_h: f32,
    rule_h: f32,
    height: f32,
}

const EXT_CARD_ROW_H: f32 = 32.0;

fn ext_card_metrics(painter: &Painter, ext: &ExtensionEntry, content_w: f32) -> ExtCardMetrics {
    let mut h = 16.0 + EXT_CARD_ROW_H;
    let desc_h = if ext.description.is_empty() {
        0.0
    } else {
        wrapped_h(painter, &ext.description, 12.0, content_w) + 2.0
    };
    h += desc_h;
    let rule_h = if ext.rule_count > 0 { 14.3 + 2.0 } else { 0.0 };
    h += rule_h;
    let warning_h: f32 = ext
        .warnings
        .iter()
        .map(|warning| wrapped_h(painter, &format!("⚠ {warning}"), 11.0, content_w) + 2.0)
        .sum();
    h += warning_h;
    h += 4.0 + 24.0;
    ExtCardMetrics {
        desc_h,
        rule_h,
        height: h,
    }
}

struct ExtPanelPlan {
    panel: UiRect,
    inner_x: f32,
    inner_top: f32,
    scroll_rect: UiRect,
    scroll_max: f32,
    cards: Vec<ExtCardMetrics>,
    buttons_y: f32,
}

const EXT_INNER_W: f32 = 330.0;

fn ext_plan(painter: &Painter, state: &AppState, layout: &Layout) -> ExtPanelPlan {
    let screen = layout.screen;
    let pad = 10.0;
    let outer_w = EXT_INNER_W + pad * 2.0;
    let content_w = EXT_INNER_W - 16.0;
    let mut cards = Vec::new();
    let mut total = 0.0f32;
    for ext in &state.extensions {
        let m = ext_card_metrics(painter, ext, content_w);
        total += 4.0 + m.height;
        cards.push(m);
    }
    let empty_text =
        "No extensions yet. Install a .xpi, .crx or .zip file, or drop one onto the window.";
    let empty_h = if state.extensions.is_empty() {
        wrapped_h(painter, empty_text, 13.0, EXT_INNER_W)
    } else {
        0.0
    };
    let heading_h = 19.5 + 4.0;
    let buttons_h = 8.0 + 26.0;
    let fixed_non_scroll = pad * 2.0 + heading_h + buttons_h;
    let max_panel_h = (screen.h - 90.0).max(160.0);
    let max_scroll_h = (max_panel_h - fixed_non_scroll).max(40.0);
    let desired = if state.extensions.is_empty() {
        empty_h
    } else {
        total.min(420.0)
    };
    let viewport_h = desired.min(max_scroll_h);
    let scroll_max = if state.extensions.is_empty() {
        0.0
    } else {
        (total - viewport_h).max(0.0)
    };
    let outer_h = fixed_non_scroll
        + viewport_h
        + if state.extensions.is_empty() {
            8.0
        } else {
            0.0
        };
    let bottom = screen.bottom() - 48.0;
    let panel = UiRect::new(panel_x(layout), bottom - outer_h, outer_w, outer_h);
    let inner_x = panel.x + pad;
    let inner_top = panel.y + pad;
    let scroll_rect = UiRect::new(inner_x, inner_top + heading_h, EXT_INNER_W, viewport_h);
    ExtPanelPlan {
        panel,
        inner_x,
        inner_top,
        scroll_rect,
        scroll_max,
        cards,
        buttons_y: scroll_rect.bottom() + 8.0,
    }
}

fn extensions_panel(
    painter: &mut Painter,
    state: &AppState,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
) {
    let palette = painter.palette;
    let plan = ext_plan(painter, state, layout);
    panel_frame(painter, plan.panel);

    let heading_cy = plan.inner_top + 19.5 / 2.0;
    painter.text_lc(
        plan.inner_x,
        heading_cy,
        "Extensions",
        15.0,
        palette.text,
        true,
    );

    if state.extensions.is_empty() {
        let empty_text =
            "No extensions yet. Install a .xpi, .crx or .zip file, or drop one onto the window.";
        painter.wrapped(
            plan.inner_x,
            plan.scroll_rect.y,
            empty_text,
            13.0,
            palette.text_dim,
            false,
            EXT_INNER_W,
        );
    } else {
        let scroll = state.ui.panel_scroll.clamp(0.0, plan.scroll_max);
        let clip = plan.scroll_rect;
        painter.with_clip(clip, |p| {
            let mut cy = clip.y - scroll;
            for (ext, metrics) in state.extensions.iter().zip(plan.cards.iter()) {
                cy += 4.0;
                let card = UiRect::new(plan.inner_x, cy, EXT_INNER_W, metrics.height);
                p.rect(card, 10.0, palette.field);
                draw_ext_card(p, ext, metrics, card, clip);
                cy += metrics.height;
            }
        });
    }

    let install = "Install from file…";
    let install_w = text_button_w(painter, install, 12.5);
    text_button(
        painter,
        UiRect::new(plan.inner_x, plan.buttons_y, install_w, 26.0),
        install,
        false,
        Some(UiAction::ExtensionInstallFromFile),
    );
    let unpacked = "Load unpacked…";
    let unpacked_w = text_button_w(painter, unpacked, 12.5);
    text_button(
        painter,
        UiRect::new(
            plan.inner_x + install_w + 8.0,
            plan.buttons_y,
            unpacked_w,
            26.0,
        ),
        unpacked,
        false,
        Some(UiAction::ExtensionOpenFolder),
    );

    layout.panel_rect = Some(plan.panel);
    layout.panel_scroll_max = plan.scroll_max;
    overlay_rects.push(plan.panel);
}

fn draw_ext_card(
    painter: &mut Painter,
    ext: &ExtensionEntry,
    metrics: &ExtCardMetrics,
    card: UiRect,
    clip: UiRect,
) {
    let palette = painter.palette;
    let cx = card.x + 8.0;
    let cw = card.w - 16.0;
    let row_top = card.y + 8.0;

    painter.paint_icon(
        UiRect::new(cx, row_top + 2.0, 28.0, 28.0),
        Icon::Puzzle,
        if ext.enabled {
            palette.text_dim
        } else {
            palette.text_faint
        },
    );
    let text_x = cx + 36.0;
    let name_color = if ext.enabled {
        palette.text
    } else {
        palette.text_dim
    };
    painter.text_clipped(
        UiRect::new(text_x, row_top, cw - 36.0 - 40.0, 17.0),
        text_x,
        row_top + 8.5,
        &ext.name,
        13.0,
        name_color,
        true,
    );
    painter.text_lc(
        text_x,
        row_top + 24.0,
        &format!("Version {}", ext.version),
        11.0,
        palette.text_faint,
        false,
    );

    let toggle_rect = UiRect::new(
        cx + cw - 34.0,
        row_top + (EXT_CARD_ROW_H - 18.0) / 2.0,
        34.0,
        18.0,
    );
    toggle(
        painter,
        toggle_rect,
        ext.enabled,
        Some(UiAction::ExtensionSetEnabled(ext.id.clone(), !ext.enabled)),
    );
    // Toggles inside the scroll area must not be clickable outside it.
    if let Some(last) = painter.regions.last_mut() {
        if let Some(rect) = last.rect.intersect(clip) {
            last.rect = rect;
        }
    }

    let mut y = row_top + EXT_CARD_ROW_H;
    if !ext.description.is_empty() {
        let _ = painter.wrapped(cx, y, &ext.description, 12.0, palette.text_dim, false, cw);
        y += metrics.desc_h;
    }
    if ext.rule_count > 0 {
        painter.text_lc(
            cx,
            y + 7.15,
            &format!("{} fixture rules (not active)", ext.rule_count),
            11.0,
            palette.text_faint,
            false,
        );
        y += metrics.rule_h;
    }
    for warning in &ext.warnings {
        let h = wrapped_h(painter, &format!("⚠ {warning}"), 11.0, cw);
        let _ = painter.wrapped(
            cx,
            y,
            &format!("⚠ {warning}"),
            11.0,
            palette.danger,
            false,
            cw,
        );
        y += h + 2.0;
    }
    y += 4.0;

    let mut bx = cx;
    if ext.has_options && ext.enabled {
        let label = "Options";
        let w = text_button_w(painter, label, 12.0);
        let rect = UiRect::new(bx, y, w, 24.0);
        text_button(
            painter,
            rect,
            label,
            false,
            Some(UiAction::ExtensionOptions(ext.id.clone())),
        );
        clip_last_region(painter, clip);
        bx += w + 6.0;
    }
    let remove = "Remove";
    let rw = text_button_w(painter, remove, 12.0);
    text_button(
        painter,
        UiRect::new(bx, y, rw, 24.0),
        remove,
        true,
        Some(UiAction::ExtensionRemove(ext.id.clone())),
    );
    clip_last_region(painter, clip);
}

fn clip_last_region(painter: &mut Painter, clip: UiRect) {
    if let Some(last) = painter.regions.last_mut() {
        if let Some(rect) = last.rect.intersect(clip) {
            last.rect = rect;
        }
    }
}

const SETTINGS_INNER_W: f32 = 320.0;

fn version_label() -> String {
    format!(
        "Ren UI prototype {} · GPUI 0.3 · local demo only (no Servo/engine)",
        env!("CARGO_PKG_VERSION")
    )
}

fn settings_desc() -> &'static str {
    "Hides the sidebar until the pointer reaches the left edge. Ctrl+Alt+C"
}

fn unload_desc() -> &'static str {
    "Unload background tabs when system memory use is above"
}

fn settings_panel_height(painter: &Painter, _state: &AppState) -> f32 {
    let mut h = 0.0f32;
    h += 19.5 + 4.0; // heading
    h += 15.0; // Look
    h += 24.0; // compact row
    h += wrapped_h(painter, settings_desc(), 11.0, SETTINGS_INNER_W) + 4.0;
    h += 24.0; // show memory row
    h += 8.0;
    h += 15.0; // Memory
    h += 17.5; // unload label
    h += 26.0; // unload slider
    h += wrapped_h(painter, unload_desc(), 13.5, SETTINGS_INNER_W) + 2.0;
    h += 26.0; // memory slider
    h += 8.0;
    h += 15.0; // Search
    h += 2.0 * 24.0 + 4.0; // engine grid
    h += 17.5; // Home page label
    h += 28.0; // home field
    h += 8.0;
    h += 15.0; // Privacy
    h += 26.0; // cookie/cache buttons
    h += 6.0;
    h += wrapped_h(painter, &version_label(), 11.0, SETTINGS_INNER_W);
    h + 20.0 // outer padding
}

fn settings_panel(
    painter: &mut Painter,
    state: &AppState,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
) {
    let palette = painter.palette;
    let screen = layout.screen;
    let outer_w = SETTINGS_INNER_W + 20.0;
    let outer_h = settings_panel_height(painter, state);
    let panel = UiRect::new(
        panel_x(layout),
        screen.bottom() - 48.0 - outer_h,
        outer_w,
        outer_h,
    );
    panel_frame(painter, panel);

    let ix = panel.x + 10.0;
    let inner_w = SETTINGS_INNER_W;
    let mut cy = panel.y + 10.0;

    // Heading.
    painter.text_lc(ix, cy + 9.75, "Settings", 15.0, palette.text, true);
    cy += 19.5 + 4.0;

    // Look.
    painter.text_lc(ix, cy + 7.5, "Look", 11.5, palette.text_faint, false);
    cy += 15.0;
    painter.text_lc(ix, cy + 12.0, "Compact mode", 13.5, palette.text, false);
    toggle(
        painter,
        UiRect::new(ix + inner_w - 34.0, cy + 3.0, 34.0, 18.0),
        state.settings.compact_mode,
        Some(settings_changed(state, |s| {
            s.compact_mode = !s.compact_mode;
        })),
    );
    cy += 24.0;
    let desc_h = painter.wrapped(
        ix,
        cy,
        settings_desc(),
        11.0,
        palette.text_faint,
        false,
        inner_w,
    );
    cy += desc_h + 4.0;
    painter.text_lc(ix, cy + 12.0, "Show memory use", 13.5, palette.text, false);
    toggle(
        painter,
        UiRect::new(ix + inner_w - 34.0, cy + 3.0, 34.0, 18.0),
        state.settings.show_memory,
        Some(settings_changed(state, |s| {
            s.show_memory = !s.show_memory;
        })),
    );
    cy += 24.0;

    // Memory.
    cy += 8.0;
    painter.text_lc(ix, cy + 7.5, "Memory", 11.5, palette.text_faint, false);
    cy += 15.0;
    painter.text_lc(
        ix,
        cy + 8.75,
        "Unload tabs not used for",
        13.5,
        palette.text,
        false,
    );
    cy += 17.5;
    let minutes = state.settings.unload_after_minutes;
    let minutes_label = if minutes == 0 {
        "never".to_owned()
    } else {
        format!("{minutes} min")
    };
    slider_row(
        painter,
        UiRect::new(ix, cy, inner_w, 26.0),
        minutes as f32 / 120.0,
        &minutes_label,
        super::state::SliderKind::UnloadAfterMinutes,
    );
    cy += 26.0;
    let unload_h = painter.wrapped(
        ix,
        cy,
        unload_desc(),
        11.0,
        palette.text_dim,
        false,
        inner_w,
    );
    cy += unload_h + 2.0;
    let percent = state.settings.low_memory_percent;
    slider_row(
        painter,
        UiRect::new(ix, cy, inner_w, 26.0),
        (percent.saturating_sub(50)) as f32 / 49.0,
        &format!("{percent} %"),
        super::state::SliderKind::LowMemoryPercent,
    );
    cy += 26.0;

    // Search.
    cy += 8.0;
    painter.text_lc(ix, cy + 7.5, "Search", 11.5, palette.text_faint, false);
    cy += 15.0;
    let columns = 3usize;
    let gap = 4.0;
    let cell_w = (inner_w - gap * (columns as f32 - 1.0)) / columns as f32;
    let cell_h = 24.0;
    for (i, (name, url)) in SEARCH_ENGINES.iter().enumerate() {
        let col = (i % columns) as f32;
        let row = (i / columns) as f32;
        let r = UiRect::new(
            ix + col * (cell_w + gap),
            cy + row * (cell_h + gap),
            cell_w,
            cell_h,
        );
        let selected = state.settings.search_url == *url;
        let hovered = pointer_in(painter, r);
        let fill = if selected {
            palette.active
        } else if hovered {
            palette.field.gamma_multiply(1.4)
        } else {
            palette.field
        };
        painter.rect(r, 7.0, fill);
        if selected {
            painter.stroke(r, 7.0, 1.0, palette.accent.gamma_multiply(0.8));
        }
        painter.text_cc(
            r.center_x(),
            r.center_y(),
            name,
            11.5,
            if selected {
                palette.text
            } else {
                palette.text_dim
            },
            selected,
        );
        let owned = (*url).to_owned();
        painter.register(
            HitRegion::new(r)
                .click(settings_changed(state, |s| s.search_url = owned))
                .cursor(CursorKind::PointingHand),
        );
    }
    cy += 2.0 * 24.0 + 4.0;
    painter.text_lc(ix, cy + 8.75, "Home page", 13.5, palette.text, false);
    cy += 17.5;
    let home_active = state.ui.active_field == Some(EditField::HomeUrl);
    text_field(
        painter,
        UiRect::new(ix, cy, inner_w, 28.0),
        &state.settings.home_url,
        "",
        home_active,
        Some(state.ui.caret),
        8.0,
        13.0,
        Some(UiAction::FocusField(EditField::HomeUrl)),
    );
    cy += 28.0;

    // Privacy.
    cy += 8.0;
    painter.text_lc(ix, cy + 7.5, "Privacy", 11.5, palette.text_faint, false);
    cy += 15.0;
    let cookies = "Clear cookies";
    let cookies_w = text_button_w(painter, cookies, 12.5);
    text_button(
        painter,
        UiRect::new(ix, cy, cookies_w, 26.0),
        cookies,
        false,
        Some(UiAction::ClearCookies),
    );
    let cache = "Clear cache";
    let cache_w = text_button_w(painter, cache, 12.5);
    text_button(
        painter,
        UiRect::new(ix + cookies_w + 8.0, cy, cache_w, 26.0),
        cache,
        false,
        Some(UiAction::ClearCache),
    );
    cy += 26.0 + 6.0;
    let version = version_label();
    let _ = painter.wrapped(ix, cy, &version, 11.0, palette.text_faint, false, inner_w);

    layout.panel_rect = Some(panel);
    layout.panel_scroll_max = 0.0;
    overlay_rects.push(panel);
}

// --- Toasts --------------------------------------------------------------------------------

fn toasts(painter: &mut Painter, state: &AppState, layout: &Layout, animating: &mut bool) {
    let card = layout.content_rect;
    if state.ui.toasts.is_empty() {
        return;
    }
    let palette = painter.palette;
    let now = state.time;
    let mut y = card.bottom() - 14.0;
    let mut any = false;
    for toast in state.ui.toasts.iter().rev() {
        let age = now - toast.shown_at;
        if !age.is_finite() || age < 0.0 || age >= TOAST_LIFETIME {
            continue;
        }
        any = true;
        let alpha = toast_alpha(age);
        if alpha <= 0.0 {
            *animating = true;
            continue;
        }
        let color = if toast.error {
            palette.danger
        } else {
            palette.text
        };
        let max_text_w = 360.0;
        let (text_w, text_h) = painter.measure_wrapped(&toast.text, 13.0, false, max_text_w);
        let size_w = text_w.max(1.0) + 24.0;
        let size_h = text_h.max(13.0 * 1.3) + 16.0;
        let rect = UiRect::new(card.right() - size_w - 14.0, y - size_h, size_w, size_h);
        painter.rect(rect, 10.0, palette.panel.gamma_multiply(alpha));
        painter.stroke(rect, 10.0, 1.0, palette.panel_border.gamma_multiply(alpha));
        let _ = painter.wrapped(
            rect.x + 12.0,
            rect.y + 8.0,
            &toast.text,
            13.0,
            color.gamma_multiply(alpha),
            false,
            max_text_w,
        );
        y = rect.y - 8.0;
        *animating = true;
    }
    let _ = any;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_label_is_honest_about_no_engine() {
        let label = version_label();
        assert!(label.contains("local demo only"));
        assert!(label.contains("no Servo/engine"));
        assert!(!label.contains("Servo 0.9"));
    }

    #[test]
    fn password_bullets_match_character_count() {
        assert_eq!(bullet_password(0), "");
        assert_eq!(bullet_password(3).chars().count(), 3);
    }

    #[test]
    fn lerp_endpoints_and_midpoint() {
        assert_eq!(lerp(0.0, 10.0, 0.0), 0.0);
        assert_eq!(lerp(0.0, 10.0, 1.0), 10.0);
        assert_eq!(lerp(0.0, 10.0, 0.5), 5.0);
    }
}
