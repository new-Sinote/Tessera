# 13 - Data Model and Storage

**Status:** Target data architecture. Phase 2 prototype persists only settings JSON. No database, credentials, sync, or extension storage exists yet.
**Evidence basis:** [Rust stack research](research/RUST_STACK_AND_WINDOWS_RESEARCH.md), [Privacy research](research/PRIVACY_SECURITY_RESEARCH.md), [Performance research](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md), [Extension research](research/EXTENSION_COMPATIBILITY_RESEARCH.md).

## Principles

1. **Local-first, user-owned.** Everything works offline; no account required. Data can be exported in open formats at any time.
2. **Separate UI state from persistence.** `tessera-core` holds in-memory state; a storage service on worker threads handles SQLite/JSON I/O; UI never blocks on disk.
3. **Crash-safe.** WAL mode, transactions, atomic file writes (write temp + rename), schema versioning/migrations, corruption fallback with backups.
4. **Privacy of stored data.** Don't store what we don't need; document retention; never log URLs/passwords; secrets get OS-level protection.
5. **Profiles isolate everything.** Each profile has its own settings, databases, caches, cookies, storage, extensions, and permissions; private windows use an ephemeral profile.
6. **Sync is optional and never plaintext.** No sync in early releases; when added, E2EE with audited design and self-hostable service.

## Per-user directory layout (target)

Use `directories` crate for OS-appropriate paths. Windows:

```text
%APPDATA%\Tessera\                    (roaming, user data)
  profiles\
    default\
      settings.toml                   (versioned user settings)
      profile.db                      (SQLite: history, bookmarks, spaces, sessions, downloads, permissions...)
      favicons.db                     (bounded favicon/icon cache; or table in profile.db)
      extensions\                     (installed extension packages + metadata, later)
      themes\                         (user themes/custom CSS, later)
      backups\                        (rotating DB/settings backups)
%LOCALAPPDATA%\Tessera\               (local, machine-specific, can be large)
  profiles\
    default\
      cache\                          (HTTP cache, code cache, GPU shader cache via Servo)
      crash\                          (local crash markers/dumps)
  updates\                            (staged installers, verified)
%PROGRAMDATA%\Tessera\                (optional machine-wide, later)
```

Notes: passwords/keys should live in OS-protected storage (DPAPI/Credential Manager) rather than plaintext in profile data; if a vault file is used, it is encrypted with an OS-protected key. Exact split between APPDATA and LOCALAPPDATA to be confirmed in Stage 2; never write to Program Files at runtime. **[Recommendation]**

## Storage engine choice

| Option | Pros | Cons | Status |
|---|---|---|---|
| **SQLite via `rusqlite` 0.44.0 + `rusqlite_migration` 2.9.0** | Mature, WAL concurrency, SQL querying for history/bookmarks/search, easy import/export, well-understood backups, small dependency (bundled SQLite) | C library compiled in; must keep on worker thread; careful with bundled version updates | **Recommended default** |
| `redb` 5.0.1 | Pure Rust, simple embedded KV | No SQL/query planner; more manual indexing for search; less operational familiarity | Fallback if pure-Rust build matters |
| `sqlx` 0.9.1 | Async SQLite | Heavier; async API complexity without clear benefit on one worker thread | Not chosen |
| JSON files only | Simple | Corruption-prone, poor querying/scaling for history/sessions | Settings only |

**[Versions verified 2026-12-17; recommendation from Rust stack research]**

**Concurrency:** one dedicated storage worker (or small pool) owns write connections; UI sends commands via channel and receives domain events; reads for UI use short transactions on a reader connection, never on the UI thread. WAL mode; `busy_timeout`; periodic `PRAGMA optimize`; integrity check at startup (quick_check) with backup fallback. **[Recommendation]**

## Schema (initial draft)

