//! Shared Tarn-style 28x28 chrome icon button (`toolbar_button`).
//! Not a standalone toolbar surface: used by sidebar, find bar, root toggle.

use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window, WindowControlArea,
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
            .occlude()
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

    /// One custom window-control button (Slice A): 28px tall to match
    /// `HEADER_BUTTON`, tagged with its OS control area so GPUI/Windows
    /// performs drag/snap/min/max/close natively. No click listeners —
    /// the NC-button OS path is the single actor; Close posts WM_CLOSE
    /// into the existing clean-shutdown path (`on_window_should_close`).
    pub(super) fn window_control_button(
        id: &'static str,
        area: WindowControlArea,
        icon: crate::tarn_icon::Icon,
        is_maximized: bool,
        compact: bool,
        cx: &Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        // Sidebar header row is width-capped (271px): compact
        // controls at 24px keep Min/Max/Close inside the sidebar.
        let button_size = if compact {
            crate::theme::HEADER_BUTTON - 4.0
        } else {
            crate::theme::HEADER_BUTTON
        };
        let theme = cx.theme();
        let glyph: gpui_kit::AnyElement = if area == WindowControlArea::Max {
            // No square glyph in the live set: draw the maximize box as a
            // bordered div (Tarn pattern). Restore = two offset 8px boxes
            // in a 12px field so the overlap stays visible.
            const BOX: f32 = 8.0;
            if is_maximized {
                div()
                    .relative()
                    .w(px(12.0))
                    .h(px(12.0))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .w(px(BOX))
                            .h(px(BOX))
                            .border_1()
                            .border_color(theme.muted_foreground),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .w(px(BOX))
                            .h(px(BOX))
                            .border_1()
                            .border_color(theme.muted_foreground)
                            .bg(theme.background),
                    )
                    .into_any_element()
            } else {
                div()
                    .w(px(BOX))
                    .h(px(BOX))
                    .border_1()
                    .border_color(theme.muted_foreground)
                    .into_any_element()
            }
        } else {
            crate::tarn_icon::icon(
                icon,
                crate::tarn_icon::ICON_MEDIUM,
                theme.muted_foreground.into(),
            )
            .into_any_element()
        };
        div()
            .id(id)
            .w(px(button_size))
            .h(px(button_size))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .relative()
            .rounded(px(crate::theme::RADIUS_ROW))
            .cursor_pointer()
            .occlude()
            .window_control_area(area)
            .hover(|style| style.bg(theme.sidebar_accent))
            .child(glyph)
    }

    /// Shared Min/Max/Close cluster for both chrome rows (sidebar header
    /// and sidebar-hidden strip). The OS control areas do the work.
    pub(super) fn window_controls(
        window_is_maximized: bool,
        compact: bool,
        cx: &Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::component::h_flex;
        h_flex()
            .flex_none()
            .items_center()
            .child(Self::window_control_button(
                "window-minimize",
                WindowControlArea::Min,
                crate::tarn_icon::Icon::Minus,
                window_is_maximized,
                compact,
                cx,
            ))
            .child(Self::window_control_button(
                "window-maximize",
                WindowControlArea::Max,
                crate::tarn_icon::Icon::Copy,
                window_is_maximized,
                compact,
                cx,
            ))
            .child(Self::window_control_button(
                "window-close",
                WindowControlArea::Close,
                crate::tarn_icon::Icon::Close,
                window_is_maximized,
                compact,
                cx,
            ))
    }
}
