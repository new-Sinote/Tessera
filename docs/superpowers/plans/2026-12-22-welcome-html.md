# Welcome HTML (CEF Scheme) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Serve the HTML welcome wizard from `tessera://welcome` in a dedicated CEF browser beside the live GPUI sidebar, with an origin-locked action bridge, real-time live preview of chrome changes, working Essentials pinning with favicons, and a preview-first browser importer.

**Architecture:** Engine registers a `tessera` scheme whose handler serves the wizard HTML, subset fonts, and favicon bytes, and accepts same-origin action requests from the welcome frame only. The GPUI shell owns welcome state: it snapshots settings, applies preview candidates in memory (never persisted), persists only on completion through the sealed writer, and restores the snapshot on skip. A dedicated welcome browser (not a session tab) keeps session, history, and navigation ownership untouched.

**Tech Stack:** Rust (edition 2021), CEF 158.1.1 pinned (`cef = "=158.1.1"`), GPUI Kit shell, rusqlite (existing), DPAPI vault (existing), vanilla HTML/CSS/JS wizard asset.

**Spec:** `docs/superpowers/specs/2026-12-22-welcome-html-design.md`

## Global Constraints

- No new Cargo crates (`--offline` lockfile unchanged); dev-time font subsetting script only.
- `#![deny(unsafe_code)]` in the GPUI crate; any `unsafe` only in `engine/cef*` with `// SAFETY:` comments.
- No runtime `unwrap`/`expect` outside tests; no weakened or deleted tests.
- `engine::cef::preflight()` before any CEF API in every process; UI-thread affinity via posted tasks + `SharedState` + `UiWaker`; child HWNDs `SW_SHOWNOACTIVATE`/`SW_HIDE` only.
- Every persisted settings change flows through `SettingsStore::apply_and_persist` (sealed single writer). Live preview is memory-only by design.
- Honesty: unimplemented or blocked capability is labelled in UI copy (import categories, cookies/passwords where blocked); no fabricated counts or claims.
- Never touch a real user profile in tests: isolated temp `LOCALAPPDATA`/`APPDATA` only.
- Gate after every task: `cargo fmt --check`, `cargo clippy --offline --all-targets -- -D warnings`, `cargo test --offline`, `cargo build --offline --release` in each affected crate.

## Review Focus

- A regular website navigates or fetches `tessera://welcome` / `/action/...` — expect cancellation at every layer; a site must never trigger a welcome action.
- Import snapshot while the source browser is running (locked/WAL DBs) — expect a clean copy-based read or an honest "unavailable" label, never a hang or a half-read database.
- `complete` persist IO failure (disk error) — expect the welcome to stay open with the GPUI toast, settings on disk unchanged, no partial apply.
- Welcome CEF load failure or corrupt settings file — expect GPUI fallback (load failure) or no welcome at all (corrupt), never a blank pane.
- Custom Essential host containing quotes/unicode/overlong input reaching the host-to-page `execute_javascript` push — expect validation rejection before any pin, fetch, or script interpolation.

---

### Task 1: Scheme spike — serve static wizard at `tessera://welcome`

**Files:**
- Create: `prototype/tessera-browser/src/engine/cef/scheme.rs`
- Create: `prototype/tessera-browser/assets/welcome.html` (copy of `docs/prototype/tessera-welcome-redesign.html`, demo-only bridge comments stripped)
- Create: `prototype/tessera-browser/assets/favicons/` (the six starter favicon files currently in `docs/prototype/fonts/favicon-*`)
- Modify: `prototype/tessera-browser/src/engine/cef.rs` (factory registration, `BrowserSettings.background_color`)
- Modify: `prototype/tessera-browser/src/engine/cef/request.rs` (`browse_scheme_allowed` exception + frame gate)

**Interfaces:**
- Produces: `pub(super) fn route_for_path(path: &str) -> SchemeRoute` with `SchemeRoute::{Index, Font(String), Favicon(String), Action{event: String, query: String}, NotFound}` in `scheme.rs`.
- Produces: `Engine::create_welcome_browser(...)` / `destroy_welcome_browser()` signatures used by Task 4 (stub returning a not-yet-wired browser is acceptable here only if Task 4 completes it).

