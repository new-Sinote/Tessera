//! Pure browser-shell state: Spaces, tabs, navigation parsing and per-tab history.
//!
//! State transitions are deterministic and unit-tested. The `settings`
//! and `storage` submodules are the I/O boundary: JSON settings and the
//! SQLite profile store, both touched only on the main (UI) thread.

pub mod crash;
pub mod csv;
pub mod i18n;
pub mod links;
pub mod network;
pub mod protocol;
pub mod settings;
pub mod shields;
pub mod storage;
pub mod vault;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use settings::Settings;

/// Process-wide tab id source. CEF popup creation happens on CEF's UI
/// thread inside `on_before_popup`, where no `Session` is reachable, so
/// popup tab ids are allocated here and adopted by the session afterwards.
/// Shell-created tabs draw from the same counter — ids can never collide.
pub static NEXT_TAB_ID: AtomicU64 = AtomicU64::new(1);

pub fn allocate_tab_id() -> u64 {
    NEXT_TAB_ID.fetch_add(1, Ordering::Relaxed)
}

/// Process-wide Space id source (F1). Space ids are **persisted** in the
/// session blob (unlike tab ids), so a rename never orphans the Space's
/// request context or permission keys. Restored ids are kept; new Spaces
/// draw from this counter (seeded above any restored id at restore time).
pub static NEXT_SPACE_ID: AtomicU64 = AtomicU64::new(1);

pub fn allocate_space_id() -> u64 {
    NEXT_SPACE_ID.fetch_add(1, Ordering::Relaxed)
}

/// Raise the Space-id counter above `max` (called on restore so freshly
/// allocated ids can never collide with persisted ones).
pub fn observe_space_id(id: u64) {
    let mut current = NEXT_SPACE_ID.load(Ordering::Relaxed);
    while id >= current {
        match NEXT_SPACE_ID.compare_exchange_weak(
            current,
            id.saturating_add(1),
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => break,
            Err(observed) => current = observed,
        }
    }
}

pub const NEWTAB_URL: &str = "tessera://newtab";
pub const SETTINGS_URL: &str = "tessera://settings";
pub const ENGINE_URL: &str = "tessera://engine";
pub const BOOKMARKS_URL: &str = "tessera://bookmarks";
pub const HISTORY_URL: &str = "tessera://history";
pub const DOWNLOADS_URL: &str = "tessera://downloads";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceColor {
    Amber,
    Teal,
    Violet,
}

impl SpaceColor {
    /// Next tint in the starter cycle (new Spaces take the tint
    /// after the current last Space).
    pub fn next(self) -> Self {
        match self {
            SpaceColor::Amber => SpaceColor::Teal,
            SpaceColor::Teal => SpaceColor::Violet,
            SpaceColor::Violet => SpaceColor::Amber,
        }
    }
}

/// Restore-safe Space cap: `restore_session_policy` rejects blobs
/// with more spaces than this, so creation must refuse past it.
pub const MAX_SPACES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingKind {
    Url,
    Search,
}

/// A web navigation or search request captured by the shell because no web
/// engine is attached. It is displayed on the engine-pending page only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRequest {
    pub kind: PendingKind,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InternalPage {
    NewTab,
    Settings,
    Engine,
    EnginePending(PendingRequest),
    Bookmarks,
    History,
    Downloads,
}

impl InternalPage {
    pub fn url(&self) -> String {
        match self {
            Self::NewTab => NEWTAB_URL.to_owned(),
            Self::Settings => SETTINGS_URL.to_owned(),
            Self::Engine => ENGINE_URL.to_owned(),
            Self::EnginePending(request) => pending_url(request.kind, &request.value),
            Self::Bookmarks => BOOKMARKS_URL.to_owned(),
            Self::History => HISTORY_URL.to_owned(),
            Self::Downloads => DOWNLOADS_URL.to_owned(),
        }
    }
}

/// A navigation target produced by the omnibox parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavigationTarget {
    Internal(InternalPage),
    Web { url: String },
    Search { query: String, planned_url: String },
}

/// Builds a `tessera://engine-pending` URL that carries the requested target.
pub fn pending_url(kind: PendingKind, value: &str) -> String {
    let kind_str = match kind {
        PendingKind::Url => "url",
        PendingKind::Search => "search",
    };
    format!(
        "tessera://engine-pending?kind={kind_str}&value={}",
        percent_encode(value)
    )
}

/// Parses a `tessera://` URL into an internal page, if it is one.
pub fn parse_tessera_url(url: &str) -> Option<InternalPage> {
    let rest = url.strip_prefix("tessera://")?;
    let (head, query) = match rest.split_once('?') {
        Some((head, query)) => (head, Some(query)),
        None => (rest, None),
    };
    let head = head.trim_end_matches('/');
    match head {
        "newtab" | "home" | "" => Some(InternalPage::NewTab),
        "settings" => Some(InternalPage::Settings),
        "engine" => Some(InternalPage::Engine),
        "bookmarks" => Some(InternalPage::Bookmarks),
        "history" => Some(InternalPage::History),
        "downloads" => Some(InternalPage::Downloads),
        "engine-pending" => {
            let mut kind = PendingKind::Url;
            let mut value = String::new();
            if let Some(query) = query {
                for pair in query.split('&') {
                    let (key, raw) = pair.split_once('=').unwrap_or((pair, ""));
                    match key {
                        "kind" if raw == "search" => kind = PendingKind::Search,
                        "value" => value = percent_decode(raw),
                        _ => {}
                    }
                }
            }
            Some(InternalPage::EnginePending(PendingRequest { kind, value }))
        }
        _ => None,
    }
}

/// Human-friendly tab title derived from a URL (internal pages or hosts).
#[cfg(test)]
pub fn title_for_url(url: &str) -> String {
    title_for_url_with_engine(url, "CEF")
}

/// Engine-aware tab title: the internal engine page names the active backend.
pub fn title_for_url_with_engine(url: &str, engine_name: &str) -> String {
    match parse_tessera_url(url) {
        Some(InternalPage::NewTab) => "New Tab".to_owned(),
        Some(InternalPage::Settings) => "Settings".to_owned(),
        Some(InternalPage::Engine) => format!("{engine_name} Engine"),
        Some(InternalPage::Bookmarks) => "Bookmarks".to_owned(),
        Some(InternalPage::History) => "History".to_owned(),
        Some(InternalPage::Downloads) => "Downloads".to_owned(),
        Some(InternalPage::EnginePending(request)) => match request.kind {
            PendingKind::Url => {
                let host = host_of(&request.value);
                if host.is_empty() {
                    "Engine pending".to_owned()
                } else {
                    format!("Pending - {}", shorten(&host, 20))
                }
            }
            PendingKind::Search => format!("Search - {}", shorten(&request.value, 18)),
        },
        None => {
            let host = host_of(url);
            if host.is_empty() {
                shorten(url, 28)
            } else {
                shorten(&host, 28)
            }
        }
    }
}

fn shorten(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_owned()
    } else {
        let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// Extracts a display host from a URL, stripping scheme and `www.`.
pub fn host_of(url: &str) -> String {
    let after_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host = authority.split('@').next_back().unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host);
    host.trim_start_matches("www.").to_owned()
}

pub fn percent_encode(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for &byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0F) as usize] as char);
        }
    }
    out
}

pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
            {
                out.push((high << 4) | low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Fills a search template such as `https://duckduckgo.com/?q=%s`.
pub fn build_search_url(template: &str, query: &str) -> String {
    let encoded = percent_encode(query);
    if template.contains("%s") {
        template.replace("%s", &encoded)
    } else {
        format!("{template}{encoded}")
    }
}

/// Parses omnibox / new-tab search input into an internal page, an explicit
/// web URL, or a search query. Returns `None` for blank input.
pub fn parse_omnibox(input: &str, search_template: &str) -> Option<NavigationTarget> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.to_ascii_lowercase().starts_with("tessera://") {
        let page = parse_tessera_url(trimmed).unwrap_or(InternalPage::NewTab);
        return Some(NavigationTarget::Internal(page));
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("view-source:") {
        // Context-menu "View page source" and typed view-source navigations:
        // only for http(s) targets, passed through verbatim as a Web target.
        let rest = &trimmed["view-source:".len()..];
        let valid = !rest.is_empty()
            && !trimmed.chars().any(char::is_whitespace)
            && url::Url::parse(rest)
                .map(|url| matches!(url.scheme(), "http" | "https"))
                .unwrap_or(false);
        if valid {
            return Some(NavigationTarget::Web {
                url: trimmed.to_owned(),
            });
        }
        return Some(search_target(trimmed, search_template));
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let after_scheme = trimmed
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or("");
        if !after_scheme.is_empty() && !trimmed.chars().any(char::is_whitespace) {
            return Some(NavigationTarget::Web {
                url: trimmed.to_owned(),
            });
        }
        return Some(search_target(trimmed, search_template));
    }

    if !trimmed.chars().any(char::is_whitespace) {
        if lower == "localhost"
            || lower.starts_with("localhost:")
            || lower.starts_with("localhost/")
        {
            return Some(NavigationTarget::Web {
                url: format!("http://{trimmed}"),
            });
        }
        if looks_like_host(trimmed) {
            return Some(NavigationTarget::Web {
                url: format!("https://{trimmed}"),
            });
        }
    }

    Some(search_target(trimmed, search_template))
}

fn search_target(query: &str, search_template: &str) -> NavigationTarget {
    NavigationTarget::Search {
        query: query.to_owned(),
        planned_url: build_search_url(search_template, query),
    }
}

/// One omnibox autocomplete suggestion (F8). `insert` is the text to
/// put in the field on accept; `title`/`kind` drive the dropdown row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmniboxSuggestion {
    pub insert: String,
    pub title: String,
    pub kind: &'static str, // "history" | "bookmark"
}

/// Rank history + bookmark candidates for an omnibox prefix (F8).
/// Pure and deterministic: case-insensitive substring match on URL and
/// title, bookmarks first, then most-recent visits; capped at `limit`.
/// Private-tab filtering is the caller's job (never query private data).
pub fn omnibox_suggestions(
    prefix: &str,
    visits: &[storage::Visit],
    bookmarks: &[storage::Bookmark],
    limit: usize,
) -> Vec<OmniboxSuggestion> {
    let needle = prefix.trim().to_ascii_lowercase();
    if needle.is_empty() || limit == 0 {
        return Vec::new();
    }
    let matches = |url: &str, title: &str| {
        url.to_ascii_lowercase().contains(&needle) || title.to_ascii_lowercase().contains(&needle)
    };
    let mut out: Vec<OmniboxSuggestion> = Vec::new();
    for bookmark in bookmarks {
        if matches(&bookmark.url, &bookmark.title) {
            out.push(OmniboxSuggestion {
                insert: bookmark.url.clone(),
                title: bookmark.title.clone(),
                kind: "bookmark",
            });
        }
    }
    // Visits arrive newest-first from the store; dedupe by URL.
    let mut seen: std::collections::HashSet<String> =
        out.iter().map(|s| s.insert.clone()).collect();
    for visit in visits {
        if out.len() >= limit {
            break;
        }
        if matches(&visit.url, &visit.title) && seen.insert(visit.url.clone()) {
            out.push(OmniboxSuggestion {
                insert: visit.url.clone(),
                title: visit.title.clone(),
                kind: "history",
            });
        }
    }
    out.truncate(limit);
    out
}

fn looks_like_host(token: &str) -> bool {
    let host_port = token.split(['/', '?', '#']).next().unwrap_or_default();
    if host_port.is_empty() {
        return false;
    }
    let host = match host_port.rsplit_once(':') {
        Some((host, port)) => {
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return false;
            }
            host
        }
        None => host_port,
    };

    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() == 4 && labels.iter().all(|part| part.parse::<u8>().is_ok()) {
        return true;
    }
    if labels.len() < 2 {
        return false;
    }
    let valid_label = |label: &&str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    if !labels.iter().all(valid_label) {
        return false;
    }
    let last = labels.last().copied().unwrap_or_default();
    last.len() >= 2 && last.bytes().all(|b| b.is_ascii_alphabetic())
}

/// Split-view tree (R4b): a leaf is one tab; a node lays its children
/// out along `direction` with weights. Max 4 leaves (Magnetite's cap).
#[derive(Debug, Clone, PartialEq)]
pub enum SplitTree {
    Leaf(u64),
    Node {
        vertical: bool,
        ratio: f32,
        children: Vec<SplitTree>,
    },
}

