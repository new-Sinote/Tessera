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
pub mod welcome_action;

use std::collections::{HashMap, VecDeque};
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
    // 0 is the "no id" sentinel and u64::MAX can never be advanced
    // past (a crafted restored id there would pin the counter);
    // skip both so a fresh id can never alias an existing Space.
    loop {
        let id = NEXT_SPACE_ID.fetch_add(1, Ordering::Relaxed);
        if id != 0 && id != u64::MAX {
            return id;
        }
    }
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
    /// Engine-reported load in progress (Slice D2): the sidebar
    /// swaps the favicon slot for a loading glyph while true.
    pub loading: bool,
    /// User-muted via the tab-row speaker button (Slice D3).
    /// Session-only (not serialized); applied to the browser when
    /// it is (re)created.
    pub muted: bool,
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
    pub loading: bool,
    pub discarded: bool,
    pub last_active_ms: i64,
    pub in_split: bool,
}

/// Should this tab be auto-archived (removed from the session into the
/// archive table)? Pure: pinned/active/audible/split tabs and private
/// tabs never auto-archive.
pub fn should_auto_archive(tab: TabLifecycle, now_ms: i64, threshold_ms: i64) -> bool {
    if tab.private || tab.pinned || tab.audible || tab.loading || tab.is_active || tab.in_split {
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
            loading: false,
            muted: false,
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
    /// context and plain permission hosts. Only restored from a
    /// pre-F1 blob (the Space named "Studio", or an explicit flag);
    /// persisted in the blob so identity survives
    /// renames/reordering. Never true for user-created Spaces, and
    /// fresh profiles have none — the built-in default area occupies
    /// the global slot there. At most one Space may carry this, and
    /// only while the default area is disabled.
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

/// One closed tab remembered for reopen (Slice C1): the least
/// needed to restore it — URL, title, home area (area index at
/// close time), pinned flag. History/scroll are not restored.
#[derive(Debug, Clone, PartialEq)]
pub struct ClosedTab {
    pub url: String,
    pub title: String,
    /// Home area as Space id (0 = default area). Ids survive
    /// index shifts from earlier-Space deletions (W5).
    pub space_id: u64,
    pub pinned: bool,
}

/// Cap for the reopen stack (oldest evicted first).
pub const MAX_CLOSED_TABS: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    /// Named Spaces only (default area is NOT a Space). Area indices:
    /// `0` = default area (when enabled), `k >= 1` = `spaces[k - 1]`.
    pub spaces: Vec<Space>,
    /// Tabs of the built-in default area (the global CEF context slot
    /// on fresh profiles). Empty while a `legacy_global` Space exists
    /// (legacy profiles: the legacy Space owns `""` instead).
    pub default_tabs: Vec<Tab>,
    /// Selected tab inside the default area.
    pub default_active_tab: usize,
    /// Active AREA index: `0` = default area, `k >= 1` = named Space
    /// `spaces[k - 1]`. (Name kept for blob/call-site continuity; the
    /// meaning changed from named index to area index in blob v4.)
    pub active_space: usize,
    /// Recently closed tabs for Ctrl+Shift+T reopen (Slice C1).
    /// Memory-only: never serialized, private tabs never recorded.
    pub closed_tabs: VecDeque<ClosedTab>,
    /// Split view for the active space (R4b). None when not splitting.
    pub split: Option<SplitTree>,
    /// Tab with keyboard focus inside a split (first leaf when unset).
    pub split_focus: Option<u64>,
    engine_name: &'static str,
}

impl Session {
    /// Fresh profile: zero named Spaces; one New Tab in the built-in
    /// default area (global CEF context), which is active.
    pub fn starter() -> Self {
        Self {
            spaces: Vec::new(),
            default_tabs: vec![Tab::new(allocate_tab_id(), NEWTAB_URL.to_owned(), "CEF")],
            default_active_tab: 0,
            active_space: 0,
            closed_tabs: VecDeque::new(),
            split: None,
            split_focus: None,
            engine_name: "CEF",
        }
    }

    /// The default area owns the global key `""` iff no Space is
    /// legacy-global (single-global-owner invariant: at most one
    /// active non-private area may key to `""`).
    pub fn default_area_enabled(&self) -> bool {
        !self.spaces.iter().any(|space| space.legacy_global)
    }

    /// Addressable areas: default (when enabled) + named Spaces.
    pub fn area_count(&self) -> usize {
        self.spaces.len() + usize::from(self.default_area_enabled())
    }

    /// Active area index (`0` = default; see `active_space` field).
    pub fn active_area(&self) -> usize {
        self.active_space
    }

    fn effective_area(&self) -> usize {
        if self.active_space == 0 {
            if self.default_area_enabled() {
                0
            } else {
                1.min(self.spaces.len())
            }
        } else if self.active_space > self.spaces.len() {
            self.spaces.len()
        } else {
            self.active_space
        }
    }

    fn area_tabs(&self, area: usize) -> Option<&[Tab]> {
        if area == 0 {
            self.default_area_enabled()
                .then_some(self.default_tabs.as_slice())
        } else {
            self.spaces.get(area - 1).map(|space| space.tabs.as_slice())
        }
    }

    fn area_tabs_mut(&mut self, area: usize) -> Option<&mut Vec<Tab>> {
        let enabled = self.default_area_enabled();
        if area == 0 {
            enabled.then_some(&mut self.default_tabs)
        } else {
            self.spaces.get_mut(area - 1).map(|space| &mut space.tabs)
        }
    }

    /// Tabs of the active area (default or named).
    pub fn active_area_tabs(&self) -> &[Tab] {
        self.area_tabs(self.effective_area()).unwrap_or_default()
    }

    /// Mutable tabs of the active area. Degenerate sessions (no named
    /// Spaces + default disabled) fall back to the default vec.
    pub fn active_area_tabs_mut(&mut self) -> &mut Vec<Tab> {
        let area = self.effective_area();
        if area == 0 {
            return &mut self.default_tabs;
        }
        match self.spaces.get_mut(area - 1) {
            Some(space) => &mut space.tabs,
            None => &mut self.default_tabs,
        }
    }

    fn active_tab_idx(&self) -> usize {
        let area = self.effective_area();
        let stored = if area == 0 {
            self.default_active_tab
        } else {
            self.spaces
                .get(area - 1)
                .map_or(0, |space| space.active_tab)
        };
        stored.min(self.active_area_tabs().len().saturating_sub(1))
    }

    fn set_active_tab_idx_for_area(&mut self, area: usize, idx: usize) {
        if area == 0 {
            self.default_active_tab = idx;
        } else if let Some(space) = self.spaces.get_mut(area - 1) {
            space.active_tab = idx;
        }
    }

    fn set_active_tab_idx(&mut self, idx: usize) {
        let area = self.effective_area();
        self.set_active_tab_idx_for_area(area, idx);
    }

    /// The active named Space, when the active area is named.
    /// `None` while the default area is active.
    pub fn active_named_space(&self) -> Option<&Space> {
        let area = self.effective_area();
        if area == 0 {
            None
        } else {
            self.spaces.get(area - 1)
        }
    }

    /// Mutable active named Space (see `active_named_space`).
    pub fn active_named_space_mut(&mut self) -> Option<&mut Space> {
        let area = self.effective_area();
        if area == 0 {
            None
        } else {
            self.spaces.get_mut(area - 1)
        }
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.active_area_tabs().get(self.active_tab_idx())
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        let idx = self.active_tab_idx();
        self.active_area_tabs_mut().get_mut(idx)
    }

    pub fn total_tabs(&self) -> usize {
        self.default_tabs.len()
            + self
                .spaces
                .iter()
                .map(|space| space.tabs.len())
                .sum::<usize>()
    }

    /// Mutable tab lookup by id across all areas (engine feedback
    /// pump + shell toggles). `None` when absent.
    pub fn tab_mut_by_id_for_feedback(&mut self, tab_id: u64) -> Option<&mut Tab> {
        self.tab_mut_by_id(tab_id)
    }

    fn tab_mut_by_id(&mut self, tab_id: u64) -> Option<&mut Tab> {
        if let Some(tab) = self.default_tabs.iter_mut().find(|tab| tab.id == tab_id) {
            return Some(tab);
        }
        self.spaces
            .iter_mut()
            .flat_map(|space| space.tabs.iter_mut())
            .find(|tab| tab.id == tab_id)
    }

    /// Opens a fresh private New Tab in the active area and selects it.
    pub fn new_private_tab(&mut self) -> u64 {
        let id = allocate_tab_id();
        let engine_name = self.engine_name;
        let mut tab = Tab::new(id, NEWTAB_URL.to_owned(), engine_name);
        tab.private = true;
        let len = {
            let tabs = self.active_area_tabs_mut();
            tabs.push(tab);
            tabs.len()
        };
        self.set_active_tab_idx(len.saturating_sub(1));
        id
    }

    /// Opens a fresh New Tab in the active area and selects it.
    pub fn new_tab(&mut self) -> u64 {
        let id = allocate_tab_id();
        let engine_name = self.engine_name;
        let len = {
            let tabs = self.active_area_tabs_mut();
            tabs.push(Tab::new(id, NEWTAB_URL.to_owned(), engine_name));
            tabs.len()
        };
        self.set_active_tab_idx(len.saturating_sub(1));
        id
    }

    /// Adopts a CEF-created popup browser as a tab in the opener tab's
    /// area. `id` was allocated engine-side (see `allocate_tab_id`);
    /// duplicate ids are ignored. The popup tab is selected only when
    /// `activate` is set (foreground dispositions); background popups
    /// stay unselected.
    pub fn open_popup_tab(
        &mut self,
        id: u64,
        opener_tab_id: u64,
        url: String,
        activate: bool,
        private: bool,
    ) {
        self.adopt_engine_tab(id, opener_tab_id, url, activate, private, false);
    }

    /// Adopts an extension-created tab (`tabs.create` /
    /// `runtime.openOptionsPage`) in the opener tab's area. `id` was
    /// allocated engine-side (see `allocate_tab_id`); duplicate ids are
    /// ignored. Only foreground requests select the new tab and
    /// `pinned` is honored as requested.
    pub fn open_extension_tab(
        &mut self,
        id: u64,
        opener_tab_id: u64,
        url: String,
        activate: bool,
        private: bool,
        pinned: bool,
    ) {
        self.adopt_engine_tab(id, opener_tab_id, url, activate, private, pinned);
    }

    fn adopt_engine_tab(
        &mut self,
        id: u64,
        opener_tab_id: u64,
        url: String,
        activate: bool,
        private: bool,
        pinned: bool,
    ) {
        if self.tab_by_id(id).is_some() {
            return;
        }
        let area = self
            .area_index_of_tab(opener_tab_id)
            .unwrap_or_else(|| self.effective_area());
        let engine_name = self.engine_name;
        let mut tab = Tab::new(id, url, engine_name);
        tab.private = private;
        tab.pinned = pinned;
        let len = {
            let Some(tabs) = self.area_tabs_mut(area) else {
                return;
            };
            tabs.push(tab);
            tabs.len()
        };
        if activate {
            self.active_space = area;
            self.set_active_tab_idx_for_area(area, len.saturating_sub(1));
        }
    }

    /// Opens a new tab at `url` in the active area and selects it
    /// (context-menu "Open link in new tab"). `private` inherits the
    /// source tab's privacy (context-menu opens from a private tab
    /// stay private).
    pub fn new_tab_with_url(&mut self, url: String, private: bool) -> u64 {
        let id = allocate_tab_id();
        let engine_name = self.engine_name;
        let mut tab = Tab::new(id, url, engine_name);
        tab.private = private;
        let len = {
            let tabs = self.active_area_tabs_mut();
            tabs.push(tab);
            tabs.len()
        };
        self.set_active_tab_idx(len.saturating_sub(1));
        id
    }

    /// Records which engine backend labels the internal `tessera://engine` page.
    pub fn set_engine_name(&mut self, engine_name: &'static str) {
        self.engine_name = engine_name;
        for tab in self.default_tabs.iter_mut().chain(
            self.spaces
                .iter_mut()
                .flat_map(|space| space.tabs.iter_mut()),
        ) {
            tab.engine_name = engine_name;
            if parse_tessera_url(&tab.url) == Some(InternalPage::Engine) {
                tab.title = title_for_url_with_engine(&tab.url, engine_name);
            }
        }
    }

    pub fn select_tab(&mut self, index: usize) {
        if index < self.active_area_tabs().len() {
            self.set_active_tab_idx(index);
        }
    }

    /// Mark a tab's last-active time (activation/navigation) and clear
    /// its discarded flag (it is being shown again). Active tab only is
    /// the normal caller; any tab works for tests.
    pub fn touch_tab(&mut self, tab_id: u64, now_ms: i64) {
        if let Some(tab) = self.tab_mut_by_id(tab_id) {
            tab.last_active_ms = now_ms;
            tab.discarded = false;
        }
    }

    /// Toggle a tab's pinned flag (R4a). Returns the new value.
    pub fn toggle_pinned(&mut self, tab_id: u64) -> Option<bool> {
        let tab = self.tab_mut_by_id(tab_id)?;
        tab.pinned = !tab.pinned;
        Some(tab.pinned)
    }

    /// Pinned tab id for a bare host (welcome Essentials): any area,
    /// pinned only, matched on `host_of(url)` (so a `www.` spelling
    /// resolves to the same pin). `None` when no pinned tab serves it.
    pub fn pinned_tab_id_for_host(&self, host: &str) -> Option<u64> {
        self.default_tabs
            .iter()
            .chain(self.spaces.iter().flat_map(|space| &space.tabs))
            .find(|tab| tab.pinned && host_of(&tab.url) == host)
            .map(|tab| tab.id)
    }

    /// Creates a pinned, discarded (unloaded) tab for an Essential
    /// host in the active area, without selecting it: the tab loads
    /// only when opened. Returns the new id, or `None` when a pinned
    /// tab for the host already exists (never a duplicate).
    pub fn open_pinned_essential_tab(&mut self, host: &str) -> Option<u64> {
        if self.pinned_tab_id_for_host(host).is_some() {
            return None;
        }
        let id = allocate_tab_id();
        let engine_name = self.engine_name;
        let mut tab = Tab::new(id, format!("https://{host}/"), engine_name);
        tab.pinned = true;
        tab.discarded = true;
        self.active_area_tabs_mut().push(tab);
        Some(id)
    }

    /// All tabs with their lifecycle inputs + ids (arg names kept
    /// explicit so the shell's policy pass stays pure and testable).
    pub fn lifecycle_snapshot(&self) -> Vec<(u64, TabLifecycle)> {
        let split_leaves = self
            .split
            .as_ref()
            .map(|tree| tree.leaves())
            .unwrap_or_default();
        let active = self.effective_area();
        let mut out = Vec::new();
        let push = |tab: &Tab, is_active: bool, out: &mut Vec<(u64, TabLifecycle)>| {
            out.push((
                tab.id,
                TabLifecycle {
                    is_active,
                    private: tab.private,
                    pinned: tab.pinned,
                    audible: tab.audible,
                    loading: tab.loading,
                    discarded: tab.discarded,
                    last_active_ms: tab.last_active_ms,
                    in_split: split_leaves.contains(&tab.id),
                },
            ));
        };
        if self.default_area_enabled() {
            let active_idx = self.active_tab_idx();
            for (tab_index, tab) in self.default_tabs.iter().enumerate() {
                push(tab, active == 0 && tab_index == active_idx, &mut out);
            }
        }
        for (space_index, space) in self.spaces.iter().enumerate() {
            for (tab_index, tab) in space.tabs.iter().enumerate() {
                let is_active = space_index + 1 == active
                    && tab_index == space.active_tab.min(space.tabs.len().saturating_sub(1));
                push(tab, is_active, &mut out);
            }
        }
        out
    }

    /// Switches area and selects a tab index inside it (area-aware tab
    /// selection used by the session tests and future tab-strip features).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn switch_tab_in_area(&mut self, area: usize, tab_index: usize) {
        let valid_len = self.area_tabs(area).map_or(0, <[Tab]>::len);
        if valid_len > 0 && tab_index < valid_len {
            self.set_active_tab_idx_for_area(area, tab_index);
            self.active_space = area;
        }
    }

    /// Snapshot of the tab at `index` in the active area (for the
    /// archive-on-close path). None when out of range.
    pub fn tab_at(&self, index: usize) -> Option<Tab> {
        self.active_area_tabs().get(index).cloned()
    }

    /// Snapshot of a tab by id in any area (archive-on-close for
    /// page-initiated closes). None when absent.
    pub fn tab_by_id(&self, id: u64) -> Option<Tab> {
        self.default_tabs
            .iter()
            .chain(self.spaces.iter().flat_map(|space| &space.tabs))
            .find(|tab| tab.id == id)
            .cloned()
    }

    /// Area containing `id` (`0` = default, `k >= 1` = `spaces[k - 1]`),
    /// if any (R4d isolation keying).
    pub fn area_index_of_tab(&self, id: u64) -> Option<usize> {
        if self.default_tabs.iter().any(|tab| tab.id == id) {
            return Some(0);
        }
        self.spaces
            .iter()
            .position(|space| space.tabs.iter().any(|tab| tab.id == id))
            .map(|index| index + 1)
    }

    /// Name of the named Space containing `id` (display/archive use).
    /// Default-area and unknown tabs have no name (`None`).
    pub fn space_name_of_tab(&self, id: u64) -> Option<String> {
        match self.area_index_of_tab(id) {
            Some(area) if area >= 1 => self.spaces.get(area - 1).map(|space| space.name.clone()),
            _ => None,
        }
    }

    /// Stable isolation key of the area containing `tab_id` (F1):
    /// `id:<n>` for isolated Spaces, empty for the default area, the
    /// legacy-global Space, and unknown tabs (all mean: global context).
    pub fn space_key_of_tab(&self, tab_id: u64) -> String {
        match self.area_index_of_tab(tab_id) {
            Some(area) if area >= 1 => {
                let space = &self.spaces[area - 1];
                if space.legacy_global {
                    String::new()
                } else {
                    space_isolation_key(space.id)
                }
            }
            _ => String::new(),
        }
    }

    /// Rename a named Space by named-Space index (F1; GPUI editor
    /// indexes `spaces` directly). Renames are free: isolation keys
    /// sit on the stable id, so cookies/permissions/contexts are
    /// untouched. Empty/whitespace-only names are rejected (false).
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

    /// Creates a named Space with one fresh New Tab (step 5). Returns
    /// the new Space's AREA index (`spaces.len()` after push); the
    /// active area is unchanged (callers select it via `switch_space`).
    /// Blank names and the restore-safe cap ([`MAX_SPACES`], counting
    /// named Spaces only) are rejected without mutating. The seed tab
    /// is an invariant: `serialize_session` drops tab-less named
    /// Spaces and restore rejects them.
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
        Some(self.spaces.len())
    }

    /// Deletes the named Space at `area` (`>= 1`; area `0`, the default
    /// area, is refused — it is undeletable). Named Spaces may be
    /// deleted down to zero: deleting the last legacy-global Space
    /// enables the default area (seeded with one New Tab when empty)
    /// so the session is never empty. Splits referencing the removed
    /// Space's tabs (or any split when the active area is deleted)
    /// are cleared; the active area index is adjusted to a live area.
    pub fn delete_space(&mut self, area: usize) -> bool {
        if area == 0 {
            return false;
        }
        let Some(named) = area.checked_sub(1) else {
            return false;
        };
        if named >= self.spaces.len() {
            return false;
        }
        let removed_tab_ids: std::collections::HashSet<u64> =
            self.spaces[named].tabs.iter().map(|tab| tab.id).collect();
        let old_active = self.active_space;
        let was_active = self.effective_area() == area;
        let split_references_removed = self
            .split
            .as_ref()
            .is_some_and(|tree| tree.leaves().iter().any(|id| removed_tab_ids.contains(id)));
        self.spaces.remove(named);
        if was_active || split_references_removed {
            self.split = None;
            self.split_focus = None;
        }
        let enabled = self.default_area_enabled();
        if enabled && self.default_tabs.is_empty() {
            self.default_tabs.push(Tab::new(
                allocate_tab_id(),
                NEWTAB_URL.to_owned(),
                self.engine_name,
            ));
            self.default_active_tab = 0;
        }
        if area < old_active {
            self.active_space = old_active - 1;
        } else if was_active {
            self.active_space = if enabled {
                area.min(self.spaces.len())
            } else {
                area.min(self.spaces.len()).max(1)
            };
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

    /// Close-by-id inside one tab container (default area or a named
    /// Space): closing the only tab replaces it with a fresh New Tab.
    fn close_tab_in(
        tabs: &mut Vec<Tab>,
        active: &mut usize,
        id: u64,
        engine_name: &'static str,
    ) -> Option<String> {
        let index = tabs.iter().position(|tab| tab.id == id)?;
        let title = tabs[index].title.clone();
        if tabs.len() == 1 {
            tabs[0] = Tab::new(allocate_tab_id(), NEWTAB_URL.to_owned(), engine_name);
            *active = 0;
            return Some(title);
        }
        tabs.remove(index);
        if index < *active {
            *active -= 1;
        } else if index == *active {
            *active = index.min(tabs.len().saturating_sub(1));
        }
        Some(title)
    }

    /// Closes a tab in the active area. Closing the only tab replaces
    /// it with a fresh New Tab so the shell never shows an empty
    /// window. Returns the closed tab's title.
    pub fn close_tab(&mut self, index: usize) -> Option<String> {
        let area = self.effective_area();
        let (closed_id, only) = {
            let tabs = self.area_tabs(area)?;
            let tab = tabs.get(index)?;
            (tab.id, tabs.len() == 1)
        };
        if let Some(tab) = self.tab_by_id(closed_id) {
            let space_id = self.space_id_of_area(area);
            Self::record_closed_tab(&mut self.closed_tabs, &tab, space_id);
        }
        self.remove_from_split(closed_id);
        if only {
            let engine_name = self.engine_name;
            let fresh = Tab::new(allocate_tab_id(), NEWTAB_URL.to_owned(), engine_name);
            let title = {
                let tabs = self.area_tabs_mut(area)?;
                let title = tabs[0].title.clone();
                tabs[0] = fresh;
                title
            };
            self.set_active_tab_idx_for_area(area, 0);
            return Some(title);
        }
        let current = self.active_tab_idx();
        let title = {
            let tabs = self.area_tabs_mut(area)?;
            let title = tabs[index].title.clone();
            tabs.remove(index);
            title
        };
        let next = if index < current {
            current.saturating_sub(1)
        } else if index == current {
            index.min(self.area_tabs(area)?.len().saturating_sub(1))
        } else {
            current
        };
        self.set_active_tab_idx_for_area(area, next);
        Some(title)
    }

    /// Remember a just-closed tab for reopen (memory-only).
    /// Private tabs and untouched New Tab pages are never recorded
    /// (F21: a private tab must not resurface via Ctrl+Shift+T; an
    /// empty newtab dupe would just reopen noise).
    fn record_closed_tab(closed: &mut VecDeque<ClosedTab>, tab: &Tab, space_id: u64) {
        if tab.private || tab.url.is_empty() {
            return;
        }
        if tab.url == NEWTAB_URL && tab.history.len() <= 1 {
            return;
        }
        closed.push_back(ClosedTab {
            url: tab.url.clone(),
            title: tab.title.clone(),
            space_id,
            pinned: tab.pinned,
        });
        while closed.len() > MAX_CLOSED_TABS {
            closed.pop_front();
        }
    }

    /// Closes a tab by id in any area (page-initiated `window.close()`).
    /// Closing an area's only tab replaces it with a fresh New Tab,
    /// mirroring `close_tab`. Returns the closed tab's title.
    pub fn close_tab_by_id(&mut self, id: u64) -> Option<String> {
        self.remove_from_split(id);
        let area = self.area_index_of_tab(id)?;
        if let Some(tab) = self.tab_by_id(id) {
            let space_id = self.space_id_of_area(area);
            Self::record_closed_tab(&mut self.closed_tabs, &tab, space_id);
        }
        if area == 0 {
            return Self::close_tab_in(
                &mut self.default_tabs,
                &mut self.default_active_tab,
                id,
                self.engine_name,
            );
        }
        let space = &mut self.spaces[area - 1];
        Self::close_tab_in(&mut space.tabs, &mut space.active_tab, id, self.engine_name)
    }

    /// Stable Space id of an area (0 = default area).
    fn space_id_of_area(&self, area: usize) -> u64 {
        if area == 0 {
            0
        } else {
            self.spaces.get(area - 1).map_or(0, |space| space.id)
        }
    }

    /// Reopen the most recently closed tab (Ctrl+Shift+T): pops the
    /// stack, restores URL/title/pin, and selects the tab in its
    /// home area — falling back to the default area (or the first
    /// named area on legacy profiles) when that area was deleted.
    /// Returns the new tab id (`None` when the stack is empty).
    pub fn reopen_closed_tab(&mut self) -> Option<u64> {
        let closed = self.closed_tabs.pop_back()?;
        // W5: resolve the home area by Space ID (index shifts after
        // deletions cannot misfile the tab into a neighboring Space).
        let target = if closed.space_id == 0 {
            if self.default_area_enabled() {
                0
            } else {
                1.min(self.spaces.len())
            }
        } else {
            self.spaces
                .iter()
                .position(|space| space.id == closed.space_id)
                .map_or_else(
                    || {
                        if self.default_area_enabled() {
                            0
                        } else {
                            1.min(self.spaces.len())
                        }
                    },
                    |index| index + 1,
                )
        };
        let id = self.open_tab_in_area(closed.url.clone(), target, false)?;
        if let Some(tab) = self.tab_mut_by_id(id) {
            tab.pinned = closed.pinned;
            if !closed.title.is_empty() {
                tab.title = closed.title.clone();
            }
        }
        self.active_space = target;
        // A split from another area must not survive the switch.
        self.split = None;
        self.split_focus = None;
        if let Some(tabs) = self.area_tabs(target) {
            if let Some(index) = tabs.iter().position(|tab| tab.id == id) {
                self.set_active_tab_idx_for_area(target, index);
            }
        }
        Some(id)
    }

    /// Duplicates a tab in its own area (Slice C2): same URL,
    /// title, pin, and privacy as the source. The copy is selected
    /// (same-area duplicate semantics via `open_tab_in_area`).
    pub fn duplicate_tab(&mut self, tab_id: u64) -> Option<u64> {
        let tab = self.tab_by_id(tab_id)?;
        let area = self.area_index_of_tab(tab_id)?;
        let id = self.open_tab_in_area(tab.url.clone(), area, tab.private)?;
        if let Some(copy) = self.tab_mut_by_id(id) {
            copy.pinned = tab.pinned;
            copy.title = tab.title.clone();
        }
        Some(id)
    }

    /// Closes every other tab in `area` except `keep_tab_id` and
    /// public tabs that are pinned or in the split tree. Private
    /// tabs are never closed implicitly (only an explicit close of
    /// that tab destroys a private tab). Closed tabs enter the
    /// reopen stack via `close_tab_by_id`. Returns the close count.
    pub fn close_other_tabs(&mut self, area: usize, keep_tab_id: u64) -> usize {
        let tabs = self.area_tabs(area).unwrap_or_default();
        if !tabs.iter().any(|tab| tab.id == keep_tab_id) {
            return 0;
        }
        let split_leaves: std::collections::HashSet<u64> = self
            .split
            .as_ref()
            .map(|tree| tree.leaves().into_iter().collect())
            .unwrap_or_default();
        let candidates: Vec<u64> = tabs
            .iter()
            .filter(|tab| {
                tab.id != keep_tab_id
                    && !tab.pinned
                    && !tab.private
                    && !split_leaves.contains(&tab.id)
            })
            .map(|tab| tab.id)
            .collect();
        candidates
            .iter()
            .filter(|&&id| self.close_tab_by_id(id).is_some())
            .count()
    }

    pub fn cycle_tab(&mut self, forward: bool) {
        let count = self.active_area_tabs().len();
        if count <= 1 {
            return;
        }
        let current = self.active_tab_idx();
        let next = if forward {
            (current + 1) % count
        } else {
            (current + count - 1) % count
        };
        self.set_active_tab_idx(next);
    }

    /// Activates `area` (`0` = default, valid only while enabled;
    /// `1..=spaces.len()` = named Spaces). Invalid areas are ignored.
    pub fn switch_space(&mut self, area: usize) {
        let valid = if area == 0 {
            self.default_area_enabled()
        } else {
            area <= self.spaces.len()
        };
        if valid {
            self.active_space = area;
        }
    }

    fn area_active_tab(&self, area: usize) -> usize {
        let stored = if area == 0 {
            self.default_active_tab
        } else {
            self.spaces
                .get(area - 1)
                .map_or(0, |space| space.active_tab)
        };
        let len = self.area_tabs(area).map_or(0, <[Tab]>::len);
        stored.min(len.saturating_sub(1))
    }

    /// Files an existing tab into `target_area`, preserving the tab
    /// object (history, title, zoom, pinned). Returns whether the
    /// tab's CEF isolation key changed (`true` = its next load lands
    /// in a different request context; the live browser keeps its
    /// creation context until recreated, so callers must not promise
    /// zero-reload). Refusals carry a static reason for UI toasts:
    /// unknown tab/area, private tab (unfileable), last tab of the
    /// source area (every area keeps at least one tab in memory).
    /// Moving within the same area is an `Ok(false)` no-op. The tab
    /// is removed from the split tree; the active area never switches.
    pub fn move_tab_to_area(
        &mut self,
        tab_id: u64,
        target_area: usize,
    ) -> Result<bool, &'static str> {
        let source_area = self.area_index_of_tab(tab_id).ok_or("unknown tab")?;
        if self.area_tabs(target_area).is_none() {
            return Err("unknown area");
        }
        if source_area == target_area {
            return Ok(false);
        }
        let (is_private, source_len) = {
            let tabs = self.area_tabs(source_area).ok_or("unknown area")?;
            let tab = tabs
                .iter()
                .find(|tab| tab.id == tab_id)
                .ok_or("unknown tab")?;
            (tab.private, tabs.len())
        };
        if is_private {
            return Err("private tabs cannot be moved");
        }
        if source_len <= 1 {
            return Err("last tab in workspace cannot be moved");
        }
        let key_before = self.space_key_of_tab(tab_id);
        self.remove_from_split(tab_id);
        let active = self.area_active_tab(source_area);
        let (tab, next_active) = {
            let tabs = self.area_tabs_mut(source_area).ok_or("unknown area")?;
            let index = tabs
                .iter()
                .position(|tab| tab.id == tab_id)
                .ok_or("unknown tab")?;
            let next_active = if index < active {
                active - 1
            } else if index == active {
                index.min(tabs.len().saturating_sub(2))
            } else {
                active
            };
            (tabs.remove(index), next_active)
        };
        self.set_active_tab_idx_for_area(source_area, next_active);
        let tabs = self.area_tabs_mut(target_area).ok_or("unknown area")?;
        tabs.push(tab);
        Ok(self.space_key_of_tab(tab_id) != key_before)
    }

    /// Opens a new tab at `url` directly in `target_area` (link
    /// filing). `private` is inherited from the source tab by the
    /// caller and preserved verbatim. Never switches the active
    /// area; when the target IS the active area the new tab is
    /// selected there. Returns the new tab id (`None` for an
    /// invalid area).
    pub fn open_tab_in_area(
        &mut self,
        url: String,
        target_area: usize,
        private: bool,
    ) -> Option<u64> {
        self.area_tabs(target_area)?;
        let id = allocate_tab_id();
        let engine_name = self.engine_name;
        let mut tab = Tab::new(id, url, engine_name);
        tab.private = private;
        let was_active_area = self.effective_area() == target_area;
        let tabs = self.area_tabs_mut(target_area)?;
        tabs.push(tab);
        let len = tabs.len();
        if was_active_area {
            self.set_active_tab_idx_for_area(target_area, len.saturating_sub(1));
        }
        Some(id)
    }

    /// Switches to `area` and opens a New Tab there (Space cards).
    pub fn open_space_with_new_tab(&mut self, area: usize) {
        let valid = if area == 0 {
            self.default_area_enabled()
        } else {
            area <= self.spaces.len()
        };
        if valid {
            self.active_space = area;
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

fn tab_to_json(tab: &Tab) -> serde_json::Value {
    serde_json::json!({
        "id": tab.id,
        "url": tab.url,
        "title": tab.title,
        "history": tab.history,
        "history_index": tab.history_index,
        "zoom_level": tab.zoom_level,
        "pinned": tab.pinned,
    })
}

/// Serialize the session (default area + named Spaces, tabs, per-tab
/// history, selection) to the JSON blob stored in the profile DB.
/// Tab ids are process-local and intentionally not persisted;
/// restore allocates fresh ones.
///
/// Blob v4: top-level `"default"` object (emitted iff the default
/// area is enabled, even with zero kept tabs) and `active_space` as
/// an AREA index. Legacy profiles (a `legacy_global` Space exists)
/// emit v4 without `"default"` — older binaries reject v4 outright
/// (no downgrade path exists) rather than silently misreading the
/// area index as a named index.
pub fn serialize_session(session: &Session) -> String {
    // Private tabs are session-only: excluded from the blob entirely
    // (and named spaces left empty by the filter are dropped). The
    // stored active_tab index is recomputed over the kept tabs.
    let default_enabled = session.default_area_enabled();
    // A legacy Space dropped as all-private leaves no global owner in
    // the blob; the default area is emitted instead (empty tabs ->
    // restore synthesizes a New Tab) so the blob stays restorable.
    let mut kept_legacy = false;
    let mut active_area_out: Option<usize> =
        (default_enabled && session.active_space == 0).then_some(0);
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
            if space.legacy_global {
                kept_legacy = true;
            }
            if space_index + 1 == session.active_space {
                active_area_out = Some(kept_space_count + 1);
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
                "tabs": kept.iter().map(|tab| tab_to_json(tab)).collect::<Vec<_>>(),
            }))
        })
        .collect();
    let emit_default = default_enabled || !kept_legacy;
    let active_space_out = active_area_out.unwrap_or(if emit_default { 0 } else { 1 });
    let mut root = serde_json::json!({
        // v1..v3: named Spaces only, `active_space` a named index.
        // v4: adds top-level "default" area; `active_space` is an
        // area index (0 = default, k = spaces[k-1]).
        "v": 4,
        "active_space": active_space_out,
        "spaces": spaces,
        "split": session.split.as_ref().map(split_to_json),
        "split_focus": session.split_focus,
    });
    if emit_default {
        let kept: Vec<&Tab> = session
            .default_tabs
            .iter()
            .filter(|tab| !tab.private)
            .collect();
        let active_tab = session
            .default_tabs
            .get(session.default_active_tab)
            .and_then(|active| kept.iter().position(|tab| tab.id == active.id))
            .unwrap_or(0);
        let default_json = serde_json::json!({
            "active_tab": active_tab,
            "tabs": kept.iter().map(|tab| tab_to_json(tab)).collect::<Vec<_>>(),
        });
        if let serde_json::Value::Object(map) = &mut root {
            map.insert("default".to_owned(), default_json);
        }
    }
    root.to_string()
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

