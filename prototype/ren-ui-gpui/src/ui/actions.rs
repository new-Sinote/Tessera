/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Applies [`UiAction`]s to the local demo [`AppState`].
//!
//! Ren's `Browser::apply` called Servo/extension APIs. This prototype applies
//! every action to the in-memory [`Tabs`](crate::model::Tabs) model, the local
//! fixtures, and [`UiState`]; nothing leaves the process and nothing claims a
//! capability that is not implemented. Overlay fixtures report through toasts.

use super::paint::UiRect;
use super::state::{
    url_or_fixture, AppState, AuthState, DialogKind, DialogState, EditField, ExtensionMenuItem,
    PageCommand, PageMenu, PageMenuItem, PopupView, SelectEntry, SelectOption, SelectPopup,
    TabMenu, UiAction, WorkspaceMenu,
};
use crate::model::TabKind;

impl AppState {
    /// Applies one interface action.
    pub fn apply_action(&mut self, action: UiAction) {
        self.apply_inner(action);
        self.dirty = true;
    }

    fn apply_inner(&mut self, action: UiAction) {
        match action {
            UiAction::Activate(id) => self.activate_tab(id),
            UiAction::Close(id) => {
                if self.tabs.close_tab(id).is_some() {
                    if self
                        .ui
                        .page_menu
                        .as_ref()
                        .is_some_and(|menu| menu.tab_id == Some(id))
                    {
                        self.ui.page_menu = None;
                    }
                    if self
                        .ui
                        .tab_menu
                        .as_ref()
                        .is_some_and(|menu| menu.tab_id == id)
                    {
                        self.ui.tab_menu = None;
                    }
                    self.update_nav_flags();
                }
            }
            UiAction::Navigate(text) => self.navigate_active(&text),
            UiAction::OpenInNewTab(text) => self.navigate_new_tab(&text),
            UiAction::Back => self.step_history(-1),
            UiAction::Forward => self.step_history(1),
            UiAction::Reload => self.reload_active(),
            UiAction::ReloadTab(id) => self.reload_specific(id),
            UiAction::OpenCommandBar => {
                self.ui.open_command_bar(true, String::new(), 0);
            }
            UiAction::EditUrl => self.focus_address_bar(),
            UiAction::SwitchWorkspace(id) => {
                if self.tabs.switch_workspace(id) {
                    self.end_address_editing();
                    self.update_nav_flags();
                }
            }
            UiAction::AddWorkspace => {
                let _ = self.tabs.add_workspace_default();
                self.end_address_editing();
                self.update_nav_flags();
            }
            UiAction::DeleteWorkspace(id) => {
                if self.tabs.delete_workspace(id) {
                    if self
                        .ui
                        .workspace_menu
                        .as_ref()
                        .is_some_and(|menu| menu.workspace_id == id)
                    {
                        self.ui.workspace_menu = None;
                        self.ui.renaming_workspace = None;
                    }
                    self.update_nav_flags();
                }
            }
            UiAction::RenameWorkspace(id, name) => {
                if self.tabs.rename_workspace(id, name) {
                    if let Some((wid, buffer)) = self.ui.renaming_workspace.as_mut() {
                        if *wid == id {
                            *buffer = self
                                .tabs
                                .workspace(id)
                                .map_or_else(String::new, |ws| ws.name.clone());
                        }
                    }
                }
            }
            UiAction::SetWorkspaceIcon(id, icon) => {
                let _ = self.tabs.set_workspace_icon(id, icon);
            }
            UiAction::SetWorkspaceHue(id, hue) => {
                let _ = self.tabs.set_workspace_hue(id, hue);
            }
            UiAction::SetTabKind(id, kind) => {
                let _ = self.tabs.set_tab_kind(id, kind);
            }
            UiAction::MoveTabToWorkspace(id, workspace) => {
                let previous = self.tabs.active_id();
                if self.tabs.move_tab_to_workspace(id, workspace)
                    && self.tabs.active_id() != previous
                {
                    self.update_nav_flags();
                }
            }
            UiAction::UnloadTab(id) => {
                if self.tabs.unload_tab(id) {
                    self.pending_loads.remove(&id);
                }
            }
            UiAction::DuplicateTab(id) => {
                if let Some(new_id) = self.tabs.duplicate_tab(id) {
                    self.reset_history_to_active();
                    let blocked = self.blocked_for_tab(new_id);
                    self.begin_load(new_id, 0.4, blocked);
                    self.ui.content_focused = true;
                }
            }
            UiAction::CloseOtherTabs(id) => {
                let closed = self.tabs.close_other_tabs(id);
                if !closed.is_empty() {
                    self.update_nav_flags();
                }
            }
            UiAction::ToggleCompact => {
                self.settings.compact_mode = !self.settings.compact_mode;
            }
            UiAction::WindowDrag
            | UiAction::WindowMinimize
            | UiAction::WindowToggleMaximize
            | UiAction::WindowClose => {
                // Handled by the root GPUI view, which owns the `Window`.
            }
            UiAction::CommandBarChoose(index) => {
                if let Some(bar) = self.ui.command_bar.as_mut() {
                    bar.selected = index;
                }
                self.command_bar_choose();
            }
            UiAction::TogglePanel(panel) => {
                if self.ui.panel == Some(panel) {
                    self.ui.panel = None;
                } else {
                    self.ui.panel = Some(panel);
                    self.ui.panel_scroll = 0.0;
                    self.popup = None;
                }
            }
            UiAction::ClosePanel => {
                self.ui.panel = None;
            }
            UiAction::OpenTabMenu(id) => {
                self.blur_non_modal_field();
                self.ui.page_menu = None;
                self.ui.workspace_menu = None;
                self.ui.renaming_workspace = None;
                self.ui.tab_menu = Some(TabMenu {
                    tab_id: id,
                    pos: self.ui.press_pos,
                });
            }
            UiAction::OpenWorkspaceMenu(id) => {
                self.blur_non_modal_field();
                self.ui.page_menu = None;
                self.ui.tab_menu = None;
                self.ui.renaming_workspace =
                    self.tabs.workspace(id).map(|ws| (id, ws.name.clone()));
                self.ui.active_field = None;
                self.ui.workspace_menu = Some(WorkspaceMenu {
                    workspace_id: id,
                    pos: self.ui.press_pos,
                });
            }
            UiAction::OpenPageMenu => {
                self.blur_non_modal_field();
                self.ui.tab_menu = None;
                self.ui.workspace_menu = None;
                self.ui.renaming_workspace = None;
                let menu = self.build_page_menu();
                self.ui.page_menu = Some(menu);
            }
            UiAction::CloseMenus => {
                if let Some(EditField::WorkspaceName(id)) = self.ui.active_field {
                    self.commit_rename_buffer(id);
                }
                self.ui.active_field = None;
                self.ui.page_menu = None;
                self.ui.tab_menu = None;
                self.ui.workspace_menu = None;
                self.ui.renaming_workspace = None;
            }
            UiAction::ExtensionAction(ext_id) => self.extension_action(&ext_id),
            UiAction::ExtensionSetEnabled(ext_id, enabled) => {
                self.set_extension_enabled(&ext_id, enabled);
            }
            UiAction::ExtensionRemove(ext_id) => self.remove_extension(&ext_id),
            UiAction::ExtensionOptions(ext_id) => self.open_extension_options(&ext_id),
            UiAction::ExtensionInstallFromFile | UiAction::ExtensionOpenFolder => {
                let now = self.time;
                self.ui.toast(
                    "Local prototype: the demo extensions are fixtures; no file picker is wired.",
                    false,
                    now,
                );
            }
            UiAction::PageCommand(command) => match command {
                PageCommand::Back => self.apply_inner(UiAction::Back),
                PageCommand::Forward => self.apply_inner(UiAction::Forward),
                PageCommand::Reload => self.apply_inner(UiAction::Reload),
                PageCommand::NewTab => self.apply_inner(UiAction::OpenCommandBar),
                PageCommand::CopyAddress => {
                    let now = self.time;
                    self.ui.toast(
                        "Copy address is not wired in this local prototype (no clipboard use).",
                        false,
                        now,
                    );
                }
            },
            UiAction::ExtensionMenuItem(ext_id, item_id) => {
                self.ui.page_menu = None;
                let now = self.time;
                self.ui.toast(
                    format!("Extension menu {ext_id} / {item_id} (local fixture only)"),
                    false,
                    now,
                );
            }
            UiAction::SelectToggle(option_id) => self.select_toggle(option_id),
            UiAction::SelectSubmitCurrent => self.select_submit(),
            UiAction::SelectDismiss => {
                self.ui.select = None;
                self.ui.content_focused = true;
            }
            UiAction::DialogRespond(ok) => self.dialog_respond(ok),
            UiAction::AuthRespond(credentials) => self.auth_respond(credentials),
            UiAction::ClosePopup => {
                self.popup = None;
            }
            UiAction::SettingsChanged(settings) => {
                self.settings = settings;
            }
            UiAction::ClearCookies => {
                let now = self.time;
                self.ui.toast(
                    "Cookies cleared (local demo — no engine data exists).",
                    false,
                    now,
                );
            }
            UiAction::ClearCache => {
                let now = self.time;
                self.ui.toast(
                    "Cache cleared (local demo — no page cache exists).",
                    false,
                    now,
                );
            }
            UiAction::FocusContent => {
                self.ui.content_focused = true;
                self.ui.url_editing = false;
                if let Some(EditField::Address | EditField::CommandBar | EditField::HomeUrl) =
                    self.ui.active_field
                {
                    self.ui.active_field = None;
                }
            }
            UiAction::FocusField(field) => self.focus_field(field),
            UiAction::CloseCommandBar => {
                self.ui.command_bar = None;
                if self.ui.active_field == Some(EditField::CommandBar) {
                    self.ui.active_field = None;
                }
                self.ui.content_focused = true;
            }
            UiAction::LocalNotice(message) => {
                let now = self.time;
                self.ui.toast(message, false, now);
            }
            UiAction::DemoAlert => {
                self.open_dialog(
                    DialogKind::Alert,
                    "This is a local alert dialog fixture. No web page requested it.",
                );
            }
            UiAction::DemoPrompt => {
                self.open_dialog(
                    DialogKind::Prompt,
                    "This is a local prompt dialog fixture. Type a value and press OK.",
                );
                self.ui.active_field = Some(EditField::DialogInput);
                self.ui.caret = 0;
            }
            UiAction::DemoAuth => {
                self.ui.auth = Some(AuthState {
                    host: "demo.example".to_owned(),
                    username: String::new(),
                    password: String::new(),
                });
                self.ui.active_field = Some(EditField::AuthUsername);
                self.ui.caret = 0;
                self.ui.content_focused = false;
            }
            UiAction::DemoSelect => {
                let (x, y) = self.ui.press_pos;
                let anchor = UiRect::new((x - 20.0).max(8.0), (y - 28.0).max(0.0), 150.0, 24.0);
                self.ui.select = Some(SelectPopup {
                    entries: vec![
                        SelectEntry::Group("Plan".to_owned()),
                        SelectEntry::Option(SelectOption {
                            id: 0,
                            label: "Personal".to_owned(),
                            disabled: false,
                            indent: 10.0,
                        }),
                        SelectEntry::Option(SelectOption {
                            id: 1,
                            label: "Work".to_owned(),
                            disabled: false,
                            indent: 10.0,
                        }),
                        SelectEntry::Option(SelectOption {
                            id: 2,
                            label: "Student (disabled)".to_owned(),
                            disabled: true,
                            indent: 10.0,
                        }),
                        SelectEntry::Group("Other".to_owned()),
                        SelectEntry::Option(SelectOption {
                            id: 3,
                            label: "Team".to_owned(),
                            disabled: false,
                            indent: 10.0,
                        }),
                    ],
                    multiple: false,
                    selected: vec![0],
                    anchor,
                });
                self.ui.active_field = None;
                self.ui.content_focused = false;
            }
            UiAction::DemoToast => {
                let now = self.time;
                self.ui.toast("This is a local toast fixture.", false, now);
            }
            UiAction::DemoPopup => {
                let anchor = UiRect::new(
                    self.ui.content_rect.x + 20.0,
                    self.ui.content_rect.y + 20.0,
                    28.0,
                    28.0,
                );
                let (ext_id, title) = self
                    .extensions
                    .iter()
                    .find(|ext| ext.enabled)
                    .map(|ext| (ext.id.clone(), format!("{} — popup fixture", ext.name)))
                    .unwrap_or_else(|| {
                        (
                            "demo".to_owned(),
                            "Local extension popup fixture".to_owned(),
                        )
                    });
                self.ui.action_anchor = Some((ext_id.clone(), anchor));
                self.popup = Some(PopupView {
                    ext_id,
                    title,
                    size: (300.0, 170.0),
                    anchor,
                });
                self.ui.content_focused = false;
            }
            UiAction::DemoLoad => {
                if let Some(id) = self.tabs.active_id() {
                    let blocked = self.blocked_for_tab(id);
                    self.begin_load(id, 1.4, blocked);
                    self.ui.content_focused = true;
                }
            }
        }
    }