impl SplitTree {
    pub fn new(root: u64) -> Self {
        SplitTree::Leaf(root)
    }

    /// Leaf tab ids in layout order.
    pub fn leaves(&self) -> Vec<u64> {
        match self {
            SplitTree::Leaf(id) => vec![*id],
            SplitTree::Node { children, .. } => children.iter().flat_map(|c| c.leaves()).collect(),
        }
    }

    pub fn contains(&self, tab_id: u64) -> bool {
        self.leaves().contains(&tab_id)
    }

    /// Wrap `existing` in a row with `new_id` (false if already 4 leaves
    /// or the new id duplicates an existing leaf).
    pub fn add_right(&mut self, existing: u64, new_id: u64) -> bool {
        if self.leaves().len() >= 4 || self.contains(new_id) || !self.contains(existing) {
            return false;
        }
        fn wrap(node: &mut SplitTree, existing: u64, new_id: u64) -> bool {
            match node {
                SplitTree::Leaf(id) if *id == existing => {
                    *node = SplitTree::Node {
                        vertical: false,
                        ratio: 0.5,
                        children: vec![SplitTree::Leaf(existing), SplitTree::Leaf(new_id)],
                    };
                    true
                }
                SplitTree::Node { children, .. } => children
                    .iter_mut()
                    .any(|child| wrap(child, existing, new_id)),
                _ => false,
            }
        }
        wrap(self, existing, new_id)
    }

    /// Remove a leaf; single-child nodes collapse. Returns false when
    /// the tab was not present or it is the only leaf.
    pub fn remove(&mut self, tab_id: u64) -> bool {
        if !self.contains(tab_id) || self.leaves().len() <= 1 {
            return false;
        }
        fn strip(node: &mut SplitTree, tab_id: u64) -> bool {
            match node {
                SplitTree::Leaf(_) => false,
                SplitTree::Node { children, .. } => {
                    let pos = children
                        .iter()
                        .position(|child| matches!(child, SplitTree::Leaf(id) if *id == tab_id));
                    if let Some(index) = pos {
                        children.remove(index);
                        if children.len() == 1 {
                            let only = children.remove(0);
                            *node = only;
                        }
                        return true;
                    }
                    children.iter_mut().any(|child| strip(child, tab_id))
                }
            }
        }
        strip(self, tab_id)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub history: Vec<String>,
    pub history_index: usize,
    /// CEF zoom level for this tab (0.0 = 100%); persisted in the
    /// session blob and applied on activation.
    pub zoom_level: f64,
    /// Private tab (R1 #10): browser runs in an ephemeral CEF request
    /// context; excluded from history/bookmarks/session persistence.
    pub private: bool,
    /// Pinned tab: never auto-archived or discarded (R4a).
    pub pinned: bool,
    /// Page is producing sound (engine-reported): never discarded.
    pub audible: bool,
    /// Browser was closed by the discard policy (R4a): URL/title/
    /// history/zoom only, recreated on activation. Not persisted.
    pub discarded: bool,
    /// Unix-ms of last activation/navigation in this run (0 = unknown).
    /// Session-only (not serialized).
    pub last_active_ms: i64,
    engine_name: &'static str,
}

/// The Space that keeps the legacy (pre-R4d) global request context and
/// plain permission keys, so existing cookies/decisions stay valid.
/// F1: durable identity is `Space::legacy_global` (persisted, at most
/// one Space); the name constant is only the migration seed marking
/// the legacy Space in pre-F1 blobs at restore time.
pub const LEGACY_SPACE_NAME: &str = "Studio";

/// Stable isolation key for a Space (F1): `id:<n>`. The engine's
/// per-Space request-context cache and permission scoping both key on
/// this, so renames never orphan storage.
pub fn space_isolation_key(space_id: u64) -> String {
    format!("id:{space_id}")
}

/// Effective permission-store host for per-Space scoping (F1: id-keyed).
/// The legacy-global Space (empty key) keeps the plain origin so
/// pre-F1 decisions stay valid; other Spaces are prefixed with their
/// stable isolation key.
pub fn permission_db_host(space_key: &str, origin: &str) -> String {
    if space_key.is_empty() || space_key == "id:0" {
        origin.to_owned()
    } else {
        format!("{space_key}\u{1f}{origin}")
    }
}

/// Legacy (pre-F1, name-keyed) permission host, kept for migration:
/// the Space named "Studio" maps to the plain origin, others to
/// `<name>\u{1f}<origin>`. Used only to migrate stored rows once.
pub fn legacy_permission_db_host(space_name: &str, origin: &str) -> String {
    if space_name.is_empty() || space_name == LEGACY_SPACE_NAME {
        origin.to_owned()
    } else {
        format!("{space_name}\u{1f}{origin}")
    }
}

/// R4a lifecycle inputs for one tab (pure data for the predicates).
#[derive(Debug, Clone, Copy)]
pub struct TabLifecycle {
    pub is_active: bool,
    pub private: bool,
    pub pinned: bool,
    pub audible: bool,
    pub discarded: bool,
    pub last_active_ms: i64,
    pub in_split: bool,
}

/// Should this tab be auto-archived (removed from the session into the
/// archive table)? Pure: pinned/active/audible/split tabs and private
/// tabs never auto-archive.
pub fn should_auto_archive(tab: TabLifecycle, now_ms: i64, threshold_ms: i64) -> bool {
    if tab.private || tab.pinned || tab.audible || tab.is_active || tab.in_split {
        return false;
    }
    tab.last_active_ms > 0 && now_ms.saturating_sub(tab.last_active_ms) >= threshold_ms
}

/// Should this live tab be discarded (browser closed, tab kept)?
/// Same exemptions as auto-archive, plus a tab that is already
/// discarded or has an unknown last-active time is left alone.
pub fn should_discard(tab: TabLifecycle, now_ms: i64, threshold_ms: i64) -> bool {
    if tab.discarded {
        return false;
    }
    should_auto_archive(tab, now_ms, threshold_ms.max(0))
}

/// Standard zoom steps (percent), Chrome-style.
pub const ZOOM_PERCENTS: [f64; 17] = [
    25.0, 33.0, 50.0, 67.0, 75.0, 80.0, 90.0, 100.0, 110.0, 125.0, 150.0, 175.0, 200.0, 250.0,
    300.0, 400.0, 500.0,
];

/// CEF zoom level (log2 scale) for a percent value.
pub fn zoom_level_for_percent(percent: f64) -> f64 {
    (percent / 100.0).log2()
}

/// Percent for a CEF zoom level, rounded to the nearest integer.
pub fn zoom_percent_for_level(level: f64) -> f64 {
    (100.0 * 2f64.powf(level)).round()
}

/// Next standard zoom level above/below `current_level` (clamped to
/// the step range; at the ends it stays).
pub fn zoom_step_level(current_level: f64, increase: bool) -> f64 {
    if !current_level.is_finite() {
        return 0.0;
    }
    let current = zoom_percent_for_level(current_level);
    let target = if increase {
        ZOOM_PERCENTS
            .iter()
            .copied()
            .find(|step| *step > current + 0.5)
            .unwrap_or(*ZOOM_PERCENTS.last().unwrap_or(&100.0))
    } else {
        ZOOM_PERCENTS
            .iter()
            .copied()
            .rev()
            .find(|step| *step < current - 0.5)
            .unwrap_or(*ZOOM_PERCENTS.first().unwrap_or(&100.0))
    };
    zoom_level_for_percent(target)
}

impl Tab {
    fn new(id: u64, url: String, engine_name: &'static str) -> Self {
        let title = title_for_url_with_engine(&url, engine_name);
        Self {
            id,
            title,
            url: url.clone(),
            history: vec![url],
            history_index: 0,
            zoom_level: 0.0,
            private: false,
            pinned: false,
            audible: false,
            discarded: false,
            last_active_ms: 0,
            engine_name,
        }
    }

    fn navigate(&mut self, url: String) {
        if self.history.get(self.history_index) == Some(&url) {
            self.title = title_for_url_with_engine(&url, self.engine_name);
            return;
        }
        let keep = self.history_index.saturating_add(1).min(self.history.len());
        self.history.truncate(keep);
        self.history.push(url.clone());
        self.history_index = self.history.len().saturating_sub(1);
        self.title = title_for_url_with_engine(&url, self.engine_name);
        self.url = url;
    }

    pub fn can_go_back(&self) -> bool {
        self.history_index > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.history_index + 1 < self.history.len()
    }

    fn sync_from_history(&mut self) {
        if let Some(url) = self.history.get(self.history_index) {
            self.url = url.clone();
            self.title = title_for_url_with_engine(url, self.engine_name);
        }
    }

    fn go_back(&mut self) -> bool {
        if self.history_index == 0 {
            return false;
        }
        self.history_index -= 1;
        self.sync_from_history();
        true
    }

    fn go_forward(&mut self) -> bool {
        if self.history_index + 1 >= self.history.len() {
            return false;
        }
        self.history_index += 1;
        self.sync_from_history();
        true
    }

    fn reload(&mut self) {
        self.title = title_for_url_with_engine(&self.url, self.engine_name);
    }
}

/// F13 restore policy: which tabs get a live browser at startup.
/// All restored tabs come back discarded (URL+title kept, browser
/// created on demand); only the active tab of the active Space loads
/// live, unless restore-all is on, in which case every restored tab
/// loads. Scroll position and form state are never restored or
/// promised (F13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestorePolicy {
    ActiveOnly,
    All,
}

/// Should a restored tab load a live browser at startup (F13)?
/// `is_active` = active tab of the active Space. Pure; tested.
pub fn restore_loads_live(policy: RestorePolicy, is_active: bool) -> bool {
    match policy {
        RestorePolicy::All => true,
        RestorePolicy::ActiveOnly => is_active,
    }
}

/// Persistence debounce window (F13): session saves coalesce for
/// ~500 ms so bursty tab churn doesn't hammer SQLite. Pure; tested.
pub const SESSION_SAVE_DEBOUNCE_MS: i64 = 500;

/// Should a pending session save flush now (F13 debounce)?
pub fn session_save_due(pending_since_ms: i64, now_ms: i64) -> bool {
    pending_since_ms > 0 && now_ms.saturating_sub(pending_since_ms) >= SESSION_SAVE_DEBOUNCE_MS
}

#[derive(Debug, Clone, PartialEq)]
pub struct Space {
    /// Stable identity (F1): persisted in the session blob, survives
    /// renames. 0 = legacy/unknown (pre-F1 starter spaces before
    /// allocation in tests); real sessions always allocate ≥ 1.
    pub id: u64,
    /// Legacy-global Space (pre-R4d): keeps the global CEF request
    /// context and plain permission hosts. Exactly the first Space
    /// seeded by `starter()` (or the Space named "Studio" in a
    /// pre-F1 blob at restore) carries this; persisted in the blob
    /// so identity survives renames/reordering. Never true for
    /// user-created Spaces.
    pub legacy_global: bool,
    pub name: String,
    pub color: SpaceColor,
    pub description: String,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
}

impl Space {
    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub spaces: Vec<Space>,
    pub active_space: usize,
    /// Split view for the active space (R4b). None when not splitting.
    pub split: Option<SplitTree>,
    /// Tab with keyboard focus inside a split (first leaf when unset).
    pub split_focus: Option<u64>,
    engine_name: &'static str,
}

impl Session {
    /// Builds the designed starter state: three Spaces with 3, 2 and 1 tabs.
    pub fn starter() -> Self {
        let mut session = Self {
            spaces: Vec::new(),
            active_space: 0,
            split: None,
            split_focus: None,
            engine_name: "CEF",
        };
        session.push_seed_space(
            "Studio",
            SpaceColor::Amber,
            "Daily browsing, active tabs and projects.",
            &[
                NEWTAB_URL.to_owned(),
                ENGINE_URL.to_owned(),
                SETTINGS_URL.to_owned(),
            ],
        );
        session.push_seed_space(
            "Research",
            SpaceColor::Teal,
            "CEF notes, engine status and reading.",
            &[NEWTAB_URL.to_owned(), "https://example.com/".to_owned()],
        );
        session.push_seed_space(
            "Personal",
            SpaceColor::Violet,
            "A quiet corner for everything else.",
            &[NEWTAB_URL.to_owned()],
        );
        session
    }