/// Parse one blob tab list (named Space or default area) with fresh
/// ids, feeding `id_map` (old -> fresh) for split remap. `allow_empty`
/// is for the default area only (a private-only default area emits
/// zero kept tabs; the caller synthesizes a New Tab).
fn parse_blob_tabs(
    tabs_json: &[serde_json::Value],
    id_map: &mut HashMap<u64, u64>,
    allow_empty: bool,
) -> Option<Vec<Tab>> {
    if tabs_json.is_empty() {
        return allow_empty.then(Vec::new);
    }
    if tabs_json.len() > 256 {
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
            loading: false,
            muted: false,
            // F13: discarded on restore; flipped live below for
            // tabs the policy loads at startup.
            discarded: true,
            last_active_ms: 0,
            engine_name: "CEF",
        });
    }
    Some(tabs)
}

pub fn restore_session_policy(blob: &str, policy: RestorePolicy) -> Option<Session> {
    if blob.len() > 1_000_000 {
        return None;
    }
    let root: serde_json::Value = serde_json::from_str(blob).ok()?;
    // v1..v4 share the parser (newer fields are optional); any other
    // version rejects the whole blob (never partial-restore).
    let version = root.get("v")?.as_u64()?;
    if !(1..=4).contains(&version) {
        return None;
    }
    let spaces_json = root.get("spaces")?.as_array()?;
    let default_json = root.get("default");
    // Empty named list is legal only with a default area (fresh
    // profiles); the cap counts named Spaces only.
    if spaces_json.len() > MAX_SPACES || (spaces_json.is_empty() && default_json.is_none()) {
        return None;
    }
    // old serialized tab id -> freshly allocated id, for split remap.
    let mut id_map: HashMap<u64, u64> = HashMap::new();
    let mut seen_space_ids: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let mut spaces = Vec::with_capacity(spaces_json.len());
    for space_json in spaces_json {
        let tabs_json = space_json.get("tabs")?.as_array()?;
        let tabs = parse_blob_tabs(tabs_json, &mut id_map, false)?;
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
        // Duplicate persisted ids would share one isolation key for
        // two distinct Spaces — reject the blob.
        let persisted_id = space_json
            .get("id")
            .and_then(|value| value.as_u64())
            .filter(|id| *id != 0 && *id != u64::MAX);
        if let Some(pid) = persisted_id {
            if !seen_space_ids.insert(pid) {
                return None;
            }
        }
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
    let legacy_count = spaces.iter().filter(|s| s.legacy_global).count();
    // Default area (v4): never coexists with a legacy Space (both
    // would own the global key ""). A v4 blob without "default"
    // must carry exactly one legacy Space (our disabled writer).
    let (mut default_tabs, mut default_active_tab) = (Vec::new(), 0_usize);
    if let Some(default_value) = default_json {
        if legacy_count > 0 {
            return None;
        }
        let tabs_json = default_value.get("tabs")?.as_array()?;
        default_tabs = parse_blob_tabs(tabs_json, &mut id_map, true)?;
        if default_tabs.is_empty() {
            default_tabs.push(Tab::new(allocate_tab_id(), NEWTAB_URL.to_owned(), "CEF"));
        }
        default_active_tab = default_value
            .get("active_tab")
            .and_then(|value| value.as_u64())
            .map(|value| value as usize)
            .unwrap_or(0)
            .min(default_tabs.len() - 1);
    } else if version == 4 {
        if legacy_count != 1 {
            return None;
        }
    } else if legacy_count == 0 {
        // v1..v3 without a legacy Space: the global slot is free, so
        // the default area starts enabled with one New Tab.
        default_tabs.push(Tab::new(allocate_tab_id(), NEWTAB_URL.to_owned(), "CEF"));
    }
    let default_enabled = legacy_count == 0;
    // Active area remap: v4 stores an area index; v1..v3 store a
    // named index (area = named + 1).
    let raw_active = root
        .get("active_space")
        .and_then(|value| value.as_u64())
        .map(|value| value as usize);
    let active_area = if version == 4 {
        let area = raw_active.unwrap_or(0);
        if default_enabled {
            area.min(spaces.len())
        } else {
            area.min(spaces.len()).max(1)
        }
    } else if spaces.is_empty() {
        0
    } else {
        (raw_active.unwrap_or(0).saturating_add(1)).min(spaces.len())
    };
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
    if default_enabled {
        for (tab_index, tab) in default_tabs.iter_mut().enumerate() {
            let is_active = active_area == 0 && tab_index == default_active_tab;
            if restore_loads_live(policy, is_active) {
                tab.discarded = false;
            }
        }
    }
    for (space_index, space) in spaces.iter_mut().enumerate() {
        for (tab_index, tab) in space.tabs.iter_mut().enumerate() {
            let is_active = space_index + 1 == active_area && tab_index == space.active_tab;
            if restore_loads_live(policy, is_active) {
                tab.discarded = false;
            }
        }
    }
    Some(Session {
        spaces,
        default_tabs,
        default_active_tab,
        active_space: active_area,
        closed_tabs: VecDeque::new(),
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

    /// Pre-Slice-B v3 blob: Studio (legacy-global, id 7) / Research
    /// (id 8) / Personal (id 9) with the old starter tab counts.
    const LEGACY_BLOB: &str = r#"{"v":3,"active_space":0,"spaces":[{"id":7,"legacy_global":true,"name":"Studio","color":"amber","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0},{"url":"tessera://engine","history":["tessera://engine"],"history_index":0},{"url":"tessera://settings","history":["tessera://settings"],"history_index":0}]},{"id":8,"name":"Research","color":"teal","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0},{"url":"https://example.com/","history":["https://example.com/"],"history_index":0}]},{"id":9,"name":"Personal","color":"violet","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]}]}"#;

    fn legacy_session() -> Session {
        restore_session(LEGACY_BLOB).expect("legacy blob restores")
    }

    #[test]
    fn split_tree_round_trips_through_blob_and_drops_stale_leaves() {
        let mut session = Session::starter();
        let first = session.active_area_tabs()[0].id;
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
        let first = session.active_area_tabs()[0].id;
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
        let a = session2.active_area_tabs()[0].id;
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
        let session = legacy_session();
        let studio_tab = session.spaces[0].tabs[0].id;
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
        // Default-area tabs have no Space name and the global key.
        let fresh = Session::starter();
        let default_tab = fresh.default_tabs[0].id;
        assert_eq!(fresh.space_name_of_tab(default_tab), None);
        assert_eq!(fresh.space_key_of_tab(default_tab), "");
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
        let session = legacy_session();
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
        let index = session.create_space("  Focus  ").expect("creates");
        assert_eq!(index, 1, "first named Space is area 1 (0 = default)");
        assert_eq!(session.spaces.len(), 1);
        assert_eq!(
            session.active_space, active_before,
            "caller selects explicitly"
        );
        let created = &session.spaces[0];
        assert_eq!(created.name, "Focus");
        assert_ne!(created.id, 0);
        assert_eq!(
            created.color,
            SpaceColor::Amber,
            "first named Space starts at Amber"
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
        assert_eq!(restored.spaces.len(), 1);
        assert_eq!(restored.spaces[0].name, "Focus");
        assert_eq!(restored.spaces[0].id, created.id);
        assert_eq!(
            restored.default_tabs.len(),
            1,
            "default area round-trips beside named Spaces"
        );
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
        let mut session = legacy_session();
        let second_id = session.spaces[1].id;
        let third_id = session.spaces[2].id;
        // Area guards: default area undeletable, out-of-range refused.
        // Areas here: 1=Studio(legacy) 2=Research 3=Personal.
        assert!(!session.default_area_enabled());
        assert!(!session.delete_space(0), "default area is undeletable");
        assert!(!session.delete_space(99));
        // Delete the legacy Space before the active one: active
        // follows its Space, and the default area enables.
        session.switch_space(3);
        assert!(session.delete_space(1));
        assert_eq!(session.spaces.len(), 2);
        assert!(session.default_area_enabled());
        assert_eq!(session.default_tabs.len(), 1, "default seeded on enable");
        assert_eq!(session.active_space, 2, "active follows Personal");
        assert_eq!(session.active_named_space().map(|s| s.id), Some(third_id));
        // Delete the active area: neighbor takes over.
        assert!(session.delete_space(2));
        assert_eq!(session.spaces.len(), 1);
        assert_eq!(session.spaces[0].id, second_id);
        assert_eq!(session.active_space, 1);
        // The last NAMED Space may go now (default area remains).
        assert!(session.delete_space(1));
        assert!(session.spaces.is_empty());
        assert_eq!(session.active_space, 0, "lands on the default area");
        assert_eq!(session.active_area_tabs().len(), 1);
        assert!(!session.delete_space(0), "default area refused");
        let blob = serialize_session(&session);
        let restored = restore_session(&blob).expect("default-only blob restores");
        assert!(restored.spaces.is_empty());
        assert_eq!(restored.default_tabs.len(), 1);
    }

    #[test]
    fn delete_space_clears_split_referencing_it_but_keeps_unrelated_split() {
        let mut session = legacy_session();
        let a_tab = session.spaces[0].tabs[0].id;
        let b_tab = session.spaces[1].tabs[0].id;
        session.switch_space(1);
        let other_tab = session.new_tab_with_url("https://example.org/".to_owned(), false);
        // Split across areas 1 (Studio) and 2 (Research).
        let mut tree = SplitTree::new(a_tab);
        assert!(tree.add_right(a_tab, b_tab));
        assert!(tree.add_right(a_tab, other_tab));
        session.split = Some(tree);
        session.split_focus = Some(b_tab);
        // Deleting an unrelated area (3 = Personal) keeps the split.
        assert!(session.delete_space(3));
        assert!(session.split.is_some(), "unrelated delete keeps split");
        assert_eq!(session.split_focus, Some(b_tab));
        // Deleting a split-referenced area (2 = Research) clears it.
        assert!(session.delete_space(2));
        assert!(session.split.is_none(), "referenced delete clears split");
        assert!(session.split_focus.is_none());
        // Deleting the active area also clears any split.
        let mut session = legacy_session();
        let t0 = session.spaces[0].tabs[0].id;
        let t1 = session.new_tab_with_url("https://example.net/".to_owned(), false);
        let mut tree = SplitTree::new(t0);
        assert!(tree.add_right(t0, t1));
        session.split = Some(tree);
        session.split_focus = Some(t0);
        session.switch_space(1);
        assert!(session.delete_space(1));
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
        let session = legacy_session();
        assert!(session.spaces[0].legacy_global, "fixture Studio is legacy");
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
        let area = renamed.create_space("Fresh").expect("creates");
        assert!(
            !renamed.spaces[area - 1].legacy_global,
            "area index returned"
        );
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
            loading: false,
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
    fn open_pinned_essential_tab_creates_one_discarded_pin_without_selecting() {
        let mut session = Session::starter();
        let active_before = session.active_tab().expect("starter active").id;
        let id = session
            .open_pinned_essential_tab("news.ycombinator.com")
            .expect("creates");
        let tab = session.tab_by_id(id).expect("created tab");
        assert!(tab.pinned);
        assert!(
            tab.discarded,
            "pinned essential stays unloaded until opened"
        );
        assert_eq!(tab.url, "https://news.ycombinator.com/");
        assert_eq!(
            session.active_tab().expect("active").id,
            active_before,
            "creating an essential must not steal selection"
        );
        assert_eq!(
            session.pinned_tab_id_for_host("news.ycombinator.com"),
            Some(id)
        );
        // Exactly one: a second open for the same host creates nothing.
        assert_eq!(
            session.open_pinned_essential_tab("news.ycombinator.com"),
            None
        );
        let count = session
            .default_tabs
            .iter()
            .chain(session.spaces.iter().flat_map(|space| &space.tabs))
            .filter(|tab| tab.pinned && host_of(&tab.url) == "news.ycombinator.com")
            .count();
        assert_eq!(count, 1);
        // A `www.` spelling of the same host resolves to the same pin.
        let mut session2 = Session::starter();
        let other = session2.new_tab_with_url("https://www.example.com/path".to_owned(), false);
        assert_eq!(session2.toggle_pinned(other), Some(true));
        assert_eq!(session2.pinned_tab_id_for_host("example.com"), Some(other));
        assert_eq!(session2.pinned_tab_id_for_host("other.example.com"), None);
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
        assert!(restored.default_tabs.iter().all(|t| !t.private));
    }

    #[test]
    fn serialize_remaps_active_space_when_earlier_space_dropped() {
        let mut session = legacy_session();
        // Make the legacy Space all-private so it drops out entirely.
        for tab in &mut session.spaces[0].tabs {
            tab.private = true;
        }
        session.active_space = 2; // Research area
        let blob = serialize_session(&session);
        let restored = restore_session(&blob).expect("restores");
        assert_eq!(
            restored.active_named_space().map(|s| s.name.as_str()),
            Some("Research")
        );
        assert_eq!(restored.active_space, 1, "area remapped over the drop");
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
        assert_eq!(restored.default_tabs.len(), session.default_tabs.len());
        for (before, after) in session.default_tabs.iter().zip(&restored.default_tabs) {
            assert_eq!(before.url, after.url);
            assert_eq!(before.history, after.history);
            assert_eq!(before.history_index, after.history_index);
            assert_ne!(before.id, after.id);
        }
        assert_eq!(restored.default_active_tab, session.default_active_tab);
        assert!(restore_session("not json").is_none());
        assert!(restore_session("{}").is_none());
        assert!(restore_session(r#"{"v":99,"spaces":[]}"#).is_none());
        assert!(restore_session(r#"{"v":1,"spaces":[]}"#).is_none());
    }

    #[test]
    fn starter_has_zero_named_spaces_and_one_default_tab() {
        let session = Session::starter();
        assert!(session.spaces.is_empty());
        assert_eq!(session.default_tabs.len(), 1);
        assert_eq!(session.active_area(), 0);
        assert_eq!(
            session.active_tab().map(|t| t.url.as_str()),
            Some(NEWTAB_URL)
        );
        assert_eq!(session.total_tabs(), 1);
        assert_eq!(session.active_url(), NEWTAB_URL);
        assert!(session.default_area_enabled());
        assert_eq!(session.area_count(), 1);
    }

    #[test]
    fn starter_default_tab_uses_global_context() {
        let session = Session::starter();
        let tab_id = session.default_tabs[0].id;
        assert_eq!(session.space_key_of_tab(tab_id), "");
        assert_eq!(session.space_name_of_tab(tab_id), None);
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
        session.new_tab_with_url(ENGINE_URL.to_owned(), false);
        session.new_tab_with_url(SETTINGS_URL.to_owned(), false);
        session.select_tab(1);
        let closed = session.close_tab(1);
        assert_eq!(closed.as_deref(), Some("CEF Engine"));
        assert_eq!(session.active_area_tabs().len(), 2);
        assert_eq!(session.default_active_tab, 1);
        assert_eq!(session.active_url(), SETTINGS_URL);

        session.select_tab(0);
        session.close_tab(1);
        assert_eq!(session.default_active_tab, 0);

        let closed_last = session
            .close_tab(0)
            .expect("closing the only tab returns its title");
        assert_eq!(closed_last, "New Tab");
        assert_eq!(session.active_area_tabs().len(), 1);
        assert_eq!(session.active_url(), NEWTAB_URL);
        assert!(session.close_tab(5).is_none());
    }

    #[test]
    fn new_tabs_and_cycling_wrap() {
        let mut session = Session::starter();
        let id = session.new_tab();
        assert!(id > 0);
        assert_eq!(session.active_area_tabs().len(), 2);
        assert_eq!(session.default_active_tab, 1);
        session.cycle_tab(true);
        assert_eq!(session.default_active_tab, 0);
        session.cycle_tab(false);
        assert_eq!(session.default_active_tab, 1);
    }

    #[test]
    fn popup_tab_adopts_into_opener_space() {
        let mut session = Session::starter();
        let research_area = session.create_space("Research").expect("creates");
        let opener_id = session.spaces[0].tabs[0].id;
        let popup_id = allocate_tab_id();
        session.open_popup_tab(
            popup_id,
            opener_id,
            "https://example.com/popup".to_owned(),
            true,
            false,
        );
        assert_eq!(
            session.active_space, research_area,
            "foreground popup activates its area"
        );
        let space = &session.spaces[0];
        assert_eq!(space.tabs.len(), 2);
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
        assert_eq!(session.spaces[0].tabs.len(), 2);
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
        assert_eq!(session.spaces[0].tabs.len(), 3);
        // An opener in the default area adopts there too.
        let default_opener = session.default_tabs[0].id;
        let default_popup = allocate_tab_id();
        session.open_popup_tab(
            default_popup,
            default_opener,
            "https://example.com/dpop".to_owned(),
            false,
            false,
        );
        assert_eq!(session.default_tabs.len(), 2);
    }

    #[test]
    fn extension_tab_adopts_with_flags_and_ignores_duplicates() {
        let mut session = Session::starter();
        let research_area = session.create_space("Research").expect("creates");
        let opener_id = session.spaces[0].tabs[0].id;
        let tab_id = allocate_tab_id();
        session.open_extension_tab(
            tab_id,
            opener_id,
            "tessera-extension://0123456789abcdef0123456789abcdef/dashboard.html".to_owned(),
            true,
            true,
            true,
        );
        assert_eq!(session.active_space, research_area);
        let tab = session.spaces[0]
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .expect("extension tab adopted");
        assert!(tab.private);
        assert!(tab.pinned);
        assert_eq!(
            tab.url,
            "tessera-extension://0123456789abcdef0123456789abcdef/dashboard.html"
        );
        assert_eq!(session.spaces[0].active_tab, 1);
        // Duplicate adoption is ignored.
        session.open_extension_tab(
            tab_id,
            opener_id,
            "https://example.com/other".to_owned(),
            true,
            false,
            false,
        );
        assert_eq!(session.spaces[0].tabs.len(), 2);
        // Background extension tabs do not steal activation.
        let background_id = allocate_tab_id();
        session.switch_space(0);
        session.open_extension_tab(
            background_id,
            opener_id,
            "https://example.com/bg".to_owned(),
            false,
            false,
            false,
        );
        assert_eq!(session.active_space, 0);
        let background = session.spaces[0]
            .tabs
            .iter()
            .find(|tab| tab.id == background_id)
            .expect("background extension tab adopted");
        assert!(!background.private);
        assert!(!background.pinned);
    }

    #[test]
    fn new_tab_with_url_opens_selected_tab_at_url() {
        let mut session = Session::starter();
        let before = session.active_area_tabs().len();
        let id = session.new_tab_with_url("https://example.com/linked".to_owned(), false);
        assert_eq!(session.active_area_tabs().len(), before + 1);
        let active = session.active_tab().expect("active tab");
        assert_eq!(active.id, id);
        assert_eq!(active.url, "https://example.com/linked");
    }

    #[test]
    fn close_tab_by_id_closes_in_any_space() {
        let mut session = Session::starter();
        session.create_space("Research").expect("creates");
        session.create_space("Personal").expect("creates");
        session.switch_space(1);
        session.new_tab_with_url("https://example.com/extra".to_owned(), false);
        let research_tab = session.spaces[0].tabs[0].id;
        let closed = session.close_tab_by_id(research_tab);
        assert!(closed.is_some());
        assert_eq!(session.spaces[0].tabs.len(), 1);
        assert!(session.close_tab_by_id(u64::MAX).is_none());
        // Closing a Space's only tab replaces it with a fresh New Tab.
        let personal_only = session.spaces[1].tabs[0].id;
        assert!(session.close_tab_by_id(personal_only).is_some());
        assert_eq!(session.spaces[1].tabs.len(), 1);
        assert_eq!(session.spaces[1].tabs[0].url, NEWTAB_URL);
        // The default area's only tab replaces too.
        let default_only = session.default_tabs[0].id;
        assert!(session.close_tab_by_id(default_only).is_some());
        assert_eq!(session.default_tabs.len(), 1);
        assert_eq!(session.default_tabs[0].url, NEWTAB_URL);
    }

    #[test]
    fn switching_spaces_and_opening_space_cards() {
        let mut session = Session::starter();
        let research = session.create_space("Research").expect("creates");
        let personal = session.create_space("Personal").expect("creates");
        session.switch_space(research);
        assert_eq!(
            session.active_named_space().map(|s| s.name.as_str()),
            Some("Research")
        );
        assert_eq!(session.active_url(), NEWTAB_URL);
        session.open_space_with_new_tab(personal);
        assert_eq!(
            session.active_named_space().map(|s| s.name.as_str()),
            Some("Personal")
        );
        assert_eq!(session.active_area_tabs().len(), 2);
        assert_eq!(session.active_tab_idx(), 1);
        session.switch_space(99);
        assert_eq!(
            session.active_named_space().map(|s| s.name.as_str()),
            Some("Personal")
        );
        session.switch_tab_in_area(0, 0);
        assert_eq!(session.active_area(), 0);
        assert_eq!(session.active_url(), NEWTAB_URL);
        session.switch_tab_in_area(research, 0);
        assert_eq!(
            session.active_named_space().map(|s| s.name.as_str()),
            Some("Research")
        );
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
        assert_eq!(restored.active_area(), 0);
        let live: Vec<_> = restored
            .default_tabs
            .iter()
            .filter(|t| !t.discarded)
            .collect();
        assert_eq!(live.len(), 1, "exactly the active tab loads live");
        assert_eq!(
            live[0].id,
            restored.default_tabs[restored.default_active_tab].id
        );
        assert!(restored
            .default_tabs
            .iter()
            .all(|t| !t.url.is_empty() && !t.title.is_empty()));

        let restored_all = restore_session_policy(&blob, RestorePolicy::All).expect("restores");
        assert!(
            restored_all.default_tabs.iter().all(|t| !t.discarded)
                && restored_all
                    .spaces
                    .iter()
                    .all(|s| s.tabs.iter().all(|t| !t.discarded)),
            "restore-all loads every tab live"
        );
    }

    #[test]
    fn default_only_session_round_trips() {
        let mut session = Session::starter();
        session.new_tab(); // 2 default tabs, 0 named
        let restored = restore_session(&serialize_session(&session)).expect("restores");
        assert!(restored.spaces.is_empty());
        assert_eq!(restored.default_tabs.len(), 2);
        assert_eq!(restored.active_area(), 0);
        assert_eq!(restored.default_active_tab, 1);
        assert!(restored.default_area_enabled());
    }

    #[test]
    fn v3_legacy_blob_restores_without_default_area() {
        // Gate: existing profiles keep tabs, ids, and contexts
        // verbatim; Studio owns ""; no two areas share a key.
        let restored = legacy_session();
        assert!(!restored.default_area_enabled());
        assert!(restored.default_tabs.is_empty());
        assert_eq!(
            restored.spaces.iter().filter(|s| s.legacy_global).count(),
            1
        );
        assert!(
            restored.active_area() >= 1,
            "legacy profiles never sit on area 0"
        );
        let keys: Vec<String> = restored
            .spaces
            .iter()
            .map(|s| restored.space_key_of_tab(s.tabs[0].id))
            .collect();
        assert_eq!(
            keys,
            vec!["".to_owned(), "id:8".to_owned(), "id:9".to_owned()]
        );
        let mut deduped = keys.clone();
        deduped.sort();
        deduped.dedup();
        assert_eq!(deduped.len(), keys.len(), "isolation keys are injective");
        assert_eq!(restored.spaces[0].tabs.len(), 3);
        assert_eq!(restored.spaces[1].tabs.len(), 2);
        assert_eq!(restored.spaces[2].tabs.len(), 1);
    }

    #[test]
    fn v4_default_plus_legacy_blob_is_rejected() {
        // Crafted collision: default area AND a legacy Space would
        // both own the global key "".
        let blob = r#"{"v":4,"active_space":0,"default":{"active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]},"spaces":[{"id":7,"legacy_global":true,"name":"Studio","color":"amber","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]}]}"#;
        assert!(restore_session(blob).is_none());
    }

    #[test]
    fn duplicate_persisted_space_ids_are_rejected() {
        let blob = r#"{"v":3,"active_space":0,"spaces":[{"id":7,"name":"One","color":"amber","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]},{"id":7,"name":"Two","color":"teal","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]}]}"#;
        assert!(restore_session(blob).is_none());
    }

    #[test]
    fn private_only_default_area_round_trips() {
        let mut session = Session::starter();
        session.default_tabs[0].private = true;
        let blob = serialize_session(&session);
        assert!(!blob.contains("private"));
        let restored = restore_session(&blob).expect("restores");
        assert!(restored.spaces.is_empty());
        assert_eq!(restored.default_tabs.len(), 1, "synthesized New Tab");
        assert_eq!(restored.default_tabs[0].url, NEWTAB_URL);
        assert!(!restored.default_tabs[0].private);
    }

    #[test]
    fn move_tab_between_default_and_named_preserves_history() {
        let mut session = Session::starter();
        let area = session.create_space("Research").expect("creates");
        let tab_id = session.new_tab_with_url("https://example.com/a".to_owned(), false);
        session.navigate_active("https://example.com/b".to_owned());
        let history_before = session.tab_by_id(tab_id).expect("tab").history.clone();
        assert_eq!(
            session.move_tab_to_area(tab_id, area),
            Ok(true),
            "default -> named changes the isolation key"
        );
        let moved = session
            .area_tabs(area)
            .expect("target tabs")
            .iter()
            .find(|tab| tab.id == tab_id)
            .expect("tab filed into target");
        assert_eq!(moved.history, history_before, "history preserved");
        assert_eq!(moved.url, "https://example.com/b");
        assert_eq!(session.area_index_of_tab(tab_id), Some(area));
        assert_eq!(
            session.active_area(),
            0,
            "move never switches the active area"
        );
    }

    #[test]
    fn move_tab_refusals_and_noop() {
        let mut session = Session::starter();
        let area = session.create_space("Research").expect("creates");
        // Same-area move is a no-op (not an error).
        assert_eq!(
            session.move_tab_to_area(session.default_tabs[0].id, 0),
            Ok(false)
        );
        // Unknown tab / area.
        assert_eq!(session.move_tab_to_area(u64::MAX, area), Err("unknown tab"));
        let tab_id = session.new_tab_with_url("https://example.com/x".to_owned(), false);
        assert_eq!(session.move_tab_to_area(tab_id, 99), Err("unknown area"));
        // Private tabs are unfileable.
        let private_id = session.new_private_tab();
        assert_eq!(
            session.move_tab_to_area(private_id, area),
            Err("private tabs cannot be moved")
        );
        // Last tab of a named Space cannot leave it.
        let seed_id = session.spaces[0].tabs[0].id;
        assert_eq!(
            session.move_tab_to_area(seed_id, 0),
            Err("last tab in workspace cannot be moved")
        );
        // Default area also refuses to empty itself.
        let solo = {
            let mut s = Session::starter();
            s.create_space("Solo").expect("creates");
            s
        };
        let mut solo = solo;
        assert!(matches!(
            solo.move_tab_to_area(solo.default_tabs[0].id, 1),
            Err("last tab in workspace cannot be moved")
        ));
    }

    #[test]
    fn move_pinned_tab_keeps_pin_and_split_leaf_is_pruned() {
        let mut session = Session::starter();
        let area = session.create_space("Research").expect("creates");
        let first = session.default_tabs[0].id;
        let second = session.new_tab_with_url("https://example.com/p".to_owned(), false);
        let third = session.new_tab_with_url("https://example.com/q".to_owned(), false);
        assert_eq!(session.toggle_pinned(second), Some(true));
        let mut tree = SplitTree::new(first);
        assert!(tree.add_right(first, second));
        assert!(tree.add_right(second, third));
        session.split = Some(tree);
        session.split_focus = Some(second);
        assert_eq!(session.move_tab_to_area(second, area), Ok(true));
        let moved = session.tab_by_id(second).expect("moved tab");
        assert!(moved.pinned, "pin preserved across filing");
        let tree = session.split.as_ref().expect("split survives");
        assert!(!tree.leaves().contains(&second), "leaf pruned on move-out");
        assert_eq!(tree.leaves(), vec![first, third]);
        assert_ne!(session.split_focus, Some(second));
    }

    #[test]
    fn open_tab_in_named_area_keeps_active_area_and_privacy() {
        let mut session = Session::starter();
        let area = session.create_space("Research").expect("creates");
        // Non-private link into a background area: active unchanged.
        let id = session
            .open_tab_in_area("https://example.com/link".to_owned(), area, false)
            .expect("opens");
        assert_eq!(session.active_area(), 0);
        let tab = session.tab_by_id(id).expect("opened tab");
        assert!(!tab.private);
        assert_eq!(session.area_index_of_tab(id), Some(area));
        // Private source stays private in the target area.
        let private_id = session
            .open_tab_in_area("https://example.com/secret".to_owned(), area, true)
            .expect("opens");
        assert!(session.tab_by_id(private_id).expect("tab").private);
        // Into the active area: selected there.
        let here = session
            .open_tab_in_area("https://example.com/here".to_owned(), 0, false)
            .expect("opens");
        assert_eq!(session.active_tab().map(|t| t.id), Some(here));
        // Invalid area.
        assert_eq!(
            session.open_tab_in_area("https://example.com/no".to_owned(), 42, false),
            None
        );
    }

    #[test]
    fn moved_tab_keys_follow_area() {
        let mut session = Session::starter();
        let area = session.create_space("Research").expect("creates");
        let tab_id = session.new_tab_with_url("https://example.com/k".to_owned(), false);
        assert_eq!(session.space_key_of_tab(tab_id), "", "default is global");
        assert_eq!(session.move_tab_to_area(tab_id, area), Ok(true));
        assert_eq!(
            session.space_key_of_tab(tab_id),
            space_isolation_key(session.spaces[0].id)
        );
        assert_eq!(session.move_tab_to_area(tab_id, 0), Ok(true));
        assert_eq!(session.space_key_of_tab(tab_id), "", "back to global");
    }

    #[test]
    fn max_persisted_space_id_never_aliases_new_space() {
        // Security regression: a crafted u64::MAX id must not pin the
        // allocator counter into handing the same id to a new Space.
        let blob = r#"{"v":3,"active_space":0,"spaces":[{"id":18446744073709551615,"name":"Crafted","color":"amber","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]}]}"#;
        let mut restored = restore_session(blob).expect("MAX id blob restores");
        let crafted_key = restored.space_key_of_tab(restored.spaces[0].tabs[0].id);
        let area = restored.create_space("Fresh").expect("creates");
        let fresh = &restored.spaces[area - 1];
        assert_ne!(fresh.id, 0);
        assert_ne!(fresh.id, u64::MAX);
        assert_ne!(
            space_isolation_key(fresh.id),
            crafted_key,
            "new Space must not share the crafted Space's context"
        );
    }

    #[test]
    fn crafted_huge_active_space_never_panics() {
        // v1..v3 active named index goes through saturating +1.
        let blob3 = r#"{"v":3,"active_space":18446744073709551615,"spaces":[{"id":7,"name":"Studio","color":"amber","description":"","active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]}]}"#;
        let restored = restore_session(blob3).expect("huge v3 active restores clamped");
        assert_eq!(restored.active_area(), 1);
        // v4 area index huge: clamped to the last area.
        let blob4 = r#"{"v":4,"active_space":18446744073709551615,"default":{"active_tab":0,"tabs":[{"url":"tessera://newtab","history":["tessera://newtab"],"history_index":0}]},"spaces":[]}"#;
        let restored4 = restore_session(blob4).expect("huge v4 active restores clamped");
        assert_eq!(restored4.active_area(), 0);
    }

    #[test]
    fn reopen_restores_url_title_pin_and_area() {
        let mut session = Session::starter();
        let id = session.new_tab_with_url("https://example.org/p".to_owned(), false);
        assert_eq!(session.toggle_pinned(id), Some(true));
        assert!(session.close_tab_by_id(id).is_some());
        let reopened = session.reopen_closed_tab().expect("reopens");
        let tab = session.tab_by_id(reopened).expect("restored tab");
        assert_eq!(tab.url, "https://example.org/p");
        assert_eq!(tab.title, "example.org");
        assert!(tab.pinned, "pin restored");
        assert!(!tab.private);
        assert_eq!(session.active_area(), 0);
        assert_eq!(session.active_tab().map(|t| t.id), Some(reopened));
        assert_eq!(session.reopen_closed_tab(), None, "stack drained");
    }

    #[test]
    fn reopen_never_records_private_or_blank_newtab() {
        let mut session = Session::starter();
        let private_id = session.new_private_tab();
        assert!(session.close_tab_by_id(private_id).is_some());
        assert!(session.closed_tabs.is_empty(), "private never recorded");
        // Closing the untouched New Tab (only tab) records nothing.
        let newtab_id = session.default_tabs[0].id;
        assert!(session.close_tab_by_id(newtab_id).is_some());
        assert!(session.closed_tabs.is_empty(), "blank newtab dupe skipped");
        assert_eq!(session.reopen_closed_tab(), None);
    }

    #[test]
    fn reopen_stack_evicts_oldest_beyond_cap() {
        let mut session = Session::starter();
        let mut ids = Vec::new();
        for i in 0..25 {
            ids.push(session.new_tab_with_url(format!("https://example.com/{i}"), false));
        }
        for id in &ids {
            assert!(session.close_tab_by_id(*id).is_some());
        }
        assert_eq!(session.closed_tabs.len(), MAX_CLOSED_TABS);
        let reopened = session.reopen_closed_tab().expect("reopens newest");
        assert_eq!(
            session.tab_by_id(reopened).expect("tab").url,
            "https://example.com/24",
            "most recent close reopens first (LIFO)"
        );
    }

    #[test]
    fn reopen_deleted_area_falls_back_to_default() {
        let mut session = Session::starter();
        let area = session.create_space("Research").expect("creates");
        session.switch_space(area);
        let id = session.new_tab_with_url("https://example.com/gone".to_owned(), false);
        session.switch_space(0);
        assert!(session.close_tab_by_id(id).is_some());
        assert!(session.delete_space(area), "named area deletable");
        let reopened = session.reopen_closed_tab().expect("reopens in default");
        assert_eq!(session.active_area(), 0);
        assert_eq!(session.area_index_of_tab(reopened), Some(0));
        assert_eq!(
            session.tab_by_id(reopened).expect("tab").url,
            "https://example.com/gone"
        );
    }

    #[test]
    fn close_other_tabs_protects_pinned_private_and_split() {
        let mut session = Session::starter();
        let keep = session.new_tab_with_url("https://example.com/keep".to_owned(), false);
        let closable = session.new_tab_with_url("https://example.com/a".to_owned(), false);
        let pinned = session.new_tab_with_url("https://example.com/b".to_owned(), false);
        assert_eq!(session.toggle_pinned(pinned), Some(true));
        let split_tab = session.new_tab_with_url("https://example.com/c".to_owned(), false);
        let private_id = session.new_private_tab();
        let mut tree = SplitTree::new(keep);
        assert!(tree.add_right(keep, split_tab));
        session.split = Some(tree);
        // The starter New Tab also closes (plain, unpinned) but is
        // not recorded (blank-newtab rule) — count is 2, stack is 1.
        assert_eq!(
            session.close_other_tabs(0, keep),
            2,
            "only plain tabs close"
        );
        assert!(session.tab_by_id(closable).is_none());
        assert!(session.tab_by_id(pinned).is_some(), "pinned protected");
        assert!(
            session.tab_by_id(split_tab).is_some(),
            "split leaf protected"
        );
        assert!(session.tab_by_id(private_id).is_some(), "private protected");
        assert_eq!(session.closed_tabs.len(), 1, "closed tab is reopenable");
        // Unknown keep id / area: nothing closes.
        assert_eq!(session.close_other_tabs(0, u64::MAX), 0);
        assert_eq!(session.close_other_tabs(99, keep), 0);
    }

    #[test]
    fn duplicate_tab_keeps_url_title_pin_and_privacy() {
        let mut session = Session::starter();
        let id = session.new_tab_with_url("https://example.com/dup".to_owned(), false);
        assert_eq!(session.toggle_pinned(id), Some(true));
        let copy = session.duplicate_tab(id).expect("duplicates");
        assert_ne!(copy, id);
        let tab = session.tab_by_id(copy).expect("copy");
        assert_eq!(tab.url, "https://example.com/dup");
        assert!(tab.pinned);
        assert!(!tab.private);
        assert_eq!(session.area_index_of_tab(copy), Some(0));
        assert_eq!(session.active_tab().map(|t| t.id), Some(copy));
        // Private source duplicates stay private.
        let private_id = session.new_private_tab();
        let private_copy = session.duplicate_tab(private_id).expect("duplicates");
        assert!(session.tab_by_id(private_copy).expect("copy").private);
        assert_eq!(session.duplicate_tab(u64::MAX), None);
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