- [ ] **Step 1: Write failing route tests** — table test in `scheme.rs`: `/` → Index; `/fonts/SF-Pro-Text-Regular.woff2` → Font; `/favicon/github.com` → Favicon; `/action/preview_preset?preset=calm` → Action; `/../settings` and `/fonts/evil` → NotFound.
- [ ] **Step 2: Run** `cargo test --offline --manifest-path prototype\tessera-browser\Cargo.toml scheme_route` — Expected: FAIL (function undefined).
- [ ] **Step 3: Verify pinned-cef binding shapes** in the local cargo registry sources for cef 158.1.1: custom-scheme registration callback, `register_scheme_handler_factory`, `BrowserSettings.background_color`, resource-handler traits. Record actual signatures in code comments.
- [ ] **Step 4: Implement** `scheme.rs` routing + handler structs via existing `wrap_*_handler!` macros; register scheme/factory in `cef.rs` after `preflight()`; allowlist exception: exact `tessera://welcome` main-frame only from a browser flagged welcome (engine state flag set at creation).
- [ ] **Step 5: Run** the route tests + full browser-crate test suite — Expected: PASS, no regressions.
- [ ] **Step 6: Live check** — isolated temp profile, launch bundle, navigate a scratch tab to `tessera://welcome`, screenshot matches mockup, clean exit 0, no orphan Tessera/CEF processes.
- [ ] **Step 7: Commit** `git add prototype/tessera-browser/src/engine/cef/scheme.rs prototype/tessera-browser/src/engine/cef.rs prototype/tessera-browser/src/engine/cef/request.rs prototype/tessera-browser/assets; git commit -m "feat(engine): serve welcome wizard from tessera scheme (spike)"`

### Task 2: Action bridge — validation, queue, shell drain

**Files:**
- Create: `prototype/tessera-browser/src/core/welcome_action.rs`
- Modify: `prototype/tessera-browser/src/engine/cef/scheme.rs` (action route enqueues)
- Modify: `prototype/tessera-browser/src/engine/cef_state.rs` (queue field)
- Modify: `prototype/tessera-gpui/src/shell/mod.rs` (drain on engine wake)

**Interfaces:**
- Produces: `pub enum WelcomeAction { SelectBrowser(String), PreviewPreset(String), PreviewOrigin(String), PreviewCustom{ density: String, saver: String }, ToggleEssential(Vec<String>), AddEssential(String), Complete, OpenNewTab, Skip, ResetPreview }`
- Produces: `pub fn parse_welcome_action(event: &str, query: &str) -> Result<WelcomeAction, String>` and `pub fn welcome_action_allowed(frame_url: &str, browser_is_welcome: bool) -> bool` (pure, in core).

- [ ] **Step 1: Write failing tests** — valid: `preview_preset?preset=calm`; invalid: unknown event, `preset=../../x`, overlong host, `add_essential` host with quotes/unicode/uppercase scheme; frame gate: `https://example.com` frame → false, `tessera://welcome` + welcome browser → true, welcome URL + non-welcome browser → false.
- [ ] **Step 2: Run** core welcome_action tests — Expected: FAIL (module undefined).
- [ ] **Step 3: Implement** `welcome_action.rs` (enum, parser, validator, caps: query ≤ 512 bytes, host regex `^[a-z0-9.-]+\.[a-z]{2,}$` after normalization).
- [ ] **Step 4: Wire queue** — scheme handler calls parser, pushes to `SharedState.welcome_actions: VecDeque<WelcomeAction>`, drops guard, wakes via `UiWaker`. Shell drains in `on_engine_wake` path; each action currently only `show_toast` with its debug label (Task 3 replaces effects).
- [ ] **Step 5: Run** validator tests + GPUI tests — Expected: PASS.
- [ ] **Step 6: Live check** — isolated profile, click Calm in wizard, toast appears beside page, no console errors.
- [ ] **Step 7: Commit** `git commit -m "feat(welcome): origin-locked action bridge with validation"`

### Task 3: Live preview — snapshot, candidate, restore, persist-on-complete

**Files:**
- Modify: `prototype/tessera-browser/src/core/settings.rs` (add `preview_settings` helper)
- Modify: `prototype/tessera-gpui/src/shell/welcome.rs` (preview state + handlers; GPUI welcome becomes fallback only)
- Modify: `prototype/tessera-gpui/src/shell/mod.rs` (snapshot at open, drain routing, abandon path)