    fn push_seed_space(
        &mut self,
        name: &str,
        color: SpaceColor,
        description: &str,
        urls: &[String],
    ) {
        let mut tabs = Vec::with_capacity(urls.len());
        for url in urls {
            let id = allocate_tab_id();
            tabs.push(Tab::new(id, url.clone(), self.engine_name));
        }
        // Only the FIRST seeded Space (Studio) is legacy-global;
        // it keeps the pre-R4d global CEF context + plain
        // permission hosts so existing logins/storage stay valid.
        let legacy_global = self.spaces.is_empty();
        self.spaces.push(Space {
            id: allocate_space_id(),
            legacy_global,
            name: name.to_owned(),
            color,
            description: description.to_owned(),
            tabs,
            active_tab: 0,
        });
    }

    pub fn active_space(&self) -> &Space {
        self.spaces
            .get(self.active_space)
            .unwrap_or(&self.spaces[0])
    }

    pub fn active_space_mut(&mut self) -> &mut Space {
        let index = self.active_space.min(self.spaces.len().saturating_sub(1));
        &mut self.spaces[index]
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.active_space().active_tab()
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        let space = self.active_space_mut();
        let index = space.active_tab.min(space.tabs.len().saturating_sub(1));
        space.tabs.get_mut(index)
    }

    pub fn total_tabs(&self) -> usize {
        self.spaces.iter().map(|space| space.tabs.len()).sum()
    }

    /// Opens a fresh private New Tab in the active Space and selects it.
    pub fn new_private_tab(&mut self) -> u64 {
        let id = allocate_tab_id();
        let engine_name = self.engine_name;
        let mut tab = Tab::new(id, NEWTAB_URL.to_owned(), engine_name);
        tab.private = true;
        let space = self.active_space_mut();
        space.tabs.push(tab);
        space.active_tab = space.tabs.len().saturating_sub(1);
        id
    }

    /// Opens a fresh New Tab in the active Space and selects it.
    pub fn new_tab(&mut self) -> u64 {
        let id = allocate_tab_id();
        let engine_name = self.engine_name;
        let space = self.active_space_mut();
        space
            .tabs
            .push(Tab::new(id, NEWTAB_URL.to_owned(), engine_name));
        space.active_tab = space.tabs.len().saturating_sub(1);
        id
    }

    /// Adopts a CEF-created popup browser as a tab in the opener tab's Space.
    /// `id` was allocated engine-side (see `allocate_tab_id`); duplicate ids
    /// are ignored. The popup tab is selected only when `activate` is set
    /// (foreground dispositions); background popups stay unselected.
    pub fn open_popup_tab(
        &mut self,
        id: u64,
        opener_tab_id: u64,
        url: String,
        activate: bool,
        private: bool,
    ) {
        if self
            .spaces
            .iter()
            .any(|space| space.tabs.iter().any(|tab| tab.id == id))
        {
            return;
        }
        let space_index = self
            .spaces
            .iter()
            .position(|space| space.tabs.iter().any(|tab| tab.id == opener_tab_id))
            .unwrap_or_else(|| self.active_space.min(self.spaces.len().saturating_sub(1)));
        let engine_name = self.engine_name;
        let Some(space) = self.spaces.get_mut(space_index) else {
            return;
        };
        if activate {
            self.active_space = space_index;
        }
        let mut tab = Tab::new(id, url, engine_name);
        tab.private = private;
        space.tabs.push(tab);
        if activate {
            space.active_tab = space.tabs.len().saturating_sub(1);
        }
    }

    /// Opens a new tab at `url` in the active Space and selects it
    /// (context-menu "Open link in new tab"). `private` inherits the
    /// source tab's privacy (context-menu opens from a private tab
    /// stay private).
    pub fn new_tab_with_url(&mut self, url: String, private: bool) -> u64 {
        let id = allocate_tab_id();
        let engine_name = self.engine_name;
        let mut tab = Tab::new(id, url, engine_name);
        tab.private = private;
        let space = self.active_space_mut();
        space.tabs.push(tab);
        space.active_tab = space.tabs.len().saturating_sub(1);
        id
    }

    /// Records which engine backend labels the internal `tessera://engine` page.
    pub fn set_engine_name(&mut self, engine_name: &'static str) {
        self.engine_name = engine_name;
        for space in &mut self.spaces {
            for tab in &mut space.tabs {
                tab.engine_name = engine_name;
                if parse_tessera_url(&tab.url) == Some(InternalPage::Engine) {
                    tab.title = title_for_url_with_engine(&tab.url, engine_name);
                }
            }
        }
    }

    pub fn select_tab(&mut self, index: usize) {
        let space = self.active_space_mut();
        if index < space.tabs.len() {
            space.active_tab = index;
        }
    }

    /// Mark a tab's last-active time (activation/navigation) and clear
    /// its discarded flag (it is being shown again). Active tab only is
    /// the normal caller; any tab works for tests.
    pub fn touch_tab(&mut self, tab_id: u64, now_ms: i64) {
        for space in &mut self.spaces {
            for tab in &mut space.tabs {
                if tab.id == tab_id {
                    tab.last_active_ms = now_ms;
                    tab.discarded = false;
                    return;
                }
            }
        }
    }

    /// Toggle a tab's pinned flag (R4a). Returns the new value.
    pub fn toggle_pinned(&mut self, tab_id: u64) -> Option<bool> {
        for space in &mut self.spaces {
            for tab in &mut space.tabs {
                if tab.id == tab_id {
                    tab.pinned = !tab.pinned;
                    return Some(tab.pinned);
                }
            }
        }
        None
    }

    /// All tabs with their lifecycle inputs + ids (arg names kept
    /// explicit so the shell's policy pass stays pure and testable).
    pub fn lifecycle_snapshot(&self) -> Vec<(u64, TabLifecycle)> {
        let split_leaves = self
            .split
            .as_ref()
            .map(|tree| tree.leaves())
            .unwrap_or_default();
        let mut out = Vec::new();
        for (space_index, space) in self.spaces.iter().enumerate() {
            for (tab_index, tab) in space.tabs.iter().enumerate() {
                let is_active = space_index == self.active_space
                    && tab_index == space.active_tab.min(space.tabs.len().saturating_sub(1));
                out.push((
                    tab.id,
                    TabLifecycle {
                        is_active,
                        private: tab.private,
                        pinned: tab.pinned,
                        audible: tab.audible,
                        discarded: tab.discarded,
                        last_active_ms: tab.last_active_ms,
                        in_split: split_leaves.contains(&tab.id),
                    },
                ));
            }
        }
        out
    }

    /// Switches Space and selects a tab index inside it (Space-aware tab
    /// selection used by the session tests and future tab-strip features).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn switch_tab_in_space(&mut self, space_index: usize, tab_index: usize) {
        if let Some(space) = self.spaces.get_mut(space_index) {
            if tab_index < space.tabs.len() {
                space.active_tab = tab_index;
                self.active_space = space_index;
            }
        }
    }

    /// Snapshot of the tab at `index` in the active Space (for the
    /// archive-on-close path). None when out of range.
    pub fn tab_at(&self, index: usize) -> Option<Tab> {
        self.active_space().tabs.get(index).cloned()
    }

    /// Snapshot of a tab by id in any Space (archive-on-close for
    /// page-initiated closes). None when absent.
    pub fn tab_by_id(&self, id: u64) -> Option<Tab> {
        self.spaces
            .iter()
            .flat_map(|space| &space.tabs)
            .find(|tab| tab.id == id)
            .cloned()
    }

    /// Index of the Space containing `id`, if any (R4d isolation keying).
    pub fn space_index_of_tab(&self, id: u64) -> Option<usize> {
        self.spaces
            .iter()
            .position(|space| space.tabs.iter().any(|tab| tab.id == id))
    }

    /// Name of the Space containing `id` (display/archive use).
    pub fn space_name_of_tab(&self, id: u64) -> Option<String> {
        self.space_index_of_tab(id)
            .map(|index| self.spaces[index].name.clone())
    }

    /// Stable isolation key of the Space containing `tab_id` (F1):
    /// `id:<n>` for isolated Spaces, empty for the legacy-global
    /// Space and for unknown tabs (both mean: global context).
    pub fn space_key_of_tab(&self, tab_id: u64) -> String {
        match self.space_index_of_tab(tab_id) {
            Some(index) if !self.spaces[index].legacy_global => {
                space_isolation_key(self.spaces[index].id)
            }
            _ => String::new(),
        }
    }

    /// Rename a Space by index (F1). Renames are free: isolation keys
    /// on the stable id, so cookies/permissions/contexts are untouched.
    /// Empty/whitespace-only names are rejected (returns false).
    pub fn rename_space(&mut self, index: usize, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let Some(space) = self.spaces.get_mut(index) else {
            return false;
        };
        space.name = name.to_owned();
        true
    }

    /// Creates a Space with one fresh New Tab (step 5). Returns the
    /// new Space's index; the active Space is unchanged (callers
    /// select it via `switch_space`). Blank names and the
    /// restore-safe cap ([`MAX_SPACES`]) are rejected without
    /// mutating. The seed tab is an invariant: `serialize_session`
    /// drops tab-less Spaces and restore rejects them.
    pub fn create_space(&mut self, name: &str) -> Option<usize> {
        let name = name.trim();
        if name.is_empty() || self.spaces.len() >= MAX_SPACES {
            return None;
        }
        let color = self
            .spaces
            .last()
            .map_or(SpaceColor::Amber, |space| space.color.next());
        let tab = Tab::new(allocate_tab_id(), NEWTAB_URL.to_owned(), self.engine_name);
        self.spaces.push(Space {
            id: allocate_space_id(),
            legacy_global: false,
            name: name.to_owned(),
            color,
            description: String::new(),
            tabs: vec![tab],
            active_tab: 0,
        });
        Some(self.spaces.len() - 1)
    }

    /// Deletes a Space and its tabs (step 5). Refuses the last Space
    /// (the session must never be empty) and out-of-range indices.
    /// Splits referencing the removed Space's tabs (or any split
    /// when the active Space is deleted) are cleared; the active
    /// index is adjusted to keep pointing at a live Space.
    pub fn delete_space(&mut self, index: usize) -> bool {
        if self.spaces.len() <= 1 || index >= self.spaces.len() {
            return false;
        }
        let removed_tab_ids: std::collections::HashSet<u64> =
            self.spaces[index].tabs.iter().map(|tab| tab.id).collect();
        let was_active = index == self.active_space;
        let split_references_removed = self
            .split
            .as_ref()
            .is_some_and(|tree| tree.leaves().iter().any(|id| removed_tab_ids.contains(id)));
        self.spaces.remove(index);
        if was_active || split_references_removed {
            self.split = None;
            self.split_focus = None;
        }
        if index < self.active_space {
            self.active_space -= 1;
        } else if was_active {
            self.active_space = index.min(self.spaces.len() - 1);
        }
        true
    }

    /// Drop `tab_id` from the split tree (R4b): a tree reduced to one
    /// leaf clears the split entirely; focus falls back to the first
    /// remaining leaf.
    fn remove_from_split(&mut self, tab_id: u64) {
        if let Some(tree) = &mut self.split {
            tree.remove(tab_id);
        }
        if matches!(self.split, Some(SplitTree::Leaf(_))) {
            self.split = None;
            self.split_focus = None;
        } else if self.split_focus == Some(tab_id) {
            self.split_focus = self
                .split
                .as_ref()
                .and_then(|tree| tree.leaves().first().copied());
        }
    }

    /// Closes a tab. Closing the only tab replaces it with a fresh New Tab so
    /// the shell never shows an empty window. Returns the closed tab's title.
    pub fn close_tab(&mut self, index: usize) -> Option<String> {
        if index >= self.active_space().tabs.len() {
            return None;
        }
        let closed_id = self.active_space().tabs[index].id;
        self.remove_from_split(closed_id);
        if self.active_space().tabs.len() == 1 {
            let id = allocate_tab_id();
            let engine_name = self.engine_name;
            let space = self.active_space_mut();
            let title = space.tabs[0].title.clone();
            space.tabs[0] = Tab::new(id, NEWTAB_URL.to_owned(), engine_name);
            space.active_tab = 0;
            return Some(title);
        }
        let space = self.active_space_mut();
        let title = space.tabs[index].title.clone();
        space.tabs.remove(index);
        if index < space.active_tab {
            space.active_tab = space.active_tab.saturating_sub(1);
        } else if index == space.active_tab {
            space.active_tab = index.min(space.tabs.len().saturating_sub(1));
        }
        Some(title)
    }

    /// Closes a tab by id in any Space (page-initiated `window.close()`).
    /// Closing a Space's only tab replaces it with a fresh New Tab, mirroring
    /// `close_tab`. Returns the closed tab's title.
    pub fn close_tab_by_id(&mut self, id: u64) -> Option<String> {
        self.remove_from_split(id);
        let space_index = self
            .spaces
            .iter()
            .position(|space| space.tabs.iter().any(|tab| tab.id == id))?;
        let (title, replacement) = {
            let space = &self.spaces[space_index];
            let index = space.tabs.iter().position(|tab| tab.id == id)?;
            let title = space.tabs[index].title.clone();
            let replacement = (space.tabs.len() == 1)
                .then(|| Tab::new(allocate_tab_id(), NEWTAB_URL.to_owned(), self.engine_name));
            (title, replacement)
        };
        let space = &mut self.spaces[space_index];
        if let Some(fresh) = replacement {
            space.tabs[0] = fresh;
            space.active_tab = 0;
            return Some(title);
        }
        let index = space.tabs.iter().position(|tab| tab.id == id)?;
        space.tabs.remove(index);
        if index < space.active_tab {
            space.active_tab = space.active_tab.saturating_sub(1);
        } else if index == space.active_tab {
            space.active_tab = index.min(space.tabs.len().saturating_sub(1));
        }
        Some(title)
    }

    pub fn cycle_tab(&mut self, forward: bool) {
        let space = self.active_space_mut();
        let count = space.tabs.len();
        if count <= 1 {
            return;
        }
        let current = space.active_tab.min(count - 1);
        space.active_tab = if forward {
            (current + 1) % count
        } else {
            (current + count - 1) % count
        };
    }

    pub fn switch_space(&mut self, index: usize) {
        if index < self.spaces.len() {
            self.active_space = index;
        }
    }

    /// Switches to a Space and opens a New Tab there (used by Space cards).
    pub fn open_space_with_new_tab(&mut self, index: usize) {
        if index < self.spaces.len() {
            self.active_space = index;
            self.new_tab();
        }
    }

    pub fn navigate_active(&mut self, url: String) {
        if let Some(tab) = self.active_tab_mut() {
            tab.navigate(url);
        }
    }

    pub fn go_back(&mut self) -> bool {
        self.active_tab_mut().is_some_and(Tab::go_back)
    }

    pub fn go_forward(&mut self) -> bool {
        self.active_tab_mut().is_some_and(Tab::go_forward)
    }

    pub fn reload_active(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.reload();
        }
    }

    pub fn can_go_back(&self) -> bool {
        self.active_tab().is_some_and(Tab::can_go_back)
    }

    pub fn can_go_forward(&self) -> bool {
        self.active_tab().is_some_and(Tab::can_go_forward)
    }

    pub fn active_url(&self) -> &str {
        self.active_tab().map_or(NEWTAB_URL, |tab| tab.url.as_str())
    }

    /// Applies the URL and title committed by the attached web engine to the
    /// active tab. A URL that only differs in canonical form (for example a
    /// trailing slash) updates the existing history entry in place; a
    /// genuinely different URL is recorded as a navigation (link click or
    /// redirect). Nothing is applied while a load is pending.
    pub fn sync_active_tab_from_engine(
        &mut self,
        url: &str,
        title: Option<&str>,
        pending: bool,
    ) -> bool {
        if pending {
            return false;
        }
        let engine_name = self.engine_name;
        let Some(tab) = self.active_tab_mut() else {
            return false;
        };
        let mut changed = false;
        if same_url(&tab.url, url) {
            if tab.url != url {
                let previous = tab.url.clone();
                tab.url = url.to_owned();
                for entry in &mut tab.history {
                    if *entry == previous {
                        *entry = url.to_owned();
                    }
                }
                changed = true;
            }
        } else {
            let keep = tab.history_index.saturating_add(1).min(tab.history.len());
            tab.history.truncate(keep);
            tab.history.push(url.to_owned());
            tab.history_index = tab.history.len().saturating_sub(1);
            tab.url = url.to_owned();
            tab.title = title_for_url_with_engine(url, engine_name);
            changed = true;
        }
        if let Some(title) = title.map(str::trim).filter(|title| !title.is_empty()) {
            if tab.title != title {
                tab.title = title.to_owned();
                changed = true;
            }
        }
        changed
    }
}

