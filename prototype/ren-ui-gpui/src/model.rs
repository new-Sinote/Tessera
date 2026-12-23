/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Engine-free browser UI model adapted from Ren Browser's `src/tabs.rs`, `src/session.rs`
//! and `src/memory.rs`, plus the UI-action handling in `src/browser.rs` and the address
//! helpers in `src/ui/overlays.rs` / `src/ui/sidebar.rs`.
//!
//! Servo, egui, serde and `url`-crate-specific parts are removed so the model can drive a
//! standalone GPUI prototype. Everything here is pure `std`: no I/O, no threads, no unsafe.

/// Identifier for a tab. Allocated monotonically by [`Tabs::next_tab_id`].
pub type TabId = u64;
/// Identifier for a workspace. Allocated monotonically by [`Tabs::add_workspace`].
pub type WorkspaceId = u64;

/// Role of a tab, mirroring Ren's `TabKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    /// Shown as a tile at the top of the sidebar in every workspace.
    Essential,
    /// Pinned to the top of its workspace's tab list.
    Pinned,
    /// Ordinary tab belonging to one workspace.
    Normal,
}

/// A minimal, dependency-free stand-in for `url::Url`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserUrl {
    raw: String,
}

const TRUSTED_SCHEMES: [&str; 5] = ["http", "https", "file", "about", "data"];

/// End index of the authority portion of `rest` (which is everything after `//`, or the
/// whole host-like input): the first `/`, `?` or `#`, or the end of the string.
fn authority_end(rest: &str) -> usize {
    rest.find(['/', '?', '#']).unwrap_or(rest.len())
}

/// Extract the authority from a URL tail (after `scheme://` or bare host-like input).
fn authority_part(rest: &str) -> &str {
    &rest[..authority_end(rest)]
}

/// Extract the host from an authority: strip userinfo, strip a numeric port, and keep
/// bracketed IPv6 literals intact (brackets included). Returns `None` for malformed input.
fn host_from_authority(authority: &str) -> Option<&str> {
    let authority = match authority.rsplit_once('@') {
        Some((_, host)) => host,
        None => authority,
    };
    if authority.is_empty() {
        return None;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']')?;
        let after = &rest[end + 1..];
        if !after.is_empty() {
            let port = after.strip_prefix(':')?;
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
        }
        return Some(&authority[..end + 2]);
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => {
            if host.is_empty() || host.contains(':') {
                return None;
            }
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            Some(host)
        }
        None => Some(authority),
    }
}

impl BrowserUrl {
    /// Parse user input as an absolute URL.
    ///
    /// Accepts `http://`, `https://`, `file://`, `about:` and `data:` URLs, and turns
    /// host-like input (`localhost`, `localhost:3000/path`, or a token containing a dot that
    /// neither starts nor ends with `.`) into `https://<input>`. Returns `None` for empty
    /// input, input containing whitespace, malformed schemes/ports, or non-URL text.
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
            return None;
        }

        if let Some((scheme, rest)) = trimmed.split_once(':') {
            let scheme = scheme.to_ascii_lowercase();
            if TRUSTED_SCHEMES.contains(&scheme.as_str()) {
                let normalized = format!("{scheme}:{rest}");
                let valid = match scheme.as_str() {
                    "http" | "https" => {
                        let after = rest.strip_prefix("//")?;
                        let authority = authority_part(after);
                        host_from_authority(authority).is_some()
                    }
                    "file" => rest
                        .strip_prefix("//")
                        .is_some_and(|after| !after.is_empty()),
                    "about" | "data" => !rest.is_empty(),
                    _ => false,
                };
                return valid.then_some(Self { raw: normalized });
            }
            if rest.starts_with("//") {
                // Unknown scheme with an authority (ftp://, javascript://, ...).
                return None;
            }
        }

        // Host-like input: `localhost`, `localhost:port[/path]`, or `host.with.dot[:port][/path]`.
        let authority = authority_part(trimmed);
        if authority.contains('@') {
            return None;
        }
        let host = host_from_authority(authority)?;
        if host.is_empty() || host.starts_with('.') || host.ends_with('.') {
            return None;
        }
        let is_localhost = host.eq_ignore_ascii_case("localhost");
        if !is_localhost && !host.contains('.') {
            return None;
        }
        Some(Self {
            raw: format!("https://{trimmed}"),
        })
    }

    /// Build a URL from a fixture string without validation.
    pub fn from_trusted(raw: impl Into<String>) -> Self {
        Self { raw: raw.into() }
    }

    /// The normalized URL string.
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    /// The scheme (text before the first `:`), or `""` when there is no colon.
    pub fn scheme(&self) -> &str {
        match self.raw.split_once(':') {
            Some((scheme, _)) => scheme,
            None => "",
        }
    }

    /// The host of a `scheme://authority` URL, without userinfo or port.
    ///
    /// Bracketed IPv6 hosts are returned with their brackets. Non-authority URLs
    /// (`about:`, `data:`, ...) and URLs without a host return `None`.
    pub fn host_str(&self) -> Option<&str> {
        let (scheme, rest) = self.raw.split_once(':')?;
        if scheme.is_empty() {
            return None;
        }
        let after = rest.strip_prefix("//")?;
        let host = host_from_authority(authority_part(after))?;
        (!host.is_empty()).then_some(host)
    }

    /// The path of a hierarchical URL (`/` when absent), or the remainder after the colon
    /// for non-hierarchical URLs such as `about:` and `data:`.
    pub fn path(&self) -> &str {
        let Some((_, rest)) = self.raw.split_once(':') else {
            return "";
        };
        if let Some(after) = rest.strip_prefix("//") {
            let end = authority_end(after);
            let tail = &after[end..];
            if tail.starts_with('/') {
                let path_end = tail.find(['?', '#']).unwrap_or(tail.len());
                return &tail[..path_end];
            }
            return "/";
        }
        rest
    }
}

/// How Zen shows an address in the sidebar: the host without `www.`, plus the path when it
/// is more than `/`. Mirrors `sidebar::display_url` in Ren.
pub fn display_url(url: &BrowserUrl) -> String {
    match (url.scheme(), url.host_str()) {
        ("http" | "https", Some(host)) => {
            let host = host.trim_start_matches("www.");
            let path = url.path();
            if path.len() > 1 {
                format!("{host}{path}")
            } else {
                host.to_owned()
            }
        }
        _ => url.as_str().to_owned(),
    }
}

/// Host-only label for the sidebar pill (Tessera shows the host, not the
/// path). Non-hierarchical URLs fall back to [`display_url`].
pub fn host_label(url: &BrowserUrl) -> String {
    match (url.scheme(), url.host_str()) {
        ("http" | "https", Some(host)) => host.trim_start_matches("www.").to_owned(),
        _ => display_url(url),
    }
}

/// A short title for a URL that has not reported one yet. Mirrors `tabs::display_title`.
pub fn display_title(url: &BrowserUrl) -> String {
    match url.host_str() {
        Some(host) => host.trim_start_matches("www.").to_owned(),
        None => url.as_str().chars().take(60).collect(),
    }
}

/// Whether command-bar input looks like an address rather than a search. Exact port of
/// Ren's `overlays::looks_like_url`.
pub fn looks_like_url(text: &str) -> bool {
    let text = text.trim();
    if text.contains(' ') {
        return false;
    }
    text.contains("://")
        || text.starts_with("localhost")
        || text.starts_with("about:")
        || text.starts_with("file:")
        || (text.contains('.') && !text.ends_with('.') && !text.starts_with('.'))
}

/// Percent-encode every byte that is not an ASCII letter or digit, using uppercase hex.
///
/// This matches `percent_encoding::NON_ALPHANUMERIC`, which encodes every non-alphanumeric
/// ASCII byte (including `-`, `.`, `_` and `~`) and every non-ASCII UTF-8 byte.
pub fn percent_encode(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
    out
}

/// Fill a search-engine template's `%s` placeholder with a percent-encoded query.
pub fn search_url(template: &str, query: &str) -> String {
    template.replace("%s", &percent_encode(query))
}

/// Resolve command-bar input into a URL string: an address when it parses as one,
/// otherwise a search using `search_url_template`. Mirrors Ren's `resolve_input`.
///
/// Returns `None` for empty input, or when the input is not URL-like and the template has
/// no `%s` placeholder.
pub fn resolve_input(text: &str, search_url_template: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(url) = BrowserUrl::parse(trimmed) {
        return Some(url.as_str().to_owned());
    }
    if !search_url_template.contains("%s") {
        return None;
    }
    Some(search_url(search_url_template, trimmed))
}

/// Search engines offered in Ren's settings panel, in the same order.
pub const SEARCH_ENGINES: &[(&str, &str)] = &[
    ("DuckDuckGo", "https://duckduckgo.com/?q=%s"),
    ("Google", "https://www.google.com/search?q=%s"),
    ("Bing", "https://www.bing.com/search?q=%s"),
    ("Brave Search", "https://search.brave.com/search?q=%s"),
    ("Startpage", "https://www.startpage.com/do/search?q=%s"),
    ("Ecosia", "https://www.ecosia.org/search?q=%s"),
];

