/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Local UI state for the Ren-Browser → GPUI prototype.
//!
//! Ren's interface read browser/session/web-engine state each frame. This
//! prototype has no web engine: [`AppState`] owns an in-memory [`Tabs`] model,
//! fixtures for extensions/actions, a local navigation history used only by the
//! demo page card, and the immediate-mode [`UiState`] (palette transition,
//! overlays, text editing focus). All transitions live here so they can be
//! unit-tested without a window.

use std::collections::HashMap;
use std::time::Instant;

use crate::model::{
    display_title, format_bytes, percent_encode, resolve_input, BrowserUrl, Settings, TabId,
    TabKind, Tabs, WorkspaceId,
};

use super::paint::{HitState, UiRect};
use super::theme::{lerp_palette, Color32, Palette};
use super::TOAST_LIFETIME;

/// What the interface asks the local browser state to do.
#[derive(Clone, Debug, PartialEq)]
pub enum UiAction {
    Activate(TabId),
    Close(TabId),
    Navigate(String),
    OpenInNewTab(String),
    Back,
    Forward,
    Reload,
    ReloadTab(TabId),
    OpenCommandBar,
    EditUrl,
    SwitchWorkspace(WorkspaceId),
    AddWorkspace,
    DeleteWorkspace(WorkspaceId),
    RenameWorkspace(WorkspaceId, String),
    SetWorkspaceIcon(WorkspaceId, String),
    SetWorkspaceHue(WorkspaceId, f32),
    SetTabKind(TabId, TabKind),
    MoveTabToWorkspace(TabId, WorkspaceId),
    UnloadTab(TabId),
    DuplicateTab(TabId),
    CloseOtherTabs(TabId),
    ToggleCompact,
    WindowDrag,
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    CommandBarChoose(usize),
    TogglePanel(Panel),
    ClosePanel,
    OpenTabMenu(TabId),
    OpenWorkspaceMenu(WorkspaceId),
    OpenPageMenu,
    CloseMenus,
    ExtensionAction(String),
    ExtensionSetEnabled(String, bool),
    ExtensionRemove(String),
    ExtensionOptions(String),
    ExtensionInstallFromFile,
    ExtensionOpenFolder,
    PageCommand(PageCommand),
    ExtensionMenuItem(String, String),
    SelectToggle(usize),
    SelectSubmitCurrent,
    SelectDismiss,
    DialogRespond(bool),
    AuthRespond(Option<(String, String)>),
    ClosePopup,
    /// Honest local-only notice shown as a toast (for sidebar affordances
    /// whose real feature is not built in this prototype).
    LocalNotice(String),
    SettingsChanged(Settings),
    ClearCookies,
    ClearCache,
    FocusContent,
    FocusField(EditField),
    CloseCommandBar,
    // Demo-card buttons that open local fixtures (no engine involved).
    DemoAlert,
    DemoPrompt,
    DemoAuth,
    DemoSelect,
    DemoToast,
    DemoLoad,
    DemoPopup,
}

/// Sidebar panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Extensions,
    Settings,
}

/// Text field that can own keyboard input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditField {
    Address,
    CommandBar,
    DialogInput,
    AuthUsername,
    AuthPassword,
    HomeUrl,
    WorkspaceName(WorkspaceId),
}

/// Slider that can be dragged.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SliderKind {
    UnloadAfterMinutes,
    LowMemoryPercent,
    WorkspaceHue(WorkspaceId),
}

/// Mouse buttons consumed by the event layer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MouseButtonKind {
    Left,
    Right,
    Middle,
}

/// An installed extension as the Extensions panel shows it (local fixture).
#[derive(Clone, Debug, PartialEq)]
pub struct ExtensionEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub has_options: bool,
    pub warnings: Vec<String>,
    pub rule_count: usize,
}

/// An extension's toolbar button.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionButton {
    pub ext_id: String,
    pub title: String,
    pub badge: String,
    pub badge_color: Color32,
    pub enabled: bool,
}

/// A context-menu item contributed by an extension.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtensionMenuItem {
    pub ext_id: String,
    pub item_id: String,
    pub title: String,
}

/// Local stand-in for Servo's `ContextMenuAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageCommand {
    Back,
    Forward,
    Reload,
    NewTab,
    CopyAddress,
}

/// One row of the page context menu.
#[derive(Clone, Debug, PartialEq)]
pub enum PageMenuItem {
    Item {
        label: String,
        action: PageCommand,
        enabled: bool,
    },
    Separator,
}

/// The page's right-click menu (local model).
#[derive(Clone, Debug, PartialEq)]
pub struct PageMenu {
    pub tab_id: Option<TabId>,
    pub items: Vec<PageMenuItem>,
    pub extension_items: Vec<ExtensionMenuItem>,
    pub pos: (f32, f32),
}

/// The tab context menu opened from a sidebar tab row/tile.
#[derive(Clone, Debug, PartialEq)]
pub struct TabMenu {
    pub tab_id: TabId,
    pub pos: (f32, f32),
}

/// The workspace context menu opened from the footer switcher.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceMenu {
    pub workspace_id: WorkspaceId,
    pub pos: (f32, f32),
}

/// One option in a `<select>`-style popup.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectOption {
    pub id: usize,
    pub label: String,
    pub disabled: bool,
    pub indent: f32,
}

/// Option or optgroup row in the select popup.
#[derive(Clone, Debug, PartialEq)]
pub enum SelectEntry {
    Group(String),
    Option(SelectOption),
}

/// Local stand-in for Servo's `SelectElement` + its anchor rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectPopup {
    pub entries: Vec<SelectEntry>,
    pub multiple: bool,
    pub selected: Vec<usize>,
    pub anchor: UiRect,
}

impl SelectPopup {
    /// Iterates the option rows in display order.
    pub fn options(&self) -> impl Iterator<Item = &SelectOption> {
        self.entries.iter().filter_map(|entry| match entry {
            SelectEntry::Option(option) => Some(option),
            SelectEntry::Group(_) => None,
        })
    }

    /// Label of a selected option id, if present.
    pub fn label_of(&self, id: usize) -> Option<&str> {
        self.options()
            .find(|option| option.id == id)
            .map(|option| option.label.as_str())
    }
}

/// Kind of local page dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKind {
    Alert,
    Prompt,
}

/// A page dialog (local model of Servo's `SimpleDialog`).
#[derive(Clone, Debug, PartialEq)]
pub struct DialogState {
    pub kind: DialogKind,
    pub message: String,
    pub origin: String,
    pub input: String,
}