/// Serialize the session (Spaces, tabs, per-tab history, selection) to
/// the JSON blob stored in the profile DB. Tab ids are process-local
/// and intentionally not persisted; restore allocates fresh ones.
pub fn serialize_session(session: &Session) -> String {
    // Private tabs are session-only: excluded from the blob entirely
    // (and spaces left empty by the filter are dropped). The stored
    // active_tab index is recomputed over the kept tabs.
    let mut active_space_out = 0_usize;
    let mut kept_space_count = 0_usize;
    let spaces: Vec<serde_json::Value> = session
        .spaces
        .iter()
        .enumerate()
        .filter_map(|(space_index, space)| {
            let color = match space.color {
                SpaceColor::Amber => "amber",
                SpaceColor::Teal => "teal",
                SpaceColor::Violet => "violet",
            };
            let kept: Vec<&Tab> = space.tabs.iter().filter(|tab| !tab.private).collect();
            if kept.is_empty() {
                return None;
            }
            if space_index == session.active_space {
                active_space_out = kept_space_count;
            }
            kept_space_count += 1;
            let active_tab = space
                .active_tab()
                .and_then(|active| kept.iter().position(|tab| tab.id == active.id))
                .unwrap_or(0);
            Some(serde_json::json!({
                "id": space.id,
                "legacy_global": space.legacy_global,
                "name": space.name,
                "color": color,
                "description": space.description,
                "active_tab": active_tab,
                "tabs": kept.iter().map(|tab| serde_json::json!({
                    "id": tab.id,
                    "url": tab.url,
                    "title": tab.title,
                    "history": tab.history,
                    "history_index": tab.history_index,
                    "zoom_level": tab.zoom_level,
                    "pinned": tab.pinned,
                })).collect::<Vec<_>>(),
            }))
        })
        .collect();
    serde_json::json!({
        // v2 (R4c): adds split/split_focus + per-tab ids.
        // v3 (F1): adds stable per-Space `id`. The reader accepts
        // v1 | v2 | v3 (older blobs simply lack the new fields).
        "v": 3,
        "active_space": active_space_out,
        "spaces": spaces,
        "split": session.split.as_ref().map(split_to_json),
        "split_focus": session.split_focus,
    })
    .to_string()
}

fn split_to_json(tree: &SplitTree) -> serde_json::Value {
    match tree {
        SplitTree::Leaf(id) => serde_json::json!({ "leaf": id }),
        SplitTree::Node {
            vertical,
            ratio,
            children,
        } => serde_json::json!({
            "vertical": vertical,
            "ratio": ratio,
            "children": children.iter().map(split_to_json).collect::<Vec<_>>(),
        }),
    }
}

fn remap_split_ids(tree: SplitTree, map: &HashMap<u64, u64>) -> SplitTree {
    match tree {
        SplitTree::Leaf(old) => SplitTree::Leaf(map.get(&old).copied().unwrap_or(old)),
        SplitTree::Node {
            vertical,
            ratio,
            children,
        } => SplitTree::Node {
            vertical,
            ratio,
            children: children
                .into_iter()
                .map(|child| remap_split_ids(child, map))
                .collect(),
        },
    }
}

fn split_from_json(value: &serde_json::Value, depth: usize) -> Option<SplitTree> {
    if depth > 8 {
        return None;
    }
    if let Some(id) = value.get("leaf").and_then(|v| v.as_u64()) {
        return Some(SplitTree::Leaf(id));
    }
    let vertical = value.get("vertical")?.as_bool()?;
    let ratio = value.get("ratio")?.as_f64()? as f32;
    let children_json = value.get("children")?.as_array()?;
    if children_json.is_empty() || children_json.len() > 4 {
        return None;
    }
    let mut children = Vec::with_capacity(children_json.len());
    for child in children_json {
        children.push(split_from_json(child, depth + 1)?);
    }
    Some(SplitTree::Node {
        vertical,
        ratio: ratio.clamp(0.05, 0.95),
        children,
    })
}

/// Inverse of `serialize_session`. Any structural problem (unparseable
/// JSON, missing/oversized fields) yields `None` so the caller falls
/// back to the starter session — a corrupt blob must never wedge or
/// partially restore. Restored web tabs keep their URLs but get no
/// browser until activated (engine reconcile creates it lazily).
pub fn restore_session(blob: &str) -> Option<Session> {
    restore_session_policy(blob, RestorePolicy::ActiveOnly)
}

/// F13 policy restore: every tab returns discarded (URL+title kept);
/// tabs that `restore_loads_live` (active tab of active Space, or all
/// under `All`) come back non-discarded so the shell creates their
/// browsers at startup. Scroll/form state is never restored.
pub fn restore_session_policy(blob: &str, policy: RestorePolicy) -> Option<Session> {
    if blob.len() > 1_000_000 {
        return None;
    }
    let root: serde_json::Value = serde_json::from_str(blob).ok()?;
    // v1..v3 share the parser (newer fields are optional); any
    // other version rejects the whole blob (never partial-restore).
    if !(1..=3).contains(&root.get("v")?.as_u64()?) {
        return None;
    }
    let spaces_json = root.get("spaces")?.as_array()?;
    if spaces_json.is_empty() || spaces_json.len() > MAX_SPACES {
        return None;
    }
    // old serialized tab id -> freshly allocated id, for split remap.
    let mut id_map: HashMap<u64, u64> = HashMap::new();
    let mut spaces = Vec::with_capacity(spaces_json.len());
    for space_json in spaces_json {
        let tabs_json = space_json.get("tabs")?.as_array()?;
        if tabs_json.is_empty() || tabs_json.len() > 256 {
            return None;
        }
        let mut tabs = Vec::with_capacity(tabs_json.len());
        for tab_json in tabs_json {
            let url = tab_json.get("url")?.as_str()?.to_owned();
            if url.is_empty() {
                return None;
            }
            let mut history: Vec<String> = tab_json
                .get("history")
                .and_then(|value| value.as_array())
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|entry| entry.as_str().map(ToOwned::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            if history.is_empty() {
                history = vec![url.clone()];
            }
            // Keep the most recent 256 entries (the live end) and shift
            // the index by the same amount so position/URL stay aligned.
            let dropped = history.len().saturating_sub(256);
            if dropped > 0 {
                history.drain(..dropped);
            }
            let history_index = tab_json
                .get("history_index")
                .and_then(|value| value.as_u64())
                .map(|value| (value as usize).saturating_sub(dropped))
                .unwrap_or(history.len() - 1)
                .min(history.len() - 1);
            let title = tab_json
                .get("title")
                .and_then(|value| value.as_str())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| title_for_url_with_engine(&url, "CEF"));
            let zoom_level = tab_json
                .get("zoom_level")
                .and_then(|value| value.as_f64())
                .map(|level| level.clamp(-4.0, 4.0))
                .unwrap_or(0.0);
            let pinned = tab_json
                .get("pinned")
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            let fresh_id = allocate_tab_id();
            if let Some(old_id) = tab_json.get("id").and_then(|v| v.as_u64()) {
                id_map.insert(old_id, fresh_id);
            }
            tabs.push(Tab {
                id: fresh_id,
                title,
                url,
                history,
                history_index,
                zoom_level,
                private: false,
                pinned,
                audible: false,
                // F13: discarded on restore; flipped live below for
                // tabs the policy loads at startup.
                discarded: true,
                last_active_ms: 0,
                engine_name: "CEF",
            });
        }
        let active_tab = space_json
            .get("active_tab")
            .and_then(|value| value.as_u64())
            .map(|value| value as usize)
            .unwrap_or(0)
            .min(tabs.len() - 1);
        // F1: persisted Space ids are kept verbatim (isolation keys
        // must survive restarts); pre-F1 blobs allocate fresh ids
        // (their name-keyed contexts/permissions migrate by the
        // caller's one-time storage migration, see storage.rs).
        let persisted_id = space_json
            .get("id")
            .and_then(|value| value.as_u64())
            .filter(|id| *id != 0);
        let space_id = persisted_id.unwrap_or_else(allocate_space_id);
        observe_space_id(space_id);
        // Legacy-global identity: explicit flag wins; pre-flag
        // blobs mark the Space named "Studio" (migration seed).
        // Only the FIRST such Space may be legacy — a second
        // flagged/named Studio stays a normal isolated Space so
        // the invariant "at most one global Space" always holds.
        // A blob WITH a persisted id but no flag stays isolated:
        // such blobs postdate F1, and by the wiring commit its
        // Studio already ran in the id context — continuity with
        // the latest behavior beats guessing at the older global
        // one (the 0dedb88..3fdf97e window is indistinguishable).
        let space_name = space_json
            .get("name")
            .and_then(|value| value.as_str())
            .unwrap_or("Space")
            .to_owned();
        let legacy_global = !spaces.iter().any(|existing: &Space| existing.legacy_global)
            && (space_json
                .get("legacy_global")
                .and_then(|value| value.as_bool())
                .unwrap_or(false)
                || (persisted_id.is_none() && space_name == LEGACY_SPACE_NAME));
        spaces.push(Space {
            id: space_id,
            legacy_global,
            name: space_name,
            color: match space_json.get("color").and_then(|value| value.as_str()) {
                Some("teal") => SpaceColor::Teal,
                Some("violet") => SpaceColor::Violet,
                _ => SpaceColor::Amber,
            },
            description: space_json
                .get("description")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_owned(),
            tabs,
            active_tab,
        });
    }
    let active_space = root
        .get("active_space")
        .and_then(|value| value.as_u64())
        .map(|value| value as usize)
        .unwrap_or(0)
        .min(spaces.len() - 1);
    // Split tree (optional field): leaves carry OLD ids; remap through
    // id_map to the fresh ids allocated above. Blobs written before
    // ids were serialized have no "id" field per tab, so id_map is
    // empty and the split drops (degrades to unsplit, never partial).
    let split = root
        .get("split")
        .and_then(|value| split_from_json(value, 0))
        .map(|tree| remap_split_ids(tree, &id_map))
        .filter(|tree| {
            let leaves = tree.leaves();
            leaves.len() >= 2
                && leaves
                    .iter()
                    .all(|id| id_map.values().any(|fresh| fresh == id))
        });
    let split_focus = root
        .get("split_focus")
        .and_then(|value| value.as_u64())
        .and_then(|old| id_map.get(&old).copied())
        .filter(|focus| split.as_ref().is_some_and(|tree| tree.contains(*focus)));
    // F13: flip live the tabs the policy loads at startup.
    for (space_index, space) in spaces.iter_mut().enumerate() {
        for (tab_index, tab) in space.tabs.iter_mut().enumerate() {
            let is_active = space_index == active_space && tab_index == space.active_tab;
            if restore_loads_live(policy, is_active) {
                tab.discarded = false;
            }
        }
    }
    Some(Session {
        spaces,
        active_space,
        split,
        split_focus,
        engine_name: "CEF",
    })
}

