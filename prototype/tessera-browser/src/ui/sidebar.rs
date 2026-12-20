//! Collapsible pure-black sidebar: Spaces, Library, and a quiet footer with
//! the engine status row, the local profile and the Extensions / Settings
//! shortcuts. No cards, no accent hues; hierarchy comes from type and surface.

use super::widgets::{self, paint_icon, Icon};
use super::{SettingsSection, TesseraApp};
use crate::core::{BOOKMARKS_URL, DOWNLOADS_URL, HISTORY_URL, SETTINGS_URL};
use crate::theme::{self, alpha, mix};
use egui::{
    self, Align2, CornerRadius, CursorIcon, Layout, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarAction {
    Space(usize),
    Page(&'static str),
    Engine,
    Extensions,
    About,
    /// F1: begin renaming this Space (inline text field in the row).
    RenameSpace(usize),
}

fn hairline(ui: &mut Ui, p: &crate::theme::Palette) {
    let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(line, CornerRadius::same(0), p.border);
}

fn nav_row(
    ui: &mut Ui,
    p: &crate::theme::Palette,
    icon: Icon,
    label: &str,
    active: bool,
    height: f32,
) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(resp.id.with("hover"), resp.hovered() && !active);
    let radius = CornerRadius::same(7);
    if active {
        ui.painter().rect_filled(rect, radius, p.elevated);
    } else if hover > 0.01 {
        ui.painter()
            .rect_filled(rect, radius, alpha(p.hover, (hover * 255.0) as u8));
    }
    let icon_color = if active || resp.hovered() {
        p.text_primary
    } else {
        p.text_secondary
    };
    paint_icon(
        ui,
        icon,
        Pos2::new(rect.left() + 16.0, rect.center().y),
        18.0,
        icon_color,
        1.6,
    );
    let text_color = if active {
        p.text_primary
    } else {
        mix(p.text_secondary, p.text_primary, hover)
    };
    ui.painter().text(
        Pos2::new(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        if active {
            theme::medium(13.0)
        } else {
            theme::font(13.0)
        },
        text_color,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked()
}

impl TesseraApp {
    pub(super) fn sidebar_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let m = self.metrics;
        let rect = ui.max_rect();

        ui.painter().vline(
            rect.right() - 0.5,
            rect.y_range(),
            Stroke::new(1.0, p.border),
        );

        let spaces = self.session.spaces.clone();
        let active_space = self.session.active_space;
        let active_url = self.session.active_url().to_owned();
        let current_section = self.settings_section;
        let total_tabs = self.session.total_tabs();
        let profile_tooltip = format!(
            "{} {} across {} Spaces — click for About",
            total_tabs,
            if total_tabs == 1 { "tab" } else { "tabs" },
            spaces.len()
        );
        let mut action: Option<SidebarAction> = None;
        let engine_label = self.engine.status_label();

        let content = rect.shrink2(Vec2::new(10.0, 14.0));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(content)
                .layout(Layout::top_down(egui::Align::Min)),
            |ui| {
                let width = ui.available_width();
                let row_h = m.row_h(34.0, 28.0);

                widgets::section_label(ui, &p, "Spaces");
                ui.add_space(6.0);

                for (index, space) in spaces.iter().enumerate() {
                    // F1 inline rename: replaces the row with a text field.
                    if matches!(self.renaming_space, Some((i, _)) if i == index) {
                        let mut draft = self
                            .renaming_space
                            .take()
                            .map(|(_, t)| t)
                            .unwrap_or_default();
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut draft)
                                .id(egui::Id::unique(("space_rename", index)))
                                .desired_width(width - 8.0)
                                .hint_text("Space name"),
                        );
                        response.request_focus();
                        let submit = response.lost_focus()
                            && ui.ctx().input(|input| input.key_pressed(egui::Key::Enter));
                        let cancel_edit = response.lost_focus()
                            && ui.ctx().input(|input| input.key_pressed(egui::Key::Escape));
                        if submit {
                            if self.session.rename_space(index, &draft) {
                                self.save_profile_session();
                                self.show_toast(
                                    ui.ctx(),
                                    format!("Renamed Space to {}", draft.trim()),
                                    super::ToastKind::Info,
                                );
                            }
                        } else if !cancel_edit {
                            self.renaming_space = Some((index, draft));
                        }
                        ui.add_space(2.0);
                        continue;
                    }
                    let (row, resp) =
                        ui.allocate_exact_size(Vec2::new(width, row_h), Sense::click());
                    let is_active = index == active_space;
                    let hover = ui
                        .ctx()
                        .animate_bool(resp.id.with("hover"), resp.hovered() && !is_active);
                    let radius = CornerRadius::same(7);

                    if is_active {
                        ui.painter().rect_filled(row, radius, p.elevated);
                        // A thin vertical rule marks the active Space without a
                        // coloured accent or decorative dot.
                        ui.painter().rect_filled(
                            Rect::from_min_size(
                                Pos2::new(row.left() + 1.0, row.top() + 8.0),
                                Vec2::new(2.0, (row.height() - 16.0).max(4.0)),
                            ),
                            CornerRadius::same(1),
                            p.text_primary,
                        );
                    } else if hover > 0.01 {
                        ui.painter().rect_filled(
                            row,
                            radius,
                            alpha(p.hover, (hover * 255.0) as u8),
                        );
                    }

                    let name_color = if is_active {
                        p.text_primary
                    } else {
                        mix(p.text_secondary, p.text_primary, hover)
                    };
                    ui.painter().text(
                        Pos2::new(row.left() + 14.0, row.center().y),
                        Align2::LEFT_CENTER,
                        &space.name,
                        if is_active {
                            theme::medium(13.0)
                        } else {
                            theme::font(13.0)
                        },
                        name_color,
                    );
                    ui.painter().text(
                        Pos2::new(row.right() - 10.0, row.center().y),
                        Align2::RIGHT_CENTER,
                        space.tabs.len().to_string(),
                        theme::font(11.5),
                        if is_active {
                            p.text_secondary
                        } else {
                            p.text_disabled
                        },
                    );

                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        action = Some(SidebarAction::Space(index));
                    }
                    if resp.secondary_clicked() {
                        action = Some(SidebarAction::RenameSpace(index));
                    }
                    ui.add_space(2.0);
                }

                ui.add_space(14.0);
                hairline(ui, &p);
                ui.add_space(14.0);

                widgets::section_label(ui, &p, "Library");
                ui.add_space(6.0);
                let library = [
                    (Icon::Bookmark, "Bookmarks", BOOKMARKS_URL),
                    (Icon::History, "History", HISTORY_URL),
                    (Icon::Download, "Downloads", DOWNLOADS_URL),
                ];
                for (icon, label, url) in library {
                    if nav_row(ui, &p, icon, label, active_url == url, row_h) {
                        action = Some(SidebarAction::Page(url));
                    }
                    ui.add_space(2.0);
                }

                // Pin the engine row and profile chip to the bottom.
                let bottom_h = 34.0 + 10.0 + 40.0;
                let remaining = ui.available_height();
                if remaining > bottom_h + 8.0 {
                    ui.add_space(remaining - bottom_h);
                } else {
                    ui.add_space(12.0);
                }

                // Quiet engine status row.
                let (engine_rect, engine_resp) =
                    ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
                let engine_hover = ui
                    .ctx()
                    .animate_bool(engine_resp.id.with("hover"), engine_resp.hovered());
                if engine_hover > 0.01 {
                    ui.painter().rect_filled(
                        engine_rect,
                        CornerRadius::same(7),
                        alpha(p.hover, (engine_hover * 255.0) as u8),
                    );
                }
                ui.painter().text(
                    Pos2::new(engine_rect.left() + 10.0, engine_rect.center().y),
                    Align2::LEFT_CENTER,
                    &engine_label,
                    theme::font(12.5),
                    mix(p.text_secondary, p.text_primary, engine_hover),
                );
                paint_icon(
                    ui,
                    Icon::ChevronRight,
                    Pos2::new(engine_rect.right() - 10.0, engine_rect.center().y),
                    16.0,
                    if engine_resp.hovered() {
                        p.text_primary
                    } else {
                        p.text_disabled
                    },
                    1.6,
                );
                if engine_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if engine_resp.clicked() {
                    action = Some(SidebarAction::Engine);
                }

                ui.add_space(10.0);

                // Local profile row with Settings and Extensions shortcuts.
                let (prof_rect, _) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::hover());
                let icon_w = 28.0;
                let ext_rect = Rect::from_center_size(
                    Pos2::new(
                        prof_rect.right() - 12.0 - icon_w / 2.0,
                        prof_rect.center().y,
                    ),
                    Vec2::splat(icon_w),
                );
                let set_rect = Rect::from_center_size(
                    Pos2::new(ext_rect.left() - 2.0 - icon_w / 2.0, prof_rect.center().y),
                    Vec2::splat(icon_w),
                );
                let ext_active =
                    active_url == SETTINGS_URL && current_section == SettingsSection::Extensions;
                let set_active =
                    active_url == SETTINGS_URL && current_section != SettingsSection::Extensions;
                if widgets::icon_button(
                    ui,
                    &p,
                    set_rect,
                    Icon::Sliders,
                    "Settings (Ctrl+,)",
                    true,
                    set_active,
                )
                .clicked()
                {
                    action = Some(SidebarAction::Page(SETTINGS_URL));
                }
                if widgets::icon_button(
                    ui,
                    &p,
                    ext_rect,
                    Icon::Grid,
                    "Extensions settings",
                    true,
                    ext_active,
                )
                .clicked()
                {
                    action = Some(SidebarAction::Extensions);
                }

                let body_rect = Rect::from_min_max(
                    prof_rect.min,
                    Pos2::new(set_rect.left() - 4.0, prof_rect.bottom()),
                );
                let prof_resp = ui
                    .interact(
                        body_rect,
                        ui.scope_id().with("sidebar_profile"),
                        Sense::click(),
                    )
                    .on_hover_text(profile_tooltip.as_str());
                let prof_hover = ui
                    .ctx()
                    .animate_bool(prof_resp.id.with("hover"), prof_resp.hovered());
                if prof_hover > 0.01 {
                    ui.painter().rect_filled(
                        body_rect,
                        CornerRadius::same(7),
                        alpha(p.hover, (prof_hover * 255.0) as u8),
                    );
                }
                ui.painter().text(
                    Pos2::new(prof_rect.left() + 10.0, prof_rect.center().y - 7.0),
                    Align2::LEFT_CENTER,
                    "Local profile",
                    theme::medium(12.5),
                    p.text_primary,
                );
                ui.painter().text(
                    Pos2::new(prof_rect.left() + 10.0, prof_rect.center().y + 8.0),
                    Align2::LEFT_CENTER,
                    "On this device",
                    theme::font(11.0),
                    p.text_disabled,
                );
                if prof_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if prof_resp.clicked() {
                    action = Some(SidebarAction::About);
                }
            },
        );

        if let Some(action) = action {
            match action {
                SidebarAction::Space(index) => self.select_space(index),
                SidebarAction::RenameSpace(index) => {
                    let current = self
                        .session
                        .spaces
                        .get(index)
                        .map(|space| space.name.clone())
                        .unwrap_or_default();
                    self.renaming_space = Some((index, current));
                }
                SidebarAction::Page(url) => self.open_internal_page(url),
                SidebarAction::Engine => self.open_settings_page(Some(SettingsSection::Engine)),
                SidebarAction::Extensions => {
                    self.open_settings_page(Some(SettingsSection::Extensions));
                }
                SidebarAction::About => self.open_settings_page(Some(SettingsSection::About)),
            }
        }
    }
}
