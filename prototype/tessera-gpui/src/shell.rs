//! Orbit-pattern shell frame wired to Tessera's `Session` (spike Task 3).
//!
//! The frame renders Spaces and tabs in a left sidebar, a top strip
//! with navigation controls and the address pill, and a rounded page
//! area whose laid-out bounds are measured during prepaint. Session
//! actions are pure state transitions on [`BrowserShell`] so they are
//! unit-testable without a GPUI window or a CEF engine.
//!
//! The CEF engine is deliberately not constructed in this task: the
//! engine's `UiWaker` wraps a winit `EventLoopProxy<UserEvent>` (see
//! `prototype/tessera-browser/src/engine/mod.rs`), and GPUI Kit 1.0.0
//! exposes no equivalent cross-thread user-event proxy to adapt it
//! from. `create_engine` is the single wiring point; Task 4 owns the
//! real bridge. Until then `engine` stays `None` and
//! `reconcile_engine` is a no-op that still computes the exact inputs
//! the engine will receive.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::actions;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::component::{h_flex, v_flex, Disableable, Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, Pixels, Render, StatefulInteractiveElement, Styled, Subscription, Window,
};
use tessera_browser::core::{parse_omnibox, shell_url_for_target, Session};
use tessera_browser::engine::cef::PaneSpec;
use tessera_browser::engine::Engine;

/// Search template matching the Settings default
/// (`prototype/tessera-browser/src/core/settings.rs`).
const SEARCH_TEMPLATE: &str = "https://duckduckgo.com/?q=%s";

/// Sidebar width in logical pixels (Tessera comfortable density).
const SIDEBAR_WIDTH: f32 = 232.0;

actions!(
    browser_shell,
    [
        /// Focus the address field (Ctrl+L).
        FocusOmnibox,
        /// Open a new tab (Ctrl+T).
        NewBrowserTab,
        /// Close the active tab (Ctrl+W).
        CloseBrowserTab,
        /// Toggle the sidebar (Ctrl+B).
        ToggleSidebar,
        /// Go back in the active tab's history.
        GoBack,
        /// Go forward in the active tab's history.
        GoForward,
        /// Reload the active tab (Ctrl+R).
        ReloadTab,
    ]
);

/// The GPUI shell: session state, sidebar visibility, omnibox entity,
/// measured page-area bounds, and the (not yet wired) CEF engine.
pub struct BrowserShell {
    sidebar_visible: bool,
    session: Session,
    engine: Option<Engine>,
    omnibox: Option<Entity<InputState>>,
    omnibox_editing: bool,
    content_bounds: Option<Bounds<Pixels>>,
    /// Written by the page area's prepaint callback; synced into
    /// `content_bounds` on the next frame's render.
    measured_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    window_scale_factor: f32,
    _omnibox_subscription: Option<Subscription>,
}

impl BrowserShell {
    /// App constructor: creates the omnibox input entity, binds shell
    /// keybindings, and subscribes to input events.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let session = Session::starter();
        let omnibox = cx.new(|cx| InputState::new(window, cx));
        let initial_url = session.active_url().to_owned();

        cx.bind_keys([
            KeyBinding::new("ctrl-l", FocusOmnibox, Some("BrowserShell")),
            KeyBinding::new("ctrl-t", NewBrowserTab, Some("BrowserShell")),
            KeyBinding::new("ctrl-w", CloseBrowserTab, Some("BrowserShell")),
            KeyBinding::new("ctrl-b", ToggleSidebar, Some("BrowserShell")),
            KeyBinding::new("ctrl-r", ReloadTab, Some("BrowserShell")),
            KeyBinding::new("alt-left", GoBack, Some("BrowserShell")),
            KeyBinding::new("alt-right", GoForward, Some("BrowserShell")),
        ]);

        let subscription = cx.subscribe(&omnibox, |this, _input, event, cx| match event {
            InputEvent::Focus => {
                this.omnibox_editing = true;
                cx.notify();
            }
            InputEvent::Blur => {
                this.omnibox_editing = false;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {
                let text = this
                    .omnibox
                    .as_ref()
                    .map_or_else(String::new, |input| input.read(cx).value().to_string());
                this.submit_omnibox_text(&text);
                // Back to the pill; the pill shows the session URL,
                // and the input value is re-synced on next focus.
                this.omnibox_editing = false;
                this.reconcile_engine();
                cx.notify();
            }
            InputEvent::Change => {}
        });

        let mut shell = Self {
            sidebar_visible: true,
            session,
            engine: None,
            omnibox: Some(omnibox.clone()),
            omnibox_editing: false,
            content_bounds: None,
            measured_bounds: Rc::new(Cell::new(None)),
            window_scale_factor: 1.0,
            _omnibox_subscription: Some(subscription),
        };
        if let Err(err) = shell.create_engine(window, cx) {
            eprintln!("tessera-gpui-spike: {err}");
        }
        omnibox.update(cx, |state, cx| {
            state.set_value(initial_url, window, cx);
        });
        shell
    }

