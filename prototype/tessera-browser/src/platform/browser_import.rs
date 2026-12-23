//! Importer snapshot readers (welcome import step): explicit opt-in
//! only. Source profile files are copied to a temp snapshot dir,
//! parsers read the copies only, and copies are deleted when the
//! preview build returns. Live databases are never opened in place,
//! so a running source browser cannot be locked; torn copies from a
//! live-writing source are caught by `PRAGMA integrity_check` on the
//! copy and degrade that category to an honest `Unavailable` label
//! (best-effort snapshot, never a fabricated zero count). Apply
//! writes bookmarks/history into a `ProfileStore` idempotently;
//! cookies/passwords stay `Blocked` per the spike note on
//! `CHROMIUM_BLOCKED_REASON` and are never read or decrypted here.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::core::settings::BrowserOrigin;
use crate::core::storage::ProfileStore;
use crate::platform::browser_detect::{BrowserKind, DetectedBrowser};

/// How many newest history URLs the preview sample carries.
pub const HISTORY_SAMPLE_LIMIT: usize = 5;

/// Chromium stores times as microseconds since 1601-01-01; this is
/// the offset to the Unix epoch in milliseconds.
const CHROMIUM_EPOCH_OFFSET_MS: i64 = 11_644_473_600_000;

// Spike outcome (Task 7, timeboxed, fixture-only): a throwaway
// DPAPI blob round-trips in user context, but Chrome v20
// `encrypted_key` ("APPB" prefix) is a DPAPI-NG blob scoped to
// Chrome's identity and unwrapped only by its elevated service; a
// plain CryptUnprotectData attempt on an APPB-shaped fixture blob
// fails. Fixture v20 cookie rows parse, yet AES-256-GCM decryption
// needs that unwrapped key, and no AES crate is locked (BCrypt
// would need new `unsafe` outside `engine/cef*`). Cookies and
// passwords therefore stay Blocked; passwords would additionally
// require the vault-unlock/Windows Hello gate, never bypassed here.
/// Honest label for Chromium cookies/passwords after the spike.
const CHROMIUM_BLOCKED_REASON: &str =
    "Chromium app-bound encryption (v20): key unwrapping requires Chrome's elevated service";

/// Report reason when the user did not select a category.
pub const APPLY_NOT_SELECTED_REASON: &str = "not selected for import";

/// Report reason when a selected category has no readable source.
pub const APPLY_UNAVAILABLE_REASON: &str = "source category unavailable";

/// Honest label for a snapshot copy whose `integrity_check` failed:
/// the copy is torn or corrupt, so any count parsed from it would
/// be fabrication.
const INTEGRITY_FAILED_REASON: &str = "snapshot copy failed integrity check (torn or corrupt)";

/// Honest label for a snapshot copy that could not be made (source
/// missing or locked). Missing-file categories use plain
/// `Unavailable`; copy failures explain themselves here.
const COPY_FAILED_REASON: &str = "snapshot copy failed (source missing, locked, or unreadable)";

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

/// Preview model built from snapshot copies only. History is
/// **bounded**: full rows are never retained — `history_count` is a
/// `COUNT(*)` over the cutoff-filtered set and `history_sample` is
/// the newest [`HISTORY_SAMPLE_LIMIT`] URLs. Task 7's apply step
/// re-snapshots with the same cutoff rather than consuming retained
/// rows. Every category carries an honest [`ImportAvailability`]:
/// a locked/corrupt/missing read never presents as a fabricated
/// zero count. Invariants: `history_count == 0` and an empty
/// `history_sample` are meaningful only when
/// `history == Available(0)`; when `history` is not `Available`,
/// the preview shows the label, not a count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportPreview {
    /// Source this preview was snapshotted from.
    pub source: BrowserProfileSource,
    /// Flattened bookmarks (empty unless `bookmarks` is `Available`).
    pub bookmarks: Vec<ImportBookmark>,
    /// Bookmark category availability (honest label, see variants).
    pub bookmarks_availability: ImportAvailability,
    /// History entries matching the cutoff (0 unless `Available`).
    pub history_count: usize,
    /// Newest history URLs, capped at [`HISTORY_SAMPLE_LIMIT`].
    pub history_sample: Vec<String>,
    /// History category availability (honest label, see variants).
    pub history_availability: ImportAvailability,
    /// Retention cutoff applied to history (Unix ms, inclusive;
    /// `None` = keep everything).
    pub history_cutoff_ms: Option<i64>,
    /// Cookie category availability (honest label, see variants).
    pub cookies: ImportAvailability,
    /// Password category availability (honest label, see variants).
    pub passwords: ImportAvailability,
    /// Snapshot time as Unix milliseconds.
    pub snapshot_at_ms: i64,
}

/// Per-category opt-in for [`apply_import`]. All-false (the default)
/// writes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportChoices {
    pub bookmarks: bool,
    pub history: bool,
    pub cookies: bool,
    pub passwords: bool,
}

/// Outcome for one category of an apply. `skipped` never fabricates
/// a count: blocked/unavailable categories report `0` skipped with
/// the reason in `reason`; an applied category reports duplicate or
/// guard-filtered rows as skipped with `reason: None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportCategoryReport {
    /// Rows newly inserted into the profile store.
    pub applied: usize,
    /// Rows considered but not inserted (duplicates, guards, or a
    /// not-selected/blocked category with a known count).
    pub skipped: usize,
    /// Why the whole category was skipped, when it was.
    pub reason: Option<&'static str>,
}

/// Per-category import outcome. Carries counts and reasons only —
/// never imported values, so reports are safe to log or display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub bookmarks: ImportCategoryReport,
    pub history: ImportCategoryReport,
    pub cookies: ImportCategoryReport,
    pub passwords: ImportCategoryReport,
}

/// How many bookmark rows the page payload sample carries. The
/// preview retains every row for apply; the page shows a bounded
/// sample so a huge source profile cannot bloat the push script.
const PAYLOAD_BOOKMARK_SAMPLE_LIMIT: usize = 5;

/// Per-string cap (chars) for sample text in the page payload.
/// Source titles/URLs are unbounded in theory; truncating here
/// keeps the whole payload far under the engine's 32 KiB push cap
/// so an oversize sample degrades to a shortened preview instead
/// of dropping the push silently. Display-only: apply always uses
/// the preview's retained rows, never the truncated sample.
const PAYLOAD_SAMPLE_TEXT_MAX_CHARS: usize = 256;

fn truncate_sample_text(text: &str) -> String {
    if text.chars().count() <= PAYLOAD_SAMPLE_TEXT_MAX_CHARS {
        text.to_owned()
    } else {
        text.chars().take(PAYLOAD_SAMPLE_TEXT_MAX_CHARS).collect()
    }
}

/// Category availability as a page-payload fragment: `available`
/// with its count, `blocked` with the model's reason verbatim, or
/// plain `unavailable` (no invented reason text).
fn availability_fragment(availability: &ImportAvailability) -> serde_json::Value {
    match availability {
        ImportAvailability::Available(count) => serde_json::json!({
            "state": "available",
            "count": count,
        }),
        ImportAvailability::Blocked(reason) => serde_json::json!({
            "state": "blocked",
            "reason": reason,
        }),
        ImportAvailability::Unavailable => serde_json::json!({
            "state": "unavailable",
        }),
    }
}