**Interfaces:**
- Consumes: `WelcomeAction` (Task 2), `welcome_preset_settings` / `welcome_origin_settings` (existing).
- Produces: `pub fn preview_settings(snapshot: &Settings, choice: PreviewChoice) -> Settings` in core, where `PreviewChoice::{Preset(FeaturePreset), Origin(BrowserOrigin), Custom{density: Density, saver: MemorySaverMode}}`; result has `welcome_completed == snapshot.welcome_completed`.
- Produces (shell): `WelcomePreview { snapshot: Settings, created_tab_ids: Vec<u64> }` stored on `BrowserShell` while welcome is open.

- [ ] **Step 1: Write failing tests** — core: preview preset changes density/flags but user-owned fields (language, ui_zoom, retention) equal snapshot and `welcome_completed` unchanged; GPUI: preview Calm changes `shell.settings` in memory while a temp settings file on disk is byte-identical; abandon restores snapshot equality; complete persists and sets `welcome_completed`; complete against a read-only temp settings file leaves the welcome open with settings unchanged (persist-failure path).
- [ ] **Step 2: Run** the new tests — Expected: FAIL.
- [ ] **Step 3: Implement** `preview_settings` (delegate to existing welcome helpers for Preset/Origin, direct field writes for Custom, strip the completion flag) and shell handlers: preview = assign + `sanitize()` + `sync_engine_privacy_switches()`; complete = existing `apply_welcome_choice` persist path reused with the final candidate; skip = restore snapshot + sync switches.
- [ ] **Step 4: Remove page-side Esc** from the shipped `assets/welcome.html` copy (shell owns Esc via existing priority); page Skip button sends `skip` action.
- [ ] **Step 5: Run** core + GPUI tests — Expected: PASS.
- [ ] **Step 6: Live check** — isolated profile: click Calm → real sidebar rows compact instantly; click Balanced → comfortable again; Skip → density restored; reopen (Settings → Re-run Welcome) → Everything → Finish → relaunch keeps choices.
- [ ] **Step 7: Commit** `git commit -m "feat(welcome): live preview with persist-on-complete"`

### Task 4: Dedicated welcome browser lifecycle + first-run wiring

**Files:**
- Modify: `prototype/tessera-browser/src/engine/cef.rs` (+ `engine/cef/` browser creation/close paths)
- Modify: `prototype/tessera-browser/src/engine/mod.rs` (facade: `show_welcome_browser`, `hide_welcome_browser`, `destroy_welcome_browser`, `is_welcome_browser(browser_id)`)
- Modify: `prototype/tessera-gpui/src/shell/mod.rs` (first-run creates welcome browser before initial reconcile; pane spec while open; shutdown inclusion)
- Modify: `prototype/tessera-gpui/src/shell/pages.rs` (welcome browser pane replaces GPUI overlay when engine welcome is active)

**Interfaces:**
- Consumes: Task 1 factory + background colour; Task 3 preview state.
- Produces: reconcile behaviour — while welcome is open, engine shows exactly the welcome browser in the measured page rect and hides all tab browsers (kept alive); on dismiss, welcome browser destroyed via close task, tab panes restored.

- [ ] **Step 1: Write failing tests** — GPUI: first-run predicate true → `shell.welcome_han` state present before `create_engine` equivalent (assert welcome browser requested exactly once); load-failure wake → fallback flag set and GPUI welcome shown.
- [ ] **Step 2: Run** new tests — Expected: FAIL.
- [ ] **Step 3: Implement** creation/positioning/reuse of measured-rect plumbing from real panes; include welcome browser in the shutdown close list (flush DB/session first, close tasks, then GPUI teardown, then `cef::shutdown()` — existing order unchanged).
- [ ] **Step 4: Run** GPUI + browser tests — Expected: PASS.
- [ ] **Step 5: Live check** — fresh isolated profile: wizard is the first paint beside the real sidebar (screenshot), no white flash frame, Skip restores the starter tab, clean exit 0 with zero leftover processes; repeat with corrupt settings file (no welcome, notice toast).
- [ ] **Step 6: Commit** `git commit -m "feat(welcome): dedicated browser as the first-run page"`

### Task 5: Essentials pinning + favicon serving

