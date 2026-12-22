//! Importer snapshot readers (welcome import step): explicit opt-in
//! only. Source profile files are copied to a temp snapshot dir,
//! parsers read the copies only, and copies are deleted when the
//! preview build returns. Live databases are never opened in place,
//! so a running source browser cannot be locked or half-read.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::core::settings::BrowserOrigin;
use crate::platform::browser_detect::{BrowserKind, DetectedBrowser};

/// How many newest history URLs the preview sample carries.
pub const HISTORY_SAMPLE_LIMIT: usize = 5;

/// Chromium stores times as microseconds since 1601-01-01; this is
/// the offset to the Unix epoch in milliseconds.
const CHROMIUM_EPOCH_OFFSET_MS: i64 = 11_644_473_600_000;

/// Honest label for Chromium cookies/passwords until the decrypt
/// spike (Task 7) proves what the user context can read.
const CHROMIUM_BLOCKED_REASON: &str = "Chromium app-bound encryption (pending importer spike)";

/// Busy timeout for snapshot-copy connections: a copied DB must
/// never hang the preview on a transient lock.
const SNAPSHOT_BUSY_TIMEOUT: Duration = Duration::from_secs(2);

/// One explicitly selected source profile to snapshot-read. Carries
/// the existence-checked profile dir from detection; content reads
/// happen only on temp copies made by [`build_import_preview`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserProfileSource {
    /// Welcome origin pack this browser belongs to.
    pub origin: BrowserOrigin,
    /// Detector display name (e.g. "Google Chrome").
    pub display_name: &'static str,
    /// Snapshot reader family (Chromium vs Firefox layouts).
    pub kind: BrowserKind,
    /// Existence-checked profile root from detection. May be a
    /// browser root (`User Data`, `Mozilla\Firefox`) or a profile
    /// dir itself; resolution lives in the snapshot step.
    pub profile_dir: PathBuf,
}

impl BrowserProfileSource {
    /// Builds a source from a detection result, or `None` when the
    /// detector found the executable but no profile dir (nothing to
    /// snapshot-read, so import stays unavailable for that browser).
    pub fn from_detected(detected: &DetectedBrowser) -> Option<Self> {
        let profile_dir = detected.profile_dir.clone()?;
        Some(Self {
            origin: detected.origin,
            display_name: detected.display_name,
            kind: detected.kind,
            profile_dir,
        })
    }
}

/// One flattened bookmark from a snapshot copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportBookmark {
    /// Bookmark title (URL fallback when the source name is empty).
    pub title: String,
    /// Bookmark target URL.
    pub url: String,
    /// Ancestor folder names joined with `/` (empty at the root).
    pub folder_path: String,
}

/// One history row from a snapshot copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportHistoryEntry {
    /// Visited URL.
    pub url: String,
    /// Page title as recorded by the source (may be empty).
    pub title: String,
    /// Last visit time as Unix milliseconds (0 when unknown).
    pub visited_at_ms: i64,
}

/// Honest per-category availability for the preview UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportAvailability {
    /// Category was snapshot-read; payload is the entry count.
    Available(usize),
    /// Category exists but cannot be read yet; payload explains why.
    Blocked(&'static str),
    /// Category/file absent or not read by this core.
    Unavailable,
}

/// Preview model built from snapshot copies only. `history` holds
/// the full newest-first rows for the later apply step;
/// `history_count`/`history_sample` are its display projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportPreview {
    /// Source this preview was snapshotted from.
    pub source: BrowserProfileSource,
    /// Flattened bookmarks (empty when unavailable/unreadable).
    pub bookmarks: Vec<ImportBookmark>,
    /// Full newest-first history rows (`history.len()`).
    pub history: Vec<ImportHistoryEntry>,
    /// `history.len()`, kept as the display count.
    pub history_count: usize,
    /// Newest history URLs, capped at [`HISTORY_SAMPLE_LIMIT`].
    pub history_sample: Vec<String>,
    /// Cookie category availability (honest label, see variants).
    pub cookies: ImportAvailability,
    /// Password category availability (honest label, see variants).
    pub passwords: ImportAvailability,
    /// Snapshot time as Unix milliseconds.
    pub snapshot_at_ms: i64,
}