/// Page payload for a built preview (welcome step pushed via
/// `window.__tesseraImportPreview`): per-category state/counts,
/// blocked reasons verbatim from the model, and bounded samples.
/// Counts are snapshot-at-preview values; history is re-read at
/// apply time, so the page must not promise them as exact.
#[must_use]
pub fn import_preview_payload(preview: &ImportPreview) -> serde_json::Value {
    let mut bookmarks = availability_fragment(&preview.bookmarks_availability);
    bookmarks["id"] = serde_json::json!("bookmarks");
    bookmarks["sample"] = serde_json::json!(preview
        .bookmarks
        .iter()
        .take(PAYLOAD_BOOKMARK_SAMPLE_LIMIT)
        .map(|bookmark| serde_json::json!({
            "title": truncate_sample_text(&bookmark.title),
            "url": truncate_sample_text(&bookmark.url),
            "folder": truncate_sample_text(&bookmark.folder_path),
        }))
        .collect::<Vec<_>>());
    let mut history = availability_fragment(&preview.history_availability);
    history["id"] = serde_json::json!("history");
    // The retained count/sample are meaningful only when Available;
    // the fragment carries no count otherwise, and the sample stays
    // empty because the preview only fills it for Available.
    let sample: Vec<serde_json::Value> = preview
        .history_sample
        .iter()
        .map(|url| serde_json::json!(truncate_sample_text(url)))
        .collect();
    history["sample"] = serde_json::json!(sample);
    let mut cookies = availability_fragment(&preview.cookies);
    cookies["id"] = serde_json::json!("cookies");
    let mut passwords = availability_fragment(&preview.passwords);
    passwords["id"] = serde_json::json!("passwords");
    serde_json::json!({
        "status": "preview",
        "source": preview.source.display_name,
        "snapshot_at_ms": preview.snapshot_at_ms,
        "categories": [bookmarks, history, cookies, passwords],
    })
}

/// Page payload for a finished apply: per-category applied/skipped
/// counts and the model's reason where the category was skipped.
#[must_use]
pub fn import_report_payload(report: &ImportReport) -> serde_json::Value {
    fn category(id: &str, report: &ImportCategoryReport) -> serde_json::Value {
        serde_json::json!({
            "id": id,
            "applied": report.applied,
            "skipped": report.skipped,
            "reason": report.reason,
        })
    }
    serde_json::json!({
        "status": "report",
        "categories": [
            category("bookmarks", &report.bookmarks),
            category("history", &report.history),
            category("cookies", &report.cookies),
            category("passwords", &report.passwords),
        ],
    })
}

/// Page payload for a failed preview/confirm: a message and no
/// counts, so a failure can never masquerade as a partial report
/// (apply `Err` may still have landed idempotent rows — the
/// caller's message says retry is safe).
#[must_use]
pub fn import_error_payload(message: &str) -> serde_json::Value {
    serde_json::json!({
        "status": "error",
        "message": message,
    })
}

/// Import snapshot failures. Per-category source problems (missing,
/// locked, torn, or malformed files) degrade to honest
/// `Unavailable`/`Blocked` labels inside [`build_import_preview`];
/// this error is reserved for snapshot setup failures (temp dir)
/// and direct parser calls.
#[derive(Debug)]
pub enum ImportError {
    /// Temp snapshot directory could not be created/copied into.
    Io(std::io::Error),
    /// A copied file could not be parsed as its expected format.
    Parse(String),
    /// A copied SQLite database could not be opened or queried.
    Database(String),
    /// The target profile store rejected a write.
    Storage(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "import snapshot io error: {err}"),
            Self::Parse(msg) => write!(f, "import parse error: {msg}"),
            Self::Database(msg) => write!(f, "import database error: {msg}"),
            Self::Storage(msg) => write!(f, "import profile store error: {msg}"),
        }
    }
}

impl std::error::Error for ImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Parse(_) | Self::Database(_) | Self::Storage(_) => None,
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

/// Why a snapshot copy could not be made. Distinguishes a genuinely
/// absent source file (plain `Unavailable`) from a present file
/// that failed to copy (`Blocked` with a reason) so the preview
/// never misreports a locked browser as "0 entries".
enum CopyFailure {
    /// Source file does not exist.
    Missing,
    /// Source exists but could not be copied (locked/unreadable),
    /// or a present `-wal`/`-journal` sidecar failed to copy.
    Failed,
}

/// Copies one source file (plus its `-wal` and `-journal` sidecars
/// for SQLite) into the snapshot dir. Best-effort snapshot of a
/// possibly live-writing database: the copy is sequential and
/// non-atomic, so a sidecar failure aborts the copy (`Failed`) and
/// callers gate parsing on `PRAGMA integrity_check` (see
/// [`open_snapshot_db`]) rather than trusting torn bytes.
fn copy_snapshot_file(
    source: &Path,
    snapshot_dir: &Path,
    file_name: &str,
) -> std::result::Result<PathBuf, CopyFailure> {
    if !source.is_file() {
        return Err(CopyFailure::Missing);
    }
    let dest = snapshot_dir.join(file_name);
    std::fs::copy(source, &dest).map_err(|_| CopyFailure::Failed)?;
    for suffix in ["-wal", "-journal"] {
        let sidecar_source = sibling_with_suffix(source, suffix);
        if sidecar_source.is_file()
            && std::fs::copy(&sidecar_source, sibling_with_suffix(&dest, suffix)).is_err()
        {
            let _ = std::fs::remove_file(&dest);
            let _ = std::fs::remove_file(sibling_with_suffix(&dest, suffix));
            return Err(CopyFailure::Failed);
        }
    }
    Ok(dest)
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
    // The copy of a live-writing DB is non-atomic and may be torn
    // (main file and sidecars copied at different instants).
    // Refuse to parse any bytes SQLite does not vouch for: a
    // failed check yields `Database`, which the preview maps to an
    // honest `Blocked(INTEGRITY_FAILED_REASON)` label instead of
    // silently reporting whatever rows survived the tear.
    let integrity: String = conn
        .query_row("PRAGMA integrity_check(100)", [], |row| row.get(0))
        .map_err(|err| ImportError::Database(format!("integrity check: {err}")))?;
    if integrity != "ok" {
        return Err(ImportError::Database(format!(
            "integrity check failed: {integrity}"
        )));
    }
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

/// Bounded history projection for the preview: a `COUNT(*)` plus
/// the newest sample URLs. Full rows are never materialized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryPreview {
    /// Entries matching the cutoff (hidden rows excluded).
    pub count: usize,
    /// Newest URLs, capped at [`HISTORY_SAMPLE_LIMIT`].
    pub sample: Vec<String>,
}

