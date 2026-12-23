/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Ren's interface, translated from egui to GPUI's immediate-mode canvas.
//!
//! The layout follows Zen Browser's single-toolbar design: a sidebar on the
//! left with navigation, the address bar, Essentials, pinned tabs and tabs,
//! and the page shown as a rounded "card" floating on the workspace's
//! gradient. This crate is a local UI prototype: the page card and extension
//! surfaces are fixtures, and no web engine or network is attached.

mod actions;
pub mod icons;
mod overlays;
pub mod paint;
mod sidebar;
mod state;
pub mod theme;

pub use paint::*;
pub use state::*;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    canvas, div, px, App, Context, CursorStyle, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Render,
    ScrollEvent, Styled, Window, WindowControlArea,
};

use theme::{Color32, CARD_RADIUS, MARGIN, SIDEBAR_WIDTH};

/// How long a toast stays on screen, in seconds.
pub const TOAST_LIFETIME: f64 = 4.5;

/// Geometry of the page card for a window of `screen` size.
pub fn card_rect(screen: UiRect, compact: bool) -> UiRect {
    if compact {
        UiRect::new(
            screen.x + MARGIN,
            screen.y + MARGIN,
            (screen.w - 2.0 * MARGIN).max(0.0),
            (screen.h - 2.0 * MARGIN).max(0.0),
        )
    } else {
        UiRect::new(
            screen.x + SIDEBAR_WIDTH,
            screen.y + MARGIN,
            (screen.w - SIDEBAR_WIDTH - MARGIN).max(0.0),
            (screen.h - 2.0 * MARGIN).max(0.0),
        )
    }
}

/// Geometry of the sidebar for a window of `screen` size. In compact mode it
/// slides in from the left edge with `reveal` in `0..=1`.
pub fn sidebar_rect_for(screen: UiRect, compact: bool, reveal: f32) -> UiRect {
    if compact {
        let x = screen.x - SIDEBAR_WIDTH + (SIDEBAR_WIDTH + MARGIN) * reveal;
        UiRect::new(
            x,
            screen.y + MARGIN,
            SIDEBAR_WIDTH - MARGIN,
            (screen.h - 2.0 * MARGIN).max(0.0),
        )
    } else {
        UiRect::new(screen.x, screen.y, SIDEBAR_WIDTH, screen.h)
    }
}

/// Output of one frame's paint pass.
struct FrameResult {
    tooltip: Option<String>,
    status_text: Option<String>,
    action_rects: Vec<(String, UiRect)>,
}

/// True when hover feedback at `(x, y)` should reach the UI beneath the
/// active modal-like overlay.
fn pointer_allowed(state: &AppState, layout: &Layout, x: f32, y: f32) -> bool {
    if state.ui.command_bar.is_some() {
        return layout
            .command_bar_rect
            .is_some_and(|rect| rect.contains(x, y));
    }
    if state.ui.dialog.is_some() || state.ui.auth.is_some() {
        return layout.modal_rect.is_some_and(|rect| rect.contains(x, y));
    }
    if state.ui.select.is_some() {
        return layout.select_rect.is_some_and(|rect| rect.contains(x, y));
    }
    if state.ui.page_menu.is_some()
        || state.ui.tab_menu.is_some()
        || state.ui.workspace_menu.is_some()
    {
        return layout.menu_rect.is_some_and(|rect| rect.contains(x, y));
    }
    true
}

/// Rects that suppress hover styling underneath open overlays next frame.
fn blocking_rects(state: &AppState, layout: &Layout, overlay_rects: &[UiRect]) -> Vec<UiRect> {
    let modal_open = state.ui.command_bar.is_some()
        || state.ui.dialog.is_some()
        || state.ui.auth.is_some()
        || state.ui.select.is_some()
        || state.ui.page_menu.is_some()
        || state.ui.tab_menu.is_some()
        || state.ui.workspace_menu.is_some();
    if modal_open {
        return vec![layout.screen];
    }
    overlay_rects
        .iter()
        .copied()
        .filter(|rect| state.ui.panel.is_none() || Some(*rect) != layout.panel_rect)
        .filter(|rect| !(state.settings.compact_mode && *rect == layout.sidebar_rect))
        .collect()
}