    /// Test constructor: session logic only, no window, input entity,
    /// or engine.
    #[cfg(test)]
    pub fn new_for_test(session: Session) -> Self {
        Self {
            sidebar_visible: true,
            session,
            engine: None,
            omnibox: None,
            omnibox_editing: false,
            content_bounds: None,
            measured_bounds: Rc::new(Cell::new(None)),
            window_scale_factor: 1.0,
            _omnibox_subscription: None,
        }
    }

    /// Single wiring point for the CEF engine (Task 4).
    ///
    /// GPUI 0.3 gives the top-level HWND through
    /// `HasWindowHandle for Window` (`gpui-0.3.0/src/window.rs`),
    /// delegating to the platform window; the Win32 variant yields
    /// the parent HWND for `Engine::with_parent_hwnd`. Task 3 cannot
    /// complete the wiring honestly: `UiWaker` needs a winit
    /// `EventLoopProxy<UserEvent>`, which GPUI does not provide, and
    /// fabricating a dropping proxy would silently lose engine
    /// callbacks. No CEF call is made here.
    pub fn create_engine(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.engine.is_some() {
            return Ok(());
        }
        Err(
            "engine bridge not wired yet (spike Task 4): UiWaker needs a winit \
             EventLoopProxy GPUI does not provide; no CEF calls were made"
                .to_owned(),
        )
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_visible = !self.sidebar_visible;
    }

    /// Selects the tab with `id` in whichever Space owns it.
    /// Returns false when the id is unknown.
    pub fn activate_tab_by_id(&mut self, id: u64) -> bool {
        for (space_index, space) in self.session.spaces.iter().enumerate() {
            if let Some(tab_index) = space.tabs.iter().position(|tab| tab.id == id) {
                self.session.active_space = space_index;
                self.session.spaces[space_index].active_tab = tab_index;
                self.reconcile_engine();
                return true;
            }
        }
        false
    }

    pub fn close_tab_by_id(&mut self, id: u64) {
        self.session.close_tab_by_id(id);
        self.omnibox_editing = false;
        self.reconcile_engine();
    }

    pub fn new_tab(&mut self) -> u64 {
        let id = self.session.new_tab();
        self.omnibox_editing = false;
        self.reconcile_engine();
        id
    }

    pub fn switch_space(&mut self, index: usize) {
        self.session.switch_space(index);
        self.reconcile_engine();
    }

    pub fn go_back(&mut self) -> bool {
        let moved = self.session.go_back();
        if moved {
            self.reconcile_engine();
        }
        moved
    }

    pub fn go_forward(&mut self) -> bool {
        let moved = self.session.go_forward();
        if moved {
            self.reconcile_engine();
        }
        moved
    }

    pub fn reload_active(&mut self) {
        self.session.reload_active();
        self.reconcile_engine();
    }

    /// Parses `text` with the shared omnibox parser and navigates the
    /// active tab. Returns false for blank input (no navigation).
    pub fn submit_omnibox_text(&mut self, text: &str) -> bool {
        let Some(target) = parse_omnibox(text, SEARCH_TEMPLATE) else {
            return false;
        };
        let url = shell_url_for_target(&target);
        self.session.navigate_active(url);
        self.reconcile_engine();
        true
    }