```sql
-- meta
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
-- schema_version stored here; migrations applied transactionally

-- Spaces & tabs (session state)
CREATE TABLE spaces (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  color TEXT NOT NULL,
  icon TEXT,
  position INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE TABLE tabs (
  id INTEGER PRIMARY KEY,
  space_id INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  url TEXT NOT NULL,
  title TEXT NOT NULL DEFAULT '',
  favicon_key TEXT,
  pinned INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  last_active_at INTEGER NOT NULL,
  -- restore hints; actual runtime state lives in memory / engine
  restore_url TEXT,                 -- URL to reload if discarded at next start
  scroll_x INTEGER,
  scroll_y INTEGER
);
CREATE TABLE tab_history_entries (   -- per-tab back/forward stack (session)
  tab_id INTEGER NOT NULL REFERENCES tabs(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  url TEXT NOT NULL,
  title TEXT NOT NULL DEFAULT '',
  visited_at INTEGER NOT NULL,
  PRIMARY KEY (tab_id, position)
);

-- History (global per profile)
CREATE TABLE history_visits (
  id INTEGER PRIMARY KEY,
  url TEXT NOT NULL,
  title TEXT NOT NULL DEFAULT '',
  visit_time INTEGER NOT NULL,
  transition TEXT,                  -- typed, link, redirect, reload...
  origin TEXT
);
CREATE INDEX idx_history_time ON history_visits(visit_time DESC);
CREATE INDEX idx_history_url ON history_visits(url);
-- optional FTS5 virtual table for title/url search

-- Bookmarks
CREATE TABLE bookmark_folders (
  id INTEGER PRIMARY KEY,
  parent_id INTEGER REFERENCES bookmark_folders(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  position INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE bookmarks (
  id INTEGER PRIMARY KEY,
  folder_id INTEGER REFERENCES bookmark_folders(id) ON DELETE SET NULL,
  url TEXT NOT NULL,
  title TEXT NOT NULL,
  position INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

-- Downloads
CREATE TABLE downloads (
  id INTEGER PRIMARY KEY,
  url TEXT NOT NULL,
  final_url TEXT,
  file_path TEXT,
  file_name TEXT NOT NULL,
  mime_type TEXT,
  total_bytes INTEGER,
  received_bytes INTEGER NOT NULL DEFAULT 0,
  state TEXT NOT NULL,              -- queued, active, paused, completed, cancelled, failed, blocked
  danger_verdict TEXT,              -- safe, suspicious, dangerous, unknown
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  error TEXT
);

-- Permissions
CREATE TABLE permission_grants (
  id INTEGER PRIMARY KEY,
  origin TEXT NOT NULL,
  permission TEXT NOT NULL,         -- camera, microphone, geolocation, notifications...
  decision TEXT NOT NULL,           -- allow, block
  expires_at INTEGER,               -- NULL = persistent
  created_at INTEGER NOT NULL,
  UNIQUE(origin, permission)
);

-- Content blocking (per-site overrides; lists live as files/cache)
CREATE TABLE site_exceptions (
  origin TEXT PRIMARY KEY,
  adblock_enabled INTEGER NOT NULL DEFAULT 1,
  cookies_mode TEXT,                -- default, allow_third_party, block_all...
  https_first_mode TEXT,            -- default, off, only_https
  fingerprinting_mode TEXT,         -- default, off
  updated_at INTEGER NOT NULL
);

-- Extensions (later)
CREATE TABLE extensions (
  id TEXT PRIMARY KEY,              -- extension ID
  version TEXT NOT NULL,
  manifest_version INTEGER NOT NULL,
  name TEXT NOT NULL,
  path TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 0,
  permissions_json TEXT NOT NULL,
  granted_permissions_json TEXT NOT NULL,
  install_time INTEGER NOT NULL,
  update_time INTEGER NOT NULL,
  pinned_to_toolbar INTEGER NOT NULL DEFAULT 0
);

-- Closed tabs (for reopen closed tab), recent searches, etc. later.
```

Final schema will evolve; every change requires a migration and tests. Sensitive values (session cookies, passwords) are **not** stored in these plain tables. **[Draft/recommendation]**

## Sessions and restore

- **Session snapshot:** open windows, spaces, tabs (URLs, titles, pinned state, space positions), active tab/space, window bounds/monitor. Saved periodically (debounced, e.g., after navigation/tab changes) and on clean shutdown; atomic replace. **[Recommendation]**
- **Restore policy:** after crash or update, restore all tabs as **discarded** (URL + title) and only load the active tab, unless user chooses "restore all now". This gives fast startup and low memory while preserving the session. **[Recommendation]**
- **Corruption handling:** validate snapshot/schema; fall back to previous backup; never crash-loop. Keep last N snapshots. **[Requirement]**
- **Tab restore quality:** engine-dependent serialization of scroll/forms; not promised until proven (see [Memory and Performance](06_MEMORY_AND_PERFORMANCE.md)). **[Open]**