/// Paints one full frame into `painter`.
fn draw_frame(
    painter: &mut Painter,
    state: &AppState,
    screen: UiRect,
    layout: &mut Layout,
    overlay_rects: &mut Vec<UiRect>,
    animating: &mut bool,
) -> FrameResult {
    let palette = painter.palette;
    layout.screen = screen;
    layout.screen = screen;
    // Opaque mode keeps Ren's painted gradient ground. In glass mode nothing
    // is painted here: the OS Acrylic backdrop shows through, exactly like
    // shipping Tessera's clear root.
    if !theme::is_glass_active() {
        theme::paint_background(painter.window, screen.to_bounds(), &palette);
    }

    let compact = state.settings.compact_mode;
    let card = card_rect(screen, compact);
    layout.content_rect = card;
    draw_card(painter, state, card, animating);

    let sidebar_rect = sidebar_rect_for(screen, compact, state.ui.sidebar_reveal);
    layout.sidebar_rect = sidebar_rect;
    let mut action_rects = Vec::new();
    if !compact || state.ui.sidebar_reveal > 0.01 {
        let sl = sidebar::draw(painter, state, sidebar_rect, compact);
        layout.tab_list_rect = sl.tab_list_rect;
        layout.tab_list_max_scroll = sl.tab_list_max_scroll;
        layout.footer_rect = sl.footer_rect;
        layout.header_menu_rect = sl.header_menu_rect;
        layout.window_controls = sl.window_controls;
        layout.drag_strips = sl.drag_strips;
        action_rects = sl.action_rects;
        if sl.animating {
            *animating = true;
        }
        if compact {
            overlay_rects.push(sidebar_rect);
        }
    }

    overlays::draw(painter, state, layout, overlay_rects, animating);

    // Hover-dependent outputs: cursor, tooltip, and the status badge.
    let pointer = painter.pointer;
    let hovered = pointer.and_then(|(x, y)| {
        if !pointer_allowed(state, layout, x, y) {
            return None;
        }
        painter
            .regions
            .iter()
            .rev()
            .find(|region| region.rect.contains(x, y))
    });
    let cursor = hovered.map_or(CursorKind::Default, |region| region.cursor);
    painter.window.set_window_cursor_style(match cursor {
        CursorKind::PointingHand => CursorStyle::PointingHand,
        CursorKind::Text => CursorStyle::IBeam,
        CursorKind::Default => CursorStyle::Arrow,
    });
    let tooltip = hovered.and_then(|region| region.tooltip.clone());
    let status_text = hovered.and_then(|region| region.hover_status.clone());

    if let Some(status) = &status_text {
        if !status.is_empty() {
            let max_w = (layout.content_rect.w * 0.6).max(60.0);
            let full_w = painter.text_width(status, 12.0, false);
            let w = full_w.min(max_w) + 16.0;
            let h = 12.0 * 1.3 + 8.0;
            let rect = UiRect::new(
                layout.content_rect.x + 6.0,
                layout.content_rect.bottom() - h - 6.0,
                w,
                h,
            );
            painter.rect(rect, 6.0, palette.panel);
            painter.stroke(rect, 6.0, 1.0, palette.panel_border);
            painter.text_clipped(
                rect,
                rect.x + 8.0,
                rect.center_y(),
                status,
                12.0,
                palette.text,
                false,
            );
        }
    }

    if let Some(tip) = &tooltip {
        if !tip.is_empty() {
            if let Some((px_, py_)) = pointer {
                let (tw, th) = painter.measure_wrapped(tip, 12.5, false, 380.0);
                let w = tw + 14.0;
                let h = th + 10.0;
                let x = (px_ + 12.0)
                    .min(screen.right() - w - 4.0)
                    .max(screen.x + 4.0);
                let y = (py_ + 18.0)
                    .min(screen.bottom() - h - 4.0)
                    .max(screen.y + 4.0);
                let rect = UiRect::new(x, y, w, h);
                painter.rect(rect, 6.0, palette.panel);
                painter.stroke(rect, 6.0, 1.0, palette.panel_border);
                let _ = painter.wrapped(
                    rect.x + 7.0,
                    rect.y + 5.0,
                    tip,
                    12.5,
                    palette.text,
                    false,
                    380.0,
                );
            }
        }
    }

    FrameResult {
        tooltip,
        status_text,
        action_rects,
    }
}

// --- Mock page card ------------------------------------------------------------------------

