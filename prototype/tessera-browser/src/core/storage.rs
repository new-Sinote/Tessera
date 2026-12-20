//! SQLite profile store (`profile.db`): visits, bookmarks, downloads,
//! persisted permission grants, and the saved session blob.
//!
//! Threading contract: every call runs on the main (UI) thread. CEF
//! callbacks never touch this store directly — the shell records on
//! their behalf from its frame loop.
//!
//! Schema versioning uses `PRAGMA user_version`; migrations are
//! append-only steps in one transaction per step. A database from a
//! newer version is refused rather than silently downgraded.

use std::fmt;
use std::path::Path;

use rusqlite::{params, Connection};

/// Current schema version written by this build.
pub const SCHEMA_VERSION: i32 = 5;

/// Maximum archived-tab rows kept (`archive` prunes oldest beyond this;
/// Magnetite's model, adopted).
pub const ARCHIVE_LIMIT: i64 = 2000;

/// Maximum rotated session-backup rows kept (newest first; older blobs
/// are pruned on save, mirroring `archive_tab`).
pub const SESSION_BACKUP_LIMIT: i64 = 5;

#[derive(Debug)]
pub enum StorageError {
    Db(rusqlite::Error),
    UnsupportedVersion(i32),
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StorageError::Db(err) => write!(f, "profile database error: {err}"),
            StorageError::UnsupportedVersion(version) => {
                write!(
                    f,
                    "profile database schema v{version} is newer than supported v{SCHEMA_VERSION}"
                )
            }
        }
    }
}

impl std::error::Error for StorageError {}

impl From<rusqlite::Error> for StorageError {
    fn from(err: rusqlite::Error) -> Self {
        StorageError::Db(err)
    }
}