/// Chromium cutoff predicate in WebKit-µs units: the SQL-side
/// equivalent of `chromium_unix_ms(t) >= cutoff_ms`, computed as
/// `t >= (cutoff_ms + epoch offset) * 1000` (saturating, so an
/// extreme cutoff cannot overflow into false matches).
fn chromium_cutoff_webkit_us(cutoff_ms: Option<i64>) -> Option<i64> {
    cutoff_ms.map(|cutoff| {
        cutoff
            .saturating_add(CHROMIUM_EPOCH_OFFSET_MS)
            .saturating_mul(1000)
    })
}

/// Counts and samples a copied Chromium `History` database with
/// the retention cutoff applied **in SQL**. Never materializes the
/// full table. Hidden rows are excluded. Samples are newest-first.
pub fn preview_chromium_history(
    db_path: &Path,
    cutoff_ms: Option<i64>,
) -> std::result::Result<HistoryPreview, ImportError> {
    let conn = open_snapshot_db(db_path)?;
    let min_us = chromium_cutoff_webkit_us(cutoff_ms);
    let count_sql = match min_us {
        Some(_) => {
            "SELECT COUNT(*) FROM urls \
             WHERE COALESCE(hidden, 0) = 0 AND last_visit_time >= ?1"
        }
        None => "SELECT COUNT(*) FROM urls WHERE COALESCE(hidden, 0) = 0",
    };
    let count: i64 = match min_us {
        Some(min_us) => conn
            .query_row(count_sql, rusqlite::params![min_us], |row| row.get(0))
            .map_err(|err| ImportError::Database(format!("chromium history count: {err}")))?,
        None => conn
            .query_row(count_sql, [], |row| row.get(0))
            .map_err(|err| ImportError::Database(format!("chromium history count: {err}")))?,
    };
    let sample_sql = "SELECT url FROM urls \
         WHERE COALESCE(hidden, 0) = 0 AND last_visit_time >= ?1 \
         ORDER BY last_visit_time DESC LIMIT ?2";
    let mut stmt = conn
        .prepare(sample_sql)
        .map_err(|err| ImportError::Database(format!("chromium history schema: {err}")))?;
    let limit = i64::try_from(HISTORY_SAMPLE_LIMIT).unwrap_or(i64::MAX);
    let rows = stmt
        .query_map(
            rusqlite::params![min_us.unwrap_or(i64::MIN), limit],
            |row| row.get::<_, String>(0),
        )
        .map_err(|err| ImportError::Database(format!("chromium history sample: {err}")))?;
    let mut sample = Vec::new();
    for row in rows {
        sample.push(
            row.map_err(|err| ImportError::Database(format!("chromium history row: {err}")))?,
        );
    }
    Ok(HistoryPreview {
        count: usize::try_from(count).unwrap_or(0),
        sample,
    })
}

/// Reads newest-first history rows from a copied Chromium `History`
/// database, honouring an inclusive Unix-ms retention cutoff
/// (`None` keeps everything). Hidden rows are excluded. Apply-time
/// reader (Task 7 re-snapshots); the preview path uses
/// [`preview_chromium_history`] and never retains full rows.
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

/// Counts and samples a copied Firefox `places.sqlite` with the
/// retention cutoff applied **in SQL**. Never materializes the
/// full table. Bookmark-only places (`visit_count = 0`) excluded.
pub fn preview_firefox_history(
    db_path: &Path,
    cutoff_ms: Option<i64>,
) -> std::result::Result<HistoryPreview, ImportError> {
    let conn = open_snapshot_db(db_path)?;
    let min_us = cutoff_ms.map(|cutoff| cutoff.saturating_mul(1000));
    let count_sql = match min_us {
        Some(_) => {
            "SELECT COUNT(*) FROM moz_places \
             WHERE visit_count > 0 AND last_visit_date IS NOT NULL \
             AND last_visit_date >= ?1"
        }
        None => {
            "SELECT COUNT(*) FROM moz_places \
             WHERE visit_count > 0 AND last_visit_date IS NOT NULL"
        }
    };
    let count: i64 = match min_us {
        Some(min_us) => conn
            .query_row(count_sql, rusqlite::params![min_us], |row| row.get(0))
            .map_err(|err| ImportError::Database(format!("firefox history count: {err}")))?,
        None => conn
            .query_row(count_sql, [], |row| row.get(0))
            .map_err(|err| ImportError::Database(format!("firefox history count: {err}")))?,
    };
    let sample_sql = "SELECT url FROM moz_places \
         WHERE visit_count > 0 AND last_visit_date IS NOT NULL \
         AND last_visit_date >= ?1 \
         ORDER BY last_visit_date DESC LIMIT ?2";
    let mut stmt = conn
        .prepare(sample_sql)
        .map_err(|err| ImportError::Database(format!("firefox history schema: {err}")))?;
    let limit = i64::try_from(HISTORY_SAMPLE_LIMIT).unwrap_or(i64::MAX);
    let rows = stmt
        .query_map(
            rusqlite::params![min_us.unwrap_or(i64::MIN), limit],
            |row| row.get::<_, String>(0),
        )
        .map_err(|err| ImportError::Database(format!("firefox history sample: {err}")))?;
    let mut sample = Vec::new();
    for row in rows {
        sample
            .push(row.map_err(|err| ImportError::Database(format!("firefox history row: {err}")))?);
    }
    Ok(HistoryPreview {
        count: usize::try_from(count).unwrap_or(0),
        sample,
    })
}

/// Reads Firefox bookmarks (folder paths reconstructed) from a
/// copied `places.sqlite`. History is intentionally not read here:
/// the preview path uses [`preview_firefox_history`] (bounded).
pub fn parse_firefox_bookmarks(
    db_path: &Path,
) -> std::result::Result<Vec<ImportBookmark>, ImportError> {
    let conn = open_snapshot_db(db_path)?;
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
    Ok(bookmarks)
}

/// Reads bookmarks + history from a copied Firefox `places.sqlite`.
/// Bookmarks keep their folder path reconstructed from the
/// `moz_bookmarks` parent chain; history is `moz_places` rows with
/// visits, newest first, honouring the inclusive retention cutoff.
/// Apply-time reader (Task 7 re-snapshots); the preview path uses
/// [`preview_firefox_history`] and never retains full rows.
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

/// Per-category preview parts: data plus its honest availability.
/// Invariant: data is non-empty only when availability is
/// `Available(n)` with `n == data.len()` (for history, `n` is the
/// cutoff-filtered `COUNT(*)`; the retained sample stays bounded).
type PreviewParts = (
    Vec<ImportBookmark>,
    ImportAvailability,
    HistoryPreview,
    ImportAvailability,
);

fn categorize_copy<T>(
    copy: std::result::Result<PathBuf, CopyFailure>,
    parse: impl FnOnce(&Path) -> std::result::Result<T, ImportError>,
) -> (Option<T>, ImportAvailability) {
    match copy {
        Err(CopyFailure::Missing) => (None, ImportAvailability::Unavailable),
        Err(CopyFailure::Failed) => (None, ImportAvailability::Blocked(COPY_FAILED_REASON)),
        Ok(path) => match parse(&path) {
            Ok(value) => (Some(value), ImportAvailability::Available(0)),
            Err(ImportError::Database(msg)) if msg.contains("integrity check") => {
                (None, ImportAvailability::Blocked(INTEGRITY_FAILED_REASON))
            }
            Err(_) => (None, ImportAvailability::Unavailable),
        },
    }
}