/// Compare two URL strings by parsed value, falling back to exact text, so
/// `https://example.com` and `https://example.com/` compare equal.
fn same_url(a: &str, b: &str) -> bool {
    match (url::Url::parse(a), url::Url::parse(b)) {
        (Ok(left), Ok(right)) => left == right,
        _ => a == b,
    }
}

/// Maps a parsed omnibox target to the URL stored by the shell. Web and
/// search targets become real addresses requested from the attached engine.
pub fn shell_url_for_target(target: &NavigationTarget) -> String {
    match target {
        NavigationTarget::Internal(page) => page.url(),
        NavigationTarget::Web { url } => url.clone(),
        NavigationTarget::Search { planned_url, .. } => planned_url.clone(),
    }
}

/// Convenience used by tests and pages that need the current search URL.
pub fn planned_url_for_request(request: &PendingRequest, settings: &Settings) -> Option<String> {
    match request.kind {
        PendingKind::Search => Some(build_search_url(settings.search_template(), &request.value)),
        PendingKind::Url => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = "https://duckduckgo.com/?q=%s";

    #[test]
    fn split_tree_round_trips_through_blob_and_drops_stale_leaves() {
        let mut session = Session::starter();
        let first = session.active_space().tabs[0].id;
        let second = session.new_tab_with_url("https://example.com/".to_owned(), false);
        let third = session.new_tab_with_url("https://example.org/".to_owned(), false);
        let mut tree = SplitTree::new(first);
        assert!(tree.add_right(first, second));
        assert!(tree.add_right(second, third));
        session.split = Some(tree);
        session.split_focus = Some(second);
        let blob = serialize_session(&session);
        let restored = restore_session(&blob).expect("restores with split");
        let restored_tree = restored.split.expect("split present");
        // Fresh ids on restore; shape (2 leaves after first collapse
        // check) is what matters: 3 leaves, focus is one of them.
        assert_eq!(restored_tree.leaves().len(), 3);
        assert!(restored.split_focus.is_some());
        // A blob whose split references unknown tab ids drops the split.
        // Corrupt only the split section (replacing the id globally
        // would also rewrite the tab's own id field and remap cleanly).
        let mut value: serde_json::Value = serde_json::from_str(&blob).expect("blob parses");
        value["split"]["children"][0]["leaf"] = serde_json::json!(999_999_999);
        let bogus = value.to_string();
        let restored2 = restore_session(&bogus).expect("restores without split");
        assert!(restored2.split.is_none());
        let _ = first;
    }

    #[test]
    fn split_tree_add_remove_collapse() {
        let mut tree = SplitTree::new(1);
        assert!(tree.add_right(1, 2));
        assert_eq!(tree.leaves(), vec![1, 2]);
        assert!(tree.add_right(2, 3));
        assert_eq!(tree.leaves(), vec![1, 2, 3]);
        assert!(!tree.add_right(99, 4), "missing leaf rejected");
        assert!(!tree.add_right(1, 2), "duplicate rejected");
        assert!(tree.remove(2));
        assert_eq!(tree.leaves(), vec![1, 3]);
        assert!(tree.remove(1));
        assert_eq!(tree, SplitTree::Leaf(3));
        assert!(!tree.remove(3), "last leaf cannot be removed");
        assert!(!tree.remove(42));
    }

    #[test]
    fn closing_a_tab_removes_it_from_the_split() {
        let mut session = Session::starter();
        let first = session.active_space().tabs[0].id;
        let second = session.new_tab_with_url("https://example.com/".to_owned(), false);
        let third = session.new_tab_with_url("https://example.org/".to_owned(), false);
        let mut tree = SplitTree::new(first);
        assert!(tree.add_right(first, second));
        assert!(tree.add_right(second, third));
        session.split = Some(tree);
        session.split_focus = Some(second);
        // Closing the focused leaf: focus falls back, split survives.
        assert!(session.close_tab_by_id(second).is_some());
        let tree = session.split.as_ref().expect("split survives");
        assert_eq!(tree.leaves().len(), 2);
        assert_ne!(session.split_focus, Some(second));
        // Closing down to one leaf clears the split.
        assert!(session.close_tab_by_id(third).is_some());
        assert!(session.split.is_none());
        assert!(session.split_focus.is_none());
        // Lifecycle snapshot flags split leaves (discard exemption).
        let mut session2 = Session::starter();
        let a = session2.active_space().tabs[0].id;
        let b = session2.new_tab_with_url("https://example.com/".to_owned(), false);
        let mut tree2 = SplitTree::new(a);
        assert!(tree2.add_right(a, b));
        session2.split = Some(tree2);
        let flags: Vec<bool> = session2
            .lifecycle_snapshot()
            .into_iter()
            .filter(|(id, _)| *id == a || *id == b)
            .map(|(_, lifecycle)| lifecycle.in_split)
            .collect();
        assert_eq!(flags, vec![true, true]);
    }

    #[test]
    fn space_name_of_tab_and_permission_scoping() {
        let session = Session::starter();
        let studio_tab = session.active_space().tabs[0].id;
        assert_eq!(
            session.space_name_of_tab(studio_tab).as_deref(),
            Some("Studio")
        );
        assert_eq!(session.space_name_of_tab(u64::MAX), None);
        let research_tab = session.spaces[1].tabs[0].id;
        assert_eq!(
            session.space_name_of_tab(research_tab).as_deref(),
            Some("Research")
        );
        // F1: isolated Spaces key by stable id across renames; the
        // legacy-global Studio Space yields an EMPTY key (global
        // context + plain permission hosts) — never "id:0".
        let studio_key = session.space_key_of_tab(studio_tab);
        let research_key = session.space_key_of_tab(research_tab);
        assert_eq!(studio_key, "", "legacy Studio keeps global treatment");
        assert!(research_key.starts_with("id:") && research_key != "id:0");
        assert_ne!(studio_key, research_key);
        assert_eq!(session.space_key_of_tab(u64::MAX), "");
        // Legacy/unknown keys keep plain (pre-F1) permission hosts.
        assert_eq!(
            permission_db_host("", "https://example.com"),
            "https://example.com"
        );
        assert_eq!(
            permission_db_host("id:0", "https://example.com"),
            "https://example.com"
        );
        assert_eq!(
            permission_db_host(&research_key, "https://example.com"),
            format!("{research_key}\u{1f}https://example.com")
        );
        // Legacy name-keyed helper retained for one-time migration.
        assert_eq!(
            legacy_permission_db_host("Studio", "https://example.com"),
            "https://example.com"
        );
        assert_eq!(
            legacy_permission_db_host("Research", "https://example.com"),
            "Research\u{1f}https://example.com"
        );
    }

    #[test]
    fn space_ids_survive_round_trip_and_rename_keeps_key() {
        let session = Session::starter();
        let ids_before: Vec<u64> = session.spaces.iter().map(|s| s.id).collect();
        assert!(ids_before.iter().all(|id| *id != 0));
        assert!(ids_before.windows(2).all(|w| w[0] != w[1]));
        let blob = serialize_session(&session);
        let restored = restore_session(&blob).expect("restores");
        let ids_after: Vec<u64> = restored.spaces.iter().map(|s| s.id).collect();
        assert_eq!(ids_before, ids_after, "persisted ids kept verbatim");
        // Rename: name changes, id (and therefore isolation key) does not.
        let mut renamed = restored;
        let key_before = renamed.spaces[1].id;
        assert!(renamed.rename_space(1, "Deep Work"));
        assert_eq!(renamed.spaces[1].name, "Deep Work");
        assert_eq!(renamed.spaces[1].id, key_before);
        assert!(!renamed.rename_space(1, "   "), "blank names rejected");
        assert!(!renamed.rename_space(99, "Nope"), "missing space rejected");
        assert_eq!(renamed.spaces[1].name, "Deep Work");
    }

    #[test]
    fn create_space_adds_seeded_space_without_changing_active() {
        let mut session = Session::starter();
        let active_before = session.active_space;
        let last_color = session.spaces.last().expect("starter space").color;
        let index = session.create_space("  Focus  ").expect("creates");
        assert_eq!(index, 3);
        assert_eq!(session.spaces.len(), 4);
        assert_eq!(
            session.active_space, active_before,
            "caller selects explicitly"
        );
        let created = &session.spaces[index];
        assert_eq!(created.name, "Focus");
        assert_ne!(created.id, 0);
        assert!(session.spaces[..index].iter().all(|s| s.id != created.id));
        assert_eq!(
            created.color,
            last_color.next(),
            "color cycles from last space"
        );
        assert_eq!(
            created.tabs.len(),
            1,
            "seed tab keeps serialize/restore valid"
        );
        assert_eq!(created.tabs[0].url, NEWTAB_URL);
        assert_eq!(created.active_tab, 0);
        assert!(created.description.is_empty());
        // Serialized blob restores with the new Space present.
        let blob = serialize_session(&session);
        let restored = restore_session(&blob).expect("created space restores");
        assert_eq!(restored.spaces.len(), 4);
        assert_eq!(restored.spaces[index].name, "Focus");
        assert_eq!(restored.spaces[index].id, created.id);
    }

    #[test]
    fn create_space_rejects_blank_and_cap_without_mutating() {
        let mut session = Session::starter();
        let before = session.clone();
        assert_eq!(session.create_space("   "), None);
        assert_eq!(session, before, "blank create must not mutate");
        while session.spaces.len() < MAX_SPACES {
            session.create_space("Filler").expect("below cap");
        }
        assert_eq!(session.spaces.len(), MAX_SPACES);
        let before_cap = session.clone();
        assert_eq!(session.create_space("Overflow"), None);
        assert_eq!(session, before_cap, "cap create must not mutate");
        // Restore accepts exactly MAX_SPACES (same guard constant).
        let blob = serialize_session(&session);
        let restored = restore_session(&blob).expect("cap-sized blob restores");
        assert_eq!(restored.spaces.len(), MAX_SPACES);
    }

    #[test]
    fn delete_space_guards_last_and_adjusts_active() {
        let mut session = Session::starter();
        let first_id = session.spaces[0].id;
        let second_id = session.spaces[1].id;
        let third_id = session.spaces[2].id;
        // Out-of-range and last-space guards.
        assert!(!session.delete_space(99));
        // Delete a space before the active one: active follows its Space.
        session.switch_space(2);
        assert!(session.delete_space(0));
        assert_eq!(session.spaces.len(), 2);
        assert_eq!(session.active_space(), &session.spaces[1]);
        assert_eq!(session.active_space().id, third_id);
        // Delete the active space: neighbor takes over.
        assert!(session.delete_space(1));
        assert_eq!(session.spaces.len(), 1);
        assert_eq!(session.spaces[0].id, second_id);
        assert_eq!(session.active_space, 0);
        // Last space is refused; session stays valid and serializable.
        assert!(!session.delete_space(0));
        assert_eq!(session.spaces.len(), 1);
        let blob = serialize_session(&session);
        let restored = restore_session(&blob).expect("single-space blob restores");
        assert_eq!(restored.spaces.len(), 1);
        assert_eq!(restored.spaces[0].id, second_id);
        let _ = first_id;
    }

    #[test]
    fn delete_space_clears_split_referencing_it_but_keeps_unrelated_split() {
        let mut session = Session::starter();
        let a_tab = session.spaces[0].tabs[0].id;
        let b_tab = session.spaces[1].tabs[0].id;
        let other_tab = session.new_tab_with_url("https://example.org/".to_owned(), false);
        // Split across spaces 0 and 1 (pre-existing switch_space state).
        let mut tree = SplitTree::new(a_tab);
        assert!(tree.add_right(a_tab, b_tab));
        assert!(tree.add_right(a_tab, other_tab));
        session.split = Some(tree);
        session.split_focus = Some(b_tab);
        // Deleting an unrelated space keeps the split.
        assert!(session.delete_space(2));
        assert!(session.split.is_some(), "unrelated delete keeps split");
        assert_eq!(session.split_focus, Some(b_tab));
        // Deleting a split-referenced space clears split + focus.
        assert!(session.delete_space(1));
        assert!(session.split.is_none(), "referenced delete clears split");
        assert!(session.split_focus.is_none());
        // Deleting the active space also clears any split.
        let mut session = Session::starter();
        let t0 = session.spaces[0].tabs[0].id;
        let t1 = session.new_tab_with_url("https://example.net/".to_owned(), false);
        let mut tree = SplitTree::new(t0);
        assert!(tree.add_right(t0, t1));
        session.split = Some(tree);
        session.split_focus = Some(t0);
        session.switch_space(0);
        assert!(session.delete_space(0));
        assert!(session.split.is_none(), "active delete clears split");
        assert!(session.split_focus.is_none());
    }

    #[test]
    fn space_color_cycles_among_three() {
        assert_eq!(SpaceColor::Amber.next(), SpaceColor::Teal);
        assert_eq!(SpaceColor::Teal.next(), SpaceColor::Violet);
        assert_eq!(SpaceColor::Violet.next(), SpaceColor::Amber);
    }

    #[test]
    fn pre_f1_blob_gets_fresh_space_ids() {
        // Hand-built v2 blob (no per-space id): restore must allocate
        // fresh nonzero ids instead of failing.
        let blob = r#"{"v":2,"active_space":0,"spaces":[{"name":"Studio","color":"amber","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]}]}"#;
        let restored = restore_session(blob).expect("v2 blob restores");
        assert_eq!(restored.spaces.len(), 1);
        assert_ne!(restored.spaces[0].id, 0);
        // Migration seed: the pre-F1 "Studio" Space is legacy-global.
        assert!(
            restored.spaces[0].legacy_global,
            "pre-F1 Studio must restore as legacy-global (global context)"
        );
        assert_eq!(
            restored.space_key_of_tab(restored.spaces[0].tabs[0].id),
            "",
            "legacy Space yields no isolation key"
        );
    }

    #[test]
    fn legacy_global_identity_survives_round_trip_and_rename() {
        let session = Session::starter();
        assert!(session.spaces[0].legacy_global, "starter Studio is legacy");
        assert!(
            !session.spaces[1].legacy_global && !session.spaces[2].legacy_global,
            "only the first starter Space is legacy"
        );
        assert_eq!(session.spaces.iter().filter(|s| s.legacy_global).count(), 1);
        let blob = serialize_session(&session);
        let restored = restore_session(&blob).expect("restores");
        assert!(restored.spaces[0].legacy_global, "flag persisted");
        assert_eq!(
            restored.spaces.iter().filter(|s| s.legacy_global).count(),
            1
        );
        // Renaming the legacy Space keeps its global identity (key
        // stays empty); isolated Spaces keep id:<n> keys.
        let mut renamed = restored;
        assert!(renamed.rename_space(0, "Renamed Studio"));
        assert!(renamed.spaces[0].legacy_global, "rename keeps legacy flag");
        assert_eq!(
            renamed.space_key_of_tab(renamed.spaces[0].tabs[0].id),
            "",
            "renamed legacy Space still global"
        );
        assert_eq!(
            renamed.space_key_of_tab(renamed.spaces[1].tabs[0].id),
            space_isolation_key(renamed.spaces[1].id)
        );
        // Created Spaces are never legacy.
        let index = renamed.create_space("Fresh").expect("creates");
        assert!(!renamed.spaces[index].legacy_global);
        // Rename survives PERSISTENCE too (re-serialize after rename).
        let blob2 = serialize_session(&renamed);
        let restored2 = restore_session(&blob2).expect("restores renamed");
        assert!(
            restored2.spaces[0].legacy_global,
            "flag survives rename+persist"
        );
        assert_eq!(restored2.spaces[0].name, "Renamed Studio");
        assert_eq!(
            restored2.space_key_of_tab(restored2.spaces[0].tabs[0].id),
            ""
        );
    }

    #[test]
    fn v3_blob_with_id_but_no_flag_restores_isolated() {
        // Intentional: id-present Studio without the flag stays
        // isolated (continuity with latest behavior; see restore).
        let blob = r#"{"v":3,"active_space":0,"spaces":[{"id":7,"name":"Studio","color":"amber","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]}]}"#;
        let restored = restore_session(blob).expect("v3 blob restores");
        assert!(!restored.spaces[0].legacy_global);
        assert_eq!(
            restored.space_key_of_tab(restored.spaces[0].tabs[0].id),
            "id:7"
        );
    }

    #[test]
    fn crafted_double_legacy_blob_keeps_at_most_one_global() {
        // 1st: pre-F1 Studio (no id) qualifies by name seed.
        // 2nd: explicit flag — must be dropped (at-most-one).
        let blob = r#"{"v":3,"active_space":0,"spaces":[{"name":"Studio","color":"amber","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]},{"id":9,"legacy_global":true,"name":"Second","color":"teal","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]}]}"#;
        let restored = restore_session(blob).expect("crafted blob restores");
        assert_eq!(
            restored.spaces.iter().filter(|s| s.legacy_global).count(),
            1,
            "at most one legacy Space"
        );
        assert!(
            restored.spaces[0].legacy_global,
            "first qualifying Space wins"
        );
        assert!(!restored.spaces[1].legacy_global);
        assert_eq!(
            restored.space_key_of_tab(restored.spaces[1].tabs[0].id),
            "id:9"
        );
    }

    #[test]
    fn lifecycle_predicates_respect_exemptions() {
        let base = TabLifecycle {
            is_active: false,
            private: false,
            pinned: false,
            audible: false,
            discarded: false,
            last_active_ms: 1_000,
            in_split: false,
        };
        let now = 1_000 + 31 * 60_000;
        assert!(should_auto_archive(base, now, 30 * 60_000));
        assert!(should_discard(base, now, 30 * 60_000));
        // Each exemption blocks both.
        for exempt in [
            TabLifecycle {
                is_active: true,
                ..base
            },
            TabLifecycle {
                private: true,
                ..base
            },
            TabLifecycle {
                pinned: true,
                ..base
            },
            TabLifecycle {
                audible: true,
                ..base
            },
            TabLifecycle {
                in_split: true,
                ..base
            },
        ] {
            assert!(!should_auto_archive(exempt, now, 30 * 60_000));
            assert!(!should_discard(exempt, now, 30 * 60_000));
        }
        // Unknown last-active never fires; already-discarded never re-fires.
        assert!(!should_discard(
            TabLifecycle {
                last_active_ms: 0,
                ..base
            },
            now,
            60_000
        ));
        assert!(!should_discard(
            TabLifecycle {
                discarded: true,
                ..base
            },
            now,
            60_000
        ));
        // Touch clears discarded and stamps activity.
        let mut session = Session::starter();
        let id = session.new_tab();
        session.touch_tab(id, 42);
        let tab = session.tab_by_id(id).expect("touched tab");
        assert_eq!(tab.last_active_ms, 42);
        assert!(!tab.discarded);
        assert_eq!(session.toggle_pinned(id), Some(true));
        assert_eq!(session.toggle_pinned(id), Some(false));
    }

    #[test]
    fn private_tabs_are_excluded_from_session_blob() {
        let mut session = Session::starter();
        session.new_private_tab();
        let blob = serialize_session(&session);
        assert!(
            !blob.contains("private"),
            "blob leaked private marker: {blob}"
        );
        let restored = restore_session(&blob).expect("restores without private tab");
        assert_eq!(restored.total_tabs(), session.total_tabs() - 1);
        assert!(restored
            .spaces
            .iter()
            .flat_map(|s| &s.tabs)
            .all(|t| !t.private));
    }

    #[test]
    fn serialize_remaps_active_space_when_earlier_space_dropped() {
        let mut session = Session::starter();
        // Make the first space all-private so it drops out entirely.
        for tab in &mut session.spaces[0].tabs {
            tab.private = true;
        }
        session.active_space = 1;
        let blob = serialize_session(&session);
        let restored = restore_session(&blob).expect("restores");
        assert_eq!(restored.active_space(), &restored.spaces[0]);
        assert_eq!(restored.spaces[0].name, "Research");
    }

    #[test]
    fn zoom_steps_through_standard_percents() {
        assert_eq!(zoom_percent_for_level(0.0), 100.0);
        assert_eq!(zoom_percent_for_level(zoom_step_level(0.0, true)), 110.0);
        assert_eq!(zoom_percent_for_level(zoom_step_level(0.0, false)), 90.0);
        // From a step boundary, next step is strictly beyond.
        let at125 = zoom_level_for_percent(125.0);
        assert_eq!(zoom_percent_for_level(zoom_step_level(at125, true)), 150.0);
        assert_eq!(zoom_percent_for_level(zoom_step_level(at125, false)), 110.0);
        // Ends clamp.
        let top = zoom_level_for_percent(500.0);
        assert_eq!(zoom_percent_for_level(zoom_step_level(top, true)), 500.0);
        let bottom = zoom_level_for_percent(25.0);
        assert_eq!(zoom_percent_for_level(zoom_step_level(bottom, false)), 25.0);
        // Non-step levels snap to the next step in the direction.
        let at103 = zoom_level_for_percent(103.0);
        assert_eq!(zoom_percent_for_level(zoom_step_level(at103, true)), 110.0);
        assert_eq!(zoom_percent_for_level(zoom_step_level(at103, false)), 100.0);
    }

    #[test]
    fn session_blob_round_trips_and_rejects_garbage() {
        let session = Session::starter();
        let blob = serialize_session(&session);
        let restored = restore_session(&blob).expect("starter blob restores");
        assert_eq!(restored.spaces.len(), session.spaces.len());
        assert_eq!(restored.total_tabs(), session.total_tabs());
        assert_eq!(restored.active_space, session.active_space);
        for (before, after) in session.spaces.iter().zip(&restored.spaces) {
            assert_eq!(before.name, after.name);
            assert_eq!(before.color, after.color);
            assert_eq!(before.active_tab, after.active_tab);
            for (tab_before, tab_after) in before.tabs.iter().zip(&after.tabs) {
                assert_eq!(tab_before.url, tab_after.url);
                assert_eq!(tab_before.history, tab_after.history);
                assert_eq!(tab_before.history_index, tab_after.history_index);
                assert_ne!(tab_before.id, tab_after.id);
            }
        }
        assert!(restore_session("not json").is_none());
        assert!(restore_session("{}").is_none());
        assert!(restore_session(r#"{"v":99,"spaces":[]}"#).is_none());
        assert!(restore_session(r#"{"v":1,"spaces":[]}"#).is_none());
    }

    #[test]
    fn starter_has_three_spaces_with_expected_tabs() {
        let session = Session::starter();
        assert_eq!(session.spaces.len(), 3);
        assert_eq!(session.spaces[0].name, "Studio");
        assert_eq!(session.spaces[0].tabs.len(), 3);
        assert_eq!(session.spaces[1].name, "Research");
        assert_eq!(session.spaces[1].tabs.len(), 2);
        assert_eq!(session.spaces[2].name, "Personal");
        assert_eq!(session.spaces[2].tabs.len(), 1);
        assert_eq!(session.total_tabs(), 6);
        assert_eq!(session.active_url(), NEWTAB_URL);
        assert_eq!(session.spaces[1].tabs[1].title, "example.com");
        assert_eq!(session.spaces[1].tabs[1].url, "https://example.com/");
    }

    #[test]
    fn parses_internal_pages() {
        assert_eq!(parse_tessera_url(NEWTAB_URL), Some(InternalPage::NewTab));
        assert_eq!(
            parse_tessera_url(SETTINGS_URL),
            Some(InternalPage::Settings)
        );
        assert_eq!(parse_tessera_url(ENGINE_URL), Some(InternalPage::Engine));
        assert_eq!(
            parse_tessera_url(BOOKMARKS_URL),
            Some(InternalPage::Bookmarks)
        );
        assert_eq!(parse_tessera_url(HISTORY_URL), Some(InternalPage::History));
        assert_eq!(
            parse_tessera_url(DOWNLOADS_URL),
            Some(InternalPage::Downloads)
        );
        assert_eq!(parse_tessera_url("tessera://unknown"), None);
        assert_eq!(parse_tessera_url("https://example.com/"), None);
    }

    #[test]
    fn pending_url_round_trips_unicode_and_punctuation() {
        let value = "cafÃ© & rust? a+b=c#d %20";
        for kind in [PendingKind::Url, PendingKind::Search] {
            let url = pending_url(kind, value);
            let parsed = parse_tessera_url(&url).expect("pending URL must parse");
            match parsed {
                InternalPage::EnginePending(request) => {
                    assert_eq!(request.kind, kind);
                    assert_eq!(request.value, value);
                }
                other => panic!("unexpected page: {other:?}"),
            }
        }
    }

    #[test]
    fn percent_decode_keeps_invalid_sequences() {
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%ZZ"), "%ZZ");
        assert_eq!(percent_decode("a%2Fb"), "a/b");
    }

    #[test]
    fn omnibox_blank_returns_none() {
        assert_eq!(parse_omnibox("   ", TEMPLATE), None);
    }

    #[test]
    fn omnibox_recognises_internal_urls() {
        assert_eq!(
            parse_omnibox("tessera://settings", TEMPLATE),
            Some(NavigationTarget::Internal(InternalPage::Settings))
        );
        assert_eq!(
            parse_omnibox("  tessera://engine  ", TEMPLATE),
            Some(NavigationTarget::Internal(InternalPage::Engine))
        );
        assert_eq!(
            parse_omnibox("tessera://nope", TEMPLATE),
            Some(NavigationTarget::Internal(InternalPage::NewTab))
        );
    }

    #[test]
    fn omnibox_recognises_urls_and_searches() {
        assert_eq!(
            parse_omnibox("https://example.com/blog", TEMPLATE),
            Some(NavigationTarget::Web {
                url: "https://example.com/blog".to_owned()
            })
        );
        assert_eq!(
            parse_omnibox("example.com", TEMPLATE),
            Some(NavigationTarget::Web {
                url: "https://example.com".to_owned()
            })
        );
        assert_eq!(
            parse_omnibox("view-source:https://example.com/blog", TEMPLATE),
            Some(NavigationTarget::Web {
                url: "view-source:https://example.com/blog".to_owned()
            })
        );
        assert!(matches!(
            parse_omnibox("view-source:", TEMPLATE),
            Some(NavigationTarget::Search { .. })
        ));
        assert!(matches!(
            parse_omnibox("view-source:ftp://example.com/x", TEMPLATE),
            Some(NavigationTarget::Search { .. })
        ));
        assert_eq!(
            parse_omnibox("github.com/example/project", TEMPLATE),
            Some(NavigationTarget::Web {
                url: "https://github.com/example/project".to_owned()
            })
        );
        assert_eq!(
            parse_omnibox("localhost:8080/app", TEMPLATE),
            Some(NavigationTarget::Web {
                url: "http://localhost:8080/app".to_owned()
            })
        );
        assert_eq!(
            parse_omnibox("192.168.1.20", TEMPLATE),
            Some(NavigationTarget::Web {
                url: "https://192.168.1.20".to_owned()
            })
        );

        let search = parse_omnibox("cef wpt scores", TEMPLATE);
        assert_eq!(
            search,
            Some(NavigationTarget::Search {
                query: "cef wpt scores".to_owned(),
                planned_url: "https://duckduckgo.com/?q=cef%20wpt%20scores".to_owned(),
            })
        );
        assert!(matches!(
            parse_omnibox("hello", TEMPLATE),
            Some(NavigationTarget::Search { .. })
        ));
        assert!(matches!(
            parse_omnibox("https://example.com/a b", TEMPLATE),
            Some(NavigationTarget::Search { .. })
        ));
        assert!(matches!(
            parse_omnibox("1.5", TEMPLATE),
            Some(NavigationTarget::Search { .. })
        ));
    }

    #[test]
    fn search_template_encoding_vectors() {
        // F8 vectors (Magnetite S4 model): unreserved kept, space as %20
        // or + per template, reserved chars percent-encoded.
        let t = "https://duckduckgo.com/?q=%s";
        assert_eq!(
            build_search_url(t, "a&b=c#d"),
            "https://duckduckgo.com/?q=a%26b%3Dc%23d"
        );
        assert_eq!(
            build_search_url(t, "Straße"),
            "https://duckduckgo.com/?q=Stra%C3%9Fe"
        );
        assert_eq!(
            build_search_url(t, "rust browser"),
            "https://duckduckgo.com/?q=rust%20browser"
        );
        assert_eq!(
            build_search_url(t, "a/b?c"),
            "https://duckduckgo.com/?q=a%2Fb%3Fc"
        );
        assert_eq!(
            build_search_url("https://x.test/?q=", "hi"),
            "https://x.test/?q=hi"
        );
    }

    #[test]
    fn omnibox_suggestions_rank_bookmarks_then_recency() {
        let visits = vec![
            storage::Visit {
                url: "https://example.com/old".into(),
                title: "Old Example".into(),
                visited_at_ms: 1,
            },
            storage::Visit {
                url: "https://example.com/new".into(),
                title: "New Example".into(),
                visited_at_ms: 2,
            },
        ];
        let bookmarks = vec![storage::Bookmark {
            url: "https://example.com/old".into(),
            title: "Bookmarked Example".into(),
            created_at_ms: 3,
            folder_id: None,
        }];
        let out = omnibox_suggestions("example", &visits, &bookmarks, 6);
        assert_eq!(out.len(), 2, "bookmark dedupes the same URL");
        assert_eq!(out[0].kind, "bookmark");
        assert_eq!(out[1].insert, "https://example.com/new");
        assert!(omnibox_suggestions("  ", &visits, &bookmarks, 6).is_empty());
        assert!(omnibox_suggestions("zzz", &visits, &bookmarks, 6).is_empty());
    }

    // F17 deterministic loop/property tests (no cargo-fuzz available
    // on this stable/offline Windows toolchain). The three loops
    // below pin total-function invariants for the omnibox parser and
    // percent codec over seeded mutated inputs.

    struct LoopRng(u64);

    impl LoopRng {
        fn next(&mut self) -> u64 {
            // xorshift64* — tiny, deterministic, dependency-free.
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
        fn below(&mut self, n: usize) -> usize {
            if n == 0 {
                0
            } else {
                (self.next() % n as u64) as usize
            }
        }
    }

    fn mutate_loop_input(rng: &mut LoopRng, seeds: &[&str]) -> String {
        let mut s: String = seeds[rng.below(seeds.len())].to_owned();
        let fragments = [
            "://",
            "%",
            "%2",
            "%zz",
            " ",
            "\t",
            "a",
            ".",
            "-",
            ":",
            "/",
            "?",
            "#",
            "☃",
            "ü",
            "\u{0}",
            "\u{7f}",
            "tessera://",
            "https://",
            "localhost",
            "x".repeat(0).leak(),
        ];
        let fragments: Vec<&str> = fragments
            .iter()
            .copied()
            .filter(|f| !f.is_empty())
            .collect();
        for _ in 0..rng.below(5) {
            if s.is_empty() {
                s.push_str(fragments[rng.below(fragments.len())]);
                continue;
            }
            let boundaries: Vec<usize> =
                s.char_indices().map(|(i, _)| i).chain([s.len()]).collect();
            let at = boundaries[rng.below(boundaries.len())];
            match rng.below(3) {
                0 => s.insert_str(at, fragments[rng.below(fragments.len())]),
                1 => {
                    if s.len() > 1 {
                        let end = boundaries[rng.below(boundaries.len())].max(at);
                        if end > at {
                            s.replace_range(at..end, fragments[rng.below(fragments.len())]);
                        }
                    }
                }
                _ => {
                    let dup = s[at..].chars().take(4).collect::<String>();
                    s.insert_str(at, &dup);
                }
            }
        }
        s
    }

    #[test]
    fn omnibox_loop_invariants_never_panic() {
        const SEEDS: &[&str] = &[
            "",
            "   ",
            "tessera://",
            "tessera://settings///",
            "TESSERA://SETTINGS",
            "view-source:",
            "view-source:https://example.com/blog",
            "VIEW-SOURCE:HTTP://EXAMPLE.COM/A B",
            "https://",
            "https://example.com/a b",
            "https://%",
            "https://[::1",
            "localhost",
            "LOCALHOST:99999/",
            "localhost:abc",
            "localhost.evil.com",
            "example.com:80:90",
            "256.256.256.256",
            "1.5",
            "a.bc",
            "a.c",
            "-bad.com",
            "hello",
            "a&b=c#d",
            "Straße",
            "100%",
            "%2",
        ];
        const TEMPLATES: &[&str] = &[
            "%s",
            "https://duckduckgo.com/?q=%s",
            "https://x.test/?q=",
            "",
            "%s%s",
            "no-placeholder",
        ];
        let mut rng = LoopRng(0x9E37_79B9_7F4A_7C15);
        for case in 0..4_000 {
            let input = mutate_loop_input(&mut rng, SEEDS);
            let template = TEMPLATES[rng.below(TEMPLATES.len())];
            let trimmed = input.trim();
            let result = parse_omnibox(&input, template);
            assert_eq!(
                result.is_none(),
                trimmed.is_empty(),
                "case {case}: None iff blank for input={input:?} template={template:?}"
            );
            let Some(target) = result else { continue };
            match &target {
                NavigationTarget::Internal(_) => {
                    assert!(
                        trimmed.to_ascii_lowercase().starts_with("tessera://"),
                        "Internal only for tessera://: {input:?}"
                    );
                }
                NavigationTarget::Search { query, planned_url } => {
                    assert_eq!(query, trimmed, "case {case}: search query is trimmed input");
                    if template.contains("%s") {
                        assert_eq!(
                            planned_url,
                            &template.replace("%s", &percent_encode(query)),
                            "case {case}: planned url"
                        );
                    } else {
                        assert_eq!(
                            planned_url,
                            &format!("{template}{}", percent_encode(query)),
                            "case {case}: planned url (append)"
                        );
                    }
                }
                NavigationTarget::Web { url } => {
                    assert!(!url.is_empty(), "case {case}: web url non-empty");
                    assert!(
                        !shell_url_for_target(&target).is_empty(),
                        "case {case}: shell url non-empty"
                    );
                }
            }
            // parse_tessera_url is total too (never panics).
            let _ = parse_tessera_url(&input);
        }
    }

    #[test]
    fn percent_codec_loop_roundtrip() {
        const SEEDS: &[&str] = &[
            "",
            "plain",
            "a&b=c#d",
            "Straße",
            "100% sure",
            "e\u{301}clair",
            "a b  c",
            "%2F%3F",
            "\u{0}nul",
        ];
        let snow = "☃".repeat(200);
        let mut rng = LoopRng(0xC2B2_AE3D_27D4_EB4F);
        for case in 0..2_000 {
            let mut input = mutate_loop_input(&mut rng, SEEDS);
            if case % 97 == 0 {
                input.push_str(&snow);
            }
            let encoded = percent_encode(&input);
            // Encoded form: only unreserved + %HH (uppercase hex).
            let bytes = encoded.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                let b = bytes[i];
                if b == b'%' {
                    assert!(
                        i + 2 < bytes.len(),
                        "case {case}: dangling % in {encoded:?}"
                    );
                    assert!(
                        bytes[i + 1].is_ascii_hexdigit() && bytes[i + 2].is_ascii_hexdigit(),
                        "case {case}: bad hex in {encoded:?}"
                    );
                    assert!(
                        bytes[i + 1].is_ascii_digit() || (b'A'..=b'F').contains(&bytes[i + 1]),
                        "case {case}: hex must be uppercase in {encoded:?}"
                    );
                    i += 3;
                } else {
                    assert!(
                        b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~'),
                        "case {case}: raw byte {b:#04x} leaked into encoded {encoded:?}"
                    );
                    i += 1;
                }
            }
            assert_eq!(
                percent_decode(&encoded),
                input,
                "case {case}: roundtrip for input={input:?}"
            );
            // Decode is total: never panics on arbitrary % garbage.
            let _ = percent_decode(&input);
        }
    }

    #[test]
    fn shell_target_maps_web_and_search_to_real_urls() {
        let target = parse_omnibox("example.com", TEMPLATE).expect("target");
        assert_eq!(shell_url_for_target(&target), "https://example.com");
        let search = parse_omnibox("rust browser", TEMPLATE).expect("target");
        assert_eq!(
            shell_url_for_target(&search),
            "https://duckduckgo.com/?q=rust%20browser"
        );
        let internal = parse_omnibox("tessera://settings", TEMPLATE).expect("target");
        assert_eq!(shell_url_for_target(&internal), SETTINGS_URL);
    }

    #[test]
    fn engine_sync_updates_canonical_url_and_records_page_navigations() {
        let mut session = Session::starter();
        session.navigate_active("https://example.com".to_owned());
        assert!(session.sync_active_tab_from_engine("https://example.com/", Some("CEF"), false));
        let tab = session.active_tab().expect("active tab");
        assert_eq!(tab.url, "https://example.com/");
        assert_eq!(tab.title, "CEF");
        assert_eq!(
            tab.history
                .iter()
                .filter(|entry| entry.contains("example.com"))
                .count(),
            1,
            "canonical URL must not duplicate the history entry"
        );

        assert!(!session.sync_active_tab_from_engine(
            "https://example.org/",
            Some("Example"),
            true
        ));
        assert_eq!(session.active_url(), "https://example.com/");

        assert!(session.sync_active_tab_from_engine(
            "https://example.org/",
            Some("Example Domain"),
            false
        ));
        let tab = session.active_tab().expect("active tab");
        assert_eq!(tab.url, "https://example.org/");
        assert_eq!(tab.title, "Example Domain");
        assert!(tab.can_go_back());
        assert_eq!(tab.history.len(), 3);
    }

    #[test]
    fn history_back_forward_and_truncation() {
        let mut session = Session::starter();
        assert!(!session.can_go_back());
        session.navigate_active(SETTINGS_URL.to_owned());
        session.navigate_active(ENGINE_URL.to_owned());
        assert_eq!(
            session.active_tab().map(|t| t.title.as_str()),
            Some("CEF Engine")
        );
        assert!(session.go_back());
        assert_eq!(session.active_url(), SETTINGS_URL);
        assert!(session.can_go_forward());
        assert!(session.go_back());
        assert_eq!(session.active_url(), NEWTAB_URL);
        assert!(!session.go_back());
        assert!(session.go_forward());
        assert_eq!(session.active_url(), SETTINGS_URL);
        session.navigate_active(DOWNLOADS_URL.to_owned());
        assert!(!session.can_go_forward());
        assert_eq!(session.active_tab().map(|t| t.history.len()), Some(3));
        assert_eq!(
            session.active_tab().map(|t| t.history.clone()),
            Some(vec![
                NEWTAB_URL.to_owned(),
                SETTINGS_URL.to_owned(),
                DOWNLOADS_URL.to_owned()
            ])
        );
    }

    #[test]
    fn navigating_to_same_url_does_not_duplicate_history() {
        let mut session = Session::starter();
        session.navigate_active(NEWTAB_URL.to_owned());
        assert_eq!(session.active_tab().map(|t| t.history.len()), Some(1));
    }

    #[test]
    fn closing_tabs_selects_sensible_neighbours() {
        let mut session = Session::starter();
        session.select_tab(1);
        let closed = session.close_tab(1);
        assert_eq!(closed.as_deref(), Some("CEF Engine"));
        assert_eq!(session.active_space().tabs.len(), 2);
        assert_eq!(session.active_space().active_tab, 1);
        assert_eq!(session.active_url(), SETTINGS_URL);

        session.select_tab(0);
        session.close_tab(1);
        assert_eq!(session.active_space().active_tab, 0);

        let closed_last = session
            .close_tab(0)
            .expect("closing the only tab returns its title");
        assert_eq!(closed_last, "New Tab");
        assert_eq!(session.active_space().tabs.len(), 1);
        assert_eq!(session.active_url(), NEWTAB_URL);
        assert!(session.close_tab(5).is_none());
    }

    #[test]
    fn new_tabs_and_cycling_wrap() {
        let mut session = Session::starter();
        let id = session.new_tab();
        assert!(id > 0);
        assert_eq!(session.active_space().tabs.len(), 4);
        assert_eq!(session.active_space().active_tab, 3);
        session.cycle_tab(true);
        assert_eq!(session.active_space().active_tab, 0);
        session.cycle_tab(false);
        assert_eq!(session.active_space().active_tab, 3);
    }

    #[test]
    fn popup_tab_adopts_into_opener_space() {
        let mut session = Session::starter();
        // Opener lives in Research (space 1, tab index 1 after starter).
        let opener_id = session.spaces[1].tabs[0].id;
        let popup_id = allocate_tab_id();
        session.open_popup_tab(
            popup_id,
            opener_id,
            "https://example.com/popup".to_owned(),
            true,
            false,
        );
        assert_eq!(
            session.active_space, 1,
            "foreground popup activates its space"
        );
        let space = &session.spaces[1];
        assert_eq!(space.tabs.len(), 3);
        assert_eq!(space.tabs[space.active_tab].id, popup_id);
        assert_eq!(
            space.tabs[space.active_tab].url,
            "https://example.com/popup"
        );
        // Duplicate adoption is ignored.
        session.open_popup_tab(
            popup_id,
            opener_id,
            "https://example.com/other".to_owned(),
            true,
            false,
        );
        assert_eq!(session.spaces[1].tabs.len(), 3);
        // Background popup does not steal activation.
        let bg_id = allocate_tab_id();
        session.switch_space(0);
        session.open_popup_tab(
            bg_id,
            opener_id,
            "https://example.com/bg".to_owned(),
            false,
            false,
        );
        assert_eq!(session.active_space, 0);
        assert_eq!(session.spaces[1].tabs.len(), 4);
    }

    #[test]
    fn new_tab_with_url_opens_selected_tab_at_url() {
        let mut session = Session::starter();
        let before = session.active_space().tabs.len();
        let id = session.new_tab_with_url("https://example.com/linked".to_owned(), false);
        let space = session.active_space();
        assert_eq!(space.tabs.len(), before + 1);
        assert_eq!(space.tabs[space.active_tab].id, id);
        assert_eq!(
            space.tabs[space.active_tab].url,
            "https://example.com/linked"
        );
    }

    #[test]
    fn close_tab_by_id_closes_in_any_space() {
        let mut session = Session::starter();
        let research_first = session.spaces[1].tabs[0].id;
        let closed = session.close_tab_by_id(research_first);
        assert!(closed.is_some());
        assert_eq!(session.spaces[1].tabs.len(), 1);
        assert!(session.close_tab_by_id(u64::MAX).is_none());
        // Closing a Space's only tab replaces it with a fresh New Tab.
        let personal_only = session.spaces[2].tabs[0].id;
        assert!(session.close_tab_by_id(personal_only).is_some());
        assert_eq!(session.spaces[2].tabs.len(), 1);
        assert_eq!(session.spaces[2].tabs[0].url, NEWTAB_URL);
    }

    #[test]
    fn switching_spaces_and_opening_space_cards() {
        let mut session = Session::starter();
        session.switch_space(1);
        assert_eq!(session.active_space().name, "Research");
        assert_eq!(session.active_url(), NEWTAB_URL);
        session.open_space_with_new_tab(2);
        assert_eq!(session.active_space().name, "Personal");
        assert_eq!(session.active_space().tabs.len(), 2);
        assert_eq!(session.active_space().active_tab, 1);
        session.switch_space(99);
        assert_eq!(session.active_space().name, "Personal");
        session.switch_tab_in_space(0, 2);
        assert_eq!(session.active_space().name, "Studio");
        assert_eq!(session.active_url(), SETTINGS_URL);
    }

    #[test]
    fn restore_policy_discards_all_but_active_and_debounce_waits() {
        // F13 pure helpers.
        assert!(restore_loads_live(RestorePolicy::ActiveOnly, true));
        assert!(!restore_loads_live(RestorePolicy::ActiveOnly, false));
        assert!(restore_loads_live(RestorePolicy::All, true));
        assert!(restore_loads_live(RestorePolicy::All, false));
        assert!(!session_save_due(0, 10_000));
        assert!(!session_save_due(1_000, 1_499));
        assert!(session_save_due(1_000, 1_500));
        assert!(session_save_due(1_000, 9_999));

        // Restore: only the active tab of the active Space is live;
        // every other tab is discarded with URL+title kept.
        let mut session = Session::starter();
        session.new_tab_with_url("https://example.com/a".to_owned(), false);
        let blob = serialize_session(&session);
        let restored = restore_session_policy(&blob, RestorePolicy::ActiveOnly).expect("restores");
        let space = &restored.spaces[restored.active_space];
        let live: Vec<_> = space.tabs.iter().filter(|t| !t.discarded).collect();
        assert_eq!(live.len(), 1, "exactly the active tab loads live");
        assert_eq!(live[0].id, space.tabs[space.active_tab].id);
        assert!(space
            .tabs
            .iter()
            .all(|t| !t.url.is_empty() && !t.title.is_empty()));

        let restored_all = restore_session_policy(&blob, RestorePolicy::All).expect("restores");
        assert!(
            restored_all
                .spaces
                .iter()
                .all(|s| s.tabs.iter().all(|t| !t.discarded)),
            "restore-all loads every tab live"
        );
    }

    #[test]
    fn titles_and_hosts_are_clean() {
        assert_eq!(title_for_url(NEWTAB_URL), "New Tab");
        assert_eq!(title_for_url(SETTINGS_URL), "Settings");
        assert_eq!(title_for_url(ENGINE_URL), "CEF Engine");
        assert_eq!(title_for_url("https://www.example.com/path"), "example.com");
        assert_eq!(host_of("https://user@www.example.com:443/x"), "example.com");
        let search = pending_url(PendingKind::Search, "cef browser memory usage");
        assert_eq!(title_for_url(&search), "Search - cef browser memor…");
    }
}