pub type Result<T> = std::result::Result<T, StorageError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub visited_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivedTab {
    pub url: String,
    pub title: String,
    pub space_name: String,
    pub closed_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRecord {
    pub url: String,
    pub path: String,
    pub received_bytes: i64,
    pub total_bytes: i64,
    pub state: String,
    pub updated_at_ms: i64,
}

pub struct ProfileStore {
    conn: Connection,
}

impl ProfileStore {
    /// Open (creating if needed) the profile database at `path` and run
    /// migrations. The parent directory must exist.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// In-memory store for tests.
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        // WAL is a no-op (returns "memory") for in-memory databases.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let mut store = ProfileStore { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&mut self) -> Result<()> {
        let version: i32 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        match version {
            SCHEMA_VERSION => Ok(()),
            4 => self.migrate_4_to_5(),
            3 => {
                self.migrate_3_to_4()?;
                self.migrate_4_to_5()
            }
            2 => {
                self.migrate_2_to_3()?;
                self.migrate_3_to_4()?;
                self.migrate_4_to_5()
            }
            1 => {
                // v1 -> v2 -> v3 -> v4 -> v5, one transaction per step.
                self.migrate_1_to_2()?;
                self.migrate_2_to_3()?;
                self.migrate_3_to_4()?;
                self.migrate_4_to_5()
            }
            0 => {
                let tx = self.conn.transaction()?;
                tx.execute_batch(
                    "
                    CREATE TABLE visits (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        url TEXT NOT NULL,
                        title TEXT NOT NULL DEFAULT '',
                        visited_at_ms INTEGER NOT NULL
                    );
                    CREATE VIRTUAL TABLE visits_fts USING fts5(url, title);
                    CREATE TABLE bookmarks (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        url TEXT NOT NULL UNIQUE,
                        title TEXT NOT NULL DEFAULT '',
                        created_at_ms INTEGER NOT NULL
                    );
                    CREATE TABLE downloads (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        url TEXT NOT NULL,
                        path TEXT NOT NULL,
                        received_bytes INTEGER NOT NULL DEFAULT 0,
                        total_bytes INTEGER NOT NULL DEFAULT -1,
                        state TEXT NOT NULL,
                        updated_at_ms INTEGER NOT NULL
                    );
                    CREATE TABLE permissions (
                        host TEXT NOT NULL,
                        kind INTEGER NOT NULL,
                        granted_mask INTEGER NOT NULL DEFAULT 0,
                        denied_mask INTEGER NOT NULL DEFAULT 0,
                        updated_at_ms INTEGER NOT NULL,
                        PRIMARY KEY (host, kind)
                    );
                    CREATE TABLE session (
                        id INTEGER PRIMARY KEY CHECK (id = 1),
                        blob TEXT NOT NULL,
                        updated_at_ms INTEGER NOT NULL
                    );
                    CREATE TABLE session_backup (
                        id INTEGER PRIMARY KEY CHECK (id = 1),
                        blob TEXT NOT NULL,
                        updated_at_ms INTEGER NOT NULL
                    );
                    CREATE TABLE session_backups (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        blob TEXT NOT NULL,
                        updated_at_ms INTEGER NOT NULL
                    );
                    CREATE TABLE archive (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        url TEXT NOT NULL,
                        title TEXT NOT NULL DEFAULT '',
                        space_name TEXT NOT NULL DEFAULT '',
                        closed_at_ms INTEGER NOT NULL
                    );
                    CREATE TABLE meta (
                        key TEXT PRIMARY KEY,
                        value TEXT NOT NULL
                    );
                    CREATE TABLE credentials (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        origin TEXT NOT NULL,
                        username TEXT NOT NULL DEFAULT '',
                        sealed BLOB NOT NULL,
                        created_at_ms INTEGER NOT NULL,
                        updated_at_ms INTEGER NOT NULL,
                        UNIQUE (origin, username)
                    );
                    ",
                )?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
                tx.commit()?;
                Ok(())
            }
            other => Err(StorageError::UnsupportedVersion(other)),
        }
    }

    /// v1 -> v2: archive + meta tables (R4).
    fn migrate_1_to_2(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "
            CREATE TABLE archive (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                url TEXT NOT NULL,
                title TEXT NOT NULL DEFAULT '',
                space_name TEXT NOT NULL DEFAULT '',
                closed_at_ms INTEGER NOT NULL
            );
            CREATE TABLE meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )?;
        tx.pragma_update(None, "user_version", 2)?;
        tx.commit()?;
        Ok(())
    }

    /// v2 -> v3: rotated `session_backups`, seeded from the legacy
    /// single-row `session_backup` when that table/row is present.
    fn migrate_2_to_3(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "
            CREATE TABLE session_backups (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                blob TEXT NOT NULL,
                updated_at_ms INTEGER NOT NULL
            );
            ",
        )?;
        let legacy_exists: Option<String> = tx
            .query_row(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'session_backup'",
                [],
                |row| row.get(0),
            )
            .ok();
        if legacy_exists.is_some() {
            tx.execute(
                "INSERT INTO session_backups (blob, updated_at_ms)
                 SELECT blob, updated_at_ms FROM session_backup
                 WHERE id = 1 AND blob <> ''",
                [],
            )?;
        }
        tx.pragma_update(None, "user_version", 3)?;
        tx.commit()?;
        Ok(())
    }

    /// v3 -> v4 (R6): sealed credentials table. Stores only DPAPI
    /// output (see `core::vault`); usernames are stored in the clear
    /// (they are not secrets), passwords never leave the sealer.
    fn migrate_3_to_4(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "
            CREATE TABLE credentials (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                origin TEXT NOT NULL,
                username TEXT NOT NULL DEFAULT '',
                sealed BLOB NOT NULL,
                created_at_ms INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL,
                UNIQUE (origin, username)
            );
            ",
        )?;
        tx.pragma_update(None, "user_version", 4)?;
        tx.commit()?;
        Ok(())
    }

    /// v4 -> v5 (F1): marker step for stable Space ids. The session
    /// blob rewrite (v2 -> v3 blob with per-Space ids) happens in
    /// `core::restore_session` (ids are allocated/preserved there);
    /// permission hosts are rewritten by
    /// `migrate_permission_hosts_to_ids` once the restored session's
    /// ids are known. This step only bumps the version so the pair
    /// cannot run twice.
    fn migrate_4_to_5(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        tx.commit()?;
        Ok(())
    }

    /// One-time permission-host migration (F1): rewrite legacy
    /// name-keyed hosts (`<name>␟<origin>`) to stable id keys
    /// (`id:<n>␟<origin>`) using the restored session's Space ids.
    /// The legacy Space (name "Studio") keeps plain hosts — its rows
    /// are already plain and stay untouched. Idempotent: rows already
    /// in id form are left alone; a pre-existing id-keyed row wins
    /// over a migrated legacy row for the same (host, kind).
    pub fn migrate_permission_hosts_to_ids(&mut self, spaces: &[(u64, String)]) -> Result<u64> {
        // (legacy name, space id) for every non-legacy Space.
        let pairs: Vec<(String, u64)> = spaces
            .iter()
            .filter(|(_, name)| name != crate::core::LEGACY_SPACE_NAME)
            .map(|(id, name)| (name.clone(), *id))
            .collect();
        if pairs.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        let mut migrated: u64 = 0;
        for (name, space_id) in &pairs {
            let legacy_prefix = format!("{name}\u{1f}");
            let id_prefix = crate::core::space_isolation_key(*space_id) + "\u{1f}";
            // Snapshot matching hosts first (cannot update while iterating).
            let hosts: Vec<(String, i64)> = {
                let mut stmt = tx
                    .prepare("SELECT host, kind FROM permissions WHERE host LIKE ?1 ESCAPE '\\'")?;
                // Escape LIKE wildcards in the literal prefix.
                let escaped_prefix = legacy_prefix
                    .replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_");
                let pattern = format!("{escaped_prefix}%");
                let rows = stmt.query_map(params![pattern], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })?;
                collect(rows)?
            };
            for (host, kind) in hosts {
                let Some(origin) = host.strip_prefix(&legacy_prefix) else {
                    continue;
                };
                let new_host = format!("{id_prefix}{origin}");
                // Id-keyed row already exists: it wins; drop the legacy row.
                let existing: Option<i64> = tx
                    .query_row(
                        "SELECT 1 FROM permissions WHERE host = ?1 AND kind = ?2",
                        params![new_host, kind],
                        |row| row.get(0),
                    )
                    .ok();
                if existing.is_some() {
                    tx.execute(
                        "DELETE FROM permissions WHERE host = ?1 AND kind = ?2",
                        params![host, kind],
                    )?;
                } else {
                    tx.execute(
                        "UPDATE permissions SET host = ?1 WHERE host = ?2 AND kind = ?3",
                        params![new_host, host, kind],
                    )?;
                }
                migrated = migrated.saturating_add(1);
            }
        }
        tx.commit()?;
        Ok(migrated)
    }

    /// Record one committed navigation. Internal pages and blank URLs
    /// are not history and are skipped.
    pub fn record_visit(&mut self, url: &str, title: &str, visited_at_ms: i64) -> Result<()> {
        if url.is_empty() || url.starts_with("tessera://") || url == "about:blank" {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO visits (url, title, visited_at_ms) VALUES (?1, ?2, ?3)",
            params![url, title, visited_at_ms],
        )?;
        let rowid = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO visits_fts (rowid, url, title) VALUES (?1, ?2, ?3)",
            params![rowid, url, title],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Most recent visits, newest first.
    pub fn recent_visits(&self, limit: i64) -> Result<Vec<Visit>> {
        let mut stmt = self
            .conn
            .prepare("SELECT url, title, visited_at_ms FROM visits ORDER BY id DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![limit], visit_from_row)?;
        collect(rows)
    }

    /// Full-text search over visits (FTS5) supplemented by a substring
    /// LIKE scan — FTS tokenizers can miss arbitrary CJK substrings and
    /// cross-field partial hits, so LIKE results (deduplicated) fill
    /// whatever FTS did not return, up to `limit`.
    pub fn search_visits(&self, query: &str, limit: i64) -> Result<Vec<Visit>> {
        let query = query.trim();
        if query.is_empty() {
            return self.recent_visits(limit);
        }
        let max = limit.max(0) as usize;
        let fts_query = fts_match_query(query);
        let mut results: Vec<Visit> = (|| {
            let mut stmt = self.conn.prepare(
                "SELECT v.url, v.title, v.visited_at_ms
                 FROM visits_fts f JOIN visits v ON v.id = f.rowid
                 WHERE fMATCH ?1
                 ORDER BY rank
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![fts_query, limit], visit_from_row)?;
            collect(rows)
        })()
        .unwrap_or_default();
        if results.len() < max {
            let pattern = format!("%{}%", escape_like(query));
            let mut stmt = self.conn.prepare(
                "SELECT url, title, visited_at_ms FROM visits
                 WHERE url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\'
                 ORDER BY id DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pattern, limit], visit_from_row)?;
            for visit in collect(rows)? {
                if results.len() >= max {
                    break;
                }
                if !results.contains(&visit) {
                    results.push(visit);
                }
            }
        }
        Ok(results)
    }

    pub fn add_bookmark(&mut self, url: &str, title: &str, created_at_ms: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO bookmarks (url, title, created_at_ms) VALUES (?1, ?2, ?3)
             ON CONFLICT(url) DO UPDATE SET title = excluded.title",
            params![url, title, created_at_ms],
        )?;
        Ok(())
    }

    pub fn list_bookmarks(&self) -> Result<Vec<Bookmark>> {
        let mut stmt = self
            .conn
            .prepare("SELECT url, title, created_at_ms FROM bookmarks ORDER BY id DESC")?;
        let rows = stmt.query_map([], |row| {
            Ok(Bookmark {
                url: row.get(0)?,
                title: row.get(1)?,
                created_at_ms: row.get(2)?,
            })
        })?;
        collect(rows)
    }

    /// Returns true when a bookmark row was actually removed.
    pub fn remove_bookmark(&mut self, url: &str) -> Result<bool> {
        let removed = self
            .conn
            .execute("DELETE FROM bookmarks WHERE url = ?1", params![url])?;
        Ok(removed > 0)
    }

    pub fn record_download(&mut self, record: &DownloadRecord) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO downloads (url, path, received_bytes, total_bytes, state, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                record.url,
                record.path,
                record.received_bytes,
                record.total_bytes,
                record.state,
                record.updated_at_ms
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list_downloads(&self, limit: i64) -> Result<Vec<DownloadRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT url, path, received_bytes, total_bytes, state, updated_at_ms
             FROM downloads ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(DownloadRecord {
                url: row.get(0)?,
                path: row.get(1)?,
                received_bytes: row.get(2)?,
                total_bytes: row.get(3)?,
                state: row.get(4)?,
                updated_at_ms: row.get(5)?,
            })
        })?;
        collect(rows)
    }

    /// Remembered decision for one exact request mask, if every bit in
    /// `mask` has a uniform stored decision. `kind` separates the two
    /// engine bit spaces (general prompts vs media): 0 = general,
    /// 1 = media. Mixed or undecided bits return `None` (prompt).
    pub fn permission_decision(&self, host: &str, kind: i64, mask: u32) -> Result<Option<bool>> {
        if mask == 0 {
            return Ok(None);
        }
        let row: Option<(i64, i64)> = self
            .conn
            .query_row(
                "SELECT granted_mask, denied_mask FROM permissions
                 WHERE host = ?1 AND kind = ?2",
                params![host, kind],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .ok();
        let Some((granted, denied)) = row else {
            return Ok(None);
        };
        let granted = granted.max(0) as u32;
        let denied = denied.max(0) as u32;
        if mask & !(granted | denied) != 0 {
            return Ok(None);
        }
        // Mixed granted+denied within one request cannot be answered
        // with a single allow/deny — prompt again.
        if mask & granted != 0 && mask & denied != 0 {
            return Ok(None);
        }
        Ok(Some(mask & denied == 0))
    }

    /// Record an allow/deny decision for `bits` (moves them between the
    /// granted and denied masks). Returns the new granted mask.
    pub fn record_permission(
        &mut self,
        host: &str,
        kind: i64,
        bits: u32,
        granted: bool,
        updated_at_ms: i64,
    ) -> Result<u32> {
        let current: Option<(i64, i64)> = self
            .conn
            .query_row(
                "SELECT granted_mask, denied_mask FROM permissions
                 WHERE host = ?1 AND kind = ?2",
                params![host, kind],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .ok();
        let (old_granted, old_denied) = match current {
            Some((g, d)) => (g.max(0) as u32, d.max(0) as u32),
            None => (0, 0),
        };
        let (new_granted, new_denied) = if granted {
            (old_granted | bits, old_denied & !bits)
        } else {
            (old_granted & !bits, old_denied | bits)
        };
        self.conn.execute(
            "INSERT INTO permissions (host, kind, granted_mask, denied_mask, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(host, kind) DO UPDATE SET
                 granted_mask = excluded.granted_mask,
                 denied_mask = excluded.denied_mask,
                 updated_at_ms = excluded.updated_at_ms",
            params![
                host,
                kind,
                i64::from(new_granted),
                i64::from(new_denied),
                updated_at_ms
            ],
        )?;
        Ok(new_granted)
    }

    /// Archive a closed tab (bounded to `ARCHIVE_LIMIT` newest rows).
    /// Internal pages and blank URLs are not archived.
    pub fn archive_tab(&mut self, entry: &ArchivedTab) -> Result<()> {
        if entry.url.is_empty() || entry.url.starts_with("tessera://") || entry.url == "about:blank"
        {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO archive (url, title, space_name, closed_at_ms) VALUES (?1, ?2, ?3, ?4)",
            params![entry.url, entry.title, entry.space_name, entry.closed_at_ms],
        )?;
        tx.execute(
            "DELETE FROM archive WHERE id NOT IN (
                 SELECT id FROM archive ORDER BY id DESC LIMIT ?1
             )",
            params![ARCHIVE_LIMIT],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Most recently archived tabs, newest first.
    pub fn list_archive(&self, limit: i64) -> Result<Vec<ArchivedTab>> {
        let mut stmt = self.conn.prepare(
            "SELECT url, title, space_name, closed_at_ms FROM archive ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(ArchivedTab {
                url: row.get(0)?,
                title: row.get(1)?,
                space_name: row.get(2)?,
                closed_at_ms: row.get(3)?,
            })
        })?;
        collect(rows)
    }

    /// Store (or replace) a sealed credential for an exact origin
    /// (R6). `sealed_blob` is opaque DPAPI output from `core::vault`;
    /// the password itself never reaches the store in clear.
    pub fn save_credential(
        &mut self,
        origin: &str,
        username: &str,
        sealed_blob: &[u8],
        now_ms: i64,
    ) -> Result<()> {
        if origin.is_empty() || sealed_blob.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO credentials (origin, username, sealed, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT(origin, username) DO UPDATE SET
                 sealed = excluded.sealed,
                 updated_at_ms = excluded.updated_at_ms",
            params![origin, username, sealed_blob, now_ms],
        )?;
        Ok(())
    }

    /// Sealed credential blob for an exact (origin, username), if any.
    /// Caller must unseal (Hello-gated) — this never returns plaintext.
    pub fn load_credential(&self, origin: &str, username: &str) -> Result<Option<Vec<u8>>> {
        let blob: Option<Vec<u8>> = self
            .conn
            .query_row(
                "SELECT sealed FROM credentials WHERE origin = ?1 AND username = ?2",
                params![origin, username],
                |row| row.get(0),
            )
            .ok();
        Ok(blob)
    }

    /// All (origin, username) pairs with sealed credentials, newest
    /// update first. Usernames only — sealed blobs stay sealed.
    pub fn list_credentials(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT origin, username FROM credentials ORDER BY updated_at_ms DESC")?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        collect(rows)
    }

    /// Delete one credential (per-site control, R6). True if removed.
    pub fn delete_credential(&mut self, origin: &str, username: &str) -> Result<bool> {
        let removed = self.conn.execute(
            "DELETE FROM credentials WHERE origin = ?1 AND username = ?2",
            params![origin, username],
        )?;
        Ok(removed > 0)
    }

    /// Delete every credential for an origin (clear per-site data).
    pub fn delete_credentials_for_origin(&mut self, origin: &str) -> Result<u64> {
        let removed = self
            .conn
            .execute("DELETE FROM credentials WHERE origin = ?1", params![origin])?;
        Ok(removed as u64)
    }

    /// Delete every permission decision for one host (per-site
    /// controls, R6). Host matching is exact; callers pass the same
    /// (possibly Space-prefixed) key used at record time.
    pub fn delete_permissions_for_host(&mut self, host: &str) -> Result<u64> {
        let removed = self
            .conn
            .execute("DELETE FROM permissions WHERE host = ?1", params![host])?;
        Ok(removed as u64)
    }

    /// Delete every visit whose URL starts with `prefix` (per-site
    /// clear). FTS rows are removed with their visit rows.
    pub fn delete_visits_with_prefix(&mut self, prefix: &str) -> Result<u64> {
        if prefix.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        let pattern = format!("{}%", escape_like(prefix));
        tx.execute(
            "DELETE FROM visits_fts WHERE rowid IN (
                 SELECT id FROM visits WHERE url LIKE ?1 ESCAPE '\\'
             )",
            params![pattern],
        )?;
        let removed = tx.execute(
            "DELETE FROM visits WHERE url LIKE ?1 ESCAPE '\\'",
            params![pattern],
        )?;
        tx.commit()?;
        Ok(removed as u64)
    }

    /// Wipe the whole vault (all sealed credentials, R6).
    pub fn clear_credentials(&mut self) -> Result<u64> {
        let removed = self.conn.execute("DELETE FROM credentials", [])?;
        Ok(removed as u64)
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        let value: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .ok();
        Ok(value)
    }

    pub fn set_meta(&mut self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn save_session(&mut self, blob: &str, updated_at_ms: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO session (id, blob, updated_at_ms) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET blob = excluded.blob,
                                           updated_at_ms = excluded.updated_at_ms",
            params![blob, updated_at_ms],
        )?;
        Ok(())
    }

    /// Preserve a session blob that failed to restore, so the next
    /// save does not destroy the only copy of a recoverable session.
    pub fn save_session_backup(&mut self, blob: &str, updated_at_ms: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO session_backup (id, blob, updated_at_ms) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET blob = excluded.blob,
                                           updated_at_ms = excluded.updated_at_ms",
            params![blob, updated_at_ms],
        )?;
        Ok(())
    }

    /// Append a rotated session backup (newest `SESSION_BACKUP_LIMIT`
    /// kept, mirroring `archive_tab`). No-op for an empty blob, a blob
    /// over 1_000_000 bytes, or a blob identical to the newest backup.
    pub fn save_session_backup_rotated(&mut self, blob: &str, updated_at_ms: i64) -> Result<()> {
        if blob.is_empty() || blob.len() > 1_000_000 {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        let newest: Option<String> = tx
            .query_row(
                "SELECT blob FROM session_backups ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .ok();
        if newest.as_deref() == Some(blob) {
            return Ok(());
        }
        tx.execute(
            "INSERT INTO session_backups (blob, updated_at_ms) VALUES (?1, ?2)",
            params![blob, updated_at_ms],
        )?;
        tx.execute(
            "DELETE FROM session_backups WHERE id NOT IN (
                 SELECT id FROM session_backups ORDER BY id DESC LIMIT ?1
             )",
            params![SESSION_BACKUP_LIMIT],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Rotated session backups, newest first (at most
    /// `SESSION_BACKUP_LIMIT` rows). The table is created by migration
    /// on open, so a missing table is a real error, not an empty list.
    pub fn load_session_backups(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT blob FROM session_backups ORDER BY id DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![SESSION_BACKUP_LIMIT], |row| row.get(0))?;
        collect(rows)
    }

    pub fn load_session(&self) -> Result<Option<String>> {
        let blob: Option<String> = self
            .conn
            .query_row("SELECT blob FROM session WHERE id = 1", [], |row| {
                row.get(0)
            })
            .ok();
        Ok(blob)
    }

    #[cfg(test)]
    pub fn schema_version(&self) -> Result<i32> {
        let version: i32 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        Ok(version)
    }
}

fn visit_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Visit> {
    Ok(Visit {
        url: row.get(0)?,
        title: row.get(1)?,
        visited_at_ms: row.get(2)?,
    })
}

fn collect<T>(
    rows: rusqlite::MappedRows<'_, impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>>,
) -> Result<Vec<T>> {
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Build an FTS5 MATCH expression: every whitespace-separated term is a
/// quoted phrase (embedded quotes doubled), terms joined by implicit
/// AND. An all-punctuation query falls back to the raw text quoted.
fn fts_match_query(query: &str) -> String {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect();
    if terms.is_empty() {
        format!("\"{}\"", query.replace('"', "\"\""))
    } else {
        terms.join(" ")
    }
}

fn escape_like(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_record() -> DownloadRecord {
        DownloadRecord {
            url: "https://example.com/file.zip".to_owned(),
            path: "C:\\Users\\x\\Downloads\\file.zip".to_owned(),
            received_bytes: 10,
            total_bytes: 10,
            state: "complete".to_owned(),
            updated_at_ms: 42,
        }
    }

    #[test]
    fn fresh_store_migrates_to_current_and_reopen_is_idempotent() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("tessera-storage-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let path = dir.join("profile.db");
        {
            let mut store = ProfileStore::open(&path)?;
            assert_eq!(store.schema_version()?, SCHEMA_VERSION);
            store.record_visit("https://example.com/", "Example", 1000)?;
        }
        {
            // Reopen: migration must be a no-op and data must survive.
            let store = ProfileStore::open(&path)?;
            assert_eq!(store.schema_version()?, SCHEMA_VERSION);
            let recent = store.recent_visits(10)?;
            assert_eq!(recent.len(), 1);
            assert_eq!(recent[0].url, "https://example.com/");
        }
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn schema_version_is_5() -> Result<()> {
        assert_eq!(SCHEMA_VERSION, 5);
        assert_eq!(SESSION_BACKUP_LIMIT, 5);
        let store = ProfileStore::open_in_memory()?;
        assert_eq!(store.schema_version()?, 5);
        assert!(store.load_session_backups()?.is_empty());
        Ok(())
    }

    #[test]
    fn v1_database_migrates_to_v3_preserving_rows() -> Result<()> {
        // Build a schema-v1 database by hand (only visits + version),
        // then open through ProfileStore: it must migrate 1 -> 2 -> 3
        // and keep the visit plus the new archive/meta tables usable.
        // No legacy session_backup table here, so no backup is seeded.
        let dir = std::env::temp_dir().join(format!("tessera-storage-v1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let path = dir.join("profile-v1.db");
        {
            let conn = Connection::open(&path)?;
            conn.execute_batch(
                "CREATE TABLE visits (id INTEGER PRIMARY KEY AUTOINCREMENT,
                    url TEXT NOT NULL, title TEXT NOT NULL DEFAULT '',
                    visited_at_ms INTEGER NOT NULL);
                 INSERT INTO visits (url, title, visited_at_ms)
                   VALUES ('https://example.org/', 'Org', 7);",
            )?;
            conn.pragma_update(None, "user_version", 1)?;
        }
        let mut store = ProfileStore::open(&path)?;
        assert_eq!(store.schema_version()?, SCHEMA_VERSION);
        assert_eq!(SCHEMA_VERSION, 5);
        let recent = store.recent_visits(10)?;
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].url, "https://example.org/");
        store.archive_tab(&ArchivedTab {
            url: "https://example.com/closed".to_owned(),
            title: "Closed".to_owned(),
            space_name: "Studio".to_owned(),
            closed_at_ms: 9,
        })?;
        let archived = store.list_archive(10)?;
        assert_eq!(archived.len(), 1);
        assert_eq!(archived[0].url, "https://example.com/closed");
        store.set_meta("clean_exit", "0")?;
        assert_eq!(store.get_meta("clean_exit")?, Some("0".to_owned()));
        assert!(store.load_session_backups()?.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn v2_database_migrates_to_v3_and_seeds_session_backups() -> Result<()> {
        // Hand-build a v2 database with a legacy session_backup row:
        // opening must create session_backups seeded from it.
        let dir = std::env::temp_dir().join(format!("tessera-storage-v2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let path = dir.join("profile-v2.db");
        {
            let conn = Connection::open(&path)?;
            conn.execute_batch(
                "CREATE TABLE session (
                     id INTEGER PRIMARY KEY CHECK (id = 1),
                     blob TEXT NOT NULL,
                     updated_at_ms INTEGER NOT NULL
                 );
                 CREATE TABLE session_backup (
                     id INTEGER PRIMARY KEY CHECK (id = 1),
                     blob TEXT NOT NULL,
                     updated_at_ms INTEGER NOT NULL
                 );
                 INSERT INTO session (id, blob, updated_at_ms) VALUES (1, 'current', 1);
                 INSERT INTO session_backup (id, blob, updated_at_ms)
                   VALUES (1, 'legacy-backup', 42);",
            )?;
            conn.pragma_update(None, "user_version", 2)?;
        }
        let mut store = ProfileStore::open(&path)?;
        assert_eq!(store.schema_version()?, SCHEMA_VERSION);
        assert_eq!(store.load_session()?, Some("current".to_owned()));
        assert_eq!(
            store.load_session_backups()?,
            vec!["legacy-backup".to_owned()]
        );
        // Seeded blob is the newest backup, so re-saving it dedupes.
        store.save_session_backup_rotated("legacy-backup", 43)?;
        assert_eq!(
            store.load_session_backups()?,
            vec!["legacy-backup".to_owned()]
        );
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn permission_hosts_migrate_from_names_to_ids() -> Result<()> {
        // F1: legacy name-keyed rows rewrite to id keys; the legacy
        // Space (Studio) keeps plain hosts; existing id rows win.
        let mut store = ProfileStore::open_in_memory()?;
        // Seed legacy rows the way pre-F1 code wrote them.
        store.record_permission("Research\u{1f}https://example.com", 0, 0b1, true, 1)?;
        store.record_permission("Personal\u{1f}https://example.com", 0, 0b10, false, 1)?;
        store.record_permission("https://example.com", 0, 0b100, true, 1)?;
        // An id-keyed row already exists for Research/example: it wins.
        store.record_permission("id:7\u{1f}https://example.com", 0, 0b1000, false, 2)?;
        let spaces = vec![
            (3_u64, "Studio".to_owned()),
            (7_u64, "Research".to_owned()),
            (9_u64, "Personal".to_owned()),
        ];
        let migrated = store.migrate_permission_hosts_to_ids(&spaces)?;
        // Research legacy row loses to the existing id row (deleted),
        // Personal migrates: 2 rows touched.
        assert_eq!(migrated, 2);
        // Studio plain row untouched.
        assert_eq!(
            store.permission_decision("https://example.com", 0, 0b100)?,
            Some(true)
        );
        // Research: id row (denied bit) survived, legacy (allowed) gone.
        assert_eq!(
            store.permission_decision("id:7\u{1f}https://example.com", 0, 0b1000)?,
            Some(false)
        );
        assert_eq!(
            store.permission_decision("id:7\u{1f}https://example.com", 0, 0b1)?,
            None
        );
        // Personal migrated.
        assert_eq!(
            store.permission_decision("id:9\u{1f}https://example.com", 0, 0b10)?,
            Some(false)
        );
        assert_eq!(
            store.permission_decision("Personal\u{1f}https://example.com", 0, 0b10)?,
            None
        );
        // Idempotent second run.
        assert_eq!(store.migrate_permission_hosts_to_ids(&spaces)?, 0);
        Ok(())
    }

    #[test]
    fn rotated_session_backups_dedupe_limit_and_order() -> Result<()> {
        let mut store = ProfileStore::open_in_memory()?;
        // Empty and oversized blobs are no-ops.
        store.save_session_backup_rotated("", 1)?;
        store.save_session_backup_rotated(&"x".repeat(1_000_001), 2)?;
        assert!(store.load_session_backups()?.is_empty());
        // Exactly at the byte cap is accepted.
        let at_cap = "y".repeat(1_000_000);
        store.save_session_backup_rotated(&at_cap, 3)?;
        assert_eq!(store.load_session_backups()?, vec![at_cap]);
        // Identical to the newest backup dedupes (no new row).
        store.save_session_backup_rotated("one", 10)?;
        store.save_session_backup_rotated("one", 11)?;
        assert_eq!(store.load_session_backups()?[0], "one");
        assert_eq!(store.load_session_backups()?.len(), 2);
        // Prune to the newest SESSION_BACKUP_LIMIT rows, newest first.
        for (blob, ts) in [("two", 20), ("three", 30), ("four", 40), ("five", 50)] {
            store.save_session_backup_rotated(blob, ts)?;
        }
        assert_eq!(
            store.load_session_backups()?,
            vec![
                "five".to_owned(),
                "four".to_owned(),
                "three".to_owned(),
                "two".to_owned(),
                "one".to_owned(),
            ]
        );
        // A blob equal to an older (not newest) backup still inserts,
        // becoming newest and evicting the then-oldest row.
        store.save_session_backup_rotated("one", 60)?;
        assert_eq!(
            store.load_session_backups()?,
            vec![
                "one".to_owned(),
                "five".to_owned(),
                "four".to_owned(),
                "three".to_owned(),
                "two".to_owned(),
            ]
        );
        assert_eq!(
            store.load_session_backups()?.len() as i64,
            SESSION_BACKUP_LIMIT
        );
        Ok(())
    }

    #[test]
    fn credentials_round_trip_upsert_list_delete_and_clear() -> Result<()> {
        let mut store = ProfileStore::open_in_memory()?;
        assert!(store.list_credentials()?.is_empty());
        // Empty origin/blob are no-ops.
        store.save_credential("", "u", b"blob", 1)?;
        store.save_credential("https://example.com", "u", b"", 1)?;
        assert!(store.list_credentials()?.is_empty());
        store.save_credential("https://example.com", "alice", b"sealed-1", 10)?;
        store.save_credential("https://example.com", "bob", b"sealed-2", 20)?;
        store.save_credential("https://other.example", "alice", b"sealed-3", 30)?;
        assert_eq!(
            store.load_credential("https://example.com", "alice")?,
            Some(b"sealed-1".to_vec())
        );
        assert_eq!(store.load_credential("https://example.com", "carol")?, None);
        // Upsert replaces the sealed blob for the same (origin, user).
        store.save_credential("https://example.com", "alice", b"sealed-1b", 40)?;
        assert_eq!(
            store.load_credential("https://example.com", "alice")?,
            Some(b"sealed-1b".to_vec())
        );
        assert_eq!(store.list_credentials()?.len(), 3);
        // Per-user delete, per-origin delete, then wipe.
        assert!(store.delete_credential("https://example.com", "bob")?);
        assert!(!store.delete_credential("https://example.com", "bob")?);
        assert_eq!(
            store.delete_credentials_for_origin("https://example.com")?,
            1
        );
        assert_eq!(store.list_credentials()?.len(), 1);
        assert_eq!(store.clear_credentials()?, 1);
        assert!(store.list_credentials()?.is_empty());
        Ok(())
    }

    #[test]
    fn archive_is_bounded_and_skips_internal() -> Result<()> {
        let mut store = ProfileStore::open_in_memory()?;
        for (url, ts) in [("tessera://newtab", 1), ("", 2), ("about:blank", 3)] {
            store.archive_tab(&ArchivedTab {
                url: url.to_owned(),
                title: "internal".to_owned(),
                space_name: "Studio".to_owned(),
                closed_at_ms: ts,
            })?;
        }
        assert!(store.list_archive(10)?.is_empty());
        // Eviction at the bound: exactly ARCHIVE_LIMIT rows kept,
        // oldest inserted evicted first.
        for i in 0..=ARCHIVE_LIMIT {
            store.archive_tab(&ArchivedTab {
                url: format!("https://example.com/{i}"),
                title: String::new(),
                space_name: "Studio".to_owned(),
                closed_at_ms: i,
            })?;
        }
        let all = store.list_archive(ARCHIVE_LIMIT + 5)?;
        assert_eq!(all.len() as i64, ARCHIVE_LIMIT);
        assert_eq!(
            all.first().unwrap().url,
            format!("https://example.com/{ARCHIVE_LIMIT}")
        );
        assert_eq!(all.last().unwrap().url, "https://example.com/1");
        Ok(())
    }

    #[test]
    fn visits_skip_internal_pages_and_search_finds_text() -> Result<()> {
        let mut store = ProfileStore::open_in_memory()?;
        store.record_visit("tessera://history", "History", 1)?;
        store.record_visit("", "empty", 2)?;
        store.record_visit("https://example.com/rust", "Rust Programming", 3)?;
        store.record_visit("https://example.com/other", "Cooking", 4)?;
        let all = store.recent_visits(10)?;
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].url, "https://example.com/other");

        let hits = store.search_visits("rust", 10)?;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Rust Programming");
        Ok(())
    }

    #[test]
    fn search_finds_cjk_and_arabic_substrings() -> Result<()> {
        let mut store = ProfileStore::open_in_memory()?;
        store.record_visit("https://example.com/settings", "浏览器设置页面", 1)?;
        store.record_visit("https://example.com/lang", "إعدادات المتصفح", 2)?;
        store.record_visit("https://example.com/plain", "Plain page", 3)?;

        let cjk = store.search_visits("设置", 10)?;
        assert!(
            cjk.iter().any(|v| v.title.contains("浏览器设置")),
            "{cjk:?}"
        );
        let arabic = store.search_visits("المتصفح", 10)?;
        assert!(
            arabic.iter().any(|v| v.title.contains("المتصفح")),
            "{arabic:?}"
        );
        Ok(())
    }

    #[test]
    fn bookmarks_upsert_by_url_and_remove() -> Result<()> {
        let mut store = ProfileStore::open_in_memory()?;
        store.add_bookmark("https://example.com/", "Example", 1)?;
        store.add_bookmark("https://example.com/", "Example Renamed", 2)?;
        let list = store.list_bookmarks()?;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Example Renamed");
        assert!(store.remove_bookmark("https://example.com/")?);
        assert!(!store.remove_bookmark("https://example.com/")?);
        assert!(store.list_bookmarks()?.is_empty());
        Ok(())
    }

    #[test]
    fn downloads_round_trip() -> Result<()> {
        let mut store = ProfileStore::open_in_memory()?;
        let id = store.record_download(&sample_record())?;
        assert!(id > 0);
        let list = store.list_downloads(10)?;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].state, "complete");
        assert_eq!(list[0].total_bytes, 10);
        Ok(())
    }

    #[test]
    fn permission_decisions_are_tri_state_and_per_kind() -> Result<()> {
        let mut store = ProfileStore::open_in_memory()?;
        // Undecided: prompt.
        assert_eq!(store.permission_decision("example.com", 0, 0b0011)?, None);
        store.record_permission("example.com", 0, 0b0011, true, 1)?;
        assert_eq!(
            store.permission_decision("example.com", 0, 0b0011)?,
            Some(true)
        );
        // A fresh bit in the mask is undecided again.
        assert_eq!(store.permission_decision("example.com", 0, 0b0111)?, None);
        // Deny moves the bit across; kinds/hosts are independent.
        store.record_permission("example.com", 0, 0b0001, false, 2)?;
        assert_eq!(
            store.permission_decision("example.com", 0, 0b0001)?,
            Some(false)
        );
        // Mixed granted+denied mask cannot be answered uniformly.
        assert_eq!(store.permission_decision("example.com", 0, 0b0011)?, None);
        assert_eq!(store.permission_decision("example.com", 1, 0b0011)?, None);
        assert_eq!(store.permission_decision("other.com", 0, 0b0011)?, None);
        Ok(())
    }

    #[test]
    fn session_blob_round_trip_and_overwrite() -> Result<()> {
        let mut store = ProfileStore::open_in_memory()?;
        assert_eq!(store.load_session()?, None);
        store.save_session("first", 1)?;
        store.save_session("second", 2)?;
        assert_eq!(store.load_session()?, Some("second".to_owned()));
        Ok(())
    }

    #[test]
    fn fts_query_quoting_escapes_embedded_quotes() {
        assert_eq!(fts_match_query("a \"b c"), "\"a\" \"\"\"b\" \"c\"");
        assert_eq!(escape_like("10%_\\"), "10\\%\\_\\\\");
    }
}