/// Format a byte count for the UI: megabytes below 1024 MB, gigabytes above. Mirrors
/// `memory::format_bytes`.
pub fn format_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{mb:.0} MB")
    }
}

/// Persistent browser settings, mirroring Ren's `session::Settings`.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Unload background tabs that have not been viewed for this many minutes (0 = never).
    pub unload_after_minutes: u32,
    /// Unload all background tabs when system memory use goes above this percentage.
    pub low_memory_percent: u32,
    /// Hide the sidebar until the pointer reaches the left edge (Zen's compact mode).
    pub compact_mode: bool,
    pub search_url: String,
    pub home_url: String,
    /// Show the browser's own memory use in the sidebar footer.
    pub show_memory: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            unload_after_minutes: 10,
            low_memory_percent: 85,
            compact_mode: false,
            search_url: "https://duckduckgo.com/?q=%s".to_owned(),
            home_url: "https://duckduckgo.com/".to_owned(),
            show_memory: true,
        }
    }
}

impl Settings {
    /// Name of the [`SEARCH_ENGINES`] entry matching `search_url`, or `"Custom"`.
    pub fn search_engine_name(&self) -> &str {
        SEARCH_ENGINES
            .iter()
            .find(|(_, url)| *url == self.search_url.as_str())
            .map(|(name, _)| *name)
            .unwrap_or("Custom")
    }
}

/// Icons available to workspaces, in the picker order used by Ren.
pub const WORKSPACE_ICONS: [&str; 12] =
    ["⌂", "★", "✦", "☕", "♫", "✎", "⚑", "☀", "☾", "♥", "◆", "●"];

/// Icons cycled through by "add workspace" in Ren's `UiAction::AddWorkspace`.
pub const NEW_WORKSPACE_ICONS: [&str; 6] = ["★", "✦", "☕", "♫", "✎", "⚑"];

/// A named workspace (Space) with its own tab list and accent hue.
#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    /// A single character or emoji shown in the workspace switcher.
    pub icon: String,
    /// Hue (0-360) for this workspace's background gradient and accents.
    pub hue: f32,
    /// The active tab of this workspace, when one has been chosen.
    pub active_tab: Option<TabId>,
}

/// A single tab. Engine-specific fields (webview, favicon, load status, cursor, zoom) are
/// replaced by plain flags for the prototype.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: TabId,
    /// `None` for Essentials, which belong to every workspace.
    pub workspace: Option<WorkspaceId>,
    pub kind: TabKind,
    pub url: BrowserUrl,
    pub title: String,
    /// Whether the tab currently has a loaded page (Ren's `webview.is_some()`).
    pub loaded: bool,
    /// Whether a loaded tab is still loading. Only meaningful while `loaded` is true.
    pub loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// Logical timestamp of the last activation (larger is more recent).
    pub last_active: u64,
    pub status_text: Option<String>,
    /// Requests blocked on the current page, for the URL-bar badge.
    pub blocked_requests: u32,
    pub crashed: Option<String>,
}

impl Tab {
    /// Create an unloaded tab. Its title defaults to [`display_title`].
    pub fn new(id: TabId, workspace: Option<WorkspaceId>, kind: TabKind, url: BrowserUrl) -> Self {
        let title = display_title(&url);
        Self {
            id,
            workspace,
            kind,
            url,
            title,
            loaded: false,
            loading: false,
            can_go_back: false,
            can_go_forward: false,
            last_active: 0,
            status_text: None,
            blocked_requests: 0,
            crashed: None,
        }
    }

    /// Whether the tab has a loaded page.
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// Whether the tab has a loaded page that is still loading.
    pub fn is_loading(&self) -> bool {
        self.loaded && self.loading
    }

    /// Builder: set the loaded flag. Clearing it also clears runtime-only state
    /// (`loading`, `status_text`, `crashed`).
    #[must_use]
    pub fn loaded(mut self, loaded: bool) -> Self {
        self.loaded = loaded;
        if !loaded {
            self.loading = false;
            self.status_text = None;
            self.crashed = None;
        }
        self
    }

    /// Builder: override the tab title.
    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Builder: set the blocked-request badge count.
    #[must_use]
    pub fn blocked(mut self, count: u32) -> Self {
        self.blocked_requests = count;
        self
    }

    /// Builder: mark the tab as crashed with a reason.
    #[must_use]
    pub fn crashed(mut self, reason: impl Into<String>) -> Self {
        self.crashed = Some(reason.into());
        self
    }

    /// Builder: set the loading flag.
    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }
}

/// Tabs and workspaces, Zen style: global Essentials, plus per-workspace pinned and normal
/// tabs. A standalone port of Ren's `Tabs` with engine actions modelled as state changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Tabs {
    /// All tabs, in display order.
    pub tabs: Vec<Tab>,
    pub workspaces: Vec<Workspace>,
    pub active_workspace: WorkspaceId,
    next_tab_id: TabId,
    next_workspace_id: WorkspaceId,
    /// Logical clock advanced by each activation and stored in `Tab::last_active`.
    clock: u64,
}

impl Default for Tabs {
    fn default() -> Self {
        Self::new()
    }
}

impl Tabs {
    /// Create the default state with one active workspace, "Home" (`⌂`, hue 258.0).
    pub fn new() -> Self {
        let mut tabs = Self {
            tabs: Vec::new(),
            workspaces: Vec::new(),
            active_workspace: 1,
            next_tab_id: 1,
            next_workspace_id: 1,
            clock: 0,
        };
        let id = tabs.add_workspace("Home", "⌂", 258.0);
        tabs.active_workspace = id;
        tabs
    }

    /// Allocate a new workspace and append it to the list.
    pub fn add_workspace(&mut self, name: &str, icon: &str, hue: f32) -> WorkspaceId {
        let id = self.next_workspace_id;
        self.next_workspace_id = id.saturating_add(1);
        self.workspaces.push(Workspace {
            id,
            name: name.to_owned(),
            icon: icon.to_owned(),
            hue,
            active_tab: None,
        });
        id
    }

    /// Restore a workspace from a saved session, keeping its id.
    pub fn restore_workspace(&mut self, workspace: Workspace) {
        self.next_workspace_id = self.next_workspace_id.max(workspace.id.saturating_add(1));
        self.workspaces.push(workspace);
    }

    /// Find a workspace by id.
    pub fn workspace(&self, id: WorkspaceId) -> Option<&Workspace> {
        self.workspaces.iter().find(|w| w.id == id)
    }

    /// Find a workspace by id for mutation.
    pub fn workspace_mut(&mut self, id: WorkspaceId) -> Option<&mut Workspace> {
        self.workspaces.iter_mut().find(|w| w.id == id)
    }

    /// The active workspace, falling back to the first one. `None` only when empty.
    pub fn current_workspace(&self) -> Option<&Workspace> {
        self.workspace(self.active_workspace)
            .or_else(|| self.workspaces.first())
    }

    /// Mutable access to the active workspace, falling back to the first one.
    pub fn current_workspace_mut(&mut self) -> Option<&mut Workspace> {
        let id = self
            .workspace(self.active_workspace)
            .map(|w| w.id)
            .or_else(|| self.workspaces.first().map(|w| w.id))?;
        self.workspace_mut(id)
    }

    /// Allocate the next tab id.
    pub fn next_tab_id(&mut self) -> TabId {
        let id = self.next_tab_id;
        self.next_tab_id = id.saturating_add(1);
        id
    }

    /// Find a tab by id.
    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    /// Find a tab by id for mutation.
    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    /// Position of a tab in `tabs`.
    pub fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    /// The active tab of the current workspace, if it is still visible there.
    pub fn active_id(&self) -> Option<TabId> {
        let id = self.current_workspace()?.active_tab?;
        let tab = self.get(id)?;
        self.is_visible_in_current(tab).then_some(id)
    }

    /// The active tab of the current workspace.
    pub fn active(&self) -> Option<&Tab> {
        self.active_id().and_then(|id| self.get(id))
    }

    /// The active tab of the current workspace for mutation.
    pub fn active_mut(&mut self) -> Option<&mut Tab> {
        let id = self.active_id()?;
        self.get_mut(id)
    }

    /// Whether a tab is shown in the current workspace (Essentials are global).
    pub fn is_visible_in_current(&self, tab: &Tab) -> bool {
        tab.kind == TabKind::Essential || tab.workspace == Some(self.active_workspace)
    }

    /// All Essentials, in tab order.
    pub fn essentials(&self) -> impl Iterator<Item = &Tab> {
        self.tabs
            .iter()
            .filter(|tab| tab.kind == TabKind::Essential)
    }

    /// Pinned tabs, then normal tabs, of the current workspace, preserving vec order.
    pub fn workspace_tabs(&self) -> impl Iterator<Item = &Tab> {
        let workspace = self.active_workspace;
        let pinned = self
            .tabs
            .iter()
            .filter(move |tab| tab.kind == TabKind::Pinned && tab.workspace == Some(workspace));
        let normal = self
            .tabs
            .iter()
            .filter(move |tab| tab.kind == TabKind::Normal && tab.workspace == Some(workspace));
        pinned.chain(normal)
    }