fn chromium_preview_parts(
    source: &BrowserProfileSource,
    snapshot_dir: &Path,
    cutoff_ms: Option<i64>,
) -> PreviewParts {
    let profile = resolve_profile_dir(&source.profile_dir, &["Bookmarks", "History"]);

    let (bookmarks, bookmarks_availability) = categorize_copy(
        copy_snapshot_file(&profile.join("Bookmarks"), snapshot_dir, "Bookmarks"),
        |copy| {
            let bytes = std::fs::read(copy)
                .map_err(|err| ImportError::Parse(format!("bookmarks read: {err}")))?;
            parse_chromium_bookmarks(&bytes)
        },
    );
    let bookmarks = bookmarks.unwrap_or_default();
    let bookmarks_availability = match bookmarks_availability {
        ImportAvailability::Available(_) => ImportAvailability::Available(bookmarks.len()),
        other => other,
    };

    let (history, history_availability) = categorize_copy(
        copy_snapshot_file(&profile.join("History"), snapshot_dir, "History"),
        |copy| preview_chromium_history(copy, cutoff_ms),
    );
    let (history, history_availability) = match history {
        Some(preview) => {
            let availability = ImportAvailability::Available(preview.count);
            (preview, availability)
        }
        None => (
            HistoryPreview {
                count: 0,
                sample: Vec::new(),
            },
            history_availability,
        ),
    };
    (
        bookmarks,
        bookmarks_availability,
        history,
        history_availability,
    )
}

fn firefox_preview_parts(
    source: &BrowserProfileSource,
    snapshot_dir: &Path,
    cutoff_ms: Option<i64>,
) -> PreviewParts {
    let profile = resolve_profile_dir(&source.profile_dir, &["places.sqlite"]);
    let copy = copy_snapshot_file(
        &profile.join("places.sqlite"),
        snapshot_dir,
        "places.sqlite",
    );

    let (bookmarks, bookmarks_availability) = categorize_copy(copy, parse_firefox_bookmarks);
    let bookmarks = bookmarks.unwrap_or_default();
    let bookmarks_availability = match bookmarks_availability {
        ImportAvailability::Available(_) => ImportAvailability::Available(bookmarks.len()),
        other => other,
    };

    // Second reader over the same snapshot copy (same temp dir).
    let history_copy = copy_snapshot_file(
        &profile.join("places.sqlite"),
        snapshot_dir,
        "places.sqlite",
    );
    let (history, history_availability) = categorize_copy(history_copy, |copy| {
        preview_firefox_history(copy, cutoff_ms)
    });
    let (history, history_availability) = match history {
        Some(preview) => {
            let availability = ImportAvailability::Available(preview.count);
            (preview, availability)
        }
        None => (
            HistoryPreview {
                count: 0,
                sample: Vec::new(),
            },
            history_availability,
        ),
    };
    (
        bookmarks,
        bookmarks_availability,
        history,
        history_availability,
    )
}

/// Builds an import preview from temp snapshot copies of the
/// source profile files. Copies are deleted before this returns
/// (also on error); the source profile is never opened in place.
/// History is bounded: the retention cutoff is applied in SQL,
/// the count comes from `COUNT(*)`, and only the newest sample is
/// retained — Task 7's apply re-snapshots with the same cutoff.
/// Every category carries an honest availability label: missing
/// files are `Unavailable`, copy/integrity failures are `Blocked`
/// with a reason, so a locked browser never reads as "0 entries".
pub fn build_import_preview(
    source: &BrowserProfileSource,
    temp_root: &Path,
    cutoff_ms: Option<i64>,
) -> std::result::Result<ImportPreview, ImportError> {
    let snapshot = SnapshotDir::create(temp_root)?;
    let (bookmarks, bookmarks_availability, history, history_availability, cookies, passwords) =
        match source.kind {
            BrowserKind::Chromium => {
                let (bookmarks, bookmarks_availability, history, history_availability) =
                    chromium_preview_parts(source, &snapshot.path, cutoff_ms);
                (
                    bookmarks,
                    bookmarks_availability,
                    history,
                    history_availability,
                    ImportAvailability::Blocked(CHROMIUM_BLOCKED_REASON),
                    ImportAvailability::Blocked(CHROMIUM_BLOCKED_REASON),
                )
            }
            BrowserKind::Firefox => {
                let (bookmarks, bookmarks_availability, history, history_availability) =
                    firefox_preview_parts(source, &snapshot.path, cutoff_ms);
                (
                    bookmarks,
                    bookmarks_availability,
                    history,
                    history_availability,
                    ImportAvailability::Unavailable,
                    ImportAvailability::Unavailable,
                )
            }
        };
    Ok(ImportPreview {
        source: source.clone(),
        bookmarks,
        bookmarks_availability,
        history_count: history.count,
        history_sample: history.sample,
        history_availability,
        history_cutoff_ms: cutoff_ms,
        cookies,
        passwords,
        snapshot_at_ms: now_unix_ms(),
    })
}

fn available_count(availability: &ImportAvailability) -> usize {
    match availability {
        ImportAvailability::Available(count) => *count,
        ImportAvailability::Blocked(_) | ImportAvailability::Unavailable => 0,
    }
}

fn skipped_report(skipped: usize, reason: &'static str) -> ImportCategoryReport {
    ImportCategoryReport {
        applied: 0,
        skipped,
        reason: Some(reason),
    }
}

/// Cookies/passwords have no apply path after the spike (see
/// `CHROMIUM_BLOCKED_REASON`): always skipped, never read, never
/// decrypted, and never written anywhere — the vault Hello gate is
/// not even reached.
fn blocked_category_report(
    selected: bool,
    availability: &ImportAvailability,
) -> ImportCategoryReport {
    if !selected {
        return skipped_report(available_count(availability), APPLY_NOT_SELECTED_REASON);
    }
    match availability {
        ImportAvailability::Blocked(reason) => skipped_report(0, reason),
        ImportAvailability::Unavailable => skipped_report(0, APPLY_UNAVAILABLE_REASON),
        // Unreachable from today's previews; if a future preview ever
        // claims Available, the spike outcome still blocks the apply.
        ImportAvailability::Available(count) => skipped_report(*count, CHROMIUM_BLOCKED_REASON),
    }
}

fn copy_failure_error(failure: CopyFailure) -> ImportError {
    match failure {
        CopyFailure::Missing => {
            ImportError::Database("source file missing at apply time".to_owned())
        }
        CopyFailure::Failed => ImportError::Database(COPY_FAILED_REASON.to_owned()),
    }
}

