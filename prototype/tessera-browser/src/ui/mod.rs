//! Tessera browser shell UI: layout orchestration, commands and keyboard
//! shortcuts.

mod content;
mod sidebar;
mod titlebar;
mod toolbar;
mod widgets;

use crate::core::settings::{Settings, SettingsStore};
use crate::core::{
    parse_omnibox, shell_url_for_target, NavigationTarget, Session, NEWTAB_URL, SETTINGS_URL,
};
use crate::engine::{EngineBackend, ServoNotAttached};
use crate::platform::{self, PlatformInfo};
use crate::theme::{self, Metrics, Palette};
use eframe::egui::{self, Context, CornerRadius, Key, Modifiers, Sense, Stroke, Ui};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    Appearance,
    Performance,
    Privacy,
    Extensions,
    Engine,
    About,
}

impl SettingsSection {
    pub const ALL: [(Self, &'static str, widgets::Icon); 6] = [
        (Self::Appearance, "Appearance", widgets::Icon::Palette),
        (Self::Performance, "Performance", widgets::Icon::Bolt),
        (Self::Privacy, "Privacy & security", widgets::Icon::Shield),
        (Self::Extensions, "Extensions", widgets::Icon::Grid),
        (Self::Engine, "Engine", widgets::Icon::Cpu),
        (Self::About, "About", widgets::Icon::Info),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveState {
    Idle,
    Saved,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub expires_at: f64,
    pub kind: ToastKind,
}

pub struct TesseraApp {
    pub(super) session: Session,
    pub(super) settings: Settings,
    pub(super) engine: ServoNotAttached,
    pub(super) platform: PlatformInfo,
    pub(super) store: Option<SettingsStore>,
    pub(super) settings_path_display: String,
    pub(super) storage_notice: Option<String>,
    pub(super) palette: Palette,
    pub(super) metrics: Metrics,
    pub(super) sidebar_visible: bool,
    pub(super) settings_section: SettingsSection,
    pub(super) omnibox: String,
    pub(super) omnibox_synced_tab: Option<u64>,
    pub(super) omnibox_synced_url: String,
    pub(super) focus_omnibox: bool,
    /// True while the omnibox content should behave as fully selected after
    /// gaining focus (click or Ctrl+L): the next text entry replaces the URL.
    pub(super) omnibox_select_all: bool,
    pub(super) newtab_query: String,
    pub(super) toast: Option<Toast>,
    pub(super) save_state: SaveState,
    pub(super) save_error: Option<String>,
    pub(super) maximized: bool,
}

impl TesseraApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        theme::install_fonts(ctx);

        let platform = PlatformInfo::detect();
        let (store, settings, storage_notice, settings_path_display) =
            match platform::settings_path() {
                Ok(path) => {
                    let display = path.display().to_string();
                    let store = SettingsStore::new(path);
                    let outcome = store.load();
                    (Some(store), outcome.settings, outcome.notice, display)
                }
                Err(err) => (
                    None,
                    Settings::default(),
                    Some(err),
                    "unavailable".to_owned(),
                ),
            };

        let palette = Palette::pure_black();
        let metrics = Metrics::from_density(settings.appearance.density);
        theme::apply_style(ctx, &palette, settings.appearance.reduce_motion);

        let mut app = Self {
            session: Session::starter(),
            settings,
            engine: ServoNotAttached,
            platform,
            store,
            settings_path_display,
            storage_notice,
            palette,
            metrics,
            sidebar_visible: true,
            settings_section: SettingsSection::Appearance,
            omnibox: String::new(),
            omnibox_synced_tab: None,
            omnibox_synced_url: String::new(),
            focus_omnibox: false,
            omnibox_select_all: false,
            newtab_query: String::new(),
            toast: None,
            save_state: SaveState::Idle,
            save_error: None,
            maximized: false,
        };
        app.refresh_omnibox_from_tab();

        if let Some(notice) = app.storage_notice.clone() {
            app.show_toast(ctx, notice, ToastKind::Warning);
        }
        app
    }

    fn now(&self, ctx: &Context) -> f64 {
        ctx.input(|input| input.time)
    }

    pub(super) fn show_toast(
        &mut self,
        ctx: &Context,
        message: impl Into<String>,
        kind: ToastKind,
    ) {
        let expires_at = self.now(ctx) + 3.2;
        self.toast = Some(Toast {
            message: message.into(),
            expires_at,
            kind,
        });
        ctx.request_repaint_after(Duration::from_millis(150));
    }

    pub(super) fn refresh_omnibox_from_tab(&mut self) {
        if let Some(tab) = self.session.active_tab() {
            self.omnibox = tab.url.clone();
            self.omnibox_synced_tab = Some(tab.id);
            self.omnibox_synced_url = tab.url.clone();
        }
    }

    pub(super) fn sync_omnibox(&mut self) {
        let Some(tab) = self.session.active_tab() else {
            return;
        };
        if self.omnibox_synced_tab != Some(tab.id) || self.omnibox_synced_url != tab.url {
            self.omnibox = tab.url.clone();
            self.omnibox_synced_tab = Some(tab.id);
            self.omnibox_synced_url = tab.url.clone();
        }
    }

    /// Applies settings changes to the palette/style and persists them.
    pub(super) fn settings_changed(&mut self, ctx: &Context) {
        self.palette = Palette::pure_black();
        self.metrics = Metrics::from_density(self.settings.appearance.density);
        theme::apply_style(ctx, &self.palette, self.settings.appearance.reduce_motion);

        match &self.store {
            Some(store) => match store.save(&self.settings) {
                Ok(()) => {
                    self.save_state = SaveState::Saved;
                    self.save_error = None;
                }
                Err(err) => {
                    self.save_state = SaveState::Error;
                    self.save_error = Some(err.clone());
                    self.show_toast(
                        ctx,
                        format!("Could not save settings: {err}"),
                        ToastKind::Error,
                    );
                }
            },
            None => {
                self.save_state = SaveState::Error;
                let message =
                    "Settings folder is unavailable; changes apply for this session only."
                        .to_owned();
                self.save_error = Some(message.clone());
                self.show_toast(ctx, message, ToastKind::Warning);
            }
        }
    }

    pub(super) fn reset_settings(&mut self, ctx: &Context) {
        self.settings = Settings::default();
        self.settings_changed(ctx);
        self.show_toast(ctx, "Settings restored to defaults", ToastKind::Info);
    }

    pub(super) fn new_tab(&mut self, ctx: &Context, focus_omnibox: bool) {
        let _ = self.session.new_tab();
        self.refresh_omnibox_from_tab();
        self.focus_omnibox = focus_omnibox;
        let _ = ctx;
    }

    pub(super) fn close_active_tab(&mut self, ctx: &Context) {
        let index = self.session.active_space().active_tab;
        self.close_tab_at(ctx, index);
    }

    pub(super) fn close_tab_at(&mut self, ctx: &Context, index: usize) {
        if let Some(title) = self.session.close_tab(index) {
            self.refresh_omnibox_from_tab();
            self.show_toast(ctx, format!("Closed \"{title}\""), ToastKind::Info);
        }
    }

    pub(super) fn navigate_input(&mut self, ctx: &Context, input: &str) {
        let Some(target) = parse_omnibox(input, self.settings.search_template()) else {
            self.refresh_omnibox_from_tab();
            return;
        };
        // Ask the engine seam about web targets first: the placeholder backend
        // reports every request as not attached, and the shell navigates to a
        // clearly labelled engine-pending page instead of fetching anything.
        match &target {
            NavigationTarget::Web { url } => {
                let _ = self.engine.request_web_navigation(url);
            }
            NavigationTarget::Search { query, .. } => {
                let _ = self
                    .engine
                    .request_web_navigation(&format!("search:{query}"));
            }
            NavigationTarget::Internal(_) => {}
        }
        let url = shell_url_for_target(&target);
        self.session.navigate_active(url);
        self.refresh_omnibox_from_tab();
        let _ = ctx;
    }

    pub(super) fn open_internal_page(&mut self, url: &str) {
        self.session.navigate_active(url.to_owned());
        self.refresh_omnibox_from_tab();
    }

    pub(super) fn open_settings_page(&mut self, section: Option<SettingsSection>) {
        if let Some(section) = section {
            self.settings_section = section;
        }
        self.open_internal_page(SETTINGS_URL);
    }

    pub(super) fn go_home(&mut self) {
        self.open_internal_page(NEWTAB_URL);
    }

    pub(super) fn go_back(&mut self) {
        if self.session.go_back() {
            self.refresh_omnibox_from_tab();
        }
    }

    pub(super) fn go_forward(&mut self) {
        if self.session.go_forward() {
            self.refresh_omnibox_from_tab();
        }
    }

    pub(super) fn reload_active(&mut self, ctx: &Context) {
        self.session.reload_active();
        if self
            .session
            .active_url()
            .starts_with("tessera://engine-pending")
        {
            self.show_toast(
                ctx,
                "Nothing to reload yet - Servo is not attached.",
                ToastKind::Info,
            );
        }
    }

    pub(super) fn select_space(&mut self, index: usize) {
        self.session.switch_space(index);
        self.refresh_omnibox_from_tab();
    }

    pub(super) fn select_tab(&mut self, index: usize) {
        self.session.select_tab(index);
        self.refresh_omnibox_from_tab();
    }

    pub(super) fn open_space(&mut self, index: usize) {
        self.session.open_space_with_new_tab(index);
        self.refresh_omnibox_from_tab();
    }

    pub(super) fn toggle_maximized(&mut self, ctx: &Context) {
        self.maximized = !self.maximized;
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.maximized));
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        let (new_tab, close_tab, focus_omni, toggle_sidebar, open_settings, prev_tab, next_tab) =
            ctx.input_mut(|input| {
                let prev = input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab);
                let next = input.consume_key(Modifiers::CTRL, Key::Tab);
                (
                    input.consume_key(Modifiers::CTRL, Key::T),
                    input.consume_key(Modifiers::CTRL, Key::W),
                    input.consume_key(Modifiers::CTRL, Key::L),
                    input.consume_key(Modifiers::CTRL, Key::B),
                    input.consume_key(Modifiers::CTRL, Key::Comma),
                    prev,
                    next,
                )
            });

        if new_tab {
            self.new_tab(ctx, true);
        }
        if close_tab {
            self.close_active_tab(ctx);
        }
        if focus_omni {
            self.focus_omnibox = true;
        }
        if toggle_sidebar {
            self.sidebar_visible = !self.sidebar_visible;
        }
        if open_settings {
            self.open_settings_page(None);
        }
        if prev_tab {
            self.session.cycle_tab(false);
            self.refresh_omnibox_from_tab();
        }
        if next_tab {
            self.session.cycle_tab(true);
            self.refresh_omnibox_from_tab();
        }
    }

    fn paint_toast(&mut self, ctx: &Context) {
        let Some(toast) = self.toast.clone() else {
            return;
        };
        let now = self.now(ctx);
        if now >= toast.expires_at {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(150));

        let p = self.palette.clone();
        let edge = match toast.kind {
            ToastKind::Info | ToastKind::Warning => p.border_strong,
            ToastKind::Error => p.text_secondary,
        };
        let area = egui::Area::new(egui::Id::unique("tessera_toast"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-20.0, -18.0]);
        area.show(ctx, |ui| {
            egui::Frame::NONE
                .fill(p.elevated)
                .stroke(Stroke::new(1.0, edge))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    let galley = ui.painter().layout(
                        toast.message.clone(),
                        theme::font(12.5),
                        p.text_primary,
                        420.0,
                    );
                    let (text_rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
                    ui.painter().galley(text_rect.min, galley, p.text_primary);
                });
        });
    }
}

impl eframe::App for TesseraApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_shortcuts(&ctx);
        self.sync_omnibox();

        let palette = self.palette.clone();
        let metrics = self.metrics;

        // One merged title + tab bar.
        egui::Panel::top("tessera_titlebar")
            .exact_size(metrics.title_h)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(palette.bg))
            .show(ui, |ui| self.title_bar_ui(ui));

        if self.sidebar_visible {
            egui::Panel::left("tessera_sidebar")
                .resizable(false)
                .exact_size(metrics.sidebar_w)
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(palette.bg))
                .show(ui, |ui| self.sidebar_ui(ui));
        }

        egui::Panel::top("tessera_toolbar")
            .exact_size(metrics.toolbar_h)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(palette.bg))
            .show(ui, |ui| self.toolbar_ui(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette.bg))
            .show(ui, |ui| self.content_ui(ui));

        self.paint_toast(&ctx);
    }
}
