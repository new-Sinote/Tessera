//! Find-bar strip rendering (`render_find_bar`); find state and
//! engine calls remain on `BrowserShell` in `shell/mod.rs`.

use gpui_kit::component::h_flex;
use gpui_kit::component::input::Input;
use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::{
    div, px, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled,
};

use super::BrowserShell;

impl BrowserShell {
    /// Find strip (Orbit `render_find_bar` pattern): a bar under
    /// the toolbar — it pushes the measured content bounds down
    /// like the prompt strip, since a true overlay over the
    /// native CEF child is impossible. Typing searches live
    /// (subscription `Change`), Enter finds next, Close stops.
    pub(super) fn render_find_bar(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        if !self.find_visible {
            return div().into_any_element();
        }
        let Some(input) = &self.find_input else {
            return div().into_any_element();
        };
        h_flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .child(div().text_size(px(12.0)).child("Find"))
            .child(div().w(px(220.0)).child(Input::new(input)))
            .child(Self::toolbar_button(
                "find-next",
                crate::tarn_icon::Icon::ArrowDown,
                "Find next",
                false,
                cx,
                |this, _window, cx| {
                    let text = this
                        .find_input
                        .as_ref()
                        .map_or_else(String::new, |input| input.read(cx).value().to_string());
                    this.run_find(&text, true, true);
                    cx.notify();
                },
            ))
            .child(Self::toolbar_button(
                "find-prev",
                crate::tarn_icon::Icon::ArrowUp,
                "Find previous",
                false,
                cx,
                |this, _window, cx| {
                    let text = this
                        .find_input
                        .as_ref()
                        .map_or_else(String::new, |input| input.read(cx).value().to_string());
                    this.run_find(&text, false, true);
                    cx.notify();
                },
            ))
            .child(
                div()
                    .id("find-close")
                    .flex_shrink_0()
                    .size(px(24.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(|this, _event, window, cx| {
                        this.close_find(window, cx);
                    }))
                    .child(crate::tarn_icon::icon(
                        crate::tarn_icon::Icon::Close,
                        crate::tarn_icon::ICON,
                        theme.muted_foreground.into(),
                    )),
            )
            .into_any_element()
    }
}