impl DialogState {
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// An HTTP sign-in request (local fixture model).
#[derive(Clone, Debug, PartialEq)]
pub struct AuthState {
    pub host: String,
    pub username: String,
    pub password: String,
}

/// A transient notification.
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub text: String,
    pub error: bool,
    pub shown_at: f64,
}

/// Command-bar state.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandBar {
    pub text: String,
    /// Open the result in a new tab (Ctrl+T) rather than the current one.
    pub new_tab: bool,
    pub selected: usize,
    pub just_opened: bool,
}

/// The extension popup placeholder shown over the page.
#[derive(Clone, Debug, PartialEq)]
pub struct PopupView {
    pub ext_id: String,
    pub title: String,
    /// Size in points.
    pub size: (f32, f32),
    pub anchor: UiRect,
}

/// A command-bar suggestion row.
#[derive(Clone, Debug, PartialEq)]
pub enum Suggestion {
    Go(String),
    Search(String),
    Tab(TabId, String),
}

/// Computes the command-bar suggestion rows from the raw input.
pub fn command_suggestions(tabs: &Tabs, text: &str) -> Vec<Suggestion> {
    let query = text.trim();
    let mut suggestions = Vec::new();
    if query.is_empty() {
        return suggestions;
    }
    if crate::model::looks_like_url(query) {
        suggestions.push(Suggestion::Go(query.to_owned()));
        suggestions.push(Suggestion::Search(query.to_owned()));
    } else {
        suggestions.push(Suggestion::Search(query.to_owned()));
    }
    let lower = query.to_lowercase();
    for tab in &tabs.tabs {
        if suggestions.len() >= 8 {
            break;
        }
        if tab.title.to_lowercase().contains(&lower)
            || tab.url.as_str().to_lowercase().contains(&lower)
        {
            suggestions.push(Suggestion::Tab(tab.id, tab.title.clone()));
        }
    }
    suggestions
}

/// Everything the interface reads to draw a frame.
pub struct View<'a> {
    pub tabs: &'a Tabs,
    pub settings: &'a Settings,
    pub extensions: &'a [ExtensionEntry],
    pub actions: &'a [ActionButton],
    pub memory: Option<u64>,
    pub loaded_tabs: usize,
    pub popup: Option<PopupView>,
    pub maximized: bool,
    pub time: f64,
}

/// Interface state that lives across frames (Ren's `UiState` with local edits).
pub struct UiState {
    pub palette: Palette,
    palette_from: Palette,
    palette_hue: f32,
    palette_changed_at: f64,
    pub url_text: String,
    pub url_editing: bool,
    pub focus_url: bool,
    pub command_bar: Option<CommandBar>,
    pub panel: Option<Panel>,
    pub page_menu: Option<PageMenu>,
    pub tab_menu: Option<TabMenu>,
    pub workspace_menu: Option<WorkspaceMenu>,
    pub select: Option<SelectPopup>,
    pub dialog: Option<DialogState>,
    pub auth: Option<AuthState>,
    pub tooltip: Option<String>,
    pub toasts: Vec<Toast>,
    pub status_text: Option<String>,
    /// Where the page is drawn, in points.
    pub content_rect: UiRect,
    /// Where the extension popup's page is drawn, in points.
    pub popup_rect: Option<UiRect>,
    /// Interface elements floating over the page this frame.
    pub overlay_rects: Vec<UiRect>,
    /// Keyboard input goes to the page rather than the interface.
    pub content_focused: bool,
    /// 0 = hidden, 1 = shown. Only used in compact mode.
    pub sidebar_reveal: f32,
    pub renaming_workspace: Option<(WorkspaceId, String)>,
    /// Where the clicked extension button is, for popup placement.
    pub action_anchor: Option<(String, UiRect)>,
    /// Focused text field and caret position (in chars from the start).
    pub active_field: Option<EditField>,
    pub caret: usize,
    /// Address-bar text is fully selected (set on programmatic focus, so
    /// the next typed character replaces it, like Ren's egui TextEdit).
    pub url_select_all: bool,
    /// Scroll offsets for the tab list and the open panel.
    pub tab_scroll: f32,
    pub panel_scroll: f32,
    /// Extension action rectangles measured by the last sidebar paint.
    pub action_rects: Vec<(String, UiRect)>,
    /// Last pointer-down position in window points (used for menu anchors).
    pub press_pos: (f32, f32),
    /// Pointer position in window points.
    pub pointer: Option<(f32, f32)>,
}

impl UiState {
    pub fn new(hue: f32) -> Self {
        let palette = Palette::for_hue(hue);
        Self {
            palette,
            palette_from: palette,
            palette_hue: hue,
            palette_changed_at: f64::NEG_INFINITY,
            url_text: String::new(),
            url_editing: false,
            focus_url: false,
            command_bar: None,
            panel: None,
            page_menu: None,
            tab_menu: None,
            workspace_menu: None,
            select: None,
            dialog: None,
            auth: None,
            tooltip: None,
            toasts: Vec::new(),
            status_text: None,
            content_rect: UiRect::new(0.0, 0.0, 800.0, 600.0),
            popup_rect: None,
            overlay_rects: Vec::new(),
            content_focused: false,
            sidebar_reveal: 0.0,
            renaming_workspace: None,
            action_anchor: None,
            active_field: None,
            caret: 0,
            url_select_all: false,
            tab_scroll: 0.0,
            panel_scroll: 0.0,
            action_rects: Vec::new(),
            press_pos: (0.0, 0.0),
            pointer: None,
        }
    }