/// Import snapshot failures. Per-category source problems (missing,
/// locked, or malformed files) degrade to empty categories inside
/// [`build_import_preview`]; this error is reserved for snapshot
/// setup failures and direct parser calls.
#[derive(Debug)]
pub enum ImportError {
    /// Temp snapshot directory could not be created/copied into.
    Io(std::io::Error),
    /// A copied file could not be parsed as its expected format.
    Parse(String),
    /// A copied SQLite database could not be opened or queried.
    Database(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "import snapshot io error: {err}"),
            Self::Parse(msg) => write!(f, "import parse error: {msg}"),
            Self::Database(msg) => write!(f, "import database error: {msg}"),
        }
    }
}

impl std::error::Error for ImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Parse(_) | Self::Database(_) => None,
        }
    }
}

impl From<std::io::Error> for ImportError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Temp snapshot dir deleted on drop (including error returns), so
/// copies never outlive the preview build.
struct SnapshotDir {
    path: PathBuf,
}

impl SnapshotDir {
    fn create(temp_root: &Path) -> std::result::Result<Self, ImportError> {
        std::fs::create_dir_all(temp_root)?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0);
        let path = temp_root.join(format!("tessera-import-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }
}

impl Drop for SnapshotDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn sibling_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Copies one source file (plus its `-wal` sidecar for SQLite) into
/// the snapshot dir. Returns `None` — category unavailable, never a
/// hang — when the source is missing or cannot be copied (e.g. a
/// running browser holds it locked). A present `-wal` that fails to
/// copy also yields `None`: reading the main file alone could be a
/// half-read snapshot.
fn copy_snapshot_file(source: &Path, snapshot_dir: &Path, file_name: &str) -> Option<PathBuf> {
    if !source.is_file() {
        return None;
    }
    let dest = snapshot_dir.join(file_name);
    std::fs::copy(source, &dest).ok()?;
    let wal_source = sibling_with_suffix(source, "-wal");
    if wal_source.is_file()
        && std::fs::copy(&wal_source, sibling_with_suffix(&dest, "-wal")).is_err()
    {
        let _ = std::fs::remove_file(&dest);
        return None;
    }
    Some(dest)
}

fn sorted_subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(std::result::Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs
}

/// Resolves the concrete profile dir under a detected root: the
/// root itself when it directly holds a marker file, else the
/// first sorted subdir (or `Profiles\<name>` subdir) that does.
/// Existence/name checks only — no content is read here, and this
/// runs only after the user explicitly picks a source to import.
fn resolve_profile_dir(root: &Path, markers: &[&str]) -> PathBuf {
    let has_marker = |dir: &Path| markers.iter().any(|marker| dir.join(marker).is_file());
    if has_marker(root) {
        return root.to_path_buf();
    }
    let mut candidates = sorted_subdirs(root);
    candidates.extend(sorted_subdirs(&root.join("Profiles")));
    candidates
        .into_iter()
        .find(|dir| has_marker(dir))
        .unwrap_or_else(|| root.to_path_buf())
}

fn open_snapshot_db(path: &Path) -> std::result::Result<Connection, ImportError> {
    if !path.is_file() {
        return Err(ImportError::Database(format!(
            "snapshot database missing: {}",
            path.display()
        )));
    }
    // Read-write open on our temp copy so SQLite can recover a
    // copied WAL; the source file is never opened.
    let conn = Connection::open(path)
        .map_err(|err| ImportError::Database(format!("open snapshot db: {err}")))?;
    conn.busy_timeout(SNAPSHOT_BUSY_TIMEOUT)
        .map_err(|err| ImportError::Database(format!("snapshot db busy timeout: {err}")))?;
    Ok(conn)
}

fn chromium_unix_ms(webkit_us: i64) -> i64 {
    if webkit_us <= 0 {
        return 0;
    }
    (webkit_us / 1000).saturating_sub(CHROMIUM_EPOCH_OFFSET_MS)
}

/// Parses Chromium `Bookmarks` JSON bytes into flat entries in
/// depth-first order. Folder entries become `folder_path` segments.
pub fn parse_chromium_bookmarks(
    bytes: &[u8],
) -> std::result::Result<Vec<ImportBookmark>, ImportError> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|err| ImportError::Parse(format!("chromium bookmarks json: {err}")))?;
    let mut out = Vec::new();
    let mut folder_stack: Vec<String> = Vec::new();
    if let Some(roots) = value.get("roots").and_then(|r| r.as_object()) {
        for root in roots.values() {
            walk_chromium_node(root, &mut folder_stack, &mut out);
        }
    }
    Ok(out)
}