    fn activate_tab(&mut self, id: crate::model::TabId) {
        let was_active = self.tabs.active_id() == Some(id);
        let was_loaded = self.tabs.get(id).is_some_and(|tab| tab.is_loaded());
        if self.tabs.activate(id) {
            self.ui.content_focused = true;
            if !was_loaded {
                let blocked = self.blocked_for_tab(id);
                self.begin_load(id, 0.5, blocked);
            }
            if !was_active {
                self.update_nav_flags();
            }
        }
    }

    fn navigate_active(&mut self, text: &str) {
        let Some(url) = self.resolve_to_url(text) else {
            return;
        };
        let previous = self.tabs.active_id();
        let id = match previous {
            Some(id) => id,
            None => self.tabs.open_tab(url.clone(), TabKind::Normal, None),
        };
        if previous.is_none() {
            self.seed_history(id, &url);
        } else {
            // Record before navigating so a first-time tab seeds its
            // history with the page it is leaving.
            self.record_history(&url);
        }
        let _ = self.tabs.navigate_tab(id, url.clone());
        let blocked = Self::blocked_for(&url);
        self.begin_load(id, 0.9, blocked);
        self.ui.content_focused = true;
        self.end_address_editing();
    }

    fn navigate_new_tab(&mut self, text: &str) {
        let Some(url) = self.resolve_to_url(text) else {
            return;
        };
        let after = self.tabs.active_id();
        let id = self.tabs.open_tab(url.clone(), TabKind::Normal, after);
        self.seed_history(id, &url);
        let blocked = Self::blocked_for(&url);
        self.begin_load(id, 0.6, blocked);
        self.ui.content_focused = true;
        self.end_address_editing();
    }

