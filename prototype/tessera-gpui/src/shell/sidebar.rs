//! Zen glass sidebar rendering (`render_sidebar`); session and sidebar
//! state remain on `BrowserShell` in `shell/mod.rs`.

use gpui_kit::component::input::Input;
use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AppContext, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, WindowControlArea,
};
use tessera_browser::engine::Engine;

use super::{
    density_metrics, download_label, download_percent, sidebar_sections, BrowserShell,
    SIDEBAR_WIDTH,
};

/// Drag payload for filing a tab onto a workspace dot (Slice B4):
/// tab id (identity) + title (drag-ghost display only; the move
/// itself re-reads state by id).
#[derive(Clone)]
struct DraggedTab {
    tab_id: u64,
    title: String,
}

/// Drag ghost rendered while filing a tab: a small title chip.
struct DraggedTabGhost(String);

impl gpui_kit::Render for DraggedTabGhost {
    fn render(
        &mut self,
        _window: &mut gpui_kit::Window,
        _cx: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded(px(crate::theme::RADIUS_ROW))
            .bg(gpui_kit::rgba(crate::theme::SURFACE_TAB_ACTIVE))
            .text_size(px(12.0))
            .child(self.0.clone())
    }
}

impl BrowserShell {
    /// Zen glass sidebar (measured geometry): borderless flush
    /// column from y=0 — 42px header (menu + sidebar toggle left,
    /// back/forward/reload + Min/Max/Close right), borderless 36px
    /// search/URL pill,
    /// editing omnibox docked below the pill while editing
    /// (Option A: never hidden behind the native CEF child),
    /// equal-width 37px Essentials tiles, Space label, borderless
    /// 36px tab rows, divider + New Tab, live download rows, and a
    /// 38px footer (gear left, Space dots centre, downloads right).
    pub(super) fn render_sidebar(
        &self,
        window_is_maximized: bool,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let metrics = density_metrics(self.settings.appearance.density);
        let active_named = self.session.active_named_space();
        let sidebar_bg = active_named.map_or(theme.sidebar, |space| {
            crate::theme::space_backdrop(space.color, self.dark_mode)
        });
        let active_tabs = self.session.active_area_tabs();
        let active_tab_id = self.session.active_tab().map(|tab| tab.id);
        let active_dot = active_named.map_or(theme.muted_foreground, |space| {
            crate::theme::space_dot(space.color)
        });
        let mut column = v_flex()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .items_stretch()
            .pl(px(crate::theme::SIDEBAR_PAD_LEFT))
            .pr(px(crate::theme::SIDEBAR_PAD_RIGHT))
            .pt(px(crate::theme::SIDEBAR_PAD_TOP))
            .pb(px(crate::theme::SIDEBAR_PAD_BOTTOM))
            .text_size(px(13.0))
            .bg(sidebar_bg)
            .text_color(theme.sidebar_foreground);

        // Header (42px): menu + sidebar toggle left, nav + window
        // controls right. Space switching lives in the footer centre dots.
        let can_back = self.session.can_go_back();
        let can_forward = self.session.can_go_forward();
        let header = h_flex()
            .h(px(crate::theme::HEADER_HEIGHT))
            .flex_none()
            .items_center()
            // Whole header strip drags (buttons occlude their own areas);
            // with Min/Max/Close added the row exactly fills the sidebar.
            .window_control_area(WindowControlArea::Drag)
            .child(Self::toolbar_button(
                "sidebar-menu",
                crate::tarn_icon::Icon::Ellipsis,
                "Menu",
                false,
                cx,
                |this, window, cx| {
                    this.open_internal_page("tessera://settings", window, cx);
                },
            ))
            .child(div().w(px(crate::theme::HEADER_GAP)).flex_none())
            .child(Self::toolbar_button(
                "toggle-sidebar",
                crate::tarn_icon::Icon::Sidebar,
                "Toggle sidebar",
                false,
                cx,
                |this, _window, cx| {
                    this.toggle_sidebar();
                    cx.notify();
                },
            ))
            .child(div().flex_1())
            .child(Self::toolbar_button(
                "go-back",
                crate::tarn_icon::Icon::Back,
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
            .child(div().w(px(crate::theme::HEADER_GAP)).flex_none())
            .child(Self::toolbar_button(
                "go-forward",
                crate::tarn_icon::Icon::Forward,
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
            .child(div().w(px(crate::theme::HEADER_GAP)).flex_none())
            .child(Self::toolbar_button(
                "reload-tab",
                crate::tarn_icon::Icon::Reload,
                "Reload",
                false,
                cx,
                |this, _window, cx| {
                    this.reload_active();
                    cx.notify();
                },
            ))
            // No gap before the window cluster: the fixed row must
            // fit 271px exactly (264px of buttons/gaps + pads);
            // an 8px gap here pushed Close past the sidebar edge.
            .child(Self::window_controls(window_is_maximized, true, cx));
        column = column.child(header);

        // Search / URL pill (36px, borderless). Idle shows the
        // active host; editing swaps in the shared Input plus
        // ranked suggestions directly below (Option A).
        if self.omnibox_editing {
            if let Some(input) = &self.omnibox {
                let query = input.read(cx).value().to_owned();
                column = column.child(
                    div()
                        .id("sidebar-omnibox-input")
                        .h(px(crate::theme::URLBAR_HEIGHT))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(crate::theme::URLBAR_ICON_GAP))
                        .pl(px(crate::theme::URLBAR_PAD_LEFT))
                        .pr(px(crate::theme::URLBAR_PAD_RIGHT))
                        .rounded(px(crate::theme::URLBAR_RADIUS))
                        .bg(gpui_kit::rgba(crate::theme::SURFACE_URLBAR))
                        .child(crate::tarn_icon::icon(
                            crate::tarn_icon::Icon::Search,
                            crate::tarn_icon::ICON,
                            theme.muted_foreground.into(),
                        ))
                        .child(div().flex_1().min_w_0().child(Input::new(input))),
                );
                let suggestions = self.current_suggestions(&query);
                if !suggestions.is_empty() {
                    let mut panel = v_flex()
                        .mt(px(4.0))
                        .gap_1()
                        .p_1()
                        .rounded(px(crate::theme::RADIUS_PANEL))
                        .bg(theme.popover);
                    for suggestion in suggestions {
                        let insert = suggestion.insert.clone();
                        panel = panel.child(
                            div()
                                .id(format!("suggestion-{}", suggestion.insert))
                                .h(px(30.0))
                                .flex()
                                .items_center()
                                .gap_2()
                                .px_2()
                                .rounded(px(crate::theme::RADIUS_ROW))
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .on_click(cx.listener(move |this, _event, window, cx| {
                                    if suggestion.kind == "enable" {
                                        // Discovery row: enable the
                                        // feature, stay on this tab.
                                        match this.enable_feature_by_id(&insert) {
                                            Ok(summary) => this.show_toast(summary),
                                            Err(err) => {
                                                this.show_toast(format!("Not enabled: {err}"))
                                            }
                                        }
                                        this.leave_omnibox(window, cx);
                                        this.sync_engine_focus(false);
                                    } else {
                                        this.enter_omnibox(&insert);
                                        this.leave_omnibox(window, cx);
                                        this.sync_engine_focus(false);
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.muted_foreground)
                                        .child(suggestion.kind.to_owned()),
                                )
                                .child(div().flex_1().min_w_0().truncate().child(suggestion.title))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.muted_foreground)
                                        .child(suggestion.insert),
                                ),
                        );
                    }
                    column = column.child(panel);
                }
            }
        } else {
            let host_label = match self.session.active_tab() {
                Some(tab) if Engine::is_internal(&tab.url) => "Search or enter address".to_owned(),
                Some(tab) => {
                    let host = tessera_browser::core::host_of(&tab.url);
                    if host.is_empty() {
                        "Search or enter address".to_owned()
                    } else {
                        host
                    }
                }
                None => "Search or enter address".to_owned(),
            };
            let host_color = if host_label == "Search or enter address" {
                theme.muted_foreground
            } else {
                gpui_kit::rgba(crate::theme::TEXT_PRIMARY).into()
            };
            column = column.child(
                div()
                    .id("sidebar-search-pill")
                    .h(px(crate::theme::URLBAR_HEIGHT))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(crate::theme::URLBAR_ICON_GAP))
                    .pl(px(crate::theme::URLBAR_PAD_LEFT))
                    .pr(px(crate::theme::URLBAR_PAD_RIGHT))
                    .rounded(px(crate::theme::URLBAR_RADIUS))
                    .bg(gpui_kit::rgba(crate::theme::SURFACE_URLBAR))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _event, window, cx| {
                        this.focus_omnibox(window, cx);
                    }))
                    .child(crate::tarn_icon::icon(
                        crate::tarn_icon::Icon::Search,
                        crate::tarn_icon::ICON,
                        theme.muted_foreground.into(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(host_color)
                            .child(host_label),
                    )
                    .child(
                        div()
                            .id("origin-shield")
                            .flex_none()
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(crate::theme::RADIUS_ROW))
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                cx.stop_propagation();
                                this.show_toast(
                                    "Shield: Standard \u{2014} Site Settings".to_owned(),
                                );
                                cx.notify();
                            }))
                            .child(crate::tarn_icon::icon(
                                crate::tarn_icon::Icon::Shield,
                                crate::tarn_icon::ICON,
                                theme.muted_foreground.into(),
                            )),
                    )
                    .child(
                        div()
                            .id("origin-star")
                            .flex_none()
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(crate::theme::RADIUS_ROW))
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .on_click(cx.listener(|this, _event, window, cx| {
                                cx.stop_propagation();
                                this.open_internal_page("tessera://bookmarks", window, cx);
                            }))
                            .child(crate::tarn_icon::icon(
                                crate::tarn_icon::Icon::Star,
                                crate::tarn_icon::ICON,
                                theme.muted_foreground.into(),
                            )),
                    ),
            );
        }

        if !active_tabs.is_empty() {
            let (pinned_ids, today_ids) = sidebar_sections(active_tabs);
            let has_pinned = !pinned_ids.is_empty();

            // Essentials tiles: pinned tabs as equal-width flex_1
            // rectangles (37px, 7px gap, 6.5px radius, borderless).
            if has_pinned {
                let mut tiles = h_flex()
                    .mt(px(crate::theme::URLBAR_TO_TILES_GAP))
                    .h(px(crate::theme::ESSENTIAL_TILE_HEIGHT))
                    .w_full()
                    .flex_none()
                    .gap(px(crate::theme::ESSENTIAL_TILE_GAP));
                for tab_id in &pinned_ids {
                    if let Some(tab) = active_tabs.iter().find(|t| t.id == *tab_id) {
                        let tid = tab.id;
                        let is_active = Some(tid) == active_tab_id;
                        let initial = tab
                            .title
                            .trim()
                            .chars()
                            .next()
                            .map(|c| c.to_uppercase().collect::<String>())
                            .unwrap_or_default();
                        tiles = tiles.child(
                            div()
                                .id(format!("ess-{tid}"))
                                .flex_1()
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(crate::theme::ESSENTIAL_TILE_RADIUS))
                                .bg(gpui_kit::rgba(if is_active {
                                    crate::theme::SURFACE_TAB_ACTIVE
                                } else {
                                    crate::theme::SURFACE_TILE
                                }))
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .on_click(cx.listener(move |this, _event, window, cx| {
                                    let was_editing = this.omnibox_editing;
                                    if this.activate_tab_by_id(tid) {
                                        this.sync_omnibox_to_active_tab(window, cx);
                                        if was_editing {
                                            this.leave_omnibox(window, cx);
                                        }
                                        this.sync_engine_host_focus();
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(active_dot)
                                        .child(initial),
                                ),
                        );
                    }
                }
                column = column.child(tiles);
            }

            // Space label (Zen workspace name above its tabs).
            // The default area has no label row (unnamed by design).
            if let Some(space) = active_named {
                column = column.child(
                    div()
                        .mt(px(if has_pinned {
                            crate::theme::TILES_TO_SPACE_GAP
                        } else {
                            crate::theme::URLBAR_TO_SPACE_GAP
                        }))
                        .pl(px(9.0))
                        .text_size(px(12.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(gpui_kit::rgba(crate::theme::TEXT_MUTED))
                        .child(space.name.clone()),
                );
            }

            // Pinned rows + hairline separator + Today rows, then
            // divider + New Tab.
            let mut seen_separator = !has_pinned;
            let ordered_tabs: Vec<&tessera_browser::core::Tab> = pinned_ids
                .iter()
                .chain(today_ids.iter())
                .filter_map(|id| active_tabs.iter().find(|tab| tab.id == *id))
                .collect();
            for tab in ordered_tabs {
                if !tab.pinned && !seen_separator {
                    seen_separator = true;
                    column = column.child(
                        div()
                            .h(px(1.0))
                            .w_full()
                            .my(px(crate::theme::TAB_TO_DIVIDER_GAP))
                            .flex_none()
                            .bg(gpui_kit::rgba(crate::theme::SURFACE_DIVIDER)),
                    );
                }
                let is_active = Some(tab.id) == active_tab_id;
                let tab_id = tab.id;
                let mut avatar_bg = active_dot;
                avatar_bg.a = 0.25;
                let initial = tab
                    .title
                    .trim()
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().collect::<String>())
                    .unwrap_or_default();
                let mut tab_row = div()
                    .id(format!("tab-{tab_id}"))
                    .mt(px(if seen_separator || has_pinned {
                        crate::theme::TAB_ROW_GAP
                    } else {
                        crate::theme::SPACE_TO_FIRST_ROW_GAP
                    }))
                    .h(px(metrics.tab_row))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(crate::theme::TAB_ICON_GAP))
                    .pl(px(crate::theme::TAB_PAD_LEFT))
                    .pr(px(4.0))
                    .rounded(px(crate::theme::RADIUS_ROW))
                    .cursor_pointer()
                    .when(tab.discarded, |this| this.opacity(0.55))
                    .when(is_active, |this| {
                        this.bg(gpui_kit::rgba(crate::theme::SURFACE_TAB_ACTIVE))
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
                    .child(
                        // D1/D2 avatar slot: loading glyph while the
                        // page loads, the real favicon when decoded,
                        // else the letter fallback (unchanged).
                        if tab.loading && !Engine::is_internal(&tab.url) {
                            div()
                                .flex_shrink_0()
                                .size(px(crate::theme::TAB_FAVICON_SIZE))
                                .rounded(px(5.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(crate::tarn_icon::icon(
                                    crate::tarn_icon::Icon::Reload,
                                    crate::theme::TAB_FAVICON_SIZE,
                                    theme.muted_foreground.into(),
                                ))
                                .into_any_element()
                        } else if let Some(icon) = self.tab_icons.get(&tab_id) {
                            div()
                                .flex_shrink_0()
                                .size(px(crate::theme::TAB_FAVICON_SIZE))
                                .rounded(px(5.0))
                                .overflow_hidden()
                                .child(
                                    gpui_kit::img(std::sync::Arc::clone(icon))
                                        .size(px(crate::theme::TAB_FAVICON_SIZE)),
                                )
                                .into_any_element()
                        } else {
                            div()
                                .flex_shrink_0()
                                .size(px(crate::theme::TAB_FAVICON_SIZE))
                                .rounded(px(5.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(avatar_bg)
                                .text_size(px(10.0))
                                .text_color(active_dot)
                                .child(initial)
                                .into_any_element()
                        },
                    )
                    .child(div().flex_1().min_w_0().truncate().child(tab.title.clone()))
                    .when(tab.pinned, |this| {
                        this.child(crate::tarn_icon::icon(
                            crate::tarn_icon::Icon::Pin,
                            crate::tarn_icon::ICON_SMALL,
                            theme.muted_foreground.into(),
                        ))
                    })
                    .when(tab.audible || tab.muted, |this| {
                        // D3: speaker/mute button (only when audible
                        // or muted); click toggles mute and stops
                        // the row-select propagation.
                        this.child(
                            div()
                                .id(format!("tab-audio-{tab_id}"))
                                .flex_shrink_0()
                                .size(px(18.0))
                                .rounded(px(5.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .on_click(cx.listener(move |this, _event, _window, cx| {
                                    cx.stop_propagation();
                                    this.toggle_tab_muted(tab_id);
                                    cx.notify();
                                }))
                                .child(crate::tarn_icon::icon(
                                    if tab.muted {
                                        crate::tarn_icon::Icon::VolumeX
                                    } else {
                                        crate::tarn_icon::Icon::Volume2
                                    },
                                    11.0,
                                    theme.muted_foreground.into(),
                                )),
                        )
                    })
                    .child(
                        div()
                            .id(format!("tab-close-{tab_id}"))
                            .flex_shrink_0()
                            .size(px(18.0))
                            .rounded(px(5.0))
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
                            .child(crate::tarn_icon::icon(
                                crate::tarn_icon::Icon::Close,
                                11.0,
                                theme.muted_foreground.into(),
                            )),
                    );
                // Drag-to-file: only non-private tabs, and never a
                // sole tab (core refuses both; no dead drag surface).
                if !tab.private && active_tabs.len() > 1 {
                    tab_row = tab_row.on_drag(
                        DraggedTab {
                            tab_id,
                            title: tab.title.clone(),
                        },
                        |dragged, _pos, _window, cx| {
                            cx.new(|_| DraggedTabGhost(dragged.title.clone()))
                        },
                    );
                }
                // Middle-click closes the tab (Slice C2).
                tab_row = tab_row.on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _event, window, cx| {
                        cx.stop_propagation();
                        let was_editing = this.omnibox_editing;
                        this.close_tab_by_id(tab_id);
                        this.sync_omnibox_to_active_tab(window, cx);
                        if was_editing {
                            this.leave_omnibox(window, cx);
                        }
                        this.sync_engine_host_focus();
                        cx.notify();
                    }),
                );
                column = column.child(tab_row);
            }

            // Divider + New Tab row.
            column = column
                .child(
                    div()
                        .h(px(1.0))
                        .w_full()
                        .mt(px(crate::theme::TAB_TO_DIVIDER_GAP))
                        .mb(px(crate::theme::DIVIDER_TO_NEWTAB_GAP))
                        .flex_none()
                        .bg(gpui_kit::rgba(crate::theme::SURFACE_DIVIDER)),
                )
                .child(
                    div()
                        .id("new-tab")
                        .h(px(metrics.tab_row))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(12.0))
                        .pl(px(12.0))
                        .rounded(px(crate::theme::RADIUS_ROW))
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
                        .child(crate::tarn_icon::icon(
                            crate::tarn_icon::Icon::Plus,
                            crate::tarn_icon::ICON_SMALL,
                            gpui_kit::rgba(crate::theme::TEXT_MUTED),
                        ))
                        .child(
                            div()
                                .text_color(gpui_kit::rgba(crate::theme::TEXT_MUTED))
                                .child("New Tab"),
                        ),
                );
        }

        if self.downloads_visible {
            if let Some(engine) = &self.engine {
                let active = engine.active_downloads();
                if !active.is_empty() {
                    column = column.child(
                        div()
                            .px_2()
                            .pt_2()
                            .text_size(px(11.0))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground)
                            .child("Downloads"),
                    );
                    for download in active {
                        let tab_id = download.tab_id;
                        let download_id = download.id;
                        let paused = download.record.state == "interrupted";
                        let label = download_label(&download.record.path, &download.record.url);
                        let status = match download_percent(
                            download.record.received_bytes,
                            download.record.total_bytes,
                        ) {
                            Some(percent) => format!("{percent}%"),
                            None => format!("{} bytes", download.record.received_bytes.max(0)),
                        };
                        let toggle_label = if paused { "Resume" } else { "Pause" };
                        column = column.child(
                            div()
                                .id(format!("download-{tab_id}-{download_id}"))
                                .flex()
                                .items_center()
                                .gap_1()
                                .px_2()
                                .py_1()
                                .rounded(px(crate::theme::RADIUS_ROW))
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(div().truncate().child(label))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(theme.muted_foreground)
                                                .child(status),
                                        ),
                                )
                                .child(
                                    div()
                                        .id(format!("download-toggle-{tab_id}-{download_id}"))
                                        .flex_shrink_0()
                                        .px_1()
                                        .rounded(px(6.0))
                                        .cursor_pointer()
                                        .hover(|style| style.bg(theme.sidebar_primary))
                                        .text_size(px(11.0))
                                        .on_click(cx.listener(move |this, _event, _window, cx| {
                                            if let Some(engine) = &this.engine {
                                                if paused {
                                                    engine.download_resume(tab_id, download_id);
                                                } else {
                                                    engine.download_pause(tab_id, download_id);
                                                }
                                            }
                                            cx.notify();
                                        }))
                                        .child(toggle_label),
                                )
                                .child(
                                    div()
                                        .id(format!("download-cancel-{tab_id}-{download_id}"))
                                        .flex_shrink_0()
                                        .px_1()
                                        .rounded(px(6.0))
                                        .cursor_pointer()
                                        .hover(|style| style.bg(theme.sidebar_primary))
                                        .text_size(px(11.0))
                                        .on_click(cx.listener(move |this, _event, _window, cx| {
                                            if let Some(engine) = &this.engine {
                                                engine.download_cancel(tab_id, download_id);
                                            }
                                            cx.notify();
                                        }))
                                        .child("Cancel"),
                                ),
                        );
                    }
                }
            }
        }

        column = column.child(div().flex_1());

        // Zen footer (38px): settings gear left, Space dots centre,
        // downloads toggle right.
        let mut footer = h_flex()
            .h(px(crate::theme::FOOTER_HEIGHT))
            .w_full()
            .flex_none()
            .pb(px(crate::theme::FOOTER_PAD_BOTTOM))
            .pl(px(4.0))
            .pr(px(6.0))
            .items_center()
            .justify_between()
            .child(Self::toolbar_button(
                "footer-settings",
                crate::tarn_icon::Icon::Gear,
                "Settings",
                false,
                cx,
                |this, window, cx| {
                    this.open_internal_page("tessera://settings", window, cx);
                },
            ));
        let mut dots = h_flex().items_center().gap_1().flex_none();
        // Default-area home marker (only while enabled): neutral dot
        // at the unmarked home position, before the named dots.
        if self.session.default_area_enabled() {
            let is_current = self.session.active_area() == 0;
            let mut dot = theme.muted_foreground;
            if !is_current {
                dot.a *= 0.45;
            }
            dots = dots.child(
                div()
                    .id("space-dot-default")
                    .size(px(crate::theme::WORKSPACE_BUTTON))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::theme::RADIUS_ROW))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .drag_over::<DraggedTab>(move |style, _dragged, _window, _cx| {
                        style.bg(gpui_kit::rgba(crate::theme::SURFACE_TAB_ACTIVE))
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                        this.file_tab_by_drag(dragged.tab_id, 0, window, cx);
                    }))
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        let was_editing = this.omnibox_editing;
                        this.switch_space(0);
                        this.sync_omnibox_to_active_tab(window, cx);
                        if was_editing {
                            this.leave_omnibox(window, cx);
                        }
                        this.sync_engine_host_focus();
                        cx.notify();
                    }))
                    .child(div().size(px(8.0)).rounded_full().bg(dot)),
            );
        }
        for (space_index, space) in self.session.spaces.iter().enumerate() {
            // Named Space at position `space_index` is area `+1`
            // (area 0 is the default area).
            let area = space_index + 1;
            let is_current = area == self.session.active_area();
            let mut dot = crate::theme::space_dot(space.color);
            if !is_current {
                dot.a *= 0.45;
            }
            dots = dots.child(
                div()
                    .id(format!("space-dot-{}", space.id))
                    .size(px(crate::theme::WORKSPACE_BUTTON))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::theme::RADIUS_ROW))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .drag_over::<DraggedTab>(move |style, _dragged, _window, _cx| {
                        style.bg(gpui_kit::rgba(crate::theme::SURFACE_TAB_ACTIVE))
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                        this.file_tab_by_drag(dragged.tab_id, area, window, cx);
                    }))
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        let was_editing = this.omnibox_editing;
                        this.switch_space(area);
                        this.sync_omnibox_to_active_tab(window, cx);
                        if was_editing {
                            this.leave_omnibox(window, cx);
                        }
                        this.sync_engine_host_focus();
                        cx.notify();
                    }))
                    .child(div().size(px(8.0)).rounded_full().bg(dot)),
            );
        }
        // Step 5 slice 6: add-Space affordance beside the dots
        // (keeps gear left / downloads right flush; management
        // lives in Settings → Spaces, label row untouched).
        if self.session.spaces.len() < tessera_browser::core::MAX_SPACES {
            dots = dots.child(Self::toolbar_button(
                "space-add",
                crate::tarn_icon::Icon::Plus,
                "New Space",
                false,
                cx,
                |this, window, cx| {
                    this.open_settings_section(super::SettingsSection::Spaces);
                    this.open_space_create();
                    this.open_internal_page("tessera://settings", window, cx);
                    // Seed AFTER navigating: open_internal_page may
                    // leave_omnibox → focus_root, which would steal
                    // the focus seed_space_input just set.
                    this.seed_space_input(window, cx);
                },
            ));
        }
        footer = footer.child(dots).child(Self::toolbar_button(
            "footer-downloads",
            crate::tarn_icon::Icon::FileDown,
            "Downloads",
            false,
            cx,
            |this, _window, cx| {
                this.downloads_visible = !this.downloads_visible;
                cx.notify();
            },
        ));
        column.child(footer)
    }
}
