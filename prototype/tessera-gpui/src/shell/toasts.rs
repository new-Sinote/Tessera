//! Toast strips rendered under the shell chrome; toast state stays
//! on `BrowserShell` in `shell/mod.rs`.

use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    div, px, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled,
};

use super::BrowserShell;

impl BrowserShell {
    /// Toast strips (Orbit `render_toast` pattern), stacked under
    /// the toolbar; each dismisses manually (the spike has no
    /// timer task — labelled shortcut, not hidden behaviour).
    pub(super) fn render_toasts(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let mut column = v_flex();
        for (index, text) in self.toasts.iter().enumerate() {
            column = column.child(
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
                            .child(text.clone()),
                    )
                    .child(
                        div()
                            .id(format!("toast-dismiss-{index}"))
                            .flex_shrink_0()
                            .size(px(20.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.dismiss_oldest_toast();
                                cx.notify();
                            }))
                            .child(crate::tarn_icon::icon(
                                crate::tarn_icon::Icon::Close,
                                crate::tarn_icon::ICON,
                                theme.muted_foreground.into(),
                            )),
                    ),
            );
        }
        column.into_any_element()
    }
}