    /// Shows a toast, keeping at most four (Ren's limit).
    pub fn toast(&mut self, text: impl Into<String>, error: bool, now: f64) {
        self.toasts.push(Toast {
            text: text.into(),
            error,
            shown_at: now,
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    /// Opens the command bar with `initial` text.
    pub fn open_command_bar(&mut self, new_tab: bool, initial: String, caret: usize) {
        self.url_select_all = false;
        self.command_bar = Some(CommandBar {
            text: initial,
            new_tab,
            selected: 0,
            just_opened: true,
        });
        self.active_field = Some(EditField::CommandBar);
        self.caret = caret;
        self.content_focused = false;
    }

    /// Whether a point (in points) should go to the page rather than the interface.
    pub fn point_is_in_page(&self, x: f32, y: f32) -> bool {
        self.content_rect.contains(x, y)
            && !self.overlay_rects.iter().any(|rect| rect.contains(x, y))
            && self.popup_rect.is_none_or(|rect| !rect.contains(x, y))
    }

    /// Advances the hue palette transition; returns whether it is still animating.
    pub(super) fn update_palette(&mut self, hue: f32, time: f64) -> bool {
        if (hue - self.palette_hue).abs() > f32::EPSILON {
            self.palette_from = self.palette;
            self.palette_hue = hue;
            self.palette_changed_at = time;
        }
        let t = ((time - self.palette_changed_at) / 0.35).clamp(0.0, 1.0) as f32;
        let target = Palette::for_hue(hue);
        let eased = 1.0 - (1.0 - t).powi(3);
        self.palette = lerp_palette(&self.palette_from, &target, eased);
        t < 1.0
    }

    /// Drops toast entries older than [`TOAST_LIFETIME`].
    fn expire_toasts(&mut self, time: f64) {
        self.toasts
            .retain(|toast| time - toast.shown_at < TOAST_LIFETIME);
    }
}

/// One entry of the demo navigation history.
#[derive(Clone, Debug, PartialEq)]
pub struct DemoEntry {
    pub url: String,
    pub title: String,
}

/// Per-tab demo navigation history (Ren histories are per-webview).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DemoHistory {
    pub(super) entries: Vec<DemoEntry>,
    pub(super) index: usize,
}

/// In-flight simulated page load.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PendingLoad {
    tab: TabId,
    started_at: f64,
    done_at: f64,
    blocked: u32,
}

/// Simulated timestamped page load counted by the demo card and spinner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveLoad {
    pub tab: TabId,
    pub progress: f32,
}

/// Whole prototype application state (pure model + UI state).
pub struct AppState {
    pub tabs: Tabs,
    pub settings: Settings,
    pub ui: UiState,
    pub extensions: Vec<ExtensionEntry>,
    pub action_buttons: Vec<ActionButton>,
    pub popup: Option<PopupView>,
    pub memory: Option<u64>,
    pub time: f64,
    pub maximized: bool,
    pub overlay_snapshot: Vec<UiRect>,
    /// Hit regions and layout recorded by the most recent paint pass.
    pub hits: HitState,
    /// Pointer for hit testing/hover (mirrors `ui.pointer`).
    pub pointer: Option<(f32, f32)>,
    /// Slider currently being dragged, with its track rectangle.
    pub dragging: Option<(SliderKind, UiRect)>,
    /// Per-tab demo navigation histories (only used by the mock page card).
    pub(super) histories: HashMap<TabId, DemoHistory>,
    /// True when something changed since the event layer last notified GPUI.
    pub dirty: bool,
    pub(super) pending_loads: HashMap<TabId, PendingLoad>,
    started: Instant,
    /// Test hook: allows deterministic `tick` without a real clock.
    clock_override: Option<f64>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// Creates the seeded demo state.
    pub fn new() -> Self {
        let mut tabs = Tabs::new();
        let home = tabs.active_workspace;
        let research = tabs.add_workspace("Research", "✦", 138.0);

        // A tab in the second workspace so the switcher has somewhere to go.
        let _ = tabs.switch_workspace(research);
        let research_tab = tabs.open_tab(
            url_or_fixture("https://duckduckgo.com/"),
            TabKind::Normal,
            None,
        );
        if let Some(tab) = tabs.get_mut(research_tab) {
            tab.title = "DuckDuckGo — demo".to_owned();
        }

        let _ = tabs.switch_workspace(home);
        let essential = tabs.open_tab(
            url_or_fixture("https://doc.rust-lang.org/book/"),
            TabKind::Essential,
            None,
        );
        if let Some(tab) = tabs.get_mut(essential) {
            tab.title = "The Rust Programming Language".to_owned();
        }
        let pinned = tabs.open_tab(url_or_fixture("https://github.com/"), TabKind::Pinned, None);
        if let Some(tab) = tabs.get_mut(pinned) {
            tab.title = "GitHub — demo page".to_owned();
        }
        let normal = tabs.open_tab(
            url_or_fixture("https://example.org/"),
            TabKind::Normal,
            None,
        );
        if let Some(tab) = tabs.get_mut(normal) {
            tab.title = "Example Domain".to_owned();
            tab.blocked_requests = 3;
        }

        let mut histories: HashMap<TabId, DemoHistory> = HashMap::new();
        if let Some(tab) = tabs.active() {
            histories.insert(
                tab.id,
                DemoHistory {
                    entries: vec![DemoEntry {
                        url: tab.url.as_str().to_owned(),
                        title: tab.title.clone(),
                    }],
                    index: 0,
                },
            );
        }

        let hue = tabs.current_workspace().map_or(258.0, |ws| ws.hue);
        let settings = Settings {
            // The prototype ships with the memory readout visible so the
            // footer fixture can be inspected immediately.
            show_memory: true,
            ..Settings::default()
        };

        let extensions = vec![
            ExtensionEntry {
                id: "demo-reader@local".to_owned(),
                name: "Demo Reader".to_owned(),
                version: "1.2.0".to_owned(),
                description: "Local fixture. No extension runtime is attached in this prototype."
                    .to_owned(),
                enabled: true,
                has_options: true,
                warnings: Vec::new(),
                rule_count: 42,
            },
            ExtensionEntry {
                id: "focus-mask@local".to_owned(),
                name: "Focus Mask".to_owned(),
                version: "0.4.1".to_owned(),
                description: "Local fixture with a warning to exercise the warning row.".to_owned(),
                enabled: false,
                has_options: false,
                warnings: vec!["Demo warning — fixture data only.".to_owned()],
                rule_count: 0,
            },
        ];
        let action_buttons = vec![
            ActionButton {
                ext_id: "demo-reader@local".to_owned(),
                title: "Demo Reader".to_owned(),
                badge: "3".to_owned(),
                badge_color: Color32::from_rgb(0xF0, 0x6A, 0x6A),
                enabled: true,
            },
            ActionButton {
                ext_id: "focus-mask@local".to_owned(),
                title: "Focus Mask (disabled)".to_owned(),
                badge: String::new(),
                badge_color: Color32::from_rgb(0x50, 0x8C, 0xF0),
                enabled: false,
            },
        ];

        let mut state = Self {
            tabs,
            settings,
            ui: UiState::new(hue),
            extensions,
            action_buttons,
            popup: None,
            memory: Some(412 * 1024 * 1024),
            time: 0.0,
            maximized: false,
            overlay_snapshot: Vec::new(),
            hits: HitState::default(),
            pointer: None,
            dragging: None,
            histories,
            dirty: true,
            pending_loads: HashMap::new(),
            started: Instant::now(),
            clock_override: None,
        };
        state.update_nav_flags();
        state
    }

