//! Prompt-strip rendering, the compact context-menu popup window,
//! and the prompt button helper for queued JS, permission, context-menu
//! and protocol prompts (state stays in `mod.rs`).

use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::component::{h_flex, v_flex, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, point, px, size, AppContext, Bounds, Context, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, Render, StatefulInteractiveElement, Styled, Task,
    TitlebarOptions, WeakEntity, Window, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions,
};
use tessera_browser::engine::{ContextMenuEvent, JsDialogKind};

use super::{
    area_display_name, context_menu_rows, filing_menu_rows, prompt_buttons, BrowserShell,
    ContextMenuChoice, PendingPrompt,
};

/// Compact context-menu metrics (logical px; mirrors the old egui
/// `paint_context_menu` 240 px panel / 28 px rows).
pub(super) const CONTEXT_MENU_WIDTH: f32 = 240.0;
pub(super) const CONTEXT_MENU_ROW_HEIGHT: f32 = 28.0;
pub(super) const CONTEXT_MENU_PADDING: f32 = 6.0;
pub(super) const CONTEXT_MENU_MARGIN: f32 = 8.0;

/// Window-local logical placement for the compact context menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ContextMenuPlacement {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub max_height: f32,
}

/// Places the menu at the click point (translated through the page
/// origin, or treated as window-relative when bounds are unknown) and
/// clamps it inside the window margins. A menu that would overflow the
/// right or bottom edge shifts left/up; a tiny window narrows the panel
/// and caps its height so the rows scroll instead of clipping.
pub(super) fn place_context_menu(
    page_origin: Option<(f32, f32)>,
    click: (i32, i32),
    menu_size: (f32, f32),
    window_size: (f32, f32),
    margin: f32,
) -> ContextMenuPlacement {
    let (origin_x, origin_y) = page_origin.unwrap_or((0.0, 0.0));
    let anchor_x = origin_x + click.0 as f32;
    let anchor_y = origin_y + click.1 as f32;
    let window_w = window_size.0.max(0.0);
    let window_h = window_size.1.max(0.0);
    let margin = margin.max(0.0);
    let margin_x = margin.min(window_w / 2.0);
    let margin_y = margin.min(window_h / 2.0);
    let usable_w = (window_w - margin_x * 2.0).max(0.0);
    let usable_h = (window_h - margin_y * 2.0).max(0.0);
    let width = menu_size.0.max(0.0).min(usable_w);
    let height = menu_size.1.max(0.0).min(usable_h);
    let max_left = (window_w - margin_x - width).max(margin_x);
    let max_top = (window_h - margin_y - height).max(margin_y);
    ContextMenuPlacement {
        left: anchor_x.clamp(margin_x, max_left),
        top: anchor_y.clamp(margin_y, max_top),
        width,
        max_height: usable_h,
    }
}

/// Height of the compact panel for `choice_count` rows (padding +
/// rows; matches the render in [`ContextMenuPopupView`]).
pub(super) fn context_menu_height(choice_count: usize) -> f32 {
    CONTEXT_MENU_PADDING * 2.0 + choice_count as f32 * CONTEXT_MENU_ROW_HEIGHT
}

// No frame-top compensation: GPUI Fast's `WindowBorderOffset`
// already accounts for the one-sided top frame (top = 0 when the
// title bar is hidden), so the requested bounds land exactly.
// Earlier compensations (31px, then 12px, then 21px at 100%)
// shifted the popup up without removing the strip — the strip is
// the platform's own caption area inside the window rect, not a
// placement error (owner screenshots 2026-12-26, bug 1).