**Files:**
- Modify: `prototype/tessera-gpui/src/shell/welcome.rs` (pin/unpin handling, created-tab tracking)
- Modify: `prototype/tessera-browser/src/engine/cef/scheme.rs` (`/favicon/<host>` route)
- Modify: `prototype/tessera-browser/src/core/mod.rs` (session pinned-tab helpers if missing)

**Interfaces:**
- Consumes: `WelcomeAction::ToggleEssential/AddEssential` (Task 2), preview state `created_tab_ids` (Task 3).
- Produces: favicon cache `HashMap<String, Vec<u8>>` in `SharedState`; scheme route serves bundled starters from `assets/favicons/`, then cache, else 404.

- [ ] **Step 1: Write failing tests** — starter host serves bundled bytes (route pure fn); unknown host 404; toggle on creates exactly one pinned session tab and records its id; toggle off removes it; abandon removes all `created_tab_ids` and leaves pre-existing pins untouched.
- [ ] **Step 2: Run** new tests — Expected: FAIL.
- [ ] **Step 3: Implement** pin/unpin via existing session helpers; on add, request favicon through the existing CEF `download_image` path on the welcome context; on arrival cache bytes and `execute_javascript` the page callback `window.__tesseraFavicon?.(host)` (welcome browser only).
- [ ] **Step 4: Run** tests — Expected: PASS.
- [ ] **Step 5: Live check** — add `news.ycombinator.com`: tile appears checked in the real sidebar Essentials, its favicon appears in the tile after fetch; Skip removes it.
- [ ] **Step 6: Commit** `git commit -m "feat(welcome): live Essentials pinning with served favicons"`

### Task 6: Importer core — snapshot readers for bookmarks + history

**Files:**
- Create: `prototype/tessera-browser/src/platform/browser_import.rs`
- Modify: `prototype/tessera-browser/src/platform/browser_detect.rs` (expose per-browser profile dir + kind for detected entries)
- Modify: `prototype/tessera-browser/src/core/mod.rs` (import model types if needed)

**Interfaces:**
- Produces: `pub struct ImportPreview { source: DetectedBrowser/for-origin, bookmarks: Vec<ImportBookmark>, history_count: usize, history_sample: Vec<String>, cookies: ImportAvailability, passwords: ImportAvailability }`
- Produces: `pub fn build_import_preview(source: &BrowserProfileSource, temp_root: &Path) -> Result<ImportPreview, ImportError>` where `BrowserProfileSource` carries the existence-checked profile dir from `browser_detect`.
- Produces: `pub enum ImportAvailability { Available(usize), Blocked(&'static str), Unavailable }`

- [ ] **Step 1: Write failing tests with fixtures** — Chromium `Bookmarks` JSON fixture (folders + URLs) parses to flat entries; Chromium `History` SQLite fixture built in temp (rusqlite) returns newest-first rows and respects a retention cutoff; Firefox `places.sqlite` fixture returns bookmarks + history; missing files → `Unavailable`, never panic.
- [ ] **Step 2: Run** importer tests — Expected: FAIL (module undefined).
- [ ] **Step 3: Implement** snapshot copy (Bookmarks/places/History files → temp copies), parsers as pure functions over copied bytes/paths, availability defaults (`Blocked` for Chromium cookies/passwords pending Task 7 spike).
- [ ] **Step 4: Run** importer tests — Expected: PASS. Verify temp copies are deleted after preview build returns.
- [ ] **Step 5: Commit** `git commit -m "feat(import): bookmark and history snapshot parsers with preview model"`

### Task 7: Importer apply — cookies/passwords spike, then apply targets

**Files:**
- Modify: `prototype/tessera-browser/src/platform/browser_import.rs`
- Modify: `prototype/tessera-browser/src/core/storage.rs` (bookmark/history insert paths if missing)
- Modify: `prototype/tessera-browser/src/engine/mod.rs` (cookie import entry point if spike succeeds)

**Interfaces:**
- Consumes: `ImportPreview` (Task 6).
- Produces: `pub fn apply_import(profile: &mut ProfileStore, preview: &ImportPreview, choices: &ImportChoices) -> Result<ImportReport, ImportError>`; `ImportReport` lists applied/skipped counts per category with reasons.