    /// Applies an elapsed-time value to the demo clock and completes any
    /// simulated page load that finished.
    pub fn tick(&mut self, now: f64) {
        self.time = now;
        let done: Vec<TabId> = self
            .pending_loads
            .iter()
            .filter(|(_, load)| now >= load.done_at)
            .map(|(id, _)| *id)
            .collect();
        let completed = done.len();
        for id in done {
            if let Some(load) = self.pending_loads.remove(&id) {
                if let Some(tab) = self.tabs.get_mut(load.tab) {
                    tab.loading = false;
                    tab.loaded = true;
                    tab.crashed = None;
                    tab.blocked_requests = load.blocked;
                }
            }
        }
        if completed > 0 {
            self.update_nav_flags();
            self.dirty = true;
        }
        self.ui.expire_toasts(now);
    }

    /// Synchronises `time` with the real monotonic clock and advances timers.
    pub fn advance_clock(&mut self) {
        if let Some(fixed) = self.clock_override {
            self.tick(fixed);
            return;
        }
        let now = self.started.elapsed().as_secs_f64();
        self.tick(now);
    }

    /// Test helper: fixes the clock and ticks once.
    #[cfg(test)]
    pub fn set_time(&mut self, now: f64) {
        self.clock_override = Some(now);
        self.tick(now);
    }

    /// Simulated load progress for the active tab, if a load is running.
    pub fn active_load(&self) -> Option<ActiveLoad> {
        let active = self.tabs.active_id()?;
        let load = self.pending_loads.get(&active)?;
        let started_at = load.started_at;
        let total = (load.done_at - started_at).max(0.001);
        let progress = ((self.time - started_at) / total).clamp(0.0, 1.0) as f32;
        Some(ActiveLoad {
            tab: active,
            progress,
        })
    }

    /// Returns whether a simulated load is still running for any tab.
    pub fn load_running(&self) -> bool {
        self.pending_loads
            .values()
            .any(|load| self.time < load.done_at)
    }

    /// Records whether anything changed and clears the dirty flag.
    pub fn take_dirty(&mut self) -> bool {
        let dirty = self.dirty;
        self.dirty = false;
        dirty
    }

    /// Index of the active tab's current history entry (0 when none).
    pub fn active_history_index(&self) -> usize {
        self.tabs
            .active_id()
            .and_then(|id| self.histories.get(&id))
            .map_or(0, |history| history.index)
    }

    /// Number of entries in the active tab's history (0 when none).
    pub fn active_history_len(&self) -> usize {
        self.tabs
            .active_id()
            .and_then(|id| self.histories.get(&id))
            .map_or(0, |history| history.entries.len())
    }

    /// Seeds a one-entry history for `id` from `url` (new tabs).
    pub(super) fn seed_history(&mut self, id: TabId, url: &BrowserUrl) {
        self.histories.insert(
            id,
            DemoHistory {
                entries: vec![DemoEntry {
                    url: url.as_str().to_owned(),
                    title: display_title(url),
                }],
                index: 0,
            },
        );
        self.update_nav_flags();
    }

    /// Seeds the active tab's history from its current page when absent.
    fn ensure_active_history(&mut self) {
        let Some(tab) = self.tabs.active() else {
            return;
        };
        if self.histories.contains_key(&tab.id) {
            return;
        }
        let (id, entry) = (
            tab.id,
            DemoEntry {
                url: tab.url.as_str().to_owned(),
                title: tab.title.clone(),
            },
        );
        self.histories.insert(
            id,
            DemoHistory {
                entries: vec![entry],
                index: 0,
            },
        );
    }

    /// Restores the active tab's navigation flags from its history index.
    pub(super) fn update_nav_flags(&mut self) {
        let Some(id) = self.tabs.active_id() else {
            return;
        };
        let (can_back, can_forward) = self.histories.get(&id).map_or((false, false), |history| {
            (history.index > 0, history.index + 1 < history.entries.len())
        });
        if let Some(tab) = self.tabs.get_mut(id) {
            tab.can_go_back = can_back;
            tab.can_go_forward = can_forward;
        }
    }

    /// Replaces the active tab's history with a single entry for its page.
    pub fn reset_history_to_active(&mut self) {
        let Some(tab) = self.tabs.active() else {
            self.update_nav_flags();
            return;
        };
        let (id, entry) = (
            tab.id,
            DemoEntry {
                url: tab.url.as_str().to_owned(),
                title: tab.title.clone(),
            },
        );
        self.histories.insert(
            id,
            DemoHistory {
                entries: vec![entry],
                index: 0,
            },
        );
        self.update_nav_flags();
    }

    /// Pushes a new entry at the end of the active tab's history branch.
    /// Seeds the tab's current page first when it has no history yet, so
    /// callers must invoke this before navigating the tab to `url`.
    pub(super) fn record_history(&mut self, url: &BrowserUrl) {
        self.ensure_active_history();
        let entry = DemoEntry {
            url: url.as_str().to_owned(),
            title: display_title(url),
        };
        let Some(id) = self.tabs.active_id() else {
            return;
        };
        if let Some(history) = self.histories.get_mut(&id) {
            if history.index + 1 < history.entries.len() {
                history.entries.truncate(history.index + 1);
            }
            history.entries.push(entry);
            history.index = history.entries.len().saturating_sub(1);
        }
        self.update_nav_flags();
    }

    /// Resolves typed command-bar/address-bar input to a URL.
    pub(super) fn resolve_to_url(&self, text: &str) -> Option<BrowserUrl> {
        let resolved = resolve_input(text, &self.settings.search_url)?;
        BrowserUrl::parse(&resolved)
    }

    /// Starts a simulated load of `tab`, finishing after `secs` seconds.
    /// Replaces any in-flight load for the same tab; other tabs keep theirs.
    pub(super) fn begin_load(&mut self, tab: TabId, secs: f64, blocked: u32) {
        if let Some(entry) = self.tabs.get_mut(tab) {
            entry.loading = true;
            entry.loaded = true;
            entry.crashed = None;
        }
        let done_at = self.time + secs.max(0.05);
        self.pending_loads.insert(
            tab,
            PendingLoad {
                tab,
                started_at: self.time,
                done_at,
                blocked,
            },
        );
        self.dirty = true;
    }

    /// Web/job helper: blocked-request demo count for a URL scheme.
    pub(super) fn blocked_for(url: &BrowserUrl) -> u32 {
        if url.scheme() == "https" {
            3
        } else {
            0
        }
    }

