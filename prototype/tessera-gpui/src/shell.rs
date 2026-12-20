//! Orbit-pattern shell frame wired to Tessera's `Session` (spike Task 3).
//!
//! The frame renders Spaces and tabs in a left sidebar, a top strip
//! with navigation controls and the address pill, and a rounded page
//! area whose laid-out bounds are measured during prepaint. Session
//! actions are pure state transitions on [`BrowserShell`] so they are
//! unit-testable without a GPUI window or a CEF engine.
//!
//! The CEF engine is constructed in `create_engine` against the GPUI
//! window's Win32 HWND. Engine callbacks reach this shell through a
//! channel: `UiWaker::with_sender` captures an `async-channel` sender
//! (GPUI's `AsyncApp` is `!Send`/`!Sync`, so CEF threads cannot call
//! it directly), and a foreground listener task spawned on the GPUI
//! main thread receives each `UserEvent` and updates this entity via
//! `update_in`. Delivery is real end to end; a closed/full channel
//! reports `false` so engine callers roll back per their contracts.

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use gpui_kit::actions;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::component::{h_flex, v_flex, Disableable, Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyBinding, ParentElement, Pixels, Render, StatefulInteractiveElement, Styled, Subscription,
    Window,
};
use tessera_browser::core::{parse_omnibox, protocol, shell_url_for_target, Session};
use tessera_browser::engine::cef::PaneSpec;
use tessera_browser::engine::{
    ContextMenuEvent, Engine, JsDialogEvent, JsDialogKind, PermissionPromptEvent,
    ProtocolConsentEvent, ShellShortcut, UiWaker, WakeSender,
};
use tessera_browser::UserEvent;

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

/// Who currently owns keyboard focus: GPUI chrome or the CEF page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusOwner {
    Chrome,
    Page,
}

/// Pure focus-transfer state machine mirroring the egui shell's rules
/// (`engine/focus.rs`): the omnibox takes ownership for Chrome, submit
/// and page clicks hand it to the Page, a dialog remembers the prior
/// owner and dismissing it restores the Page only when the prior owner
/// was the Page, and a bare blur changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusTransfer {
    owner: FocusOwner,
    prior_owner_before_dialog: Option<FocusOwner>,
    chrome_had_focus: bool,
}

impl FocusTransfer {
    pub fn new() -> Self {
        Self {
            owner: FocusOwner::Chrome,
            prior_owner_before_dialog: None,
            chrome_had_focus: false,
        }
    }

    #[cfg(test)]
    pub fn owner(&self) -> FocusOwner {
        self.owner
    }

    /// The omnibox (or FocusOmnibox) took keyboard focus.
    pub fn omnibox_focused(&mut self) {
        self.owner = FocusOwner::Chrome;
        self.chrome_had_focus = true;
    }

    /// Enter was pressed in the omnibox: the page owns the keyboard now.
    pub fn submitted(&mut self) {
        self.owner = FocusOwner::Page;
        self.prior_owner_before_dialog = None;
        self.chrome_had_focus = false;
    }

    /// A click landed in the page (detected via the native-child focus
    /// signal in `render`): the page owns the keyboard now.
    pub fn page_clicked(&mut self) {
        self.submitted();
    }

    /// A prompt dialog opened: remember the prior owner (first dialog
    /// wins for nested prompts) and move ownership to Chrome.
    pub fn dialog_opened(&mut self) {
        if self.prior_owner_before_dialog.is_none() {
            self.prior_owner_before_dialog = Some(self.owner);
        }
        self.owner = FocusOwner::Chrome;
        self.chrome_had_focus = false;
    }

    /// The last prompt was answered/cancelled. Returns true when the
    /// prior owner was the Page and page focus must be restored.
    pub fn dialog_dismissed(&mut self) -> bool {
        let restore_page = self.prior_owner_before_dialog == Some(FocusOwner::Page);
        self.owner = if restore_page {
            FocusOwner::Page
        } else {
            FocusOwner::Chrome
        };
        self.prior_owner_before_dialog = None;
        self.chrome_had_focus = false;
        restore_page
    }

    /// Losing GPUI focus alone never changes ownership; handing the
    /// keyboard back always takes an explicit submit/click/dialog path.
    pub fn on_blur(&mut self) {}

    /// True when a GPUI-focused element existed, ownership is Chrome,
    /// and an OS-focus change to the CEF child would mean a page click.
    pub fn may_be_page_click(&self) -> bool {
        self.chrome_had_focus && self.owner == FocusOwner::Chrome
    }
}

impl Default for FocusTransfer {
    fn default() -> Self {
        Self::new()
    }
}

/// Extracts the Win32 HWND from a GPUI window. Any other platform or
/// an unavailable handle is an error raised before CEF initializes.
fn extract_win32_hwnd(window: &Window) -> Result<isize, String> {
    // UFCS: `Window` also has an inherent `window_handle()` returning
    // GPUI's `AnyWindowHandle`, which shadows the trait method.
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|err| format!("GPUI window handle unavailable: {err}"))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Ok(win32.hwnd.get()),
        other => Err(format!(
            "GPUI window handle is not Win32 ({other:?}); refusing to start CEF"
        )),
    }
}