fn walk_chromium_node(
    node: &serde_json::Value,
    folder_stack: &mut Vec<String>,
    out: &mut Vec<ImportBookmark>,
) {
    let node_type = node
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let name = node
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    if node_type == "url" {
        let Some(url) = node.get("url").and_then(|v| v.as_str()) else {
            return;
        };
        if url.is_empty() {
            return;
        }
        out.push(ImportBookmark {
            title: if name.is_empty() {
                url.to_owned()
            } else {
                name.to_owned()
            },
            url: url.to_owned(),
            folder_path: folder_stack.join("/"),
        });
        return;
    }
    // Folders carry `type: "folder"`; the children fallback covers
    // exports that omit the type on container nodes.
    let is_folder = node_type == "folder" || node.get("children").is_some();
    if !is_folder {
        return;
    }
    let pushed = !name.is_empty();
    if pushed {
        folder_stack.push(name.to_owned());
    }
    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for child in children {
            walk_chromium_node(child, folder_stack, out);
        }
    }
    if pushed {
        folder_stack.pop();
    }
}

/// Reads newest-first history rows from a copied Chromium `History`
/// database, honouring an inclusive Unix-ms retention cutoff
/// (`None` keeps everything). Hidden rows are excluded.
pub fn parse_chromium_history(
    db_path: &Path,
    cutoff_ms: Option<i64>,
) -> std::result::Result<Vec<ImportHistoryEntry>, ImportError> {
    let conn = open_snapshot_db(db_path)?;
    let mut stmt = conn
        .prepare(
            "SELECT url, title, last_visit_time FROM urls \
             WHERE COALESCE(hidden, 0) = 0 ORDER BY last_visit_time DESC",
        )
        .map_err(|err| ImportError::Database(format!("chromium history schema: {err}")))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .map_err(|err| ImportError::Database(format!("chromium history query: {err}")))?;
    let mut out = Vec::new();
    for row in rows {
        let (url, title, last_visit_time) =
            row.map_err(|err| ImportError::Database(format!("chromium history row: {err}")))?;
        let visited_at_ms = chromium_unix_ms(last_visit_time);
        if cutoff_ms.is_some_and(|cutoff| visited_at_ms < cutoff) {
            continue;
        }
        out.push(ImportHistoryEntry {
            url,
            title: title.unwrap_or_default(),
            visited_at_ms,
        });
    }
    Ok(out)
}