const PAGE_BG: Color32 = Color32::from_rgb(0xF6, 0xF6, 0xF8);
const PAGE_TEXT: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x24);
const PAGE_DIM: Color32 = Color32::from_rgb(0x5E, 0x5E, 0x66);
const PAGE_FAINT: Color32 = Color32::from_rgb(0x8A, 0x8A, 0x94);
const PAGE_BTN: Color32 = Color32::from_rgb(0xE4, 0xE4, 0xEA);
const PAGE_BTN_HOVER: Color32 = Color32::from_rgb(0xD7, 0xD7, 0xDF);
const PAGE_RULE: Color32 = Color32::from_rgb(0xDD, 0xDD, 0xE3);

fn draw_card(painter: &mut Painter, state: &AppState, card: UiRect, animating: &mut bool) {
    let palette = painter.palette;
    // Card glass over the OS backdrop (page paints over it below).
    if theme::is_glass_active() {
        painter.rect(
            card,
            f32::from(CARD_RADIUS),
            theme::rgba_u32(theme::BG_CARD_GLASS),
        );
    }
    painter.shadow(card, f32::from(CARD_RADIUS), 70);
    painter.register(
        HitRegion::new(card)
            .click(UiAction::FocusContent)
            .right(UiAction::OpenPageMenu)
            .cursor(CursorKind::Default),
    );

    let active = state.tabs.active();
    let Some(tab) = active else {
        painter.rect(card, f32::from(CARD_RADIUS), Color32::from_black_alpha(40));
        painter.text_cc(
            card.center_x(),
            card.center_y() - 12.0,
            "No tabs in this workspace",
            17.0,
            palette.text_dim,
            false,
        );
        painter.text_cc(
            card.center_x(),
            card.center_y() + 14.0,
            "Press Ctrl+T to open one",
            13.0,
            palette.text_faint,
            false,
        );
        painter.stroke(card, f32::from(CARD_RADIUS), 1.0, palette.card_border);
        return;
    };

    painter.rect(card, f32::from(CARD_RADIUS), PAGE_BG);
    if let Some(reason) = &tab.crashed {
        painter.text_cc(
            card.center_x(),
            card.center_y() - 10.0,
            &format!("This page crashed: {reason}"),
            15.0,
            Color32::from_gray(90),
            false,
        );
        painter.text_cc(
            card.center_x(),
            card.center_y() + 14.0,
            "Reload to try again.",
            13.0,
            Color32::from_gray(110),
            false,
        );
    } else if tab.is_loading() {
        painter.text_cc(
            card.center_x(),
            card.center_y() - 8.0,
            "Loading local demo page…",
            15.0,
            Color32::from_gray(90),
            false,
        );
        painter.text_cc(
            card.center_x(),
            card.center_y() + 14.0,
            &format!(
                "No network or engine is attached to this prototype ({})",
                tab.url.as_str()
            ),
            12.5,
            Color32::from_gray(120),
            false,
        );
    } else if !tab.is_loaded() {
        painter.text_cc(
            card.center_x(),
            card.center_y() - 10.0,
            "Tab is unloaded",
            15.0,
            Color32::from_gray(90),
            false,
        );
        painter.text_cc(
            card.center_x(),
            card.center_y() + 14.0,
            "Press Ctrl+R to reload the local demo card.",
            13.0,
            Color32::from_gray(110),
            false,
        );
    } else {
        draw_demo_document(painter, state, card);
    }
    painter.stroke(card, f32::from(CARD_RADIUS), 1.0, palette.card_border);

    // A thin progress line along the top of the card while the page loads.
    if tab.is_loading() {
        let t = (state.time * 0.9).fract() as f32;
        let width = card.w * 0.3;
        let x = card.x - width + (card.w + width) * t;
        let x0 = x.max(card.x + 4.0);
        let x1 = (x + width).min(card.right() - 4.0);
        if x1 > x0 {
            let bar = UiRect::from_min_max(x0, card.y + 1.0, x1, card.y + 3.0);
            painter.rect(bar, 1.0, palette.accent);
        }
        *animating = true;
    }
}

fn draw_demo_button(painter: &mut Painter, rect: UiRect, label: &str, action: UiAction) {
    let hovered = painter
        .hover_pointer
        .is_some_and(|(x, y)| rect.contains(x, y));
    painter.rect(rect, 8.0, if hovered { PAGE_BTN_HOVER } else { PAGE_BTN });
    painter.text_cc(
        rect.center_x(),
        rect.center_y(),
        label,
        12.5,
        PAGE_TEXT,
        false,
    );
    painter.register(
        HitRegion::new(rect)
            .click(action)
            .cursor(CursorKind::PointingHand),
    );
}