    /// The tab order used for keyboard switching (Ctrl+Tab, Ctrl+1..9).
    pub fn switch_order(&self) -> Vec<TabId> {
        self.essentials()
            .chain(self.workspace_tabs())
            .map(|tab| tab.id)
            .collect()
    }

    /// Insert a tab. It goes right after `after` when that tab has the same kind and
    /// workspace; otherwise at the end. Exact port of Ren's `Tabs::insert`.
    pub fn insert(&mut self, tab: Tab, after: Option<TabId>) -> TabId {
        let id = tab.id;
        let position = after
            .and_then(|after| self.index_of(after))
            .filter(|index| {
                let other = &self.tabs[*index];
                other.kind == tab.kind && other.workspace == tab.workspace
            })
            .map(|index| index + 1)
            .unwrap_or(self.tabs.len());
        self.tabs.insert(position, tab);
        id
    }

    /// Remove a tab by id.
    pub fn remove(&mut self, id: TabId) -> Option<Tab> {
        let index = self.index_of(id)?;
        Some(self.tabs.remove(index))
    }

    /// Move `id` so it is displayed just before `before` (or last when `before` is `None`).
    /// Exact port of Ren's `Tabs::move_before`.
    pub fn move_before(&mut self, id: TabId, before: Option<TabId>) {
        let Some(tab) = self.remove(id) else {
            return;
        };
        let position = before
            .and_then(|before| self.index_of(before))
            .unwrap_or(self.tabs.len());
        self.tabs.insert(position, tab);
    }

    /// The tab to activate after `closing` is closed: its neighbour in the switch order,
    /// preferring the following tab, then the preceding one.
    pub fn neighbour_of(&self, closing: TabId) -> Option<TabId> {
        let order = self.switch_order();
        let index = order.iter().position(|id| *id == closing)?;
        order
            .get(index + 1)
            .or_else(|| index.checked_sub(1).and_then(|i| order.get(i)))
            .copied()
            .filter(|id| *id != closing)
    }

