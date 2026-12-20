//! Tessera browser shell UI: layout orchestration, commands and keyboard
//! shortcuts.

mod content;
mod sidebar;
mod titlebar;
mod toolbar;
mod widgets;

use crate::core::settings::{Settings, SettingsStore};
use crate::core::storage::ProfileStore;
use crate::core::{
    parse_omnibox, restore_session_policy, serialize_session, shell_url_for_target,
    NavigationTarget, Session, NEWTAB_URL, SETTINGS_URL,
};
use crate::engine::{
    media_permission_names, permission_names, ContextMenuEvent, Engine, JsDialogEvent,
    JsDialogKind, PermissionPromptEvent, ProtocolConsentEvent,
};
use crate::platform::{self, PlatformInfo};
use crate::theme::{self, Metrics, Palette};
use egui::{self, Context, CornerRadius, Key, Modifiers, Sense, Stroke, Ui};
use std::collections::{HashMap, VecDeque};
use std::time::Duration;

/// Stable egui id of the omnibox text field (shared with the toolbar and with
/// focus-aware omnibox synchronisation).
pub(super) fn omnibox_id() -> egui::Id {
    egui::Id::unique("tessera_omnibox")
}

/// Layout helper (R4b): split `rect` by the tree into per-leaf rects.
/// A 2-child node divides by `ratio` (first child gets `ratio`); nodes
/// with more children (only from hand-made blobs — `add_right` builds
/// binary nodes) divide equally.
fn split_rects(tree: &crate::core::SplitTree, rect: egui::Rect) -> Vec<(u64, egui::Rect)> {
    match tree {
        crate::core::SplitTree::Leaf(id) => vec![(*id, rect)],
        crate::core::SplitTree::Node {
            vertical,
            ratio,
            children,
        } => {
            let mut out = Vec::new();
            let span = if *vertical {
                rect.height()
            } else {
                rect.width()
            };
            let mut cursor = if *vertical { rect.top() } else { rect.left() };
            for (index, child) in children.iter().enumerate() {
                let fraction = if children.len() == 2 {
                    if index == 0 {
                        (*ratio).clamp(0.05, 0.95)
                    } else {
                        1.0 - (*ratio).clamp(0.05, 0.95)
                    }
                } else {
                    1.0 / children.len().max(1) as f32
                };
                let size = span * fraction;
                let sub = if *vertical {
                    egui::Rect::from_min_size(
                        egui::pos2(rect.left(), cursor),
                        egui::vec2(rect.width(), size),
                    )
                } else {
                    egui::Rect::from_min_size(
                        egui::pos2(cursor, rect.top()),
                        egui::vec2(size, rect.height()),
                    )
                };
                out.extend(split_rects(child, sub));
                cursor += size;
            }
            out
        }
    }
}

/// F15 temporary-grant lifetime: "Allow for 1 hour".
const TEMP_GRANT_MS: i64 = 3_600_000;

/// Current Unix time in milliseconds for profile-store timestamps.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// F9 fill script: set the password field (and username when given)
/// via the native value setter so framework bindings observe input/
/// change events. Values are JSON-escaped — never interpolated raw.
fn fill_script(username: Option<&str>, password: &str) -> String {
    let user_js = username.map_or_else(
        || "null".to_owned(),
        |u| serde_json::to_string(u).unwrap_or_else(|_| "\"\"".to_owned()),
    );
    let pass_js = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".to_owned());
    format!(
        "(()=>{{const U={user_js},P={pass_js};\
        const set=(el,v)=>{{if(!el)return false;\
        const s=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')?.set;\
        if(s){{s.call(el,v);}}else{{el.value=v;}}\
        el.dispatchEvent(new Event('input',{{bubbles:true}}));\
        el.dispatchEvent(new Event('change',{{bubbles:true}}));return true;}};\
        const pw=document.querySelector('input[type=password],input[autocomplete=current-password],input[autocomplete=new-password]')\
        ||document.activeElement;\
        let ok=false;\
        if(pw&&pw.tagName==='INPUT'){{\
        if(U!==null){{const form=pw.form||document;\
        let un=form.querySelector('input[autocomplete=username]');\
        if(!un){{const inputs=[...form.querySelectorAll('input')];const i=inputs.indexOf(pw);\
        un=inputs.slice(0,i).reverse().find(el=>['text','email','tel',''].includes(el.type));}}\
        if(un)ok=set(un,U)||ok;}}\
        ok=set(pw,P)||ok;}}\
        return ok;}})()"
    )
}

/// One row of the shell context menu. Returns true when clicked.
fn context_menu_row(ui: &mut Ui, palette: &Palette, label: &str, enabled: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::new(224.0, 28.0), Sense::click());
    if enabled && response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), palette.hover);
    }
    ui.painter().text(
        egui::Pos2::new(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        theme::font(12.5),
        if enabled {
            palette.text_primary
        } else {
            palette.text_disabled
        },
    );
    enabled && response.clicked()
}

fn context_menu_separator(ui: &mut Ui, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(224.0, 9.0), Sense::hover());
    ui.painter().hline(
        rect.left() + 8.0..=rect.right() - 8.0,
        rect.center().y,
        Stroke::new(1.0, palette.border),
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    Appearance,
    Performance,
    Privacy,
    Extensions,
    Engine,
    About,
}