    fn end_address_editing(&mut self) {
        self.ui.url_editing = false;
        self.ui.url_text.clear();
        if self.ui.active_field == Some(EditField::Address) {
            self.ui.active_field = None;
        }
    }

    fn step_history(&mut self, delta: isize) {
        let Some(id) = self.tabs.active_id() else {
            return;
        };
        let Some(history) = self.histories.get(&id) else {
            return;
        };
        let next = history.index as isize + delta;
        if next < 0 || next as usize >= history.entries.len() {
            return;
        }
        let Some(entry) = history.entries.get(next as usize).cloned() else {
            return;
        };
        if let Some(history) = self.histories.get_mut(&id) {
            history.index = next as usize;
        }
        let url = url_or_fixture(&entry.url);
        let _ = self.tabs.navigate_tab(id, url.clone());
        if let Some(tab) = self.tabs.get_mut(id) {
            tab.title = entry.title;
        }
        let blocked = Self::blocked_for(&url);
        self.begin_load(id, 0.35, blocked);
        self.update_nav_flags();
        self.ui.content_focused = true;
    }

    fn reload_active(&mut self) {
        let Some(id) = self.tabs.active_id() else {
            return;
        };
        let _ = self.tabs.reload_tab(id);
        let blocked = self.blocked_for_tab(id);
        self.begin_load(id, 0.7, blocked);
        self.ui.content_focused = true;
    }