    /// Opens the address-bar editor with the active tab's URL.
    pub fn focus_address_bar(&mut self) {
        let current = self
            .tabs
            .active()
            .map(|tab| tab.url.as_str().to_owned())
            .unwrap_or_default();
        if self.settings.compact_mode {
            let caret = current.chars().count();
            self.ui.open_command_bar(false, current, caret);
        } else {
            self.ui.url_text = current;
            self.ui.url_editing = true;
            self.ui.focus_url = true;
            self.ui.content_focused = false;
            self.ui.active_field = Some(EditField::Address);
            self.ui.caret = self.ui.url_text.chars().count();
            self.ui.url_select_all = true;
        }
        self.dirty = true;
    }

    // --- Pointer events -----------------------------------------------------

    /// Handles a mouse press at window coordinates `(x, y)`.
    pub fn mouse_down(
        &mut self,
        button: MouseButtonKind,
        x: f32,
        y: f32,
        click_count: u32,
        now: f64,
    ) {
        self.tick(now);
        self.ui.pointer = Some((x, y));
        self.pointer = Some((x, y));
        self.ui.press_pos = (x, y);

        // Command bar dim layer swallows clicks outside its box.
        if self.ui.command_bar.is_some() {
            let inside = self
                .hits
                .layout
                .command_bar_rect
                .is_some_and(|rect| rect.contains(x, y));
            if !inside {
                self.apply_action(UiAction::CloseCommandBar);
                return;
            }
        }
        // Modal dialogs only react to clicks inside the modal card.
        if self.ui.dialog.is_some() || self.ui.auth.is_some() {
            let inside = self
                .hits
                .layout
                .modal_rect
                .is_some_and(|rect| rect.contains(x, y));
            if !inside {
                return;
            }
        }
        // Select popups submit/dismiss on an outside press.
        if self.ui.select.is_some() {
            let inside = self
                .hits
                .layout
                .select_rect
                .is_some_and(|rect| rect.contains(x, y));
            if !inside {
                let multiple = self.ui.select.as_ref().is_some_and(|s| s.multiple);
                if multiple {
                    self.apply_action(UiAction::SelectSubmitCurrent);
                } else {
                    self.apply_action(UiAction::SelectDismiss);
                }
                return;
            }
        }
        // Menus dismiss on an outside press.
        if self.ui.page_menu.is_some()
            || self.ui.tab_menu.is_some()
            || self.ui.workspace_menu.is_some()
        {
            let inside = self
                .hits
                .layout
                .menu_rect
                .is_some_and(|rect| rect.contains(x, y));
            if !inside {
                self.apply_action(UiAction::CloseMenus);
                return;
            }
        }
        // Panels close on outside presses (footer and header-menu buttons
        // toggle themselves, so they are exempt).
        if self.ui.panel.is_some() {
            let inside = self
                .hits
                .layout
                .panel_rect
                .is_some_and(|rect| rect.contains(x, y));
            let footer = self.hits.layout.footer_rect;
            let in_footer = footer.w > 0.0 && footer.contains(x, y);
            let header_menu = self.hits.layout.header_menu_rect;
            let in_header_menu = header_menu.w > 0.0 && header_menu.contains(x, y);
            if !inside && !in_footer && !in_header_menu {
                self.apply_action(UiAction::ClosePanel);
            }
        }
        // Extension popup closes on an outside press that misses its anchor.
        if let Some(popup) = self.popup.clone() {
            let in_popup = self
                .hits
                .layout
                .popup_rect
                .is_some_and(|rect| rect.contains(x, y));
            let in_anchor = popup.anchor.contains(x, y);
            let on_action = self
                .ui
                .action_rects
                .iter()
                .any(|(_, rect)| rect.contains(x, y));
            if !in_popup && !in_anchor && !on_action {
                self.apply_action(UiAction::ClosePopup);
            }
        }

        let hit = self.hits.hit_at((x, y)).cloned();
        let Some(hit) = hit else {
            self.blur_non_modal_field();
            return;
        };

        match button {
            MouseButtonKind::Left => {
                if let Some(kind) = hit.slider {
                    self.blur_non_modal_field();
                    self.dragging = Some((kind, hit.rect));
                    self.apply_slider_at(kind, x, hit.rect);
                    return;
                }
                let action = if click_count >= 2 {
                    hit.double_click.clone().or_else(|| hit.click.clone())
                } else {
                    hit.click.clone()
                };
                if let Some(action) = action {
                    if !matches!(action, UiAction::FocusField(_)) {
                        self.blur_non_modal_field();
                    }
                    self.apply_action(action);
                } else {
                    self.blur_non_modal_field();
                }
            }
            MouseButtonKind::Right => {
                if let Some(action) = hit.right {
                    self.blur_non_modal_field();
                    self.apply_action(action);
                } else {
                    self.blur_non_modal_field();
                }
            }
            MouseButtonKind::Middle => {
                if let Some(action) = hit.middle {
                    self.apply_action(action);
                }
            }
        }
    }

    /// Handles a mouse release.
    pub fn mouse_up(&mut self, button: MouseButtonKind, x: f32, y: f32) {
        self.ui.pointer = Some((x, y));
        self.pointer = Some((x, y));
        if button == MouseButtonKind::Left && self.dragging.is_some() {
            self.dragging = None;
        }
    }

    /// Handles pointer movement; updates slider drags.
    pub fn mouse_move(&mut self, x: f32, y: f32, left_down: bool) {
        self.ui.pointer = Some((x, y));
        self.pointer = Some((x, y));
        if let Some((kind, track)) = self.dragging {
            if left_down {
                self.apply_slider_at(kind, x, track);
            } else {
                self.dragging = None;
            }
        }
    }

    /// Scrolls the tab list or open panel under `(x, y)` by `delta_px`
    /// (positive = wheel up).
    pub fn scroll(&mut self, x: f32, y: f32, delta_px: f32) {
        let layout = &self.hits.layout;
        if layout.tab_list_rect.contains(x, y) && layout.tab_list_rect.h > 0.0 {
            let max = layout.tab_list_max_scroll.max(0.0);
            self.ui.tab_scroll = (self.ui.tab_scroll - delta_px).clamp(0.0, max);
            self.dirty = true;
        } else if layout.panel_rect.is_some_and(|rect| rect.contains(x, y))
            && layout.panel_scroll_max > 0.0
        {
            let max = layout.panel_scroll_max;
            self.ui.panel_scroll = (self.ui.panel_scroll - delta_px).clamp(0.0, max);
            self.dirty = true;
        }
    }

