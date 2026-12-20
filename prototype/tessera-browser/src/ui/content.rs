//! Content pages for the Pure Black shell: a quiet new-tab page, settings,
//! engine status, the honest engine-pending page and library placeholders.

use super::widgets::{
    self, brand_glyph, button, button_width, group, paragraph, paragraph_centered, ButtonKind, Icon,
};
use super::{SaveState, SettingsSection, TesseraApp, ToastKind};
use crate::core::settings::{Density, MemorySaverMode};
use crate::core::{parse_tessera_url, InternalPage, PendingKind, PendingRequest, ENGINE_URL};
use crate::platform::APP_VERSION;
use crate::theme::{self, alpha, Palette};
use egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Layout, Pos2, Rect, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

// --------------------------------------------------------------------------
// Small shared helpers
// --------------------------------------------------------------------------

fn hairline(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(0), p.border);
}

fn inset_mono(ui: &mut Ui, p: &Palette, text: &str) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(8), p.bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    let shown = widgets::ellipsize(
        ui.painter(),
        text,
        theme::mono(12.0),
        (rect.width() - 24.0).max(40.0),
    );
    ui.painter().text(
        Pos2::new(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        shown,
        theme::mono(12.0),
        p.text_secondary,
    );
}

fn status_row(ui: &mut Ui, p: &Palette, label: &str, value: &str) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::hover());
    ui.painter().text(
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::font(12.5),
        p.text_secondary,
    );
    let vg = ui
        .painter()
        .layout_no_wrap(value.to_owned(), theme::medium(12.5), p.text_primary);
    let value_w = vg.size().x;
    ui.painter().galley(
        Pos2::new(rect.right() - value_w, rect.center().y - vg.size().y / 2.0),
        vg,
        p.text_primary,
    );
    response
}

fn bullet(ui: &mut Ui, p: &Palette, text: &str) {
    let width = ui.available_width();
    let text_w = (width - 16.0).max(100.0);
    let galley = ui
        .painter()
        .layout(text.to_owned(), theme::font(12.5), p.text_secondary, text_w);
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(width, galley.size().y.max(18.0)), Sense::hover());
    ui.painter().circle_filled(
        Pos2::new(rect.left() + 4.0, rect.top() + 8.0),
        1.8,
        p.text_disabled,
    );
    ui.painter().galley(
        Pos2::new(rect.left() + 16.0, rect.top()),
        galley,
        p.text_secondary,
    );
    ui.add_space(4.0);
}

/// Human-readable one-line summary of what changed between two settings
/// snapshots (F3 change log; never includes secrets — settings have none).
fn summarize_settings_diff(
    before: &crate::core::settings::Settings,
    after: &crate::core::settings::Settings,
) -> String {
    use crate::core::settings::{Density, MemorySaverMode};
    let mut parts: Vec<String> = Vec::new();
    let mut bool_change = |label: &str, old: bool, new: bool| {
        if old != new {
            parts.push(format!("{label}: {old} → {new}"));
        }
    };
    bool_change(
        "privacy.block_ads_trackers",
        before.privacy.block_ads_trackers,
        after.privacy.block_ads_trackers,
    );
    bool_change(
        "privacy.block_third_party_cookies",
        before.privacy.block_third_party_cookies,
        after.privacy.block_third_party_cookies,
    );
    bool_change(
        "privacy.https_first",
        before.privacy.https_first,
        after.privacy.https_first,
    );
    bool_change(
        "privacy.block_fingerprinting",
        before.privacy.block_fingerprinting,
        after.privacy.block_fingerprinting,
    );
    bool_change(
        "performance.never_sleep_pinned",
        before.performance.never_sleep_pinned,
        after.performance.never_sleep_pinned,
    );
    bool_change(
        "appearance.reduce_motion",
        before.appearance.reduce_motion,
        after.appearance.reduce_motion,
    );
    if before.performance.memory_saver != after.performance.memory_saver {
        parts.push(format!(
            "performance.memory_saver: {:?} → {:?}",
            before.performance.memory_saver, after.performance.memory_saver
        ));
    }
    if before.privacy.history_retention != after.privacy.history_retention {
        parts.push(format!(
            "privacy.history_retention: {} → {}",
            before.privacy.history_retention.label(),
            after.privacy.history_retention.label()
        ));
    }
    if before.appearance.density != after.appearance.density {
        let name = |d: &Density| match d {
            Density::Comfortable => "Comfortable",
            Density::Compact => "Compact",
        };
        parts.push(format!(
            "appearance.density: {} → {}",
            name(&before.appearance.density),
            name(&after.appearance.density)
        ));
    }
    if (before.appearance.ui_zoom - after.appearance.ui_zoom).abs() > f32::EPSILON {
        parts.push(format!(
            "appearance.ui_zoom: {} → {}",
            before.appearance.ui_zoom, after.appearance.ui_zoom
        ));
    }
    let _ = MemorySaverMode::Relaxed; // keep import used in all cfgs
    if parts.is_empty() {
        "Settings changed".to_owned()
    } else {
        parts.join("; ")
    }
}

/// Local date+time for a change-log timestamp (F3 display). Falls back
/// to the raw epoch-ms when conversion fails.
fn format_unix_ms(ms: i64) -> String {
    let seconds = ms.div_euclid(1000);
    match time::OffsetDateTime::from_unix_timestamp(seconds) {
        Ok(dt) => {
            let shifted = match time::UtcOffset::local_offset_at(dt) {
                Ok(offset) => dt.to_offset(offset),
                Err(_) => dt,
            };
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}",
                shifted.year(),
                u8::from(shifted.month()),
                shifted.day(),
                shifted.hour(),
                shifted.minute()
            )
        }
        Err(_) => ms.to_string(),
    }
}

/// A quiet explanatory note: a hairline rule at the left, no icon container.
fn note(ui: &mut Ui, p: &Palette, text: &str) {
    let width = ui.available_width();
    let text_w = (width - 16.0).max(80.0);
    let galley = ui
        .painter()
        .layout(text.to_owned(), theme::font(12.0), p.text_secondary, text_w);
    let height = galley.size().y.max(16.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    ui.painter().rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + 1.0),
            Vec2::new(2.0, height - 2.0),
        ),
        CornerRadius::same(1),
        p.border_strong,
    );
    ui.painter().galley(
        Pos2::new(rect.left() + 14.0, rect.top()),
        galley,
        p.text_secondary,
    );
}

fn section_header(ui: &mut Ui, p: &Palette, title: &str, subtitle: &str) {
    let width = ui.available_width();
    paragraph(ui, title, theme::semibold(26.0), p.text_primary, width);
    ui.add_space(6.0);
    paragraph(ui, subtitle, theme::font(13.0), p.text_secondary, width);
    ui.add_space(24.0);
}

/// One settings row: label and helper text on the left, a control on the right.
fn setting_row(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    caption: &str,
    control_w: f32,
    add_control: impl FnOnce(&mut Ui),
) {
    let full = ui.available_width();
    let text_w = (full - control_w - 20.0).max(120.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(Vec2::new(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(text_w);
            paragraph(ui, title, theme::medium(13.0), p.text_primary, text_w);
            ui.add_space(3.0);
            paragraph(ui, caption, theme::font(12.0), p.text_secondary, text_w);
        });
        ui.add_space(20.0);
        ui.allocate_ui_with_layout(
            Vec2::new(control_w, 22.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                add_control(ui);
            },
        );
    });
}

/// Toggle settings row. Returns true when the value changed.
fn toggle_row(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    caption: &str,
    value: &mut bool,
    enabled: bool,
) -> bool {
    let mut changed = false;
    setting_row(ui, p, title, caption, 38.0, |ui| {
        if widgets::toggle(ui, p, value, enabled, title).clicked() {
            changed = true;
        }
    });
    changed
}

fn row_separator(ui: &mut Ui, p: &Palette) {
    ui.add_space(14.0);
    hairline(ui, p);
    ui.add_space(14.0);
}

fn centered_buttons(
    ui: &mut Ui,
    p: &Palette,
    buttons: &[(&str, ButtonKind, &'static str)],
) -> Option<&'static str> {
    let mut clicked = None;
    let gap = 10.0;
    let width = ui.available_width();
    let widths: Vec<f32> = buttons
        .iter()
        .map(|(label, _, _)| button_width(ui.painter(), label, None))
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + gap * (buttons.len().saturating_sub(1)) as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let pad = ((width - total) / 2.0).max(0.0);
        if pad > 0.0 {
            ui.add_space(pad);
        }
        for (label, kind, id) in buttons {
            if button(ui, p, label, None, *kind).clicked() {
                clicked = Some(*id);
            }
        }
    });
    clicked
}

fn option_row<T: PartialEq + Copy>(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    caption: &str,
    value: T,
    selected: &mut T,
) -> bool {
    let width = ui.available_width();
    let cap_w = (width - 48.0).max(100.0);
    let cap_galley = ui.painter().layout(
        caption.to_owned(),
        theme::font(12.0),
        p.text_secondary,
        cap_w,
    );
    let height = 34.0 + cap_galley.size().y + 10.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let is_selected = *selected == value;
    let hover = ui
        .ctx()
        .animate_bool(resp.id.with("hover"), resp.hovered() && !is_selected);
    if is_selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.elevated);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, p.border),
            StrokeKind::Inside,
        );
    } else if hover > 0.01 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(8),
            alpha(p.hover, (hover * 255.0) as u8),
        );
    }
    let radio_center = Pos2::new(rect.left() + 18.0, rect.top() + 19.0);
    ui.painter().circle_stroke(
        radio_center,
        7.5,
        Stroke::new(
            1.5,
            if is_selected {
                p.text_primary
            } else {
                p.border_strong
            },
        ),
    );
    if is_selected {
        ui.painter()
            .circle_filled(radio_center, 3.5, p.text_primary);
    }
    ui.painter().text(
        Pos2::new(rect.left() + 36.0, rect.top() + 19.0),
        Align2::LEFT_CENTER,
        title,
        theme::medium(13.0),
        p.text_primary,
    );
    ui.painter().galley(
        Pos2::new(rect.left() + 36.0, rect.top() + 33.0),
        cap_galley,
        p.text_secondary,
    );
    if resp.clicked() && !is_selected {
        *selected = value;
        true
    } else {
        false
    }
}

impl TesseraApp {
    // ----------------------------------------------------------------------
    // Content dispatch
    // ----------------------------------------------------------------------