## Settings

- Prototype (schema version 2, Pure Black edition): `%APPDATA%\Tessera\settings.json` stores `schema_version`, `appearance` (`density`, `reduce_motion`), `performance` (`memory_saver`, `protect_activity`, `never_sleep_pinned`) and `privacy` (four policy toggles). Atomic write via temp file + rename; missing fields/sections default; invalid values or legacy `appearance.theme`/`appearance.accent` keys are ignored; `protect_activity` is forced true and `schema_version` forced to 2 on load. **[Implemented in prototype]**
- Target: `settings.toml` with typed serde structs, validation/clamping, per-section reset, export/import, migrations keyed by schema version. Settings changes are persisted via storage worker; UI state updates optimistically. **[Recommendation]**
- Secrets excluded from settings files. Managed/policy overrides later in a separate read-only layer. **[Policy]**

## Credentials and secrets (later)

- **Password vault:** encrypted record store; key wrapped by Windows DPAPI per user (or Credential Manager); optional Windows Hello re-auth for reveal/copy/export. Records bind to origin (scheme + registrable domain); no autofill into cross-origin frames without user action. Use vetted crates (`argon2`, `chacha20poly1305`, `zeroize` from research) only after threat-model review; do not roll custom crypto. **[Recommendation]**
- **Update (2026-12-20, R6 shipped — supersedes the binding above):** the vault binds records to the **exact origin** (scheme + host + non-default port, `core::vault::origin_of`), not the registrable domain; subdomains never match. See `17_CREDENTIAL_VAULT_THREAT_MODEL.md`. Status at `b655686`: DPAPI sealing + Hello gate + HTTP-auth fill implemented; in-page form autofill UI and capture-on-submit are not yet wired. **[Implemented, partial]**
- **Passkeys/WebAuthn credentials:** prefer platform authenticator/Windows Hello and roaming security keys; any browser-held credential material goes through reviewed platform APIs. **[Open]**
- **Cookies:** managed by Servo's cookie store; if persistent cookie encryption is needed, bind to OS protection. **[Open]**
- **Tokens for optional sync/update services:** stored in OS credential storage, never in logs or plain settings. **[Policy]**

## Sync (optional, later)

No sync in early releases. When considered:

- **Scope:** bookmarks, settings, maybe passwords (separately), not full history by default; explicit per-data-type opt-in.
- **Architecture:** client-side E2EE; server stores ciphertext only; self-hostable reference server; key derived from user passphrase (Argon2id) or device pairing; recovery design documented; independent security audit before marketing.
- **Threat model:** server compromise, malicious server, account takeover, device loss; no plaintext telemetry.
- **No account requirement for core browser.** **[Recommendation/Open]**

## Import and export (portability promise)

- Import from Chrome/Edge/Brave/Firefox/Vivaldi/Opera and generic HTML: bookmarks, history, passwords (CSV), maybe settings; read-only access to source profiles, clear explanation of what is imported; skip locked/encrypted sources with instructions. Light Browser advertises similar import; portability is table stakes. **[Recommendation; Light research]**
- Export: bookmarks HTML/JSON, history JSON, passwords CSV (explicit warning), settings/theme JSON, sessions. All local; no upload. **[Requirement]**
- Schema mapping tests with fixture profile files. **[Testing requirement]**

## Retention, privacy, and deletion

- **History:** keep until user clears or configures retention; "never remember this site" list.
- **Downloads list:** user-clearable; files live where the user saved them; clear entry action leaves/deletes file only with explicit prompt.
- **Caches:** bounded by disk limits; clearing browsing data removes cache/cookies/history per selection.
- **Crash data:** local only; opt-in upload; auto-delete after configured period.
- **Logs:** rolling, size-bounded, no URLs/credentials by default; user-visible location.
- **Delete profile:** removes profile directory and OS-stored secrets after confirmation; unrecoverable warning. **[Requirement]**

## Prototype status

- Stores settings in `%APPDATA%\Tessera\settings.json` (schema version 2, pretty JSON, atomic temp-file + rename write; invalid file falls back to defaults with a toast). **[Implemented]**
- No SQLite database, no tabs/session persistence, no history/bookmarks/downloads/passwords storage, no sync. Initially seeded spaces/tabs are recreated each launch. **[Honest scope]**