/// Screen-space popup bounds for the menu: the window-local
/// placement translated by the main window's inner origin, clamped
/// so the panel stays on the main window even when the click sits
/// near an edge. The height is `menu_height` (the natural panel
/// height) rather than the placement's scroll cap, so a short menu
/// does not open a tall window full of empty panel background.
pub(super) fn context_menu_popup_bounds(
    placement: ContextMenuPlacement,
    inner_origin: (f32, f32),
    menu_height: f32,
) -> Bounds<Pixels> {
    let height = menu_height.max(0.0).min(placement.max_height);
    Bounds::new(
        point(
            px(inner_origin.0 + placement.left),
            px(inner_origin.1 + placement.top),
        ),
        size(px(placement.width), px(height)),
    )
}

/// Logical origin of the CEF page view inside the window. CEF click
/// coordinates are view-relative DIPs, so add the measured page-card
/// origin (plus the letterbox inset when that opt-in is enabled).
pub(super) fn context_menu_page_origin(
    bounds: Option<Bounds<Pixels>>,
    scale: f32,
    letterbox: bool,
) -> Option<(f32, f32)> {
    let bounds = bounds?;
    let mut x = bounds.origin.x.to_f64() as f32;
    let mut y = bounds.origin.y.to_f64() as f32;
    if letterbox {
        let scale_f64 = f64::from(scale.max(0.01));
        let physical_w = (bounds.size.width.to_f64() * scale_f64).round().max(0.0) as u32;
        let physical_h = (bounds.size.height.to_f64() * scale_f64).round().max(0.0) as u32;
        let (offset_x, offset_y, _, _) =
            tessera_browser::engine::geometry::letterbox_rect(physical_w, physical_h, 200, 200);
        let scale_f32 = scale_f64 as f32;
        x += offset_x as f32 / scale_f32;
        y += offset_y as f32 / scale_f32;
    }
    Some((x, y))
}

impl BrowserShell {
    fn prompt_button(
        id: &'static str,
        label: &'static str,
        cx: &Context<Self>,
        approve: bool,
    ) -> Button {
        Button::new(id).small().label(label).on_click(cx.listener(
            move |this, _event, window, cx| {
                this.answer_visible_prompt(approve);
                if this.pending_prompts.is_empty() {
                    this.focus_root(window, cx);
                }
                cx.notify();
            },
        ))
    }