    /// F7 error page: headline + plain-language cause + failed URL +
    /// detail + Retry. The CEF child is hidden while errored
    /// (`error_suspended`), so egui owns this rect.
    fn error_page(
        &mut self,
        ui: &mut Ui,
        rect: egui::Rect,
        failure: &crate::engine::cef::LoadFailure,
    ) {
        let p = self.palette.clone();
        let ctx = ui.ctx().clone();
        let col_w = 520.0_f32.min(rect.width() - 48.0).max(260.0);
        let mut retry = false;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(rect);
                ui.add_space(((rect.height() - 220.0).max(40.0)) / 2.0);
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        Layout::top_down(Align::Center),
                        |ui| {
                            ui.set_width(col_w);
                            paragraph_centered(
                                ui,
                                failure.headline(),
                                theme::semibold(22.0),
                                p.text_primary,
                                col_w,
                            );
                            ui.add_space(10.0);
                            paragraph_centered(
                                ui,
                                &failure.explanation(),
                                theme::font(13.5),
                                p.text_secondary,
                                col_w,
                            );
                            let url = failure.url();
                            if !url.is_empty() {
                                ui.add_space(14.0);
                                paragraph_centered(
                                    ui,
                                    url,
                                    theme::mono(12.0),
                                    p.text_secondary,
                                    col_w,
                                );
                            }
                            let detail = failure.detail();
                            if !detail.is_empty() {
                                ui.add_space(6.0);
                                paragraph_centered(
                                    ui,
                                    detail,
                                    theme::font(11.5),
                                    p.text_disabled,
                                    col_w,
                                );
                            }
                            ui.add_space(20.0);
                            ui.horizontal_centered(|ui| {
                                if button(ui, &p, "Retry", None, ButtonKind::Primary).clicked() {
                                    retry = true;
                                }
                            });
                        },
                    );
                });
            },
        );
        if retry {
            self.active_failure = None;
            self.reload_active(&ctx);
        }
    }

    pub(super) fn content_ui(&mut self, ui: &mut Ui) {
        // Commands earlier in this frame (omnibox submit, tab switch, back or
        // forward) may have changed the active tab or URL; reconcile before
        // painting so the web content matches the shell right away.
        // Split panes subdivide the content rect; the focused pane is
        // then reconciled with the standard single-active path.
        let content_rect = ui.max_rect();
        self.last_content_rect = Some(content_rect);
        self.last_pixels_per_point = ui.ctx().pixels_per_point();
        self.reconcile_engine_rect(Some(content_rect), self.last_pixels_per_point);
        let active_url = self.session.active_url().to_owned();
        let Some(page) = parse_tessera_url(&active_url) else {
            // Any non-`tessera://` URL is a web page rendered by CEF.
            let content_rect = ui.max_rect();
            // F7: typed failure → shell error page. The engine hides
            // the child while error_suspended, so egui owns the rect.
            if let Some(failure) = self.active_failure.clone() {
                self.error_page(ui, content_rect, &failure);
                return;
            }
            self.engine.paint_active_content(ui, content_rect);
            // R4b: divider drag + pane click-to-focus.
            if self.session.split.is_some() {
                self.split_interactions(ui, content_rect);
            }
            return;
        };
        let full = ui.max_rect();
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(full)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(full);
                match page {
                    InternalPage::NewTab => self.newtab_page(ui),
                    InternalPage::Settings => self.settings_page(ui),
                    InternalPage::Engine => self.engine_page(ui),
                    InternalPage::EnginePending(request) => self.pending_page(ui, &request),
                    InternalPage::Bookmarks => self.bookmarks_page(ui),
                    InternalPage::History => self.history_page(ui),
                    InternalPage::Downloads => self.downloads_page(ui),
                }
            },
        );
    }

    // ----------------------------------------------------------------------
    // New tab page
    // ----------------------------------------------------------------------

    fn newtab_page(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let ctx = ui.ctx().clone();
        let full_w = ui.available_width();
        let col_w = (full_w - 96.0)
            .clamp(300.0, 600.0)
            .min((full_w - 32.0).max(240.0));

        ScrollArea::vertical()
            .id_salt("tessera_newtab_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(132.0);
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(col_w);

                            // The date is the one thing that is always true on a
                            // start page; there is no greeting and no dashboard.
                            let now = time::OffsetDateTime::now_local()
                                .unwrap_or_else(|_| time::OffsetDateTime::now_utc());
                            let date_line =
                                format!("{} {} {}", now.weekday(), now.day(), now.month());
                            paragraph_centered(
                                ui,
                                &date_line,
                                theme::font(13.0),
                                p.text_secondary,
                                col_w,
                            );
                            ui.add_space(20.0);

                            self.newtab_search_field(ui, col_w);
                            ui.add_space(18.0);

                            self.newtab_space_links(ui, &p, col_w);
                            ui.add_space(220.0);

                            self.newtab_footer(ui, &p, &ctx, col_w);
                        },
                    );
                });
                ui.add_space(48.0);
            });
    }

    fn newtab_search_field(&mut self, ui: &mut Ui, width: f32) {
        let p = self.palette.clone();
        let ctx = ui.ctx().clone();
        let height = 48.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let radius = 10u8;
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius), p.surface);
        widgets::paint_icon(
            ui,
            Icon::Search,
            Pos2::new(rect.left() + 18.0, rect.center().y),
            18.0,
            p.text_secondary,
            1.6,
        );

        let text_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 44.0, rect.top() + 8.0),
            Vec2::new((rect.width() - 44.0 - 16.0).max(80.0), rect.height() - 16.0),
        );

        let mut submitted = false;
        let mut focused = false;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(text_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                let out = egui::TextEdit::singleline(&mut self.newtab_query)
                    .id(egui::Id::unique("tessera_newtab_search"))
                    .hint_text("Search or enter address")
                    .font(theme::font(14.5))
                    .text_color(p.text_primary)
                    .background_color(Color32::TRANSPARENT)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .desired_width(text_rect.width())
                    .show(ui);
                focused = out.response.has_focus();
                if out.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submitted = true;
                }
            },
        );

        let border = if focused {
            p.text_secondary
        } else if ui.rect_contains_pointer(rect) {
            p.border_strong
        } else {
            p.border
        };
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(radius),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );

        if submitted {
            let query = self.newtab_query.trim().to_owned();
            if !query.is_empty() {
                self.newtab_query.clear();
                self.navigate_input(&ctx, &query);
            }
        }
    }

    /// The three Spaces as quiet text links: no cards, no dots, no icons.
    fn newtab_space_links(&mut self, ui: &mut Ui, p: &Palette, width: f32) {
        let spaces = self.session.spaces.clone();
        let active = self.session.active_space;
        let font_active = theme::medium(12.5);
        let font_idle = theme::font(12.5);
        let gap = 24.0;
        let widths: Vec<f32> = spaces
            .iter()
            .map(|space| {
                ui.painter()
                    .layout_no_wrap(space.name.clone(), font_idle.clone(), p.text_primary)
                    .size()
                    .x
            })
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + gap * spaces.len().saturating_sub(1) as f32;
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::hover());
        let mut x = row.center().x - total / 2.0;
        let mut open_index: Option<usize> = None;

        for (index, (space, w)) in spaces.iter().zip(widths.iter()).enumerate() {
            let is_active = index == active;
            let hit = Rect::from_min_size(
                Pos2::new(x - 6.0, row.top()),
                Vec2::new(w + 12.0, row.height()),
            );
            let resp = ui
                .interact(
                    hit,
                    ui.scope_id().with(("newtab_space", index)),
                    Sense::click(),
                )
                .on_hover_text(format!("Open {} with a new tab", space.name))
                .on_hover_cursor(CursorIcon::PointingHand);
            let hover = ui.ctx().animate_bool(resp.id.with("hover"), resp.hovered());
            let color = if is_active {
                p.text_primary
            } else {
                theme::mix(p.text_secondary, p.text_primary, hover)
            };
            let font = if is_active || resp.hovered() {
                font_active.clone()
            } else {
                font_idle.clone()
            };
            ui.painter().text(
                Pos2::new(x, row.center().y),
                Align2::LEFT_CENTER,
                &space.name,
                font,
                color,
            );
            if resp.clicked() {
                open_index = Some(index);
            }
            x += w + gap;
        }

        if let Some(index) = open_index {
            self.open_space(index);
        }
    }

    fn newtab_footer(&mut self, ui: &mut Ui, p: &Palette, _ctx: &egui::Context, width: f32) {
        let text = format!(
            "{} {} attached — early preview; pages use a native child window",
            self.engine.display_name(),
            self.engine.display_version()
        );
        let link = "Engine details";
        let tg = ui
            .painter()
            .layout_no_wrap(text, theme::font(12.0), p.text_disabled);
        let lg =
            ui.painter()
                .layout_no_wrap(link.to_owned(), theme::medium(12.0), p.text_secondary);
        let gap = 16.0;
        let total = tg.size().x + gap + lg.size().x;
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::hover());
        let start = (row.center().x - total / 2.0).max(row.left());
        ui.painter().galley(
            Pos2::new(start, row.center().y - tg.size().y / 2.0),
            tg.clone(),
            p.text_disabled,
        );
        let text_w = tg.size().x;
        let link_x = start + text_w + gap;
        let link_rect = Rect::from_min_size(
            Pos2::new(link_x - 4.0, row.center().y - lg.size().y / 2.0 - 4.0),
            Vec2::new(lg.size().x + 8.0, lg.size().y + 8.0),
        );
        let link_resp = ui
            .interact(
                link_rect,
                ui.scope_id().with("newtab_engine_details"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let link_color = if link_resp.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };
        ui.painter().text(
            Pos2::new(link_x, row.center().y),
            Align2::LEFT_CENTER,
            link,
            theme::medium(12.0),
            link_color,
        );
        if link_resp.clicked() {
            self.open_internal_page(ENGINE_URL);
        }
    }

    // ----------------------------------------------------------------------
    // Settings page
    // ----------------------------------------------------------------------

    fn settings_page(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        let nav_w = 204.0_f32.min(full.width() * 0.32);
        let nav_rect = Rect::from_min_max(full.min, Pos2::new(full.left() + nav_w, full.bottom()));
        let body_rect = Rect::from_min_max(Pos2::new(nav_rect.right() + 1.0, full.top()), full.max);

        ui.painter()
            .vline(nav_rect.right(), full.y_range(), Stroke::new(1.0, p.border));

        let before = self.settings.clone();
        let mut changed_section: Option<SettingsSection> = None;
        let current_section = self.settings_section;

        ui.scope_builder(
            UiBuilder::new()
                .max_rect(nav_rect.shrink2(Vec2::new(12.0, 22.0)))
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                let width = ui.available_width();
                paragraph(ui, "Settings", theme::semibold(18.0), p.text_primary, width);
                ui.add_space(18.0);
                for (section, label, icon) in SettingsSection::ALL {
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
                    let active = section == current_section;
                    let hover = ui
                        .ctx()
                        .animate_bool(resp.id.with("hover"), resp.hovered() && !active);
                    let radius = CornerRadius::same(7);
                    if active {
                        ui.painter().rect_filled(rect, radius, p.elevated);
                    } else if hover > 0.01 {
                        ui.painter().rect_filled(
                            rect,
                            radius,
                            alpha(p.hover, (hover * 255.0) as u8),
                        );
                    }
                    let color = if active {
                        p.text_primary
                    } else {
                        theme::mix(p.text_secondary, p.text_primary, hover)
                    };
                    widgets::paint_icon(
                        ui,
                        icon,
                        Pos2::new(rect.left() + 16.0, rect.center().y),
                        18.0,
                        color,
                        1.6,
                    );
                    ui.painter().text(
                        Pos2::new(rect.left() + 38.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        if active {
                            theme::medium(13.0)
                        } else {
                            theme::font(13.0)
                        },
                        color,
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() && !active {
                        changed_section = Some(section);
                    }
                    ui.add_space(2.0);
                }
            },
        );

        if let Some(section) = changed_section {
            self.settings_section = section;
        }

        let mut reset_clicked = false;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(body_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ScrollArea::vertical()
                    .id_salt("tessera_settings_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(32.0);
                        let avail = ui.available_width();
                        let content_w = (avail - 64.0)
                            .clamp(340.0, 640.0)
                            .min((avail - 32.0).max(220.0));
                        ui.with_layout(Layout::top_down(Align::Center), |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(content_w, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(content_w);
                                    self.settings_section_body(ui, &p);
                                    ui.add_space(24.0);
                                    hairline(ui, &p);
                                    ui.add_space(16.0);
                                    ui.horizontal(|ui| {
                                        if button(
                                            ui,
                                            &p,
                                            "Reset to defaults",
                                            None,
                                            ButtonKind::Secondary,
                                        )
                                        .clicked()
                                        {
                                            reset_clicked = true;
                                        }
                                        ui.add_space(12.0);
                                        let (state_color, state_text) = match self.save_state {
                                            SaveState::Idle => (
                                                p.text_disabled,
                                                "Changes are saved as you make them.".to_owned(),
                                            ),
                                            SaveState::Saved => (
                                                p.text_secondary,
                                                format!("Saved to {}", self.settings_path_display),
                                            ),
                                            SaveState::Error => (
                                                p.text_primary,
                                                format!(
                                                    "Not saved: {}",
                                                    self.save_error.clone().unwrap_or_else(|| {
                                                        "Could not save settings.".to_owned()
                                                    })
                                                ),
                                            ),
                                        };
                                        let status_w = ui.available_width().max(120.0);
                                        paragraph(
                                            ui,
                                            &state_text,
                                            theme::font(11.5),
                                            state_color,
                                            status_w,
                                        );
                                    });
                                    ui.add_space(28.0);
                                },
                            );
                        });
                    });
            },
        );

        if reset_clicked {
            self.reset_settings(&ctx);
        } else if self.settings != before {
            let summary = summarize_settings_diff(&before, &self.settings);
            self.settings_changed_logged(&ctx, &summary, "user");
        }
    }

    /// F4: preset picker + settings search + export/import preview.
    /// Rendered at the top of the Appearance section; applies only
    /// through the single logged write path.
    fn settings_preset_search(&mut self, ui: &mut Ui, p: &Palette) {
        use crate::core::settings::Preset;
        group(ui, p, |ui| {
            paragraph(
                ui,
                "Preset",
                theme::medium(13.0),
                p.text_primary,
                ui.available_width(),
            );
            ui.add_space(4.0);
            paragraph(
                ui,
                "Simple, Standard or Everything are named states over the same settings. Security-sensitive features stay off in every preset.",
                theme::font(12.0),
                p.text_secondary,
                ui.available_width(),
            );
            ui.add_space(8.0);
            let mut selected =
                crate::core::settings::preset_matching(&self.settings).unwrap_or(Preset::Standard);
            let before_custom = selected;
            let options: Vec<(Preset, &'static str)> = Preset::all()
                .iter()
                .map(|preset| (*preset, preset.name()))
                .collect();
            if widgets::segmented(ui, p, &options, &mut selected, true) {
                let _ = before_custom;
                let ctx = ui.ctx().clone();
                self.apply_preset(&ctx, selected);
            }
        });
        ui.add_space(12.0);
        group(ui, p, |ui| {
            paragraph(
                ui,
                "Search settings",
                theme::medium(13.0),
                p.text_primary,
                ui.available_width(),
            );
            ui.add_space(6.0);
            let mut query = self.settings_search.clone();
            let response = ui.add(
                egui::TextEdit::singleline(&mut query)
                    .id(egui::Id::unique("tessera_settings_search"))
                    .desired_width(ui.available_width().min(420.0))
                    .hint_text("Search by name, e.g. cookies"),
            );
            if response.changed() {
                self.settings_search = query.clone();
            }
            if !query.trim().is_empty() {
                ui.add_space(8.0);
                for (id, name, class) in crate::core::settings::search_features(&query) {
                    paragraph(
                        ui,
                        &format!("{name}  ·  {}  ·  {class:?}", id),
                        theme::font(11.5),
                        p.text_secondary,
                        ui.available_width(),
                    );
                    ui.add_space(2.0);
                }
            }
        });
        ui.add_space(12.0);
        group(ui, p, |ui| {
            paragraph(
                ui,
                "Export / import",
                theme::medium(13.0),
                p.text_primary,
                ui.available_width(),
            );
            ui.add_space(4.0);
            paragraph(
                ui,
                "Export writes a JSON copy of your settings (no secrets are stored in settings). Import previews the changes before applying anything.",
                theme::font(12.0),
                p.text_secondary,
                ui.available_width(),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if button(ui, p, "Export settings", None, ButtonKind::Secondary).clicked() {
                    match self.settings.export_json() {
                        Ok(json) => {
                            ui.ctx().copy_text(json);
                            self.show_toast(
                                ui.ctx(),
                                "Settings JSON copied to clipboard",
                                ToastKind::Info,
                            );
                        }
                        Err(err) => self.show_toast(
                            ui.ctx(),
                            format!("Export failed: {err}"),
                            ToastKind::Error,
                        ),
                    }
                }
                ui.add_space(12.0);
                if button(ui, p, "Import settings JSON", None, ButtonKind::Secondary).clicked() {
                    // Paste target below (Ctrl+V into the multiline
                    // field): keeps the flow explicit and previewable.
                    self.import_clipboard_pending = true;
                }
                if self.import_clipboard_pending {
                    ui.add_space(6.0);
                    paragraph(
                        ui,
                        "Paste settings JSON here, then Preview:",
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                    let mut draft = self.import_draft.clone();
                    if ui
                        .add(egui::TextEdit::multiline(&mut draft).desired_rows(4))
                        .changed()
                    {
                        self.import_draft = draft.clone();
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if button(ui, p, "Preview import", None, ButtonKind::Primary).clicked() {
                            match crate::core::settings::Settings::import_preview(
                                &self.import_draft,
                                &self.settings,
                            ) {
                                Ok((imported, summary)) => {
                                    self.import_pending = Some(imported);
                                    self.import_summary = summary;
                                }
                                Err(err) => self.show_toast(
                                    ui.ctx(),
                                    format!("Import preview failed: {err}"),
                                    ToastKind::Error,
                                ),
                            }
                        }
                        if button(ui, p, "Cancel", None, ButtonKind::Secondary).clicked() {
                            self.import_clipboard_pending = false;
                            self.import_pending = None;
                            self.import_summary.clear();
                        }
                    });
                    if let Some(imported) = &self.import_pending {
                        ui.add_space(6.0);
                        paragraph(
                            ui,
                            &format!("Preview: {}", self.import_summary),
                            theme::font(12.0),
                            p.text_secondary,
                            ui.available_width(),
                        );
                        ui.add_space(6.0);
                        let imported = imported.clone();
                        if button(ui, p, "Apply import", None, ButtonKind::Primary).clicked() {
                            let summary = self.import_summary.clone();
                            self.settings = imported;
                            self.import_clipboard_pending = false;
                            self.import_pending = None;
                            let ctx = ui.ctx().clone();
                            self.settings_changed_logged(
                                &ctx,
                                &format!("Import: {summary}"),
                                "import",
                            );
                            self.import_summary.clear();
                        }
                    }
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for section in ["appearance", "performance", "privacy"] {
                    if button(
                        ui,
                        p,
                        &format!("Reset {section}"),
                        None,
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.reset_section(&ctx, section);
                    }
                    ui.add_space(8.0);
                }
            });
        });
    }

    fn settings_section_body(&mut self, ui: &mut Ui, p: &Palette) {
        match self.settings_section {
            SettingsSection::Appearance => {
                // F4: presets + search live at the top of every section
                // (rendered once per frame via the Appearance arm).
                self.settings_preset_search(ui, p);
                ui.add_space(16.0);
                // F20: externalised strings (English fallback).
                let strings =
                    crate::core::i18n::Language::from_code(&self.settings.appearance.language)
                        .strings();
                section_header(
                    ui,
                    p,
                    &strings.t("appearance.title"),
                    &strings.t("appearance.subtitle"),
                );
                group(ui, p, |ui| {
                    setting_row(
                        ui,
                        p,
                        &strings.t("appearance.density"),
                        &strings.t("appearance.density.help"),
                        196.0,
                        |ui| {
                            widgets::segmented(
                                ui,
                                p,
                                &[
                                    (Density::Comfortable, "Comfortable"),
                                    (Density::Compact, "Compact"),
                                ],
                                &mut self.settings.appearance.density,
                                true,
                            );
                        },
                    );
                });
                ui.add_space(12.0);
                group(ui, p, |ui| {
                    toggle_row(
                        ui,
                        p,
                        &strings.t("appearance.reduce_motion"),
                        &strings.t("appearance.reduce_motion.help"),
                        &mut self.settings.appearance.reduce_motion,
                        true,
                    );
                    row_separator(ui, p);
                    setting_row(
                        ui,
                        p,
                        "Interface zoom",
                        "Scales the whole shell (menus, tabs, settings). Page zoom stays per-tab with Ctrl + / −.",
                        196.0,
                        |ui| {
                            widgets::segmented(
                                ui,
                                p,
                                &[
                                    (0.8_f32, "80%"),
                                    (0.9_f32, "90%"),
                                    (1.0_f32, "100%"),
                                    (1.1_f32, "110%"),
                                    (1.25_f32, "125%"),
                                    (1.5_f32, "150%"),
                                    (2.0_f32, "200%"),
                                ],
                                &mut self.settings.appearance.ui_zoom,
                                true,
                            );
                        },
                    );
                });
                ui.add_space(12.0);
                // F20: language picker (data-only; unknown codes = en).
                group(ui, p, |ui| {
                    setting_row(
                        ui,
                        p,
                        &strings.t("settings.language"),
                        "Shell language. More translations load as data files; untranslated strings stay in English.",
                        196.0,
                        |ui| {
                            let mut picked: Option<String> = None;
                            ui.horizontal(|ui| {
                                for lang in crate::core::i18n::Language::ALL {
                                    let label = lang.display_name();
                                    if button(
                                        ui,
                                        p,
                                        label,
                                        None,
                                        if self.settings.appearance.language == lang.code() {
                                            ButtonKind::Primary
                                        } else {
                                            ButtonKind::Secondary
                                        },
                                    )
                                    .clicked()
                                    {
                                        picked = Some(lang.code().to_owned());
                                    }
                                }
                            });
                            if let Some(code) = picked {
                                self.settings.appearance.language = code;
                                self.settings_changed_logged(
                                    ui.ctx(),
                                    "appearance.language changed",
                                    "settings-ui",
                                );
                            }
                        },
                    );
                });
            }
            SettingsSection::Performance => {
                section_header(
                    ui,
                    p,
                    "Performance",
                    "Memory is a first-class design goal. These preferences record the policy for future tab management.",
                );
                group(ui, p, |ui| {
                    paragraph(
                        ui,
                        "Memory saver",
                        theme::medium(13.0),
                        p.text_primary,
                        ui.available_width(),
                    );
                    ui.add_space(3.0);
                    paragraph(
                        ui,
                        "How eagerly Tessera will rest background tabs once memory saver is implemented.",
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                    ui.add_space(10.0);
                    option_row(
                        ui,
                        p,
                        "Relaxed",
                        "Keeps more tabs fully active. Best on machines with plenty of memory.",
                        MemorySaverMode::Relaxed,
                        &mut self.settings.performance.memory_saver,
                    );
                    ui.add_space(2.0);
                    option_row(
                        ui,
                        p,
                        "Balanced",
                        "Sleeps background tabs after inactivity while protecting active work.",
                        MemorySaverMode::Balanced,
                        &mut self.settings.performance.memory_saver,
                    );
                    ui.add_space(2.0);
                    option_row(
                        ui,
                        p,
                        "Aggressive",
                        "Sleeps background tabs sooner and reclaims more memory.",
                        MemorySaverMode::Aggressive,
                        &mut self.settings.performance.memory_saver,
                    );
                });
                ui.add_space(12.0);
                note(
                    ui,
                    p,
                    "Saved now. Automatic tab sleeping is not implemented yet; no tab is suspended.",
                );
                ui.add_space(16.0);
                group(ui, p, |ui| {
                    let mut always_on = true;
                    toggle_row(
                        ui,
                        p,
                        "Protect active tabs",
                        "Always on. Tabs you are using, or that are playing audio, will not sleep.",
                        &mut always_on,
                        false,
                    );
                    row_separator(ui, p);
                    toggle_row(
                        ui,
                        p,
                        "Never sleep pinned tabs",
                        "Pinned tabs stay awake even in Aggressive mode.",
                        &mut self.settings.performance.never_sleep_pinned,
                        true,
                    );
                });
                ui.add_space(12.0);
                note(
                    ui,
                    p,
                    "Memory saver preferences are stored, but they do not suspend or unload tabs yet.",
                );
            }
            SettingsSection::Privacy => {
                section_header(
                    ui,
                    p,
                    "Privacy & security",
                    "Private by default. Every switch below is enforced by the embedded engine.",
                );
                note(
                    ui,
                    p,
                    &format!(
                        "Web pages load through {}. Ads/trackers are filtered with a bundled EasyList snapshot, cross-site cookies are blocked, HTTP addresses upgrade to HTTPS, and fingerprinting signals are reduced.",
                        self.engine.display_name()
                    ),
                );
                ui.add_space(16.0);
                group(ui, p, |ui| {
                    toggle_row(
                        ui,
                        p,
                        "Block ads and trackers",
                        &format!(
                            "Stop known advertising and tracking requests before pages load them (bundled EasyList snapshot; cosmetic element-hiding filters are not applied). Blocked this session: {}",
                            self.engine.adblock_blocked_count()
                        ),
                        &mut self.settings.privacy.block_ads_trackers,
                        true,
                    );
                    row_separator(ui, p);
                    toggle_row(
                        ui,
                        p,
                        "Block third-party cookies",
                        "Cross-site cookies are neither saved nor sent. First-party cookies are untouched.",
                        &mut self.settings.privacy.block_third_party_cookies,
                        true,
                    );
                    row_separator(ui, p);
                    toggle_row(
                        ui,
                        p,
                        "HTTPS-first mode",
                        "Insecure (http://) page addresses are upgraded to HTTPS before loading.",
                        &mut self.settings.privacy.https_first,
                        true,
                    );
                    row_separator(ui, p);
                    toggle_row(
                        ui,
                        p,
                        "Block fingerprinting",
                        "Reduce the signals pages can use to recognise your device (hardware, language and canvas-readout entropy). Reduction, not invisibility.",
                        &mut self.settings.privacy.block_fingerprinting,
                        true,
                    );
                    row_separator(ui, p);
                    toggle_row(
                        ui,
                        p,
                        "Keep crash dumps locally",
                        "Owner decision S8: crash reports are local-only. There is no upload server and nothing is sent; dumps stay on this machine.",
                        &mut self.settings.privacy.crash_reporting,
                        true,
                    );
                    row_separator(ui, p);
                    setting_row(
                        ui,
                        p,
                        "History retention",
                        "Visits older than this window are removed when the setting changes and at startup.",
                        196.0,
                        |ui| {
                            widgets::segmented(
                                ui,
                                p,
                                &[
                                    (
                                        crate::core::settings::HistoryRetention::Days7,
                                        "7 days",
                                    ),
                                    (
                                        crate::core::settings::HistoryRetention::Days30,
                                        "30 days",
                                    ),
                                    (
                                        crate::core::settings::HistoryRetention::Days90,
                                        "90 days",
                                    ),
                                    (
                                        crate::core::settings::HistoryRetention::KeepAll,
                                        "Keep all",
                                    ),
                                ],
                                &mut self.settings.privacy.history_retention,
                                true,
                            );
                        },
                    );
                });
                ui.add_space(16.0);
                // S5: complete network-activity inventory. Every row
                // names its endpoint class; unbuilt classes say so.
                group(ui, p, |ui| {
                    paragraph(
                        ui,
                        "Network activity",
                        theme::medium(13.0),
                        p.text_primary,
                        ui.available_width(),
                    );
                    ui.add_space(4.0);
                    paragraph(
                        ui,
                        "Everything Tessera can send, and where it goes. Nothing here is hidden: rows marked “Not wired yet” send nothing today.",
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                    ui.add_space(8.0);
                    for endpoint in crate::core::network::NETWORK_ENDPOINTS {
                        let state_label = match endpoint.state {
                            crate::core::network::EndpointState::Live => "Active",
                            crate::core::network::EndpointState::NotImplemented => "Not wired yet",
                            crate::core::network::EndpointState::LocalOnly => "Local only",
                        };
                        paragraph(
                            ui,
                            &format!(
                                "{} — {} · {} · {} · sends: {}",
                                endpoint.title,
                                state_label,
                                endpoint.target,
                                endpoint.cadence,
                                endpoint.payload
                            ),
                            theme::font(12.0),
                            p.text_primary,
                            ui.available_width(),
                        );
                        ui.add_space(2.0);
                    }
                });
                ui.add_space(16.0);
                group(ui, p, |ui| {
                    paragraph(
                        ui,
                        "Local data",
                        theme::medium(13.0),
                        p.text_primary,
                        ui.available_width(),
                    );
                    ui.add_space(4.0);
                    paragraph(
                        ui,
                        &format!(
                            "Settings live in a single JSON file in your Windows profile. Tessera sends no telemetry and creates no account; web pages are fetched by {}'s network stack.",
                            self.engine.display_name()
                        ),
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                    ui.add_space(10.0);
                    let path = self.settings_path_display.clone();
                    inset_mono(ui, p, &path);
                });
                ui.add_space(16.0);
                // G2 disclosure (D2): open codecs only; H.264/AAC decode
                // unverified in the pinned CEF build; no Widevine.
                group(ui, p, |ui| {
                    paragraph(
                        ui,
                        "Media codecs",
                        theme::medium(13.0),
                        p.text_primary,
                        ui.available_width(),
                    );
                    ui.add_space(4.0);
                    paragraph(
                        ui,
                        "Tessera ships open codecs only (VP9, AV1, Opus, WebM as the bundled CEF build provides) and does not build Chromium itself. H.264/AAC decoder remnants exist in the pinned CEF binary, but live decode is unverified — treat H.264/AAC playback as unsupported. There is no Widevine DRM, so protected streaming (Netflix/Disney+/Prime class) will not play.",
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                });
                ui.add_space(16.0);
                // R6 step 10: per-site controls + vault/clear actions.
                group(ui, p, |ui| {
                    paragraph(
                        ui,
                        "Saved sign-ins and site data",
                        theme::medium(13.0),
                        p.text_primary,
                        ui.available_width(),
                    );
                    ui.add_space(4.0);
                    let saved = self
                        .profile
                        .as_ref()
                        .and_then(|store| store.list_credentials().ok())
                        .unwrap_or_default();
                    if saved.is_empty() {
                        paragraph(
                            ui,
                            "No saved sign-ins yet. Credentials you save are sealed for this Windows account and only fill at their exact site.",
                            theme::font(12.0),
                            p.text_secondary,
                            ui.available_width(),
                        );
                    } else {
                        for (origin, username) in &saved {
                            let label = if username.is_empty() {
                                origin.clone()
                            } else {
                                format!("{origin} — {username}")
                            };
                            ui.horizontal(|ui| {
                                paragraph(ui, &label, theme::font(12.5), p.text_primary, 320.0);
                                if button(ui, p, "Remove", None, ButtonKind::Secondary).clicked() {
                                    if let Some(store) = &mut self.profile {
                                        let _ = store.delete_credential(origin, username);
                                    }
                                    self.permission_decisions.retain(|key, _| key.0 != *origin);
                                    self.show_toast(
                                        ui.ctx(),
                                        format!("Removed saved sign-in for {origin}"),
                                        ToastKind::Info,
                                    );
                                }
                            });
                            ui.add_space(4.0);
                        }
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if button(ui, p, "Clear saved sign-ins", None, ButtonKind::Secondary)
                            .clicked()
                        {
                            if let Some(store) = &mut self.profile {
                                if let Ok(count) = store.clear_credentials() {
                                    self.show_toast(
                                        ui.ctx(),
                                        format!("Cleared {count} saved sign-in(s)"),
                                        ToastKind::Info,
                                    );
                                }
                            }
                        }
                        ui.add_space(12.0);
                        if button(ui, p, "Clear this site's data", None, ButtonKind::Secondary)
                            .clicked()
                        {
                            let url = self.session.active_url().to_owned();
                            if let Some(origin) = crate::core::vault::origin_of(&url) {
                                self.clear_site_data(&origin);
                                self.show_toast(
                                    ui.ctx(),
                                    format!("Cleared saved data for {origin}"),
                                    ToastKind::Info,
                                );
                            } else {
                                self.show_toast(
                                    ui.ctx(),
                                    "Open a web page first, then clear its saved data.",
                                    ToastKind::Warning,
                                );
                            }
                        }
                    });
                    // F9 CSV export/import: export needs Hello consent
                    // (plaintext clipboard — warned); import seals
                    // each row for its exact origin, skipping bad rows.
                    ui.add_space(8.0);
                    paragraph(
                        ui,
                        "CSV import/export uses columns name,origin,username,password. Export decrypts to your clipboard — anyone with clipboard access can read it; import re-seals every row. F23: there is no extension runtime, so Bitwarden/1Password browser extensions cannot run in Tessera — import their CSV exports instead (Chrome, Edge, Firefox, Bitwarden and 1Password formats are detected automatically).",
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if button(ui, p, "Export sign-ins (CSV)", None, ButtonKind::Secondary)
                            .clicked()
                            && !saved.is_empty()
                        {
                                if !crate::core::vault::platform::hello_consent() {
                                    self.show_toast(
                                        ui.ctx(),
                                        "Export denied (verification failed).",
                                        ToastKind::Warning,
                                    );
                                } else if let Some(store) = &self.profile {
                                    let mut records = Vec::new();
                                    for (origin, username) in &saved {
                                        let blob = store
                                            .load_credential(origin, username)
                                            .ok()
                                            .flatten();
                                        let Some(blob) = blob else { continue };
                                        let Ok(sealed) =
                                            crate::core::vault::SealedSecret::from_blob(&blob)
                                        else {
                                            continue;
                                        };
                                        let Ok(plaintext) =
                                            crate::core::vault::unseal_secret(&sealed)
                                        else {
                                            continue;
                                        };
                                        let Ok(text) = String::from_utf8(plaintext) else {
                                            continue;
                                        };
                                        let Some((user, pass)) = text.split_once('\n') else {
                                            continue;
                                        };
                                        let _ = user;
                                        records.push(crate::core::csv::CredentialRecord {
                                            origin: origin.clone(),
                                            username: username.clone(),
                                            password: pass.to_owned(),
                                        });
                                    }
                                    let csv_text =
                                        crate::core::csv::render_records(&records);
                                    ui.ctx().copy_text(csv_text);
                                    self.show_toast(
                                        ui.ctx(),
                                        format!(
                                            "Exported {} sign-in(s) to clipboard as plaintext CSV — clear your clipboard when done.",
                                            records.len()
                                        ),
                                        ToastKind::Warning,
                                    );
                                }
                        }
                        ui.add_space(12.0);
                        if button(ui, p, "Import sign-ins (CSV)", None, ButtonKind::Secondary)
                            .clicked()
                        {
                            self.credential_import_pending = true;
                        }
                    });
                    if self.credential_import_pending {
                        ui.add_space(6.0);
                        paragraph(
                            ui,
                            "Paste CSV here (a header row is accepted and skipped):",
                            theme::font(12.0),
                            p.text_secondary,
                            ui.available_width(),
                        );
                        let mut draft = self.credential_import_draft.clone();
                        if ui
                            .add(egui::TextEdit::multiline(&mut draft).desired_rows(4))
                            .changed()
                        {
                            self.credential_import_draft = draft.clone();
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if button(ui, p, "Seal & save rows", None, ButtonKind::Primary)
                                .clicked()
                            {
                                match crate::core::csv::parse_records(
                                    &self.credential_import_draft,
                                ) {
                                    Ok(records) => {
                                        let mut saved_count = 0_usize;
                                        let mut skipped = 0_usize;
                                        if let Some(store) = &mut self.profile {
                                            for record in &records {
                                                let Some(origin) =
                                                    crate::core::vault::origin_of(
                                                        &record.origin,
                                                    )
                                                else {
                                                    skipped += 1;
                                                    continue;
                                                };
                                                let plaintext = format!(
                                                    "{}\n{}",
                                                    record.username, record.password
                                                );
                                                let Ok(sealed) =
                                                    crate::core::vault::seal_secret(
                                                        plaintext.as_bytes(),
                                                    )
                                                else {
                                                    skipped += 1;
                                                    continue;
                                                };
                                                if store
                                                    .save_credential(
                                                        &origin,
                                                        &record.username,
                                                        &sealed.to_blob(),
                                                        super::now_ms(),
                                                    )
                                                    .is_ok()
                                                {
                                                    saved_count += 1;
                                                } else {
                                                    skipped += 1;
                                                }
                                            }
                                        }
                                        self.credential_import_pending = false;
                                        self.show_toast(
                                            ui.ctx(),
                                            format!(
                                                "Imported {saved_count} sign-in(s); skipped {skipped} row(s)."
                                            ),
                                            ToastKind::Info,
                                        );
                                    }
                                    Err(err) => self.show_toast(
                                        ui.ctx(),
                                        format!("CSV import failed: {err}"),
                                        ToastKind::Error,
                                    ),
                                }
                            }
                            if button(ui, p, "Cancel", None, ButtonKind::Secondary).clicked() {
                                self.credential_import_pending = false;
                            }
                        });
                    }
                    ui.add_space(12.0);
                    // S6: detection-only default-browser status.
                    // Tessera never registers itself silently; the
                    // choice lives in Windows Settings.
                    paragraph(
                        ui,
                        if crate::core::protocol::is_default_browser() {
                            "Default browser: Tessera is your default browser for web links."
                        } else {
                            "Default browser: Tessera is not your default browser. To change this, open Windows Settings → Apps → Default apps and pick Tessera — Tessera never registers itself silently."
                        },
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                    paragraph(
                        ui,
                        "External links (mailto:, tel:, webcal:) always ask first and show the exact link plus the app that would open it.",
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                });
                ui.add_space(16.0);
                // F15: permissions source of truth — SQLite is
                // authoritative; this dashboard lists every stored
                // decision and revokes instantly (DB row + in-memory
                // cache). Default is ask-first; nothing is granted
                // without a prompt.
                group(ui, p, |ui| {
                    paragraph(
                        ui,
                        "Site permissions",
                        theme::medium(13.0),
                        p.text_primary,
                        ui.available_width(),
                    );
                    ui.add_space(4.0);
                    paragraph(
                        ui,
                        "Every camera, microphone, location, notification and other device decision Tessera has stored. Revoke takes effect immediately and removes the stored decision.",
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                    ui.add_space(8.0);
                    let rows = self
                        .profile
                        .as_ref()
                        .and_then(|store| store.list_permissions().ok())
                        .unwrap_or_default();
                    if rows.is_empty() {
                        paragraph(
                            ui,
                            "No stored permission decisions yet.",
                            theme::font(12.0),
                            p.text_disabled,
                            ui.available_width(),
                        );
                    } else {
                        let mut revoke: Option<(String, i64)> = None;
                        for row in &rows {
                            let kinds = if row.kind == 1 {
                                crate::engine::media_permission_names(
                                    row.granted_mask | row.denied_mask,
                                )
                            } else {
                                crate::engine::permission_names(row.granted_mask | row.denied_mask)
                            };
                            let expiry = if row.expires_at_ms > 0 {
                                format!(" · temporary until {}", format_unix_ms(row.expires_at_ms))
                            } else {
                                String::new()
                            };
                            let label = format!(
                                "{} — {} (kind {}) · granted {} · denied {}{}",
                                row.host,
                                if kinds.is_empty() {
                                    "device access".to_owned()
                                } else {
                                    kinds.join(", ")
                                },
                                row.kind,
                                row.granted_mask,
                                row.denied_mask,
                                expiry
                            );
                            ui.horizontal(|ui| {
                                paragraph(ui, &label, theme::font(12.0), p.text_primary, 430.0);
                                if button(ui, p, "Revoke", None, ButtonKind::Secondary).clicked() {
                                    revoke = Some((row.host.clone(), row.kind));
                                }
                            });
                            ui.add_space(4.0);
                        }
                        if let Some((host, kind)) = revoke {
                            if let Some(store) = &mut self.profile {
                                let _ = store.delete_permissions_for_host_kind(&host, kind);
                            }
                            // Instant, kind-scoped: drop cached decisions
                            // for this host+kind only (media flag maps
                            // kind 1, general prompts kind 0).
                            self.permission_decisions
                                .retain(|(origin, space_key, media, _), _| {
                                    !(*media == (kind == 1)
                                        && crate::core::permission_db_host(space_key, origin)
                                            == host)
                                });
                            self.show_toast(
                                ui.ctx(),
                                format!("Revoked permission decision for {host}"),
                                ToastKind::Info,
                            );
                        }
                    }
                    ui.add_space(6.0);
                    if button(
                        ui,
                        p,
                        "Export permissions (JSON)",
                        None,
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        match self
                            .profile
                            .as_ref()
                            .and_then(|store| store.export_permissions_json().ok())
                        {
                            Some(json) => {
                                let path =
                                    std::env::temp_dir().join("tessera-permissions-export.json");
                                match std::fs::write(&path, json) {
                                    Ok(()) => self.show_toast(
                                        ui.ctx(),
                                        format!("Permissions exported to {}", path.display()),
                                        ToastKind::Info,
                                    ),
                                    Err(err) => self.show_toast(
                                        ui.ctx(),
                                        format!("Export failed: {err}"),
                                        ToastKind::Error,
                                    ),
                                }
                            }
                            None => self.show_toast(
                                ui.ctx(),
                                "Profile database unavailable.",
                                ToastKind::Warning,
                            ),
                        }
                    }
                });
                ui.add_space(16.0);
                // F3: settings change log (local-only, clearable) + seal note.
                group(ui, p, |ui| {
                    paragraph(
                        ui,
                        "Settings change history",
                        theme::medium(13.0),
                        p.text_primary,
                        ui.available_width(),
                    );
                    ui.add_space(4.0);
                    paragraph(
                        ui,
                        "Every settings change is recorded here on this device only. The seal stops other users and offline edits to settings.json (a trusted copy is kept); it does not stop malware running as you.",
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                    ui.add_space(8.0);
                    let log_path = self.store.as_ref().map(|store| store.path().to_path_buf());
                    let entries: Vec<crate::core::settings::SettingsChange> = log_path
                        .as_deref()
                        .map(crate::core::settings::load_change_log)
                        .unwrap_or_default();
                    if entries.is_empty() {
                        paragraph(
                            ui,
                            "No changes recorded yet.",
                            theme::font(12.0),
                            p.text_disabled,
                            ui.available_width(),
                        );
                    } else {
                        for entry in entries.iter().take(12) {
                            paragraph(
                                ui,
                                &format!(
                                    "{} · {} · {}",
                                    format_unix_ms(entry.at_ms),
                                    entry.source,
                                    entry.summary
                                ),
                                theme::font(11.5),
                                p.text_secondary,
                                ui.available_width(),
                            );
                            ui.add_space(2.0);
                        }
                        if button(ui, p, "Clear change history", None, ButtonKind::Secondary)
                            .clicked()
                        {
                            if let Some(path) = &log_path {
                                let _ = crate::core::settings::clear_change_log(path);
                            }
                            self.show_toast(
                                ui.ctx(),
                                "Settings change history cleared",
                                ToastKind::Info,
                            );
                        }
                    }
                });
            }
            SettingsSection::Extensions => {
                let engine_name = self.engine.display_name();
                let engine_version = self.engine.display_version();
                let extension_lead = format!(
                    "Chrome-compatible extensions are not implemented for the {engine_name} backend; no extension API compatibility layer is shipped."
                );
                section_header(ui, p, "Extensions", &extension_lead);
                let bundled_engine = format!("Chromium via CEF {engine_version}");
                group(ui, p, |ui| {
                    status_row(ui, p, "Extension runtime", "Not implemented");
                    status_row(ui, p, "Chrome Web Store installs", "Not supported yet");
                    status_row(ui, p, "WebExtension API layer", "Planned");
                    status_row(ui, p, "Bundled Chromium / V8 engine", &bundled_engine);
                });
                ui.add_space(16.0);
                group(ui, p, |ui| {
                    paragraph(
                        ui,
                        "What we are aiming for",
                        theme::medium(13.0),
                        p.text_primary,
                        ui.available_width(),
                    );
                    ui.add_space(6.0);
                    let aim = format!(
                        "Extension support is not implemented in this prototype. The active {engine_name} engine does not expose a Tessera extension runtime, and Tessera does not claim Chrome Web Store compatibility today."
                    );
                    paragraph(
                        ui,
                        &aim,
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                });
                ui.add_space(16.0);
                group(ui, p, |ui| {
                    paragraph(
                        ui,
                        "Principles",
                        theme::medium(13.0),
                        p.text_primary,
                        ui.available_width(),
                    );
                    ui.add_space(8.0);
                    bullet(
                        ui,
                        p,
                        "Capability-based permissions: every API call an extension can make is reviewed before it runs.",
                    );
                    let fake_layer = format!(
                        "The {engine_name} engine is used as-is for page rendering; Tessera adds no extension compatibility layer on top of it."
                    );
                    bullet(ui, p, &fake_layer);
                    bullet(
                        ui,
                        p,
                        "Extensions never get direct access to Tessera internals or the engine process.",
                    );
                    bullet(
                        ui,
                        p,
                        "Compatibility claims will name the exact APIs and versions verified by tests.",
                    );
                });
            }
            SettingsSection::Engine => {
                let backend = self.engine.display_name();
                let version = self.engine.display_version();
                let rendering = if self.engine.web_rendering_available() {
                    "Available"
                } else {
                    "Not attached"
                };
                let engine_lead = format!(
                    "{backend} is the rendering engine selected for this session. This build uses {backend} {version} for web content."
                );
                section_header(ui, p, "Engine", &engine_lead);
                let status_line = self.engine.status_label();
                let description = format!(
                    "Internal pages are drawn with egui. Web addresses load in a CEF browser window (Chromium Embedded Framework {version}) hosted as a native child window in the content area."
                );
                group(ui, p, |ui| {
                    paragraph(
                        ui,
                        &status_line,
                        theme::medium(15.0),
                        p.text_primary,
                        ui.available_width(),
                    );
                    ui.add_space(8.0);
                    paragraph(
                        ui,
                        &description,
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                    ui.add_space(12.0);
                    hairline(ui, p);
                    ui.add_space(8.0);
                    status_row(ui, p, "Active backend", backend);
                    status_row(ui, p, "Engine version", &version);
                    status_row(ui, p, "Web rendering", rendering);
                    status_row(ui, p, "Network access", "Web pages only");
                    status_row(ui, p, "Engine substitution", "None");
                });
                ui.add_space(16.0);
                group(ui, p, |ui| {
                    paragraph(
                        ui,
                        "Current limits",
                        theme::medium(13.0),
                        p.text_primary,
                        ui.available_width(),
                    );
                    ui.add_space(6.0);
                    let limits = "Prototype limits: CEF runs with its Windows sandbox disabled (no sandbox bootstrap is configured), native shell menus, dialogs and file pickers are not implemented, page content is not exposed to screen readers (AccessKit version mismatch), and memory saver, content blocking and extensions are not implemented. Downloads save to your Downloads folder; a downloads library arrives later.".to_owned();
                    paragraph(
                        ui,
                        &limits,
                        theme::font(12.0),
                        p.text_secondary,
                        ui.available_width(),
                    );
                    ui.add_space(14.0);
                    if button(
                        ui,
                        p,
                        "Open engine status page",
                        Some(Icon::Cpu),
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        self.open_internal_page(ENGINE_URL);
                    }
                });
            }
            SettingsSection::About => {
                let engine_name = self.engine.display_name();
                let engine_version = self.engine.display_version();
                let about_lead =
                    format!("A calm, fast, private browser built in Rust with {engine_name}");
                section_header(ui, p, "About", &about_lead);
                let path = self.settings_path_display.clone();
                let platform_line =
                    format!("{} — {}", self.platform.os_label(), self.platform.arch);
                let channel = format!("Shell preview — Phase 2 + {engine_name} {engine_version}");
                let rendering_line = format!("{engine_name} {engine_version} (attached)");
                group(ui, p, |ui| {
                    let row_w = ui.available_width();
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(row_w, 56.0), Sense::hover());
                    brand_glyph(
                        ui.painter(),
                        Pos2::new(rect.left(), rect.top() + 8.0),
                        40.0,
                        p.text_primary,
                        p.text_secondary,
                        p.text_disabled,
                        p.border,
                    );
                    ui.painter().text(
                        Pos2::new(rect.left() + 54.0, rect.top() + 19.0),
                        Align2::LEFT_CENTER,
                        "tessera",
                        theme::semibold(24.0),
                        p.text_primary,
                    );
                    ui.painter().text(
                        Pos2::new(rect.left() + 54.0, rect.top() + 42.0),
                        Align2::LEFT_CENTER,
                        "Calm. Fast. Yours.",
                        theme::font(12.5),
                        p.text_secondary,
                    );
                    ui.add_space(10.0);
                    hairline(ui, p);
                    ui.add_space(8.0);
                    status_row(ui, p, "Version", APP_VERSION);
                    status_row(ui, p, "Channel", &channel);
                    status_row(ui, p, "Platform", &platform_line);
                    status_row(ui, p, "Interface", "egui 0.38.1 + egui_glow (winit)");
                    status_row(ui, p, "Typography", "Geist — SIL OFL 1.1");
                    status_row(ui, p, "Icons", "Lucide — ISC licence");
                    status_row(ui, p, "Rendering engine", &rendering_line);
                    status_row(ui, p, "Settings file", &path);
                    ui.add_space(10.0);
                    paragraph(
                        ui,
                        "Tessera is a working codename for this prototype and has not been trademark-cleared. Interface direction draws on ideas from Arc, Dia and Zen; memory-saving ideas are informed by research on qutebrowser. Type is Geist (SIL Open Font License 1.1) and icons are Lucide (ISC licence). No other third-party assets or trademarks are bundled.",
                        theme::font(11.5),
                        p.text_secondary,
                        ui.available_width(),
                    );
                });
                ui.add_space(16.0);
                group(ui, p, |ui| {
                    let origin = format!("{engine_name} (built in)");
                    let attached = format!("Yes — {engine_name} {engine_version}");
                    status_row(ui, p, "Rendering engine", &origin);
                    status_row(ui, p, "Web engine attached", &attached);
                    status_row(
                        ui,
                        p,
                        "Network access",
                        &format!("Web pages via {engine_name}"),
                    );
                    status_row(ui, p, "Telemetry", "None");
                    ui.add_space(8.0);
                    paragraph(
                        ui,
                        "See docs/prototype/DEVELOPMENT_REPORT.md in the project workspace for verified scope, commands and known gaps.",
                        theme::font(11.5),
                        p.text_disabled,
                        ui.available_width(),
                    );
                });
            }
        }
    }

    // ----------------------------------------------------------------------
    // Engine status page
    // ----------------------------------------------------------------------

    fn engine_page(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let full_w = ui.available_width();
        let col_w = (full_w - 64.0)
            .clamp(320.0, 620.0)
            .min((full_w - 32.0).max(220.0));
        let mut action: Option<&'static str> = None;
        let engine_name = self.engine.display_name();
        let engine_version = self.engine.display_version();
        let web_rendering = self.engine.web_rendering_available();

        ScrollArea::vertical()
            .id_salt("tessera_engine_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(64.0);
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(col_w);
                            paragraph_centered(
                                ui,
                                "Engine status",
                                theme::medium(12.0),
                                p.text_secondary,
                                col_w,
                            );
                            ui.add_space(8.0);
                            let headline =
                                format!("{engine_name} {engine_version} is attached");
                            paragraph_centered(
                                ui,
                                &headline,
                                theme::semibold(28.0),
                                p.text_primary,
                                col_w,
                            );
                            ui.add_space(10.0);
                            let intro = format!(
                                "Web pages render in a CEF (Chromium Embedded Framework {engine_version}) native child window in the content area below the egui chrome."
                            );
                            paragraph_centered(
                                ui,
                                &intro,
                                theme::font(13.5),
                                p.text_secondary,
                                col_w,
                            );
                            ui.add_space(28.0);

                            group(ui, &p, |ui| {
                                let attached = format!("{engine_name} {engine_version} (attached)");
                                status_row(ui, &p, "Engine", &attached);
                                status_row(ui, &p, "Engine version", &engine_version);
                                status_row(
                                    ui,
                                    &p,
                                    "Web rendering",
                                    if web_rendering {
                                        "Available"
                                    } else {
                                        "Not attached"
                                    },
                                );
                                let compositing = "Native child HWND (CEF windowed rendering)";
                                status_row(ui, &p, "Compositing", compositing);
                                status_row(
                                    ui,
                                    &p,
                                    "Network access",
                                    &format!("Web pages via {engine_name}"),
                                );
                                status_row(ui, &p, "Engine substitution", "None");
                            });
                            ui.add_space(16.0);

                            group(ui, &p, |ui| {
                                paragraph(
                                    ui,
                                    "What works",
                                    theme::medium(13.0),
                                    p.text_primary,
                                    ui.available_width(),
                                );
                                ui.add_space(8.0);
                                bullet(ui, &p, "Custom window chrome, tabs and Spaces");
                                bullet(ui, &p, "Omnibox addresses and searches load real web pages");
                                let compositing_bullet = format!(
                                    "{engine_name} renders pages in a native child window beneath the egui chrome"
                                );
                                bullet(ui, &p, &compositing_bullet);
                                bullet(
                                    ui,
                                    &p,
                                    "Pointer, wheel, keyboard and IME input routed to the active page",
                                );
                                bullet(
                                    ui,
                                    &p,
                                    "Internal pages: new tab, settings, engine status",
                                );
                                bullet(ui, &p, "Settings saved to your Windows profile");
                            });
                            ui.add_space(16.0);

                            group(ui, &p, |ui| {
                                paragraph(
                                    ui,
                                    "Current limits",
                                    theme::medium(13.0),
                                    p.text_primary,
                                    ui.available_width(),
                                );
                                ui.add_space(6.0);
                                let limits: Vec<String> = vec![
                                    "CEF runs with its Windows sandbox disabled in this prototype; the sandbox bootstrap is not configured.".to_owned(),
                                    "Native browser overlays are owned by the CEF child window and cannot be covered by egui overlays, tooltips or menus.".to_owned(),
                                    "Page content is not exposed to the shell's screen readers (AccessKit version mismatch between egui and the engine).".to_owned(),
                                    "Memory saver and extensions are not wired yet. Ad/tracker blocking uses a bundled EasyList snapshot; downloads save to your Downloads folder.".to_owned(),
                                ];
                                for line in &limits {
                                    bullet(ui, &p, line);
                                }
                            });
                            ui.add_space(28.0);

                            if let Some(choice) = centered_buttons(
                                ui,
                                &p,
                                &[
                                    ("Open engine settings", ButtonKind::Primary, "settings"),
                                    ("Back to new tab", ButtonKind::Secondary, "newtab"),
                                ],
                            ) {
                                action = Some(choice);
                            }
                            ui.add_space(16.0);
                            let footer = format!(
                                "CEF {engine_version} embeds Chromium as an unmodified third-party dependency."
                            );
                            paragraph_centered(
                                ui,
                                &footer,
                                theme::font(11.5),
                                p.text_disabled,
                                col_w,
                            );
                        },
                    );
                });
                ui.add_space(48.0);
            });

        match action {
            Some("settings") => self.open_settings_page(Some(SettingsSection::Engine)),
            Some("newtab") => self.go_home(),
            _ => {}
        }
    }

    // ----------------------------------------------------------------------
    // Engine-pending page
    // ----------------------------------------------------------------------

    fn pending_page(&mut self, ui: &mut Ui, request: &PendingRequest) {
        let p = self.palette.clone();
        let ctx = ui.ctx().clone();
        let full_w = ui.available_width();
        let col_w = (full_w - 64.0)
            .clamp(320.0, 620.0)
            .min((full_w - 32.0).max(220.0));
        let planned_search = crate::core::planned_url_for_request(request, &self.settings);
        let mut action: Option<&'static str> = None;
        let engine_name = self.engine.display_name();
        let engine_status = self.engine.status_label();

        ScrollArea::vertical()
            .id_salt("tessera_pending_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(64.0);
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(col_w);
                            paragraph_centered(
                                ui,
                                "Legacy internal page",
                                theme::medium(12.0),
                                p.text_secondary,
                                col_w,
                            );
                            ui.add_space(8.0);
                            paragraph_centered(
                                ui,
                                "This page is no longer used",
                                theme::semibold(28.0),
                                p.text_primary,
                                col_w,
                            );
                            ui.add_space(10.0);
                            let attached_line = format!(
                                "{engine_name} is attached now: web addresses and searches load directly. This page only appears when an old tessera://engine-pending link is opened."
                            );
                            paragraph_centered(
                                ui,
                                &attached_line,
                                theme::font(13.5),
                                p.text_secondary,
                                col_w,
                            );
                            ui.add_space(28.0);

                            group(ui, &p, |ui| {
                                let kind_label = match request.kind {
                                    PendingKind::Url => "Captured address",
                                    PendingKind::Search => "Captured search query",
                                };
                                ui.label(
                                    egui::RichText::new(kind_label)
                                        .font(theme::medium(11.5))
                                        .color(p.text_secondary),
                                );
                                ui.add_space(8.0);
                                let value_w = ui.available_width();
                                match request.kind {
                                    PendingKind::Url => {
                                        paragraph(
                                            ui,
                                            &request.value,
                                            theme::mono(14.0),
                                            p.text_primary,
                                            value_w,
                                        );
                                        ui.add_space(10.0);
                                        let kept_text = format!(
                                            "The shell-only prototype kept this address here instead of requesting it. Use Open with {engine_name} to load it now."
                                        );
                                        paragraph(
                                            ui,
                                            &kept_text,
                                            theme::font(12.5),
                                            p.text_secondary,
                                            value_w,
                                        );
                                    }
                                    PendingKind::Search => {
                                        paragraph(
                                            ui,
                                            &request.value,
                                            theme::medium(18.0),
                                            p.text_primary,
                                            value_w,
                                        );
                                        ui.add_space(10.0);
                                        paragraph(
                                            ui,
                                            "Planned search URL:",
                                            theme::font(11.5),
                                            p.text_secondary,
                                            value_w,
                                        );
                                        ui.add_space(6.0);
                                        if let Some(url) = &planned_search {
                                            inset_mono(ui, &p, url);
                                        }
                                    }
                                }
                                ui.add_space(14.0);
                                hairline(ui, &p);
                                ui.add_space(8.0);
                                status_row(ui, &p, "Engine status", &engine_status);
                                status_row(ui, &p, "Request sent by this page", "No");
                                status_row(ui, &p, "Substitute engine", "None");
                            });
                            ui.add_space(18.0);

                            let note_text = format!(
                                "This page is a leftover from the shell-only prototype. Current builds hand web addresses straight to {engine_name}; the text above is not a network request."
                            );
                            note(ui, &p, &note_text);
                            ui.add_space(28.0);

                            let open_label = format!("Open with {engine_name}");
                            if let Some(choice) = centered_buttons(
                                ui,
                                &p,
                                &[
                                    (open_label.as_str(), ButtonKind::Primary, "open"),
                                    ("Back to new tab", ButtonKind::Secondary, "newtab"),
                                    ("Edit address", ButtonKind::Ghost, "edit"),
                                ],
                            ) {
                                action = Some(choice);
                            }
                        },
                    );
                });
                ui.add_space(48.0);
            });

        match action {
            Some("open") => {
                let input = request.value.clone();
                self.navigate_input(&ctx, &input);
            }
            Some("newtab") => self.go_home(),
            Some("edit") => self.focus_omnibox = true,
            _ => {}
        }
    }

    // ----------------------------------------------------------------------
    // Library pages (profile DB backed)
    // ----------------------------------------------------------------------

    /// Find-in-page bar (R2), painted into a top panel in the chrome
    /// area. It cannot float over the web content: the CEF child HWND
    /// is a native window above the egui surface and would cover it
    /// (the same reason JS dialogs hide the child while open).
    pub(super) fn find_bar_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let ctx = ui.ctx().clone();
        let find_id = egui::Id::unique("tessera_find_input");
        if self.focus_find {
            ctx.memory_mut(|memory| memory.request_focus(find_id));
            self.focus_find = false;
        }
        let mut prev = false;
        let mut next = false;
        let mut close = false;
        let mut changed_search = false;
        let mut submit = false;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            if ui.button("x").clicked() {
                close = true;
            }
            let count = if self.find_query.is_empty() {
                String::new()
            } else {
                format!("{}/{}", self.find_active_ordinal, self.find_total)
            };
            ui.label(
                egui::RichText::new(count)
                    .font(theme::font(12.5))
                    .color(p.text_secondary),
            );
            if ui.button(">").clicked() {
                next = true;
            }
            if ui.button("<").clicked() {
                prev = true;
            }
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.find_query)
                    .id(find_id)
                    .desired_width(200.0)
                    .hint_text("Find in page"),
            );
            changed_search = edit.changed();
            submit = edit.lost_focus() && ctx.input(|input| input.key_pressed(egui::Key::Enter));
        });
        if changed_search {
            let query = self.find_query.clone();
            self.engine.find_active(&query, true, false);
        } else if submit || next {
            // Enter surrenders text focus in egui; reclaim it so repeat
            // Enter presses keep stepping through matches.
            self.focus_find = true;
            let query = self.find_query.clone();
            self.engine.find_active(&query, true, true);
        } else if prev {
            let query = self.find_query.clone();
            self.engine.find_active(&query, false, true);
        }
        if close {
            self.close_find_bar();
        }
    }

    /// R4b divider drag + pane focus. Dividers are the internal edges
    /// of the top-level split node (6px hit strip); dragging updates
    /// the root ratio. Clicking a pane area (outside the CEF child,
    /// which owns its own clicks) is not possible here - CEF panes
    /// receive their own mouse events, so focus follows the last
    /// engine-reported active tab via sync; the divider is egui-side
    /// chrome between panes and remains draggable.
    fn split_interactions(&mut self, ui: &mut Ui, content_rect: egui::Rect) {
        let Some(tree) = self.session.split.clone() else {
            return;
        };
        let crate::core::SplitTree::Node {
            vertical,
            ratio: _,
            children,
        } = &tree
        else {
            return;
        };
        if children.len() != 2 {
            return; // ponytail: only the root 2-pane divider is draggable
        }
        let ratio = match &tree {
            crate::core::SplitTree::Node { ratio, .. } => *ratio,
            _ => 0.5,
        };
        let (divider_min, _divider_max, horizontal) = if *vertical {
            let y = content_rect.top() + content_rect.height() * ratio.clamp(0.05, 0.95);
            (y - 3.0, y + 3.0, false)
        } else {
            let x = content_rect.left() + content_rect.width() * ratio.clamp(0.05, 0.95);
            (x - 3.0, x + 3.0, true)
        };
        let strip = if horizontal {
            egui::Rect::from_min_size(
                egui::pos2(divider_min, content_rect.top()),
                egui::vec2(6.0, content_rect.height()),
            )
        } else {
            egui::Rect::from_min_size(
                egui::pos2(content_rect.left(), divider_min),
                egui::vec2(content_rect.width(), 6.0),
            )
        };
        let response = ui.interact(
            strip,
            ui.scope_id().with("split_divider"),
            egui::Sense::click_and_drag(),
        );
        if response.dragged() {
            if let Some(pos) = ui.ctx().pointer_interact_pos() {
                let new_ratio = if horizontal {
                    ((pos.x - content_rect.left()) / content_rect.width().max(1.0))
                        .clamp(0.05, 0.95)
                } else {
                    ((pos.y - content_rect.top()) / content_rect.height().max(1.0))
                        .clamp(0.05, 0.95)
                };
                if let Some(crate::core::SplitTree::Node { ratio: r, .. }) = &mut self.session.split
                {
                    *r = new_ratio;
                }
            }
        }
    }

    fn navigate_to_url(&mut self, url: &str) {
        self.session.navigate_active(url.to_owned());
        self.refresh_omnibox_from_tab();
        self.engine.on_address_submitted();
    }

    fn library_column(_ui: &Ui, width: f32) -> f32 {
        (width - 64.0)
            .clamp(320.0, 580.0)
            .min((width - 32.0).max(220.0))
    }

    fn history_page(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let retention_label = format!(
            "Retention: {}",
            self.settings.privacy.history_retention.label()
        );
        let visits = match &self.profile {
            Some(store) => {
                if self.history_query.trim().is_empty() {
                    store.recent_visits(100).unwrap_or_default()
                } else {
                    store
                        .search_visits(&self.history_query, 100)
                        .unwrap_or_default()
                }
            }
            None => Vec::new(),
        };
        if self.profile.is_none() {
            self.placeholder_page(
                ui,
                "History",
                "History storage is unavailable.",
                "The profile database could not be opened, so visited pages are not recorded.",
            );
            return;
        }
        let archived = self
            .profile
            .as_ref()
            .and_then(|store| store.list_archive(50).ok())
            .unwrap_or_default();
        if visits.is_empty() && archived.is_empty() && self.history_query.trim().is_empty() {
            self.placeholder_page(
                ui,
                "History",
                "Visited pages will appear here.",
                "History is stored in your profile database and survives restart.",
            );
            return;
        }
        let col_w = Self::library_column(ui, ui.available_width());
        let mut clicked: Option<String> = None;
        let mut delete_url: Option<String> = None;
        let mut clear_site: Option<String> = None;
        let mut never_host: Option<String> = None;
        let never_hosts: Vec<String> = self
            .profile
            .as_ref()
            .and_then(|s| s.never_remembered_hosts().ok())
            .unwrap_or_default();
        ScrollArea::vertical()
            .id_salt("tessera_history_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(48.0);
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(col_w);
                            paragraph_centered(
                                ui,
                                "History",
                                theme::semibold(28.0),
                                p.text_primary,
                                col_w,
                            );
                            ui.add_space(12.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.history_query)
                                    .desired_width(col_w)
                                    .hint_text("Search history"),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "{retention_label} · visits older than the window are pruned when the setting changes and at startup; per-site clear also removes FTS rows."
                                ))
                                .font(theme::font(12.0))
                                .color(p.text_disabled),
                            );
                            if !never_hosts.is_empty() {
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Never remembered: {}",
                                        never_hosts.join(", ")
                                    ))
                                    .font(theme::font(12.0))
                                    .color(p.text_secondary),
                                );
                            }
                            ui.add_space(16.0);
                            if visits.is_empty() {
                                ui.label(
                                    egui::RichText::new("No matching visits.")
                                        .font(theme::font(13.5))
                                        .color(p.text_secondary),
                                );
                            }
                            for visit in &visits {
                                let label = if visit.title.is_empty() {
                                    visit.url.clone()
                                } else {
                                    visit.title.clone()
                                };
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(egui::Button::new(
                                            egui::RichText::new(label).font(theme::font(14.0)),
                                        ))
                                        .clicked()
                                    {
                                        clicked = Some(visit.url.clone());
                                    }
                                    if ui.button("Delete").clicked() {
                                        delete_url = Some(visit.url.clone());
                                    }
                                    if ui.button("Clear site").clicked() {
                                        clear_site = Some(visit.url.clone());
                                    }
                                    if ui.button("Never remember").clicked() {
                                        never_host = Some(visit.url.clone());
                                    }
                                });
                                ui.label(
                                    egui::RichText::new(&visit.url)
                                        .font(theme::font(12.0))
                                        .color(p.text_secondary),
                                );
                                ui.add_space(10.0);
                            }
                            if !archived.is_empty() {
                                ui.add_space(12.0);
                                paragraph(
                                    ui,
                                    "Recently closed",
                                    theme::medium(13.0),
                                    p.text_primary,
                                    col_w,
                                );
                                ui.add_space(8.0);
                                for entry in &archived {
                                    let label = if entry.title.is_empty() {
                                        entry.url.clone()
                                    } else {
                                        entry.title.clone()
                                    };
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add(egui::Button::new(
                                                egui::RichText::new(format!("Restore: {label}"))
                                                    .font(theme::font(13.0)),
                                            ))
                                            .clicked()
                                        {
                                            clicked = Some(entry.url.clone());
                                        }
                                    });
                                    ui.label(
                                        egui::RichText::new(&entry.url)
                                            .font(theme::font(12.0))
                                            .color(p.text_secondary),
                                    );
                                    ui.add_space(8.0);
                                }
                            }
                        },
                    );
                });
            });
        if let Some(url) = clicked {
            self.navigate_to_url(&url);
        }
        // F14 row actions (applied after the scroll closure).
        if let Some(store) = &mut self.profile {
            if let Some(url) = &delete_url {
                let _ = store.delete_visit(url);
            }
            if let Some(url) = &clear_site {
                if let Ok(parsed) = url::Url::parse(url) {
                    let prefix = format!(
                        "{}://{}",
                        parsed.scheme(),
                        parsed.host_str().unwrap_or_default()
                    );
                    let _ = store.delete_visits_with_prefix(&prefix);
                    let _ = store.rebuild_fts();
                }
            }
            if let Some(url) = &never_host {
                if let Ok(parsed) = url::Url::parse(url) {
                    if let Some(host) = parsed.host_str() {
                        let _ = store.set_never_remembered(host, true);
                    }
                }
            }
        }
    }

    fn bookmarks_page(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let all_bookmarks = self
            .profile
            .as_ref()
            .and_then(|store| store.list_bookmarks().ok())
            .unwrap_or_default();
        let folders = self
            .profile
            .as_ref()
            .and_then(|store| store.list_bookmark_folders().ok())
            .unwrap_or_default();
        if self.profile.is_none() {
            self.placeholder_page(
                ui,
                "Bookmarks",
                "Bookmark storage is unavailable.",
                "The profile database could not be opened, so bookmarks are not saved.",
            );
            return;
        }
        // F14: empty-library vs no-match are distinct states; the
        // search box must stay visible so a filter can be cleared.
        if all_bookmarks.is_empty() && folders.is_empty() {
            self.placeholder_page(
                ui,
                "Bookmarks",
                "No bookmarks yet.",
                "Press Ctrl+D on a page to bookmark it; bookmarks are stored in your profile database.",
            );
            return;
        }
        let query = self.bookmark_query.trim().to_ascii_lowercase();
        let bookmarks: Vec<_> = all_bookmarks
            .iter()
            .filter(|b| {
                query.is_empty()
                    || b.url.to_ascii_lowercase().contains(&query)
                    || b.title.to_ascii_lowercase().contains(&query)
            })
            .cloned()
            .collect();
        let col_w = Self::library_column(ui, ui.available_width());
        let mut clicked: Option<String> = None;
        let mut remove: Option<String> = None;
        let mut edit_url: Option<String> = None;
        let mut save_edit: Option<(String, String)> = None;
        let mut cancel_edit = false;
        let mut move_to: Option<(String, Option<i64>)> = None;
        let mut create_folder = false;
        let mut edit_folder: Option<i64> = None;
        let mut save_folder_edit: Option<(i64, String)> = None;
        let mut delete_folder: Option<i64> = None;
        // Group: root first, then folders in name order.
        let mut groups: Vec<(Option<i64>, String)> = vec![(None, "No folder".to_owned())];
        for folder in &folders {
            groups.push((Some(folder.id), folder.name.clone()));
        }
        ScrollArea::vertical()
            .id_salt("tessera_bookmarks_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(48.0);
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(col_w);
                            paragraph_centered(
                                ui,
                                "Bookmarks",
                                theme::semibold(28.0),
                                p.text_primary,
                                col_w,
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut self.bookmark_query)
                                    .desired_width(col_w)
                                    .hint_text("Search bookmarks"),
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_folder_name)
                                        .desired_width(col_w * 0.6)
                                        .hint_text("New folder name"),
                                );
                                if button(ui, &p, "New folder", None, ButtonKind::Secondary)
                                    .clicked()
                                {
                                    create_folder = true;
                                }
                            });
                            ui.add_space(16.0);
                            if bookmarks.is_empty() {
                                ui.label(
                                    egui::RichText::new("No bookmarks match your search.")
                                        .font(theme::font(13.5))
                                        .color(p.text_secondary),
                                );
                                ui.add_space(10.0);
                            }
                            for (folder_id, folder_name) in &groups {
                                let in_group: Vec<_> = bookmarks
                                    .iter()
                                    .filter(|b| b.folder_id == *folder_id)
                                    .collect();
                                if in_group.is_empty() && bookmarks.is_empty() {
                                    continue;
                                }
                                paragraph(
                                    ui,
                                    folder_name,
                                    theme::medium(13.0),
                                    p.text_primary,
                                    col_w,
                                );
                                ui.add_space(4.0);
                                if let Some(fid) = folder_id {
                                    ui.horizontal(|ui| {
                                        if ui.button("Rename folder").clicked() {
                                            edit_folder = Some(*fid);
                                        }
                                        if ui.button("Delete folder").clicked() {
                                            delete_folder = Some(*fid);
                                        }
                                    });
                                    if self.editing_folder == Some(*fid) {
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut self.editing_folder_name,
                                                )
                                                .desired_width(col_w * 0.6)
                                                .hint_text("Folder name"),
                                            );
                                            if ui.button("Save").clicked() {
                                                save_folder_edit =
                                                    Some((*fid, self.editing_folder_name.clone()));
                                            }
                                            if ui.button("Cancel").clicked() {
                                                cancel_edit = true;
                                            }
                                        });
                                    }
                                    ui.add_space(6.0);
                                }
                                for bookmark in &in_group {
                                    ui.horizontal(|ui| {
                                        let label = if bookmark.title.is_empty() {
                                            bookmark.url.clone()
                                        } else {
                                            bookmark.title.clone()
                                        };
                                        if ui
                                            .add(egui::Button::new(
                                                egui::RichText::new(label).font(theme::font(14.0)),
                                            ))
                                            .clicked()
                                        {
                                            clicked = Some(bookmark.url.clone());
                                        }
                                        if ui.button("Edit").clicked() {
                                            edit_url = Some(bookmark.url.clone());
                                        }
                                        if ui.button("Remove").clicked() {
                                            remove = Some(bookmark.url.clone());
                                        }
                                    });
                                    if self.editing_bookmark.as_deref()
                                        == Some(bookmark.url.as_str())
                                    {
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut self.editing_bookmark_title,
                                                )
                                                .desired_width(col_w * 0.6)
                                                .hint_text("Title"),
                                            );
                                            if ui.button("Save").clicked() {
                                                save_edit = Some((
                                                    bookmark.url.clone(),
                                                    self.editing_bookmark_title.clone(),
                                                ));
                                            }
                                            if ui.button("Cancel").clicked() {
                                                cancel_edit = true;
                                            }
                                        });
                                    }
                                    // F14: move between root/folders.
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("Move to:")
                                                .font(theme::font(12.0))
                                                .color(p.text_secondary),
                                        );
                                        if bookmark.folder_id.is_some()
                                            && ui.button("No folder").clicked()
                                        {
                                            move_to = Some((bookmark.url.clone(), None));
                                        }
                                        for folder in &folders {
                                            if bookmark.folder_id == Some(folder.id) {
                                                continue;
                                            }
                                            if ui.button(&folder.name).clicked() {
                                                move_to =
                                                    Some((bookmark.url.clone(), Some(folder.id)));
                                            }
                                        }
                                    });
                                    ui.label(
                                        egui::RichText::new(&bookmark.url)
                                            .font(theme::font(12.0))
                                            .color(p.text_secondary),
                                    );
                                    ui.add_space(10.0);
                                }
                            }
                        },
                    );
                });
            });
        if let Some(store) = &mut self.profile {
            if create_folder {
                let name = self.new_folder_name.trim().to_owned();
                if !name.is_empty() {
                    let _ = store.create_bookmark_folder(&name);
                    self.new_folder_name.clear();
                }
            }
            if let Some(url) = &remove {
                let _ = store.remove_bookmark(url);
                if self.editing_bookmark.as_deref() == Some(url.as_str()) {
                    self.editing_bookmark = None;
                    self.editing_bookmark_title.clear();
                }
            }
            if let Some((url, folder_id)) = &move_to {
                let _ = store.set_bookmark_folder(url, *folder_id);
            }
            if let Some(fid) = delete_folder {
                let _ = store.delete_bookmark_folder(fid);
                if self.editing_folder == Some(fid) {
                    self.editing_folder = None;
                    self.editing_folder_name.clear();
                }
            }
            if let Some((fid, name)) = &save_folder_edit {
                let _ = store.rename_bookmark_folder(*fid, name);
                self.editing_folder = None;
                self.editing_folder_name.clear();
            }
            if let Some((url, title)) = &save_edit {
                let _ = store.rename_bookmark(url, title);
                self.editing_bookmark = None;
                self.editing_bookmark_title.clear();
            }
        }
        if cancel_edit {
            self.editing_bookmark = None;
            self.editing_bookmark_title.clear();
            self.editing_folder = None;
            self.editing_folder_name.clear();
        }
        if let Some(url) = edit_url {
            self.editing_bookmark = Some(url.clone());
            self.editing_bookmark_title = bookmarks
                .iter()
                .find(|b| b.url == url)
                .map(|b| b.title.clone())
                .unwrap_or_default();
        }
        if let Some(fid) = edit_folder {
            self.editing_folder = Some(fid);
            self.editing_folder_name = folders
                .iter()
                .find(|f| f.id == fid)
                .map(|f| f.name.clone())
                .unwrap_or_default();
        }
        if let Some(url) = clicked {
            self.navigate_to_url(&url);
        }
    }

    fn downloads_page(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let downloads = self
            .profile
            .as_ref()
            .and_then(|store| store.list_downloads(100).ok())
            .unwrap_or_default();
        let active = self.engine.active_downloads();
        if self.profile.is_none() {
            self.placeholder_page(
                ui,
                "Downloads",
                "Download records are unavailable.",
                "The profile database could not be opened, so downloads are not listed.",
            );
            return;
        }
        if downloads.is_empty() && active.is_empty() {
            self.placeholder_page(
                ui,
                "Downloads",
                "Files downloaded from web pages are saved in your Downloads folder.",
                "Finished downloads will be listed here.",
            );
            return;
        }
        let col_w = Self::library_column(ui, ui.available_width());
        let mut action: Option<(u64, u32, &'static str)> = None;
        let mut remove_row: Option<i64> = None;
        let mut clear_all = false;
        ScrollArea::vertical()
            .id_salt("tessera_downloads_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(48.0);
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(col_w);
                            paragraph_centered(
                                ui,
                                "Downloads",
                                theme::semibold(28.0),
                                p.text_primary,
                                col_w,
                            );
                            ui.add_space(16.0);
                            for item in &active {
                                let record = &item.record;
                                let raw_name = std::path::Path::new(&record.path)
                                    .file_name()
                                    .map(|name| name.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| record.path.clone());
                                // F11: in-progress rows show the final
                                // name, not the .crdownload temp name.
                                let name = raw_name
                                    .strip_suffix(".crdownload")
                                    .unwrap_or(&raw_name)
                                    .to_owned();
                                let state_label = if record.state == "in_progress" {
                                    "downloading"
                                } else {
                                    record.state.as_str()
                                };
                                let progress = if record.total_bytes > 0 {
                                    let pct = (record.received_bytes.max(0) * 100)
                                        .checked_div(record.total_bytes.max(1))
                                        .unwrap_or(0)
                                        .min(100);
                                    format!(
                                        "{} · {}% · {} / {} bytes",
                                        state_label, pct, record.received_bytes, record.total_bytes
                                    )
                                } else {
                                    format!("{} · {} bytes", state_label, record.received_bytes)
                                };
                                ui.label(
                                    egui::RichText::new(name)
                                        .font(theme::semibold(14.0))
                                        .color(p.text_primary),
                                );
                                ui.label(
                                    egui::RichText::new(progress)
                                        .font(theme::font(12.0))
                                        .color(p.text_secondary),
                                );
                                ui.horizontal(|ui| {
                                    if record.state == "paused" || record.state == "interrupted" {
                                        if ui.button("Resume").clicked() {
                                            action = Some((item.tab_id, item.id, "resume"));
                                        }
                                    } else if ui.button("Pause").clicked() {
                                        action = Some((item.tab_id, item.id, "pause"));
                                    }
                                    if ui.button("Cancel").clicked() {
                                        action = Some((item.tab_id, item.id, "cancel"));
                                    }
                                });
                                ui.add_space(10.0);
                            }
                            if !downloads.is_empty() {
                                ui.horizontal(|ui| {
                                    if ui.button("Clear finished downloads").clicked() {
                                        clear_all = true;
                                    }
                                });
                                ui.add_space(10.0);
                            }
                            for download in &downloads {
                                let raw_name = std::path::Path::new(&download.path)
                                    .file_name()
                                    .map(|name| name.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| download.path.clone());
                                let name = raw_name
                                    .strip_suffix(".crdownload")
                                    .unwrap_or(&raw_name)
                                    .to_owned();
                                ui.label(
                                    egui::RichText::new(name)
                                        .font(theme::semibold(14.0))
                                        .color(p.text_primary),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {} bytes · {} · {}",
                                        download.state,
                                        download.received_bytes,
                                        format_unix_ms(download.updated_at_ms),
                                        download.path
                                    ))
                                    .font(theme::font(12.0))
                                    .color(p.text_secondary),
                                );
                                ui.horizontal(|ui| {
                                    if !download.path.is_empty()
                                        && ui.button("Open folder").clicked()
                                    {
                                        let arg = format!("/select,{}", download.path);
                                        // S1: full system path, never PATH-resolved.
                                        let explorer =
                                            crate::platform::dll_hardening::system_explorer_path();
                                        let _ =
                                            std::process::Command::new(explorer).arg(arg).spawn();
                                    }
                                    if ui.button("Remove").clicked() {
                                        remove_row = Some(download.id);
                                    }
                                });
                                ui.add_space(10.0);
                            }
                        },
                    );
                });
            });
        if let Some((tab_id, id, what)) = action {
            match what {
                "cancel" => self.engine.download_cancel(tab_id, id),
                "pause" => self.engine.download_pause(tab_id, id),
                _ => self.engine.download_resume(tab_id, id),
            }
        }
        // F11: finished-row removal (record only; files on disk stay).
        if let Some(store) = &mut self.profile {
            if let Some(id) = remove_row {
                let _ = store.delete_download(id);
            }
            if clear_all {
                let _ = store.clear_downloads();
            }
        }
    }

    // ----------------------------------------------------------------------
    // Library placeholder pages
    // ----------------------------------------------------------------------

    fn placeholder_page(&mut self, ui: &mut Ui, title: &str, lead: &str, detail: &str) {
        let p = self.palette.clone();
        let full_w = ui.available_width();
        let col_w = (full_w - 64.0)
            .clamp(320.0, 580.0)
            .min((full_w - 32.0).max(220.0));
        let mut action: Option<&'static str> = None;

        ScrollArea::vertical()
            .id_salt(("tessera_placeholder_scroll", title))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(72.0);
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(col_w);
                            paragraph_centered(
                                ui,
                                "Library",
                                theme::medium(12.0),
                                p.text_secondary,
                                col_w,
                            );
                            ui.add_space(8.0);
                            paragraph_centered(
                                ui,
                                title,
                                theme::semibold(28.0),
                                p.text_primary,
                                col_w,
                            );
                            ui.add_space(10.0);
                            paragraph_centered(
                                ui,
                                lead,
                                theme::font(13.5),
                                p.text_secondary,
                                col_w,
                            );
                            ui.add_space(28.0);
                            group(ui, &p, |ui| {
                                paragraph(
                                    ui,
                                    detail,
                                    theme::font(12.5),
                                    p.text_secondary,
                                    ui.available_width(),
                                );
                                ui.add_space(8.0);
                                paragraph(
                                    ui,
                                    "Not implemented yet. This page is an honest placeholder rather than a dead button.",
                                    theme::font(12.0),
                                    p.text_secondary,
                                    ui.available_width(),
                                );
                            });
                            ui.add_space(28.0);
                            if let Some(choice) = centered_buttons(
                                ui,
                                &p,
                                &[
                                    ("Back to new tab", ButtonKind::Primary, "newtab"),
                                    ("Open settings", ButtonKind::Secondary, "settings"),
                                ],
                            ) {
                                action = Some(choice);
                            }
                        },
                    );
                });
                ui.add_space(48.0);
            });

        match action {
            Some("newtab") => self.go_home(),
            Some("settings") => self.open_settings_page(None),
            _ => {}
        }
    }
}