    fn focus_omnibox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.omnibox_editing = true;
        let url = self.session.active_url().to_owned();
        if let Some(input) = &self.omnibox {
            input.clone().update(cx, |state, cx| {
                if state.value() != url {
                    state.set_value(url.clone(), window, cx);
                }
                state.focus(window, cx);
            });
        }
        cx.notify();
    }

    /// Pushes the active tab's URL into the input entity after a
    /// tab/space/history change. Engine-originated URL sync arrives
    /// with the Task 4 bridge.
    fn sync_omnibox_to_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.session.active_url().to_owned();
        if let Some(input) = &self.omnibox {
            input.clone().update(cx, |state, cx| {
                if state.value() != url {
                    state.set_value(url, window, cx);
                }
            });
        }
    }

    /// Computes the exact reconcile inputs from session state and the
    /// latest measured bounds: every tab id, the active `(id, url)`
    /// pair, and one focused pane for a web active tab (internal
    /// `tessera://` pages render a GPUI placeholder instead).
    pub fn reconcile_inputs(&self) -> (Vec<u64>, Option<(u64, String)>, Vec<PaneSpec>) {
        let valid_tabs: Vec<u64> = self
            .session
            .spaces
            .iter()
            .flat_map(|space| space.tabs.iter().map(|tab| tab.id))
            .collect();
        let active = self
            .session
            .active_tab()
            .map(|tab| (tab.id, tab.url.clone()));
        let mut panes: Vec<PaneSpec> = Vec::new();
        if let (Some(bounds), Some((tab_id, url))) = (self.content_bounds, &active) {
            if !Engine::is_internal(url) {
                let scale = f64::from(self.window_scale_factor.max(0.01));
                let physical = (
                    (bounds.origin.x.to_f64() * scale).round() as i32,
                    (bounds.origin.y.to_f64() * scale).round() as i32,
                    (bounds.size.width.to_f64() * scale).round() as i32,
                    (bounds.size.height.to_f64() * scale).round() as i32,
                );
                panes.push((*tab_id, physical, true));
            }
        }
        (valid_tabs, active, panes)
    }

    /// Posts session state to the engine. A no-op while the engine is
    /// unwired (Task 3); the call shape is final for Task 4.
    pub fn reconcile_engine(&mut self) {
        let (valid_tabs, active, panes) = self.reconcile_inputs();
        let active_ref = active.as_ref().map(|(id, url)| (*id, url.as_str()));
        if let Some(engine) = self.engine.as_mut() {
            engine.reconcile(&valid_tabs, active_ref, &panes);
        }
    }

    fn toolbar_button(
        id: &'static str,
        icon: IconName,
        label: &'static str,
        disabled: bool,
        cx: &Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Button {
        Button::new(id)
            .ghost()
            .small()
            .icon(icon)
            .tooltip(label)
            .disabled(disabled)
            .on_click(cx.listener(move |this, _event, window, cx| {
                on_click(this, window, cx);
            }))
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let mut column = v_flex()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .gap_1()
            .p_2()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .border_r_1()
            .border_color(theme.sidebar_border);

        for (space_index, space) in self.session.spaces.iter().enumerate() {
            let is_active_space = space_index == self.session.active_space;
            column = column.child(
                div()
                    .id(format!("space-{}", space.id))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .when(is_active_space, |this| {
                        this.bg(theme.sidebar_primary)
                            .text_color(theme.sidebar_primary_foreground)
                    })
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        this.switch_space(space_index);
                        this.sync_omnibox_to_active_tab(window, cx);
                        cx.notify();
                    }))
                    .child(div().truncate().child(space.name.clone()))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .child(space.tabs.len().to_string()),
                    ),
            );
        }

        if self.session.active_space < self.session.spaces.len() {
            let space = &self.session.spaces[self.session.active_space];
            for tab in space.tabs.iter() {
                let is_active = Some(tab.id) == space.active_tab().map(|active| active.id);
                let tab_id = tab.id;
                column = column.child(
                    div()
                        .id(format!("tab-{tab_id}"))
                        .flex()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .when(is_active, |this| {
                            this.bg(theme.sidebar_primary)
                                .text_color(theme.sidebar_primary_foreground)
                        })
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _event, window, cx| {
                            if this.activate_tab_by_id(tab_id) {
                                this.sync_omnibox_to_active_tab(window, cx);
                            }
                            cx.notify();
                        }))
                        .child(div().flex_1().min_w_0().truncate().child(tab.title.clone()))
                        .child(
                            div()
                                .id(format!("tab-close-{tab_id}"))
                                .flex_shrink_0()
                                .size(px(18.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .on_click(cx.listener(move |this, _event, window, cx| {
                                    cx.stop_propagation();
                                    this.close_tab_by_id(tab_id);
                                    this.sync_omnibox_to_active_tab(window, cx);
                                    cx.notify();
                                }))
                                .child(Icon::new(gpui_kit::assets::IconName::X)),
                        ),
                );
            }
        }

        column.child(
            div()
                .id("new-tab")
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(px(8.0))
                .cursor_pointer()
                .hover(|style| style.bg(theme.sidebar_accent))
                .on_click(cx.listener(|this, _event, window, cx| {
                    this.new_tab();
                    this.sync_omnibox_to_active_tab(window, cx);
                    cx.notify();
                }))
                .child(IconName::Plus)
                .child("New tab"),
        )
    }

    fn render_omnibox(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        if self.omnibox_editing {
            if let Some(input) = &self.omnibox {
                return div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(input))
                    .into_any_element();
            }
        }
        let active = self.session.active_tab();
        let (pill_id, label) = match active {
            Some(tab) => (format!("omnibox-pill-{}", tab.id), tab.url.clone()),
            None => ("omnibox-pill-none".to_owned(), String::new()),
        };
        div()
            .id(pill_id)
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .px_3()
            .h(px(32.0))
            .rounded(px(16.0))
            .bg(theme.muted)
            .border_1()
            .border_color(theme.border)
            .cursor_pointer()
            .hover(|style| style.border_color(theme.ring))
            .on_click(cx.listener(|this, _event, window, cx| {
                this.focus_omnibox(window, cx);
            }))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .into_any_element()
    }

    fn render_page_area(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let measured = self.measured_bounds.clone();
        let shell = cx.entity();
        let active = self.session.active_tab();
        let (title, detail) = match active {
            Some(tab) if Engine::is_internal(&tab.url) => (
                tab.title.clone(),
                format!("{} — internal page, drawn by GPUI.", tab.url),
            ),
            Some(tab) => (
                tab.title.clone(),
                format!(
                    "{} — web content arrives with the Task 4 engine bridge.",
                    tab.url
                ),
            ),
            None => ("No active tab".to_owned(), String::new()),
        };
        div()
            .flex_1()
            .m_2()
            .rounded(px(12.0))
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .overflow_hidden()
            .child(
                div()
                    .size_full()
                    .relative()
                    .on_prepaint(move |bounds, window, _cx| {
                        if measured.get() != Some(bounds) {
                            measured.set(Some(bounds));
                            let shell = shell.clone();
                            window.on_next_frame(move |_window, cx| {
                                cx.notify(shell.entity_id());
                            });
                        }
                    })
                    .child(
                        v_flex()
                            .size_full()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .p_4()
                            .text_color(theme.foreground)
                            .child(div().text_size(px(15.0)).child(title))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(theme.muted_foreground)
                                    .child(detail),
                            ),
                    ),
            )
    }
}