/// True when the OS foreground window is our top-level window (the CEF
/// child holding keyboard focus keeps the top window foreground).
/// Mirrors the check in `engine/cef.rs` `handle_window_event`.
fn foreground_is_parent(hwnd: isize) -> bool {
    // SAFETY: `GetForegroundWindow` takes no pointers and returns the
    // current foreground top-level HWND or null; the comparison is
    // pure integer equality against our own window handle.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize == hwnd }
}

/// One queued engine prompt (spike-minimal rendering; the egui shell's
/// full dialog/menu parity is out of scope for the spike).
enum PendingPrompt {
    Js(JsDialogEvent),
    Permission(PermissionPromptEvent),
    ContextMenu(ContextMenuEvent),
    Protocol(ProtocolConsentEvent),
}

/// Strip buttons for one prompt: a primary button and an optional
/// dismiss button, each with its `answer_front_prompt` polarity.
/// Pure so the mapping is unit-testable without a window (finding C).
struct PromptButtons {
    primary_label: &'static str,
    primary_approve: bool,
    dismiss_label: Option<&'static str>,
}

/// Button mapping per prompt kind. The context menu has no affirmative
/// item choice in the spike, so its single "Dismiss" button must
/// cancel (`approve = false` → `answer_context_menu(.., None)`),
/// never send command 0.
fn prompt_buttons(prompt: &PendingPrompt) -> PromptButtons {
    match prompt {
        PendingPrompt::Js(event) => PromptButtons {
            primary_label: if matches!(event.kind, JsDialogKind::BeforeUnload { .. }) {
                "Leave"
            } else {
                "OK"
            },
            primary_approve: true,
            dismiss_label: Some(if matches!(event.kind, JsDialogKind::Alert) {
                "Dismiss"
            } else {
                "Cancel"
            }),
        },
        PendingPrompt::Permission(_) => PromptButtons {
            primary_label: "Allow",
            primary_approve: true,
            dismiss_label: Some("Block"),
        },
        PendingPrompt::ContextMenu(_) => PromptButtons {
            primary_label: "Dismiss",
            primary_approve: false,
            dismiss_label: None,
        },
        PendingPrompt::Protocol(_) => PromptButtons {
            primary_label: "Open",
            primary_approve: true,
            dismiss_label: Some("Block"),
        },
    }
}

