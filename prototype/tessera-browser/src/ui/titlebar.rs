//! Custom pure-black title bar merged with compact tabs.
//!
//! One 46 px row (38 px compact) holds the monochrome Tessera mark, the tabs
//! of the active Space, a new-tab button, a draggable empty region and the
//! window controls. There is no status badge in the chrome.

use super::widgets::{self, brand_glyph, paint_icon, Icon};
use super::TesseraApp;
use crate::core::{parse_tessera_url, InternalPage, PendingKind};
use crate::theme::{self, alpha, mix};
use egui::{
    CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, ViewportCommand,
};
use egui_lucide::Lucide;

/// Start an OS window drag via winit's own `drag_window` (which posts
/// `WM_NCLBUTTONDOWN/HTCAPTION` with winit's dragging-state guard).
///
/// History (verified live with a pointer-event probe): egui's queued
/// `ViewportCommand::StartDrag` never moved the window in this app,
/// and a direct synchronous `SendMessageW(WM_NCLBUTTONDOWN)` moved it
/// only on alternating grabs — winit's own `WM_NCLBUTTONDOWN` handler
/// posts a dummy `WM_MOUSEMOVE(0)` that cancels the modal move loop,
/// desyncing its `dragging` flag (exactly the user's alt-tab-shaped
/// intermittency). Going through winit's posted path keeps its state
/// machine consistent: 6/6 consecutive tab drags moved the window.
/// Must run on the thread that created the window (egui/winit thread
/// — where titlebar code runs).
fn start_window_drag(app: &TesseraApp) {
    let _ = app.engine.parent_window_drag();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowAction {
    Minimize,
    Maximize,
    Close,
}

fn tab_icon(url: &str) -> Icon {
    match parse_tessera_url(url) {
        Some(InternalPage::EnginePending(request)) => match request.kind {
            PendingKind::Url => Icon::Shield,
            PendingKind::Search => Icon::Search,
        },
        Some(InternalPage::Settings) => Icon::Sliders,
        Some(InternalPage::Engine) => Icon::Cpu,
        Some(InternalPage::Bookmarks) => Icon::Bookmark,
        Some(InternalPage::History) => Icon::History,
        Some(InternalPage::Downloads) => Icon::Download,
        _ => Icon::Globe,
    }
}

impl TesseraApp {
    pub(super) fn title_bar_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let rect = ui.max_rect();
        let ctx = ui.ctx().clone();
        let compact = self.metrics.compact;

        let controls_w = 44.0 * 3.0;
        let drag_rect = Rect::from_min_max(
            rect.min,
            Pos2::new((rect.right() - controls_w).max(rect.left()), rect.bottom()),
        );
        let drag = ui.interact(
            drag_rect,
            ui.scope_id().with("titlebar_drag"),
            Sense::click_and_drag(),
        );
        if drag.drag_started() {
            start_window_drag(self);
        }
        if drag.double_clicked() {
            self.toggle_maximized(&ctx);
        }

        let cy = rect.center().y;
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, p.border),
        );

        // Brand mark + wordmark (monochrome mosaic, click to go home).
        let brand_rect =
            Rect::from_min_max(rect.min, Pos2::new(rect.left() + 118.0, rect.bottom()));
        let brand = ui.interact(
            brand_rect,
            ui.scope_id().with("titlebar_brand"),
            Sense::click_and_drag(),
        );
        if brand.drag_started() {
            start_window_drag(self);
        }
        let glyph_size = 16.0;
        let glyph_x = rect.left() + 14.0;
        brand_glyph(
            ui.painter(),
            Pos2::new(glyph_x, cy - glyph_size / 2.0),
            glyph_size,
            p.text_primary,
            p.text_secondary,
            p.text_disabled,
            p.border,
        );
        let word_color = if brand.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };
        let word =
            ui.painter()
                .layout_no_wrap("tessera".to_owned(), theme::medium(13.0), word_color);
        let word_x = glyph_x + glyph_size + 8.0;
        ui.painter().galley(
            Pos2::new(word_x, cy - word.size().y / 2.0),
            word.clone(),
            word_color,
        );
        if brand.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let divider_x = word_x + word.size().x + 14.0;
        ui.painter().vline(
            divider_x,
            (cy - 8.0)..=(cy + 8.0),
            Stroke::new(1.0, p.border),
        );

        let tabs_left = divider_x + 10.0;
        let tabs_right = rect.right() - controls_w - 8.0;

        // Tabs for the active Space.
        let tabs = self.session.active_space().tabs.clone();
        let active = self.session.active_space().active_tab;
        let gap = 4.0;
        let plus_w = 28.0;
        let count = tabs.len().max(1);
        let avail = (tabs_right - tabs_left - plus_w - 4.0).max(80.0);
        let max_slots = (((avail + gap) / (40.0 + gap)).floor() as usize).max(1);
        let slots = count.min(max_slots);
        let hidden = count.saturating_sub(slots);
        let tab_w = (((avail - gap * (slots.saturating_sub(1)) as f32) / slots as f32)
            .clamp(40.0, 188.0))
        .floor();
        let tab_h = if compact { 26.0 } else { 30.0 };
        let tab_top = cy - tab_h / 2.0;
        let mut x = tabs_left;
        let mut clicked_tab: Option<usize> = None;
        let mut close_tab: Option<usize> = None;

        for (index, tab) in tabs.iter().take(slots).enumerate() {
            let tab_rect = Rect::from_min_size(Pos2::new(x, tab_top), Vec2::new(tab_w, tab_h));
            let is_active = index == active;
            let body = ui.interact(
                tab_rect,
                ui.scope_id().with(("tab", tab.id)),
                Sense::click_and_drag(),
            );
            if body.drag_started() {
                // Grabbing the window by a tab drags the window (the
                // empty-area drag layer is covered by tab widgets).
                start_window_drag(self);
            }
            let hover_t = ui
                .ctx()
                .animate_bool(body.id.with("hover"), body.hovered() && !is_active);

            if is_active {
                ui.painter()
                    .rect_filled(tab_rect, CornerRadius::same(8), p.elevated);
                ui.painter().rect_stroke(
                    tab_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0, p.border),
                    StrokeKind::Inside,
                );
            } else if hover_t > 0.01 {
                ui.painter().rect_filled(
                    tab_rect,
                    CornerRadius::same(8),
                    alpha(p.surface, (hover_t * 255.0) as u8),
                );
            }

            // Small monochrome page icon (or the brand mark for New Tab).
            let icon_center = Pos2::new(tab_rect.left() + 16.0, tab_rect.center().y);
            let icon_color = if is_active {
                p.text_primary
            } else {
                mix(p.text_secondary, p.text_primary, hover_t)
            };
            let is_newtab = parse_tessera_url(&tab.url)
                .map(|page| matches!(page, InternalPage::NewTab))
                .unwrap_or(false)
                || tab.url.starts_with("tessera://newtab")
                || tab.url.starts_with("tessera://home");
            if is_newtab {
                let glyph = 11.0;
                brand_glyph(
                    ui.painter(),
                    Pos2::new(icon_center.x - glyph / 2.0, icon_center.y - glyph / 2.0),
                    glyph,
                    icon_color,
                    icon_color,
                    alpha(icon_color, 150),
                    alpha(icon_color, 80),
                );
            } else {
                paint_icon(ui, tab_icon(&tab.url), icon_center, 16.0, icon_color, 1.6);
            }

            // Truncated title.
            let show_close_always = is_active;
            let close_reserve = if tab_w >= 78.0 || is_active {
                22.0
            } else {
                4.0
            };
            let title_x = tab_rect.left() + 28.0;
            let title_max_w = (tab_rect.right() - close_reserve - 4.0 - title_x).max(0.0);
            let title_font = if is_active {
                theme::medium(12.5)
            } else {
                theme::font(12.5)
            };
            let title_color = if is_active {
                p.text_primary
            } else {
                mix(p.text_secondary, p.text_primary, hover_t)
            };
            if title_max_w >= 8.0 {
                let display_title = if tab.discarded {
                    format!("{} · sleeping", tab.title)
                } else if tab.private {
                    format!("{} · private", tab.title)
                } else if tab.pinned {
                    format!("{} · pinned", tab.title)
                } else {
                    tab.title.clone()
                };
                let shown = widgets::ellipsize(
                    ui.painter(),
                    &display_title,
                    title_font.clone(),
                    title_max_w,
                );
                if !shown.is_empty() {
                    let galley = ui.painter().layout_no_wrap(shown, title_font, title_color);
                    ui.painter().galley(
                        Pos2::new(title_x, tab_rect.center().y - galley.size().y / 2.0),
                        galley,
                        title_color,
                    );
                }
            }

            // Close button (always on the active tab, on hover otherwise).
            let close_rect = Rect::from_center_size(
                Pos2::new(tab_rect.right() - 13.0, tab_rect.center().y),
                Vec2::splat(20.0),
            );
            let close_resp = ui.interact(
                close_rect,
                ui.scope_id().with(("tab_close", tab.id)),
                Sense::click(),
            );
            let hovering = body.contains_pointer() || close_resp.hovered();
            if hovering {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if show_close_always || hovering {
                if close_resp.hovered() {
                    ui.painter()
                        .rect_filled(close_rect, CornerRadius::same(5), p.hover);
                }
                let close_color = if close_resp.hovered() {
                    p.text_primary
                } else {
                    p.text_secondary
                };
                paint_icon(ui, Icon::Close, close_rect.center(), 13.0, close_color, 1.6);
            }

            if close_resp.clicked() {
                close_tab = Some(index);
            } else if body.clicked() {
                clicked_tab = Some(index);
            }
            x += tab_w + gap;
        }

        // New-tab button right after the last tab.
        let plus_center_x = (x + plus_w / 2.0).min(tabs_right - plus_w / 2.0);
        let plus_rect = Rect::from_center_size(Pos2::new(plus_center_x, cy), Vec2::splat(28.0));
        if widgets::icon_button(
            ui,
            &p,
            plus_rect,
            Icon::Plus,
            "New tab (Ctrl+T)",
            true,
            false,
        )
        .clicked()
        {
            self.new_tab(&ctx, true);
        }

        // Quiet overflow count when a Space has more tabs than fit.
        if hidden > 0 {
            let overflow_pos = Pos2::new((plus_center_x + 24.0).min(tabs_right - 4.0), cy);
            ui.painter().text(
                overflow_pos,
                egui::Align2::LEFT_CENTER,
                format!("+{hidden}"),
                theme::font(11.0),
                p.text_secondary,
            );
        }

        // Window controls: flush, monochrome Lucide glyphs.
        let button_w = controls_w / 3.0;
        let actions = [
            WindowAction::Minimize,
            WindowAction::Maximize,
            WindowAction::Close,
        ];
        for (index, action) in actions.into_iter().enumerate() {
            let bx = rect.right() - controls_w + index as f32 * button_w;
            let brect = Rect::from_min_size(
                Pos2::new(bx, rect.top()),
                Vec2::new(button_w, rect.height()),
            );
            let response = ui.interact(
                brect,
                ui.scope_id().with(("window_button", index)),
                Sense::click(),
            );
            let hover_t = ui
                .ctx()
                .animate_bool(response.id.with("hover"), response.hovered());

            if hover_t > 0.01 {
                ui.painter().rect_filled(
                    brect,
                    CornerRadius::ZERO,
                    alpha(p.hover, (hover_t * 255.0) as u8),
                );
            }

            let icon_color = if response.hovered() {
                p.text_primary
            } else {
                p.text_secondary
            };
            let c = brect.center();
            match action {
                WindowAction::Minimize => {
                    widgets::paint_lucide(ui, Lucide::Minus, c, 18.0, icon_color, 1.6);
                }
                WindowAction::Maximize => {
                    if self.maximized {
                        widgets::paint_lucide(ui, Lucide::Copy, c, 16.0, icon_color, 1.6);
                    } else {
                        widgets::paint_lucide(ui, Lucide::Square, c, 16.0, icon_color, 1.6);
                    }
                }
                WindowAction::Close => {
                    widgets::paint_lucide(ui, Lucide::X, c, 18.0, icon_color, 1.6);
                }
            }

            if response.clicked() {
                match action {
                    WindowAction::Minimize => {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true))
                    }
                    WindowAction::Maximize => self.toggle_maximized(&ctx),
                    WindowAction::Close => self.close_requested = true,
                }
            }
        }

        // Brand click returns to New Tab (after tab click handlers so it never
        // interferes with a tab click).
        if brand.clicked() {
            self.go_home();
        }

        if let Some(index) = close_tab {
            self.close_tab_at(&ctx, index);
        } else if let Some(index) = clicked_tab {
            if index != active {
                self.select_tab(index);
            }
        }
    }
}
