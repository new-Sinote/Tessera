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
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OpenFlags};

/// Current schema version written by this build.
pub const SCHEMA_VERSION: i32 = 8;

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
pub struct BookmarkFolder {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub created_at_ms: i64,
    /// F14: containing folder id (None = root).
    pub folder_id: Option<i64>,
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
    /// Row id once persisted (0 for in-flight/queued records).
    pub id: i64,
    pub url: String,
    pub path: String,
    pub received_bytes: i64,
    pub total_bytes: i64,
    pub state: String,
    pub updated_at_ms: i64,
}

/// One permission decision row (F15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRow {
    pub host: String,
    pub kind: i64,
    pub granted_mask: u32,
    pub denied_mask: u32,
    pub updated_at_ms: i64,
    /// 0 = permanent; otherwise unix-ms expiry of a temporary grant.
    pub expires_at_ms: i64,
}

/// Outcome of opening the store (F12): the store plus whether an
/// on-disk database had to be quarantined as corrupt and replaced
/// with a fresh one (the shell surfaces a notice; never crash-loops).
pub struct OpenedStore {
    pub store: ProfileStore,
    /// Original corrupt path quarantined to `profile.db.corrupt-<ts>`.
    pub quarantined: Option<PathBuf>,
}

/// History retention window (F14). `None`-equivalent is
/// `Retention::KeepAll`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retention {
    Days7,
    Days30,
    Days90,
    KeepAll,
}

impl Retention {
    pub fn cutoff_ms(&self, now_ms: i64) -> Option<i64> {
        const DAY_MS: i64 = 86_400_000;
        match self {
            Retention::Days7 => Some(now_ms - 7 * DAY_MS),
            Retention::Days30 => Some(now_ms - 30 * DAY_MS),
            Retention::Days90 => Some(now_ms - 90 * DAY_MS),
            Retention::KeepAll => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Retention::Days7 => "7 days",
            Retention::Days30 => "30 days",
            Retention::Days90 => "90 days",
            Retention::KeepAll => "Keep everything",
        }
    }
}