impl SettingsSection {
    pub const ALL: [(Self, &'static str, widgets::Icon); 6] = [
        (Self::Appearance, "Appearance", widgets::Icon::Palette),
        (Self::Performance, "Performance", widgets::Icon::Bolt),
        (Self::Privacy, "Privacy & security", widgets::Icon::Shield),
        (Self::Extensions, "Extensions", widgets::Icon::Grid),
        (Self::Engine, "Engine", widgets::Icon::Cpu),
        (Self::About, "About", widgets::Icon::Info),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveState {
    Idle,
    Saved,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Warning,
    Error,
}

/// A pending custom JS dialog presented by the shell. The engine holds the
/// CEF callback; answering pops the front request and continues it.
#[derive(Debug, Clone)]
pub struct JsDialogRequest {
    pub(super) request_id: u64,
    pub(super) tab_id: u64,
    pub(super) kind: JsDialogKind,
    pub(super) message: String,
    pub(super) origin: String,
    pub(super) prompt_text: String,
    pub(super) prompt_focused: bool,
    pub(super) focus_given: bool,
}

/// A pending permission prompt presented by the shell. Decisions are
/// remembered in-memory only (origin + exact permission mask); durable
/// per-site decisions land with the M2 store.
#[derive(Debug, Clone)]
pub struct PermissionPromptRequest {
    pub(super) request_id: u64,
    pub(super) tab_id: u64,
    pub(super) origin: String,
    pub(super) permissions: u32,
    pub(super) media: bool,
    /// Owning Space at prompt time (R4d): decisions are scoped to it.
    pub(super) space_key: String,
    /// Prompt came from a private tab: never consult or persist
    /// decisions (memory or DB) for it.
    pub(super) private: bool,
    pub(super) focus_given: bool,
}

/// A pending external-protocol consent prompt (S6). The exact URL
/// was already denied by CEF; approval relaunches it verbatim via
/// `core::protocol::launch_approved` — nothing is reconstructed.
#[derive(Debug, Clone)]
pub struct ProtocolConsentRequest {
    pub(super) tab_id: u64,
    pub(super) url: String,
    pub(super) scheme: String,
    pub(super) app_label: String,
    pub(super) focus_given: bool,
}

/// A pending custom context menu presented by the shell at the page
/// click point. The engine holds the CEF callback; answering removes
/// the entry and continues it (or cancels on outside-click/Esc).
#[derive(Debug, Clone)]
pub struct ContextMenuRequest {
    pub(super) request_id: u64,
    pub(super) tab_id: u64,
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) link_url: String,
    pub(super) unfiltered_link_url: String,
    pub(super) source_url: String,
    pub(super) page_url: String,
    pub(super) selection_text: String,
    pub(super) is_editable: bool,
    pub(super) can_undo: bool,
    pub(super) can_redo: bool,
    pub(super) can_cut: bool,
    pub(super) can_copy: bool,
    pub(super) can_paste: bool,
    pub(super) can_delete: bool,
    pub(super) can_select_all: bool,
    pub(super) focus_given: bool,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub expires_at: f64,
    pub kind: ToastKind,
}

pub struct TesseraApp {
    pub(super) session: Session,
    pub(super) settings: Settings,
    pub(super) engine: Engine,
    pub(super) platform: PlatformInfo,
    pub(super) store: Option<SettingsStore>,
    /// SQLite profile store (history/bookmarks/downloads/permissions/
    /// session). Main-thread only; `None` when it could not be opened,
    /// in which case the shell runs session-only like the prototype did.
    pub(super) profile: Option<ProfileStore>,
    /// Last (url, title) pair written to history, to avoid recording
    /// the same commit twice (sync runs twice per frame).
    pub(super) last_recorded_visit: Option<(String, String)>,
    /// F13: first-change timestamp (ms) of a debounced session save;
    /// 0 = nothing pending. Flushed by the frame loop after
    /// `SESSION_SAVE_DEBOUNCE_MS`, immediately on exit.
    pub(super) session_save_pending_since: i64,
    pub(super) history_query: String,
    /// F14 library state: bookmark search filter.
    pub(super) bookmark_query: String,
    /// F14 folder create/rename drafts.
    pub(super) new_folder_name: String,
    pub(super) editing_folder: Option<i64>,
    pub(super) editing_folder_name: String,
    /// F14: bookmark URL currently being edited (title edit field).
    pub(super) editing_bookmark: Option<String>,
    pub(super) editing_bookmark_title: String,
    /// Find-in-page bar (R2) open state + last synced match counts.
    pub(super) find_open: bool,
    pub(super) find_query: String,
    pub(super) find_active_ordinal: i32,
    pub(super) find_total: i32,
    pub(super) focus_find: bool,
    /// Zoom level last reported applied by the active browser (from
    /// sync); the frame check compares it against the tab's desired
    /// level and reposts until they match (covers slow creation).
    pub(super) active_zoom_applied: Option<f64>,
    /// F7: typed load failure of the active tab (error page), if any.
    pub(super) active_failure: Option<crate::engine::cef::LoadFailure>,
    pub(super) settings_path_display: String,
    pub(super) storage_notice: Option<String>,
    pub(super) palette: Palette,
    pub(super) metrics: Metrics,
    pub(super) sidebar_visible: bool,
    /// Last content rect + scale from `content_ui` (R4b): the
    /// rect-less `reconcile_engine()` calls later in the frame reuse
    /// it, so they never empty the pane list and hide secondaries.
    pub(super) last_content_rect: Option<egui::Rect>,
    pub(super) last_pixels_per_point: f32,
    pub(super) settings_section: SettingsSection,
    pub(super) omnibox: String,
    pub(super) omnibox_synced_tab: Option<u64>,
    pub(super) omnibox_synced_url: String,
    pub(super) focus_omnibox: bool,
    /// True while the omnibox content should behave as fully selected after
    /// gaining focus (click or Ctrl+L): the next text entry replaces the URL.
    pub(super) omnibox_select_all: bool,
    pub(super) newtab_query: String,
    pub(super) js_dialogs: VecDeque<JsDialogRequest>,
    pub(super) permission_prompts: VecDeque<PermissionPromptRequest>,
    pub(super) context_menus: VecDeque<ContextMenuRequest>,
    /// S6 pending external-protocol consent prompts (shell-owned;
    /// dropped when their tab closes).
    pub(super) protocol_prompts: VecDeque<ProtocolConsentRequest>,
    /// In-memory permission decisions for this session only (M1 scope;
    /// persistence arrives with the M2 store). Keyed by
    /// (origin, media, mask): media and general-prompt masks are
    /// different bit spaces and must never share a remembered decision.
    /// Empty-origin requests are never remembered or memory-answered.
    /// (origin, space_key, media, mask) -> (allowed, expires_at_ms)
    /// (R4d scoping; the legacy Space's key is its name, DB hosts stay
    /// plain there). F15: expires_at_ms is 0 for session/permanent
    /// answers cached this run, or the temporary-grant expiry.
    pub(super) permission_decisions: HashMap<(String, String, bool, u32), (bool, i64)>,
    /// F15: media in use on the active tab (CEF media-access chips).
    pub(super) active_media_audio: bool,
    pub(super) active_media_video: bool,
    /// S2 vault auto-lock state (default locked; watcher thread and
    /// idle policy lock it). Held for the app lifetime.
    pub(super) vault_lock: std::sync::Arc<std::sync::Mutex<crate::core::vault::VaultLock>>,
    /// S2: workstation-lock watcher handle (kept alive; drop stops it).
    #[allow(dead_code)]
    pub(super) session_watcher: Option<crate::platform::session_watch::SessionWatcher>,
    pub(super) toast: Option<Toast>,
    /// F9: in-flight "save sign-in" harvest — (JS request id, exact
    /// origin, polls). Polled from `ui()`; capped so a page whose
    /// eval channel never answers cannot wedge the shell.
    pub(super) pending_credential_harvest: Option<(u64, String, u32)>,
    /// F9: CSV import draft (paste target in Privacy settings).
    pub(super) credential_import_pending: bool,
    pub(super) credential_import_draft: String,
    /// F1 inline Space rename: (space index, draft text) while editing.
    pub(super) renaming_space: Option<(usize, String)>,
    /// F4 settings search query + import draft state.
    pub(super) settings_search: String,
    pub(super) import_clipboard_pending: bool,
    pub(super) import_draft: String,
    pub(super) import_pending: Option<Settings>,
    pub(super) import_summary: String,
    pub(super) save_state: SaveState,
    pub(super) save_error: Option<String>,
    pub(super) maximized: bool,
    /// Set by the custom title bar close button; the winit loop exits after
    /// the current frame paints.
    close_requested: bool,
}

impl TesseraApp {
    pub fn new(ctx: &Context, engine: Engine) -> Self {
        theme::install_fonts(ctx);

        let platform = PlatformInfo::detect();
        let (store, settings, storage_notice, settings_path_display) =
            match platform::settings_path() {
                Ok(path) => {
                    let display = path.display().to_string();
                    let store = SettingsStore::new(path);
                    let outcome = store.load();
                    (Some(store), outcome.settings, outcome.notice, display)
                }
                Err(err) => (
                    None,
                    Settings::default(),
                    Some(err),
                    "unavailable".to_owned(),
                ),
            };

        // F5: follow OS high-contrast at startup (rechecked only via
        // settings writes + focus/theme events elsewhere).
        let palette = if crate::platform::accessibility::high_contrast_on() {
            Palette::high_contrast()
        } else {
            Palette::pure_black()
        };
        let metrics = Metrics::from_density(settings.appearance.density);
        theme::apply_style(ctx, &palette, settings.appearance.reduce_motion);
        ctx.set_zoom_factor(settings.appearance.ui_zoom.clamp(0.5, 3.0));

        // Open the profile DB beside settings.json and restore the saved
        // session when one exists. Any failure degrades to in-memory
        // session-only operation with a storage notice (never wedges).
        let (mut profile, mut storage_notice) = (None::<ProfileStore>, storage_notice);
        let mut session = Session::starter();
        match platform::profile_db_path() {
            Ok(path) => {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                // S2: refuse a world-writable profile directory —
                // degrade to session-only with a visible notice.
                let acl_refused = path.parent().is_some_and(|parent| {
                    if crate::platform::profile_acl::is_world_writable(parent) {
                        eprintln!(
                            "tessera: {}",
                            crate::platform::profile_acl::refusal_message(parent)
                        );
                        if storage_notice.is_none() {
                            storage_notice =
                                Some(crate::platform::profile_acl::refusal_message(parent));
                        }
                        true
                    } else {
                        false
                    }
                });
                if !acl_refused {
                    match ProfileStore::open_with_quarantine(&path) {
                        Ok(opened) => {
                            let mut store = opened.store;
                            // F12: corrupt file was quarantined and replaced
                            // with a fresh store — surface it, never loop.
                            if let Some(quarantined) = &opened.quarantined {
                                eprintln!(
                                "tessera: profile database was corrupt; quarantined to {} and started fresh",
                                quarantined.display()
                            );
                                if storage_notice.is_none() {
                                    storage_notice = Some(
                                    "Your profile database was damaged and has been moved aside; Tessera started with a fresh profile."
                                        .to_owned(),
                                );
                                }
                            }
                            // F12 upkeep: passive WAL checkpoint + optimize.
                            let _ = store.checkpoint_and_optimize();
                            // F15: drop expired temporary grants at startup.
                            let _ = store.purge_expired_permissions(now_ms());
                            // F14: prune history outside the retention window.
                            let _ = store.prune_visits(
                                settings.privacy.history_retention.to_storage(),
                                now_ms(),
                            );
                            // R4c crash marker: the previous run sets
                            // clean_exit=1 only from Runtime::drop. A stored
                            // "0" therefore means the last run died without
                            // a clean exit (absent = first run / pre-R4c DB,
                            // treated as unknown, not a crash).
                            let crashed =
                                store.get_meta("clean_exit").ok().flatten().as_deref() == Some("0");
                            if let Err(err) = store.set_meta("clean_exit", "0") {
                                eprintln!("tessera: could not set crash marker: {err}");
                            }
                            if crashed && storage_notice.is_none() {
                                storage_notice = Some(
                                "The previous run did not exit cleanly. Your session was restored where possible."
                                    .to_owned(),
                            );
                            }
                            // Restore chain (R4c): primary blob, then the
                            // rolling backups newest-first, then starter.
                            // A blob that fails to restore is preserved in
                            // the rotation before any later save overwrites
                            // the primary slot.
                            let mut restored = None;
                            // F13: active tab loads live; every other tab
                            // returns discarded (URL+title only).
                            let restore_policy = crate::core::RestorePolicy::ActiveOnly;
                            if let Ok(Some(blob)) = store.load_session() {
                                match restore_session_policy(&blob, restore_policy) {
                                    Some(restored_session) => restored = Some(restored_session),
                                    None => {
                                        eprintln!(
                                        "tessera: saved session could not be restored; backed up to session_backups"
                                    );
                                        let _ = store.save_session_backup_rotated(&blob, now_ms());
                                    }
                                }
                            }
                            if restored.is_none() {
                                for backup in store.load_session_backups().unwrap_or_default() {
                                    if let Some(restored_session) =
                                        restore_session_policy(&backup, restore_policy)
                                    {
                                        if storage_notice.is_none() {
                                            storage_notice = Some(
                                            "Your saved session was damaged; recovered the most recent backup."
                                                .to_owned(),
                                        );
                                        }
                                        restored = Some(restored_session);
                                        break;
                                    }
                                }
                            }
                            if let Some(restored_session) = restored {
                                session = restored_session;
                            }
                            // F1 one-time migration: rewrite legacy
                            // name-keyed permission hosts to stable id
                            // keys using the restored (or starter) Space
                            // ids, gated by a meta flag so it runs once.
                            let migrated = store
                                .get_meta("space_id_permissions_migrated")
                                .ok()
                                .flatten()
                                .as_deref()
                                == Some("1");
                            if !migrated {
                                let space_ids: Vec<(u64, String)> = session
                                    .spaces
                                    .iter()
                                    .map(|space| (space.id, space.name.clone()))
                                    .collect();
                                match store.migrate_permission_hosts_to_ids(&space_ids) {
                                    Ok(count) => {
                                        if count > 0 {
                                            eprintln!(
                                            "tessera: migrated {count} permission rows to Space ids"
                                        );
                                        }
                                        let _ =
                                            store.set_meta("space_id_permissions_migrated", "1");
                                    }
                                    Err(err) => {
                                        eprintln!(
                                            "tessera: permission host migration failed: {err}"
                                        );
                                    }
                                }
                            }
                            profile = Some(store);
                        }
                        Err(err) => {
                            if storage_notice.is_none() {
                                storage_notice =
                                    Some(format!("Profile database unavailable: {err}"));
                            }
                        }
                    }
                }
            }
            Err(err) => {
                if storage_notice.is_none() {
                    storage_notice = Some(err);
                }
            }
        }

        let mut app = Self {
            session,
            settings,
            engine,
            platform,
            store,
            profile,
            last_recorded_visit: None,
            session_save_pending_since: 0,
            history_query: String::new(),
            bookmark_query: String::new(),
            new_folder_name: String::new(),
            editing_folder: None,
            editing_folder_name: String::new(),
            editing_bookmark: None,
            editing_bookmark_title: String::new(),
            find_open: false,
            find_query: String::new(),
            find_active_ordinal: 0,
            find_total: 0,
            focus_find: false,
            active_zoom_applied: None,
            active_failure: None,
            active_media_audio: false,
            active_media_video: false,
            settings_path_display,
            storage_notice,
            palette,
            metrics,
            sidebar_visible: true,
            last_content_rect: None,
            last_pixels_per_point: 1.0,
            settings_section: SettingsSection::Appearance,
            omnibox: String::new(),
            omnibox_synced_tab: None,
            omnibox_synced_url: String::new(),
            focus_omnibox: false,
            omnibox_select_all: false,
            newtab_query: String::new(),
            js_dialogs: VecDeque::new(),
            permission_prompts: VecDeque::new(),
            context_menus: VecDeque::new(),
            protocol_prompts: VecDeque::new(),
            permission_decisions: HashMap::new(),
            vault_lock: std::sync::Arc::new(std::sync::Mutex::new(
                crate::core::vault::VaultLock::default(),
            )),
            session_watcher: None,
            toast: None,
            pending_credential_harvest: None,
            credential_import_pending: false,
            credential_import_draft: String::new(),
            renaming_space: None,
            settings_search: String::new(),
            import_clipboard_pending: false,
            import_draft: String::new(),
            import_pending: None,
            import_summary: String::new(),
            save_state: SaveState::Idle,
            save_error: None,
            maximized: false,
            close_requested: false,
        };
        // S2: start the workstation-lock watcher (locks the vault on
        // session lock). Best-effort; failure leaves the default
        // locked state + idle policy in charge.
        {
            let lock = std::sync::Arc::clone(&app.vault_lock);
            app.session_watcher = crate::platform::session_watch::spawn(move || {
                if let Ok(mut guard) = lock.lock() {
                    guard.on_workstation_lock();
                }
            });
        }
        let engine_name = app.engine.display_name();
        app.session.set_engine_name(engine_name);
        app.refresh_omnibox_from_tab();

        if let Some(notice) = app.storage_notice.clone() {
            app.show_toast(ctx, notice, ToastKind::Warning);
        }
        app
    }

    /// Borrow the embedded engine (used by the winit event loop).
    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    /// Spin the engine before the UI pass (CEF runs on its own UI thread, so
    /// this is currently a no-op kept for the shared paint loop).
    pub(crate) fn spin_engine(&mut self) {
        self.engine.spin();
    }

    /// True once if the custom close button asked to exit.
    pub(crate) fn take_close_requested(&mut self) -> bool {
        std::mem::take(&mut self.close_requested)
    }

    /// Called when a press inside the page content handed keyboard focus to
    /// the web page: unsent omnibox edits are discarded like a real browser.
    pub(crate) fn on_page_click(&mut self) {
        self.focus_omnibox = false;
        self.omnibox_select_all = false;
        self.refresh_omnibox_from_tab();
    }

    /// Reconcile CEF browser views with the shell's tabs and active tab.
    /// `content_rect` (egui points) is where the web content lives this
    /// frame; split panes subdivide it in physical pixels for CEF.
    fn reconcile_engine(&mut self) {
        self.reconcile_engine_rect(self.last_content_rect, self.last_pixels_per_point);
    }

    fn reconcile_engine_rect(&mut self, content_rect: Option<egui::Rect>, pixels_per_point: f32) {
        // R4b invariant: while splitting, the session's active tab IS
        // the focused pane. An explicit selection of another leaf
        // (tab strip / cycle) moves focus; otherwise focus is
        // authoritative and selection is pulled back to it, so the
        // single-active sync/paint paths always target the pane the
        // user sees as focused.
        if let Some(tree) = self.session.split.clone() {
            if let Some(active_id) = self.session.active_tab().map(|tab| tab.id) {
                if tree.contains(active_id) {
                    self.session.split_focus = Some(active_id);
                }
            }
            let focused = self
                .session
                .split_focus
                .filter(|id| tree.contains(*id))
                .or_else(|| tree.leaves().first().copied());
            self.session.split_focus = focused;
            if let Some(focused_id) = focused {
                self.select_tab_by_id(focused_id);
            }
        }
        let valid_tabs: Vec<u64> = self
            .session
            .spaces
            .iter()
            .flat_map(|space| space.tabs.iter().map(|tab| tab.id))
            .collect();
        let active = self
            .session
            .active_tab()
            .map(|tab| (tab.id, tab.url.as_str()));
        // R4b: every split leaf is a pane spec (focused included, so
        // the engine records its sub-rect and paints it sized right).
        // Bounds are physical pixels: egui rects are points.
        let mut panes: Vec<crate::engine::cef::PaneSpec> = Vec::new();
        if let (Some(rect), Some(tree)) = (content_rect, self.session.split.as_ref()) {
            let focused = self.split_focused_tab();
            let ppp = pixels_per_point.max(0.01);
            for (tab_id, sub) in split_rects(tree, rect) {
                let is_focused = Some(tab_id) == focused;
                let bounds = (
                    (sub.left() * ppp).round() as i32,
                    (sub.top() * ppp).round() as i32,
                    (sub.width() * ppp).round() as i32,
                    (sub.height() * ppp).round() as i32,
                );
                panes.push((tab_id, bounds, is_focused));
            }
            // Seed expected URLs for secondary panes so their creation
            // navigates correctly (the engine creates from expected_url).
            for (tab_id, _, is_focused) in &panes {
                if !is_focused {
                    if let Some(tab) = self.session.tab_by_id(*tab_id) {
                        self.engine.seed_expected_url(*tab_id, &tab.url);
                    }
                }
            }
        }
        // F1/R4d: keep every tab's owning Space in step engine-side so
        // browser creation picks the per-Space request context (keyed
        // by stable Space id, rename-safe).
        let space_keys: Vec<(u64, String)> = self
            .session
            .spaces
            .iter()
            .flat_map(|space| {
                let key = crate::core::space_isolation_key(space.id);
                space.tabs.iter().map(move |tab| (tab.id, key.clone()))
            })
            .collect();
        self.engine.sync_space_keys(&space_keys);
        self.engine.reconcile(&valid_tabs, active, &panes);
    }

    /// Make `tab_id` the active tab of its Space (split-focus
    /// enforcement; the tab strip's `select_tab` covers mouse picks).
    fn select_tab_by_id(&mut self, tab_id: u64) {
        for (space_index, space) in self.session.spaces.iter().enumerate() {
            if let Some(tab_index) = space.tabs.iter().position(|tab| tab.id == tab_id) {
                self.session.active_space = space_index;
                self.session.spaces[space_index].active_tab = tab_index;
                return;
            }
        }
    }

    /// The tab that owns keyboard focus/omnibox: the split focus when
    /// splitting, else the active tab.
    fn split_focused_tab(&self) -> Option<u64> {
        if let Some(tree) = &self.session.split {
            if let Some(focus) = self.session.split_focus {
                if tree.contains(focus) {
                    return Some(focus);
                }
            }
            return tree.leaves().first().copied();
        }
        self.session.active_tab().map(|tab| tab.id)
    }

    /// Apply the active webview's committed URL and title to the shell tab.
    /// Returns true when shell state changed. A committed change also
    /// records history and persists the session (both main-thread DB
    /// writes); terminal download records are drained here too.
    fn sync_engine_to_session(&mut self) -> bool {
        self.drain_download_records();
        if Engine::is_internal(self.session.active_url()) {
            return false;
        }
        let Some(state) = self.engine.sync_active_view() else {
            return false;
        };
        let Some(url) = state.url.as_deref() else {
            return false;
        };
        self.find_active_ordinal = state.find_active_ordinal;
        self.find_total = state.find_count;
        self.active_zoom_applied = state.zoom_applied;
        // F7: remember the typed failure so content_ui can show the
        // error page (and hide the dead child) for this tab.
        self.active_failure = state.failure.clone();
        self.active_media_audio = state.media_audio;
        self.active_media_video = state.media_video;
        // Keep the session tab's audible flag in step (discard exemption).
        if let Some(active) = self.session.active_tab_mut() {
            active.audible = state.audible;
        }
        let changed =
            self.session
                .sync_active_tab_from_engine(url, state.title.as_deref(), state.pending);
        if changed {
            self.record_active_visit();
            self.save_profile_session();
        }
        changed
    }

    /// Persist the current session blob (called on committed navigation
    /// and from `Runtime::drop`). Failures are logged, never fatal.
    /// F13: debounced — marks pending; the frame loop flushes after
    /// ~500 ms, `save_profile_session_now` flushes immediately.
    pub(crate) fn save_profile_session(&mut self) {
        if self.session_save_pending_since == 0 {
            self.session_save_pending_since = now_ms();
        }
    }

    /// Flush any pending debounced save now (F13). Called by the
    /// frame loop when due and on exit.
    pub(crate) fn flush_pending_session_save(&mut self) {
        if self.session_save_pending_since == 0 {
            return;
        }
        self.session_save_pending_since = 0;
        self.save_profile_session_now();
    }

    fn save_profile_session_now(&mut self) {
        if let Some(store) = &mut self.profile {
            let blob = serialize_session(&self.session);
            if let Err(err) = store.save_session(&blob, now_ms()) {
                eprintln!("tessera: session save failed: {err}");
            }
        }
    }

    /// Exit-time save (R4c): rotate the *previous* good primary blob
    /// into the rolling backups first (deduped storage-side), then
    /// save the current session. Exit-only rotation means the backups
    /// hold penultimate-exit states, so a blob corrupted by a bad
    /// shutdown still has a recoverable predecessor.
    pub(crate) fn save_profile_session_for_exit(&mut self) {
        // F13: exit flushes any pending debounced save immediately.
        self.flush_pending_session_save();
        if let Some(store) = &mut self.profile {
            if let Ok(Some(previous)) = store.load_session() {
                if let Err(err) = store.save_session_backup_rotated(&previous, now_ms()) {
                    eprintln!("tessera: session backup rotation failed: {err}");
                }
            }
        }
        // Immediate final save (not debounced) on exit.
        self.save_profile_session_now();
    }

    /// Clear one site's saved data (R6 step 10): sealed credentials,
    /// permission decisions (all Spaces' keys for the origin), and
    /// history visits under the origin. CEF-side storage (cookies /
    /// local storage) is cleared by the engine hook when available;
    /// profile rows always clear synchronously here.
    pub(super) fn clear_site_data(&mut self, origin: &str) {
        let Some(store) = &mut self.profile else {
            return;
        };
        let _ = store.delete_credentials_for_origin(origin);
        let _ = store.delete_visits_with_prefix(origin);
        // Permission hosts: plain (legacy Space) plus every prefixed
        // Space variant we can derive from current Spaces (F1 id keys
        // plus pre-F1 legacy name keys, so old rows clear too).
        let _ = store.delete_permissions_for_host(origin);
        for space in &self.session.spaces {
            let host = crate::core::permission_db_host(
                &crate::core::space_isolation_key(space.id),
                origin,
            );
            let _ = store.delete_permissions_for_host(&host);
            let legacy = crate::core::legacy_permission_db_host(&space.name, origin);
            let _ = store.delete_permissions_for_host(&legacy);
        }
        self.permission_decisions.retain(|key, _| key.0 != *origin);
        self.engine.clear_site_data(origin);
    }

    /// Mark this run's exit clean (R4c). Called from `Runtime::drop`
    /// after the exit save — never mid-run, or a later crash would be
    /// masked. No-op without a profile store.
    pub(crate) fn mark_clean_exit(&mut self) {
        if let Some(store) = &mut self.profile {
            if let Err(err) = store.set_meta("clean_exit", "1") {
                eprintln!("tessera: could not clear crash marker: {err}");
            }
        }
    }

    /// F21 writer enumeration (private-mode audit): every profile-DB
    /// writer and its private guard. Private tabs must reach NONE of:
    ///   record_visit      — record_active_visit: `tab.private` early-return (ui/mod.rs record_active_visit)
    ///   add_bookmark      — toggle_bookmark_active: private toast + return
    ///   save_session      — serialize_session excludes private tabs (core/mod.rs); flush via save_profile_session_now
    ///   save_session_backup_rotated — exit-time rotation of the *previous primary blob* (already private-free by serialize_session)
    ///   record_permission — answer_permission_by_id + handle_permission_prompt: `!req.private` / `!private` gates
    ///   archive_tab       — archive_closing_tab: `tab.private` early-return
    ///   record_download   — engine-side private check in on_download_updated (discarded, never queued)
    ///   save_credential    — F9 context-menu save only: private-tab guard + exact-origin check before sealing (ui/mod.rs `save_harvested_credential`)
    ///   set_meta          — shell lifecycle keys only (clean_exit, space migration), never per-tab data
    /// Cross-checked by `core::storage::tests::private_writers_cross_check_tables`.
    /// Record the active tab's committed URL in history once per URL
    /// (keyed by URL alone: a later-arriving title for the same
    /// navigation must not create a duplicate visit). The marker is
    /// only set after a successful write so failures retry next sync.
    fn record_active_visit(&mut self) {
        let Some(tab) = self.session.active_tab() else {
            return;
        };
        if tab.private {
            return;
        }
        if self
            .last_recorded_visit
            .as_ref()
            .is_some_and(|(url, _)| url == &tab.url)
        {
            return;
        }
        let pair = (tab.url.clone(), tab.title.clone());
        if let Some(store) = &mut self.profile {
            match store.record_visit(&pair.0, &pair.1, now_ms()) {
                Ok(()) => self.last_recorded_visit = Some(pair),
                Err(err) => eprintln!("tessera: history record failed: {err}"),
            }
        }
    }

    /// Move terminal download records from the engine queue into the DB.
    fn drain_download_records(&mut self) {
        let records = self.engine.take_download_records();
        if records.is_empty() || self.profile.is_none() {
            return;
        }
        let store = self.profile.as_mut().expect("checked above");
        for record in &records {
            if let Err(err) = store.record_download(record) {
                eprintln!("tessera: download record failed: {err}");
            }
        }
    }

    fn now(&self, ctx: &Context) -> f64 {
        ctx.input(|input| input.time)
    }

    pub(super) fn show_toast(
        &mut self,
        ctx: &Context,
        message: impl Into<String>,
        kind: ToastKind,
    ) {
        let expires_at = self.now(ctx) + 3.2;
        self.toast = Some(Toast {
            message: message.into(),
            expires_at,
            kind,
        });
        ctx.request_repaint_after(Duration::from_millis(150));
    }

    pub(super) fn refresh_omnibox_from_tab(&mut self) {
        if let Some(tab) = self.session.active_tab() {
            self.omnibox = tab.url.clone();
            self.omnibox_synced_tab = Some(tab.id);
            self.omnibox_synced_url = tab.url.clone();
        }
    }

    pub(super) fn sync_omnibox(&mut self, ctx: &Context) {
        let Some(tab) = self.session.active_tab() else {
            return;
        };
        if self.omnibox_synced_tab == Some(tab.id) && self.omnibox_synced_url == tab.url {
            return;
        }
        // Never overwrite what the user is currently typing in the omnibox.
        if ctx.memory(|memory| memory.has_focus(omnibox_id())) {
            return;
        }
        self.omnibox = tab.url.clone();
        self.omnibox_synced_tab = Some(tab.id);
        self.omnibox_synced_url = tab.url.clone();
    }

    /// THE settings write path (F3): apply style, persist through the
    /// store (sealed), and append one change-log entry. Every settings
    /// mutation in the shell goes through here so no write is silent.
    /// `summary`/`source` describe the change for the log.
    pub(super) fn settings_changed_logged(
        &mut self,
        ctx: &Context,
        summary: &str,
        source: &'static str,
    ) {
        self.palette = if crate::platform::accessibility::high_contrast_on() {
            Palette::high_contrast()
        } else {
            Palette::pure_black()
        };
        self.metrics = Metrics::from_density(self.settings.appearance.density);
        theme::apply_style(ctx, &self.palette, self.settings.appearance.reduce_motion);
        ctx.set_zoom_factor(self.settings.appearance.ui_zoom.clamp(0.5, 3.0));

        // F14: apply the history retention window whenever settings
        // are written through the single path (picker, presets, reset).
        // Pruning is irreversible by design; report the count.
        if let Some(store) = &mut self.profile {
            let retention = self.settings.privacy.history_retention.to_storage();
            match store.prune_visits(retention, now_ms()) {
                Ok(0) => {}
                Ok(pruned) => {
                    self.show_toast(
                        ctx,
                        format!("Removed {pruned} visit(s) older than the retention window"),
                        ToastKind::Info,
                    );
                }
                Err(err) => {
                    eprintln!("tessera: history prune failed: {err}");
                }
            }
        }

        match &self.store {
            Some(store) => match store.save(&self.settings) {
                Ok(()) => {
                    self.save_state = SaveState::Saved;
                    self.save_error = None;
                }
                Err(err) => {
                    self.save_state = SaveState::Error;
                    self.save_error = Some(err.clone());
                    self.show_toast(
                        ctx,
                        format!("Could not save settings: {err}"),
                        ToastKind::Error,
                    );
                }
            },
            None => {
                self.save_state = SaveState::Error;
                let message =
                    "Settings folder is unavailable; changes apply for this session only."
                        .to_owned();
                self.save_error = Some(message.clone());
                self.show_toast(ctx, message, ToastKind::Warning);
                return;
            }
        }
        // Log the change (F3). Best-effort: a failed log write must
        // never block or crash the settings save itself.
        if let Some(store) = &self.store {
            let path = store.path().to_path_buf();
            let entry =
                crate::core::settings::SettingsChange::new(now_ms(), summary.to_owned(), source);
            if let Err(err) = crate::core::settings::prepend_change(&path, entry) {
                eprintln!("tessera: settings change log failed: {err}");
            }
        }
    }

    pub(super) fn reset_settings(&mut self, ctx: &Context) {
        self.settings = Settings::default();
        self.settings_changed_logged(ctx, "Reset to defaults", "user");
        self.show_toast(ctx, "Settings restored to defaults", ToastKind::Info);
    }

    /// F4: apply a named preset over the F2 registry (logged as a
    /// preset change through the single write path).
    pub(super) fn apply_preset(&mut self, ctx: &Context, preset: crate::core::settings::Preset) {
        self.settings = preset.settings();
        let summary = format!("Preset applied: {}", preset.name());
        self.settings_changed_logged(ctx, &summary, "preset");
        self.show_toast(
            ctx,
            format!("{} preset applied", preset.name()),
            ToastKind::Info,
        );
    }

    /// F4: reset one settings section (logged).
    pub(super) fn reset_section(&mut self, ctx: &Context, section: &str) {
        self.settings.reset_section(section);
        let summary = format!("Reset section: {section}");
        self.settings_changed_logged(ctx, &summary, "user");
        self.show_toast(ctx, format!("{section} reset to defaults"), ToastKind::Info);
    }

    /// R4a lifecycle pass (main thread, frame-adjacent): touch the
    /// active tab, then apply discard/auto-archive decisions from the
    /// pure core predicates. Runs at most once per second.
    fn run_lifecycle_policy(&mut self) {
        let now = now_ms();
        if let Some(active) = self.session.active_tab() {
            let active_id = active.id;
            if active.last_active_ms == 0 || now - active.last_active_ms >= 1000 {
                self.session.touch_tab(active_id, now);
            }
        }
        let mode = self.settings.performance.memory_saver;
        let (discard_ms, archive_ms): (i64, i64) = match mode {
            crate::core::settings::MemorySaverMode::Relaxed => (120 * 60_000, 24 * 3_600_000),
            crate::core::settings::MemorySaverMode::Balanced => (30 * 60_000, 12 * 3_600_000),
            crate::core::settings::MemorySaverMode::Aggressive => (5 * 60_000, 3_600_000),
        };
        self.apply_lifecycle(now, discard_ms, archive_ms);
    }

    fn apply_lifecycle(&mut self, now: i64, discard_ms: i64, archive_ms: i64) {
        let snapshot = self.session.lifecycle_snapshot();
        let mut changed = false;
        for (tab_id, lifecycle) in snapshot {
            if crate::core::should_auto_archive(lifecycle, now, archive_ms) && !lifecycle.private {
                if let Some(tab) = self.session.tab_by_id(tab_id) {
                    self.archive_closing_tab(&tab);
                }
                // Close without removing: session close keeps the shell
                // tidy (space keeps >=1 tab via core replacement).
                let space = self
                    .session
                    .spaces
                    .iter()
                    .position(|s| s.tabs.iter().any(|t| t.id == tab_id));
                if let Some(space_index) = space {
                    let index = self.session.spaces[space_index]
                        .tabs
                        .iter()
                        .position(|t| t.id == tab_id)
                        .unwrap_or(usize::MAX);
                    if index == self.session.active_space().active_tab
                        && space_index == self.session.active_space
                    {
                        // Never auto-archive/close the active tab.
                        continue;
                    }
                    if index != usize::MAX {
                        let saved_space = self.session.active_space;
                        self.session.switch_space(space_index);
                        let _ = self.session.close_tab(index);
                        self.session.switch_space(saved_space);
                        changed = true;
                    }
                }
            } else if crate::core::should_discard(lifecycle, now, discard_ms)
                && self.engine.tab_has_browser(tab_id)
            {
                if let Some(tab) = self
                    .session
                    .spaces
                    .iter_mut()
                    .flat_map(|s| &mut s.tabs)
                    .find(|t| t.id == tab_id)
                {
                    tab.discarded = true;
                }
                self.engine.discard_tab(tab_id);
                changed = true;
            }
            // (discard marks the session tab; the engine-side flag is
            // set by discard_tab and cleared on recreation.)
        }
        if changed {
            self.save_profile_session();
        }
    }

    /// Ctrl+Shift+N: open a private tab (ephemeral request context;
    /// not recorded in history/bookmarks/session — see core::Tab).
    pub(super) fn new_private_tab(&mut self, ctx: &Context) {
        let id = self.session.new_private_tab();
        self.engine.set_tab_private(id);
        self.refresh_omnibox_from_tab();
        self.focus_omnibox = true;
        self.show_toast(
            ctx,
            "Private tab: nothing is saved to history or this device's profile.",
            ToastKind::Info,
        );
    }

    pub(super) fn new_tab(&mut self, ctx: &Context, focus_omnibox: bool) {
        let _ = self.session.new_tab();
        self.refresh_omnibox_from_tab();
        self.focus_omnibox = focus_omnibox;
        self.save_profile_session();
        let _ = ctx;
    }

    /// Adopt a CEF-created popup browser as a tab in the opener tab's Space.
    /// Called on the winit thread from the engine's popup wake event.
    pub(crate) fn handle_open_popup_tab(
        &mut self,
        ctx: &Context,
        tab_id: u64,
        opener_tab_id: u64,
        url: String,
        activate: bool,
        private: bool,
    ) {
        self.session
            .open_popup_tab(tab_id, opener_tab_id, url, activate, private);
        if private {
            self.engine.set_tab_private(tab_id);
        }
        self.refresh_omnibox_from_tab();
        if activate {
            self.focus_omnibox = false;
        }
        ctx.request_repaint();
    }

    /// Close a tab whose page closed itself (`window.close()` on a popup).
    /// Called on the winit thread from the engine's page-closed wake event.
    pub(crate) fn handle_page_closed_tab(&mut self, ctx: &Context, tab_id: u64) {
        if let Some(tab) = self.session.tab_by_id(tab_id) {
            self.archive_closing_tab(&tab);
        }
        if self.session.close_tab_by_id(tab_id).is_some() {
            self.refresh_omnibox_from_tab();
        }
        ctx.request_repaint();
    }

    /// Queue a custom JS dialog request from the engine. The CEF child
    /// HWND is suspended engine-side while any dialog is pending, so the
    /// egui window painted by `paint_js_dialog` is not covered by the page.
    pub(crate) fn handle_js_dialog(&mut self, ctx: &Context, event: JsDialogEvent) {
        self.js_dialogs.push_back(JsDialogRequest {
            request_id: event.request_id,
            tab_id: event.tab_id,
            kind: event.kind,
            message: event.message,
            origin: event.origin,
            prompt_text: event.default_text,
            prompt_focused: false,
            focus_given: false,
        });
        // The CEF child held OS focus; hand it to the shell so prompt
        // typing and Enter/Esc reach egui while the child is hidden — but
        // only when this dialog belongs to the tab being viewed. A
        // background tab's dialog waits silently for its tab to activate.
        if self
            .session
            .active_tab()
            .is_some_and(|tab| tab.id == event.tab_id)
        {
            self.engine.focus_shell();
            if let Some(front) = self.js_dialogs.back_mut() {
                front.focus_given = true;
            }
        }
        ctx.request_repaint();
    }

    /// CEF cancelled a pending dialog (navigation/reset/close): dismiss it
    /// without answering — the engine already completed its callback.
    pub(crate) fn handle_js_dialog_cancelled(&mut self, ctx: &Context, request_id: u64) {
        let removed_prompt = self
            .js_dialogs
            .iter()
            .any(|req| req.request_id == request_id && matches!(req.kind, JsDialogKind::Prompt));
        self.js_dialogs.retain(|req| req.request_id != request_id);
        if removed_prompt {
            ctx.memory_mut(|memory| {
                memory.surrender_focus(egui::Id::unique(("tessera_jsdialog_prompt", request_id)));
            });
            self.engine.restore_page_focus();
        }
    }

    /// Queue a permission prompt from the engine, or answer it silently
    /// from this session's in-memory decisions when one already exists
    /// for the exact (origin, mask) pair.
    /// Toggle split view for a tab (R4b). Opening creates a new tab to
    /// the right of `tab_id` at `url` (the page URL) when split is off;
    /// closing removes the pane. When the split had one leaf it is
    /// dropped entirely.
    fn toggle_split_for_tab(&mut self, tab_id: u64, url: &str) {
        let in_split = self
            .session
            .split
            .as_ref()
            .is_some_and(|tree| tree.contains(tab_id));
        if in_split {
            if let Some(tree) = &mut self.session.split {
                tree.remove(tab_id);
            }
            if matches!(self.session.split, Some(crate::core::SplitTree::Leaf(_))) {
                self.session.split = None;
                self.session.split_focus = None;
            } else if self.session.split_focus == Some(tab_id) {
                self.session.split_focus = self
                    .session
                    .split
                    .as_ref()
                    .and_then(|tree| tree.leaves().first().copied());
            }
            if let Some(focused) = self.session.split_focus {
                self.select_tab_by_id(focused);
            }
            self.refresh_omnibox_from_tab();
            self.save_profile_session();
            return;
        }
        let new_id = self.session.new_tab_with_url(
            if url.is_empty() {
                "about:blank".to_owned()
            } else {
                url.to_owned()
            },
            self.tab_is_private(tab_id),
        );
        if self.tab_is_private(tab_id) {
            self.engine.set_tab_private(new_id);
        }
        let mut tree = self
            .session
            .split
            .take()
            .unwrap_or(crate::core::SplitTree::Leaf(tab_id));
        if tree.add_right(tab_id, new_id) {
            self.session.split = Some(tree);
            self.session.split_focus = Some(new_id);
        } else {
            // Cap reached or duplicate: the new tab stays as a normal tab.
            self.session.split = Some(tree);
        }
        self.refresh_omnibox_from_tab();
        self.save_profile_session();
    }

    fn tab_is_pinned(&self, tab_id: u64) -> bool {
        self.session
            .spaces
            .iter()
            .flat_map(|space| &space.tabs)
            .any(|tab| tab.id == tab_id && tab.pinned)
    }

    fn tab_is_private(&self, tab_id: u64) -> bool {
        self.session
            .spaces
            .iter()
            .flat_map(|space| &space.tabs)
            .any(|tab| tab.id == tab_id && tab.private)
    }

    pub(crate) fn handle_permission_prompt(&mut self, ctx: &Context, event: PermissionPromptEvent) {
        // Private tabs never consult or persist decisions (memory or
        // DB): an answer given there must not pre-grant later normal
        // tabs, and prior normal decisions must not leak in silently.
        let private = self.tab_is_private(event.tab_id);
        // F1: scope by stable Space id key (rename-safe); legacy
        // name-keyed rows are migrated at startup (see storage).
        let space_key = self.session.space_key_of_tab(event.tab_id);
        let db_host = crate::core::permission_db_host(&space_key, &event.origin);
        let key = (
            event.origin.clone(),
            space_key.clone(),
            event.media,
            event.permissions,
        );
        if !private && !event.origin.is_empty() {
            // F15: cached answers carry an expiry (0 = session/permanent
            // for this run); expired cache entries fall through to DB.
            let now = now_ms();
            if let Some((allowed, expires)) = self.permission_decisions.get(&key).copied() {
                if expires == 0 || expires > now {
                    self.engine.answer_permission_prompt(
                        event.request_id,
                        event.tab_id,
                        allowed,
                        event.permissions,
                    );
                    return;
                }
                self.permission_decisions.remove(&key);
            }
            // Persisted decision from a previous run (uniform bits only;
            // mixed/undecided/expired falls through to a prompt).
            let kind = if event.media { 1 } else { 0 };
            let stored = self
                .profile
                .as_ref()
                .and_then(|store| {
                    store
                        .permission_decision_at(&db_host, kind, event.permissions, now)
                        .ok()
                })
                .flatten();
            if let Some(allowed) = stored {
                self.permission_decisions.insert(key, (allowed, 0));
                self.engine.answer_permission_prompt(
                    event.request_id,
                    event.tab_id,
                    allowed,
                    event.permissions,
                );
                return;
            }
        }
        let is_active = self
            .session
            .active_tab()
            .is_some_and(|tab| tab.id == event.tab_id);
        self.permission_prompts.push_back(PermissionPromptRequest {
            request_id: event.request_id,
            tab_id: event.tab_id,
            origin: event.origin,
            permissions: event.permissions,
            media: event.media,
            space_key,
            private,
            focus_given: is_active,
        });
        if is_active {
            self.engine.focus_shell();
        }
        ctx.request_repaint();
    }

    /// CEF dismissed a pending permission prompt (navigation/closure):
    /// drop it without answering — the engine already completed it.
    pub(crate) fn handle_permission_cancelled(&mut self, request_id: u64) {
        self.permission_prompts
            .retain(|req| req.request_id != request_id);
    }

    /// Queue a custom context-menu request from the engine.
    pub(crate) fn handle_context_menu(&mut self, ctx: &Context, event: ContextMenuEvent) {
        let is_active = self
            .session
            .active_tab()
            .is_some_and(|tab| tab.id == event.tab_id);
        self.context_menus.push_back(ContextMenuRequest {
            request_id: event.request_id,
            tab_id: event.tab_id,
            x: event.x,
            y: event.y,
            link_url: event.link_url,
            unfiltered_link_url: event.unfiltered_link_url,
            source_url: event.source_url,
            page_url: event.page_url,
            selection_text: event.selection_text,
            is_editable: event.is_editable,
            can_undo: event.can_undo,
            can_redo: event.can_redo,
            can_cut: event.can_cut,
            can_copy: event.can_copy,
            can_paste: event.can_paste,
            can_delete: event.can_delete,
            can_select_all: event.can_select_all,
            focus_given: is_active,
        });
        if is_active {
            self.engine.focus_shell();
            // OS focus moved to the parent, but egui focus may still sit
            // on a chrome widget (omnibox): surrender it so keystrokes
            // cannot leak into the omnibox behind the modal menu.
            ctx.memory_mut(|memory| memory.surrender_focus(omnibox_id()));
        }
        ctx.request_repaint();
    }

    /// CEF dismissed a context menu (navigation/closure/command): drop
    /// it without answering — the engine already completed it.
    pub(crate) fn handle_context_menu_cancelled(&mut self, request_id: u64) {
        let had_focus = self
            .context_menus
            .iter()
            .any(|req| req.request_id == request_id && req.focus_given);
        self.context_menus
            .retain(|req| req.request_id != request_id);
        if had_focus {
            self.engine.restore_page_focus();
        }
    }

    /// Queue an external-protocol consent prompt from the engine
    /// (S6). The URL was already denied by CEF; this only asks.
    /// Duplicate pending URLs are coalesced.
    pub(crate) fn handle_protocol_consent(&mut self, ctx: &Context, event: ProtocolConsentEvent) {
        if self.protocol_prompts.iter().any(|req| req.url == event.url) {
            return;
        }
        let is_active = self
            .session
            .active_tab()
            .is_some_and(|tab| tab.id == event.tab_id);
        self.protocol_prompts.push_back(ProtocolConsentRequest {
            tab_id: event.tab_id,
            url: event.url,
            scheme: event.scheme,
            app_label: event.app_label,
            focus_given: is_active,
        });
        if is_active {
            self.engine.focus_shell();
            ctx.memory_mut(|memory| memory.surrender_focus(omnibox_id()));
        }
        ctx.request_repaint();
    }

    /// Answer the pending protocol prompt for `url`: approval
    /// relaunches the stored URL verbatim (re-validated); denial or
    /// dismissal just drops it. Restores page focus when we took it.
    fn answer_protocol_prompt(&mut self, ctx: &Context, url: &str, approved: bool) {
        let Some(index) = self.protocol_prompts.iter().position(|req| req.url == url) else {
            return;
        };
        let Some(req) = self.protocol_prompts.remove(index) else {
            return;
        };
        if req.focus_given {
            self.engine.restore_page_focus();
        }
        if approved {
            if crate::core::protocol::launch_approved(&req.url) {
                self.show_toast(
                    ctx,
                    format!("Opened {} with {}.", req.scheme, req.app_label),
                    ToastKind::Info,
                );
            } else {
                self.show_toast(
                    ctx,
                    "Could not open that with another app.",
                    ToastKind::Warning,
                );
            }
        }
    }

    fn answer_context_menu_by_id(&mut self, request_id: u64, command: Option<i32>) {
        let Some(index) = self
            .context_menus
            .iter()
            .position(|req| req.request_id == request_id)
        else {
            return;
        };
        let Some(req) = self.context_menus.remove(index) else {
            return;
        };
        if req.focus_given {
            self.engine.restore_page_focus();
        }
        self.engine
            .answer_context_menu(req.request_id, req.tab_id, command);
    }

    fn answer_permission_by_id(&mut self, request_id: u64, allowed: bool, store_decision: bool) {
        // F15 timed grants route through answer_permission_timed.
        self.answer_permission_inner(request_id, allowed, store_decision, None);
    }

    /// F15: answer with an optional temporary-grant expiry (unix ms).
    pub(crate) fn answer_permission_timed(&mut self, request_id: u64, expires_at_ms: i64) {
        self.answer_permission_inner(request_id, true, true, Some(expires_at_ms));
    }

    fn answer_permission_inner(
        &mut self,
        request_id: u64,
        allowed: bool,
        store_decision: bool,
        expires_at_ms: Option<i64>,
    ) {
        let Some(index) = self
            .permission_prompts
            .iter()
            .position(|req| req.request_id == request_id)
        else {
            return;
        };
        let Some(req) = self.permission_prompts.remove(index) else {
            return;
        };
        // F15 "Allow once" (store_decision = false, allowed = true):
        // cache in memory for this session only — never persisted.
        if !store_decision && allowed && !req.origin.is_empty() && !req.private {
            self.permission_decisions.insert(
                (
                    req.origin.clone(),
                    req.space_key.clone(),
                    req.media,
                    req.permissions,
                ),
                (true, 0),
            );
        }
        if store_decision && !req.origin.is_empty() && !req.private {
            self.permission_decisions.insert(
                (
                    req.origin.clone(),
                    req.space_key.clone(),
                    req.media,
                    req.permissions,
                ),
                (allowed, expires_at_ms.unwrap_or(0)),
            );
            let kind = if req.media { 1 } else { 0 };
            let db_host = crate::core::permission_db_host(&req.space_key, &req.origin);
            if let Some(store) = &mut self.profile {
                let now = now_ms();
                let result = match expires_at_ms {
                    Some(expires) if allowed => store.record_temporary_permission(
                        &db_host,
                        kind,
                        req.permissions,
                        allowed,
                        now,
                        expires,
                    ),
                    _ => store.record_permission(&db_host, kind, req.permissions, allowed, now),
                };
                if let Err(err) = result {
                    eprintln!("tessera: permission persist failed: {err}");
                }
            }
        }
        self.engine
            .answer_permission_prompt(req.request_id, req.tab_id, allowed, req.permissions);
    }

    fn answer_js_dialog_by_id(&mut self, ctx: &Context, request_id: u64, success: bool) {
        let Some(index) = self
            .js_dialogs
            .iter()
            .position(|req| req.request_id == request_id)
        else {
            return;
        };
        let Some(req) = self.js_dialogs.remove(index) else {
            return;
        };
        let user_input = if success && matches!(req.kind, JsDialogKind::Prompt) {
            // Surrender egui focus and hand keyboard ownership back to the
            // page explicitly, or typing after the prompt goes nowhere.
            ctx.memory_mut(|memory| {
                memory.surrender_focus(egui::Id::unique((
                    "tessera_jsdialog_prompt",
                    req.request_id,
                )));
            });
            self.engine.restore_page_focus();
            Some(req.prompt_text)
        } else {
            None
        };
        self.engine
            .answer_js_dialog(req.request_id, req.tab_id, success, user_input);
    }

    /// Modal keyboard precedence at frame start: while a dialog for the
    /// active tab is up, Enter/Esc answer it (consumed, so the toolbar's
    /// own Enter handling and shell shortcuts cannot also fire), and shell
    /// shortcuts are suppressed until it is answered. Returns true when a
    /// dialog is currently modal.
    fn consume_dialog_keys(&mut self, ctx: &Context) -> bool {
        let valid_tabs: Vec<u64> = self
            .session
            .spaces
            .iter()
            .flat_map(|space| space.tabs.iter().map(|tab| tab.id))
            .collect();
        self.js_dialogs
            .retain(|req| valid_tabs.contains(&req.tab_id));
        self.permission_prompts
            .retain(|req| valid_tabs.contains(&req.tab_id));
        self.context_menus
            .retain(|req| valid_tabs.contains(&req.tab_id));
        let active_id = self.session.active_tab().map(|tab| tab.id);
        // Context menu for the active tab is modal for keys: Esc/Enter/
        // Space dismiss it (cancel) without activating anything.
        if let Some(front) = self
            .context_menus
            .iter()
            .find(|req| Some(req.tab_id) == active_id)
            .cloned()
        {
            if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
                || ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
                || ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space))
            {
                self.answer_context_menu_by_id(front.request_id, None);
            }
            return true;
        }
        // Permission prompt for the active tab takes keyboard precedence:
        // Enter, Esc, and Space all deny WITHOUT storing a decision
        // (keyboard must never be the grant path — Space would otherwise
        // fake-click a focused Allow button; only an explicit Allow
        // click grants). Dismissing is not a remembered "no".
        // Presentable = first queued entry belonging to the active tab;
        // a background tab's entry must not hide an active tab's prompt
        // behind it in the FIFO.
        if let Some(front) = self
            .permission_prompts
            .iter()
            .find(|req| Some(req.tab_id) == active_id)
            .cloned()
        {
            if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
                || ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
                || ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space))
            {
                self.answer_permission_by_id(front.request_id, false, false);
            }
            return true;
        }
        let Some(front) = self
            .js_dialogs
            .iter()
            .find(|req| Some(req.tab_id) == active_id)
            .cloned()
        else {
            return false;
        };
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter)) {
            self.answer_js_dialog_by_id(ctx, front.request_id, true);
        } else if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
            || ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space))
        {
            // Space is consumed too: it would otherwise fake-click a
            // focused OK button and confirm instead of cancelling.
            let success = matches!(front.kind, JsDialogKind::Alert);
            self.answer_js_dialog_by_id(ctx, front.request_id, success);
        }
        true
    }

    fn paint_js_dialog(&mut self, ctx: &Context) {
        // Tab closed while its dialog was pending: drop the prompt. The
        // engine drops its callback in on_before_close/reset as well.
        let valid_tabs: Vec<u64> = self
            .session
            .spaces
            .iter()
            .flat_map(|space| space.tabs.iter().map(|tab| tab.id))
            .collect();
        self.js_dialogs
            .retain(|req| valid_tabs.contains(&req.tab_id));
        // Only present a dialog for the tab being viewed: the first
        // queued entry belonging to the active tab. A background tab's
        // dialog stays queued (its JS remains blocked, as in other
        // browsers) until the user activates that tab — it must not steal
        // focus or hide an active tab's dialog behind it in the FIFO.
        let active_id = self.session.active_tab().map(|tab| tab.id);
        let Some(mut req) = self
            .js_dialogs
            .iter()
            .find(|req| Some(req.tab_id) == active_id)
            .cloned()
        else {
            return;
        };
        if !req.focus_given {
            self.engine.focus_shell();
            req.focus_given = true;
        }
        let palette = self.palette.clone();
        let mut answer: Option<bool> = None;
        // Enter/Esc are consumed at frame start (consume_dialog_keys);
        // only button clicks answer from here.
        let heading = match req.kind {
            JsDialogKind::Alert => "Message",
            JsDialogKind::Confirm => "Confirm",
            JsDialogKind::Prompt => "Prompt",
            JsDialogKind::BeforeUnload { .. } => "Leave page",
        };
        egui::Window::new(heading)
            .id(egui::Id::unique(("tessera_jsdialog", req.request_id)))
            .title_bar(true)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .frame(
                egui::Frame::NONE
                    .fill(palette.elevated)
                    .stroke(Stroke::new(1.0, palette.border_strong))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(340.0);
                if !req.origin.is_empty() {
                    let shown =
                        widgets::ellipsize(ui.painter(), &req.origin, theme::font(11.5), 340.0);
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::new(340.0, 18.0), Sense::hover());
                    ui.painter().text(
                        rect.min,
                        egui::Align2::LEFT_TOP,
                        shown,
                        theme::font(11.5),
                        palette.text_secondary,
                    );
                    ui.add_space(4.0);
                }
                if !req.message.is_empty() {
                    // Cap page-controlled message length so a hostile page
                    // cannot grow the window past the viewport.
                    let shown_message: String = if req.message.chars().count() > 2000 {
                        let truncated: String = req.message.chars().take(2000).collect();
                        format!("{truncated}…")
                    } else {
                        req.message.clone()
                    };
                    widgets::paragraph(
                        ui,
                        &shown_message,
                        theme::font(13.0),
                        palette.text_primary,
                        340.0,
                    );
                    ui.add_space(10.0);
                }
                if matches!(req.kind, JsDialogKind::Prompt) {
                    let out = egui::TextEdit::singleline(&mut req.prompt_text)
                        .id(egui::Id::unique((
                            "tessera_jsdialog_prompt",
                            req.request_id,
                        )))
                        .font(theme::font(13.0))
                        .text_color(palette.text_primary)
                        .background_color(palette.surface)
                        .desired_width(340.0)
                        .show(ui);
                    if !req.prompt_focused {
                        out.response.request_focus();
                        req.prompt_focused = true;
                    }
                    ui.add_space(14.0);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let confirm_label = match req.kind {
                        JsDialogKind::BeforeUnload { is_reload: true } => "Reload",
                        JsDialogKind::BeforeUnload { is_reload: false } => "Leave page",
                        _ => "OK",
                    };
                    if widgets::button(
                        ui,
                        &palette,
                        confirm_label,
                        None,
                        widgets::ButtonKind::Primary,
                    )
                    .clicked()
                    {
                        answer = Some(true);
                    }
                    if !matches!(req.kind, JsDialogKind::Alert) {
                        ui.add_space(10.0);
                        let cancel_label = match req.kind {
                            JsDialogKind::BeforeUnload { .. } => "Stay",
                            _ => "Cancel",
                        };
                        if widgets::button(
                            ui,
                            &palette,
                            cancel_label,
                            None,
                            widgets::ButtonKind::Secondary,
                        )
                        .clicked()
                        {
                            answer = Some(false);
                        }
                    }
                });
            });
        // Write edited prompt text/focus back unless this frame answered.
        match answer {
            Some(success) => {
                if let Some(entry) = self
                    .js_dialogs
                    .iter_mut()
                    .find(|entry| entry.request_id == req.request_id)
                {
                    entry.prompt_text = req.prompt_text;
                }
                self.answer_js_dialog_by_id(ctx, req.request_id, success);
            }
            None => {
                if let Some(entry) = self
                    .js_dialogs
                    .iter_mut()
                    .find(|entry| entry.request_id == req.request_id)
                {
                    entry.prompt_text = req.prompt_text;
                    entry.prompt_focused = req.prompt_focused;
                    entry.focus_given = req.focus_given;
                }
            }
        }
    }

    fn paint_permission_prompt(&mut self, ctx: &Context) {
        let valid_tabs: Vec<u64> = self
            .session
            .spaces
            .iter()
            .flat_map(|space| space.tabs.iter().map(|tab| tab.id))
            .collect();
        self.permission_prompts
            .retain(|req| valid_tabs.contains(&req.tab_id));
        // First queued prompt belonging to the active tab; background
        // prompts stay queued (same rule as JS dialogs) without hiding
        // an active tab's prompt behind them.
        let active_id = self.session.active_tab().map(|tab| tab.id);
        let Some(mut req) = self
            .permission_prompts
            .iter()
            .find(|req| Some(req.tab_id) == active_id)
            .cloned()
        else {
            return;
        };
        if !req.focus_given {
            self.engine.focus_shell();
            req.focus_given = true;
        }
        let palette = self.palette.clone();
        // (allowed, store_decision, timed)
        let mut answer: Option<(bool, bool, bool)> = None;
        egui::Window::new("Permission request")
            .id(egui::Id::unique(("tessera_permission", req.request_id)))
            .title_bar(true)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .frame(
                egui::Frame::NONE
                    .fill(palette.elevated)
                    .stroke(Stroke::new(1.0, palette.border_strong))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(340.0);
                if !req.origin.is_empty() {
                    let shown =
                        widgets::ellipsize(ui.painter(), &req.origin, theme::font(11.5), 340.0);
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::new(340.0, 18.0), Sense::hover());
                    ui.painter().text(
                        rect.min,
                        egui::Align2::LEFT_TOP,
                        shown,
                        theme::font(11.5),
                        palette.text_secondary,
                    );
                    ui.add_space(4.0);
                }
                let names = if req.media {
                    media_permission_names(req.permissions)
                } else {
                    permission_names(req.permissions)
                };
                let asking = if names.is_empty() {
                    "device access".to_owned()
                } else {
                    names.join(", ")
                };
                widgets::paragraph(
                    ui,
                    &format!("This site is asking for: {asking}"),
                    theme::font(13.0),
                    palette.text_primary,
                    340.0,
                );
                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Block is rightmost/primary: the safe choice is the
                    // prominent one; Allow is an explicit secondary click.
                    if widgets::button(ui, &palette, "Block", None, widgets::ButtonKind::Primary)
                        .clicked()
                    {
                        answer = Some((false, true, false));
                    }
                    ui.add_space(10.0);
                    // F15: "Allow once" caches for this session only;
                    // "Allow for 1 hour" persists a temporary grant.
                    if widgets::button(
                        ui,
                        &palette,
                        "Allow once",
                        None,
                        widgets::ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        answer = Some((true, false, false));
                    }
                    ui.add_space(10.0);
                    if widgets::button(
                        ui,
                        &palette,
                        "Allow for 1 hour",
                        None,
                        widgets::ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        answer = Some((true, true, true));
                    }
                    ui.add_space(10.0);
                    if widgets::button(ui, &palette, "Allow", None, widgets::ButtonKind::Secondary)
                        .clicked()
                    {
                        answer = Some((true, true, false));
                    }
                });
            });
        match answer {
            Some((_, _, true)) => {
                self.answer_permission_timed(
                    req.request_id,
                    now_ms().saturating_add(TEMP_GRANT_MS),
                );
            }
            Some((allowed, store, false)) => {
                self.answer_permission_by_id(req.request_id, allowed, store);
            }
            None => {
                if let Some(entry) = self
                    .permission_prompts
                    .iter_mut()
                    .find(|entry| entry.request_id == req.request_id)
                {
                    entry.focus_given = req.focus_given;
                }
            }
        }
    }

    /// F9: fill the active form from the vault. Hello consent per
    /// operation; exact-origin match only (`autofill_allowed`);
    /// private tabs never touch the vault. Fire-and-forget JS fill
    /// through the existing eval channel (no renderer IPC needed).
    /// S6 consent prompt: exact URL + target app, Block primary.
    /// Shown for the active tab's oldest pending request; prompts
    /// for closed tabs are dropped.
    fn paint_protocol_prompt(&mut self, ctx: &Context) {
        let valid_tabs: Vec<u64> = self
            .session
            .spaces
            .iter()
            .flat_map(|space| space.tabs.iter().map(|tab| tab.id))
            .collect();
        self.protocol_prompts
            .retain(|req| valid_tabs.contains(&req.tab_id));
        let active_id = self.session.active_tab().map(|tab| tab.id);
        let Some(mut req) = self
            .protocol_prompts
            .iter()
            .find(|req| Some(req.tab_id) == active_id)
            .cloned()
        else {
            return;
        };
        if !req.focus_given {
            self.engine.focus_shell();
            req.focus_given = true;
        }
        let palette = self.palette.clone();
        let mut answer: Option<bool> = None;
        egui::Window::new("Open another app?")
            .id(egui::Id::unique(("tessera_protocol", req.url.clone())))
            .title_bar(true)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .frame(
                egui::Frame::NONE
                    .fill(palette.elevated)
                    .stroke(Stroke::new(1.0, palette.border_strong))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(360.0);
                widgets::paragraph(
                    ui,
                    "This page wants to open the following link in another app:",
                    theme::font(13.0),
                    palette.text_primary,
                    360.0,
                );
                ui.add_space(8.0);
                let shown = widgets::ellipsize(ui.painter(), &req.url, theme::font(12.0), 360.0);
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(360.0, 18.0), Sense::hover());
                ui.painter().text(
                    rect.min,
                    egui::Align2::LEFT_TOP,
                    shown,
                    theme::font(12.0),
                    palette.text_secondary,
                );
                ui.add_space(4.0);
                widgets::paragraph(
                    ui,
                    &format!("{} ({})", req.app_label, req.scheme),
                    theme::font(12.0),
                    palette.text_secondary,
                    360.0,
                );
                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::button(ui, &palette, "Block", None, widgets::ButtonKind::Primary)
                        .clicked()
                    {
                        answer = Some(false);
                    }
                    ui.add_space(10.0);
                    if widgets::button(ui, &palette, "Open", None, widgets::ButtonKind::Secondary)
                        .clicked()
                    {
                        answer = Some(true);
                    }
                });
            });
        if let Some(approved) = answer {
            self.answer_protocol_prompt(ctx, &req.url, approved);
        } else if let Some(entry) = self
            .protocol_prompts
            .iter_mut()
            .find(|entry| entry.url == req.url)
        {
            entry.focus_given = req.focus_given;
        }
    }

    fn fill_saved_credential(&mut self, ctx: &Context, page_url: &str) {
        if self.session.active_tab().is_some_and(|tab| tab.private) {
            self.show_toast(
                ctx,
                "Sign-ins are not used in private tabs.",
                ToastKind::Warning,
            );
            return;
        }
        if crate::core::vault::origin_of(page_url).is_none() {
            self.show_toast(
                ctx,
                "Saved sign-ins only fill on web pages.",
                ToastKind::Warning,
            );
            return;
        }
        let Some(store) = &self.profile else {
            self.show_toast(ctx, "Profile store unavailable.", ToastKind::Warning);
            return;
        };
        let saved = store
            .list_credentials()
            .ok()
            .unwrap_or_default()
            .into_iter()
            .find(|(saved_origin, _)| crate::core::vault::autofill_allowed(saved_origin, page_url));
        let Some((saved_origin, username)) = saved else {
            self.show_toast(ctx, "No saved sign-in for this site.", ToastKind::Warning);
            return;
        };
        if !crate::core::vault::platform::hello_consent() {
            self.show_toast(
                ctx,
                "Sign-in denied (verification failed).",
                ToastKind::Warning,
            );
            return;
        }
        let Some(store) = &self.profile else { return };
        let Some(blob) = store
            .load_credential(&saved_origin, &username)
            .ok()
            .flatten()
        else {
            return;
        };
        let Ok(sealed) = crate::core::vault::SealedSecret::from_blob(&blob) else {
            return;
        };
        let Ok(plaintext) = crate::core::vault::unseal_secret(&sealed) else {
            return;
        };
        let Ok(text) = String::from_utf8(plaintext) else {
            return;
        };
        let Some((user, pass)) = text.split_once('\n') else {
            return;
        };
        let script = fill_script(Some(user), pass);
        if self.engine.eval_active_js(script).is_some() {
            self.show_toast(ctx, "Sign-in filled.", ToastKind::Info);
        }
    }

    /// F9: generate a fresh password and fill it (no save — pair
    /// with "Save sign-in" to store it, or copy it from the field).
    fn generate_and_fill_password(&mut self, ctx: &Context, page_url: &str) {
        let _ = page_url;
        if self.session.active_tab().is_some_and(|tab| tab.private) {
            self.show_toast(
                ctx,
                "Sign-ins are not used in private tabs.",
                ToastKind::Warning,
            );
            return;
        }
        let Some(generated) = crate::core::vault::generate_password(20) else {
            self.show_toast(
                ctx,
                "Secure random generator unavailable.",
                ToastKind::Error,
            );
            return;
        };
        let Ok(password) = std::str::from_utf8(generated.as_slice()).map(str::to_owned) else {
            return;
        };
        let script = fill_script(None, &password);
        if self.engine.eval_active_js(script).is_some() {
            self.show_toast(
                ctx,
                "Generated password filled — use Save sign-in to store it.",
                ToastKind::Info,
            );
        }
    }

    /// F9: harvest the active form's username/password via eval and
    /// seal it for the exact page origin (polled in `ui()`).
    fn harvest_sign_in_for_save(&mut self, ctx: &Context, page_url: &str) {
        if self.session.active_tab().is_some_and(|tab| tab.private) {
            self.show_toast(
                ctx,
                "Sign-ins are not saved from private tabs.",
                ToastKind::Warning,
            );
            return;
        }
        let Some(origin) = crate::core::vault::origin_of(page_url) else {
            self.show_toast(ctx, "Sign-ins save only on web pages.", ToastKind::Warning);
            return;
        };
        const HARVEST: &str = "(()=>{const pw=document.querySelector('input[type=password]')||document.activeElement;\
            if(!pw||!pw.value||pw.tagName!=='INPUT')return '';const form=pw.form||document;\
            let un=form.querySelector('input[autocomplete=username]');\
            if(!un){const inputs=[...form.querySelectorAll('input')];const i=inputs.indexOf(pw);\
            un=inputs.slice(0,i).reverse().find(el=>['text','email','tel',''].includes(el.type));}\
            return JSON.stringify({u:un?un.value:'',p:pw.value});})()";
        match self.engine.eval_active_js(HARVEST.to_owned()) {
            Some(id) => {
                self.pending_credential_harvest = Some((id, origin, 0));
                ctx.request_repaint_after(Duration::from_millis(150));
            }
            None => self.show_toast(
                ctx,
                "Could not read this form for saving.",
                ToastKind::Warning,
            ),
        }
    }

    /// Poll the F9 harvest eval; seal + store on answer. Capped at
    /// 50 polls (~7.5 s) because the eval channel is best-effort.
    fn poll_credential_harvest(&mut self, ctx: &Context) {
        let Some((id, origin, polls)) = self.pending_credential_harvest.take() else {
            return;
        };
        match self.engine.take_js_eval_result(id) {
            Some(text) => {
                self.save_harvested_credential(ctx, &origin, &text);
            }
            None if polls >= 50 => {
                self.show_toast(
                    ctx,
                    "Could not read this form for saving (no answer from the page).",
                    ToastKind::Warning,
                );
            }
            None => {
                self.pending_credential_harvest = Some((id, origin, polls + 1));
                ctx.request_repaint_after(Duration::from_millis(150));
            }
        }
    }

    fn save_harvested_credential(&mut self, ctx: &Context, origin: &str, text: &str) {
        let parsed: Option<(String, String)> = serde_json::from_str::<serde_json::Value>(text)
            .ok()
            .and_then(|value| {
                let user = value.get("u")?.as_str()?.to_owned();
                let pass = value.get("p")?.as_str()?.to_owned();
                if pass.is_empty() {
                    None
                } else {
                    Some((user, pass))
                }
            });
        let Some((user, pass)) = parsed else {
            self.show_toast(
                ctx,
                "No completed sign-in found in this form.",
                ToastKind::Warning,
            );
            return;
        };
        let plaintext = format!("{user}\n{pass}");
        let sealed = match crate::core::vault::seal_secret(plaintext.as_bytes()) {
            Ok(sealed) => sealed,
            Err(_) => {
                self.show_toast(
                    ctx,
                    "Could not seal this sign-in for storage.",
                    ToastKind::Error,
                );
                return;
            }
        };
        let blob = sealed.to_blob();
        if let Some(store) = &mut self.profile {
            match store.save_credential(origin, &user, &blob, now_ms()) {
                Ok(()) => {
                    self.show_toast(ctx, format!("Sign-in saved for {origin}."), ToastKind::Info)
                }
                Err(_) => self.show_toast(ctx, "Could not save this sign-in.", ToastKind::Error),
            }
        }
    }

    fn paint_context_menu(&mut self, ctx: &Context, content_rect: egui::Rect) {
        let valid_tabs: Vec<u64> = self
            .session
            .spaces
            .iter()
            .flat_map(|space| space.tabs.iter().map(|tab| tab.id))
            .collect();
        self.context_menus
            .retain(|req| valid_tabs.contains(&req.tab_id));
        let active_id = self.session.active_tab().map(|tab| tab.id);
        let Some(mut req) = self
            .context_menus
            .iter()
            .find(|req| Some(req.tab_id) == active_id)
            .cloned()
        else {
            return;
        };
        if !req.focus_given {
            self.engine.focus_shell();
            req.focus_given = true;
        }
        let palette = self.palette.clone();
        #[derive(Clone, PartialEq)]
        enum MenuAction {
            None,
            Back,
            Forward,
            Reload,
            OpenLink,
            CopyLink,
            OpenImage,
            CopyImage,
            ViewSource,
            TogglePin,
            ToggleSplit,
            FillSaved,
            GenerateFill,
            SaveSignIn,
            Command(i32),
        }
        let mut action = MenuAction::None;
        let can_back = self.session.can_go_back();
        let can_forward = self.session.can_go_forward();
        let has_link = !req.link_url.is_empty();
        let has_image = !req.source_url.is_empty();
        let has_selection = !req.selection_text.is_empty();
        // Exact height for viewport clamping: rows (28px), separators
        // (9px), global item spacing (8px, theme.rs), frame margins (8px).
        let has_page = !req.page_url.is_empty();
        let mut row_count = 5_usize; // Back, Forward, Reload, Pin, Split
        let mut sep_count = 0_usize;
        if has_link {
            row_count += 2;
            sep_count += 1;
        }
        if has_image {
            row_count += 2;
            sep_count += 1;
        }
        if req.is_editable {
            row_count += 10; // 7 edit commands + 3 F9 sign-in rows
            sep_count += 2;
        } else if has_selection {
            row_count += 1;
            sep_count += 1;
        }
        if has_page {
            row_count += 1;
            sep_count += 1;
        }
        let elements = row_count + sep_count;
        let menu_h = 8.0
            + row_count as f32 * 28.0
            + sep_count as f32 * 9.0
            + elements.saturating_sub(1) as f32 * 8.0;
        let menu_w = 240.0_f32;
        let origin = egui::Pos2::new(
            (content_rect.min.x + req.x as f32).clamp(
                content_rect.min.x,
                (content_rect.max.x - menu_w).max(content_rect.min.x),
            ),
            (content_rect.min.y + req.y as f32).clamp(
                content_rect.min.y,
                (content_rect.max.y - menu_h).max(content_rect.min.y),
            ),
        );
        // Full-screen blocker on the same layer, painted before (below)
        // the menu: clicks land here instead of activating shell widgets
        // underneath while the menu is open (double-activation guard).
        let screen_rect = ctx
            .input(|input| input.raw.screen_rect)
            .unwrap_or(content_rect);
        let blocker = egui::Area::new(egui::Id::unique(("tessera_ctx_blocker", req.request_id)))
            .order(egui::Order::Foreground)
            .fixed_pos(screen_rect.min)
            .show(ctx, |ui| {
                ui.allocate_rect(screen_rect, Sense::click());
            });
        let blocker_clicked = blocker.response.clicked();
        let area = egui::Area::new(egui::Id::unique(("tessera_context_menu", req.request_id)))
            .order(egui::Order::Foreground)
            .fixed_pos(origin);
        let inner = area.show(ctx, |ui| {
            egui::Frame::NONE
                .fill(palette.elevated)
                .stroke(Stroke::new(1.0, palette.border_strong))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    ui.set_width(224.0);
                    if action == MenuAction::None
                        && context_menu_row(ui, &palette, "Back", can_back)
                    {
                        action = MenuAction::Back;
                    }
                    if action == MenuAction::None
                        && context_menu_row(ui, &palette, "Forward", can_forward)
                    {
                        action = MenuAction::Forward;
                    }
                    if action == MenuAction::None && context_menu_row(ui, &palette, "Reload", true)
                    {
                        action = MenuAction::Reload;
                    }
                    {
                        let pinned = self.tab_is_pinned(req.tab_id);
                        let label = if pinned { "Unpin tab" } else { "Pin tab" };
                        if action == MenuAction::None && context_menu_row(ui, &palette, label, true)
                        {
                            action = MenuAction::TogglePin;
                        }
                        let splitting = self
                            .session
                            .split
                            .as_ref()
                            .is_some_and(|tree| tree.contains(req.tab_id));
                        let split_label = if splitting {
                            "Close split pane"
                        } else {
                            "Open in split view"
                        };
                        if action == MenuAction::None
                            && context_menu_row(ui, &palette, split_label, true)
                        {
                            action = MenuAction::ToggleSplit;
                        }
                    }
                    if has_link {
                        context_menu_separator(ui, &palette);
                        if action == MenuAction::None
                            && context_menu_row(ui, &palette, "Open link in new tab", true)
                        {
                            action = MenuAction::OpenLink;
                        }
                        if action == MenuAction::None
                            && context_menu_row(ui, &palette, "Copy link address", true)
                        {
                            action = MenuAction::CopyLink;
                        }
                    }
                    if has_image {
                        context_menu_separator(ui, &palette);
                        if action == MenuAction::None
                            && context_menu_row(ui, &palette, "Open image in new tab", true)
                        {
                            action = MenuAction::OpenImage;
                        }
                        if action == MenuAction::None
                            && context_menu_row(ui, &palette, "Copy image address", true)
                        {
                            action = MenuAction::CopyImage;
                        }
                    }
                    if req.is_editable {
                        context_menu_separator(ui, &palette);
                        for (label, id, enabled) in [
                            ("Undo", 110, req.can_undo),
                            ("Redo", 111, req.can_redo),
                            ("Cut", 112, req.can_cut),
                            ("Copy", 113, req.can_copy),
                            ("Paste", 114, req.can_paste),
                            ("Delete", 116, req.can_delete),
                            ("Select all", 117, req.can_select_all),
                        ] {
                            if action == MenuAction::None
                                && context_menu_row(ui, &palette, label, enabled)
                            {
                                action = MenuAction::Command(id);
                            }
                        }
                        context_menu_separator(ui, &palette);
                        if action == MenuAction::None
                            && context_menu_row(ui, &palette, "Fill saved sign-in", true)
                        {
                            action = MenuAction::FillSaved;
                        }
                        if action == MenuAction::None
                            && context_menu_row(ui, &palette, "Generate password & fill", true)
                        {
                            action = MenuAction::GenerateFill;
                        }
                        if action == MenuAction::None
                            && context_menu_row(ui, &palette, "Save sign-in", true)
                        {
                            action = MenuAction::SaveSignIn;
                        }
                    } else if has_selection {
                        context_menu_separator(ui, &palette);
                        if action == MenuAction::None
                            && context_menu_row(ui, &palette, "Copy", req.can_copy)
                        {
                            action = MenuAction::Command(113);
                        }
                    }
                    if has_page {
                        context_menu_separator(ui, &palette);
                        if action == MenuAction::None
                            && context_menu_row(ui, &palette, "View page source", true)
                        {
                            action = MenuAction::ViewSource;
                        }
                    }
                });
        });
        // Outside-click dismissal (the opening right-click landed inside
        // the menu rect, so it cannot immediately dismiss it). The
        // blocker above also consumed the click, so it cannot activate
        // the shell widget underneath on release.
        let outside_click = blocker_clicked
            || ctx
                .input(|input| input.pointer.press_origin())
                .is_some_and(|pos| !inner.response.rect.contains(pos));
        match action {
            MenuAction::None => {
                if outside_click {
                    self.answer_context_menu_by_id(req.request_id, None);
                } else if let Some(entry) = self
                    .context_menus
                    .iter_mut()
                    .find(|entry| entry.request_id == req.request_id)
                {
                    entry.focus_given = req.focus_given;
                }
            }
            MenuAction::Back => {
                self.go_back();
                self.answer_context_menu_by_id(req.request_id, Some(0));
            }
            MenuAction::Forward => {
                self.go_forward();
                self.answer_context_menu_by_id(req.request_id, Some(0));
            }
            MenuAction::Reload => {
                self.engine.reload_tab(req.tab_id);
                self.answer_context_menu_by_id(req.request_id, Some(0));
            }
            MenuAction::OpenLink => {
                let private = self.tab_is_private(req.tab_id);
                let id = self.session.new_tab_with_url(req.link_url.clone(), private);
                if private {
                    self.engine.set_tab_private(id);
                }
                self.refresh_omnibox_from_tab();
                self.answer_context_menu_by_id(req.request_id, Some(0));
            }
            MenuAction::CopyLink => {
                // CEF's unfiltered URL is the intended copy value.
                let copy_url = if req.unfiltered_link_url.is_empty() {
                    req.link_url.clone()
                } else {
                    req.unfiltered_link_url.clone()
                };
                ctx.copy_text(copy_url);
                self.answer_context_menu_by_id(req.request_id, Some(0));
            }
            MenuAction::OpenImage => {
                let private = self.tab_is_private(req.tab_id);
                let id = self
                    .session
                    .new_tab_with_url(req.source_url.clone(), private);
                if private {
                    self.engine.set_tab_private(id);
                }
                self.refresh_omnibox_from_tab();
                self.answer_context_menu_by_id(req.request_id, Some(0));
            }
            MenuAction::CopyImage => {
                ctx.copy_text(req.source_url.clone());
                self.answer_context_menu_by_id(req.request_id, Some(0));
            }
            MenuAction::ViewSource => {
                let target = format!("view-source:{}", req.page_url);
                self.navigate_input(ctx, &target);
                self.answer_context_menu_by_id(req.request_id, Some(0));
            }
            MenuAction::ToggleSplit => {
                self.toggle_split_for_tab(req.tab_id, &req.page_url);
                self.answer_context_menu_by_id(req.request_id, Some(0));
            }
            MenuAction::TogglePin => {
                if let Some(pinned) = self.session.toggle_pinned(req.tab_id) {
                    self.show_toast(
                        ctx,
                        if pinned { "Tab pinned" } else { "Tab unpinned" },
                        ToastKind::Info,
                    );
                    self.save_profile_session();
                }
                self.answer_context_menu_by_id(req.request_id, Some(0));
            }
            MenuAction::FillSaved => {
                self.answer_context_menu_by_id(req.request_id, Some(0));
                self.fill_saved_credential(ctx, &req.page_url);
            }
            MenuAction::GenerateFill => {
                self.answer_context_menu_by_id(req.request_id, Some(0));
                self.generate_and_fill_password(ctx, &req.page_url);
            }
            MenuAction::SaveSignIn => {
                self.answer_context_menu_by_id(req.request_id, Some(0));
                self.harvest_sign_in_for_save(ctx, &req.page_url);
            }
            MenuAction::Command(id) => {
                self.answer_context_menu_by_id(req.request_id, Some(id));
            }
        }
    }

    pub(super) fn close_active_tab(&mut self, ctx: &Context) {
        let index = self.session.active_space().active_tab;
        self.close_tab_at(ctx, index);
    }

    /// Archive a tab being closed (R4a): web tabs only, never private
    /// tabs. Must be called before the tab leaves the session.
    fn archive_closing_tab(&mut self, tab: &crate::core::Tab) {
        if tab.private {
            return;
        }
        let Some(store) = &mut self.profile else {
            return;
        };
        let space_name = self
            .session
            .spaces
            .iter()
            .find(|space| space.tabs.iter().any(|t| t.id == tab.id))
            .map(|space| space.name.clone())
            .unwrap_or_default();
        let entry = crate::core::storage::ArchivedTab {
            url: tab.url.clone(),
            title: tab.title.clone(),
            space_name,
            closed_at_ms: now_ms(),
        };
        if let Err(err) = store.archive_tab(&entry) {
            eprintln!("tessera: archive failed: {err}");
        }
    }

    pub(super) fn close_tab_at(&mut self, ctx: &Context, index: usize) {
        if let Some(tab) = self.session.tab_at(index) {
            self.archive_closing_tab(&tab);
        }
        if let Some(title) = self.session.close_tab(index) {
            self.refresh_omnibox_from_tab();
            self.show_toast(ctx, format!("Closed \"{title}\""), ToastKind::Info);
            self.save_profile_session();
        }
    }

    pub(super) fn navigate_input(&mut self, ctx: &Context, input: &str) {
        let Some(target) = parse_omnibox(input, self.settings.search_template()) else {
            self.refresh_omnibox_from_tab();
            return;
        };
        let url = shell_url_for_target(&target);
        let is_web = matches!(
            target,
            NavigationTarget::Web { .. } | NavigationTarget::Search { .. }
        );
        self.session.navigate_active(url);
        self.omnibox_select_all = false;
        if is_web {
            // Submitting a web address returns keyboard ownership to the page.
            self.engine.on_address_submitted();
        }
        self.refresh_omnibox_from_tab();
        ctx.request_repaint();
    }

    pub(super) fn open_internal_page(&mut self, url: &str) {
        self.session.navigate_active(url.to_owned());
        self.refresh_omnibox_from_tab();
    }

    pub(super) fn open_settings_page(&mut self, section: Option<SettingsSection>) {
        if let Some(section) = section {
            self.settings_section = section;
        }
        self.open_internal_page(SETTINGS_URL);
    }

    pub(super) fn go_home(&mut self) {
        self.open_internal_page(NEWTAB_URL);
    }

    pub(super) fn go_back(&mut self) {
        if self.session.go_back() {
            self.refresh_omnibox_from_tab();
        }
    }

    pub(super) fn go_forward(&mut self) {
        if self.session.go_forward() {
            self.refresh_omnibox_from_tab();
        }
    }

    pub(super) fn reload_active(&mut self, ctx: &Context) {
        self.session.reload_active();
        if let Some(tab_id) = self.session.active_tab().map(|tab| tab.id) {
            if !Engine::is_internal(self.session.active_url()) {
                self.engine.reload_tab(tab_id);
            }
        }
        ctx.request_repaint();
    }

    pub(super) fn select_space(&mut self, index: usize) {
        // Split view belongs to the Space it was opened in; switching
        // Space leaves it (the panes remain ordinary tabs there).
        if index != self.session.active_space && self.session.split.is_some() {
            self.session.split = None;
            self.session.split_focus = None;
            self.save_profile_session();
        }
        self.session.switch_space(index);
        self.refresh_omnibox_from_tab();
    }

    pub(super) fn select_tab(&mut self, index: usize) {
        self.session.select_tab(index);
        if let Some(tab) = self.session.active_tab() {
            let id = tab.id;
            self.session.touch_tab(id, now_ms());
            // R4b: selecting a split leaf moves split focus with it.
            if self
                .session
                .split
                .as_ref()
                .is_some_and(|tree| tree.contains(id))
                && self.session.split_focus != Some(id)
            {
                self.session.split_focus = Some(id);
                self.save_profile_session();
            }
        }
        self.refresh_omnibox_from_tab();
    }

    pub(super) fn open_space(&mut self, index: usize) {
        self.session.open_space_with_new_tab(index);
        self.refresh_omnibox_from_tab();
    }

    pub(super) fn toggle_maximized(&mut self, ctx: &Context) {
        self.maximized = !self.maximized;
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.maximized));
    }

    /// Apply a shell shortcut forwarded by a native engine whose child window
    /// currently owns keyboard focus (for example Ctrl+L pressed while a CEF
    /// page is focused).
    pub(crate) fn handle_engine_shortcut(
        &mut self,
        ctx: &Context,
        shortcut: crate::engine::ShellShortcut,
    ) {
        use crate::engine::ShellShortcut;
        match shortcut {
            ShellShortcut::NewTab => self.new_tab(ctx, true),
            ShellShortcut::CloseTab => self.close_active_tab(ctx),
            ShellShortcut::FocusOmnibox => self.focus_omnibox = true,
            ShellShortcut::ToggleSidebar => self.sidebar_visible = !self.sidebar_visible,
            ShellShortcut::OpenSettings => self.open_settings_page(None),
            ShellShortcut::PrevTab => {
                self.session.cycle_tab(false);
                self.refresh_omnibox_from_tab();
            }
            ShellShortcut::NextTab => {
                self.session.cycle_tab(true);
                self.refresh_omnibox_from_tab();
            }
            ShellShortcut::Reload => self.reload_active(ctx),
            ShellShortcut::Back => self.go_back(),
            ShellShortcut::Forward => self.go_forward(),
            ShellShortcut::Find => self.open_find_bar(ctx),
            ShellShortcut::ZoomIn => self.adjust_zoom(ctx, true),
            ShellShortcut::ZoomOut => self.adjust_zoom(ctx, false),
            ShellShortcut::ZoomReset => self.reset_zoom(ctx),
            ShellShortcut::Print => self.print_active(ctx),
            ShellShortcut::CloseFind => self.close_find_bar(),
            ShellShortcut::NewPrivateTab => self.new_private_tab(ctx),
        }
        ctx.request_repaint();
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        let (
            new_tab,
            close_tab,
            focus_omni,
            toggle_sidebar,
            open_settings,
            prev_tab,
            next_tab,
            reload,
            back,
            forward,
            toggle_bookmark,
            open_find,
            zoom_in,
            zoom_out,
            zoom_reset,
            print_page,
            close_find,
            new_private,
            cycle_pane,
        ) = ctx.input_mut(|input| {
            let prev = input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab);
            let next = input.consume_key(Modifiers::CTRL, Key::Tab);
            let zoom_in = input.consume_key(Modifiers::CTRL, Key::Equals)
                || input.consume_key(Modifiers::CTRL, Key::Plus)
                || input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Plus);
            let close_find = self.find_open && input.consume_key(Modifiers::NONE, Key::Escape);
            // F5: F6 cycles chrome panes (browser convention):
            // omnibox -> page content -> sidebar -> omnibox…
            let cycle_pane = input.consume_key(Modifiers::NONE, Key::F6)
                || input.consume_key(Modifiers::SHIFT, Key::F6);
            (
                input.consume_key(Modifiers::CTRL, Key::T),
                input.consume_key(Modifiers::CTRL, Key::W),
                input.consume_key(Modifiers::CTRL, Key::L),
                input.consume_key(Modifiers::CTRL, Key::B),
                input.consume_key(Modifiers::CTRL, Key::Comma),
                prev,
                next,
                input.consume_key(Modifiers::CTRL, Key::R)
                    || input.consume_key(Modifiers::NONE, Key::F5),
                input.consume_key(Modifiers::ALT, Key::ArrowLeft),
                input.consume_key(Modifiers::ALT, Key::ArrowRight),
                input.consume_key(Modifiers::CTRL, Key::D),
                input.consume_key(Modifiers::CTRL, Key::F),
                zoom_in,
                input.consume_key(Modifiers::CTRL, Key::Minus),
                input.consume_key(Modifiers::CTRL, Key::Num0),
                input.consume_key(Modifiers::CTRL, Key::P),
                close_find,
                input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::N),
                cycle_pane,
            )
        });

        if new_tab {
            self.new_tab(ctx, true);
        }
        if close_tab {
            self.close_active_tab(ctx);
        }
        if focus_omni {
            self.focus_omnibox = true;
        }
        if toggle_sidebar {
            self.sidebar_visible = !self.sidebar_visible;
        }
        if open_settings {
            self.open_settings_page(None);
        }
        if prev_tab {
            self.session.cycle_tab(false);
            self.refresh_omnibox_from_tab();
        }
        if next_tab {
            self.session.cycle_tab(true);
            self.refresh_omnibox_from_tab();
        }
        if reload {
            self.reload_active(ctx);
        }
        if back {
            self.go_back();
        }
        if forward {
            self.go_forward();
        }
        if toggle_bookmark {
            self.toggle_bookmark_active(ctx);
        }
        if open_find {
            self.open_find_bar(ctx);
        }
        if close_find {
            self.close_find_bar();
        }
        if zoom_in {
            self.adjust_zoom(ctx, true);
        }
        if zoom_out {
            self.adjust_zoom(ctx, false);
        }
        if zoom_reset {
            self.reset_zoom(ctx);
        }
        if print_page {
            self.print_active(ctx);
        }
        if new_private {
            self.new_private_tab(ctx);
        }
        if cycle_pane {
            // F6: cycle focus chrome -> page -> chrome. Reaching the
            // page means surrendering egui focus so CEF takes keys;
            // reaching chrome focuses the omnibox (existing path).
            let chrome_focused = ctx.memory(|memory| memory.focused().is_some());
            if chrome_focused {
                ctx.memory_mut(|memory| memory.surrender_focus(egui::Id::NULL));
                self.focus_omnibox = false;
                self.engine.restore_page_focus();
            } else {
                self.focus_omnibox = true;
            }
        }
    }

    fn open_find_bar(&mut self, ctx: &Context) {
        if Engine::is_internal(self.session.active_url()) {
            return;
        }
        self.find_open = true;
        self.focus_find = true;
        self.engine.set_find_bar_open(true);
        ctx.request_repaint();
    }

    fn close_find_bar(&mut self) {
        self.find_open = false;
        self.engine.set_find_bar_open(false);
        self.engine.stop_finding_active();
    }

    fn reset_zoom(&mut self, ctx: &Context) {
        let Some(tab) = self.session.active_tab_mut() else {
            return;
        };
        if Engine::is_internal(&tab.url) {
            return;
        }
        tab.zoom_level = 0.0;
        self.save_profile_session();
        self.show_toast(ctx, "Zoom 100%", ToastKind::Info);
    }

    fn print_active(&mut self, ctx: &Context) {
        if Engine::is_internal(self.session.active_url()) {
            return;
        }
        if !self.engine.print_active() {
            self.show_toast(ctx, "Nothing to print yet.", ToastKind::Warning);
        }
    }

    /// Ctrl+= / Ctrl+-: step the active tab's zoom through the standard
    /// percents; the frame-end activation check applies it.
    fn adjust_zoom(&mut self, ctx: &Context, increase: bool) {
        let Some(tab) = self.session.active_tab_mut() else {
            return;
        };
        if Engine::is_internal(&tab.url) {
            return;
        }
        tab.zoom_level = crate::core::zoom_step_level(tab.zoom_level, increase);
        let percent = crate::core::zoom_percent_for_level(tab.zoom_level);
        self.save_profile_session();
        self.show_toast(ctx, format!("Zoom {percent:.0}%"), ToastKind::Info);
    }

    /// Ctrl+D: bookmark the active web tab, or remove its bookmark.
    fn toggle_bookmark_active(&mut self, ctx: &Context) {
        let Some(tab) = self.session.active_tab().cloned() else {
            return;
        };
        if tab.url.starts_with("tessera://") || tab.url.is_empty() || tab.url == "about:blank" {
            return;
        }
        if tab.private {
            self.show_toast(ctx, "Private tabs are not bookmarked.", ToastKind::Warning);
            return;
        }
        let Some(store) = &mut self.profile else {
            self.show_toast(
                ctx,
                "Bookmarks unavailable (profile database failed to open).",
                ToastKind::Warning,
            );
            return;
        };
        let exists = store
            .list_bookmarks()
            .map(|list| {
                list.iter()
                    .any(|b| crate::engine::same_url(&b.url, &tab.url))
            })
            .unwrap_or(false);
        let result = if exists {
            store.remove_bookmark(&tab.url).map(|_| false)
        } else {
            store
                .add_bookmark(&tab.url, &tab.title, now_ms())
                .map(|_| true)
        };
        match result {
            Ok(true) => self.show_toast(
                ctx,
                format!("Bookmarked \"{}\"", tab.title),
                ToastKind::Info,
            ),
            Ok(false) => self.show_toast(
                ctx,
                format!("Removed bookmark \"{}\"", tab.title),
                ToastKind::Info,
            ),
            Err(err) => {
                eprintln!("tessera: bookmark toggle failed: {err}");
                self.show_toast(ctx, "Bookmark could not be saved.", ToastKind::Warning);
            }
        }
    }

    fn paint_toast(&mut self, ctx: &Context) {
        let Some(toast) = self.toast.clone() else {
            return;
        };
        let now = self.now(ctx);
        if now >= toast.expires_at {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(150));

        let p = self.palette.clone();
        let edge = match toast.kind {
            ToastKind::Info | ToastKind::Warning => p.border_strong,
            ToastKind::Error => p.text_secondary,
        };
        let area = egui::Area::new(egui::Id::unique("tessera_toast"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-20.0, -18.0]);
        area.show(ctx, |ui| {
            egui::Frame::NONE
                .fill(p.elevated)
                .stroke(Stroke::new(1.0, edge))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    let galley = ui.painter().layout(
                        toast.message.clone(),
                        theme::font(12.5),
                        p.text_primary,
                        420.0,
                    );
                    let (text_rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
                    ui.painter().galley(text_rect.min, galley, p.text_primary);
                });
        });
    }

    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // F13: flush a debounced session save once due (~500 ms);
        // schedule a wake so an idle window still flushes.
        if crate::core::session_save_due(self.session_save_pending_since, now_ms()) {
            self.flush_pending_session_save();
        }
        if self.session_save_pending_since != 0 {
            ctx.request_repaint_after(Duration::from_millis(550));
        }
        self.run_lifecycle_policy();
        // F9: collect a pending sign-in harvest answer, if any.
        self.poll_credential_harvest(&ctx);
        // Idle windows produce no frames (ControlFlow::Wait), so the
        // lifecycle pass would never see thresholds expire. With more
        // than one tab, poll at 1 Hz so discard/auto-archive fire.
        if self.session.total_tabs() > 1 {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        self.reconcile_engine();
        if self.sync_engine_to_session() {
            ctx.request_repaint();
        }
        // While a JS dialog for the active tab is modal, its Enter/Esc
        // are consumed here and shell shortcuts stay out of the way.
        let dialog_modal = self.consume_dialog_keys(&ctx);
        if !dialog_modal {
            self.handle_shortcuts(&ctx);
        }
        self.sync_omnibox(&ctx);

        let palette = self.palette.clone();
        let metrics = self.metrics;

        // One merged title + tab bar.
        egui::Panel::top("tessera_titlebar")
            .exact_size(metrics.title_h)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(palette.bg))
            .show(ui, |ui| self.title_bar_ui(ui));

        if self.sidebar_visible {
            egui::Panel::left("tessera_sidebar")
                .resizable(false)
                .exact_size(metrics.sidebar_w)
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(palette.bg))
                .show(ui, |ui| self.sidebar_ui(ui));
        }

        egui::Panel::top("tessera_toolbar")
            .exact_size(metrics.toolbar_h)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(palette.bg))
            .show(ui, |ui| self.toolbar_ui(ui));

        // Find bar strip under the toolbar (chrome area only — see
        // find_bar_ui for why it cannot overlay the web content).
        if self.find_open {
            egui::Panel::top("tessera_findbar")
                .exact_size(38.0)
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(palette.bg))
                .show(ui, |ui| self.find_bar_ui(ui));
        }

        // Draw the content area in the root-layer remaining rect instead of a
        // CentralPanel: a CentralPanel consumes the root Ui's available rect,
        // which makes egui report every pointer position in the area as "over
        // egui" and swallow page clicks/wheel events. Leaving the root rect
        // unallocated keeps the content area free for engine input.
        let content_rect = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(content_rect, CornerRadius::ZERO, palette.bg);
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(content_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_clip_rect(content_rect);
                self.content_ui(ui);
            },
        );

        self.paint_toast(&ctx);
        self.paint_js_dialog(&ctx);
        self.paint_permission_prompt(&ctx);
        self.paint_protocol_prompt(&ctx);
        self.paint_context_menu(&ctx, content_rect);

        // Reconcile once more so UI commands from this frame (tab switches,
        // navigations, Space changes) take effect before IME/cursor sync.
        self.reconcile_engine();
        if self.sync_engine_to_session() {
            ctx.request_repaint();
        }
        // Keep the engine's adblock switch in step with the setting.
        if self.engine.adblock_enabled() != self.settings.privacy.block_ads_trackers {
            self.engine
                .set_adblock_enabled(self.settings.privacy.block_ads_trackers);
        }
        // R6: keep privacy enforcement switches in step (cheap atomics).
        self.engine
            .set_block_third_party_cookies(self.settings.privacy.block_third_party_cookies);
        self.engine
            .set_https_first(self.settings.privacy.https_first);
        self.engine
            .set_block_fingerprinting(self.settings.privacy.block_fingerprinting);
        // Keep the active browser's applied zoom in step with the tab's
        // desired level. The engine reports what it actually applied
        // (None until a browser exists), so a request racing browser
        // creation retries here instead of being silently lost.
        if self.find_open && Engine::is_internal(self.session.active_url()) {
            self.close_find_bar();
        }
        // (lifecycle thresholds are time-based; see run_lifecycle_policy)
        if let Some(tab) = self.session.active_tab() {
            let level = tab.zoom_level;
            if !Engine::is_internal(&tab.url) && self.active_zoom_applied != Some(level) {
                self.engine.set_zoom_active(level);
            }
        }
        self.sync_omnibox(&ctx);
        let window_title = self
            .session
            .active_tab()
            .map(|tab| format!("{} - Tessera", tab.title))
            .unwrap_or_else(|| "Tessera".to_owned());
        self.engine.set_window_title(&window_title);
    }
}