    /// Applies a slider position (fraction of its track) to the model.
    fn apply_slider_at(&mut self, kind: SliderKind, x: f32, track: UiRect) {
        let t = super::paint::slider_fraction(track, x);
        match kind {
            SliderKind::UnloadAfterMinutes => {
                let minutes = (t * 120.0).round() as u32;
                if self.settings.unload_after_minutes != minutes {
                    self.settings.unload_after_minutes = minutes;
                    self.dirty = true;
                }
            }
            SliderKind::LowMemoryPercent => {
                let percent = 50 + (t * 49.0).round() as u32;
                if self.settings.low_memory_percent != percent {
                    self.settings.low_memory_percent = percent;
                    self.dirty = true;
                }
            }
            SliderKind::WorkspaceHue(id) => {
                let hue = (t * 360.0).clamp(0.0, 360.0);
                if let Some(ws) = self.tabs.workspace_mut(id) {
                    if (ws.hue - hue).abs() > f32::EPSILON {
                        ws.hue = hue;
                        self.dirty = true;
                    }
                }
            }
        }
    }

    // --- Text editing -------------------------------------------------------

    /// Applies a text-editing operation to the focused field.
    fn edit_active(&mut self, op: TextOp) -> bool {
        // Programmatic focus selects all address text: typing replaces it,
        // Backspace/Delete clears it, caret moves just drop the selection.
        if self.ui.active_field == Some(EditField::Address) && self.ui.url_select_all {
            match &op {
                TextOp::Insert(text) => {
                    self.ui.url_text = text.clone();
                    self.ui.caret = self.ui.url_text.chars().count();
                    self.ui.url_select_all = false;
                    self.dirty = true;
                    return true;
                }
                TextOp::Backspace | TextOp::Delete => {
                    self.ui.url_text.clear();
                    self.ui.caret = 0;
                    self.ui.url_select_all = false;
                    self.dirty = true;
                    return true;
                }
                _ => {
                    self.ui.url_select_all = false;
                }
            }
        }
        let caret = &mut self.ui.caret;
        let changed = match self.ui.active_field {
            Some(EditField::Address) => edit_text(&mut self.ui.url_text, caret, &op),
            Some(EditField::CommandBar) => match self.ui.command_bar.as_mut() {
                Some(bar) => edit_text(&mut bar.text, caret, &op),
                None => false,
            },
            Some(EditField::DialogInput) => match self.ui.dialog.as_mut() {
                Some(dialog) => edit_text(&mut dialog.input, caret, &op),
                None => false,
            },
            Some(EditField::AuthUsername) => match self.ui.auth.as_mut() {
                Some(auth) => edit_text(&mut auth.username, caret, &op),
                None => false,
            },
            Some(EditField::AuthPassword) => match self.ui.auth.as_mut() {
                Some(auth) => edit_text(&mut auth.password, caret, &op),
                None => false,
            },
            Some(EditField::HomeUrl) => edit_text(&mut self.settings.home_url, caret, &op),
            Some(EditField::WorkspaceName(id)) => {
                let matches = self
                    .ui
                    .renaming_workspace
                    .as_ref()
                    .is_some_and(|(wid, _)| *wid == id);
                if matches {
                    match self.ui.renaming_workspace.as_mut() {
                        Some((_, buffer)) => edit_text(buffer, caret, &op),
                        None => false,
                    }
                } else {
                    false
                }
            }
            None => false,
        };
        if changed {
            self.dirty = true;
        }
        changed
    }

    /// Ends editing for non-modal fields (clicking elsewhere / pressing Esc).
    pub(super) fn blur_non_modal_field(&mut self) {
        match self.ui.active_field {
            Some(EditField::Address) => {
                if self.ui.url_editing {
                    self.ui.url_editing = false;
                    self.dirty = true;
                }
                self.ui.url_select_all = false;
                self.ui.active_field = None;
            }
            Some(EditField::HomeUrl) => {
                self.ui.active_field = None;
                self.dirty = true;
            }
            Some(EditField::WorkspaceName(id)) => {
                self.commit_rename_buffer(id);
                self.ui.active_field = None;
            }
            _ => {}
        }
    }

    /// Commits the workspace rename buffer if it is non-empty.
    pub(super) fn commit_rename_buffer(&mut self, id: WorkspaceId) {
        if let Some((wid, buffer)) = self.ui.renaming_workspace.clone() {
            if wid == id {
                let name = buffer.trim();
                if !name.is_empty() {
                    let current = self
                        .tabs
                        .workspace(id)
                        .map(|workspace| workspace.name.clone());
                    if current.as_deref() != Some(name) {
                        let _ = self.tabs.rename_workspace(id, name.to_owned());
                        self.dirty = true;
                    }
                }
            }
        }
    }

    // --- Keyboard -----------------------------------------------------------