    /// Prompt strip under the page chrome for JS dialogs, permission
    /// prompts and protocol consent (a strip can push the measured
    /// content bounds down before reconcile; the context menu is a
    /// separate anchored overlay below so it never shifts the page).
    pub(super) fn render_prompt_strip(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let Some(prompt) = self.visible_prompt() else {
            return div().into_any_element();
        };
        let text = match prompt {
            PendingPrompt::Js(event) => {
                let verb = match event.kind {
                    JsDialogKind::Alert => "Page says",
                    JsDialogKind::Confirm => "Page asks",
                    JsDialogKind::Prompt => "Page prompts",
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
            PendingPrompt::ContextMenu(_) => return div().into_any_element(),
            PendingPrompt::Protocol(event) => {
                format!("Open {} with {}?", event.url, event.app_label)
            }
        };
        let buttons = prompt_buttons(prompt);
        let mut strip = h_flex()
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
            );
        // prompt() text entry (M4): typed text wins over the default.
        if matches!(prompt, PendingPrompt::Js(e) if matches!(e.kind, JsDialogKind::Prompt)) {
            if let Some(input) = &self.prompt_input {
                strip = strip.child(div().w(px(220.0)).child(Input::new(input)));
            }
        }
        strip = strip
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
            });
        strip.into_any_element()
    }

    fn context_menu_choices(&self, event: &ContextMenuEvent) -> Vec<ContextMenuChoice> {
        let mut choices = context_menu_rows(
            !event.link_url.is_empty(),
            !event.source_url.is_empty(),
            !event.selection_text.is_empty(),
            event.is_editable,
            !event.page_url.is_empty(),
        );
        choices.extend(filing_menu_rows(
            &self.session,
            event.tab_id,
            !event.link_url.is_empty(),
        ));
        choices
    }

    /// Opens the context menu in a separate top-level popup window
    /// positioned at the right-click point. The main-window render
    /// draws nothing for the menu anymore: a GPUI overlay would sit
    /// behind the native CEF child HWND, and hiding that child (the
    /// old approach) exposed the translucent backdrop as a dim.
    /// `focus: false` shows the popup without activating it
    /// (`SW_SHOWNOACTIVATE`), so the shell keeps Esc routing; a
    /// click inside the popup activates it and routes back through
    /// `WeakEntity::update_in` with the main window.
    pub(super) fn open_context_menu_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.context_menu_popup_request.is_some() {
            return;
        }
        let Some(event) = self.visible_prompt().and_then(|prompt| match prompt {
            PendingPrompt::ContextMenu(event) => Some(event.clone()),
            _ => None,
        }) else {
            return;
        };
        let choices = self.context_menu_choices(&event);
        let menu_height = context_menu_height(choices.len());
        let viewport = window.viewport_size();
        let placement = place_context_menu(
            context_menu_page_origin(
                self.content_bounds,
                self.window_scale_factor,
                self.settings.privacy.letterbox_viewport,
            ),
            (event.x, event.y),
            (CONTEXT_MENU_WIDTH, menu_height),
            (
                viewport.width.to_f64() as f32,
                viewport.height.to_f64() as f32,
            ),
            CONTEXT_MENU_MARGIN,
        );
        #[allow(clippy::redundant_closure_for_method_calls)]
        let labels: Vec<String> = choices
            .iter()
            .map(|choice| self.context_menu_label(&event, *choice))
            .collect();
        let inner = window.inner_window_bounds().get_bounds();
        let origin = (
            inner.origin.x.to_f64() as f32,
            inner.origin.y.to_f64() as f32,
        );
        let bounds = context_menu_popup_bounds(placement, origin, menu_height);
        let request_id = event.request_id;
        self.context_menu_popup_request = Some(request_id);
        let shell = cx.weak_entity();
        let task: Task<()> = cx.spawn(async move |_weak_shell, cx| {
            let opened = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    kind: WindowKind::PopUp,
                    focus: false,
                    show: true,
                    is_resizable: false,
                    is_minimizable: false,
                    is_movable: false,
                    window_background: WindowBackgroundAppearance::Transparent,
                    // Hidden title bar (like the main window): the
                    // default `appears_transparent: false` made the
                    // platform draw a ~31px system caption inside the
                    // popup rect — the dark strip above the panel.
                    // With it hidden, `WM_NCCALCSIZE` keeps the client
                    // top at the window top and no strip appears.
                    titlebar: Some(TitlebarOptions {
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                {
                    let shell_for_view = shell.clone();
                    move |_window, cx| {
                        cx.new(|_cx| ContextMenuPopupView {
                            shell: shell_for_view.clone(),
                            request_id,
                            choices,
                            labels,
                            max_height: placement.max_height,
                        })
                    }
                },
            );
            let handle = match opened.await {
                Ok(handle) => handle,
                Err(err) => {
                    eprintln!("tessera-gpui: context menu popup failed to open: {err}");
                    return;
                }
            };
            cx.update(|cx| {
                let _ = shell.update_in(cx, |this, _window, cx| {
                    if this.context_menu_popup_request == Some(request_id) {
                        this.context_menu_popup = Some(handle.into());
                    } else {
                        // Menu already dismissed: drop the orphan.
                        handle
                            .update(cx, |_root, window, _cx| window.remove_window())
                            .ok();
                    }
                });
            });
        });
        task.detach();
    }

    /// Label for one row (pin state and area names need the session).
    fn context_menu_label(&self, event: &ContextMenuEvent, choice: ContextMenuChoice) -> String {
        let is_active_pin = matches!(choice, ContextMenuChoice::TogglePin)
            && self
                .session
                .tab_by_id(event.tab_id)
                .is_some_and(|t| t.pinned);
        match choice {
            ContextMenuChoice::TogglePin if is_active_pin => "Unpin tab".to_owned(),
            ContextMenuChoice::MoveTabToArea(area) => {
                format!("Move tab to {}", area_display_name(&self.session, area))
            }
            ContextMenuChoice::OpenLinkInArea(area) => {
                format!("Open link in {}", area_display_name(&self.session, area))
            }
            _ => choice.label().to_owned(),
        }
    }

    /// Closes the context-menu popup window (if open) and clears the
    /// pending-request marker so a late async open drops itself.
    pub(super) fn close_context_menu_popup(&mut self, cx: &mut Context<Self>) {
        self.context_menu_popup_request = None;
        if let Some(handle) = self.context_menu_popup.take() {
            let _ = handle.update(cx, |_root, window, _cx| window.remove_window());
        }
    }
}