fn draw_demo_document(painter: &mut Painter, state: &AppState, card: UiRect) {
    let Some(tab) = state.tabs.active() else {
        return;
    };
    let left = card.x + 44.0;
    let inner_w = (card.w - 88.0).max(40.0);
    let right = left + inner_w;

    painter.text_lc(
        left,
        card.y + 24.0,
        "LOCAL UI PROTOTYPE · MOCK PAGE CARD",
        11.0,
        PAGE_FAINT,
        true,
    );
    painter.text_clipped(
        UiRect::new(left, card.y + 36.0, inner_w, 28.0),
        left,
        card.y + 50.0,
        &tab.title,
        19.0,
        PAGE_TEXT,
        true,
    );
    painter.text_clipped(
        UiRect::new(left, card.y + 64.0, inner_w, 20.0),
        left,
        card.y + 74.0,
        tab.url.as_str(),
        12.0,
        PAGE_DIM,
        false,
    );
    let rule_y = card.y + 94.0;
    painter.line(left, rule_y, right, rule_y, 1.0, PAGE_RULE);

    let body = "This is a local demo card standing in for a rendered web page. Nothing was fetched, no cookies or storage exist, and no CEF or Servo engine is attached to this prototype. The controls below open local overlay fixtures.";
    let body_h = painter.wrapped(left, card.y + 110.0, body, 14.0, PAGE_DIM, false, inner_w);
    let mut y = card.y + 110.0 + body_h + 12.0;
    painter.text_clipped(
        UiRect::new(left, y, inner_w, 18.0),
        left,
        y + 9.0,
        &format!(
            "Scheme {} · blocked requests (fixture counter): {} · history entry {}/{}",
            tab.url.scheme(),
            tab.blocked_requests,
            state.active_history_index() + 1,
            state.active_history_len().max(1)
        ),
        12.0,
        PAGE_DIM,
        false,
    );
    y += 26.0;

    let buttons: [(&str, UiAction); 7] = [
        ("Alert dialog", UiAction::DemoAlert),
        ("Prompt dialog", UiAction::DemoPrompt),
        ("Sign-in dialog", UiAction::DemoAuth),
        ("Select popup", UiAction::DemoSelect),
        ("Toast", UiAction::DemoToast),
        ("Extension popup", UiAction::DemoPopup),
        ("Simulate page load", UiAction::DemoLoad),
    ];
    let mut x = left;
    for (label, action) in buttons {
        let w = painter.text_width(label, 12.5, false) + 22.0;
        if x + w > right && x > left {
            x = left;
            y += 36.0;
        }
        if y + 30.0 < card.bottom() - 12.0 {
            draw_demo_button(painter, UiRect::new(x, y, w, 30.0), label, action);
            x += w + 8.0;
        }
    }
    y += 36.0;
    if y + 16.0 < card.bottom() - 10.0 {
        painter.text_lc(
            left,
            y + 8.0,
            "Right-click the card for the page menu. Ctrl+T opens the command bar.",
            11.5,
            PAGE_FAINT,
            false,
        );
    }
}

// --- GPUI root view ------------------------------------------------------------------------

/// Root GPUI view: one full-window canvas plus hidden native control overlays.
pub struct RenApp {
    state: Rc<RefCell<AppState>>,
    focus: FocusHandle,
}

impl RenApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            state: Rc::new(RefCell::new(AppState::new())),
            focus,
        }
    }
}

fn pointer_position(position: &gpui::Point<gpui::Pixels>) -> (f32, f32) {
    (position.x.as_f32(), position.y.as_f32())
}

fn key_press_from_gpui(event: &KeyDownEvent) -> KeyPress {
    let keystroke = &event.keystroke;
    KeyPress {
        key: keystroke.key.clone(),
        key_char: keystroke.key_char.clone(),
        ctrl: keystroke.modifiers.control,
        shift: keystroke.modifiers.shift,
        alt: keystroke.modifiers.alt,
        platform: keystroke.modifiers.platform,
    }
}