    /// Handles a key press delivered by GPUI.
    pub fn key(&mut self, key: &KeyPress, now: f64) {
        self.tick(now);
        let k = key.key.to_ascii_lowercase();

        // Browser shortcuts win over text fields (Ren applies them before egui).
        if key.ctrl && key.alt {
            if k == "c" {
                self.apply_action(UiAction::ToggleCompact);
                return;
            }
        } else if key.ctrl {
            if self.handle_ctrl_shortcut(&k, key.shift) {
                return;
            }
        } else if key.alt {
            match k.as_str() {
                "left" => {
                    self.apply_action(UiAction::Back);
                    return;
                }
                "right" => {
                    self.apply_action(UiAction::Forward);
                    return;
                }
                "d" => {
                    self.focus_address_bar();
                    return;
                }
                _ => {}
            }
        }
        match k.as_str() {
            "f5" => {
                self.apply_action(UiAction::Reload);
                return;
            }
            "f6" => {
                self.focus_address_bar();
                return;
            }
            _ => {}
        }

        // Modal dialog owns Enter/Escape and its prompt input.
        if self.ui.dialog.is_some() {
            match k.as_str() {
                "escape" => self.apply_action(UiAction::DialogRespond(false)),
                "enter" => self.apply_action(UiAction::DialogRespond(true)),
                _ => {
                    if self.ui.active_field == Some(EditField::DialogInput) {
                        self.edit_key(key, &k);
                    }
                }
            }
            return;
        }
        if self.ui.auth.is_some() {
            match k.as_str() {
                "escape" => self.apply_action(UiAction::AuthRespond(None)),
                "enter" => self.submit_auth(),
                "tab" => {
                    self.ui.active_field = match self.ui.active_field {
                        Some(EditField::AuthUsername) => Some(EditField::AuthPassword),
                        _ => Some(EditField::AuthUsername),
                    };
                    self.place_caret_at_end();
                    self.dirty = true;
                }
                _ => {
                    if matches!(
                        self.ui.active_field,
                        Some(EditField::AuthUsername | EditField::AuthPassword)
                    ) {
                        self.edit_key(key, &k);
                    }
                }
            }
            return;
        }
        // Command bar owns all keys while open.
        if self.ui.command_bar.is_some() {
            match k.as_str() {
                "escape" => self.apply_action(UiAction::CloseCommandBar),
                "enter" => self.command_bar_choose(),
                "up" => {
                    if let Some(bar) = self.ui.command_bar.as_mut() {
                        bar.selected = bar.selected.saturating_sub(1);
                        self.dirty = true;
                    }
                }
                "down" => {
                    let count = command_suggestions(
                        &self.tabs,
                        self.ui
                            .command_bar
                            .as_ref()
                            .map_or("", |bar| bar.text.as_str()),
                    )
                    .len();
                    if let Some(bar) = self.ui.command_bar.as_mut() {
                        let max = count.saturating_sub(1);
                        bar.selected = (bar.selected + 1).min(max);
                        self.dirty = true;
                    }
                }
                _ => {
                    if self.edit_key(key, &k) {
                        if let Some(bar) = self.ui.command_bar.as_mut() {
                            bar.selected = 0;
                        }
                    }
                }
            }
            return;
        }

        // Address bar editing.
        if self.ui.url_editing {
            match k.as_str() {
                "escape" => {
                    self.ui.url_editing = false;
                    self.ui.active_field = None;
                    self.ui.content_focused = true;
                    self.dirty = true;
                }
                "enter" => {
                    let text = self.ui.url_text.trim().to_owned();
                    self.ui.url_editing = false;
                    self.ui.active_field = None;
                    if text.is_empty() {
                        self.ui.content_focused = true;
                        self.dirty = true;
                    } else {
                        self.apply_action(UiAction::Navigate(text));
                    }
                }
                _ => {
                    self.edit_key(key, &k);
                }
            }
            return;
        }

        // Remaining text fields (home page setting, workspace rename).
        if matches!(
            self.ui.active_field,
            Some(EditField::HomeUrl | EditField::WorkspaceName(_))
        ) {
            match k.as_str() {
                "enter" => {
                    if let Some(EditField::WorkspaceName(id)) = self.ui.active_field {
                        self.commit_rename_buffer(id);
                    }
                    self.ui.active_field = None;
                    self.dirty = true;
                }
                "escape" => {
                    if let Some(EditField::WorkspaceName(id)) = self.ui.active_field {
                        self.commit_rename_buffer(id);
                    }
                    self.ui.active_field = None;
                    self.apply_action(UiAction::CloseMenus);
                }
                _ => {
                    self.edit_key(key, &k);
                }
            }
            return;
        }

        if k == "escape" {
            self.handle_escape();
        }
    }

    /// Handles Ctrl+<key> shortcuts; returns whether the key was consumed.
    fn handle_ctrl_shortcut(&mut self, k: &str, shift: bool) -> bool {
        match k {
            "t" if shift => {
                let now = self.time;
                self.ui.toast(
                    "Reopen closed tab is not modelled in this local prototype",
                    false,
                    now,
                );
                self.dirty = true;
            }
            "t" => self.apply_action(UiAction::OpenCommandBar),
            "l" => self.focus_address_bar(),
            "w" => {
                if let Some(id) = self.tabs.active_id() {
                    self.apply_action(UiAction::Close(id));
                }
            }
            "r" => self.apply_action(UiAction::Reload),
            "e" if shift => self.apply_action(UiAction::TogglePanel(Panel::Extensions)),
            "," => self.apply_action(UiAction::TogglePanel(Panel::Settings)),
            "d" if shift => {
                if let Some(id) = self.tabs.active_id() {
                    let kind = match self.tabs.get(id).map(|tab| tab.kind) {
                        Some(TabKind::Normal) => TabKind::Pinned,
                        _ => TabKind::Normal,
                    };
                    self.apply_action(UiAction::SetTabKind(id, kind));
                }
            }
            "tab" => {
                let order = self.tabs.switch_order();
                if let Some(current) = self.tabs.active_id() {
                    if let Some(index) = order.iter().position(|id| *id == current) {
                        if order.len() > 1 {
                            let next = if shift {
                                (index + order.len() - 1) % order.len()
                            } else {
                                (index + 1) % order.len()
                            };
                            let target = order[next];
                            self.apply_action(UiAction::Activate(target));
                        }
                    }
                }
            }
            "=" | "+" | "-" | "0" => {
                // Zoom is not modelled (no page engine); consume silently.
            }
            digit if digit.len() == 1 => {
                if let Some(byte) = digit.as_bytes().first() {
                    if byte.is_ascii_digit() && *byte != b'0' {
                        let order = self.tabs.switch_order();
                        let n = usize::from(byte - b'0');
                        let target = if n == 9 {
                            order.last().copied()
                        } else {
                            order.get(n - 1).copied()
                        };
                        if let Some(id) = target {
                            self.apply_action(UiAction::Activate(id));
                        }
                    } else {
                        return false;
                    }
                }
            }
            _ => return false,
        }
        true
    }

    /// Applies a text-producing or editing key to the focused field.
    fn edit_key(&mut self, key: &KeyPress, k: &str) -> bool {
        match k {
            "backspace" => self.edit_active(TextOp::Backspace),
            "delete" => self.edit_active(TextOp::Delete),
            "left" => self.edit_active(TextOp::Left),
            "right" => self.edit_active(TextOp::Right),
            "home" => self.edit_active(TextOp::Home),
            "end" => self.edit_active(TextOp::End),
            _ => {
                if key.ctrl || key.alt || key.platform {
                    return false;
                }
                let typed = key
                    .key_char
                    .clone()
                    .or_else(|| (k == "space").then(|| " ".to_owned()));
                match typed {
                    Some(text) if !text.is_empty() && !text.chars().any(char::is_control) => {
                        self.edit_active(TextOp::Insert(text))
                    }
                    _ => false,
                }
            }
        }
    }

    /// Serializes and submits the current sign-in fields.
    fn submit_auth(&mut self) {
        let credentials = self
            .ui
            .auth
            .as_ref()
            .map(|auth| (auth.username.clone(), auth.password.clone()));
        if let Some(credentials) = credentials {
            self.apply_action(UiAction::AuthRespond(Some(credentials)));
        }
    }