    fn reload_specific(&mut self, id: crate::model::TabId) {
        if self.tabs.reload_tab(id) {
            let blocked = self.blocked_for_tab(id);
            self.begin_load(id, 0.7, blocked);
        }
    }

    fn build_page_menu(&self) -> PageMenu {
        let active = self.tabs.active();
        let can_back = active.is_some_and(|tab| tab.can_go_back);
        let can_forward = active.is_some_and(|tab| tab.can_go_forward);
        let has_active = active.is_some();
        let items = vec![
            PageMenuItem::Item {
                label: "Back".to_owned(),
                action: PageCommand::Back,
                enabled: can_back,
            },
            PageMenuItem::Item {
                label: "Forward".to_owned(),
                action: PageCommand::Forward,
                enabled: can_forward,
            },
            PageMenuItem::Item {
                label: "Reload".to_owned(),
                action: PageCommand::Reload,
                enabled: has_active,
            },
            PageMenuItem::Separator,
            PageMenuItem::Item {
                label: "New tab…".to_owned(),
                action: PageCommand::NewTab,
                enabled: true,
            },
            PageMenuItem::Item {
                label: "Copy address (not wired in prototype)".to_owned(),
                action: PageCommand::CopyAddress,
                enabled: false,
            },
        ];
        let extension_items = self
            .extensions
            .iter()
            .filter(|ext| ext.enabled && ext.has_options)
            .map(|ext| ExtensionMenuItem {
                ext_id: ext.id.clone(),
                item_id: "options".to_owned(),
                title: format!("{} options (demo)", ext.name),
            })
            .collect();
        PageMenu {
            tab_id: active.map(|tab| tab.id),
            items,
            extension_items,
            pos: self.ui.press_pos,
        }
    }

