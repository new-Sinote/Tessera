//! Minimal pure-black navigation toolbar.
//!
//! Only the sidebar toggle, back / forward / reload, the trust indicator
//! and the address/search field (with F8 autocomplete) live here. There are
//! no placeholder buttons, status chips or decorative icons.

use super::widgets::{self, Icon};
use super::TesseraApp;
use crate::theme::{self, alpha};
use egui::{
    self, Align, Align2, CornerRadius, Layout, Pos2, Rect, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

impl TesseraApp {
    pub(super) fn toolbar_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let ctx = ui.ctx().clone();
        let compact = self.metrics.compact;
        let rect = ui.max_rect();

        let btn = if compact { 28.0 } else { 30.0 };
        let by = rect.center().y;
        let mut x = rect.left() + 8.0;

        // Sidebar toggle (optional collapsible sidebar).
        let toggle_rect = Rect::from_center_size(Pos2::new(x + btn / 2.0, by), Vec2::splat(btn));
        if widgets::icon_button(
            ui,
            &p,
            toggle_rect,
            Icon::Sidebar,
            "Toggle sidebar (Ctrl+B)",
            true,
            self.sidebar_visible,
        )
        .clicked()
        {
            self.sidebar_visible = !self.sidebar_visible;
        }
        x += btn + 6.0;

        let can_back = self.session.can_go_back();
        let can_forward = self.session.can_go_forward();
        let nav = [
            (Icon::Back, "Back", can_back, 0u8),
            (Icon::Forward, "Forward", can_forward, 1),
            (Icon::Reload, "Reload (Ctrl+R)", true, 2),
        ];
        let nav_gap = 2.0;
        for (icon, tooltip, enabled, index) in nav {
            let nrect = Rect::from_center_size(Pos2::new(x + btn / 2.0, by), Vec2::splat(btn));
            if widgets::icon_button(ui, &p, nrect, icon, tooltip, enabled, false).clicked() {
                match index {
                    0 => self.go_back(),
                    1 => self.go_forward(),
                    _ => self.reload_active(&ctx),
                }
            }
            x += btn + nav_gap;
        }
        x += 8.0;

        // F8 trust indicator: lock (https/internal), globe (http/local),
        // alert (failed/TLS). Purely derived from the active URL + failure.
        let trust = self.trust_indicator();
        let trust_rect = Rect::from_center_size(Pos2::new(x + btn / 2.0, by), Vec2::splat(btn));
        let _trust_resp = widgets::icon_button(ui, &p, trust_rect, trust.0, trust.2, true, false);
        x += btn + 4.0;

        // F15 in-use chips: microphone/camera currently capturing on
        // the active tab (CEF on_media_access_change). Icon-only
        // indicators with hover text; no click action.
        if self.active_media_audio {
            let chip = Rect::from_center_size(Pos2::new(x + btn / 2.0, by), Vec2::splat(btn));
            let _ = widgets::icon_button(ui, &p, chip, Icon::Mic, "Microphone in use", false, true);
            x += btn + 2.0;
        }
        if self.active_media_video {
            let chip = Rect::from_center_size(Pos2::new(x + btn / 2.0, by), Vec2::splat(btn));
            let _ = widgets::icon_button(ui, &p, chip, Icon::Video, "Camera in use", false, true);
            x += btn + 2.0;
        }

        // Omnibox: one quiet surface with a leading trust icon slot.
        let field_h = if compact { 30.0 } else { 34.0 };
        let field = Rect::from_min_size(
            Pos2::new(x, by - field_h / 2.0),
            Vec2::new((rect.right() - 10.0 - x).max(160.0), field_h),
        );
        let radius = 10u8;
        let hovered = ui.rect_contains_pointer(field);
        let fill = if hovered { p.elevated } else { p.surface };
        ui.painter()
            .rect_filled(field, CornerRadius::same(radius), fill);

        let text_rect = Rect::from_min_size(
            Pos2::new(field.left() + 14.0, field.top() + 2.0),
            Vec2::new((field.width() - 24.0).max(40.0), field.height() - 4.0),
        );

        let mut submitted = false;
        let mut escaped = false;
        let mut omni_focused = false;
        let mut focus_requested = self.focus_omnibox;
        let omni_id = super::omnibox_id();
        let already_focused = ui.ctx().memory(|memory| memory.has_focus(omni_id));

        // A fresh mouse press inside an already-focused field drops the
        // "everything selected" state so the caret lands where the user clicked.
        if already_focused
            && ui.input(|input| input.pointer.button_pressed(egui::PointerButton::Primary))
            && ui
                .ctx()
                .pointer_interact_pos()
                .is_some_and(|pos| text_rect.contains(pos))
        {
            self.omnibox_select_all = false;
        }

        // Browser-style behaviour: after the omnibox gains focus (click or
        // Ctrl+L) its whole content acts as selected, so the first text entry
        // replaces the address instead of appending to it.
        if self.omnibox_select_all && already_focused {
            let typing = ui.input(|input| {
                input.events.iter().any(|event| match event {
                    egui::Event::Text(text) => !text.is_empty(),
                    egui::Event::Paste(_) => true,
                    _ => false,
                })
            });
            let deleting = ui.input(|input| {
                input.key_pressed(egui::Key::Backspace) || input.key_pressed(egui::Key::Delete)
            });
            if typing || deleting {
                self.omnibox.clear();
                self.omnibox_select_all = false;
                if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), omni_id) {
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(
                            egui::text::CCursor::new(0),
                        )));
                    state.store(ui.ctx(), omni_id);
                }
            }
        }

        // Neutral selection wash while the address is fully selected.
        if self.omnibox_select_all && already_focused && !self.omnibox.is_empty() {
            let galley = ui.painter().layout_no_wrap(
                self.omnibox.clone(),
                theme::font(13.5),
                p.text_primary,
            );
            let width = (galley.size().x + 4.0).min(text_rect.width());
            let highlight = Rect::from_min_size(
                Pos2::new(text_rect.left() - 2.0, field.top() + 6.0),
                Vec2::new(width, field.height() - 12.0),
            );
            ui.painter()
                .rect_filled(highlight, CornerRadius::same(4), alpha(p.text_primary, 42));
        }

        ui.scope_builder(
            UiBuilder::new()
                .max_rect(text_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                let out = egui::TextEdit::singleline(&mut self.omnibox)
                    .id(omni_id)
                    .hint_text("Search or enter address")
                    .font(theme::font(13.5))
                    .text_color(p.text_primary)
                    .background_color(egui::Color32::TRANSPARENT)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::symmetric(0, 4))
                    .desired_width(text_rect.width())
                    .show(ui);
                let resp = &out.response;
                if focus_requested {
                    resp.request_focus();
                    focus_requested = false;
                }
                if resp.gained_focus() {
                    self.omnibox_select_all = true;
                }
                omni_focused = resp.has_focus();
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submitted = true;
                }
                if (omni_focused || resp.lost_focus())
                    && ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    escaped = true;
                }
            },
        );
        self.focus_omnibox = focus_requested;
        let omni_has_focus = ui.ctx().memory(|memory| memory.has_focus(omni_id));
        if !omni_has_focus && !escaped && !submitted {
            self.omnibox_select_all = false;
        }

        // Subtle border: focus is a neutral secondary-text hairline, never a
        // saturated accent.
        let border = if omni_focused {
            p.text_secondary
        } else if hovered {
            p.border_strong
        } else {
            p.border
        };
        ui.painter().rect_stroke(
            field,
            CornerRadius::same(radius),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        if omni_focused {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }

        if escaped {
            self.omnibox_select_all = false;
            self.refresh_omnibox_from_tab();
        } else if submitted {
            self.omnibox_select_all = false;
            let input = self.omnibox.clone();
            self.navigate_input(&ctx, &input);
        }

        // F8: autocomplete dropdown (history + bookmarks) while editing.
        self.omnibox_dropdown(ui, field);
    }

    /// Trust indicator for the active tab (F8): (icon, tooltip).
    fn trust_indicator(&self) -> (Icon, &'static str, &'static str) {
        use crate::engine::cef::LoadFailure;
        if let Some(failure) = &self.active_failure {
            return match failure {
                LoadFailure::Tls { .. } => (
                    Icon::AlertTriangle,
                    "Certificate problem",
                    "Secure connection failed — certificate could not be verified",
                ),
                LoadFailure::Crashed { .. } => (
                    Icon::AlertTriangle,
                    "Page crashed",
                    "This page crashed — Retry to reload",
                ),
                _ => (
                    Icon::AlertTriangle,
                    "Could not load",
                    "This page could not be loaded",
                ),
            };
        }
        let url = self.session.active_url();
        let lower = url.to_ascii_lowercase();
        if lower.starts_with("https://") || lower.starts_with("tessera://") || url == "about:blank"
        {
            (
                Icon::Lock,
                "Secure connection",
                "Connection is encrypted (HTTPS) or internal",
            )
        } else if lower.starts_with("http://") {
            (Icon::Unlock, "Not secure", "This site does not use HTTPS")
        } else {
            (Icon::Globe, "Website", "Web address")
        }
    }

    /// F8 autocomplete: dropdown under the field while the user edits.
    fn omnibox_dropdown(&mut self, ui: &mut Ui, field: Rect) {
        let p = self.palette.clone();
        let focused = ui
            .ctx()
            .memory(|memory| memory.has_focus(super::omnibox_id()));
        if !focused {
            return;
        }
        let query = self.omnibox.clone();
        if query.trim().is_empty() {
            return;
        }
        // Private tabs never surface suggestions (they never wrote any,
        // but guard anyway so nothing private leaks into the list).
        if self.session.active_tab().is_some_and(|tab| tab.private) {
            return;
        }
        let (visits, bookmarks) = match &self.profile {
            Some(store) => (
                store.recent_visits(50).unwrap_or_default(),
                store.list_bookmarks().unwrap_or_default(),
            ),
            None => return,
        };
        let suggestions = crate::core::omnibox_suggestions(&query, &visits, &bookmarks, 6);
        if suggestions.is_empty() {
            return;
        }
        let row_h = 30.0;
        let dropdown = Rect::from_min_size(
            Pos2::new(field.left(), field.bottom() + 4.0),
            Vec2::new(field.width(), row_h * suggestions.len() as f32 + 8.0),
        );
        ui.painter()
            .rect_filled(dropdown, CornerRadius::same(8), p.surface);
        let mut picked: Option<String> = None;
        for (i, suggestion) in suggestions.iter().enumerate() {
            let row = Rect::from_min_size(
                Pos2::new(
                    dropdown.left() + 4.0,
                    dropdown.top() + 4.0 + i as f32 * row_h,
                ),
                Vec2::new(dropdown.width() - 8.0, row_h),
            );
            let resp = ui.interact(
                row,
                ui.scope_id().with(("omni_sugg", i)),
                egui::Sense::click(),
            );
            let hovered = resp.hovered();
            if hovered {
                ui.painter()
                    .rect_filled(row, CornerRadius::same(6), p.hover);
            }
            let kind_label = if suggestion.kind == "bookmark" {
                "Bookmark"
            } else {
                "History"
            };
            ui.painter().text(
                Pos2::new(row.left() + 10.0, row.center().y),
                emigui_align(),
                format!("{}  ·  {}", suggestion.title, kind_label),
                theme::font(12.5),
                if hovered {
                    p.text_primary
                } else {
                    p.text_secondary
                },
            );
            if resp.clicked() {
                picked = Some(suggestion.insert.clone());
            }
        }
        ui.painter().rect_stroke(
            dropdown,
            CornerRadius::same(8),
            Stroke::new(1.0, p.border),
            StrokeKind::Inside,
        );
        if let Some(insert) = picked {
            self.omnibox = insert;
            self.omnibox_select_all = false;
            let input = self.omnibox.clone();
            let ctx = ui.ctx().clone();
            self.navigate_input(&ctx, &input);
        }
    }
}

fn emigui_align() -> Align2 {
    Align2::LEFT_CENTER
}