/// Reads bookmarks + history from a copied Firefox `places.sqlite`.
/// Bookmarks keep their folder path reconstructed from the
/// `moz_bookmarks` parent chain; history is `moz_places` rows with
/// visits, newest first, honouring the inclusive retention cutoff.
pub fn parse_firefox_places(
    db_path: &Path,
    cutoff_ms: Option<i64>,
) -> std::result::Result<(Vec<ImportBookmark>, Vec<ImportHistoryEntry>), ImportError> {
    let conn = open_snapshot_db(db_path)?;

    let mut history_stmt = conn
        .prepare(
            "SELECT url, title, last_visit_date FROM moz_places \
             WHERE visit_count > 0 AND last_visit_date IS NOT NULL \
             ORDER BY last_visit_date DESC",
        )
        .map_err(|err| ImportError::Database(format!("firefox places schema: {err}")))?;
    let history_rows = history_stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .map_err(|err| ImportError::Database(format!("firefox history query: {err}")))?;
    let mut history = Vec::new();
    for row in history_rows {
        let (url, title, last_visit_us) =
            row.map_err(|err| ImportError::Database(format!("firefox history row: {err}")))?;
        let visited_at_ms = last_visit_us / 1000;
        if cutoff_ms.is_some_and(|cutoff| visited_at_ms < cutoff) {
            continue;
        }
        history.push(ImportHistoryEntry {
            url,
            title: title.unwrap_or_default(),
            visited_at_ms,
        });
    }

    // Folder id -> (title, parent, type) for path reconstruction.
    let mut folders: HashMap<i64, (String, i64, i64)> = HashMap::new();
    {
        let mut folder_stmt = conn
            .prepare("SELECT id, title, parent, type FROM moz_bookmarks")
            .map_err(|err| ImportError::Database(format!("firefox bookmarks schema: {err}")))?;
        let folder_rows = folder_stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })
            .map_err(|err| ImportError::Database(format!("firefox folders query: {err}")))?;
        for row in folder_rows {
            let (id, title, parent, kind) =
                row.map_err(|err| ImportError::Database(format!("firefox folder row: {err}")))?;
            folders.insert(id, (title.unwrap_or_default(), parent, kind));
        }
    }

    let mut bookmark_stmt = conn
        .prepare(
            "SELECT b.parent, b.title, p.title, p.url FROM moz_bookmarks b \
             JOIN moz_places p ON p.id = b.fk WHERE b.type = 1 \
             ORDER BY b.dateAdded ASC, b.id ASC",
        )
        .map_err(|err| ImportError::Database(format!("firefox bookmarks query: {err}")))?;
    let bookmark_rows = bookmark_stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(|err| ImportError::Database(format!("firefox bookmarks query: {err}")))?;
    let mut bookmarks = Vec::new();
    for row in bookmark_rows {
        let (parent, bookmark_title, place_title, url) =
            row.map_err(|err| ImportError::Database(format!("firefox bookmark row: {err}")))?;
        if url.is_empty() {
            continue;
        }
        let title = bookmark_title
            .filter(|t| !t.is_empty())
            .or(place_title)
            .unwrap_or_default();
        bookmarks.push(ImportBookmark {
            title: if title.is_empty() { url.clone() } else { title },
            url,
            folder_path: firefox_folder_path(parent, &folders),
        });
    }
    Ok((bookmarks, history))
}

fn firefox_folder_path(parent: i64, folders: &HashMap<i64, (String, i64, i64)>) -> String {
    // moz_bookmarks type 2 = folder; the depth cap breaks parent cycles.
    let mut segments: Vec<String> = Vec::new();
    let mut current = parent;
    for _ in 0..32 {
        if current == 0 {
            break;
        }
        let Some((title, parent_id, kind)) = folders.get(&current) else {
            break;
        };
        if *kind == 2 && !title.is_empty() {
            segments.push(title.clone());
        }
        current = *parent_id;
    }
    segments.reverse();
    segments.join("/")
}

fn chromium_preview_parts(
    source: &BrowserProfileSource,
    snapshot_dir: &Path,
) -> (Vec<ImportBookmark>, Vec<ImportHistoryEntry>) {
    let profile = resolve_profile_dir(&source.profile_dir, &["Bookmarks", "History"]);
    let bookmarks = copy_snapshot_file(&profile.join("Bookmarks"), snapshot_dir, "Bookmarks")
        .and_then(|copy| std::fs::read(&copy).ok())
        .and_then(|bytes| parse_chromium_bookmarks(&bytes).ok())
        .unwrap_or_default();
    let history = copy_snapshot_file(&profile.join("History"), snapshot_dir, "History")
        .and_then(|copy| parse_chromium_history(&copy, None).ok())
        .unwrap_or_default();
    (bookmarks, history)
}