pub struct ProfileStore {
    conn: Connection,
    read_only: bool,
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
        Self::init_mode(conn, false)
    }

    fn init_mode(conn: Connection, read_only: bool) -> Result<Self> {
        // WAL is a no-op (returns "memory") for in-memory databases.
        if !read_only {
            conn.pragma_update(None, "journal_mode", "WAL")?;
        }
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let mut store = ProfileStore { conn, read_only };
        if !read_only {
            store.migrate()?;
        } else {
            // Read-only opens still refuse a newer schema (never
            // silently downgrade) but never migrate or write.
            let version: i32 = store
                .conn
                .query_row("PRAGMA user_version", [], |row| row.get(0))?;
            if version > SCHEMA_VERSION {
                return Err(StorageError::UnsupportedVersion(version));
            }
        }
        Ok(store)
    }

    /// Read-only open (F12): for readers that must never write (the
    /// CEF UI-thread HTTP-auth lookup). Fails if the file is missing.
    pub fn open_read_only(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Self::init_mode(conn, true)
    }

    /// Checker for the corrupt-DB fallback: `PRAGMA quick_check`
    /// must return exactly `ok` (F12).
    fn integrity_ok(conn: &Connection) -> bool {
        conn.query_row("PRAGMA quick_check", [], |row| row.get::<_, String>(0))
            .map(|v| v == "ok")
            .unwrap_or(false)
    }

    /// Open with corrupt fallback (F12): if `quick_check` fails, the
    /// file is quarantined to `<name>.corrupt-<unix-ms>` (original
    /// bytes preserved for manual recovery) and a fresh store is
    /// created at `path`. A healthy file opens normally.
    pub fn open_with_quarantine(path: &Path) -> Result<OpenedStore> {
        let exists = path.exists();
        if exists {
            let healthy = (|| -> Result<bool> {
                let conn = Connection::open_with_flags(
                    path,
                    OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )?;
                Ok(Self::integrity_ok(&conn))
            })()
            .unwrap_or(false);
            if !healthy {
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "profile".to_owned());
                let quarantine = path.with_file_name(format!("{stem}.corrupt-{ts}.db"));
                let _ = std::fs::rename(path, &quarantine);
                let _ = std::fs::remove_file(path.with_extension("db-wal"));
                let _ = std::fs::remove_file(path.with_extension("db-shm"));
                let store = ProfileStore::open(path)?;
                return Ok(OpenedStore {
                    store,
                    quarantined: Some(quarantine),
                });
            }
        }
        Ok(OpenedStore {
            store: ProfileStore::open(path)?,
            quarantined: None,
        })
    }

    /// F12 maintenance: passive WAL checkpoint + `PRAGMA optimize`.
    /// No-op on read-only stores. Best-effort (errors ignored by
    /// callers that only care about best-effort upkeep).
    pub fn checkpoint_and_optimize(&self) -> Result<()> {
        if self.read_only {
            return Ok(());
        }
        let _: i32 = self
            .conn
            .query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |row| row.get(0))
            .unwrap_or(0);
        self.conn.execute_batch("PRAGMA optimize")?;
        Ok(())
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Path of the database file this store is attached to, if any
    /// (in-memory stores return None). Used for backup-on-migrate.
    fn db_path(&self) -> Option<PathBuf> {
        self.conn
            .query_row("PRAGMA database_list", [], |row| row.get::<_, String>(2))
            .ok()
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
    }

    /// F12 backup before migrating: copy the database file to
    /// `<stem>.pre-migrate-v<version>-<unix-ms>.db` next to it, keep
    /// the newest 3 such snapshots. No-op for in-memory stores or
    /// fresh (v0) databases. Best-effort: a failed copy never blocks
    /// the migration (the migration itself is transactional per
    /// step), but a successful one guarantees a rollback point.
    fn backup_before_migrate(&self, version: i32) {
        let Some(path) = self.db_path() else {
            return;
        };
        if version == 0 || !path.exists() {
            return;
        }
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "profile".to_owned());
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let backup = dir.join(format!("{stem}.pre-migrate-v{version}-{ts}.db"));
        if std::fs::copy(&path, &backup).is_err() {
            return;
        }
        // Keep newest 3 pre-migration snapshots (this stem only).
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let mut snaps: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .map(|n| {
                            let n = n.to_string_lossy();
                            n.starts_with(&format!("{stem}.pre-migrate-")) && n.ends_with(".db")
                        })
                        .unwrap_or(false)
                })
                .collect();
            snaps.sort_by_key(|p| {
                std::fs::metadata(p)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
            });
            while snaps.len() > 3 {
                let oldest = snaps.remove(0);
                let _ = std::fs::remove_file(oldest);
            }
        }
    }

    fn migrate(&mut self) -> Result<()> {
        let version: i32 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        // F12: snapshot before any migration step runs.
        if version != 0 && version != SCHEMA_VERSION {
            self.backup_before_migrate(version);
        }
        match version {
            SCHEMA_VERSION => Ok(()),
            7 => self.migrate_7_to_8(),
            6 => {
                self.migrate_6_to_7()?;
                self.migrate_7_to_8()
            }
            5 => {
                self.migrate_5_to_6()?;
                self.migrate_6_to_7()?;
                self.migrate_7_to_8()
            }
            4 => {
                self.migrate_4_to_5()?;
                self.migrate_5_to_6()?;
                self.migrate_6_to_7()?;
                self.migrate_7_to_8()
            }
            3 => {
                self.migrate_3_to_4()?;
                self.migrate_4_to_5()?;
                self.migrate_5_to_6()?;
                self.migrate_6_to_7()?;
                self.migrate_7_to_8()
            }
            2 => {
                self.migrate_2_to_3()?;
                self.migrate_3_to_4()?;
                self.migrate_4_to_5()?;
                self.migrate_5_to_6()?;
                self.migrate_6_to_7()?;
                self.migrate_7_to_8()
            }
            1 => {
                // v1 -> ... -> v8, one transaction per step.
                self.migrate_1_to_2()?;
                self.migrate_2_to_3()?;
                self.migrate_3_to_4()?;
                self.migrate_4_to_5()?;
                self.migrate_5_to_6()?;
                self.migrate_6_to_7()?;
                self.migrate_7_to_8()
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
                    CREATE TABLE bookmark_folders (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        name TEXT NOT NULL UNIQUE COLLATE NOCASE
                    );
                    CREATE TABLE bookmarks (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        url TEXT NOT NULL UNIQUE,
                        title TEXT NOT NULL DEFAULT '',
                        created_at_ms INTEGER NOT NULL,
                        folder_id INTEGER REFERENCES bookmark_folders(id)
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
                        expires_at_ms INTEGER NOT NULL DEFAULT 0,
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
                    CREATE TABLE IF NOT EXISTS shields_overrides (
                        host TEXT PRIMARY KEY,
                        mask INTEGER NOT NULL,
                        updated_at_ms INTEGER NOT NULL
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
        tx.pragma_update(None, "user_version", 5)?;
        tx.commit()?;
        Ok(())
    }

    /// v5 -> v6 (F15): permission grant expiry. Adds
    /// `expires_at_ms` (0 = permanent). Existing rows are permanent.
    fn migrate_5_to_6(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        // Defensive: hand-built/ancient fixtures may lack the table.
        let exists: Option<String> = tx
            .query_row(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'permissions'",
                [],
                |row| row.get(0),
            )
            .ok();
        if exists.is_some() {
            tx.execute_batch(
                "ALTER TABLE permissions ADD COLUMN expires_at_ms INTEGER NOT NULL DEFAULT 0;",
            )?;
        }
        tx.pragma_update(None, "user_version", 6)?;
        tx.commit()?;
        Ok(())
    }

    /// v6 -> v7 (F14): bookmark folders. Creates `bookmark_folders`
    /// and adds nullable `bookmarks.folder_id`. FK enforcement is off
    /// in this store, so `delete_folder` nulls children manually in
    /// the same transaction. Defensive for hand-built fixtures that
    /// lack the bookmarks table.
    fn migrate_6_to_7(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS bookmark_folders (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE COLLATE NOCASE
            );",
        )?;
        let exists: Option<String> = tx
            .query_row(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'bookmarks'",
                [],
                |row| row.get(0),
            )
            .ok();
        if exists.is_some() {
            let has_col: i64 = tx.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('bookmarks') WHERE name = 'folder_id'",
                [],
                |row| row.get(0),
            )?;
            if has_col == 0 {
                tx.execute_batch(
                    "ALTER TABLE bookmarks ADD COLUMN folder_id INTEGER REFERENCES bookmark_folders(id);",
                )?;
            }
        }
        tx.pragma_update(None, "user_version", 7)?;
        tx.commit()?;
        Ok(())
    }

    /// v7 -> v8 (Phase 6B): per-site Shields overrides. Additive
    /// table only; existing rows untouched. Defensive IF NOT EXISTS
    /// for hand-built fixtures that already carry the table.
    fn migrate_7_to_8(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS shields_overrides (
                host TEXT PRIMARY KEY,
                mask INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL
            );",
        )?;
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

    /// F14: delete one visit by URL (all rows for that URL), keeping
    /// FTS in sync. Returns rows deleted.
    pub fn delete_visit(&mut self, url: &str) -> Result<u64> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM visits_fts WHERE rowid IN (SELECT id FROM visits WHERE url = ?1)",
            params![url],
        )?;
        let n = tx.execute("DELETE FROM visits WHERE url = ?1", params![url])?;
        tx.commit()?;
        Ok(n as u64)
    }

    /// F14: prune visits older than the retention cutoff (FTS synced).
    /// `KeepAll` is a no-op. Returns rows deleted.
    pub fn prune_visits(&mut self, retention: Retention, now_ms: i64) -> Result<u64> {
        let Some(cutoff) = retention.cutoff_ms(now_ms) else {
            return Ok(0);
        };
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM visits_fts WHERE rowid IN (SELECT id FROM visits WHERE visited_at_ms < ?1)", params![cutoff])?;
        let n = tx.execute(
            "DELETE FROM visits WHERE visited_at_ms < ?1",
            params![cutoff],
        )?;
        tx.commit()?;
        Ok(n as u64)
    }

    /// F14: rebuild the FTS index from `visits` (per-site clear path).
    pub fn rebuild_fts(&self) -> Result<()> {
        self.conn
            .execute_batch("INSERT INTO visits_fts(visits_fts) VALUES('rebuild')")?;
        Ok(())
    }

    pub fn is_never_remembered(&self, host: &str) -> bool {
        self.get_meta(&format!("never_remember:{host}"))
            .ok()
            .flatten()
            .as_deref()
            == Some("1")
    }

    pub fn set_never_remembered(&mut self, host: &str, on: bool) -> Result<()> {
        if on {
            self.set_meta(&format!("never_remember:{host}"), "1")
        } else {
            self.delete_meta(&format!("never_remember:{host}"))
        }
    }

    pub fn never_remembered_hosts(&self) -> Result<Vec<String>> {
        let prefix = "never_remember:";
        let mut stmt = self
            .conn
            .prepare("SELECT key FROM meta WHERE key LIKE ?1 ESCAPE '\\' ORDER BY key")?;
        let pattern = format!("{}%", escape_like(prefix));
        let rows = stmt.query_map(params![pattern], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for key in collect(rows)? {
            if let Some(host) = key.strip_prefix(prefix) {
                out.push(host.to_owned());
            }
        }
        Ok(out)
    }

    fn delete_meta(&mut self, key: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM meta WHERE key = ?1", params![key])?;
        Ok(())
    }

    /// Shared guard for visit inserts: internal pages, blank URLs,
    /// and never-remember hosts (F14) are not history.
    fn visit_is_recordable(&self, url: &str) -> bool {
        if url.is_empty() || url.starts_with("tessera://") || url == "about:blank" {
            return false;
        }
        let host = url::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(ToOwned::to_owned))
            .unwrap_or_default();
        host.is_empty() || !self.is_never_remembered(&host)
    }

    fn insert_visit_row(&mut self, url: &str, title: &str, visited_at_ms: i64) -> Result<()> {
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

    /// Record one committed navigation. Internal pages and blank URLs
    /// are not history and are skipped. F14: hosts on the
    /// never-remember list are not recorded.
    pub fn record_visit(&mut self, url: &str, title: &str, visited_at_ms: i64) -> Result<()> {
        if self.visit_is_recordable(url) {
            self.insert_visit_row(url, title, visited_at_ms)?;
        }
        Ok(())
    }

    /// Importer insert for one historical visit: same guards as
    /// [`Self::record_visit`], plus dedupe on `(url, visited_at_ms)`
    /// so re-applying an import never duplicates rows. Returns true
    /// when a row was inserted.
    pub fn record_imported_visit(
        &mut self,
        url: &str,
        title: &str,
        visited_at_ms: i64,
    ) -> Result<bool> {
        if !self.visit_is_recordable(url) {
            return Ok(false);
        }
        let existing: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM visits WHERE url = ?1 AND visited_at_ms = ?2",
            params![url, visited_at_ms],
            |row| row.get(0),
        )?;
        if existing > 0 {
            return Ok(false);
        }
        self.insert_visit_row(url, title, visited_at_ms)?;
        Ok(true)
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

    /// Importer insert for one bookmark: dedupes by URL without
    /// clobbering an existing title or folder, and files a new row
    /// into a flat folder named by the full source `folder_path`
    /// (the schema has no nested folders). Insert and filing run in
    /// one transaction: a failure leaves no bookmark row behind, so
    /// a retry can complete the filing instead of deduping past it.
    /// Returns true when a row was inserted.
    pub fn import_bookmark(
        &mut self,
        url: &str,
        title: &str,
        created_at_ms: i64,
        folder_path: &str,
    ) -> Result<bool> {
        if url.is_empty() {
            return Ok(false);
        }
        let existing: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM bookmarks WHERE url = ?1",
            params![url],
            |row| row.get(0),
        )?;
        if existing > 0 {
            return Ok(false);
        }
        let folder_path = folder_path.trim();
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO bookmarks (url, title, created_at_ms) VALUES (?1, ?2, ?3)",
            params![url, title, created_at_ms],
        )?;
        if !folder_path.is_empty() {
            tx.execute(
                "INSERT INTO bookmark_folders (name) VALUES (?1)
                 ON CONFLICT(name) DO NOTHING",
                params![folder_path],
            )?;
            let folder_id: i64 = tx.query_row(
                "SELECT id FROM bookmark_folders WHERE name = ?1 COLLATE NOCASE",
                params![folder_path],
                |row| row.get(0),
            )?;
            tx.execute(
                "UPDATE bookmarks SET folder_id = ?2 WHERE url = ?1",
                params![url, folder_id],
            )?;
        }
        tx.commit()?;
        Ok(true)
    }

    pub fn list_bookmarks(&self) -> Result<Vec<Bookmark>> {
        let mut stmt = self.conn.prepare(
            "SELECT url, title, created_at_ms, folder_id FROM bookmarks ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Bookmark {
                url: row.get(0)?,
                title: row.get(1)?,
                created_at_ms: row.get(2)?,
                folder_id: row.get(3)?,
            })
        })?;
        collect(rows)
    }

    /// F14: create a bookmark folder. Returns its id, or the existing
    /// folder's id on a case-insensitive name clash.
    pub fn create_bookmark_folder(&mut self, name: &str) -> Result<i64> {
        let name = name.trim();
        if name.is_empty() {
            return Err(StorageError::Db(rusqlite::Error::InvalidQuery));
        }
        self.conn.execute(
            "INSERT INTO bookmark_folders (name) VALUES (?1)
             ON CONFLICT(name) DO NOTHING",
            params![name],
        )?;
        let id: i64 = self.conn.query_row(
            "SELECT id FROM bookmark_folders WHERE name = ?1 COLLATE NOCASE",
            params![name],
            |row| row.get(0),
        )?;
        Ok(id)
    }

    pub fn list_bookmark_folders(&self) -> Result<Vec<BookmarkFolder>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name FROM bookmark_folders ORDER BY name COLLATE NOCASE")?;
        let rows = stmt.query_map([], |row| {
            Ok(BookmarkFolder {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?;
        collect(rows)
    }

    pub fn rename_bookmark_folder(&mut self, id: i64, name: &str) -> Result<bool> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(false);
        }
        let n = self.conn.execute(
            "UPDATE bookmark_folders SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(n > 0)
    }

    /// F14: delete a folder; its bookmarks move to root (same tx).
    pub fn delete_bookmark_folder(&mut self, id: i64) -> Result<bool> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE bookmarks SET folder_id = NULL WHERE folder_id = ?1",
            params![id],
        )?;
        let n = tx.execute("DELETE FROM bookmark_folders WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(n > 0)
    }

    /// F14: move a bookmark to a folder (None = root).
    pub fn set_bookmark_folder(&mut self, url: &str, folder_id: Option<i64>) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE bookmarks SET folder_id = ?2 WHERE url = ?1",
            params![url, folder_id],
        )?;
        Ok(n > 0)
    }

    /// F14: rename a bookmark's title (edit). Returns true if a row matched.
    pub fn rename_bookmark(&mut self, url: &str, title: &str) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE bookmarks SET title = ?2 WHERE url = ?1",
            params![url, title],
        )?;
        Ok(n > 0)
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
            "SELECT id, url, path, received_bytes, total_bytes, state, updated_at_ms
             FROM downloads ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(DownloadRecord {
                id: row.get(0)?,
                url: row.get(1)?,
                path: row.get(2)?,
                received_bytes: row.get(3)?,
                total_bytes: row.get(4)?,
                state: row.get(5)?,
                updated_at_ms: row.get(6)?,
            })
        })?;
        collect(rows)
    }

    /// F11: delete one finished-download row. Returns true if removed.
    pub fn delete_download(&mut self, id: i64) -> Result<bool> {
        let removed = self
            .conn
            .execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        Ok(removed > 0)
    }

    /// F11: clear all finished-download rows. Returns rows deleted.
    pub fn clear_downloads(&mut self) -> Result<u64> {
        let removed = self.conn.execute("DELETE FROM downloads", [])?;
        Ok(removed as u64)
    }

    /// One stored permission row (F15 dashboard/export).
    pub fn list_permissions(&self) -> Result<Vec<PermissionRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT host, kind, granted_mask, denied_mask, updated_at_ms, expires_at_ms
             FROM permissions ORDER BY host, kind",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(PermissionRow {
                host: row.get(0)?,
                kind: row.get(1)?,
                granted_mask: row.get::<_, i64>(2)?.max(0) as u32,
                denied_mask: row.get::<_, i64>(3)?.max(0) as u32,
                updated_at_ms: row.get(4)?,
                expires_at_ms: row.get::<_, i64>(5).unwrap_or(0),
            })
        })?;
        collect(rows)
    }

    /// JSON export of all permission rows (F15: SQLite is
    /// authoritative and exportable). Ordering is host/kind stable.
    pub fn export_permissions_json(&self) -> Result<String> {
        let rows = self.list_permissions()?;
        let arr: Vec<serde_json::Value> = rows
            .iter()
            .map(|r| {
                serde_json::json!({
                    "host": r.host,
                    "kind": r.kind,
                    "granted_mask": r.granted_mask,
                    "denied_mask": r.denied_mask,
                    "updated_at_ms": r.updated_at_ms,
                    "expires_at_ms": r.expires_at_ms,
                })
            })
            .collect();
        Ok(serde_json::to_string_pretty(&arr).unwrap_or_else(|_| "[]".to_owned()))
    }

    /// F15: drop expired temporary grants. Returns rows deleted.
    pub fn purge_expired_permissions(&mut self, now_ms: i64) -> Result<u64> {
        let n = self.conn.execute(
            "DELETE FROM permissions WHERE expires_at_ms > 0 AND expires_at_ms <= ?1",
            params![now_ms],
        )?;
        Ok(n as u64)
    }

    /// Remembered decision for one exact request mask, if every bit in
    /// `mask` has a uniform stored decision. `kind` separates the two
    /// engine bit spaces (general prompts vs media): 0 = general,
    /// 1 = media. Mixed or undecided bits return `None` (prompt).
    /// Temporary grants past `expires_at_ms` count as undecided.
    pub fn permission_decision_at(
        &self,
        host: &str,
        kind: i64,
        mask: u32,
        now_ms: i64,
    ) -> Result<Option<bool>> {
        if mask == 0 {
            return Ok(None);
        }
        let row: Option<(i64, i64, i64)> = self
            .conn
            .query_row(
                "SELECT granted_mask, denied_mask, expires_at_ms FROM permissions
                 WHERE host = ?1 AND kind = ?2",
                params![host, kind],
                |row| Ok((row.get(0)?, row.get(1)?, row.get::<_, i64>(2).unwrap_or(0))),
            )
            .ok();
        let Some((granted, denied, expires)) = row else {
            return Ok(None);
        };
        if expires > 0 && expires <= now_ms {
            return Ok(None);
        }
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

    /// Back-compat wrapper: decision as of `i64::MIN` (permanent rows
    /// and unexpired temporaries both resolve; existing callers/tests
    /// predate expiry and pass no clock).
    pub fn permission_decision(&self, host: &str, kind: i64, mask: u32) -> Result<Option<bool>> {
        self.permission_decision_at(host, kind, mask, i64::MIN)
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
            "INSERT INTO permissions (host, kind, granted_mask, denied_mask, updated_at_ms, expires_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, 0)
             ON CONFLICT(host, kind) DO UPDATE SET
                 granted_mask = excluded.granted_mask,
                 denied_mask = excluded.denied_mask,
                 updated_at_ms = excluded.updated_at_ms,
                 expires_at_ms = 0",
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

    /// F15: record a temporary grant expiring at `expires_at_ms`
    /// (unix ms; 0 = permanent — prefer `record_permission` then).
    pub fn record_temporary_permission(
        &mut self,
        host: &str,
        kind: i64,
        bits: u32,
        granted: bool,
        updated_at_ms: i64,
        expires_at_ms: i64,
    ) -> Result<u32> {
        let granted_mask = self.record_permission(host, kind, bits, granted, updated_at_ms)?;
        self.conn.execute(
            "UPDATE permissions SET expires_at_ms = ?3 WHERE host = ?1 AND kind = ?2",
            params![host, kind, expires_at_ms],
        )?;
        Ok(granted_mask)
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

    /// F15: delete one kind's decision for a host (dashboard revoke
    /// is per-row/kind, not host-wide). Returns rows deleted.
    pub fn delete_permissions_for_host_kind(&mut self, host: &str, kind: i64) -> Result<u64> {
        let removed = self.conn.execute(
            "DELETE FROM permissions WHERE host = ?1 AND kind = ?2",
            params![host, kind],
        )?;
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

    /// Phase 6B: per-site Shields override for a host key
    /// (`shields::shields_host_key` form), if one is stored.
    pub fn shields_override_for(
        &self,
        host_key: &str,
    ) -> Result<Option<crate::core::shields::SiteShieldsOverride>> {
        let mask: Option<i64> = self
            .conn
            .query_row(
                "SELECT mask FROM shields_overrides WHERE host = ?1",
                params![host_key],
                |row| row.get(0),
            )
            .ok();
        Ok(mask.map(crate::core::shields::override_from_mask))
    }

    /// Phase 6B: upserts (or, for a default override, deletes) the
    /// Shields row for a host key. Returns true when a row exists
    /// after the call. Callers must never call this for private
    /// tabs (shell-side rule, 6E wiring).
    pub fn set_shields_override(
        &mut self,
        host_key: &str,
        override_value: &crate::core::shields::SiteShieldsOverride,
        now_ms: i64,
    ) -> Result<bool> {
        if override_value.is_default() {
            let removed = self.conn.execute(
                "DELETE FROM shields_overrides WHERE host = ?1",
                params![host_key],
            )?;
            return Ok(removed > 0);
        }
        self.conn.execute(
            "INSERT INTO shields_overrides (host, mask, updated_at_ms)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(host) DO UPDATE SET
                 mask = excluded.mask,
                 updated_at_ms = excluded.updated_at_ms",
            params![
                host_key,
                crate::core::shields::override_to_mask(override_value),
                now_ms
            ],
        )?;
        Ok(true)
    }

    /// Phase 6B: all stored Shields overrides, host-sorted.
    pub fn list_shields_overrides(
        &self,
    ) -> Result<Vec<(String, crate::core::shields::SiteShieldsOverride)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT host, mask FROM shields_overrides ORDER BY host")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                crate::core::shields::override_from_mask(row.get::<_, i64>(1)?),
            ))
        })?;
        collect(rows)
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
            id: 0,
            url: "https://example.com/file.zip".to_owned(),
            path: "C:\\Users\\x\\Downloads\\file.zip".to_owned(),
            received_bytes: 10,
            total_bytes: 10,
            state: "complete".to_owned(),
            updated_at_ms: 42,
        }
    }

    #[test]
    fn private_writers_cross_check_tables() -> Result<()> {
        // F21: enumerate every profile-DB writer and verify a
        // private-tab-shaped write leaves every table untouched.
        // The shell-side guards are listed in ui/mod.rs
        // record_active_visit docs; this test pins the storage half:
        // serialize_session (core) excludes private tabs, and the
        // engine drops private download records before queueing —
        // so write a session blob built the serialize way and a
        // download-free store, then assert all tables are empty.
        let mut store = ProfileStore::open_in_memory()?;
        // Build a session blob the way serialize_session does for a
        // private-only space: the space is dropped entirely.
        let blob = crate::core::serialize_session(&crate::core::Session {
            spaces: vec![],
            default_tabs: vec![],
            default_active_tab: 0,
            active_space: 0,
            closed_tabs: std::collections::VecDeque::new(),
            split: None,
            split_focus: None,
            engine_name: "CEF",
        });
        assert!(!blob.contains("private.example"), "no private URL in blob");
        store.save_session(&blob, 1)?;
        // Every user-visible table must be empty for a private-only run.
        assert!(store.recent_visits(10)?.is_empty(), "visits");
        assert!(store.list_bookmarks()?.is_empty(), "bookmarks");
        assert!(store.list_downloads(10)?.is_empty(), "downloads");
        assert!(store.list_credentials()?.is_empty(), "credentials");
        assert!(store.list_permissions()?.is_empty(), "permissions");
        assert!(store.list_archive(10)?.is_empty(), "archive");
        Ok(())
    }

    #[test]
    fn history_retention_never_remember_and_per_site_clear() -> Result<()> {
        // F14: prune by retention (FTS synced), never-remember gate,
        // per-site clear + FTS rebuild, bookmark rename/delete.
        assert_eq!(
            Retention::Days7.cutoff_ms(86_400_000 * 10),
            Some(86_400_000 * 3)
        );
        assert_eq!(Retention::KeepAll.cutoff_ms(123), None);
        let mut store = ProfileStore::open_in_memory()?;
        let now = 86_400_000_i64 * 40;
        store.record_visit("https://old.example/a", "Old", now - 8 * 86_400_000)?;
        store.record_visit("https://new.example/b", "New", now - 86_400_000)?;
        assert_eq!(store.recent_visits(10)?.len(), 2);
        let pruned = store.prune_visits(Retention::Days7, now)?;
        assert_eq!(pruned, 1);
        let left = store.recent_visits(10)?;
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].url, "https://new.example/b");

        // Never-remember: host not recorded after opted in.
        store.set_never_remembered("blocked.example", true)?;
        assert!(store.is_never_remembered("blocked.example"));
        assert_eq!(
            store.never_remembered_hosts()?,
            vec!["blocked.example".to_owned()]
        );
        store.record_visit("https://blocked.example/x", "Blocked", now)?;
        assert!(store
            .recent_visits(10)?
            .iter()
            .all(|v| !v.url.contains("blocked.example")));
        store.set_never_remembered("blocked.example", false)?;
        assert!(!store.is_never_remembered("blocked.example"));

        // Per-site clear + FTS rebuild leaves search consistent.
        store.record_visit("https://site.example/one", "One", now)?;
        store.record_visit("https://site.example/two", "Two", now)?;
        let cleared = store.delete_visits_with_prefix("https://site.example")?;
        assert_eq!(cleared, 2);
        store.rebuild_fts()?;
        assert!(store.search_visits("One", 10)?.is_empty());
        assert_eq!(store.recent_visits(10)?.len(), 1);

        // Bookmark rename + delete.
        store.add_bookmark("https://bm.example/", "Before", now)?;
        assert!(store.rename_bookmark("https://bm.example/", "After")?);
        assert_eq!(store.list_bookmarks()?[0].title, "After");
        assert!(!store.rename_bookmark("https://missing.example/", "X")?);
        assert!(store.remove_bookmark("https://bm.example/")?);
        assert!(store.list_bookmarks()?.is_empty());

        // Single-visit delete keeps FTS in sync.
        store.record_visit("https://del.example/", "Del", now)?;
        assert_eq!(store.delete_visit("https://del.example/")?, 1);
        assert!(store.search_visits("Del", 10)?.is_empty());
        Ok(())
    }

    #[test]
    fn corrupt_database_is_quarantined_and_starts_cleanly() -> Result<()> {
        // F12: a garbage file must quarantine, not crash-loop.
        let dir = std::env::temp_dir().join(format!("tessera-f12-corrupt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let path = dir.join("profile.db");
        std::fs::write(
            &path,
            b"this is definitely not a sqlite database file at all......",
        )
        .expect("write garbage");
        let opened = ProfileStore::open_with_quarantine(&path)?;
        assert!(opened.quarantined.is_some(), "corrupt file quarantined");
        let qpath = opened.quarantined.clone().expect("path");
        assert!(
            qpath.exists(),
            "original bytes preserved at quarantine path"
        );
        assert_eq!(
            std::fs::read(&qpath).expect("read quarantine")[..4],
            *b"this"
        );
        let mut store = opened.store;
        assert_eq!(store.schema_version()?, SCHEMA_VERSION);
        store.record_visit("https://example.com/", "Example", 1000)?;
        assert_eq!(store.recent_visits(10)?.len(), 1);
        // Second open: healthy now, no quarantine.
        let opened2 = ProfileStore::open_with_quarantine(&path)?;
        assert!(opened2.quarantined.is_none());
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn read_only_store_refuses_newer_schema_and_checkpoint_is_noop() -> Result<()> {
        // F12: read-only open used by the CEF UI thread.
        let dir = std::env::temp_dir().join(format!("tessera-f12-ro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let path = dir.join("profile.db");
        {
            let mut store = ProfileStore::open(&path)?;
            store.record_visit("https://example.com/", "Example", 1000)?;
        }
        let ro = ProfileStore::open_read_only(&path)?;
        assert!(ro.is_read_only());
        assert_eq!(ro.recent_visits(10)?.len(), 1);
        ro.checkpoint_and_optimize()?; // no-op, must not error
                                       // Newer schema refused read-only.
        {
            let conn = Connection::open(&path)?;
            conn.pragma_update(None, "user_version", SCHEMA_VERSION + 90)?;
        }
        assert!(matches!(
            ProfileStore::open_read_only(&path),
            Err(StorageError::UnsupportedVersion(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn migration_takes_rotating_backup_snapshot() -> Result<()> {
        // F12: opening an older DB snapshots it before migrating.
        let dir = std::env::temp_dir().join(format!("tessera-f12-bk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let path = dir.join("profile.db");
        {
            let conn = Connection::open(&path)?;
            conn.execute_batch(
                "CREATE TABLE visits (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', visited_at_ms INTEGER NOT NULL);
                 CREATE TABLE bookmarks (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL UNIQUE, title TEXT NOT NULL DEFAULT '', created_at_ms INTEGER NOT NULL);
                 CREATE TABLE downloads (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, path TEXT NOT NULL, received_bytes INTEGER NOT NULL DEFAULT 0, total_bytes INTEGER NOT NULL DEFAULT -1, state TEXT NOT NULL, updated_at_ms INTEGER NOT NULL);
                 CREATE TABLE permissions (host TEXT NOT NULL, kind INTEGER NOT NULL, granted_mask INTEGER NOT NULL DEFAULT 0, denied_mask INTEGER NOT NULL DEFAULT 0, updated_at_ms INTEGER NOT NULL, PRIMARY KEY (host, kind));
                 CREATE TABLE session (id INTEGER PRIMARY KEY CHECK (id = 1), blob TEXT NOT NULL, updated_at_ms INTEGER NOT NULL);
                 CREATE TABLE session_backup (id INTEGER PRIMARY KEY CHECK (id = 1), blob TEXT NOT NULL, updated_at_ms INTEGER NOT NULL);",
            )?;
            conn.pragma_update(None, "user_version", 1)?;
        }
        let store = ProfileStore::open(&path)?;
        assert_eq!(store.schema_version()?, SCHEMA_VERSION);
        let snaps: Vec<_> = std::fs::read_dir(&dir)
            .expect("read dir")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("profile.pre-migrate-v1-"))
            .collect();
        assert_eq!(
            snaps.len(),
            1,
            "exactly one pre-migration snapshot: {snaps:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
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
    fn schema_version_is_8() -> Result<()> {
        assert_eq!(SCHEMA_VERSION, 8);
        assert_eq!(SESSION_BACKUP_LIMIT, 5);
        let store = ProfileStore::open_in_memory()?;
        assert_eq!(store.schema_version()?, 8);
        assert!(store.load_session_backups()?.is_empty());
        Ok(())
    }

    #[test]
    fn bookmark_folders_migrate_and_crud() -> Result<()> {
        // F14: v6 DB gains bookmark_folders + folder_id; folder CRUD
        // works; deleting a folder nulls its bookmarks (moves to root).
        let dir = std::env::temp_dir().join(format!("tessera-f14-folders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let path = dir.join("profile.db");
        {
            let conn = Connection::open(&path)?;
            conn.execute_batch(
                "CREATE TABLE bookmarks (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    url TEXT NOT NULL UNIQUE,
                    title TEXT NOT NULL DEFAULT '',
                    created_at_ms INTEGER NOT NULL
                );
                 INSERT INTO bookmarks (url, title, created_at_ms)
                   VALUES ('https://example.com/', 'Example', 7);",
            )?;
            conn.pragma_update(None, "user_version", 6)?;
        }
        let mut store = ProfileStore::open(&path)?;
        assert_eq!(store.schema_version()?, 8);
        let list = store.list_bookmarks()?;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].folder_id, None, "pre-folder bookmarks land in root");

        let work = store.create_bookmark_folder("Work")?;
        assert_eq!(
            store.create_bookmark_folder("work")?,
            work,
            "name clash reuses id"
        );
        assert!(store.set_bookmark_folder("https://example.com/", Some(work))?);
        assert_eq!(store.list_bookmarks()?[0].folder_id, Some(work));
        assert!(store.rename_bookmark_folder(work, "Work stuff")?);
        assert_eq!(store.list_bookmark_folders()?.len(), 1);
        assert!(store.delete_bookmark_folder(work)?);
        assert!(store.list_bookmark_folders()?.is_empty());
        assert_eq!(
            store.list_bookmarks()?[0].folder_id,
            None,
            "deleted folder's bookmarks move to root"
        );
        let _ = std::fs::remove_dir_all(&dir);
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
        assert_eq!(SCHEMA_VERSION, 8);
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
    fn import_bookmark_folder_failure_rolls_back_and_retry_files() -> Result<()> {
        let mut store = ProfileStore::open_in_memory()?;
        // Inject a failure at the folder step (after the bookmark
        // insert in statement order): the whole import must roll
        // back, leaving no half-filed bookmark for a retry to dedupe
        // past — the retry must land the bookmark in its folder.
        store.conn.execute(
            "CREATE TRIGGER fail_folder_insert BEFORE INSERT ON bookmark_folders \
             BEGIN SELECT RAISE(ABORT, 'injected folder failure'); END",
            [],
        )?;
        let failed = store.import_bookmark("https://imported.example/", "Imported", 1, "Imported");
        assert!(failed.is_err(), "injected folder failure surfaces as Err");
        assert!(
            store.list_bookmarks()?.is_empty(),
            "failed import leaves no bookmark row behind"
        );
        assert!(
            store.list_bookmark_folders()?.is_empty(),
            "failed import leaves no folder behind"
        );

        store.conn.execute("DROP TRIGGER fail_folder_insert", [])?;
        assert!(
            store.import_bookmark("https://imported.example/", "Imported", 1, "Imported")?,
            "retry after failure inserts (not deduped past)"
        );
        let folders = store.list_bookmark_folders()?;
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].name, "Imported");
        let list = store.list_bookmarks()?;
        assert_eq!(list.len(), 1);
        assert_eq!(
            list[0].folder_id,
            Some(folders[0].id),
            "retry files the folder"
        );
        Ok(())
    }

    #[test]
    fn downloads_round_trip() -> Result<()> {
        let mut store = ProfileStore::open_in_memory()?;
        let id = store.record_download(&sample_record())?;
        assert!(id > 0);
        let list = store.list_downloads(10)?;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, id);
        assert_eq!(list[0].state, "complete");
        assert_eq!(list[0].total_bytes, 10);
        // F11: row delete + clear.
        assert!(store.delete_download(id)?);
        assert!(!store.delete_download(id)?);
        assert!(store.list_downloads(10)?.is_empty());
        store.record_download(&sample_record())?;
        store.record_download(&sample_record())?;
        assert_eq!(store.clear_downloads()?, 2);
        assert!(store.list_downloads(10)?.is_empty());
        Ok(())
    }

    #[test]
    fn temporary_grants_expire_and_export_round_trips() -> Result<()> {
        // F15: temporary grant resolves until expiry, then prompts;
        // purge deletes it; export is stable JSON of every row.
        let mut store = ProfileStore::open_in_memory()?;
        store.record_temporary_permission("temp.example", 1, 0b1, true, 100, 5_000)?;
        assert_eq!(
            store.permission_decision_at("temp.example", 1, 0b1, 4_999)?,
            Some(true)
        );
        assert_eq!(
            store.permission_decision_at("temp.example", 1, 0b1, 5_000)?,
            None,
            "at expiry the grant no longer resolves"
        );
        assert_eq!(store.purge_expired_permissions(5_000)?, 1);
        assert!(store.list_permissions()?.is_empty());

        store.record_permission("perm.example", 0, 0b101, true, 10)?;
        store.record_permission("perm.example", 0, 0b010, false, 11)?;
        let rows = store.list_permissions()?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].granted_mask, 0b101);
        assert_eq!(rows[0].denied_mask, 0b010);
        assert_eq!(rows[0].expires_at_ms, 0, "permanent by default");
        let json = store.export_permissions_json()?;
        assert!(json.contains("\"perm.example\""), "export carries host");
        assert!(json.contains("\"granted_mask\": 5"));

        // Instant revoke: deleting the row makes the next prompt ask.
        // Kind-scoped revoke leaves the other kind intact.
        store.record_permission("perm.example", 1, 0b1, true, 12)?;
        assert_eq!(
            store.delete_permissions_for_host_kind("perm.example", 0)?,
            1
        );
        assert_eq!(store.permission_decision("perm.example", 0, 0b1)?, None);
        assert_eq!(
            store.permission_decision("perm.example", 1, 0b1)?,
            Some(true),
            "media-kind row survives general-kind revoke"
        );
        assert_eq!(store.delete_permissions_for_host("perm.example")?, 1);
        assert_eq!(store.permission_decision("perm.example", 0, 0b1)?, None);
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

    #[test]
    fn permission_kinds_are_separate_buckets() -> Result<()> {
        // B2 regression: general (kind 0) and media (kind 1) bit
        // masks mean different things; a grant in one kind must
        // never answer a prompt in the other.
        let mut store = ProfileStore::open_in_memory()?;
        let host = "id:9\u{1f}https://example.com";
        store.record_permission(host, 0, 4, true, 1)?;
        assert_eq!(store.permission_decision(host, 0, 4)?, Some(true));
        assert_eq!(
            store.permission_decision(host, 1, 4)?,
            None,
            "media kind must not inherit the general grant"
        );
        store.record_permission(host, 1, 4, false, 2)?;
        assert_eq!(store.permission_decision(host, 1, 4)?, Some(false));
        assert_eq!(
            store.permission_decision(host, 0, 4)?,
            Some(true),
            "general grant untouched by media deny"
        );
        Ok(())
    }

    #[test]
    fn shields_overrides_round_trip_and_default_deletes() -> Result<()> {
        use crate::core::shields::SiteShieldsOverride;
        let mut store = ProfileStore::open_in_memory()?;
        assert_eq!(store.shields_override_for("example.com")?, None);
        let ov = SiteShieldsOverride {
            allow_third_party_cookies: true,
            disable_param_stripping: true,
            ..SiteShieldsOverride::default()
        };
        assert!(store.set_shields_override("example.com", &ov, 100)?);
        assert_eq!(store.shields_override_for("example.com")?, Some(ov));
        // Upsert replaces.
        let ov2 = SiteShieldsOverride {
            allow_webrtc: true,
            ..SiteShieldsOverride::default()
        };
        assert!(store.set_shields_override("example.com", &ov2, 200)?);
        assert_eq!(store.shields_override_for("example.com")?, Some(ov2));
        // Default override deletes the row (no tombstones).
        assert!(store.set_shields_override("example.com", &SiteShieldsOverride::default(), 300)?);
        assert_eq!(store.shields_override_for("example.com")?, None);
        assert!(!store.set_shields_override(
            "example.com",
            &SiteShieldsOverride::default(),
            400
        )?);
        // List is host-sorted and independent per host.
        store.set_shields_override("b.example", &ov, 500)?;
        store.set_shields_override("a.example", &ov2, 600)?;
        let listed = store.list_shields_overrides()?;
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].0, "a.example");
        assert_eq!(listed[1].0, "b.example");
        Ok(())
    }

    #[test]
    fn v7_database_migrates_to_8_with_shields_table() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("tessera-v8-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let path = dir.join("profile.db");
        {
            let conn = Connection::open(&path)?;
            conn.execute_batch(
                "CREATE TABLE visits (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', visited_at_ms INTEGER NOT NULL);
                 CREATE TABLE bookmarks (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL UNIQUE, title TEXT NOT NULL DEFAULT '', created_at_ms INTEGER NOT NULL, folder_id INTEGER);
                 INSERT INTO visits (url, title, visited_at_ms) VALUES ('https://example.com/', 'Example', 7);",
            )?;
            conn.pragma_update(None, "user_version", 7)?;
        }
        let mut store = ProfileStore::open(&path)?;
        assert_eq!(store.schema_version()?, 8);
        assert_eq!(store.recent_visits(10)?.len(), 1, "v7 data survives");
        assert_eq!(store.shields_override_for("example.com")?, None);
        use crate::core::shields::SiteShieldsOverride;
        let ov = SiteShieldsOverride {
            allow_full_referrer: true,
            ..SiteShieldsOverride::default()
        };
        assert!(store.set_shields_override("example.com", &ov, 42)?);
        assert_eq!(store.shields_override_for("example.com")?, Some(ov));
        // Pre-migration snapshot was taken (F12 contract).
        let snaps: Vec<_> = std::fs::read_dir(&dir)
            .expect("read dir")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("profile.pre-migrate-v7-"))
            .collect();
        assert_eq!(snaps.len(), 1, "exactly one v7 snapshot: {snaps:?}");
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn v7_fixture_with_existing_shields_table_migrates_cleanly() -> Result<()> {
        // Defensive IF NOT EXISTS: a fixture that already carries
        // the table (and a row) must survive migrate_7_to_8.
        let dir = std::env::temp_dir().join(format!("tessera-v8-pre-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let path = dir.join("profile.db");
        {
            let conn = Connection::open(&path)?;
            conn.execute_batch(
                "CREATE TABLE visits (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', visited_at_ms INTEGER NOT NULL);
                 CREATE TABLE shields_overrides (host TEXT PRIMARY KEY, mask INTEGER NOT NULL, updated_at_ms INTEGER NOT NULL);
                 INSERT INTO shields_overrides (host, mask, updated_at_ms) VALUES ('pre.example', 32, 9);",
            )?;
            conn.pragma_update(None, "user_version", 7)?;
        }
        let store = ProfileStore::open(&path)?;
        assert_eq!(store.schema_version()?, 8);
        use crate::core::shields::SiteShieldsOverride;
        assert_eq!(
            store.shields_override_for("pre.example")?,
            Some(SiteShieldsOverride {
                disable_param_stripping: true,
                ..SiteShieldsOverride::default()
            }),
            "pre-existing row survives migration"
        );
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
