---
name: tessera-browser-storage
description: Tessera persistent storage conventions — SQLite/rusqlite design for session, history, bookmarks, downloads and permissions (roadmap M2+), plus the existing JSON settings pattern to reuse. Use when implementing or touching persistence, history recording, session restore, bookmarks, downloads records, or storage migrations in prototype/tessera-browser. Note: rusqlite is planned, not yet a dependency.
compatibility: OpenCode
---

# Tessera Browser Storage

Status honesty first: **as of 2026-12-18 there is no database in the crate.**
`Cargo.toml` has `serde`/`serde_json`/`directories` only; the only persisted
state is `settings.json` (schema v2). Tabs/Spaces/history stacks are
in-memory (`src/core/mod.rs` `Session`/`Tab`/`Space`, no serde derives).
This skill encodes the *planned* design (roadmap M2 in
`C:\Users\Me\.opencode\plan\tessera-next-phases-roadmap.md`) and the patterns
to follow when implementing it. Update this skill in the same change that
lands M2, replacing "planned" language with what actually shipped.

## Existing pattern (settings — reuse its shape)

`src/core/settings.rs` is the template: tolerant load (missing fields →
defaults, corrupt file → defaults + notice, never panic), atomic save via
temp file + rename (`fs::write` tmp then `fs::rename`, lines ~179-186),
path from `directories` project dirs (`%APPDATA%\Tessera\`). New stores
mirror this: load-tolerant, atomic, notice-via-toast on failure, tests with
temp dirs (existing settings tests remove their dirs — copy that).

## Planned SQLite design (M2)

- Dependency: `rusqlite` with `bundled` feature (user decision 2026-12-18;
  no system-SQLite assumption on Windows build machines). API patterns:
  see the installed `rusqlite-guide` skill (connection, `params!`, CRUD,
  transactions, migrations). This skill adds Tessera's schema and rules.
- Location: beside settings — `%APPDATA%\Tessera\tessera.db` via the same
  `platform::settings_path` parent resolution (don't invent a second root).
- Mode: WAL, `PRAGMA foreign_keys=ON`, single `Connection` owned by the
  shell on the **main/winit thread only**. CEF callbacks never touch the DB;
  they post data through `SharedState`/waker like everything else.
- Schema versioning: `PRAGMA user_version`; migrations as ordered,
  append-only SQL steps; unit-test upgrade from v0 and from each prior
  version with fixture DBs.
- Tables (v1):
  - `visits(url, title, visited_at)` — history; recorded at the sync commit
    point (`sync_active_view` non-pending URL/title landing in
    `sync_active_tab_from_engine`), canonical-URL dedup already handled by
    session sync (MISTAKES 38); reloads and redirect hops collapsed by the
    same rules — do not record in `on_address_change`.
  - `bookmarks(id, url, title, folder, position, created_at)` — v1 folders
    are a nullable text column, not a normalized tree.
  - `session_state(id=1, payload_json, updated_at)` — whole-session blob
    (spaces, tabs incl. per-tab `history: Vec<String>` + index, active
    space/tab). Blob-in-SQLite (not normalized tables) keeps restore simple
    and matches the in-memory structs; revisit only with measured need.
  - `downloads(id, url, filename, path, state, bytes_total, bytes_done,
    created_at)` — written by the M1 download handler policy, UI in M4.
  - `permissions(origin, kind, decision)` — M6; kind ∈ camera/microphone/
    location/notifications (extend by enum, never free text from pages).
  - `zoom_sites(origin, level)` — M5; keyed by scheme+host(+port).
- Session save triggers: debounced ~500ms after any session mutation
  (tab open/close/switch, navigation commit, reorder), plus flush on clean
  shutdown. Crash flag: `clean_exit` row/flag set 0 at startup, 1 at clean
  shutdown; previous-run 0 ⇒ restore + "recovered session" notice.
- Restore semantics: web tabs restore *discarded* (title/URL/history shown,
  no CEF browser until activated — reconcile's create-on-active path
  already keyed by tab_id); internal tabs restore as-is. `engine_name`
  (`&'static str` on `Tab`) must go before serde derives land — store as
  skipped/owned string, decide in the M2 implementation and record here.

## Rules for any storage change

- Failing DB (locked/corrupt/missing dir) ⇒ fall back to in-memory +
  toast notice (`SaveState::Error` pattern in settings UI). Never panic,
  never block the frame loop on writes (coalesce; writes are tiny).
- Bookmark/history URLs come from pages: store as text, never execute SQL
  with them interpolated — always `params!`. Filenames from downloads are
  untrusted input (sanitize at the M1 handler boundary, not here).
- Clear-data operations are explicit user actions with ranges (M4); no
  silent retention/expiry policies invented here.
- Tests: temp-dir DBs only (never the real `%APPDATA%` profile in tests);
  migration tests per version; corrupt-file fallback test mirroring
  settings' corrupt-JSON test.