fn firefox_preview_parts(
    source: &BrowserProfileSource,
    snapshot_dir: &Path,
) -> (Vec<ImportBookmark>, Vec<ImportHistoryEntry>) {
    let profile = resolve_profile_dir(&source.profile_dir, &["places.sqlite"]);
    copy_snapshot_file(
        &profile.join("places.sqlite"),
        snapshot_dir,
        "places.sqlite",
    )
    .and_then(|copy| parse_firefox_places(&copy, None).ok())
    .unwrap_or_default()
}

/// Builds an import preview from temp snapshot copies of the
/// source profile files. Copies are deleted before this returns
/// (also on error); the source profile is never opened in place.
/// Missing, locked, or malformed per-category files degrade to
/// empty categories with honest availability labels instead of
/// failing the whole preview.
pub fn build_import_preview(
    source: &BrowserProfileSource,
    temp_root: &Path,
) -> std::result::Result<ImportPreview, ImportError> {
    let snapshot = SnapshotDir::create(temp_root)?;
    let (bookmarks, history, cookies, passwords) = match source.kind {
        BrowserKind::Chromium => {
            let (bookmarks, history) = chromium_preview_parts(source, &snapshot.path);
            (
                bookmarks,
                history,
                ImportAvailability::Blocked(CHROMIUM_BLOCKED_REASON),
                ImportAvailability::Blocked(CHROMIUM_BLOCKED_REASON),
            )
        }
        BrowserKind::Firefox => {
            let (bookmarks, history) = firefox_preview_parts(source, &snapshot.path);
            (
                bookmarks,
                history,
                ImportAvailability::Unavailable,
                ImportAvailability::Unavailable,
            )
        }
    };
    let history_sample: Vec<String> = history
        .iter()
        .take(HISTORY_SAMPLE_LIMIT)
        .map(|entry| entry.url.clone())
        .collect();
    Ok(ImportPreview {
        source: source.clone(),
        bookmarks,
        history_count: history.len(),
        history_sample,
        history,
        cookies,
        passwords,
        snapshot_at_ms: now_unix_ms(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::settings::BrowserOrigin;
    use crate::platform::browser_detect::{BrowserKind, DetectedBrowser};
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    const BASE_MS: i64 = 1_700_000_000_000;
    const WEBKIT_EPOCH_OFFSET_MS: i64 = 11_644_473_600_000;

    struct TempDir {
        root: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "tessera-import-test-{}-{name}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&root).expect("temp root");
            Self { root }
        }

        fn join(&self, rel: &str) -> PathBuf {
            self.root.join(rel)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn chromium_webkit_us(unix_ms: i64) -> i64 {
        (unix_ms + WEBKIT_EPOCH_OFFSET_MS) * 1000
    }

    fn write_chromium_history(path: &Path, rows: &[(&str, &str, i64, i64)]) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("parent dir");
        }
        let conn = rusqlite::Connection::open(path).expect("history db");
        conn.execute(
            "CREATE TABLE urls (id INTEGER PRIMARY KEY, url TEXT, title TEXT, \
             visit_count INTEGER, hidden INTEGER, last_visit_time INTEGER)",
            [],
        )
        .expect("urls table");
        for (index, (url, title, unix_ms, hidden)) in rows.iter().enumerate() {
            conn.execute(
                "INSERT INTO urls (id, url, title, visit_count, hidden, last_visit_time) \
                 VALUES (?1, ?2, ?3, 1, ?4, ?5)",
                rusqlite::params![
                    index as i64 + 1,
                    url,
                    title,
                    hidden,
                    chromium_webkit_us(*unix_ms)
                ],
            )
            .expect("url row");
        }
    }

    fn write_firefox_places(path: &Path) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("parent dir");
        }
        let conn = rusqlite::Connection::open(path).expect("places db");
        conn.execute(
            "CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT, title TEXT, \
             visit_count INTEGER, hidden INTEGER, last_visit_date INTEGER)",
            [],
        )
        .expect("moz_places table");
        conn.execute(
            "CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, \
             parent INTEGER, position INTEGER, title TEXT, dateAdded INTEGER)",
            [],
        )
        .expect("moz_bookmarks table");
        for (id, url, title, visits, last_ms) in [
            (100_i64, "https://ff-old.example/", "FF Old", 3_i64, BASE_MS),
            (
                101,
                "https://ff-new.example/",
                "FF New",
                1,
                BASE_MS + 120_000,
            ),
            (102, "https://ff-bookmark.example/", "Bookmark Only", 0, 0),
        ] {
            let last_us: rusqlite::types::Value = if last_ms > 0 {
                (last_ms * 1000).into()
            } else {
                rusqlite::types::Value::Null
            };
            conn.execute(
                "INSERT INTO moz_places (id, url, title, visit_count, hidden, last_visit_date) \
                 VALUES (?1, ?2, ?3, ?4, 0, ?5)",
                rusqlite::params![id, url, title, visits, last_us],
            )
            .expect("place row");
        }
        for (id, kind, fk, parent, title) in [
            (2_i64, 2_i64, None::<i64>, 0_i64, "Bookmarks Toolbar"),
            (10, 2, None, 2, "Reading"),
            (11, 1, Some(102), 10, "Saved Page"),
        ] {
            conn.execute(
                "INSERT INTO moz_bookmarks (id, type, fk, parent, position, title, dateAdded) \
                 VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)",
                rusqlite::params![id, kind, fk, parent, title, BASE_MS * 1000],
            )
            .expect("bookmark row");
        }
    }

    const CHROMIUM_BOOKMARKS_JSON: &str = r#"{
        "roots": {
            "bookmark_bar": {"type": "folder", "name": "Bookmarks bar", "children": [
                {"type": "url", "name": "Work Site", "url": "https://work.example/"},
                {"type": "folder", "name": "Deep", "children": [
                    {"type": "url", "name": "Deep Page", "url": "https://deep.example/page"}
                ]}
            ]},
            "other": {"type": "folder", "name": "Other bookmarks", "children": [
                {"type": "url", "name": "Other Page", "url": "https://other.example/"}
            ]},
            "synced": {"type": "folder", "name": "Mobile bookmarks", "children": []}
        },
        "version": 1
    }"#;

    fn chromium_source(profile_dir: PathBuf) -> BrowserProfileSource {
        BrowserProfileSource {
            origin: BrowserOrigin::ChromeEdge,
            display_name: "Google Chrome",
            kind: BrowserKind::Chromium,
            profile_dir,
        }
    }

    fn firefox_source(profile_dir: PathBuf) -> BrowserProfileSource {
        BrowserProfileSource {
            origin: BrowserOrigin::FirefoxFloorp,
            display_name: "Firefox",
            kind: BrowserKind::Firefox,
            profile_dir,
        }
    }

    fn assert_temp_root_empty(temp_root: &Path) {
        let leftovers: Vec<PathBuf> = std::fs::read_dir(temp_root)
            .expect("temp root listing")
            .map(|entry| entry.expect("dir entry").path())
            .collect();
        assert!(
            leftovers.is_empty(),
            "snapshot copies leaked: {leftovers:?}"
        );
    }

    #[test]
    fn chromium_bookmarks_json_folders_flatten_to_entries() {
        let parsed = parse_chromium_bookmarks(CHROMIUM_BOOKMARKS_JSON.as_bytes())
            .expect("bookmarks fixture parses");
        assert_eq!(
            parsed,
            vec![
                ImportBookmark {
                    title: "Work Site".into(),
                    url: "https://work.example/".into(),
                    folder_path: "Bookmarks bar".into(),
                },
                ImportBookmark {
                    title: "Deep Page".into(),
                    url: "https://deep.example/page".into(),
                    folder_path: "Bookmarks bar/Deep".into(),
                },
                ImportBookmark {
                    title: "Other Page".into(),
                    url: "https://other.example/".into(),
                    folder_path: "Other bookmarks".into(),
                },
            ]
        );
    }

    #[test]
    fn chromium_history_newest_first_and_respects_retention_cutoff() {
        let temp = TempDir::new("chromium-history");
        let db = temp.join("History");
        write_chromium_history(
            &db,
            &[
                ("https://old.example/", "Old", BASE_MS, 0),
                ("https://mid.example/", "Mid", BASE_MS + 60_000, 0),
                ("https://new.example/", "New", BASE_MS + 120_000, 0),
                ("https://hidden.example/", "Hidden", BASE_MS + 180_000, 1),
            ],
        );

        let all = parse_chromium_history(&db, None).expect("history parses");
        let urls: Vec<&str> = all.iter().map(|entry| entry.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://new.example/",
                "https://mid.example/",
                "https://old.example/"
            ],
            "newest-first, hidden rows excluded"
        );
        assert_eq!(all[0].visited_at_ms, BASE_MS + 120_000);
        assert_eq!(all[0].title, "New");

        let kept = parse_chromium_history(&db, Some(BASE_MS + 60_000)).expect("cutoff parses");
        let kept_urls: Vec<&str> = kept.iter().map(|entry| entry.url.as_str()).collect();
        assert_eq!(
            kept_urls,
            ["https://new.example/", "https://mid.example/"],
            "cutoff is inclusive"
        );
    }

    #[test]
    fn firefox_places_returns_bookmarks_and_history() {
        let temp = TempDir::new("firefox-places");
        let db = temp.join("places.sqlite");
        write_firefox_places(&db);

        let (bookmarks, history) = parse_firefox_places(&db, None).expect("places parses");
        assert_eq!(
            bookmarks,
            vec![ImportBookmark {
                title: "Saved Page".into(),
                url: "https://ff-bookmark.example/".into(),
                folder_path: "Bookmarks Toolbar/Reading".into(),
            }]
        );
        let urls: Vec<&str> = history.iter().map(|entry| entry.url.as_str()).collect();
        assert_eq!(
            urls,
            ["https://ff-new.example/", "https://ff-old.example/"],
            "bookmark-only place (visit_count 0) is not history"
        );
        assert_eq!(history[0].visited_at_ms, BASE_MS + 120_000);

        let (kept_bookmarks, kept_history) =
            parse_firefox_places(&db, Some(BASE_MS + 60_000)).expect("cutoff parses");
        assert_eq!(
            kept_bookmarks.len(),
            1,
            "bookmarks ignore the history cutoff"
        );
        assert_eq!(kept_history.len(), 1);
        assert_eq!(kept_history[0].url, "https://ff-new.example/");
    }

    #[test]
    fn build_preview_chromium_snapshots_copies_and_cleans_up() {
        let temp = TempDir::new("preview-chromium");
        let user_data = temp.join("User Data");
        let profile = user_data.join("Default");
        std::fs::create_dir_all(&profile).expect("profile dir");
        let bookmarks_path = profile.join("Bookmarks");
        let history_path = profile.join("History");
        std::fs::write(&bookmarks_path, CHROMIUM_BOOKMARKS_JSON).expect("bookmarks file");
        write_chromium_history(
            &history_path,
            &[
                ("https://old.example/", "Old", BASE_MS, 0),
                ("https://new.example/", "New", BASE_MS + 120_000, 0),
            ],
        );
        let bookmarks_before = std::fs::read(&bookmarks_path).expect("bookmarks bytes");
        let history_before = std::fs::read(&history_path).expect("history bytes");

        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview =
            build_import_preview(&chromium_source(user_data), &temp_root).expect("preview builds");

        assert_eq!(preview.bookmarks.len(), 3);
        assert_eq!(preview.history_count, 2);
        assert_eq!(
            preview.history_sample,
            ["https://new.example/", "https://old.example/"],
            "sample is newest-first up to HISTORY_SAMPLE_LIMIT (5)"
        );
        assert!(matches!(preview.cookies, ImportAvailability::Blocked(_)));
        assert!(matches!(preview.passwords, ImportAvailability::Blocked(_)));
        assert!(preview.snapshot_at_ms > 0);
        assert_eq!(
            std::fs::read(&bookmarks_path).expect("bookmarks after"),
            bookmarks_before,
            "source bookmarks untouched"
        );
        assert_eq!(
            std::fs::read(&history_path).expect("history after"),
            history_before,
            "source history untouched"
        );
        assert_temp_root_empty(&temp_root);
    }

    #[test]
    fn build_preview_firefox_places_snapshot_cleans_up() {
        let temp = TempDir::new("preview-firefox");
        let profiles_root = temp.join("Firefox");
        let places = profiles_root.join(r"Profiles\xyz.default-release\places.sqlite");
        write_firefox_places(&places);
        let places_before = std::fs::read(&places).expect("places bytes");

        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(&firefox_source(profiles_root), &temp_root)
            .expect("preview builds");

        assert_eq!(preview.bookmarks.len(), 1);
        assert_eq!(
            preview.bookmarks[0].folder_path,
            "Bookmarks Toolbar/Reading"
        );
        assert_eq!(preview.history_count, 2);
        assert_eq!(
            preview.history_sample,
            ["https://ff-new.example/", "https://ff-old.example/"]
        );
        assert_eq!(preview.cookies, ImportAvailability::Unavailable);
        assert_eq!(preview.passwords, ImportAvailability::Unavailable);
        assert_eq!(
            std::fs::read(&places).expect("places after"),
            places_before,
            "source places untouched"
        );
        assert_temp_root_empty(&temp_root);
    }

    #[test]
    fn build_preview_missing_files_are_unavailable_never_panic() {
        let temp = TempDir::new("preview-missing");
        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");

        let chromium =
            build_import_preview(&chromium_source(temp.join("empty-chromium")), &temp_root)
                .expect("missing chromium files still preview");
        assert!(chromium.bookmarks.is_empty());
        assert_eq!(chromium.history_count, 0);
        assert!(chromium.history_sample.is_empty());
        assert!(matches!(chromium.cookies, ImportAvailability::Blocked(_)));

        let firefox = build_import_preview(&firefox_source(temp.join("empty-firefox")), &temp_root)
            .expect("missing firefox files still preview");
        assert!(firefox.bookmarks.is_empty());
        assert_eq!(firefox.history_count, 0);
        assert_eq!(firefox.cookies, ImportAvailability::Unavailable);
        assert_eq!(firefox.passwords, ImportAvailability::Unavailable);
        assert_temp_root_empty(&temp_root);
    }

    #[test]
    fn build_preview_malformed_bookmarks_never_panics() {
        let temp = TempDir::new("preview-malformed");
        let profile = temp.join("profile");
        std::fs::create_dir_all(&profile).expect("profile dir");
        std::fs::write(profile.join("Bookmarks"), b"not json at all").expect("garbage file");

        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(&chromium_source(profile), &temp_root)
            .expect("malformed source still previews the other categories");
        assert!(preview.bookmarks.is_empty());
        assert_temp_root_empty(&temp_root);
    }

    #[test]
    fn profile_source_from_detected_requires_a_profile_dir() {
        let detected = DetectedBrowser {
            origin: BrowserOrigin::ChromeEdge,
            display_name: "Google Chrome",
            exe_found: true,
            kind: BrowserKind::Chromium,
            profile_dir: Some(PathBuf::from(r"C:\fake\User Data")),
        };
        let source = BrowserProfileSource::from_detected(&detected).expect("profile dir present");
        assert_eq!(source.kind, BrowserKind::Chromium);
        assert_eq!(source.display_name, "Google Chrome");
        assert_eq!(source.profile_dir, PathBuf::from(r"C:\fake\User Data"));

        let exe_only = DetectedBrowser {
            profile_dir: None,
            ..detected
        };
        assert!(BrowserProfileSource::from_detected(&exe_only).is_none());
    }
}
