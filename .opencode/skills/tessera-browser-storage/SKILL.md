---
name: tessera-browser-storage
description: Tessera persistent storage conventions — shipped SQLite/rusqlite profile DB (schema v8), settings/session persistence, permissions, Shields overrides, downloads, credentials, and migration rules in prototype/tessera-browser. Use when implementing or touching persistence, history recording, session restore, bookmarks/download records, permissions, Shields overrides, vault storage, or storage migrations.
compatibility: OpenCode
---

# Tessera Browser Storage

Current reality: the profile DB shipped. `prototype/tessera-browser` uses
`rusqlite = { version = "0.38.0", features = ["bundled"] }` and persists to
`%APPDATA%\Tessera\profile.db` (SQLite WAL, `SCHEMA_VERSION = 8`). Settings
persist separately to `%APPDATA%\Tessera\settings.json` (schema v2, atomic
write). Do not describe rusqlite, SQLite, or the profile DB as planned or
missing.

## Source of truth

- Schema/migrations/tables: `prototype/tessera-browser/src/core/storage.rs`.
- Settings and Feature Registry: `src/core/settings.rs`.
- Session/Tab/Space model and blob format: `src/core/mod.rs`
  (`serialize_session` / `restore_session_policy`).
- Shields data/masks: `src/core/shields.rs`.
- Credentials: `src/core/vault.rs` (DPAPI-sealed; Hello gate in shell).
- Network inventory (closed endpoints): `src/core/network.rs`.

## Shipped schema (v8, summarized)

Profile DB tables include: `visits` (+FTS5 search), `bookmark_folders`,
`bookmarks`, `downloads`, `permissions`, `session`, `session_backup(s)`,
`archive`, `meta`, `credentials`, and `shields_overrides`
(`host`, `mask`, `updated_at_ms`). Session blobs are versioned JSON stored
in the DB; the current writer emits v3 blobs with stable Space `id`s and
the persisted `legacy_global` flag. Restore accepts v1–v3 and rejects blobs
over the size cap rather than partially restoring.

Key invariants:

- Stable Space IDs (`Space.id: u64`) key CEF contexts and future
  permission scoping; display names never key storage. Renaming a Space is
  free and must not orphan cookies, permissions, or session state.
- Exactly the legacy-global Space keeps the empty isolation key/global CEF
  context. Fresh-profile zero-workspace/default-area behavior is planned
  Slice B, not shipped yet—do not change restore semantics for current
  Studio/Research/Personal profiles.
- Private tabs write nothing persistent: no visits/bookmarks/downloads/
  permissions/Shields/session data, and they never sync a persistent Space
  CEF key.
- Per-Space permission-host scoping exists in core helpers
  (`permission_db_host`, `legacy_permission_db_host`,
  `migrate_permission_hosts_to_ids`) but is **not yet wired** into every
  GPUI/CEF production path. Do not claim permission separation until the
  wiring lands (Slice F3).

## Existing patterns to reuse

- **Settings:** tolerant load (missing fields → defaults; corrupt file →
  defaults + notice, never panic), atomic save via temp file + rename,
  schema migration, sanitization, and a single writer/logging path. New
  stores mirror this shape.
- **Profile DB:** WAL, `PRAGMA foreign_keys=ON` where the store enables it,
  backup-before-migrate, `user_version` migrations as ordered append-only
  steps, `quick_check`/quarantine fallback for corrupt DBs, checkpoint on
  open/close paths, and migration tests per version (including the v7→v8
  Shields migration).
- **Session save:** debounced (~500 ms) after mutations, flushed on clean
  shutdown before CEF shutdown; rotated backups plus a crash marker
  (`clean_exit`) support recovery. Restore keeps web tab URLs/titles but
  discards non-active browsers until activation (ActiveOnly policy).

## Threading and error rules

- The DB connection is owned by the shell side on the main/UI thread only.
  CEF callbacks never touch SQLite; they post data through `SharedState`/
  waker like every other engine event.
- Failing DB (locked/corrupt/missing dir) ⇒ fall back to in-memory +
  toast/notice. Never panic, never block the frame loop on writes
  (coalesce/debounce), and never swallow save errors silently.
- Bookmark/history/download URLs and filenames come from pages: store as
  text, always bind with `params!`, never interpolate into SQL. Sanitize
  download filenames at the download-handler boundary.
- Clear-data operations are explicit user actions scoped as documented.
  `ClearSiteDataTask` still has legacy hardcoded Space names and no GPUI
  production caller—fix id-keying there before claiming complete
  per-Space clearing.

## Rules for any storage change

- Append-only migrations only; bump `SCHEMA_VERSION` and add upgrade tests
  from every prior version that matters. Never edit an already-shipped
  migration in place.
- Tests use temp dirs/temp DBs only—never the real `%APPDATA%` profile.
  Include corrupt-file fallback and round-trip tests mirroring the
  settings/storage suites.
- If a persisted struct changes, keep serde tolerant (`#[serde(default)]`,
  no `deny_unknown_fields` on session/settings blobs) and prove old blobs
  still restore.
- Update `CONTEXT.md` and this skill in the same change whenever shipped
  schema, paths, or session semantics change.