/// Re-snapshots history rows for apply (the preview retains only a
/// count and sample). Same copy-then-parse discipline as the
/// preview; copies are deleted when this returns.
fn snapshot_history_entries(
    source: &BrowserProfileSource,
    temp_root: &Path,
    cutoff_ms: Option<i64>,
) -> std::result::Result<Vec<ImportHistoryEntry>, ImportError> {
    let snapshot = SnapshotDir::create(temp_root)?;
    match source.kind {
        BrowserKind::Chromium => {
            let profile = resolve_profile_dir(&source.profile_dir, &["Bookmarks", "History"]);
            let copy = copy_snapshot_file(&profile.join("History"), &snapshot.path, "History")
                .map_err(copy_failure_error)?;
            parse_chromium_history(&copy, cutoff_ms)
        }
        BrowserKind::Firefox => {
            let profile = resolve_profile_dir(&source.profile_dir, &["places.sqlite"]);
            let copy = copy_snapshot_file(
                &profile.join("places.sqlite"),
                &snapshot.path,
                "places.sqlite",
            )
            .map_err(copy_failure_error)?;
            parse_firefox_places(&copy, cutoff_ms).map(|(_, history)| history)
        }
    }
}

/// Applies the selected categories of `preview` to `profile`.
///
/// Bookmarks come from the preview's retained rows and dedupe by
/// URL; history is re-snapshotted from the source with the
/// preview's retention cutoff and dedupes on `(url, visited_at_ms)`
/// — re-applying is a no-op that reports duplicates as skipped.
/// History is re-read before any write, so a source that vanished
/// since the preview fails the apply with nothing written.
/// Blocked/unavailable/unselected categories write nothing and
/// report their reason. Cookies/passwords are never read or
/// decrypted (spike-blocked; see `CHROMIUM_BLOCKED_REASON`).
///
/// # Partial apply on storage failure
///
/// The history re-read fails before any write, but a profile-store
/// write failure (`ImportError::Storage`) aborts the apply with the
/// error and **no report**: rows and categories processed before
/// the failure stay applied. Each bookmark's insert + folder filing
/// is one transaction and every write dedupes (bookmarks by URL,
/// history by `(url, visited_at_ms)`), so retrying `apply_import`
/// with the same preview and choices is idempotent — it completes
/// the remaining rows without duplicating earlier ones. Callers
/// (e.g. a toast with Retry) must treat `Err` as "apply failed,
/// retry is safe", never as "nothing was written".
///
/// # Errors
///
/// Returns [`ImportError`] when the history re-snapshot or a
/// profile-store write fails (see the partial-apply contract
/// above). Snapshot copies under the system temp dir are deleted
/// on every path.
pub fn apply_import(
    profile: &mut ProfileStore,
    preview: &ImportPreview,
    choices: &ImportChoices,
) -> std::result::Result<ImportReport, ImportError> {
    apply_import_with_temp_root(profile, preview, choices, &std::env::temp_dir())
}