    /// Moves the caret to the end of the focused field's text.
    fn place_caret_at_end(&mut self) {
        let len = match self.ui.active_field {
            Some(EditField::Address) => Some(self.ui.url_text.chars().count()),
            Some(EditField::CommandBar) => self
                .ui
                .command_bar
                .as_ref()
                .map(|bar| bar.text.chars().count()),
            Some(EditField::DialogInput) => self
                .ui
                .dialog
                .as_ref()
                .map(|dialog| dialog.input.chars().count()),
            Some(EditField::AuthUsername) => self
                .ui
                .auth
                .as_ref()
                .map(|auth| auth.username.chars().count()),
            Some(EditField::AuthPassword) => self
                .ui
                .auth
                .as_ref()
                .map(|auth| auth.password.chars().count()),
            Some(EditField::HomeUrl) => Some(self.settings.home_url.chars().count()),
            Some(EditField::WorkspaceName(id)) => self
                .ui
                .renaming_workspace
                .as_ref()
                .filter(|(wid, _)| *wid == id)
                .map(|(_, buffer)| buffer.chars().count()),
            None => None,
        };
        if let Some(len) = len {
            self.ui.caret = len;
        }
    }

    /// Chooses the selected command-bar suggestion and closes the bar.
    pub fn command_bar_choose(&mut self) {
        let Some(bar) = self.ui.command_bar.clone() else {
            return;
        };
        let suggestions = command_suggestions(&self.tabs, &bar.text);
        let chosen = suggestions.get(bar.selected).cloned();
        let action = match chosen {
            Some(Suggestion::Go(text)) => Some(if bar.new_tab {
                UiAction::OpenInNewTab(text)
            } else {
                UiAction::Navigate(text)
            }),
            Some(Suggestion::Search(query)) => {
                let encoded = percent_encode(&query);
                let url = self.settings.search_url.replace("%s", &encoded);
                Some(if bar.new_tab {
                    UiAction::OpenInNewTab(url)
                } else {
                    UiAction::Navigate(url)
                })
            }
            Some(Suggestion::Tab(id, _)) => Some(UiAction::Activate(id)),
            None => None,
        };
        self.ui.command_bar = None;
        if self.ui.active_field == Some(EditField::CommandBar) {
            self.ui.active_field = None;
        }
        self.ui.content_focused = true;
        self.dirty = true;
        if let Some(action) = action {
            self.apply_action(action);
        }
    }

    /// Handles Escape when no modal owns it.
    fn handle_escape(&mut self) {
        if self.ui.select.is_some() {
            let multiple = self.ui.select.as_ref().is_some_and(|s| s.multiple);
            if multiple {
                self.apply_action(UiAction::SelectSubmitCurrent);
            } else {
                self.apply_action(UiAction::SelectDismiss);
            }
        } else if self.ui.page_menu.is_some()
            || self.ui.tab_menu.is_some()
            || self.ui.workspace_menu.is_some()
        {
            self.apply_action(UiAction::CloseMenus);
        } else if self.popup.is_some() {
            self.apply_action(UiAction::ClosePopup);
        } else if self.ui.panel.is_some() {
            self.apply_action(UiAction::ClosePanel);
        } else if self.ui.url_editing {
            self.ui.url_editing = false;
            self.ui.active_field = None;
            self.ui.content_focused = true;
            self.dirty = true;
        }
    }
}

/// Converts user input into a trusted fixture URL when parsing fails (only used
/// for the seeded tabs, whose URLs are known-good).
pub(super) fn url_or_fixture(raw: &str) -> BrowserUrl {
    match BrowserUrl::parse(raw) {
        Some(url) => url,
        None => BrowserUrl::from_trusted(raw),
    }
}

/// Key press translated from GPUI's `KeyDownEvent`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyPress {
    pub key: String,
    pub key_char: Option<String>,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub platform: bool,
}

impl KeyPress {
    /// Convenience constructor for tests and shortcut checks.
    pub fn plain(key: &str) -> Self {
        Self {
            key: key.to_owned(),
            key_char: None,
            ctrl: false,
            shift: false,
            alt: false,
            platform: false,
        }
    }

    /// A typed character (sets `key` and `key_char`).
    pub fn typed(ch: char) -> Self {
        let mut press = Self::plain(&ch.to_string());
        press.key_char = Some(ch.to_string());
        press
    }

    /// Marks Ctrl held.
    pub fn ctrl(mut self) -> Self {
        self.ctrl = true;
        self
    }

    /// Marks Shift held.
    pub fn shift(mut self) -> Self {
        self.shift = true;
        self
    }

    /// Marks Alt held.
    pub fn alt(mut self) -> Self {
        self.alt = true;
        self
    }
}

/// Editing operations on one text buffer.
enum TextOp {
    Insert(String),
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
}

/// Applies an editing operation to `text` with a char-indexed caret.
fn edit_text(text: &mut String, caret: &mut usize, op: &TextOp) -> bool {
    let char_count = text.chars().count();
    if *caret > char_count {
        *caret = char_count;
    }
    match op {
        TextOp::Insert(insert) => {
            let byte = byte_index(text, *caret);
            text.insert_str(byte, insert);
            *caret += insert.chars().count();
            true
        }
        TextOp::Backspace => {
            if *caret == 0 {
                return false;
            }
            let end = byte_index(text, *caret);
            let start = byte_index(text, *caret - 1);
            text.replace_range(start..end, "");
            *caret -= 1;
            true
        }
        TextOp::Delete => {
            if *caret >= char_count {
                return false;
            }
            let start = byte_index(text, *caret);
            let end = byte_index(text, *caret + 1);
            text.replace_range(start..end, "");
            true
        }
        TextOp::Left => {
            if *caret > 0 {
                *caret -= 1;
                true
            } else {
                false
            }
        }
        TextOp::Right => {
            if *caret < char_count {
                *caret += 1;
                true
            } else {
                false
            }
        }
        TextOp::Home => {
            if *caret != 0 {
                *caret = 0;
                true
            } else {
                false
            }
        }
        TextOp::End => {
            if *caret != char_count {
                *caret = char_count;
                true
            } else {
                false
            }
        }
    }
}

/// Byte offset of character index `char_index` in `text`.
fn byte_index(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(byte, _)| byte)
}

/// Formats the demo memory readout.
pub fn memory_label(bytes: u64) -> String {
    format_bytes(bytes)
}