    fn activate_at_clock(&mut self, id: TabId, now: u64) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        // Ren switches to the tab's workspace instead of rejecting hidden
        // tabs; Essentials (workspace `None`) are visible everywhere.
        let workspace = match self.tabs[index].workspace {
            Some(ws_id) => {
                if self.workspace(ws_id).is_none() {
                    return false;
                }
                ws_id
            }
            None => self.active_workspace,
        };
        self.active_workspace = workspace;
        if !self.is_visible_in_current(&self.tabs[index]) {
            return false;
        }
        let was_loaded = self.tabs[index].loaded;
        self.tabs[index].last_active = now;
        if !was_loaded {
            self.tabs[index].loaded = true;
            self.tabs[index].crashed = None;
        }
        if let Some(ws) = self.workspace_mut(workspace) {
            ws.active_tab = Some(id);
        }
        true
    }

    /// Activate a tab, switching workspace first when the tab lives in
    /// another workspace (Ren's behavior), advancing the logical
    /// activation clock. An unloaded tab becomes loaded and loses any crash
    /// state, like Ren recreating a discarded tab's webview. Returns `false`
    /// for unknown tabs or tabs whose workspace no longer exists.
    pub fn activate(&mut self, id: TabId) -> bool {
        let next = self.clock.saturating_add(1);
        if self.activate_at_clock(id, next) {
            self.clock = next;
            true
        } else {
            false
        }
    }

    /// Like [`Tabs::activate`], but records an explicit logical timestamp in
    /// `Tab::last_active` instead of advancing the internal clock by one.
    pub fn activate_at(&mut self, id: TabId, now: u64) -> bool {
        if self.activate_at_clock(id, now) {
            self.clock = self.clock.max(now);
            true
        } else {
            false
        }
    }

    /// Activate the workspace's remembered active tab, or else its first workspace tab.
    pub fn activate_first_in_workspace(&mut self) -> Option<TabId> {
        let target = self
            .active_id()
            .or_else(|| self.workspace_tabs().next().map(|tab| tab.id))?;
        self.activate(target).then_some(target)
    }

    /// Close a tab. When it was active, activates its neighbour. Returns the removed tab.
    /// Mirrors Ren's `Browser::close_tab`.
    pub fn close_tab(&mut self, id: TabId) -> Option<Tab> {
        let was_active = self.active_id() == Some(id);
        let next = self.neighbour_of(id);
        let tab = self.remove(id)?;
        for workspace in &mut self.workspaces {
            if workspace.active_tab == Some(id) {
                workspace.active_tab = None;
            }
        }
        let next = if was_active { next } else { None };
        if let Some(next) = next {
            let _ = self.activate(next);
        }
        Some(tab)
    }

    /// Open a new loaded tab in the current workspace (or as a global Essential) and
    /// activate it. `after` positions the tab just after an existing one of the same kind
    /// and workspace.
    pub fn open_tab(&mut self, url: BrowserUrl, kind: TabKind, after: Option<TabId>) -> TabId {
        let id = self.next_tab_id();
        let workspace = if kind == TabKind::Essential {
            None
        } else {
            Some(self.active_workspace)
        };
        let mut tab = Tab::new(id, workspace, kind, url);
        tab.loaded = true;
        self.insert(tab, after);
        let _ = self.activate(id);
        id
    }

    /// Duplicate a tab's URL right after it. An Essential is duplicated as a Normal tab in
    /// the current workspace, like Ren.
    pub fn duplicate_tab(&mut self, id: TabId) -> Option<TabId> {
        let tab = self.get(id)?;
        let url = tab.url.clone();
        let kind = if tab.kind == TabKind::Essential {
            TabKind::Normal
        } else {
            tab.kind
        };
        Some(self.open_tab(url, kind, Some(id)))
    }

    /// Close every other Normal tab in the current workspace. Returns the ids actually
    /// closed, in the order they were closed.
    pub fn close_other_tabs(&mut self, keep_id: TabId) -> Vec<TabId> {
        let others: Vec<TabId> = self
            .workspace_tabs()
            .filter(|tab| tab.id != keep_id && tab.kind == TabKind::Normal)
            .map(|tab| tab.id)
            .collect();
        let mut closed = Vec::new();
        for other in others {
            if self.close_tab(other).is_some() {
                closed.push(other);
            }
        }
        closed
    }

    /// Reload a tab: clear its crash state, and load it if it is the active unloaded tab.
    pub fn reload_tab(&mut self, id: TabId) -> bool {
        let is_active = self.active_id() == Some(id);
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        tab.crashed = None;
        if is_active && !tab.loaded {
            tab.loaded = true;
        }
        true
    }

    /// Drop a loaded tab's page to free memory; it reloads when activated. Returns whether
    /// anything changed.
    pub fn unload_tab(&mut self, id: TabId) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        if !tab.loaded {
            return false;
        }
        tab.loaded = false;
        tab.loading = false;
        tab.status_text = None;
        tab.blocked_requests = 0;
        true
    }

    /// Navigate a tab to a new URL. Resets per-page blocked count and crash state; loads
    /// the tab immediately when it is the active one.
    pub fn navigate_tab(&mut self, id: TabId, url: BrowserUrl) -> bool {
        let is_active = self.active_id() == Some(id);
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        tab.title = display_title(&url);
        tab.url = url;
        tab.blocked_requests = 0;
        tab.crashed = None;
        if is_active {
            tab.loaded = true;
        }
        true
    }

    /// Change a tab's kind using Ren's `UiAction::SetTabKind` semantics: Essentials lose
    /// their workspace, other kinds keep their workspace or join the current one, and the
    /// tab moves to the end of the display list.
    pub fn set_tab_kind(&mut self, id: TabId, kind: TabKind) -> bool {
        let workspace = self.active_workspace;
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        tab.kind = kind;
        tab.workspace = if kind == TabKind::Essential {
            None
        } else {
            Some(tab.workspace.unwrap_or(workspace))
        };
        self.move_before(id, None);
        true
    }

    /// Move a tab to another workspace. The target must exist. If the tab was active in
    /// the current workspace, its neighbour is activated instead; if the target workspace
    /// had no active tab, this tab becomes its active tab. The active workspace is not
    /// changed. Mirrors Ren's `UiAction::MoveTabToWorkspace`.
    pub fn move_tab_to_workspace(&mut self, id: TabId, workspace: WorkspaceId) -> bool {
        if self.workspace(workspace).is_none() || self.get(id).is_none() {
            return false;
        }
        let was_active = self.active_id() == Some(id);
        let next = if was_active {
            self.neighbour_of(id)
        } else {
            None
        };
        if let Some(tab) = self.get_mut(id) {
            tab.workspace = Some(workspace);
        }
        match self.workspace_mut(workspace) {
            Some(ws) if ws.active_tab.is_none() => ws.active_tab = Some(id),
            _ => {}
        }
        if let Some(next) = next {
            let _ = self.activate(next);
        }
        true
    }

    /// Switch the active workspace and activate its remembered active tab, or its first
    /// workspace tab. Returns `false` for an unknown workspace id.
    pub fn switch_workspace(&mut self, id: WorkspaceId) -> bool {
        if self.workspace(id).is_none() {
            return false;
        }
        self.active_workspace = id;
        let target = self
            .active_id()
            .or_else(|| self.workspace_tabs().next().map(|tab| tab.id));
        if let Some(tab) = target {
            let _ = self.activate(tab);
        }
        true
    }

    /// Add a workspace using Ren's `UiAction::AddWorkspace` naming, icon cycling and hue
    /// formula, switch to it, and return its id.
    pub fn add_workspace_default(&mut self) -> WorkspaceId {
        let n = self.workspaces.len();
        let hue = (258.0 + 67.0 * n as f32) % 360.0;
        let name = format!("Space {}", n + 1);
        let icon = NEW_WORKSPACE_ICONS[n % NEW_WORKSPACE_ICONS.len()];
        let id = self.add_workspace(&name, icon, hue);
        let _ = self.switch_workspace(id);
        id
    }

    /// Delete a workspace with its tabs. Refuses when it is the only workspace or does not
    /// exist. Switching to a fallback happens before its tabs are closed, like Ren.
    pub fn delete_workspace(&mut self, id: WorkspaceId) -> bool {
        if self.workspaces.len() <= 1 || self.workspace(id).is_none() {
            return false;
        }
        let Some(fallback) = self.workspaces.iter().find(|w| w.id != id).map(|w| w.id) else {
            return false;
        };
        if self.active_workspace == id {
            let _ = self.switch_workspace(fallback);
        }
        let doomed: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|tab| tab.workspace == Some(id))
            .map(|tab| tab.id)
            .collect();
        for tab in doomed {
            let _ = self.close_tab(tab);
        }
        self.workspaces.retain(|w| w.id != id);
        true
    }

    /// Rename a workspace. Returns whether it exists.
    pub fn rename_workspace(&mut self, id: WorkspaceId, name: impl Into<String>) -> bool {
        let Some(workspace) = self.workspace_mut(id) else {
            return false;
        };
        workspace.name = name.into();
        true
    }

    /// Set a workspace's icon. Returns whether it exists.
    pub fn set_workspace_icon(&mut self, id: WorkspaceId, icon: String) -> bool {
        let Some(workspace) = self.workspace_mut(id) else {
            return false;
        };
        workspace.icon = icon;
        true
    }

    /// Set a workspace's accent hue. Returns whether it exists.
    pub fn set_workspace_hue(&mut self, id: WorkspaceId, hue: f32) -> bool {
        let Some(workspace) = self.workspace_mut(id) else {
            return false;
        };
        workspace.hue = hue;
        true
    }

    /// Number of tabs that currently have a loaded page.
    pub fn loaded_count(&self) -> usize {
        self.tabs.iter().filter(|tab| tab.is_loaded()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(raw: &str) -> BrowserUrl {
        match BrowserUrl::parse(raw) {
            Some(url) => url,
            None => panic!("expected {raw:?} to parse as a URL"),
        }
    }

    fn ids(tabs: &Tabs) -> Vec<TabId> {
        tabs.tabs.iter().map(|tab| tab.id).collect()
    }

    #[test]
    fn browser_url_parse_absolute_and_host_like() {
        let http = url("http://example.com/a");
        assert_eq!(http.as_str(), "http://example.com/a");
        let https = url("https://example.com/a?b=1#c");
        assert_eq!(https.as_str(), "https://example.com/a?b=1#c");
        assert_eq!(url("  example.com/a  ").as_str(), "https://example.com/a");
        assert_eq!(url("localhost").as_str(), "https://localhost");
        assert_eq!(url("localhost:3000/x").as_str(), "https://localhost:3000/x");
        assert_eq!(url("www.example.com").as_str(), "https://www.example.com");
        assert_eq!(
            url("sub.example.co.uk:8080").as_str(),
            "https://sub.example.co.uk:8080"
        );
    }

    #[test]
    fn browser_url_parse_normalizes_scheme_case() {
        let upper = url("HTTPS://Example.com/Path");
        assert_eq!(upper.as_str(), "https://Example.com/Path");
        assert_eq!(upper.scheme(), "https");
        assert_eq!(url("HTTP://example.com").as_str(), "http://example.com");
        assert_eq!(url("About:Blank").as_str(), "about:Blank");
    }

    #[test]
    fn browser_url_parse_rejects_invalid_input() {
        for bad in [
            "",
            "   ",
            "two words",
            "example.com/a b",
            "foo",
            "https://",
            "http:///path",
            "http://:80/",
            "http://example.com:abc/",
            ".example.com",
            "example.com.",
            "ftp://example.com",
            "javascript:alert(1)",
            "mailto:a@b.com",
            "about:",
            "data:",
            "file://",
        ] {
            assert!(
                BrowserUrl::parse(bad).is_none(),
                "expected {bad:?} to be rejected"
            );
        }
    }

    #[test]
    fn browser_url_accepts_file_about_and_data() {
        let file = url("file:///C:/Users/me/index.html");
        assert_eq!(file.scheme(), "file");
        assert_eq!(file.host_str(), None);
        assert_eq!(file.path(), "/C:/Users/me/index.html");

        let about = url("about:blank");
        assert_eq!(about.scheme(), "about");
        assert_eq!(about.host_str(), None);
        assert_eq!(about.path(), "blank");

        let data = url("data:text/plain,hi");
        assert_eq!(data.scheme(), "data");
        assert_eq!(data.host_str(), None);
        assert_eq!(data.path(), "text/plain,hi");
    }

    #[test]
    fn browser_url_from_trusted_skips_validation() {
        let raw = BrowserUrl::from_trusted("not a real url");
        assert_eq!(raw.as_str(), "not a real url");
        assert_eq!(raw.scheme(), "");
        assert_eq!(raw.host_str(), None);
        assert_eq!(raw.path(), "");
    }

    #[test]
    fn browser_url_scheme_host_and_path() {
        let u = url("https://www.example.com:8443/a/b?x=1#frag");
        assert_eq!(u.scheme(), "https");
        assert_eq!(u.host_str(), Some("www.example.com"));
        assert_eq!(u.path(), "/a/b");
        assert_eq!(url("http://example.com").path(), "/");
        assert_eq!(url("http://example.com/").path(), "/");
    }

    #[test]
    fn browser_url_host_handles_userinfo_port_and_ipv6() {
        let userinfo = url("https://user:pass@example.com:8080/x");
        assert_eq!(userinfo.host_str(), Some("example.com"));
        assert_eq!(userinfo.path(), "/x");

        let ipv6 = url("https://[::1]:8443/a");
        assert_eq!(ipv6.host_str(), Some("[::1]"));
        assert_eq!(ipv6.path(), "/a");
        assert_eq!(display_url(&ipv6), "[::1]/a");

        let ipv6_plain = url("http://[2001:db8::1]/");
        assert_eq!(ipv6_plain.host_str(), Some("[2001:db8::1]"));

        assert!(BrowserUrl::parse("http://[::1").is_none());
        assert!(BrowserUrl::parse("http://[::1]:abc/").is_none());
    }

    #[test]
    fn browser_url_path_edge_cases() {
        assert_eq!(url("https://example.com?x=1").path(), "/");
        assert_eq!(url("https://example.com#frag").path(), "/");
        assert_eq!(url("https://example.com/a?x#y").path(), "/a");
        assert_eq!(url("https://example.com/a/b/").path(), "/a/b/");
        let bare = BrowserUrl::from_trusted("plain");
        assert_eq!(bare.path(), "");
    }

    #[test]
    fn display_url_trims_www_and_short_path() {
        assert_eq!(display_url(&url("https://www.example.com")), "example.com");
        assert_eq!(display_url(&url("https://www.example.com/")), "example.com");
        assert_eq!(
            display_url(&url("https://www.example.com/docs/page?q=1")),
            "example.com/docs/page"
        );
        assert_eq!(display_url(&url("http://example.com/x")), "example.com/x");
        assert_eq!(display_url(&url("about:blank")), "about:blank");
        assert_eq!(display_url(&url("file:///C:/a.html")), "file:///C:/a.html");
        assert_eq!(display_url(&BrowserUrl::from_trusted("raw")), "raw");
    }

    #[test]
    fn host_label_is_host_only_for_hierarchical_urls() {
        assert_eq!(
            host_label(&url("https://www.example.com/docs/page?q=1")),
            "example.com"
        );
        assert_eq!(
            host_label(&url("http://sub.example.com/x")),
            "sub.example.com"
        );
        assert_eq!(host_label(&url("about:blank")), "about:blank");
        assert_eq!(host_label(&BrowserUrl::from_trusted("raw")), "raw");
    }

    #[test]
    fn display_title_uses_host_or_truncates_raw() {
        assert_eq!(
            display_title(&url("https://www.example.com/path")),
            "example.com"
        );
        assert_eq!(
            display_title(&url("https://sub.example.com")),
            "sub.example.com"
        );
        assert_eq!(display_title(&url("about:blank")), "about:blank");
        let long = format!("{}:{}", "a".repeat(55), "b".repeat(20));
        let raw = BrowserUrl::from_trusted(long);
        assert_eq!(display_title(&raw).chars().count(), 60);
        let tab = Tab::new(
            1,
            None,
            TabKind::Normal,
            url("https://www.example.com/path"),
        );
        assert_eq!(tab.title, "example.com");
    }

    #[test]
    fn looks_like_url_matches_ren_rules() {
        for yes in [
            "example.com",
            "  example.com  ",
            "https://foo",
            "localhost:3000",
            "about:blank",
            "file:///C:/x",
            "a.b/c",
        ] {
            assert!(looks_like_url(yes), "expected {yes:?} to look like a URL");
        }
        for no in [
            "hello world",
            "hello world.com",
            "hello",
            ".example.com",
            "example.com.",
            "",
            "   ",
        ] {
            assert!(
                !looks_like_url(no),
                "expected {no:?} not to look like a URL"
            );
        }
    }

    #[test]
    fn percent_encode_encodes_non_alphanumeric_bytes() {
        assert_eq!(percent_encode("abcXYZ019"), "abcXYZ019");
        assert_eq!(percent_encode("a b&c=d/e"), "a%20b%26c%3Dd%2Fe");
        assert_eq!(percent_encode("Straße"), "Stra%C3%9Fe");
        assert_eq!(percent_encode("-._~"), "%2D%2E%5F%7E");
        assert_eq!(percent_encode("é"), "%C3%A9");
        assert_eq!(percent_encode(""), "");
    }

    #[test]
    fn search_url_fills_placeholder() {
        assert_eq!(
            search_url("https://duckduckgo.com/?q=%s", "rust lang"),
            "https://duckduckgo.com/?q=rust%20lang"
        );
        assert_eq!(
            search_url("https://example.com/?q=%s&a=%s", "x"),
            "https://example.com/?q=x&a=x"
        );
        assert_eq!(
            search_url("https://example.com/", "ignored"),
            "https://example.com/"
        );
        assert_eq!(
            SEARCH_ENGINES[0],
            ("DuckDuckGo", "https://duckduckgo.com/?q=%s")
        );
        assert_eq!(SEARCH_ENGINES.len(), 6);
        assert_eq!(SEARCH_ENGINES[5].0, "Ecosia");
    }

    #[test]
    fn resolve_input_chooses_address_or_search() {
        let ddg = "https://duckduckgo.com/?q=%s";
        assert_eq!(
            resolve_input("  example.com/a ", ddg).as_deref(),
            Some("https://example.com/a")
        );
        assert_eq!(
            resolve_input("http://example.com/x", ddg).as_deref(),
            Some("http://example.com/x")
        );
        assert_eq!(
            resolve_input("localhost:3000", ddg).as_deref(),
            Some("https://localhost:3000")
        );
        assert_eq!(
            resolve_input("rust browser", ddg).as_deref(),
            Some("https://duckduckgo.com/?q=rust%20browser")
        );
        assert_eq!(resolve_input("   ", ddg), None);
    }

    #[test]
    fn resolve_input_handles_about_data_and_missing_placeholder() {
        let ddg = "https://duckduckgo.com/?q=%s";
        assert_eq!(
            resolve_input("about:blank", ddg).as_deref(),
            Some("about:blank")
        );
        assert_eq!(
            resolve_input("data:text/plain,hi", ddg).as_deref(),
            Some("data:text/plain,hi")
        );
        assert_eq!(resolve_input("rust browser", "https://example.com/"), None);
        assert_eq!(
            resolve_input("rust browser", "https://example.com/?q=%s").as_deref(),
            Some("https://example.com/?q=rust%20browser")
        );
    }

    #[test]
    fn format_bytes_switches_from_mb_to_gb() {
        assert_eq!(format_bytes(0), "0 MB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5 MB");
        assert_eq!(format_bytes(182 * 1024 * 1024), "182 MB");
        assert_eq!(format_bytes(1023 * 1024 * 1024), "1023 MB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1.0 GB");
        assert_eq!(format_bytes(1536 * 1024 * 1024), "1.5 GB");
    }

    #[test]
    fn settings_defaults_match_ren() {
        let settings = Settings::default();
        assert_eq!(settings.unload_after_minutes, 10);
        assert_eq!(settings.low_memory_percent, 85);
        assert!(!settings.compact_mode);
        assert_eq!(settings.search_url, "https://duckduckgo.com/?q=%s");
        assert_eq!(settings.home_url, "https://duckduckgo.com/");
        assert!(settings.show_memory);
    }

    #[test]
    fn settings_search_engine_name_known_and_custom() {
        let defaults = Settings::default();
        assert_eq!(defaults.search_engine_name(), "DuckDuckGo");
        let google = Settings {
            search_url: "https://www.google.com/search?q=%s".to_owned(),
            ..Settings::default()
        };
        assert_eq!(google.search_engine_name(), "Google");
        let brave = Settings {
            search_url: "https://search.brave.com/search?q=%s".to_owned(),
            ..Settings::default()
        };
        assert_eq!(brave.search_engine_name(), "Brave Search");
        let custom = Settings {
            search_url: "https://search.example/?q=%s".to_owned(),
            ..Settings::default()
        };
        assert_eq!(custom.search_engine_name(), "Custom");
    }

    #[test]
    fn tabs_new_creates_active_home_workspace() {
        let tabs = Tabs::new();
        assert_eq!(tabs.tabs.len(), 0);
        assert_eq!(tabs.workspaces.len(), 1);
        assert_eq!(tabs.active_workspace, 1);
        let Some(home) = tabs.current_workspace() else {
            panic!("expected a current workspace");
        };
        assert_eq!(home.id, tabs.active_workspace);
        assert_eq!(home.name, "Home");
        assert_eq!(home.icon, "⌂");
        assert_eq!(home.hue, 258.0);
        assert_eq!(home.active_tab, None);
        assert_eq!(tabs.active_id(), None);
        assert_eq!(tabs.active(), None);
    }

    #[test]
    fn default_tabs_equals_new() {
        assert_eq!(Tabs::default(), Tabs::new());
    }

    #[test]
    fn add_and_restore_workspace() {
        let mut tabs = Tabs::new();
        let work = tabs.add_workspace("Work", "★", 10.0);
        assert_eq!(work, 2);
        let Some(ws) = tabs.workspace(work) else {
            panic!("work workspace missing");
        };
        assert_eq!(ws.name, "Work");
        assert_eq!(ws.icon, "★");
        assert!((ws.hue - 10.0).abs() < 1e-4, "hue was {}", ws.hue);

        let Some(ws) = tabs.workspace_mut(work) else {
            panic!("work workspace missing");
        };
        ws.active_tab = Some(5);

        tabs.workspaces.clear();
        tabs.restore_workspace(Workspace {
            id: 5,
            name: "Saved".to_owned(),
            icon: "☕".to_owned(),
            hue: 40.0,
            active_tab: Some(7),
        });
        tabs.restore_workspace(Workspace {
            id: 9,
            name: "Later".to_owned(),
            icon: "✦".to_owned(),
            hue: 50.0,
            active_tab: None,
        });
        let next = tabs.add_workspace("New", "★", 60.0);
        assert_eq!(next, 10);
        let all: Vec<WorkspaceId> = tabs.workspaces.iter().map(|w| w.id).collect();
        assert_eq!(all, vec![5, 9, 10]);
        assert_eq!(tabs.workspace(9).map(|w| w.name.as_str()), Some("Later"));
    }

    #[test]
    fn insert_after_matching_tab_else_end() {
        let mut tabs = Tabs::new();
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        let c = tabs.open_tab(url("c.com"), TabKind::Normal, Some(a));
        assert_eq!(ids(&tabs), vec![a, c, b]);

        let p = tabs.open_tab(url("p.com"), TabKind::Pinned, None);
        assert_eq!(ids(&tabs), vec![a, c, b, p]);
        let d = tabs.open_tab(url("d.com"), TabKind::Normal, Some(p));
        assert_eq!(ids(&tabs), vec![a, c, b, p, d]);

        let manual_id = tabs.next_tab_id();
        let manual = Tab::new(
            manual_id,
            Some(tabs.active_workspace),
            TabKind::Normal,
            url("m.com"),
        );
        let inserted = tabs.insert(manual, Some(c));
        assert_eq!(inserted, manual_id);
        assert_eq!(ids(&tabs), vec![a, c, manual_id, b, p, d]);
    }

    #[test]
    fn activate_sets_active_clock_and_switches_workspace_for_hidden_tab() {
        let mut tabs = Tabs::new();
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        assert_eq!(tabs.active_id(), Some(b));
        assert!(tabs.activate(a));
        assert_eq!(tabs.active_id(), Some(a));
        let Some(tab_a) = tabs.get(a) else {
            panic!("tab a missing");
        };
        assert_eq!(tab_a.last_active, 3);
        let Some(tab_b) = tabs.get(b) else {
            panic!("tab b missing");
        };
        assert_eq!(tab_b.last_active, 2);
        assert_eq!(tabs.active().map(|tab| tab.id), Some(a));

        let home = tabs.active_workspace;
        let other_ws = tabs.add_workspace("Other", "★", 0.0);
        let other_id = tabs.next_tab_id();
        let other = Tab::new(other_id, Some(other_ws), TabKind::Normal, url("o.com")).loaded(true);
        tabs.insert(other, None);
        assert!(tabs.activate(other_id));
        assert_eq!(tabs.active_workspace, other_ws);
        assert_eq!(tabs.active_id(), Some(other_id));

        let essential = tabs.open_tab(url("e.com"), TabKind::Essential, None);
        assert_eq!(tabs.active_id(), Some(essential));
        assert!(tabs.activate(other_id));
        assert_eq!(tabs.active_workspace, other_ws);
        assert!(tabs.switch_workspace(home));
        assert_eq!(tabs.active_id(), Some(a));
        assert!(tabs.activate(essential));
        assert_eq!(tabs.active_id(), Some(essential));
        assert_eq!(tabs.active_workspace, home);
        assert!(!tabs.activate(9999));
    }

    #[test]
    fn activate_loads_unloaded_tab_and_clears_crash() {
        let mut tabs = Tabs::new();
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let Some(tab) = tabs.get_mut(a) else {
            panic!("tab a missing");
        };
        tab.loaded = false;
        tab.crashed = Some("renderer gone".to_owned());
        assert!(tabs.activate(a));
        let Some(tab) = tabs.get(a) else {
            panic!("tab a missing");
        };
        assert!(tab.loaded);
        assert!(!tab.loading);
        assert_eq!(tab.crashed, None);
        assert_eq!(tab.last_active, 2);

        let Some(tab) = tabs.get_mut(a) else {
            panic!("tab a missing");
        };
        tab.crashed = Some("still crashed".to_owned());
        assert!(tabs.activate(a));
        let Some(tab) = tabs.get(a) else {
            panic!("tab a missing");
        };
        assert_eq!(tab.crashed.as_deref(), Some("still crashed"));
        assert_eq!(tab.last_active, 3);
    }

    #[test]
    fn activate_at_uses_explicit_clock() {
        let mut tabs = Tabs::new();
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        assert!(tabs.activate_at(a, 40));
        let Some(tab_a) = tabs.get(a) else {
            panic!("tab a missing");
        };
        assert_eq!(tab_a.last_active, 40);
        assert_eq!(tabs.active_id(), Some(a));
        assert!(tabs.activate_at(a, 10));
        let Some(tab_a) = tabs.get(a) else {
            panic!("tab a missing");
        };
        assert_eq!(tab_a.last_active, 10);
        assert!(tabs.activate(b));
        let Some(tab_b) = tabs.get(b) else {
            panic!("tab b missing");
        };
        assert_eq!(tab_b.last_active, 41);
        assert!(!tabs.activate_at(999, 5));
        assert_eq!(tabs.active_id(), Some(b));
    }

    #[test]
    fn close_active_tab_picks_neighbour() {
        let mut tabs = Tabs::new();
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        let c = tabs.open_tab(url("c.com"), TabKind::Normal, None);
        assert!(tabs.activate(b));
        let removed = tabs.close_tab(b);
        assert_eq!(removed.map(|tab| tab.id), Some(b));
        assert!(tabs.get(b).is_none());
        assert_eq!(tabs.active_id(), Some(c));
        assert_eq!(ids(&tabs), vec![a, c]);

        assert!(tabs.activate(a));
        let removed = tabs.close_tab(c);
        assert_eq!(removed.map(|tab| tab.id), Some(c));
        assert_eq!(tabs.active_id(), Some(a));
    }

    #[test]
    fn close_last_tab_clears_active() {
        let mut tabs = Tabs::new();
        let only = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        assert_eq!(tabs.active_id(), Some(only));
        let removed = tabs.close_tab(only);
        assert!(removed.is_some());
        assert_eq!(tabs.active_id(), None);
        assert!(tabs.active().is_none());
        let Some(ws) = tabs.current_workspace() else {
            panic!("workspace missing");
        };
        assert_eq!(ws.active_tab, None);
        assert!(tabs.close_tab(777).is_none());
    }

    #[test]
    fn open_tab_is_loaded_and_active() {
        let mut tabs = Tabs::new();
        let home = tabs.active_workspace;
        let id = tabs.open_tab(url("https://example.com/a"), TabKind::Normal, None);
        let Some(tab) = tabs.get(id) else {
            panic!("opened tab missing");
        };
        assert!(tab.loaded);
        assert!(!tab.loading);
        assert!(!tab.is_loading());
        assert_eq!(tab.workspace, Some(home));
        assert_eq!(tab.kind, TabKind::Normal);
        assert_eq!(tab.title, "example.com");
        assert_eq!(tab.url.as_str(), "https://example.com/a");
        assert_eq!(tab.last_active, 1);
        assert_eq!(tabs.active_id(), Some(id));
        assert_eq!(tabs.loaded_count(), 1);
    }

    #[test]
    fn open_essential_has_no_workspace() {
        let mut tabs = Tabs::new();
        let id = tabs.open_tab(url("https://mail.example.com"), TabKind::Essential, None);
        let Some(tab) = tabs.get(id) else {
            panic!("essential tab missing");
        };
        assert_eq!(tab.workspace, None);
        assert_eq!(tab.kind, TabKind::Essential);
        assert_eq!(tab.title, "mail.example.com");
        assert_eq!(tabs.active_id(), Some(id));
        let essential_ids: Vec<TabId> = tabs.essentials().map(|tab| tab.id).collect();
        assert_eq!(essential_ids, vec![id]);
    }

    #[test]
    fn duplicate_essential_becomes_normal_after_source() {
        let mut tabs = Tabs::new();
        let home = tabs.active_workspace;
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        let e = tabs.open_tab(url("https://example.com"), TabKind::Essential, None);
        let Some(dup) = tabs.duplicate_tab(e) else {
            panic!("duplicate failed");
        };
        let Some(tab) = tabs.get(dup) else {
            panic!("duplicate missing");
        };
        assert_eq!(tab.kind, TabKind::Normal);
        assert_eq!(tab.workspace, Some(home));
        assert_eq!(tab.url, url("https://example.com"));
        assert!(tab.loaded);
        assert_eq!(tabs.active_id(), Some(dup));
        assert_eq!(ids(&tabs), vec![a, b, e, dup]);
    }

    #[test]
    fn duplicate_normal_inserts_after_source() {
        let mut tabs = Tabs::new();
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("https://www.example.com/page"), TabKind::Normal, None);
        let c = tabs.open_tab(url("c.com"), TabKind::Normal, None);
        let Some(dup) = tabs.duplicate_tab(b) else {
            panic!("duplicate failed");
        };
        assert_eq!(ids(&tabs), vec![a, b, dup, c]);
        let Some(tab) = tabs.get(dup) else {
            panic!("duplicate missing");
        };
        assert_eq!(tab.kind, TabKind::Normal);
        assert_eq!(tab.workspace, tabs.get(b).and_then(|tab| tab.workspace));
        assert_eq!(tab.title, "example.com");
        assert_eq!(tabs.active_id(), Some(dup));
        assert!(tabs.duplicate_tab(4242).is_none());

        let p = tabs.open_tab(url("p.com"), TabKind::Pinned, None);
        let Some(pd) = tabs.duplicate_tab(p) else {
            panic!("pinned duplicate failed");
        };
        let Some(pd_tab) = tabs.get(pd) else {
            panic!("pinned duplicate missing");
        };
        assert_eq!(pd_tab.kind, TabKind::Pinned);
    }

    #[test]
    fn close_other_tabs_only_normal_in_current_workspace() {
        let mut tabs = Tabs::new();
        let essential = tabs.open_tab(url("e.com"), TabKind::Essential, None);
        let pinned = tabs.open_tab(url("p.com"), TabKind::Pinned, None);
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        let c = tabs.open_tab(url("c.com"), TabKind::Normal, None);
        let other_ws = tabs.add_workspace("Other", "★", 0.0);
        let other_id = tabs.next_tab_id();
        let other_tab = Tab::new(other_id, Some(other_ws), TabKind::Normal, url("o.com"));
        tabs.insert(other_tab, None);
        assert!(tabs.activate(b));

        let closed = tabs.close_other_tabs(b);
        assert_eq!(closed, vec![a, c]);
        assert_eq!(tabs.active_id(), Some(b));
        assert_eq!(ids(&tabs), vec![essential, pinned, b, other_id]);
        assert!(tabs.get(a).is_none());
        assert!(tabs.get(c).is_none());
    }

    #[test]
    fn unload_reload_and_navigate() {
        let mut tabs = Tabs::new();
        let a = tabs.open_tab(url("https://example.com/start"), TabKind::Normal, None);
        let Some(tab) = tabs.get_mut(a) else {
            panic!("tab missing");
        };
        tab.loading = true;
        tab.status_text = Some("Loading".to_owned());
        tab.crashed = Some("boom".to_owned());
        tab.blocked_requests = 7;
        assert!(tabs.get(a).is_some_and(|tab| tab.is_loading()));

        assert!(tabs.reload_tab(a));
        let Some(tab) = tabs.get(a) else {
            panic!("tab missing");
        };
        assert_eq!(tab.crashed, None);
        assert!(tab.loading);

        assert!(tabs.unload_tab(a));
        let Some(tab) = tabs.get(a) else {
            panic!("tab missing");
        };
        assert!(!tab.loaded);
        assert!(!tab.loading);
        assert!(!tab.is_loading());
        assert_eq!(tab.status_text, None);
        assert_eq!(tab.blocked_requests, 0);
        assert!(!tabs.unload_tab(a));

        assert!(tabs.reload_tab(a));
        let Some(tab) = tabs.get(a) else {
            panic!("tab missing");
        };
        assert!(tab.loaded);
        assert!(!tabs.reload_tab(999));
        assert!(!tabs.unload_tab(999));
    }

    #[test]
    fn navigate_inactive_tab_keeps_it_unloaded() {
        let mut tabs = Tabs::new();
        let a = tabs.open_tab(url("https://example.com/a"), TabKind::Normal, None);
        let b = tabs.open_tab(url("https://example.com/b"), TabKind::Normal, None);
        assert!(tabs.activate(b));
        assert!(tabs.unload_tab(a));
        let Some(tab) = tabs.get_mut(a) else {
            panic!("tab a missing");
        };
        tab.blocked_requests = 3;
        tab.crashed = Some("old crash".to_owned());

        assert!(tabs.navigate_tab(a, url("https://rust-lang.org/learn")));
        let Some(tab) = tabs.get(a) else {
            panic!("tab a missing");
        };
        assert_eq!(tab.url.as_str(), "https://rust-lang.org/learn");
        assert_eq!(tab.title, "rust-lang.org");
        assert_eq!(tab.blocked_requests, 0);
        assert_eq!(tab.crashed, None);
        assert!(!tab.loaded);
        assert_eq!(tabs.active_id(), Some(b));

        assert!(tabs.navigate_tab(b, url("about:blank")));
        let Some(tab) = tabs.get(b) else {
            panic!("tab b missing");
        };
        assert!(tab.loaded);
        assert_eq!(tab.title, "about:blank");
        assert!(!tabs.navigate_tab(999, url("a.com")));
    }

    #[test]
    fn set_tab_kind_pin_unpin_and_essential() {
        let mut tabs = Tabs::new();
        let home = tabs.active_workspace;
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        let c = tabs.open_tab(url("c.com"), TabKind::Normal, None);
        assert_eq!(ids(&tabs), vec![a, b, c]);

        assert!(tabs.set_tab_kind(b, TabKind::Pinned));
        let Some(tab) = tabs.get(b) else {
            panic!("tab b missing");
        };
        assert_eq!(tab.kind, TabKind::Pinned);
        assert_eq!(tab.workspace, Some(home));
        assert_eq!(ids(&tabs), vec![a, c, b]);
        assert_eq!(
            tabs.workspace_tabs().map(|tab| tab.id).collect::<Vec<_>>(),
            vec![b, a, c]
        );

        assert!(tabs.set_tab_kind(b, TabKind::Normal));
        assert_eq!(
            tabs.workspace_tabs().map(|tab| tab.id).collect::<Vec<_>>(),
            vec![a, c, b]
        );

        assert!(tabs.set_tab_kind(c, TabKind::Essential));
        let Some(tab) = tabs.get(c) else {
            panic!("tab c missing");
        };
        assert_eq!(tab.kind, TabKind::Essential);
        assert_eq!(tab.workspace, None);
        assert_eq!(ids(&tabs), vec![a, b, c]);
        assert_eq!(tabs.switch_order(), vec![c, a, b]);

        assert!(tabs.set_tab_kind(c, TabKind::Normal));
        let Some(tab) = tabs.get(c) else {
            panic!("tab c missing");
        };
        assert_eq!(tab.kind, TabKind::Normal);
        assert_eq!(tab.workspace, Some(home));
        assert!(!tabs.set_tab_kind(4242, TabKind::Pinned));
    }

    #[test]
    fn move_tab_to_workspace_active_activates_next() {
        let mut tabs = Tabs::new();
        let home = tabs.active_workspace;
        let other = tabs.add_workspace("Other", "★", 10.0);
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        let c = tabs.open_tab(url("c.com"), TabKind::Normal, None);
        assert_eq!(tabs.active_id(), Some(c));

        assert!(tabs.move_tab_to_workspace(c, other));
        assert_eq!(tabs.active_workspace, home);
        assert_eq!(tabs.active_id(), Some(b));
        let Some(moved) = tabs.get(c) else {
            panic!("moved tab missing");
        };
        assert_eq!(moved.workspace, Some(other));
        let Some(ws) = tabs.workspace(other) else {
            panic!("other workspace missing");
        };
        assert_eq!(ws.active_tab, Some(c));
        assert!(tabs.workspace_tabs().all(|tab| tab.id != c));
        assert!(!tabs.move_tab_to_workspace(a, 999));
        assert!(!tabs.move_tab_to_workspace(888, other));
    }

    #[test]
    fn move_tab_to_workspace_assigns_target_active() {
        let mut tabs = Tabs::new();
        let other = tabs.add_workspace("Other", "★", 10.0);
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        assert_eq!(tabs.active_id(), Some(b));
        let Some(ws) = tabs.workspace(other) else {
            panic!("other workspace missing");
        };
        assert_eq!(ws.active_tab, None);

        assert!(tabs.move_tab_to_workspace(a, other));
        assert_eq!(tabs.active_id(), Some(b));
        let Some(ws) = tabs.workspace(other) else {
            panic!("other workspace missing");
        };
        assert_eq!(ws.active_tab, Some(a));

        let c = tabs.open_tab(url("c.com"), TabKind::Normal, None);
        assert!(tabs.move_tab_to_workspace(c, other));
        let Some(ws) = tabs.workspace(other) else {
            panic!("other workspace missing");
        };
        assert_eq!(ws.active_tab, Some(a));
        assert_eq!(tabs.active_id(), Some(b));
    }

    #[test]
    fn switch_workspace_prefers_remembered_then_first() {
        let mut tabs = Tabs::new();
        let other = tabs.add_workspace("Other", "★", 10.0);
        let home = tabs.active_workspace;
        let _a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        assert_eq!(tabs.active_id(), Some(b));

        assert!(tabs.switch_workspace(other));
        assert_eq!(tabs.active_workspace, other);
        assert_eq!(tabs.active_id(), None);

        let p = tabs.open_tab(url("p.com"), TabKind::Pinned, None);
        let n = tabs.open_tab(url("n.com"), TabKind::Normal, None);
        assert_eq!(tabs.active_id(), Some(n));

        assert!(tabs.switch_workspace(home));
        assert_eq!(tabs.active_id(), Some(b));
        assert!(tabs.switch_workspace(other));
        assert_eq!(tabs.active_id(), Some(n));

        let Some(ws) = tabs.workspace_mut(other) else {
            panic!("other workspace missing");
        };
        ws.active_tab = None;
        assert!(tabs.switch_workspace(home));
        assert!(tabs.switch_workspace(other));
        assert_eq!(tabs.active_id(), Some(p));
        assert!(!tabs.switch_workspace(4242));
        assert_eq!(tabs.active_workspace, other);
    }

    #[test]
    fn add_workspace_default_formula() {
        let mut tabs = Tabs::new();
        let home = tabs.active_workspace;
        let id = tabs.add_workspace_default();
        assert_eq!(id, 2);
        assert_eq!(tabs.active_workspace, id);
        let Some(ws) = tabs.workspace(id) else {
            panic!("space 2 missing");
        };
        assert_eq!(ws.name, "Space 2");
        assert_eq!(ws.icon, "✦");
        assert!((ws.hue - 325.0).abs() < 1e-4, "hue was {}", ws.hue);

        let id2 = tabs.add_workspace_default();
        assert_eq!(id2, 3);
        assert_eq!(tabs.active_workspace, id2);
        let Some(ws2) = tabs.workspace(id2) else {
            panic!("space 3 missing");
        };
        assert_eq!(ws2.name, "Space 3");
        assert_eq!(ws2.icon, "☕");
        assert!((ws2.hue - 32.0).abs() < 1e-4, "hue was {}", ws2.hue);
        assert!(tabs.workspace(home).is_some());
    }

    #[test]
    fn delete_workspace_refuses_last() {
        let mut tabs = Tabs::new();
        let home = tabs.active_workspace;
        assert!(!tabs.delete_workspace(home));
        assert!(!tabs.delete_workspace(999));
        assert_eq!(tabs.workspaces.len(), 1);
        assert_eq!(tabs.active_workspace, home);
    }

    #[test]
    fn delete_workspace_closes_tabs_and_switches() {
        let mut tabs = Tabs::new();
        let home = tabs.active_workspace;
        let other = tabs.add_workspace_default();
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        let e = tabs.open_tab(url("e.com"), TabKind::Essential, None);
        assert!(tabs.switch_workspace(home));
        let h = tabs.open_tab(url("h.com"), TabKind::Normal, None);
        assert!(tabs.switch_workspace(other));
        assert!(tabs.activate(b));
        assert_eq!(tabs.active_id(), Some(b));

        assert!(tabs.delete_workspace(other));
        assert_eq!(tabs.workspaces.len(), 1);
        assert!(tabs.workspace(other).is_none());
        assert_eq!(tabs.active_workspace, home);
        assert!(tabs.get(a).is_none());
        assert!(tabs.get(b).is_none());
        assert_eq!(tabs.get(e).map(|tab| tab.id), Some(e));
        assert_eq!(tabs.get(h).map(|tab| tab.id), Some(h));
        assert_eq!(tabs.active_id(), Some(h));
        assert_eq!(tabs.tabs.len(), 2);
    }

    #[test]
    fn delete_inactive_workspace_keeps_active() {
        let mut tabs = Tabs::new();
        let home = tabs.active_workspace;
        let other = tabs.add_workspace("Other", "★", 10.0);
        let _a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        let other_tab_id = tabs.next_tab_id();
        let other_tab = Tab::new(other_tab_id, Some(other), TabKind::Normal, url("o.com"));
        tabs.insert(other_tab, None);

        assert!(tabs.delete_workspace(other));
        assert_eq!(tabs.active_workspace, home);
        assert_eq!(tabs.active_id(), Some(b));
        assert!(tabs.get(other_tab_id).is_none());
        assert!(tabs.workspace(other).is_none());
    }

    #[test]
    fn rename_icon_and_hue() {
        let mut tabs = Tabs::new();
        let home = tabs.active_workspace;
        assert!(tabs.rename_workspace(home, "Start"));
        assert!(tabs.set_workspace_icon(home, "★".to_owned()));
        assert!(tabs.set_workspace_hue(home, 12.5));
        let Some(ws) = tabs.workspace(home) else {
            panic!("home workspace missing");
        };
        assert_eq!(ws.name, "Start");
        assert_eq!(ws.icon, "★");
        assert_eq!(ws.hue, 12.5);
        assert!(!tabs.rename_workspace(42, "Nope"));
        assert!(!tabs.set_workspace_icon(42, "●".to_owned()));
        assert!(!tabs.set_workspace_hue(42, 1.0));
    }

    #[test]
    fn switch_order_essentials_then_pinned_then_normal() {
        let mut tabs = Tabs::new();
        let n1 = tabs.open_tab(url("n1.com"), TabKind::Normal, None);
        let p1 = tabs.open_tab(url("p1.com"), TabKind::Pinned, None);
        let e1 = tabs.open_tab(url("e1.com"), TabKind::Essential, None);
        let n2 = tabs.open_tab(url("n2.com"), TabKind::Normal, None);
        let p2 = tabs.open_tab(url("p2.com"), TabKind::Pinned, None);
        let e2 = tabs.open_tab(url("e2.com"), TabKind::Essential, None);

        let other = tabs.add_workspace("Other", "★", 0.0);
        let other_id = tabs.next_tab_id();
        let other_tab = Tab::new(other_id, Some(other), TabKind::Normal, url("o.com"));
        tabs.insert(other_tab, None);

        assert_eq!(ids(&tabs), vec![n1, p1, e1, n2, p2, e2, other_id]);
        let essential_ids: Vec<TabId> = tabs.essentials().map(|tab| tab.id).collect();
        assert_eq!(essential_ids, vec![e1, e2]);
        let workspace_ids: Vec<TabId> = tabs.workspace_tabs().map(|tab| tab.id).collect();
        assert_eq!(workspace_ids, vec![p1, p2, n1, n2]);
        assert_eq!(tabs.switch_order(), vec![e1, e2, p1, p2, n1, n2]);
    }

    #[test]
    fn neighbour_of_first_middle_last() {
        let mut tabs = Tabs::new();
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        let c = tabs.open_tab(url("c.com"), TabKind::Normal, None);
        assert_eq!(tabs.neighbour_of(a), Some(b));
        assert_eq!(tabs.neighbour_of(b), Some(c));
        assert_eq!(tabs.neighbour_of(c), Some(b));
        assert_eq!(tabs.neighbour_of(999), None);
        let Some(removed) = tabs.remove(b) else {
            panic!("tab b missing");
        };
        assert_eq!(removed.id, b);
        assert_eq!(tabs.neighbour_of(a), Some(c));
        assert_eq!(tabs.neighbour_of(c), Some(a));

        let mut single = Tabs::new();
        let only = single.open_tab(url("only.com"), TabKind::Normal, None);
        assert_eq!(single.neighbour_of(only), None);
    }

    #[test]
    fn move_before_first_middle_and_unknown() {
        let mut tabs = Tabs::new();
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        let c = tabs.open_tab(url("c.com"), TabKind::Normal, None);
        tabs.move_before(c, Some(a));
        assert_eq!(ids(&tabs), vec![c, a, b]);
        tabs.move_before(c, None);
        assert_eq!(ids(&tabs), vec![a, b, c]);
        tabs.move_before(999, Some(a));
        assert_eq!(ids(&tabs), vec![a, b, c]);
        tabs.move_before(a, Some(888));
        assert_eq!(ids(&tabs), vec![b, c, a]);
    }

    #[test]
    fn tab_builder_helpers() {
        let base = Tab::new(7, Some(1), TabKind::Normal, url("www.example.com/path"));
        assert_eq!(base.title, "example.com");
        assert_eq!(base.status_text, None);
        assert_eq!(base.last_active, 0);
        assert!(!base.loaded);
        assert!(!base.is_loaded());
        assert!(!base.is_loading());

        let tab = base
            .clone()
            .with_title("Custom")
            .blocked(4)
            .crashed("renderer gone")
            .loading(true);
        assert!(!tab.is_loading());
        assert_eq!(tab.title, "Custom");
        assert_eq!(tab.blocked_requests, 4);
        assert_eq!(tab.crashed.as_deref(), Some("renderer gone"));

        let tab = tab.loaded(true);
        assert!(tab.is_loaded());
        assert!(tab.is_loading());
        let tab = tab.loaded(false);
        assert!(!tab.is_loaded());
        assert!(!tab.is_loading());
        assert_eq!(tab.status_text, None);
        assert_eq!(tab.crashed, None);

        let essential = Tab::new(8, None, TabKind::Essential, url("about:blank")).loaded(false);
        assert!(!essential.loaded);
        assert_eq!(essential.title, "about:blank");
    }

    #[test]
    fn loaded_count_tracks_loaded_tabs() {
        let mut tabs = Tabs::new();
        assert_eq!(tabs.loaded_count(), 0);
        let a = tabs.open_tab(url("a.com"), TabKind::Normal, None);
        let b = tabs.open_tab(url("b.com"), TabKind::Normal, None);
        assert_eq!(tabs.loaded_count(), 2);
        assert!(tabs.unload_tab(a));
        assert_eq!(tabs.loaded_count(), 1);
        let c = tabs.open_tab(url("c.com"), TabKind::Normal, None);
        assert_eq!(tabs.loaded_count(), 2);
        assert!(tabs.reload_tab(a));
        assert_eq!(tabs.loaded_count(), 2);
        assert!(tabs.get(a).is_some_and(|tab| !tab.loaded));
        assert!(tabs.get(b).is_some_and(|tab| tab.loaded));
        assert!(tabs.get(c).is_some_and(|tab| tab.loaded));
    }

    #[test]
    fn activate_first_in_workspace() {
        let mut tabs = Tabs::new();
        assert_eq!(tabs.activate_first_in_workspace(), None);
        let other = tabs.add_workspace("Other", "★", 10.0);
        assert!(tabs.switch_workspace(other));
        assert_eq!(tabs.activate_first_in_workspace(), None);
        assert_eq!(tabs.active_id(), None);

        let p = tabs.open_tab(url("p.com"), TabKind::Pinned, None);
        let _n = tabs.open_tab(url("n.com"), TabKind::Normal, None);
        assert!(tabs.activate(p));
        assert_eq!(tabs.activate_first_in_workspace(), Some(p));
        let Some(ws) = tabs.workspace_mut(other) else {
            panic!("other workspace missing");
        };
        ws.active_tab = None;
        assert_eq!(tabs.activate_first_in_workspace(), Some(p));
        assert_eq!(tabs.active_id(), Some(p));
    }

    #[test]
    fn current_workspace_falls_back_to_first() {
        let mut tabs = Tabs::new();
        let id = tabs.active_workspace;
        let Some(ws) = tabs.current_workspace_mut() else {
            panic!("current workspace missing");
        };
        assert_eq!(ws.id, id);
        ws.hue = 99.0;
        assert_eq!(tabs.workspace(id).map(|w| w.hue), Some(99.0));

        tabs.active_workspace = 999;
        assert_eq!(tabs.current_workspace().map(|w| w.id), Some(id));
        let Some(first) = tabs.current_workspace_mut() else {
            panic!("fallback workspace missing");
        };
        assert_eq!(first.id, id);
    }
}