/// The GPUI shell: session state, sidebar visibility, omnibox entity,
/// measured page-area bounds, prompts, focus transfer, and the CEF
/// engine (constructed in `create_engine`; `None` when wiring failed).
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
    /// Keeps the `on_app_quit` observer registered (finding B): engine
    /// shutdown runs there, before GPUI clears its windows.
    _on_app_quit_subscription: Option<Subscription>,
    focus: FocusTransfer,
    /// Root focus handle: gives the shell a focused element in the
    /// `BrowserShell` key context even when no chrome widget is
    /// focused, so keybindings (Ctrl+L etc.) dispatch. Without it,
    /// GPUI drops shell shortcuts whenever nothing holds focus.
    root_focus: Option<FocusHandle>,
    parent_hwnd: Option<isize>,
    engine_shutting_down: Arc<AtomicBool>,
    pending_prompts: VecDeque<PendingPrompt>,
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

        let subscription = cx.subscribe_in(&omnibox, window, |this, _input, event, window, cx| {
            match event {
                InputEvent::Focus => {
                    this.omnibox_editing = true;
                    this.focus.omnibox_focused();
                    if let Some(engine) = &this.engine {
                        engine.focus_shell();
                    }
                    this.sync_engine_focus(true);
                    cx.notify();
                }
                InputEvent::Blur => {
                    this.omnibox_editing = false;
                    this.focus.on_blur();
                    // Focus fell off the (about to unmount) Input;
                    // land it on the root handle so shell keybindings
                    // keep dispatching, and mirror chrome-unfocused
                    // into the engine seam. A click into the CEF
                    // child blurs the same way — `detect_page_click`
                    // then hands the page its keyboard explicitly.
                    this.focus_root(window, cx);
                    this.sync_engine_focus(false);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let text = this
                        .omnibox
                        .as_ref()
                        .map_or_else(String::new, |input| input.read(cx).value().to_string());
                    // `enter_omnibox` leaves edit mode on success AND
                    // on blank input; either way the Input unmounts,
                    // so GPUI focus would fall to nothing and shell
                    // shortcuts would stop dispatching. Hand focus
                    // back to the root handle and re-assert
                    // chrome-unfocused through the engine seam
                    // (success already ran `on_address_submitted`).
                    this.enter_omnibox(&text);
                    this.leave_omnibox(window, cx);
                    this.sync_engine_focus(false);
                    cx.notify();
                }
                InputEvent::Change => {}
            }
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
            _on_app_quit_subscription: None,
            focus: FocusTransfer::new(),
            root_focus: Some(cx.focus_handle()),
            parent_hwnd: None,
            engine_shutting_down: Arc::new(AtomicBool::new(false)),
            pending_prompts: VecDeque::new(),
        };
        if let Err(err) = shell.create_engine(window, cx) {
            eprintln!("tessera-gpui-spike: {err}");
        }
        omnibox.update(cx, |state, cx| {
            state.set_value(initial_url, window, cx);
        });
        // Focus the root handle so shell keybindings dispatch from
        // startup (GPUI does not auto-focus the first tab stop).
        shell.focus_root(window, cx);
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
            _on_app_quit_subscription: None,
            focus: FocusTransfer::new(),
            root_focus: None,
            parent_hwnd: None,
            engine_shutting_down: Arc::new(AtomicBool::new(false)),
            pending_prompts: VecDeque::new(),
        }
    }

    /// Single wiring point for the CEF engine.
    ///
    /// Extracts the GPUI top-level HWND (`HasWindowHandle for Window`,
    /// `gpui-0.3.0/src/window.rs:8607`), builds the `UiWaker` over a
    /// channel sender, spawns the main-thread listener task that
    /// forwards each delivered `UserEvent` into
    /// [`Self::handle_user_event`] via `update_in`, then constructs
    /// the engine against that HWND. Any failure returns `Err` before
    /// CEF is initialized and leaves `engine` as `None` (the shell
    /// still shows honestly without web content).
    pub fn create_engine(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.engine.is_some() {
            return Ok(());
        }
        let hwnd = extract_win32_hwnd(window)?;
        let (sender, receiver) = async_channel::bounded::<UserEvent>(256);
        let shutting_down = Arc::new(AtomicBool::new(false));
        self.engine_shutting_down = Arc::clone(&shutting_down);
        let wake_sender: WakeSender = Arc::new(move |event| sender.try_send(event).is_ok());
        let waker = UiWaker::with_sender(wake_sender, shutting_down);

        // Foreground listener: spawned here on the GPUI main thread, so
        // the task may hold the receiver and the weak entity handle;
        // CEF-thread sends wake it through the GPUI dispatcher
        // (PostMessage on Windows). The loop ends when every sender is
        // dropped (engine gone) or this shell entity is released.
        cx.spawn_in(window, async move |this, awcx| {
            while let Ok(event) = receiver.recv().await {
                let delivered = this.update_in(awcx, |shell, window, cx| {
                    shell.handle_user_event(event, window, cx);
                });
                if delivered.is_err() {
                    break;
                }
            }
        })
        .detach();

        self.engine = Some(Engine::with_parent_hwnd(hwnd, &waker)?);
        self.parent_hwnd = Some(hwnd);
        self.reconcile_engine();
        // Startup assertion through the host-focus seam: the window
        // is effectively focused and no chrome widget holds the
        // keyboard yet (root focus only).
        self.sync_engine_host_focus();

        // Finding B (graceful shutdown): GPUI destroys the platform
        // window before the root entity drops, so a Drop-time
        // `engine.shutdown()` would `DestroyWindow` an already-dead
        // HWND and CEF's `on_before_close` (which clears
        // `open_browsers`) would never fire — the 5s fallback exit.
        // Mirror the egui runtime instead: run engine shutdown from
        // hooks that fire while the top-level window is still alive:
        // `on_window_should_close` for a window close (WM_CLOSE) and
        // `on_app_quit` for an app quit (GPUI runs quit observers
        // before clearing windows; the observer body runs
        // synchronously, the 200ms SHUTDOWN_TIMEOUT only bounds the
        // returned future). `Drop` remains the last-resort path.
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, {
            let weak = weak.clone();
            move |_window, app| {
                let _ = weak.update(app, |shell, _cx| shell.shutdown_engine());
                true
            }
        });
        self._on_app_quit_subscription = Some(cx.on_app_quit(|shell, _cx| {
            shell.shutdown_engine();
            std::future::ready(())
        }));
        Ok(())
    }

    /// Applies one engine `UserEvent` on the GPUI main thread. Mirrors
    /// the egui runtime's `user_event` routing in `app.rs`: wakes sync
    /// the active view, shortcuts run the same actions as keybindings,
    /// popups/page-closes go through `Session`, and dialog/permission/
    /// context-menu/protocol events queue as prompts (first prompt
    /// takes shell focus; answering restores per `FocusTransfer`).
    pub fn handle_user_event(
        &mut self,
        event: UserEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            UserEvent::EngineWake => {
                if let Some(engine) = &mut self.engine {
                    engine.on_engine_wake();
                }
                self.sync_from_engine(window, cx);
            }
            UserEvent::EngineShortcut(shortcut) => {
                self.handle_engine_shortcut(shortcut, window, cx);
            }
            UserEvent::OpenPopupTab {
                tab_id,
                opener_tab_id,
                url,
                activate,
                private,
            } => {
                let was_editing = self.omnibox_editing;
                self.session
                    .open_popup_tab(tab_id, opener_tab_id, url, activate, private);
                if private {
                    if let Some(engine) = &mut self.engine {
                        engine.set_tab_private(tab_id);
                    }
                }
                if activate && was_editing {
                    self.leave_omnibox(window, cx);
                }
                self.reconcile_engine();
                self.sync_omnibox_to_active_tab(window, cx);
                if activate {
                    self.sync_engine_host_focus();
                }
            }
            UserEvent::PageClosedTab(tab_id) => {
                let was_editing = self.omnibox_editing;
                self.session.close_tab_by_id(tab_id);
                if was_editing {
                    self.leave_omnibox(window, cx);
                }
                self.reconcile_engine();
                self.sync_omnibox_to_active_tab(window, cx);
                self.sync_engine_host_focus();
            }
            UserEvent::JsDialog(event) => self.queue_prompt(PendingPrompt::Js(event)),
            UserEvent::JsDialogCancelled(request_id) => {
                self.retain_prompts(
                    |prompt| !matches!(prompt, PendingPrompt::Js(e) if e.request_id == request_id),
                );
            }
            UserEvent::PermissionPrompt(event) => {
                self.queue_prompt(PendingPrompt::Permission(event));
            }
            UserEvent::PermissionCancelled(request_id) => {
                self.retain_prompts(|prompt| {
                    !matches!(prompt, PendingPrompt::Permission(e) if e.request_id == request_id)
                });
            }
            UserEvent::ContextMenu(event) => {
                self.queue_prompt(PendingPrompt::ContextMenu(event));
            }
            UserEvent::ContextMenuCancelled(request_id) => {
                self.retain_prompts(|prompt| {
                    !matches!(prompt, PendingPrompt::ContextMenu(e) if e.request_id == request_id)
                });
            }
            UserEvent::ProtocolConsent(event) => {
                if self.pending_prompts.iter().any(
                    |prompt| matches!(prompt, PendingPrompt::Protocol(e) if e.url == event.url),
                ) {
                    return;
                }
                self.queue_prompt(PendingPrompt::Protocol(event));
            }
        }
        cx.notify();
    }

    /// Pulls the active web view's committed URL/title into the session
    /// (the spike's half of `ui/mod.rs` `sync_engine_to_session`; the
    /// egui shell's history/persistence writes stay egui-side).
    fn sync_from_engine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if Engine::is_internal(self.session.active_url()) {
            return;
        }
        let Some(state) = self
            .engine
            .as_mut()
            .and_then(|engine| engine.sync_active_view())
        else {
            return;
        };
        let Some(url) = state.url.as_deref() else {
            return;
        };
        // Copy out before borrowing the session mutably again.
        let url = url.to_owned();
        let title = state.title.clone();
        if self
            .session
            .sync_active_tab_from_engine(&url, title.as_deref(), state.pending)
        {
            if !self.omnibox_editing {
                self.sync_omnibox_to_active_tab(window, cx);
            }
            self.reconcile_engine();
        }
    }

    /// Spike subset of the egui shell's engine-shortcut table: the
    /// chords the spike UI implements run the same actions as the
    /// keybindings; Find/Zoom/Print need surfaces the spike does not
    /// draw yet and are logged no-ops (documented divergence).
    fn handle_engine_shortcut(
        &mut self,
        shortcut: ShellShortcut,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match shortcut {
            ShellShortcut::FocusOmnibox => self.focus_omnibox(window, cx),
            ShellShortcut::NewTab => {
                let was_editing = self.omnibox_editing;
                self.new_tab();
                self.sync_omnibox_to_active_tab(window, cx);
                if was_editing {
                    self.leave_omnibox(window, cx);
                }
                self.sync_engine_host_focus();
            }
            ShellShortcut::NewPrivateTab => {
                let was_editing = self.omnibox_editing;
                self.new_private_tab();
                self.sync_omnibox_to_active_tab(window, cx);
                if was_editing {
                    self.leave_omnibox(window, cx);
                }
                self.sync_engine_host_focus();
            }
            ShellShortcut::CloseTab => {
                if let Some(id) = self.session.active_tab().map(|tab| tab.id) {
                    let was_editing = self.omnibox_editing;
                    self.close_tab_by_id(id);
                    self.sync_omnibox_to_active_tab(window, cx);
                    if was_editing {
                        self.leave_omnibox(window, cx);
                    }
                    self.sync_engine_host_focus();
                }
            }
            ShellShortcut::ToggleSidebar => self.toggle_sidebar(),
            ShellShortcut::OpenSettings => {
                let was_editing = self.omnibox_editing;
                self.session
                    .navigate_active("tessera://settings".to_owned());
                if was_editing {
                    self.leave_omnibox(window, cx);
                }
                self.reconcile_engine();
                self.sync_omnibox_to_active_tab(window, cx);
                self.sync_engine_host_focus();
            }
            ShellShortcut::PrevTab => {
                self.session.cycle_tab(false);
                self.reconcile_engine();
                self.sync_omnibox_to_active_tab(window, cx);
                self.sync_engine_host_focus();
            }
            ShellShortcut::NextTab => {
                self.session.cycle_tab(true);
                self.reconcile_engine();
                self.sync_omnibox_to_active_tab(window, cx);
                self.sync_engine_host_focus();
            }
            ShellShortcut::Reload => self.reload_active(),
            ShellShortcut::Back => {
                if self.go_back() {
                    self.sync_omnibox_to_active_tab(window, cx);
                }
            }
            ShellShortcut::Forward => {
                if self.go_forward() {
                    self.sync_omnibox_to_active_tab(window, cx);
                }
            }
            ShellShortcut::Find
            | ShellShortcut::ZoomIn
            | ShellShortcut::ZoomOut
            | ShellShortcut::ZoomReset
            | ShellShortcut::Print
            | ShellShortcut::CloseFind => {
                eprintln!("tessera-gpui-spike: shortcut {shortcut:?} has no spike surface yet");
            }
        }
        cx.notify();
    }

    /// Queues a prompt; the first queued prompt surrenders page
    /// keyboard ownership to the shell.
    fn queue_prompt(&mut self, prompt: PendingPrompt) {
        let first = self.pending_prompts.is_empty();
        self.pending_prompts.push_back(prompt);
        if first {
            self.focus.dialog_opened();
            if let Some(engine) = &self.engine {
                engine.focus_shell();
            }
            self.sync_engine_focus(true);
        }
    }

    /// Drops CEF-cancelled prompts without answering (the engine
    /// already completed those callbacks). Emptying the queue runs
    /// the same focus-restore rule as an answer.
    fn retain_prompts(&mut self, keep: impl Fn(&PendingPrompt) -> bool) {
        let before = self.pending_prompts.len();
        self.pending_prompts.retain(keep);
        if before > 0 && self.pending_prompts.is_empty() {
            self.after_prompts_drained();
        }
    }

    /// Focus rule for "no prompt is pending anymore".
    fn after_prompts_drained(&mut self) {
        if self.focus.dialog_dismissed() {
            if let Some(engine) = &mut self.engine {
                engine.restore_page_focus();
            }
        }
        // Re-assert the drained chrome state through the seam
        // (chrome-unfocused in the prior-Page restore case).
        self.sync_engine_host_focus();
    }

    /// Answers and pops the front prompt (the spike renders only it).
    /// `approve` is the affirmative button; `None` dismisses/cancels.
    fn answer_front_prompt(&mut self, approve: bool) {
        let Some(prompt) = self.pending_prompts.pop_front() else {
            return;
        };
        if let Some(engine) = &mut self.engine {
            match &prompt {
                PendingPrompt::Js(event) => {
                    let input = if matches!(event.kind, JsDialogKind::Prompt) && approve {
                        Some(event.default_text.clone())
                    } else {
                        None
                    };
                    engine.answer_js_dialog(event.request_id, event.tab_id, approve, input);
                }
                PendingPrompt::Permission(event) => {
                    engine.answer_permission_prompt(
                        event.request_id,
                        event.tab_id,
                        approve,
                        event.permissions,
                    );
                }
                PendingPrompt::ContextMenu(event) => {
                    let command = if approve { Some(0) } else { None };
                    engine.answer_context_menu(event.request_id, event.tab_id, command);
                }
                PendingPrompt::Protocol(event) => {
                    if approve && !protocol::launch_approved(&event.url) {
                        eprintln!(
                            "tessera-gpui-spike: approved protocol launch rejected for {}",
                            event.url
                        );
                    }
                }
            }
        }
        if self.pending_prompts.is_empty() {
            self.after_prompts_drained();
        }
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

    /// Opens a genuinely private tab (finding D): session marks it
    /// private and the engine is told before reconcile can create its
    /// browser (mirrors the popup path's `set_tab_private` ordering).
    pub fn new_private_tab(&mut self) -> u64 {
        let id = self.session.new_private_tab();
        if let Some(engine) = &mut self.engine {
            engine.set_tab_private(id);
        }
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
        // Mirrors the egui shell: session flag plus a direct engine
        // reload for web tabs (reconcile alone does not reload).
        self.session.reload_active();
        if !Engine::is_internal(self.session.active_url()) {
            if let (Some(engine), Some(tab_id)) = (
                &mut self.engine,
                self.session.active_tab().map(|tab| tab.id),
            ) {
                engine.reload_tab(tab_id);
            }
        }
        self.reconcile_engine();
    }

    /// Enter-key path shared by the input handler: navigates on
    /// non-blank text (the page takes keyboard ownership) and
    /// ALWAYS leaves edit mode — on failure too — so the handler
    /// can land focus on the root handle instead of stranding
    /// GPUI keybindings on the unmounted Input (final-review
    /// Important 2; blank Enter used to unmount without restoring).
    /// Returns true when a navigation was submitted.
    pub fn enter_omnibox(&mut self, text: &str) -> bool {
        let submitted = self.submit_omnibox_text(text);
        if submitted {
            self.focus.submitted();
            if let Some(engine) = &mut self.engine {
                engine.on_address_submitted();
            }
        }
        self.omnibox_editing = false;
        self.reconcile_engine();
        submitted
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

    /// Hands GPUI focus to the root handle (see `root_focus`).
    fn focus_root(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = &self.root_focus {
            handle.focus(window, cx);
        }
    }

    /// Leaves omnibox edit mode (unmounting the Input) and lands
    /// GPUI focus on the root handle, so shell keybindings keep
    /// dispatching afterwards (final-review Important 2: every
    /// path that clears `omnibox_editing` in response to a user
    /// action must end with a focused element — the root handle
    /// or a still-mounted Input).
    fn leave_omnibox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.omnibox_editing = false;
        self.focus_root(window, cx);
    }

    /// Feeds the engine's host-focus seam (final-review
    /// Important 1). Order contract: shell `FocusTransfer`
    /// transitions run FIRST at every call site; this seam runs
    /// second so the engine's `apply_page_focus` sees the final
    /// chrome state. `window_focused` is the effective test —
    /// parent-is-foreground including a CEF child holding OS
    /// focus — mirroring `cef.rs handle_window_event`.
    fn sync_engine_focus(&mut self, chrome_focused: bool) {
        let parent_hwnd = self.parent_hwnd;
        if let Some(engine) = &mut self.engine {
            engine.host_focus_changed(
                parent_hwnd.is_some_and(foreground_is_parent),
                chrome_focused,
            );
        }
    }

    /// Re-asserts the current chrome state (omnibox editing or a
    /// pending prompt) through the engine seam; used on tab
    /// activation/switch and prompt-drain paths.
    fn sync_engine_host_focus(&mut self) {
        let chrome_focused = self.omnibox_editing || !self.pending_prompts.is_empty();
        self.sync_engine_focus(chrome_focused);
    }

    fn focus_omnibox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.omnibox_editing = true;
        self.focus.omnibox_focused();
        if let Some(engine) = &self.engine {
            engine.focus_shell();
        }
        self.sync_engine_focus(true);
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
                        let was_editing = this.omnibox_editing;
                        this.switch_space(space_index);
                        this.sync_omnibox_to_active_tab(window, cx);
                        if was_editing {
                            this.leave_omnibox(window, cx);
                        }
                        this.sync_engine_host_focus();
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
                            let was_editing = this.omnibox_editing;
                            if this.activate_tab_by_id(tab_id) {
                                this.sync_omnibox_to_active_tab(window, cx);
                                if was_editing {
                                    this.leave_omnibox(window, cx);
                                }
                                this.sync_engine_host_focus();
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
                                    let was_editing = this.omnibox_editing;
                                    this.close_tab_by_id(tab_id);
                                    this.sync_omnibox_to_active_tab(window, cx);
                                    if was_editing {
                                        this.leave_omnibox(window, cx);
                                    }
                                    this.sync_engine_host_focus();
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
                    let was_editing = this.omnibox_editing;
                    this.new_tab();
                    this.sync_omnibox_to_active_tab(window, cx);
                    if was_editing {
                        this.leave_omnibox(window, cx);
                    }
                    this.sync_engine_host_focus();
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

    /// Page-click detection (spike-grade): the CEF child HWND covers
    /// the page-area div, so that div never receives the click. When
    /// no chrome widget holds GPUI focus (focus is empty or fell back
    /// to the root handle) while our top-level window is still the OS
    /// foreground window, the click went to the native child — the
    /// same foreground test `cef.rs` uses for winit. Runs per render
    /// (renders follow blur notifications), guarded by the transfer
    /// state so it can only fire after chrome focus.
    fn detect_page_click(&mut self, window: &Window, cx: &Context<Self>) {
        if !self.focus.may_be_page_click()
            || self.omnibox_editing
            || !self.pending_prompts.is_empty()
            || self.engine.is_none()
        {
            return;
        }
        let Some(hwnd) = self.parent_hwnd else {
            return;
        };
        let web_active = self
            .session
            .active_tab()
            .is_some_and(|tab| !Engine::is_internal(&tab.url));
        // "No chrome widget focused": GPUI focus is empty, or it fell
        // back to the root handle after the omnibox blurred/unmounted.
        let chrome_unfocused = window.focused(cx).is_none_or(|focused| {
            self.root_focus
                .as_ref()
                .is_some_and(|root| focused == *root)
        });
        if web_active && chrome_unfocused && foreground_is_parent(hwnd) {
            self.focus.page_clicked();
            // Mirror into the engine the way egui's focus-epoch path
            // does (`on_page_click`), so `apply_page_focus` hosts the
            // click's OS focus instead of revoking it.
            if let Some(engine) = &mut self.engine {
                engine.on_page_click();
            }
        }
    }

    fn prompt_button(
        id: &'static str,
        label: &'static str,
        cx: &Context<Self>,
        approve: bool,
    ) -> Button {
        Button::new(id).small().label(label).on_click(cx.listener(
            move |this, _event, window, cx| {
                this.answer_front_prompt(approve);
                if this.pending_prompts.is_empty() {
                    this.focus_root(window, cx);
                }
                cx.notify();
            },
        ))
    }

    /// Spike-minimal prompt surface: a strip under the toolbar (a true
    /// overlay over the page is impossible — the native CEF child sits
    /// above GPUI's surface; the strip instead pushes the measured
    /// content bounds down and the child follows). Renders only the
    /// front queued prompt with its answer buttons wired to the
    /// engine `answer_*` continuations.
    fn render_prompt_strip(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let Some(prompt) = self.pending_prompts.front() else {
            return div().into_any_element();
        };
        let text = match prompt {
            PendingPrompt::Js(event) => {
                let verb = match event.kind {
                    JsDialogKind::Alert => "Page says",
                    JsDialogKind::Confirm => "Page asks",
                    JsDialogKind::Prompt => "Page prompts (answers with its default text)",
                    JsDialogKind::BeforeUnload { .. } => "Page asks to leave",
                };
                format!("{verb}: {} ({})", event.message, event.origin)
            }
            PendingPrompt::Permission(event) => {
                let names = if event.media {
                    tessera_browser::engine::media_permission_names(event.permissions)
                } else {
                    tessera_browser::engine::permission_names(event.permissions)
                };
                format!("Allow {} on {}?", names.join(", "), event.origin)
            }
            PendingPrompt::ContextMenu(event) => {
                let target = if event.link_url.is_empty() {
                    event.page_url.clone()
                } else {
                    event.link_url.clone()
                };
                format!("Page menu: {target}")
            }
            PendingPrompt::Protocol(event) => {
                format!("Open {} with {}?", event.url, event.app_label)
            }
        };
        let buttons = prompt_buttons(prompt);
        h_flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.0))
                    .child(text),
            )
            .child(Self::prompt_button(
                "prompt-approve",
                buttons.primary_label,
                cx,
                buttons.primary_approve,
            ))
            .when_some(buttons.dismiss_label, |this, dismiss_label| {
                this.child(Self::prompt_button(
                    "prompt-dismiss",
                    dismiss_label,
                    cx,
                    false,
                ))
            })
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
            Some(tab) if self.engine.is_some() => (
                tab.title.clone(),
                format!("{} — web content in the CEF child window.", tab.url),
            ),
            Some(tab) => (
                tab.title.clone(),
                format!("{} — engine not wired (see stderr).", tab.url),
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

impl BrowserShell {
    /// Runs the CEF shutdown sequence (finding B). Idempotent via
    /// `Option::take`: first caller (should-close hook, quit hook, or
    /// Drop) does the work; later callers find no engine. Marks
    /// shutdown first so engine wake failures during teardown are not
    /// logged as errors (mirrors the egui Runtime drop). Engine
    /// shutdown posts close tasks, destroys the top-level parent
    /// HWND (which drives CEF's `on_before_close`), waits for
    /// browsers to close, then calls `cef::shutdown()` — it must run
    /// while the parent HWND is still alive, hence the hooks in
    /// `create_engine`; Drop is only the fallback.
    fn shutdown_engine(&mut self) {
        self.engine_shutting_down.store(true, Ordering::Release);
        if let Some(mut engine) = self.engine.take() {
            engine.shutdown();
        }
    }
}

impl Drop for BrowserShell {
    fn drop(&mut self) {
        self.shutdown_engine();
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
        self.detect_page_click(window, cx);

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
                // gpui-kit flex presets center items; without an
                // explicit full height + start alignment the page
                // column collapses to its content height (measured
                // 83px in the Task 4 live check) instead of filling
                // the body row, shrinking the CEF pane with it.
                .h_full()
                .justify_start()
                .items_stretch()
                .child(self.render_page_area(cx).into_any_element()),
        );

        div()
            .key_context("BrowserShell")
            .when_some(self.root_focus.clone(), |this, handle| {
                this.track_focus(&handle)
            })
            .on_action(cx.listener(|this, _: &FocusOmnibox, window, cx| {
                this.focus_omnibox(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewBrowserTab, window, cx| {
                let was_editing = this.omnibox_editing;
                this.new_tab();
                this.sync_omnibox_to_active_tab(window, cx);
                if was_editing {
                    this.leave_omnibox(window, cx);
                }
                this.sync_engine_host_focus();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CloseBrowserTab, window, cx| {
                if let Some(id) = this.session.active_tab().map(|tab| tab.id) {
                    let was_editing = this.omnibox_editing;
                    this.close_tab_by_id(id);
                    this.sync_omnibox_to_active_tab(window, cx);
                    if was_editing {
                        this.leave_omnibox(window, cx);
                    }
                    this.sync_engine_host_focus();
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
            .child(self.render_prompt_strip(cx).into_any_element())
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

    #[test]
    fn focusing_omnibox_marks_chrome_ownership() {
        let mut focus = FocusTransfer::new();
        focus.submitted();
        assert_eq!(focus.owner(), FocusOwner::Page);
        focus.omnibox_focused();
        assert_eq!(focus.owner(), FocusOwner::Chrome);
    }

    #[test]
    fn submitting_marks_page_ownership() {
        let mut focus = FocusTransfer::new();
        focus.omnibox_focused();
        focus.submitted();
        assert_eq!(focus.owner(), FocusOwner::Page);
    }

    #[test]
    fn dialog_from_page_restores_page_on_dismiss() {
        let mut focus = FocusTransfer::new();
        focus.submitted();
        focus.dialog_opened();
        assert_eq!(focus.owner(), FocusOwner::Chrome);
        assert!(focus.dialog_dismissed(), "prior Page owner is restored");
        assert_eq!(focus.owner(), FocusOwner::Page);
    }

    #[test]
    fn dialog_from_chrome_stays_chrome_on_dismiss() {
        let mut focus = FocusTransfer::new();
        focus.omnibox_focused();
        focus.dialog_opened();
        assert_eq!(focus.owner(), FocusOwner::Chrome);
        assert!(!focus.dialog_dismissed(), "no page restore from Chrome");
        assert_eq!(focus.owner(), FocusOwner::Chrome);
    }

    #[test]
    fn blur_without_dialog_does_not_change_owner() {
        let mut focus = FocusTransfer::new();
        focus.submitted();
        focus.on_blur();
        assert_eq!(focus.owner(), FocusOwner::Page);

        focus.omnibox_focused();
        focus.on_blur();
        assert_eq!(focus.owner(), FocusOwner::Chrome);
    }

    #[test]
    fn context_menu_dismiss_button_cancels_instead_of_command_zero() {
        // Regression (fix round 1, finding C): the context-menu strip's
        // only button was labelled "Dismiss" but passed approve=true,
        // which answer_front_prompt maps to Some(0) — an affirmative
        // menu command. Dismiss must cancel (false → None).
        let buttons = prompt_buttons(&PendingPrompt::ContextMenu(ContextMenuEvent {
            request_id: 1,
            tab_id: 2,
            x: 0,
            y: 0,
            link_url: "https://example.com/".to_owned(),
            unfiltered_link_url: String::new(),
            source_url: String::new(),
            page_url: "https://example.com/".to_owned(),
            selection_text: String::new(),
            is_editable: false,
            can_undo: false,
            can_redo: false,
            can_cut: false,
            can_copy: false,
            can_paste: false,
            can_delete: false,
            can_select_all: false,
        }));
        assert_eq!(buttons.primary_label, "Dismiss");
        assert!(
            !buttons.primary_approve,
            "menu Dismiss must answer false (cancel), never command 0"
        );
        assert_eq!(buttons.dismiss_label, None, "menu has a single button");

        // Affirmative prompts keep approve=true on their primary button.
        let js = prompt_buttons(&PendingPrompt::Js(JsDialogEvent {
            request_id: 3,
            tab_id: 2,
            kind: JsDialogKind::Confirm,
            message: "sure?".to_owned(),
            default_text: String::new(),
            origin: "https://example.com".to_owned(),
        }));
        assert!(js.primary_approve, "confirm OK stays affirmative");
        assert_eq!(js.dismiss_label, Some("Cancel"));
    }

    #[test]
    fn new_private_tab_creates_private_active_tab() {
        // Regression (fix round 1, finding D): NewPrivateTab must
        // never silently downgrade to a normal tab.
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.omnibox_editing = true;
        let id = shell.new_private_tab();
        let active = shell
            .session
            .active_tab()
            .expect("private tab becomes active");
        assert_eq!(active.id, id);
        assert!(active.private, "new private tab is marked private");
        assert!(!shell.omnibox_editing, "new private tab exits edit mode");
    }

    #[test]
    fn blank_enter_leaves_edit_mode_without_navigating() {
        // Regression (GPUI spike final review, Important 2): a blank
        // Enter used to unmount the focused Input (editing=false)
        // without restoring root focus, stranding GPUI keybindings.
        // The enter path must leave edit mode on BOTH outcomes so the
        // handler can land focus on the root handle.
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.omnibox_editing = true;
        let url_before = shell.session.active_url().to_owned();
        assert!(!shell.enter_omnibox("   "), "blank submit is a no-op");
        assert_eq!(shell.session.active_url(), url_before);
        assert!(
            !shell.omnibox_editing,
            "failed enter still leaves edit mode (handler restores root focus)"
        );

        shell.omnibox_editing = true;
        assert!(shell.enter_omnibox("example.com"));
        assert_eq!(shell.session.active_url(), "https://example.com");
        assert!(!shell.omnibox_editing, "successful enter leaves edit mode");
    }

    #[test]
    fn prompt_buttons_cover_js_and_consent_kinds() {
        let js = |kind| {
            prompt_buttons(&PendingPrompt::Js(JsDialogEvent {
                request_id: 1,
                tab_id: 2,
                kind,
                message: "m".to_owned(),
                default_text: "d".to_owned(),
                origin: "https://example.com".to_owned(),
            }))
        };
        let alert = js(JsDialogKind::Alert);
        assert_eq!(alert.primary_label, "OK");
        assert!(alert.primary_approve);
        assert_eq!(alert.dismiss_label, Some("Dismiss"));

        let prompt = js(JsDialogKind::Prompt);
        assert_eq!(prompt.primary_label, "OK");
        assert!(prompt.primary_approve);
        assert_eq!(prompt.dismiss_label, Some("Cancel"));

        let unload = js(JsDialogKind::BeforeUnload { is_reload: false });
        assert_eq!(unload.primary_label, "Leave");
        assert!(unload.primary_approve);
        assert_eq!(unload.dismiss_label, Some("Cancel"));

        let permission = prompt_buttons(&PendingPrompt::Permission(PermissionPromptEvent {
            request_id: 1,
            tab_id: 2,
            origin: "https://example.com".to_owned(),
            permissions: 4096,
            media: true,
        }));
        assert_eq!(permission.primary_label, "Allow");
        assert!(permission.primary_approve);
        assert_eq!(permission.dismiss_label, Some("Block"));

        let protocol = prompt_buttons(&PendingPrompt::Protocol(ProtocolConsentEvent {
            tab_id: 2,
            url: "app://open".to_owned(),
            scheme: "app".to_owned(),
            app_label: "App".to_owned(),
        }));
        assert_eq!(protocol.primary_label, "Open");
        assert!(protocol.primary_approve);
        assert_eq!(protocol.dismiss_label, Some("Block"));
    }

    #[test]
    fn activating_unknown_tab_returns_false() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let before = active_id(&shell);
        assert!(!shell.activate_tab_by_id(u64::MAX));
        assert_eq!(
            active_id(&shell),
            before,
            "unknown id leaves the active tab"
        );
    }

    #[test]
    fn nested_dialog_open_keeps_first_prior_owner() {
        let mut focus = FocusTransfer::new();
        focus.submitted();
        focus.dialog_opened();
        focus.dialog_opened();
        assert!(focus.dialog_dismissed(), "first prior owner wins");
        assert_eq!(focus.owner(), FocusOwner::Page);
    }
}