fn dispatch_pointer_down(
    state: &mut AppState,
    window: &mut Window,
    button: MouseButtonKind,
    x: f32,
    y: f32,
    click_count: u32,
    now: f64,
) {
    if button == MouseButtonKind::Left {
        if let Some(hit) = state.hits.hit_at((x, y)).cloned() {
            if hit.drag_window && hit.slider.is_none() {
                state.blur_non_modal_field();
                if click_count >= 2 {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
                return;
            }
            let action = if click_count >= 2 {
                hit.double_click.clone().or_else(|| hit.click.clone())
            } else {
                hit.click.clone()
            };
            if let Some(action) = action {
                match action {
                    UiAction::WindowMinimize => {
                        state.blur_non_modal_field();
                        window.minimize_window();
                        return;
                    }
                    UiAction::WindowClose => {
                        window.remove_window();
                        return;
                    }
                    UiAction::WindowToggleMaximize => {
                        state.blur_non_modal_field();
                        window.zoom_window();
                        return;
                    }
                    _ => {}
                }
            }
        }
    }
    state.mouse_down(button, x, y, click_count, now);
}

fn mouse_down_handler(
    state: Rc<RefCell<AppState>>,
    focus: FocusHandle,
    button: MouseButtonKind,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
        focus.focus(window, cx);
        let (x, y) = pointer_position(&event.position);
        let click_count = event.click_count as u32;
        let mut state = state.borrow_mut();
        state.advance_clock();
        let now = state.time;
        dispatch_pointer_down(&mut state, window, button, x, y, click_count, now);
        window.refresh();
    }
}

fn mouse_up_handler(
    state: Rc<RefCell<AppState>>,
    button: MouseButtonKind,
) -> impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static {
    move |event: &MouseUpEvent, window: &mut Window, _cx: &mut App| {
        let (x, y) = pointer_position(&event.position);
        state.borrow_mut().mouse_up(button, x, y);
        window.refresh();
    }
}

fn paint_into(state: &mut AppState, window: &mut Window, cx: &mut App, screen: UiRect) {
    state.advance_clock();
    state.maximized = window.is_maximized();
    let hue = state.tabs.current_workspace().map_or(258.0, |ws| ws.hue);
    let mut animating = state.ui.update_palette(hue, state.time);
    let compact = state.settings.compact_mode;
    if compact {
        let want = state.pointer.is_some_and(|(x, _)| {
            x <= screen.x + 6.0
                || (state.ui.sidebar_reveal > 0.5 && x <= screen.x + SIDEBAR_WIDTH + 12.0)
        }) || state.ui.url_editing
            || state.ui.panel.is_some()
            || state.ui.active_field == Some(EditField::CommandBar);
        let target = if want { 1.0 } else { 0.0 };
        let diff = target - state.ui.sidebar_reveal;
        if diff.abs() > 0.005 {
            state.ui.sidebar_reveal += diff * 0.25;
            animating = true;
        } else {
            state.ui.sidebar_reveal = target;
        }
    }

    let palette = state.ui.palette;
    let pointer = state.pointer;
    let blockers = state.overlay_snapshot.clone();
    let mut painter = Painter::new(window, cx, palette, pointer);
    painter.blockers = blockers;
    let mut layout = Layout {
        screen,
        ..Layout::default()
    };
    let mut overlay_rects = Vec::new();
    let result = draw_frame(
        &mut painter,
        state,
        screen,
        &mut layout,
        &mut overlay_rects,
        &mut animating,
    );
    let regions = std::mem::take(&mut painter.regions);
    drop(painter);

    let native_overlays_changed = state.hits.layout.window_controls != layout.window_controls
        || state.hits.layout.drag_strips != layout.drag_strips;
    let next_blockers = blocking_rects(state, &layout, &overlay_rects);
    state.hits = HitState {
        regions,
        layout: layout.clone(),
    };
    state.ui.overlay_rects = overlay_rects;
    state.ui.action_rects = result.action_rects;
    state.ui.tooltip = result.tooltip;
    state.ui.status_text = result.status_text;
    state.overlay_snapshot = next_blockers;
    if native_overlays_changed {
        // The native window-control/drag divs are laid out from the previous
        // frame's paint; request one more frame so they appear immediately.
        window.request_animation_frame();
    }
    if animating {
        window.request_animation_frame();
    }
}

