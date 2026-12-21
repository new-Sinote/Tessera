//! Shared Tarn-style 28x28 chrome icon button (`toolbar_button`).
//! Not a standalone toolbar surface: used by sidebar, find bar, root toggle.

use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, Context, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, Window,
};

use super::BrowserShell;

impl BrowserShell {
    /// Tarn `icon_frame`/`icon_button` (28x28, row radius, hover
    /// fill, 16px glyph) on gpui-kit divs. Disabled buttons render
    /// at 40% opacity with no click handler.
    pub(super) fn toolbar_button(
        id: &'static str,
        icon: crate::tarn_icon::Icon,
        _label: &'static str,
        disabled: bool,
        cx: &Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let glyph_color = if disabled {
            theme.muted_foreground
        } else {
            theme.foreground
        };
        let mut button = div()
            .id(id)
            .w(px(28.0))
            .h(px(28.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .relative()
            .rounded(px(crate::theme::RADIUS_ROW))
            .when(disabled, |this| this.opacity(0.4))
            .when(!disabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
            })
            .child(crate::tarn_icon::icon(
                icon,
                crate::tarn_icon::ICON_MEDIUM,
                glyph_color.into(),
            ));
        if !disabled {
            button = button.on_click(cx.listener(move |this, _event, window, cx| {
                on_click(this, window, cx);
            }));
        }
        button
    }
}