impl Render for BrowserShell {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        self.window_scale_factor = window.scale_factor();
        if let Some(bounds) = self.measured_bounds.get() {
            if self.content_bounds != Some(bounds) {
                self.content_bounds = Some(bounds);
                self.reconcile_engine();
            }
        }

        let (background, foreground, title_bar, title_bar_border) = {
            let theme = cx.theme();
            (
                theme.background,
                theme.foreground,
                theme.title_bar,
                theme.title_bar_border,
            )
        };
        let can_back = self.session.can_go_back();
        let can_forward = self.session.can_go_forward();

        let mut body = h_flex().flex_1().min_h_0();
        if self.sidebar_visible {
            body = body.child(self.render_sidebar(cx).into_any_element());
        }
        body = body.child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(self.render_page_area(cx).into_any_element()),
        );

        div()
            .key_context("BrowserShell")
            .on_action(cx.listener(|this, _: &FocusOmnibox, window, cx| {
                this.focus_omnibox(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewBrowserTab, window, cx| {
                this.new_tab();
                this.sync_omnibox_to_active_tab(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CloseBrowserTab, window, cx| {
                if let Some(id) = this.session.active_tab().map(|tab| tab.id) {
                    this.close_tab_by_id(id);
                    this.sync_omnibox_to_active_tab(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _window, cx| {
                this.toggle_sidebar();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &GoBack, window, cx| {
                if this.go_back() {
                    this.sync_omnibox_to_active_tab(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &GoForward, window, cx| {
                if this.go_forward() {
                    this.sync_omnibox_to_active_tab(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ReloadTab, _window, cx| {
                this.reload_active();
                cx.notify();
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(background)
            .text_color(foreground)
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_2()
                    .bg(title_bar)
                    .border_b_1()
                    .border_color(title_bar_border)
                    .child(Self::toolbar_button(
                        "toggle-sidebar",
                        IconName::PanelLeft,
                        "Toggle sidebar",
                        false,
                        cx,
                        |this, _window, cx| {
                            this.toggle_sidebar();
                            cx.notify();
                        },
                    ))
                    .child(Self::toolbar_button(
                        "go-back",
                        IconName::ArrowLeft,
                        "Back",
                        !can_back,
                        cx,
                        |this, window, cx| {
                            if this.go_back() {
                                this.sync_omnibox_to_active_tab(window, cx);
                            }
                            cx.notify();
                        },
                    ))
                    .child(Self::toolbar_button(
                        "go-forward",
                        IconName::ArrowRight,
                        "Forward",
                        !can_forward,
                        cx,
                        |this, window, cx| {
                            if this.go_forward() {
                                this.sync_omnibox_to_active_tab(window, cx);
                            }
                            cx.notify();
                        },
                    ))
                    .child(Self::toolbar_button(
                        "reload-tab",
                        IconName::RotateCw,
                        "Reload",
                        false,
                        cx,
                        |this, _window, cx| {
                            this.reload_active();
                            cx.notify();
                        },
                    ))
                    .child(self.render_omnibox(cx)),
            )
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active_id(shell: &BrowserShell) -> u64 {
        shell
            .session
            .active_tab()
            .expect("starter session has an active tab")
            .id
    }

    #[test]
    fn toggling_sidebar_preserves_active_tab() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let before = active_id(&shell);
        shell.toggle_sidebar();
        assert_eq!(active_id(&shell), before, "hiding sidebar keeps tab");
        shell.toggle_sidebar();
        assert_eq!(active_id(&shell), before, "showing sidebar keeps tab");
        assert!(shell.sidebar_visible);
    }

    #[test]
    fn activating_tab_by_id_selects_it() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let space = shell.session.active_space().clone();
        let target = space.tabs[1].id;
        assert_ne!(target, active_id(&shell));
        assert!(shell.activate_tab_by_id(target));
        assert_eq!(active_id(&shell), target);
    }

    #[test]
    fn closing_active_tab_follows_session_semantics() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let closing = active_id(&shell);
        let count_before = shell.session.active_space().tabs.len();
        shell.close_tab_by_id(closing);
        assert_eq!(
            shell.session.active_space().tabs.len(),
            count_before - 1,
            "tab removed"
        );
        assert_ne!(active_id(&shell), closing, "a sibling tab becomes active");

        // Closing a Space's only tab replaces it with a fresh New Tab.
        let mut solo = BrowserShell::new_for_test(Session::starter());
        solo.switch_space(2);
        let only = active_id(&solo);
        solo.close_tab_by_id(only);
        assert_eq!(solo.session.active_space().tabs.len(), 1);
        assert_eq!(
            solo.session.active_url(),
            tessera_browser::core::NEWTAB_URL,
            "only-tab close yields a fresh New Tab"
        );
        assert_ne!(active_id(&solo), only, "replacement gets a fresh id");
    }

    #[test]
    fn new_and_close_tabs_exit_omnibox_edit_mode() {
        // State-level half of the sync postcondition: new/close must
        // leave edit mode so the pill re-derives from the session
        // instead of showing the previous tab's URL. The value sync
        // itself needs a Window and is covered by handler code paths.
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.omnibox_editing = true;
        shell.new_tab();
        assert!(!shell.omnibox_editing, "new tab exits omnibox edit mode");
        assert_eq!(
            shell.session.active_url(),
            tessera_browser::core::NEWTAB_URL,
            "pill source is the new tab"
        );

        shell.omnibox_editing = true;
        let active = active_id(&shell);
        shell.close_tab_by_id(active);
        assert!(!shell.omnibox_editing, "close tab exits omnibox edit mode");
    }

    #[test]
    fn omnibox_submit_parses_and_navigates_active_tab() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.submit_omnibox_text("example.com"));
        assert_eq!(shell.session.active_url(), "https://example.com");

        let url_before = shell.session.active_url().to_owned();
        assert!(!shell.submit_omnibox_text("  "), "blank submit is a no-op");
        assert_eq!(shell.session.active_url(), url_before);
    }

    #[test]
    fn switching_space_selects_that_space() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.switch_space(1);
        assert_eq!(shell.session.active_space().name, "Research");
        assert_eq!(
            shell.session.active_space().active_tab,
            0,
            "space keeps its own remembered active tab"
        );
    }

    #[test]
    fn pane_inputs_use_physical_pixels_for_web_tabs_only() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.submit_omnibox_text("example.com");
        let id = active_id(&shell);
        shell.content_bounds = Some(Bounds {
            origin: gpui_kit::Point {
                x: px(10.0),
                y: px(20.0),
            },
            size: gpui_kit::Size {
                width: px(100.0),
                height: px(200.0),
            },
        });
        shell.window_scale_factor = 1.5;
        let (valid, active, panes) = shell.reconcile_inputs();
        assert_eq!(valid.len(), shell.session.total_tabs());
        assert_eq!(active, Some((id, "https://example.com".to_owned())));
        assert_eq!(panes, vec![(id, (15, 30, 150, 300), true)]);

        // Internal pages render a GPUI placeholder, never a CEF pane.
        shell.submit_omnibox_text("tessera://settings");
        let (_, _, panes) = shell.reconcile_inputs();
        assert!(panes.is_empty(), "internal page has no pane: {panes:?}");
    }
}