- [ ] **Step 1: Spike (timeboxed)** — on a fixture Chromium v20 cookie DB + a throwaway DPAPI blob, test whether user-context decryption works without elevation. Record outcome in code comments and this plan: success → implement cookies/passwords apply; failure → `Blocked("app-bound encryption")` labels stay. Passwords additionally require the existing vault-unlock/Hello gate; no gate pass, no password import.
- [ ] **Step 2: Write failing apply tests** — bookmarks land in profile store once (re-apply dedupes by URL), history respects retention, blocked categories report skipped-with-reason and write nothing.
- [ ] **Step 3: Run** apply tests — Expected: FAIL for unimplemented apply paths.
- [ ] **Step 4: Implement** apply per spike outcome; cookies (only if spike passes) go through the CEF cookie manager for the default Space context.
- [ ] **Step 5: Run** importer + storage tests — Expected: PASS.
- [ ] **Step 6: Commit** `git commit -m "feat(import): apply bookmarks/history with honest blocked labels"`

### Task 8: Import preview/confirm wiring (shell + shipped HTML)

**Files:**
- Modify: `prototype/tessera-gpui/src/shell/welcome.rs` (preview request/confirm handling)
- Modify: `prototype/tessera-browser/assets/welcome.html` (preview step after the import ask: counts + samples + Confirm/Skip-import buttons; host-to-page `__tesseraImportPreview(data)` callback)
- Modify: `prototype/tessera-browser/src/core/welcome_action.rs` (confirm payload parsing if needed)

**Interfaces:**
- Consumes: `build_import_preview` / `apply_import` (Tasks 6–7), `ImportPreview`/`ImportReport`.
- Produces: confirm applies only the categories the user ticked and previewed; report text reaches the page via `__tesseraImportPreview` and the GPUI toast.

- [ ] **Step 1: Write failing tests** — confirm with no preview built is a no-op error; confirm applies only ticked categories (fixture profile in temp store); blocked category in report carries its reason string.
- [ ] **Step 2: Run** new tests — Expected: FAIL.
- [ ] **Step 3: Implement** shell handling for `import_preview_request` (build on a worker snapshot copy in temp, never on the UI thread) and `import_confirm`; add the preview step to the shipped HTML step flow without changing the mockup’s visual language.
- [ ] **Step 4: Run** tests — Expected: PASS.
- [ ] **Step 5: Live check** — isolated profile: detect a fake profile dir fixture, preview shows counts, Confirm imports bookmarks into Library, blocked cookies show their reason, source files untouched (hash before/after in the check notes).
- [ ] **Step 6: Commit** `git commit -m "feat(welcome): import preview and confirm flow"`

### Task 9: Font subsetting, first-frame polish, E2E, fallback decision

**Files:**
- Create: `scripts/subset-welcome-fonts.py`
- Create: `prototype/tessera-browser/assets/fonts/*.woff2` (generated subset output)
- Modify: `prototype/tessera-browser/assets/welcome.html` (`@font-face` → subset files)
- Modify: `scripts/tessera-engine-test.ps1` (fresh-profile welcome scenario)
- Modify: `CONTEXT.md` (welcome architecture + real test counts)

**Interfaces:**
- Consumes: Tasks 1–8. Produces: served subset fonts (Latin, Display/Text Regular+Medium, target < 200 KB total) and an E2E scenario proving first paint + Calm density change on the real sidebar.

- [ ] **Step 1: Write the failing check** — E2E scenario step: fresh isolated profile → screenshot welcome beside sidebar → click Calm → screenshot shows compact rows → Finish → relaunch keeps `welcome_completed` and compact density. (Fails today: no scheme page.)
- [ ] **Step 2: Implement subsetting** — `pyftsubset` the Display/Text Regular/Medium OTFs to Latin WOFF2 with `--layout-features='kern,liga,tnum'`; point `@font-face` at them; delete full OTF references from the shipped asset.
- [ ] **Step 3: Align first frame** — welcome browser background colour == page card ground == HTML `html` background; screenshot the first 500 ms frame sequence in the live check and confirm no white frame.
- [ ] **Step 4: Run** full gate (both crates) + E2E scenario — Expected: PASS, exit 0, no orphan processes.
- [ ] **Step 5: Fallback decision** — only with the live proof above green: remove the GPUI welcome overlay path, or keep it behind the load-failure event. Record the decision in `CONTEXT.md`.
- [ ] **Step 6: Commit** `git commit -m "feat(welcome): subset fonts, first-frame polish, E2E proof"`