    fn extension_action(&mut self, ext_id: &str) {
        let Some(ext) = self.extensions.iter().find(|ext| ext.id == ext_id).cloned() else {
            return;
        };
        if !ext.enabled {
            let now = self.time;
            self.ui.toast(
                format!("{} is disabled (local fixture)", ext.name),
                true,
                now,
            );
            return;
        }
        if self
            .popup
            .as_ref()
            .is_some_and(|popup| popup.ext_id == ext_id)
        {
            self.popup = None;
            return;
        }
        let anchor = self
            .ui
            .action_rects
            .iter()
            .find(|(id, _)| id == ext_id)
            .map_or(
                UiRect::new(
                    self.ui.content_rect.x + 20.0,
                    self.ui.content_rect.y + 20.0,
                    28.0,
                    28.0,
                ),
                |(_, rect)| *rect,
            );
        self.ui.action_anchor = Some((ext_id.to_owned(), anchor));
        self.popup = Some(PopupView {
            ext_id: ext_id.to_owned(),
            title: format!("{} — popup fixture", ext.name),
            size: (300.0, 170.0),
            anchor,
        });
    }

    fn set_extension_enabled(&mut self, ext_id: &str, enabled: bool) {
        let Some(ext) = self.extensions.iter_mut().find(|ext| ext.id == ext_id) else {
            return;
        };
        ext.enabled = enabled;
        let name = ext.name.clone();
        for button in &mut self.action_buttons {
            if button.ext_id == ext_id {
                button.enabled = enabled;
            }
        }
        if !enabled
            && self
                .popup
                .as_ref()
                .is_some_and(|popup| popup.ext_id == ext_id)
        {
            self.popup = None;
        }
        let now = self.time;
        let state = if enabled { "enabled" } else { "disabled" };
        self.ui
            .toast(format!("{name} {state} (local fixture)"), false, now);
    }

    fn remove_extension(&mut self, ext_id: &str) {
        let Some(index) = self.extensions.iter().position(|ext| ext.id == ext_id) else {
            return;
        };
        let removed = self.extensions.remove(index);
        self.action_buttons.retain(|button| button.ext_id != ext_id);
        if self
            .popup
            .as_ref()
            .is_some_and(|popup| popup.ext_id == ext_id)
        {
            self.popup = None;
        }
        let now = self.time;
        self.ui.toast(
            format!("{} removed (local fixture)", removed.name),
            false,
            now,
        );
    }

    fn open_extension_options(&mut self, ext_id: &str) {
        let Some(ext) = self.extensions.iter().find(|ext| ext.id == ext_id).cloned() else {
            return;
        };
        if !ext.enabled || !ext.has_options {
            return;
        }
        let url = url_or_fixture("about:extension-options");
        let after = self.tabs.active_id();
        let id = self.tabs.open_tab(url.clone(), TabKind::Normal, after);
        self.seed_history(id, &url);
        if let Some(tab) = self.tabs.get_mut(id) {
            tab.title = format!("{} options (fixture)", ext.name);
            tab.loaded = true;
            tab.loading = false;
        }
        self.ui.panel = None;
        self.ui.content_focused = true;
    }

    fn select_toggle(&mut self, option_id: usize) {
        let Some(option) = self
            .ui
            .select
            .as_ref()
            .and_then(|select| select.options().find(|opt| opt.id == option_id).cloned())
        else {
            return;
        };
        if option.disabled {
            return;
        }
        let multiple = self
            .ui
            .select
            .as_ref()
            .is_some_and(|select| select.multiple);
        if multiple {
            if let Some(select) = self.ui.select.as_mut() {
                if let Some(index) = select.selected.iter().position(|id| *id == option_id) {
                    select.selected.remove(index);
                } else {
                    select.selected.push(option_id);
                }
            }
        } else {
            self.ui.select = None;
            let now = self.time;
            self.ui.toast(
                format!("Selected: {} (local demo)", option.label),
                false,
                now,
            );
            self.ui.content_focused = true;
        }
    }

    fn select_submit(&mut self) {
        let Some(select) = self.ui.select.take() else {
            return;
        };
        if select.multiple {
            let labels: Vec<&str> = select
                .selected
                .iter()
                .filter_map(|id| select.label_of(*id))
                .collect();
            let summary = if labels.is_empty() {
                "nothing".to_owned()
            } else {
                labels.join(", ")
            };
            let now = self.time;
            self.ui.toast(
                format!("Selection submitted: {summary} (local demo)"),
                false,
                now,
            );
        }
        self.ui.content_focused = true;
    }