fn apply_import_with_temp_root(
    profile: &mut ProfileStore,
    preview: &ImportPreview,
    choices: &ImportChoices,
    temp_root: &Path,
) -> std::result::Result<ImportReport, ImportError> {
    let history_entries = if choices.history
        && matches!(
            preview.history_availability,
            ImportAvailability::Available(_)
        ) {
        Some(snapshot_history_entries(
            &preview.source,
            temp_root,
            preview.history_cutoff_ms,
        )?)
    } else {
        None
    };

    let bookmarks = if !choices.bookmarks {
        skipped_report(
            available_count(&preview.bookmarks_availability),
            APPLY_NOT_SELECTED_REASON,
        )
    } else {
        match &preview.bookmarks_availability {
            ImportAvailability::Available(_) => {
                let (mut applied, mut skipped) = (0, 0);
                for bookmark in &preview.bookmarks {
                    let inserted = profile
                        .import_bookmark(
                            &bookmark.url,
                            &bookmark.title,
                            preview.snapshot_at_ms,
                            &bookmark.folder_path,
                        )
                        .map_err(|err| ImportError::Storage(err.to_string()))?;
                    if inserted {
                        applied += 1;
                    } else {
                        skipped += 1;
                    }
                }
                ImportCategoryReport {
                    applied,
                    skipped,
                    reason: None,
                }
            }
            ImportAvailability::Blocked(reason) => skipped_report(0, reason),
            ImportAvailability::Unavailable => skipped_report(0, APPLY_UNAVAILABLE_REASON),
        }
    };

    let history = match (
        choices.history,
        &preview.history_availability,
        &history_entries,
    ) {
        (false, _, _) => skipped_report(
            available_count(&preview.history_availability),
            APPLY_NOT_SELECTED_REASON,
        ),
        (_, ImportAvailability::Blocked(reason), _) => skipped_report(0, reason),
        (_, ImportAvailability::Unavailable, _) => skipped_report(0, APPLY_UNAVAILABLE_REASON),
        (true, ImportAvailability::Available(_), Some(entries)) => {
            let (mut applied, mut skipped) = (0, 0);
            // Entries are newest-first; insert oldest-first so visit
            // ids stay chronological (`recent_visits` orders by id).
            for entry in entries.iter().rev() {
                let inserted = profile
                    .record_imported_visit(&entry.url, &entry.title, entry.visited_at_ms)
                    .map_err(|err| ImportError::Storage(err.to_string()))?;
                if inserted {
                    applied += 1;
                } else {
                    skipped += 1;
                }
            }
            ImportCategoryReport {
                applied,
                skipped,
                reason: None,
            }
        }
        // Selected + Available without entries cannot happen (the
        // pre-read above ran); skip honestly rather than fabricate.
        (true, ImportAvailability::Available(count), None) => {
            skipped_report(*count, APPLY_UNAVAILABLE_REASON)
        }
    };

    Ok(ImportReport {
        bookmarks,
        history,
        cookies: blocked_category_report(choices.cookies, &preview.cookies),
        passwords: blocked_category_report(choices.passwords, &preview.passwords),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::settings::BrowserOrigin;
    use crate::core::storage::ProfileStore;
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
        let preview = build_import_preview(&chromium_source(user_data), &temp_root, None)
            .expect("preview builds");

        assert_eq!(preview.bookmarks.len(), 3);
        assert_eq!(
            preview.bookmarks_availability,
            ImportAvailability::Available(3)
        );
        assert_eq!(
            preview.history_availability,
            ImportAvailability::Available(2)
        );
        assert_eq!(preview.history_cutoff_ms, None);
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
        let preview = build_import_preview(&firefox_source(profiles_root), &temp_root, None)
            .expect("preview builds");

        assert_eq!(preview.bookmarks.len(), 1);
        assert_eq!(
            preview.bookmarks_availability,
            ImportAvailability::Available(1)
        );
        assert_eq!(
            preview.history_availability,
            ImportAvailability::Available(2)
        );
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

        let chromium = build_import_preview(
            &chromium_source(temp.join("empty-chromium")),
            &temp_root,
            None,
        )
        .expect("missing chromium files still preview");
        assert!(chromium.bookmarks.is_empty());
        assert_eq!(
            chromium.bookmarks_availability,
            ImportAvailability::Unavailable,
            "missing Bookmarks file labels Unavailable, not a fabricated Available(0)"
        );
        assert_eq!(
            chromium.history_availability,
            ImportAvailability::Unavailable
        );
        assert_eq!(chromium.history_count, 0);
        assert!(chromium.history_sample.is_empty());
        assert!(matches!(chromium.cookies, ImportAvailability::Blocked(_)));

        let firefox = build_import_preview(
            &firefox_source(temp.join("empty-firefox")),
            &temp_root,
            None,
        )
        .expect("missing firefox files still preview");
        assert!(firefox.bookmarks.is_empty());
        assert_eq!(
            firefox.bookmarks_availability,
            ImportAvailability::Unavailable
        );
        assert_eq!(
            firefox.history_availability,
            ImportAvailability::Unavailable
        );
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
        let preview = build_import_preview(&chromium_source(profile), &temp_root, None)
            .expect("malformed source still previews the other categories");
        assert!(preview.bookmarks.is_empty());
        assert_eq!(
            preview.bookmarks_availability,
            ImportAvailability::Unavailable,
            "unparseable Bookmarks labels Unavailable, not a fabricated Available(0)"
        );
        assert_eq!(
            preview.history_availability,
            ImportAvailability::Unavailable
        );
        assert_temp_root_empty(&temp_root);
    }

    #[test]
    fn build_preview_applies_retention_cutoff_in_sql() {
        let temp = TempDir::new("preview-cutoff");
        let profile = temp.join("profile");
        std::fs::create_dir_all(&profile).expect("profile dir");
        write_chromium_history(
            &profile.join("History"),
            &[
                ("https://old.example/", "Old", BASE_MS, 0),
                ("https://mid.example/", "Mid", BASE_MS + 60_000, 0),
                ("https://new.example/", "New", BASE_MS + 120_000, 0),
            ],
        );

        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let all = build_import_preview(&chromium_source(profile.clone()), &temp_root, None)
            .expect("uncutoffed preview builds");
        assert_eq!(all.history_availability, ImportAvailability::Available(3));
        assert_eq!(all.history_count, 3);
        assert_eq!(all.history_sample.len(), HISTORY_SAMPLE_LIMIT.min(3));
        assert_eq!(all.history_cutoff_ms, None);

        let kept = build_import_preview(
            &chromium_source(profile),
            &temp_root,
            Some(BASE_MS + 60_000),
        )
        .expect("cutoff preview builds");
        assert_eq!(
            kept.history_availability,
            ImportAvailability::Available(2),
            "cutoff filters in SQL; count is the filtered COUNT(*)"
        );
        assert_eq!(kept.history_count, 2);
        assert_eq!(
            kept.history_sample,
            ["https://new.example/", "https://mid.example/"]
        );
        assert_eq!(kept.history_cutoff_ms, Some(BASE_MS + 60_000));
        assert_temp_root_empty(&temp_root);
    }

    #[test]
    fn build_preview_wal_database_with_uncheckpointed_wal_previews() {
        let temp = TempDir::new("preview-wal");
        let profile = temp.join("profile");
        std::fs::create_dir_all(&profile).expect("profile dir");
        let history_path = profile.join("History");

        // WAL-mode fixture: rows live only in the -wal sidecar
        // until checkpoint; the connection stays open (no
        // checkpoint) while the preview snapshots the files.
        let conn = rusqlite::Connection::open(&history_path).expect("history db");
        conn.pragma_update(None, "journal_mode", "WAL")
            .expect("wal mode");
        conn.execute(
            "CREATE TABLE urls (id INTEGER PRIMARY KEY, url TEXT, title TEXT, \
             visit_count INTEGER, hidden INTEGER, last_visit_time INTEGER)",
            [],
        )
        .expect("urls table");
        conn.execute(
            "INSERT INTO urls (id, url, title, visit_count, hidden, last_visit_time) \
             VALUES (1, 'https://wal.example/', 'WAL Page', 1, 0, ?1)",
            rusqlite::params![chromium_webkit_us(BASE_MS + 60_000)],
        )
        .expect("url row");
        assert!(
            sibling_with_suffix(&history_path, "-wal").is_file(),
            "fixture must hold uncheckpointed WAL rows"
        );

        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(&chromium_source(profile), &temp_root, None)
            .expect("wal preview builds");
        assert_eq!(
            preview.history_availability,
            ImportAvailability::Available(1),
            "uncheckpointed WAL rows are visible through the snapshot copy"
        );
        assert_eq!(preview.history_sample, ["https://wal.example/"]);
        assert_temp_root_empty(&temp_root);
        drop(conn);
    }

    #[test]
    fn build_preview_torn_snapshot_copy_degrades_to_blocked_not_zero() {
        let temp = TempDir::new("preview-torn");
        let profile = temp.join("profile");
        std::fs::create_dir_all(&profile).expect("profile dir");
        let history_path = profile.join("History");
        write_chromium_history(
            &history_path,
            &[("https://torn.example/", "Torn", BASE_MS, 0)],
        );
        // Simulate a torn copy: zero the DB header so the snapshot
        // copy fails integrity_check. (Simulating a mid-copy
        // fs::copy failure deterministically is not portable;
        // header corruption exercises the same degradation.)
        let mut bytes = std::fs::read(&history_path).expect("history bytes");
        for byte in bytes.iter_mut().take(100) {
            *byte = 0;
        }
        std::fs::write(&history_path, &bytes).expect("corrupt header");

        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(&chromium_source(profile), &temp_root, None)
            .expect("torn copy still previews other categories");
        assert_eq!(
            preview.history_availability,
            ImportAvailability::Blocked(INTEGRITY_FAILED_REASON),
            "integrity failure labels Blocked, never a fabricated Available(0)"
        );
        assert_eq!(
            preview.history_count, 0,
            "count is display-only when not Available"
        );
        assert!(preview.history_sample.is_empty());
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

    fn all_choices() -> ImportChoices {
        ImportChoices {
            bookmarks: true,
            history: true,
            cookies: true,
            passwords: true,
        }
    }

    fn write_chromium_profile(profile: &Path) {
        std::fs::create_dir_all(profile).expect("profile dir");
        std::fs::write(profile.join("Bookmarks"), CHROMIUM_BOOKMARKS_JSON).expect("bookmarks file");
        write_chromium_history(
            &profile.join("History"),
            &[
                ("https://old.example/", "Old", BASE_MS, 0),
                ("https://mid.example/", "Mid", BASE_MS + 60_000, 0),
                ("https://new.example/", "New", BASE_MS + 120_000, 0),
            ],
        );
    }

    #[test]
    fn apply_bookmarks_and_history_land_once_in_profile_store() {
        let temp = TempDir::new("apply-once");
        let user_data = temp.join("User Data");
        write_chromium_profile(&user_data.join("Default"));
        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(&chromium_source(user_data), &temp_root, None)
            .expect("preview builds");

        let mut store = ProfileStore::open_in_memory().expect("store opens");
        let report = apply_import_with_temp_root(&mut store, &preview, &all_choices(), &temp_root)
            .expect("apply succeeds");

        assert_eq!(
            report.bookmarks,
            ImportCategoryReport {
                applied: 3,
                skipped: 0,
                reason: None,
            }
        );
        assert_eq!(
            report.history,
            ImportCategoryReport {
                applied: 3,
                skipped: 0,
                reason: None,
            }
        );
        let bookmarks = store.list_bookmarks().expect("bookmarks listed");
        assert_eq!(bookmarks.len(), 3);
        let folders = store.list_bookmark_folders().expect("folders listed");
        let deep_folder = folders
            .iter()
            .find(|folder| folder.name == "Bookmarks bar/Deep")
            .expect("nested source folder lands as a flat folder");
        let deep = bookmarks
            .iter()
            .find(|bookmark| bookmark.url == "https://deep.example/page")
            .expect("deep bookmark landed");
        assert_eq!(deep.folder_id, Some(deep_folder.id));
        assert_eq!(store.recent_visits(10).expect("visits").len(), 3);
        assert!(
            store.list_credentials().expect("credentials").is_empty(),
            "blocked passwords write no credentials"
        );
        assert_temp_root_empty(&temp_root);

        // The public wrapper (system-temp snapshot root) also applies;
        // with nothing selected it must write nothing.
        let idle = apply_import(&mut store, &preview, &ImportChoices::default())
            .expect("public apply wrapper runs");
        assert_eq!(idle.bookmarks.applied, 0);
        assert_eq!(store.list_bookmarks().expect("bookmarks").len(), 3);
    }

    #[test]
    fn apply_reapply_dedupes_bookmarks_and_history() {
        let temp = TempDir::new("apply-dedupe");
        let user_data = temp.join("User Data");
        write_chromium_profile(&user_data.join("Default"));
        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(&chromium_source(user_data), &temp_root, None)
            .expect("preview builds");

        let mut store = ProfileStore::open_in_memory().expect("store opens");
        apply_import_with_temp_root(&mut store, &preview, &all_choices(), &temp_root)
            .expect("first apply");
        let second = apply_import_with_temp_root(&mut store, &preview, &all_choices(), &temp_root)
            .expect("re-apply succeeds");

        assert_eq!(
            second.bookmarks,
            ImportCategoryReport {
                applied: 0,
                skipped: 3,
                reason: None,
            },
            "re-apply dedupes bookmarks by URL"
        );
        assert_eq!(
            second.history,
            ImportCategoryReport {
                applied: 0,
                skipped: 3,
                reason: None,
            },
            "re-apply dedupes history rows"
        );
        assert_eq!(store.list_bookmarks().expect("bookmarks").len(), 3);
        assert_eq!(store.recent_visits(10).expect("visits").len(), 3);
    }

    #[test]
    fn apply_history_respects_preview_retention_cutoff() {
        let temp = TempDir::new("apply-cutoff");
        let user_data = temp.join("User Data");
        write_chromium_profile(&user_data.join("Default"));
        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(
            &chromium_source(user_data),
            &temp_root,
            Some(BASE_MS + 60_000),
        )
        .expect("cutoff preview builds");

        let mut store = ProfileStore::open_in_memory().expect("store opens");
        let report = apply_import_with_temp_root(&mut store, &preview, &all_choices(), &temp_root)
            .expect("apply succeeds");

        assert_eq!(report.history.applied, 2, "old row is before the cutoff");
        assert_eq!(
            report.bookmarks.applied, 3,
            "cutoff never filters bookmarks"
        );
        let urls: Vec<String> = store
            .recent_visits(10)
            .expect("visits")
            .into_iter()
            .map(|visit| visit.url)
            .collect();
        assert_eq!(
            urls,
            ["https://new.example/", "https://mid.example/"],
            "only at-or-after-cutoff visits land, newest first"
        );
    }

    #[test]
    fn apply_blocked_cookies_passwords_write_nothing_and_report_reason() {
        let temp = TempDir::new("apply-blocked");
        let user_data = temp.join("User Data");
        write_chromium_profile(&user_data.join("Default"));
        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(&chromium_source(user_data), &temp_root, None)
            .expect("preview builds");
        assert!(matches!(preview.cookies, ImportAvailability::Blocked(_)));

        let mut store = ProfileStore::open_in_memory().expect("store opens");
        let report = apply_import_with_temp_root(&mut store, &preview, &all_choices(), &temp_root)
            .expect("apply succeeds despite blocked categories");

        assert_eq!(
            report.cookies,
            ImportCategoryReport {
                applied: 0,
                skipped: 0,
                reason: Some(CHROMIUM_BLOCKED_REASON),
            }
        );
        assert_eq!(
            report.passwords,
            ImportCategoryReport {
                applied: 0,
                skipped: 0,
                reason: Some(CHROMIUM_BLOCKED_REASON),
            }
        );
        assert_eq!(report.bookmarks.applied, 3);
        assert_eq!(report.history.applied, 3);
        assert!(
            store.list_credentials().expect("credentials").is_empty(),
            "no gate pass and no decrypt path: zero credentials written"
        );
    }

    #[test]
    fn apply_unavailable_categories_report_reason_and_write_nothing() {
        let temp = TempDir::new("apply-unavailable");
        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(&firefox_source(temp.join("empty")), &temp_root, None)
            .expect("missing-source preview builds");
        assert_eq!(preview.cookies, ImportAvailability::Unavailable);

        let mut store = ProfileStore::open_in_memory().expect("store opens");
        let report = apply_import_with_temp_root(&mut store, &preview, &all_choices(), &temp_root)
            .expect("apply succeeds with every category unavailable");

        for category in [
            report.bookmarks,
            report.history,
            report.cookies,
            report.passwords,
        ] {
            assert_eq!(
                category,
                ImportCategoryReport {
                    applied: 0,
                    skipped: 0,
                    reason: Some(APPLY_UNAVAILABLE_REASON),
                }
            );
        }
        assert!(store.list_bookmarks().expect("bookmarks").is_empty());
        assert!(store.recent_visits(10).expect("visits").is_empty());
    }

    #[test]
    fn apply_not_selected_categories_skip_with_reason() {
        let temp = TempDir::new("apply-unselected");
        let user_data = temp.join("User Data");
        write_chromium_profile(&user_data.join("Default"));
        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(&chromium_source(user_data), &temp_root, None)
            .expect("preview builds");

        let mut store = ProfileStore::open_in_memory().expect("store opens");
        let report = apply_import_with_temp_root(
            &mut store,
            &preview,
            &ImportChoices::default(),
            &temp_root,
        )
        .expect("apply with nothing selected succeeds");

        assert_eq!(
            report.bookmarks,
            ImportCategoryReport {
                applied: 0,
                skipped: 3,
                reason: Some(APPLY_NOT_SELECTED_REASON),
            }
        );
        assert_eq!(
            report.history,
            ImportCategoryReport {
                applied: 0,
                skipped: 3,
                reason: Some(APPLY_NOT_SELECTED_REASON),
            }
        );
        assert_eq!(report.cookies.reason, Some(APPLY_NOT_SELECTED_REASON));
        assert_eq!(report.passwords.reason, Some(APPLY_NOT_SELECTED_REASON));
        assert!(store.list_bookmarks().expect("bookmarks").is_empty());
        assert!(store.recent_visits(10).expect("visits").is_empty());
    }

    #[test]
    fn apply_history_reread_failure_writes_nothing() {
        let temp = TempDir::new("apply-reread-fails");
        let user_data = temp.join("User Data");
        let profile = user_data.join("Default");
        write_chromium_profile(&profile);
        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(&chromium_source(user_data), &temp_root, None)
            .expect("preview builds");
        std::fs::remove_file(profile.join("History")).expect("history removed");

        let mut store = ProfileStore::open_in_memory().expect("store opens");
        let result = apply_import_with_temp_root(&mut store, &preview, &all_choices(), &temp_root);
        assert!(result.is_err(), "deleted history source fails the apply");
        assert!(
            store.list_bookmarks().expect("bookmarks").is_empty(),
            "history is re-read before any write, so nothing lands"
        );
        assert!(store.recent_visits(10).expect("visits").is_empty());
        assert_temp_root_empty(&temp_root);
    }

    #[test]
    fn preview_payload_carries_counts_samples_and_blocked_reasons() {
        let temp = TempDir::new("payload-preview");
        let user_data = temp.join("User Data");
        write_chromium_profile(&user_data.join("Default"));
        let temp_root = temp.join("snapshots");
        std::fs::create_dir_all(&temp_root).expect("temp root");
        let preview = build_import_preview(&chromium_source(user_data), &temp_root, None)
            .expect("preview builds");

        let payload = import_preview_payload(&preview);
        assert_eq!(payload["status"], "preview");
        assert_eq!(payload["source"], "Google Chrome");
        assert_eq!(payload["snapshot_at_ms"], preview.snapshot_at_ms);
        let categories = payload["categories"].as_array().expect("categories");
        assert_eq!(categories.len(), 4);
        let by_id = |id: &str| {
            categories
                .iter()
                .find(|c| c["id"] == id)
                .unwrap_or_else(|| panic!("category {id}"))
        };
        let bookmarks = by_id("bookmarks");
        assert_eq!(bookmarks["state"], "available");
        assert_eq!(bookmarks["count"], 3);
        assert_eq!(bookmarks["sample"].as_array().expect("sample").len(), 3);
        assert_eq!(
            bookmarks["sample"][0]["url"], "https://work.example/",
            "sample carries bookmark urls for the preview list"
        );
        assert_eq!(bookmarks["sample"][0]["title"], "Work Site");
        let history = by_id("history");
        assert_eq!(history["state"], "available");
        assert_eq!(history["count"], 3);
        assert_eq!(history["sample"][0], "https://new.example/");
        // Blocked reasons come verbatim from the preview model.
        let cookies = by_id("cookies");
        assert_eq!(cookies["state"], "blocked");
        assert_eq!(
            cookies["reason"],
            "Chromium app-bound encryption (v20): key unwrapping requires Chrome's elevated service"
        );
        assert!(cookies.get("count").is_none(), "blocked carries no count");
        let passwords = by_id("passwords");
        assert_eq!(passwords["reason"], cookies["reason"]);
    }

    #[test]
    fn preview_payload_caps_bookmark_sample_and_marks_unavailable() {
        let preview = ImportPreview {
            source: chromium_source(PathBuf::from(r"C:\fake\User Data")),
            bookmarks: (0..7)
                .map(|i| ImportBookmark {
                    title: format!("T{i}"),
                    url: format!("https://e{i}.example/"),
                    folder_path: String::new(),
                })
                .collect(),
            bookmarks_availability: ImportAvailability::Available(7),
            history_count: 0,
            history_sample: Vec::new(),
            history_availability: ImportAvailability::Unavailable,
            history_cutoff_ms: None,
            cookies: ImportAvailability::Unavailable,
            passwords: ImportAvailability::Blocked("model reason"),
            snapshot_at_ms: 42,
        };
        let payload = import_preview_payload(&preview);
        let categories = payload["categories"].as_array().expect("categories");
        let bookmarks = categories
            .iter()
            .find(|c| c["id"] == "bookmarks")
            .expect("bookmarks");
        assert_eq!(bookmarks["count"], 7);
        assert_eq!(
            bookmarks["sample"].as_array().expect("sample").len(),
            5,
            "bookmark sample is capped even though the preview retains all rows"
        );
        let history = categories
            .iter()
            .find(|c| c["id"] == "history")
            .expect("history");
        assert_eq!(history["state"], "unavailable");
        assert!(
            history.get("reason").is_none(),
            "unavailable invents no reason text"
        );
    }

    #[test]
    fn preview_payload_truncates_oversize_sample_text() {
        // A hostile/huge source title or URL must not blow the
        // 32 KiB host-to-page payload cap (which would drop the
        // whole push silently): sample text is truncated instead.
        let preview = ImportPreview {
            source: chromium_source(PathBuf::from(r"C:\fake\User Data")),
            bookmarks: vec![ImportBookmark {
                title: "x".repeat(40_000),
                url: format!("https://e.example/{}", "u".repeat(40_000)),
                folder_path: "f".repeat(40_000),
            }],
            bookmarks_availability: ImportAvailability::Available(1),
            history_count: 1,
            history_sample: vec![format!("https://h.example/{}", "h".repeat(40_000))],
            history_availability: ImportAvailability::Available(1),
            history_cutoff_ms: None,
            cookies: ImportAvailability::Blocked("model reason"),
            passwords: ImportAvailability::Blocked("model reason"),
            snapshot_at_ms: 42,
        };
        let payload = import_preview_payload(&preview);
        let json = payload.to_string();
        assert!(
            json.len() < 32 * 1024,
            "payload fits the push cap: {} bytes",
            json.len()
        );
        let categories = payload["categories"].as_array().expect("categories");
        let sample = &categories[0]["sample"][0];
        assert_eq!(sample["title"].as_str().expect("title").len(), 256);
        assert!(sample["url"].as_str().expect("url").len() <= 256 + 18);
        assert_eq!(sample["folder"].as_str().expect("folder").len(), 256);
        let history_sample = categories[1]["sample"][0].as_str().expect("history url");
        assert!(
            history_sample.len() <= 256 + 18,
            "history sample truncated too: {}",
            history_sample.len()
        );
    }

    #[test]
    fn report_and_error_payloads_carry_no_invented_counts() {
        let report = ImportReport {
            bookmarks: ImportCategoryReport {
                applied: 2,
                skipped: 1,
                reason: None,
            },
            history: ImportCategoryReport {
                applied: 0,
                skipped: 3,
                reason: Some(APPLY_NOT_SELECTED_REASON),
            },
            cookies: ImportCategoryReport {
                applied: 0,
                skipped: 0,
                reason: Some("model blocked reason"),
            },
            passwords: ImportCategoryReport {
                applied: 0,
                skipped: 0,
                reason: Some(APPLY_UNAVAILABLE_REASON),
            },
        };
        let payload = import_report_payload(&report);
        assert_eq!(payload["status"], "report");
        let categories = payload["categories"].as_array().expect("categories");
        assert_eq!(categories[0]["id"], "bookmarks");
        assert_eq!(categories[0]["applied"], 2);
        assert_eq!(categories[0]["skipped"], 1);
        assert!(categories[0]["reason"].is_null());
        assert_eq!(categories[2]["reason"], "model blocked reason");

        let error = import_error_payload("apply failed; retry is safe");
        assert_eq!(error["status"], "error");
        assert_eq!(error["message"], "apply failed; retry is safe");
        assert!(
            error.get("categories").is_none(),
            "an error payload claims no counts"
        );
    }
}
