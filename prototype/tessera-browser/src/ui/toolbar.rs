//! Minimal pure-black navigation toolbar.
//!
//! Only the sidebar toggle, back / forward / reload and the address/search
//! field live here. There are no placeholder buttons, status chips or
//! decorative icons in the toolbar.

use super::widgets::{self, Icon};
use super::TesseraApp;
use crate::theme::{self, alpha};
use eframe::egui::{
    self, Align, CornerRadius, Layout, Pos2, Rect, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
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
            (Icon::Reload, "Reload (shell)", true, 2),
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

        // Omnibox: one quiet surface, no leading or trailing placeholder icons.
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
        let omni_id = egui::Id::unique("tessera_omnibox");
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
    }
}