    fn dialog_respond(&mut self, ok: bool) {
        let Some(dialog) = self.ui.dialog.take() else {
            return;
        };
        let message = match dialog.kind {
            DialogKind::Alert => {
                if ok {
                    "Alert acknowledged (local demo)".to_owned()
                } else {
                    "Alert dismissed (local demo)".to_owned()
                }
            }
            DialogKind::Prompt => {
                if ok {
                    format!("Prompt value: \"{}\" (local demo)", dialog.input)
                } else {
                    "Prompt cancelled (local demo)".to_owned()
                }
            }
        };
        let now = self.time;
        self.ui.toast(message, false, now);
        if self.ui.active_field == Some(EditField::DialogInput) {
            self.ui.active_field = None;
        }
        self.ui.content_focused = true;
    }

    fn auth_respond(&mut self, credentials: Option<(String, String)>) {
        let Some(auth) = self.ui.auth.take() else {
            return;
        };
        let message = match credentials {
            Some((username, password)) => format!(
                "Sign-in submitted for {} (username {}, password {} chars, local demo)",
                auth.host,
                username.chars().count(),
                password.chars().count()
            ),
            None => format!("Sign-in cancelled for {} (local demo)", auth.host),
        };
        let now = self.time;
        self.ui.toast(message, false, now);
        if matches!(
            self.ui.active_field,
            Some(EditField::AuthUsername | EditField::AuthPassword)
        ) {
            self.ui.active_field = None;
        }
        self.ui.content_focused = true;
    }

    fn focus_field(&mut self, field: EditField) {
        match field {
            EditField::Address => {
                if !self.ui.url_editing {
                    self.ui.url_text = self
                        .tabs
                        .active()
                        .map(|tab| tab.url.as_str().to_owned())
                        .unwrap_or_default();
                    self.ui.url_editing = true;
                }
                self.ui.focus_url = true;
                self.ui.content_focused = false;
                self.ui.active_field = Some(EditField::Address);
                self.ui.caret = self.ui.url_text.chars().count();
            }
            EditField::CommandBar => {
                if let Some(bar) = self.ui.command_bar.as_mut() {
                    bar.just_opened = false;
                    self.ui.caret = bar.text.chars().count();
                    self.ui.active_field = Some(EditField::CommandBar);
                }
            }
            EditField::DialogInput => {
                if let Some(dialog) = self.ui.dialog.as_ref() {
                    self.ui.caret = dialog.input.chars().count();
                    self.ui.active_field = Some(EditField::DialogInput);
                }
            }
            EditField::AuthUsername => {
                if let Some(auth) = self.ui.auth.as_ref() {
                    self.ui.caret = auth.username.chars().count();
                    self.ui.active_field = Some(EditField::AuthUsername);
                }
            }
            EditField::AuthPassword => {
                if let Some(auth) = self.ui.auth.as_ref() {
                    self.ui.caret = auth.password.chars().count();
                    self.ui.active_field = Some(EditField::AuthPassword);
                }
            }
            EditField::HomeUrl => {
                self.ui.caret = self.settings.home_url.chars().count();
                self.ui.active_field = Some(EditField::HomeUrl);
            }
            EditField::WorkspaceName(id) => {
                let current = self
                    .tabs
                    .workspace(id)
                    .map(|ws| ws.name.clone())
                    .unwrap_or_default();
                match self.ui.renaming_workspace.as_mut() {
                    Some((wid, buffer)) if *wid == id => {
                        self.ui.caret = buffer.chars().count();
                    }
                    _ => {
                        self.ui.caret = current.chars().count();
                        self.ui.renaming_workspace = Some((id, current));
                    }
                }
                self.ui.active_field = Some(EditField::WorkspaceName(id));
            }
        }
    }

    fn blocked_for_tab(&self, id: crate::model::TabId) -> u32 {
        self.tabs
            .get(id)
            .map_or(0, |tab| if tab.url.scheme() == "https" { 3 } else { 0 })
    }

    fn open_dialog(&mut self, kind: DialogKind, message: &str) {
        self.ui.dialog = Some(DialogState {
            kind,
            message: message.to_owned(),
            origin: "demo page".to_owned(),
            input: String::new(),
        });
        self.ui.active_field = None;
        self.ui.content_focused = false;
    }
}