impl Render for RenApp {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let state = Rc::clone(&self.state);
        let focus = self.focus.clone();
        let state_paint = Rc::clone(&self.state);

        let layout = self.state.borrow().hits.layout.clone();
        let window_controls: Vec<(UiRect, WindowControlArea, &'static str)> = layout
            .window_controls
            .all()
            .map(|(rect, kind)| {
                let area = match kind {
                    WindowControlAreaKind::Min => WindowControlArea::Min,
                    WindowControlAreaKind::Max => WindowControlArea::Max,
                    WindowControlAreaKind::Close => WindowControlArea::Close,
                };
                (
                    rect,
                    area,
                    match kind {
                        WindowControlAreaKind::Min => "ren-win-min",
                        WindowControlAreaKind::Max => "ren-win-max",
                        WindowControlAreaKind::Close => "ren-win-close",
                    },
                )
            })
            .collect();
        let drag_strips = layout.drag_strips.clone();

        let mut root = div()
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .on_key_down({
                let state = Rc::clone(&state);
                let focus = focus.clone();
                move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                    focus.focus(window, cx);
                    let mut state = state.borrow_mut();
                    state.advance_clock();
                    let now = state.time;
                    let press = key_press_from_gpui(event);
                    state.key(&press, now);
                    window.refresh();
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                mouse_down_handler(Rc::clone(&state), focus.clone(), MouseButtonKind::Left),
            )
            .on_mouse_down(
                MouseButton::Right,
                mouse_down_handler(Rc::clone(&state), focus.clone(), MouseButtonKind::Right),
            )
            .on_mouse_down(
                MouseButton::Middle,
                mouse_down_handler(Rc::clone(&state), focus.clone(), MouseButtonKind::Middle),
            )
            .on_mouse_up(
                MouseButton::Left,
                mouse_up_handler(Rc::clone(&state), MouseButtonKind::Left),
            )
            .on_mouse_up(
                MouseButton::Right,
                mouse_up_handler(Rc::clone(&state), MouseButtonKind::Right),
            )
            .on_mouse_up(
                MouseButton::Middle,
                mouse_up_handler(Rc::clone(&state), MouseButtonKind::Middle),
            )
            .on_mouse_move({
                let state = Rc::clone(&state);
                move |event: &MouseMoveEvent, window: &mut Window, _cx: &mut App| {
                    let (x, y) = pointer_position(&event.position);
                    let left_down = event.dragging();
                    state.borrow_mut().mouse_move(x, y, left_down);
                    window.refresh();
                }
            })
            .on_scroll({
                let state = Rc::clone(&state);
                move |event: &ScrollEvent, window: &mut Window, _cx: &mut App| {
                    let (x, y) = pointer_position(&event.position);
                    let delta = event.delta.pixel_delta(px(24.0));
                    let dy = delta.y.as_f32();
                    if dy != 0.0 {
                        state.borrow_mut().scroll(x, y, dy);
                        window.refresh();
                    }
                }
            });

        root = root.child(
            canvas(
                move |bounds, _window, _cx| {
                    (
                        bounds.origin.x.as_f32(),
                        bounds.origin.y.as_f32(),
                        bounds.size.width.as_f32(),
                        bounds.size.height.as_f32(),
                    )
                },
                move |_bounds, (x, y, w, h), window, cx| {
                    let mut state = state_paint.borrow_mut();
                    paint_into(&mut state, window, cx, UiRect::new(x, y, w, h));
                },
            )
            .size_full(),
        );

        for (rect, area, id) in window_controls {
            root = root.child(
                div()
                    .id(id)
                    .absolute()
                    .left(px(rect.x))
                    .top(px(rect.y))
                    .w(px(rect.w))
                    .h(px(rect.h))
                    .occlude()
                    .window_control_area(area),
            );
        }
        for (i, rect) in drag_strips.into_iter().enumerate() {
            root = root.child(
                div()
                    .id(("ren-drag", i))
                    .absolute()
                    .left(px(rect.x))
                    .top(px(rect.y))
                    .w(px(rect.w))
                    .h(px(rect.h))
                    .occlude()
                    .window_control_area(WindowControlArea::Drag),
            );
        }
        root
    }
}

/// Formats the memory readout (sample data; kept for parity/tests, not shown
/// in the Tessera-style footer).
pub fn memory_readout(bytes: u64) -> String {
    crate::model::format_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Settings, TabKind};
    use std::time::Duration;

