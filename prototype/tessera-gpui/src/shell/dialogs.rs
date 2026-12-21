//! Prompt-strip rendering and its button helper for queued JS,
//! permission, context-menu and protocol prompts (state stays in `mod.rs`).

use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::component::{h_flex, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled,
};
use tessera_browser::engine::JsDialogKind;

use super::{
    area_display_name, context_menu_rows, filing_menu_rows, prompt_buttons, BrowserShell,
    ContextMenuChoice, PendingPrompt,
};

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

    /// Spike-minimal prompt surface: a strip under the toolbar (a true
    /// overlay over the page is impossible — the native CEF child sits
    /// above GPUI's surface; the strip instead pushes the measured
    /// content bounds down and the child follows). Renders only the
    /// front queued prompt with its answer buttons wired to the
    /// engine `answer_*` continuations.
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
        // Context-menu rows (M4): full egui choice map.
        if let PendingPrompt::ContextMenu(event) = prompt {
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
            for choice in choices {
                let is_active_pin = matches!(choice, ContextMenuChoice::TogglePin)
                    && self
                        .session
                        .tab_by_id(event.tab_id)
                        .is_some_and(|t| t.pinned);
                let label = match choice {
                    ContextMenuChoice::TogglePin if is_active_pin => "Unpin tab".to_owned(),
                    ContextMenuChoice::MoveTabToArea(area) => {
                        format!("Move tab to {}", area_display_name(&self.session, area))
                    }
                    ContextMenuChoice::OpenLinkInArea(area) => {
                        format!("Open link in {}", area_display_name(&self.session, area))
                    }
                    _ => choice.label().to_owned(),
                };
                strip = strip.child(
                    div()
                        .id(format!("ctx-{label}"))
                        .px_2()
                        .py_1()
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .text_size(px(12.0))
                        .on_click(cx.listener(move |this, _event, window, cx| {
                            this.run_context_menu_choice(window, cx, choice);
                            if this.pending_prompts.is_empty() {
                                this.focus_root(window, cx);
                            }
                            cx.notify();
                        }))
                        .child(label),
                );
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
}