/// Root view of the context-menu popup window: a full-window
/// click-away layer plus the compact panel. Row clicks and
/// outside presses route back to the main shell over
/// `WeakEntity::update_in` (which supplies the main window), then
/// this window removes itself.
struct ContextMenuPopupView {
    shell: WeakEntity<BrowserShell>,
    request_id: u64,
    choices: Vec<ContextMenuChoice>,
    labels: Vec<String>,
    max_height: f32,
}

impl ContextMenuPopupView {
    fn choose(&self, window: &mut Window, cx: &mut Context<Self>, choice: ContextMenuChoice) {
        window.remove_window();
        let shell = self.shell.clone();
        let request_id = self.request_id;
        let _ = shell.update_in(cx, |this, window, cx| {
            if this
                .context_menu_popup_request
                .is_some_and(|id| id == request_id)
            {
                this.run_context_menu_choice(window, cx, choice);
                if this.visible_prompt().is_none() {
                    this.focus_root(window, cx);
                }
            } else {
                // Stale popup (menu superseded): just drop the window.
                this.close_context_menu_popup(cx);
            }
        });
    }

    fn dismiss(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.remove_window();
        let shell = self.shell.clone();
        let request_id = self.request_id;
        let _ = shell.update_in(cx, |this, window, cx| {
            if this
                .context_menu_popup_request
                .is_some_and(|id| id == request_id)
            {
                this.dismiss_context_menu(window, cx);
            } else {
                this.close_context_menu_popup(cx);
            }
        });
    }
}

impl Render for ContextMenuPopupView {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        let _ = window;
        let theme = cx.theme();
        let rows_max_height = (self.max_height - CONTEXT_MENU_PADDING * 2.0).max(0.0);
        let mut rows = v_flex()
            .id("context-menu-rows")
            .items_stretch()
            .max_h(px(rows_max_height))
            .overflow_y_scrollbar();
        for (index, (choice, label)) in self
            .choices
            .iter()
            .copied()
            .zip(self.labels.iter())
            .enumerate()
        {
            let label = label.clone();
            rows = rows.child(
                div()
                    .id(format!("ctx-{index}-{label}"))
                    .w_full()
                    .h(px(CONTEXT_MENU_ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .px_2()
                    .rounded(px(crate::theme::RADIUS_ROW))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .text_size(px(12.0))
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        this.choose(window, cx, choice);
                    }))
                    .child(div().min_w_0().truncate().child(label)),
            );
        }
        let panel = v_flex()
            .id("context-menu-panel")
            .absolute()
            .inset_0()
            .w_full()
            .h_full()
            .max_h(px(self.max_height))
            .items_stretch()
            .p(px(CONTEXT_MENU_PADDING))
            .rounded(px(crate::theme::RADIUS_PANEL))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .text_color(theme.popover_foreground)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _event, _window, cx| {
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_this, _event, _window, cx| {
                    cx.stop_propagation();
                }),
            )
            .child(rows);
        let layer = div()
            .id("context-menu-layer")
            .size_full()
            .relative()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, window, cx| {
                    this.dismiss(window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _event, window, cx| {
                    this.dismiss(window, cx);
                }),
            )
            .child(panel);
        layer.into_any_element()
    }
}