    fn screen() -> UiRect {
        UiRect::new(0.0, 0.0, 1280.0, 820.0)
    }

    #[test]
    fn card_geometry_matches_ren() {
        let compact = card_rect(screen(), true);
        assert_eq!(compact, UiRect::new(8.0, 8.0, 1264.0, 804.0));
        let normal = card_rect(screen(), false);
        assert_eq!(normal.x, 271.0);
        assert_eq!(normal.y, 8.0);
        assert_eq!(normal.right(), 1272.0);
        assert_eq!(normal.bottom(), 812.0);
    }

    #[test]
    fn sidebar_geometry_slides_in_compact_mode() {
        let hidden = sidebar_rect_for(screen(), true, 0.0);
        assert_eq!(hidden.x, -271.0);
        assert_eq!(hidden.w, 263.0);
        let shown = sidebar_rect_for(screen(), true, 1.0);
        assert_eq!(shown.x, 8.0);
        assert_eq!(shown.w, 263.0);
        let normal = sidebar_rect_for(screen(), false, 0.0);
        assert_eq!(normal, UiRect::new(0.0, 0.0, 271.0, 820.0));
    }

    #[test]
    fn pointer_allowed_respects_modal_overlays() {
        let mut state = AppState::new();
        let mut layout = Layout::default();
        assert!(pointer_allowed(&state, &layout, 10.0, 10.0));
        state.ui.command_bar = Some(CommandBar {
            text: String::new(),
            new_tab: true,
            selected: 0,
            just_opened: true,
        });
        layout.command_bar_rect = Some(UiRect::new(100.0, 100.0, 400.0, 60.0));
        assert!(pointer_allowed(&state, &layout, 120.0, 120.0));
        assert!(!pointer_allowed(&state, &layout, 10.0, 10.0));
    }

    #[test]
    fn blocking_rects_blocks_everything_behind_menus() {
        let mut state = AppState::new();
        let layout = Layout {
            screen: screen(),
            ..Layout::default()
        };
        state.ui.page_menu = Some(PageMenu {
            tab_id: None,
            items: Vec::new(),
            extension_items: Vec::new(),
            pos: (10.0, 10.0),
        });
        let blockers = blocking_rects(&state, &layout, &[UiRect::new(1.0, 1.0, 20.0, 20.0)]);
        assert_eq!(blockers, vec![screen()]);
    }

    #[test]
    fn synthetic_click_activates_tab_through_hit_state() {
        let mut state = AppState::new();
        let reset = AppState::new();
        let other = state
            .tabs
            .workspace_tabs()
            .find(|tab| Some(tab.id) != state.tabs.active_id())
            .map(|tab| tab.id);
        let Some(other) = other else {
            panic!("seed fixture should include more than one tab");
        };
        let rect = UiRect::new(10.0, 10.0, 40.0, 20.0);
        state.hits.regions = vec![HitRegion::new(rect).click(UiAction::Activate(other))];
        state.set_time(1.0);
        state.mouse_down(MouseButtonKind::Left, 20.0, 20.0, 1, 1.0);
        assert_eq!(state.tabs.active_id(), Some(other));
        let _ = reset;
    }

    #[test]
    fn slider_hit_regions_update_memory_setting() {
        let mut state = AppState::new();
        let rect = UiRect::new(100.0, 100.0, 200.0, 26.0);
        state.hits.regions = vec![HitRegion::new(rect).slider(SliderKind::LowMemoryPercent)];
        state.settings.low_memory_percent = 50;
        state.set_time(0.5);
        state.mouse_down(MouseButtonKind::Left, 150.0, 110.0, 1, 0.5);
        // 25% along the track => 50 + round(0.25 * 49) = 62.
        assert_eq!(state.settings.low_memory_percent, 62);
        state.mouse_move(300.0, 110.0, true);
        // Clamped to the right end => 99.
        assert_eq!(state.settings.low_memory_percent, 99);
        state.mouse_up(MouseButtonKind::Left, 300.0, 110.0);
    }

    #[test]
    fn command_bar_keyboard_choose_navigates_active_tab() {
        let mut state = AppState::new();
        let before_count = state.tabs.tabs.len();
        state.set_time(1.0);
        state
            .ui
            .open_command_bar(true, "example.com".to_owned(), 11);
        let press = KeyPress::plain("enter");
        state.key(&press, 1.0);
        assert!(state.ui.command_bar.is_none());
        assert_eq!(state.tabs.tabs.len(), before_count + 1);
        let title = state
            .tabs
            .active()
            .map(|tab| tab.title.clone())
            .unwrap_or_default();
        assert!(title.contains("example.com"), "title was {title}");
        assert!(state.tabs.active_id().is_some());
    }

    #[test]
    fn ctrl_shift_d_toggles_pin_kind() {
        let mut state = AppState::new();
        let Some(active) = state.tabs.active() else {
            panic!("fixture should have an active tab");
        };
        let id = active.id;
        let kind = active.kind;
        state.set_time(1.0);
        state.key(&KeyPress::plain("d").ctrl().shift(), 1.0);
        let expected = if kind == TabKind::Normal {
            TabKind::Pinned
        } else {
            TabKind::Normal
        };
        assert_eq!(state.tabs.get(id).map(|tab| tab.kind), Some(expected));
    }

    #[test]
    fn settings_default_search_engine_is_duckduckgo() {
        let settings = Settings::default();
        assert_eq!(settings.search_engine_name(), "DuckDuckGo");
    }

    #[test]
    fn memory_readout_uses_model_formatter() {
        assert_eq!(memory_readout(412 * 1024 * 1024), "412 MB");
        assert_eq!(memory_readout(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn toast_lifetime_constant_is_four_and_a_half_seconds() {
        assert!((TOAST_LIFETIME - 4.5).abs() < 1e-9);
        let _ = Duration::from_secs(1);
    }

    #[test]
    fn ellipsis_click_toggles_settings_panel() {
        let mut state = AppState::new();
        state.set_time(1.0);
        let rect = UiRect::new(7.0, 7.0, 28.0, 28.0);
        state.hits.regions =
            vec![HitRegion::new(rect).click(UiAction::TogglePanel(Panel::Settings))];
        state.hits.layout.header_menu_rect = rect;
        state.hits.layout.footer_rect = UiRect::new(0.0, 700.0, 271.0, 38.0);
        state.ui.panel = Some(Panel::Settings);
        state.mouse_down(MouseButtonKind::Left, 14.0, 14.0, 1, 1.0);
        assert_eq!(state.ui.panel, None);
        state.mouse_down(MouseButtonKind::Left, 14.0, 14.0, 1, 1.0);
        assert_eq!(state.ui.panel, Some(Panel::Settings));
    }

    #[test]
    fn histories_are_per_tab_and_pending_loads_complete_independently() {
        let mut state = AppState::new();
        state.set_time(1.0);
        let Some(home_tab) = state.tabs.active_id() else {
            panic!("fixture should have an active tab");
        };
        state.apply_action(UiAction::Navigate("https://example.org/a".to_owned()));
        let research_ws = state.tabs.workspaces[1].id;
        let Some(research_tab) = state
            .tabs
            .workspace(research_ws)
            .and_then(|ws| ws.active_tab)
        else {
            panic!("research fixture should have an active tab");
        };
        state.apply_action(UiAction::Activate(research_tab));
        assert_eq!(state.tabs.active_workspace, research_ws);
        state.apply_action(UiAction::Navigate(
            "https://duckduckgo.com/search".to_owned(),
        ));
        state.apply_action(UiAction::Activate(home_tab));
        assert!(
            state.tabs.get(home_tab).is_some_and(|tab| tab.can_go_back),
            "home tab history must survive visiting another tab"
        );
        state.apply_action(UiAction::Back);
        assert_eq!(
            state.tabs.active().map(|tab| tab.url.as_str()),
            Some("https://example.org/")
        );
        state.set_time(10.0);
        assert!(!state.tabs.get(home_tab).is_some_and(|tab| tab.loading));
        assert!(!state.tabs.get(research_tab).is_some_and(|tab| tab.loading));
    }

    #[test]
    fn address_focus_selects_all_so_typing_replaces() {
        let mut state = AppState::new();
        state.set_time(1.0);
        state.focus_address_bar();
        assert!(state.ui.url_select_all);
        state.key(&KeyPress::typed('x'), 1.0);
        assert_eq!(state.ui.url_text, "x");
        state.focus_address_bar();
        state.key(&KeyPress::plain("backspace"), 1.0);
        assert_eq!(state.ui.url_text, "");
    }
}
