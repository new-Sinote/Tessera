# Repository Audit

**Date:** 2026-12-18 · **Author:** `repository-researcher` (SubQ team),
consolidated by SubQ · **Method:** read-only audit of the working tree as-is.
No cargo command, build or launch was run. Git state: branch `main` at
`775b9bc` (matches `origin/main`) plus uncommitted edits in `core/mod.rs`,
`engine/cef.rs`, `engine/mod.rs`, `main.rs`, `ui/mod.rs`, `.opencode/opencode.json`
(662 insertions / 3 deletions) and untracked `.opencode/agents/`,
`.opencode/backups/`, `docs/research/`. No `.github/` or CI workflows exist.

## 1. App and real architecture

- `prototype/tessera-browser` (`Cargo.toml`): Rust 2021 Windows desktop app
  `tessera-browser 0.1.0`, `rust-version = "1.95"`; custom egui shell on raw
  winit + glutin/glow OpenGL, with CEF/Chromium rendering web pages into native
  child HWNDs.
- Startup flow (`src/main.rs:63-80`): CEF helper-process preflight (`--type=`)
  first, CEF-only engine validation, winit `EventLoop<UserEvent>`, `Runtime`.
  `Runtime` owns app/egui/GL/repaint scheduler/window in explicit drop order
  (`main.rs:165-177`). Paint path: make GL current -> `app.spin_engine()` ->
  `egui.run` -> focus sync -> `egui.paint` -> swap (`main.rs:303-328`).
  Shutdown calls `egui.destroy()` then engine shutdown (`main.rs:331-343`).
- Shell layout (`src/ui/mod.rs:1380-1456`): title bar merged with tabs,
  collapsible sidebar, toolbar/omnibox, content area, modal overlays; internal
  `tessera://` pages are egui-drawn, all other URLs go to CEF
  (`ui/content.rs:290-335`). Sidebar has Spaces/Library/engine/profile
  (`ui/sidebar.rs:84-356`); title bar has compact tabs/window controls
  (`ui/titlebar.rs`); toolbar has nav + omnibox (`ui/toolbar.rs:15-211`).
- Event-driven repaint scheduler keeps winit idle when idle
  (`engine/repaint.rs:1-7`).

## 2. Module boundaries

- `src/core/mod.rs`: in-memory `Session`/`Space`/`Tab` (1,146 lines); constants
  and internal pages (`:22-27`), omnibox parser (`:242-330`), per-tab history
  (`:332-397`), starter Spaces (`:441-456`).
- `src/core/settings.rs`: schema v2, appearance/performance/privacy structs
  (`:10-125`), fixed DuckDuckGo template + sanitize (`:105-125`),
  atomic-ish temp-write/rename `SettingsStore` (`:127-189`).
- `src/engine/mod.rs`: CEF-only facade (`:46-88`), `UiWaker` event-loop proxy
  (`:95-191`), permission bit-name tables (`:208-266`), dialog/permission/
  context-menu event structs, shell shortcut map (`:301-359`), `Engine`
  forwarding (`:361-495`).
- `src/engine/cef.rs` (3,273 lines): all CEF FFI, handlers, tasks, per-tab
  state, HWND geometry/focus, shutdown. `focus.rs` (211) explicit keyboard
  owner; `geometry.rs` (131) egui points->physical px; `repaint.rs` (139)
  scheduler.
- `src/platform/mod.rs`: Windows settings path `config_dir()/Tessera/settings.json`
  (`:34-40`). `src/theme.rs`: pure-black tokens/Geist fonts. `src/ui/*`:
  widgets/custom painting. `src/gl_context.rs`: GL setup (`#![allow(unsafe_code)]`
  at `:15`, one runtime `.expect` at `:64`).

## 3. Dependencies and exact locked versions

Manifest (`Cargo.toml`): `egui`, `egui_glow`, `egui_extras` `0.38.1`;
`egui-lucide 0.2.10`; `winit 0.30.13`; `cef = "=158.1.1"` (no default
features; locked `158.1.1+158.0.7`, `cef-dll-sys` same); `glow 0.17` (0.17.0);
`glutin 0.32` (0.32.3); `glutin-winit 0.5` (0.5.0); `windows-sys 0.61`
(0.61.2, plus transitive 0.52.0/0.59.0/0.101.0); `url 2.5` (2.5.9);
`serde 1.0.230`; `serde_json 1.0.157`; `directories 6.0.0`;
`time 0.3.55` (`local-offset`). Transitives include `arboard 3.7.0`,
`resvg`/`usvg 0.50.0`, `tiny-skia 0.11.4/0.12.0`. Profiles: dev `debug=0`;
release `opt-level=3`, `lto="thin"`, `codegen-units=1`, `strip=true`. Build
glue: relative CMake toolchain `cmake/msvc_dynamic_runtime.cmake` forcing `/MD`.

## 4. Implemented / partial / missing / broken

- **Implemented:** shell/title bar/tabs/Spaces/sidebar/settings persistence;
  omnibox parsing/search/http(s)/localhost/internal pages;
  back/forward/reload; CEF rendering and navigation sync; custom JS dialogs;
  managed popups; cert/auth/client-cert/renderer-crash policy; permission
  prompts with default deny and per-session memory decisions; downloads to
  `%USERPROFILE%\Downloads`; custom context menu (uncommitted); focus/shortcuts.
- **Partial:** error presentation is bare text painted by egui while the CEF
  child may still be visible (`ui/content.rs`, `cef.rs:2973-2988`);
  permissions are in-memory only (`ui/mod.rs:169-174`); downloads have no
  library/progress/policy UI and `can_download` always allows
  (`cef.rs:742-771`); search engine is fixed DuckDuckGo; popups limited to
  user-gesture dispositions 3-6 (`cef.rs:1855-1872`).
- **Missing:** history/bookmark/download stores and working manager pages
  (honest placeholders, `ui/content.rs:314-331`); session restore; extensions;
  content/cookie/HTTPS-first/fingerprint enforcement (policy-only copy,
  `ui/content.rs:866-877`); memory saver; find/zoom/print/drag;
  multi-window/pinned/private; passwords; media codecs; installer/auto-update;
  page accessibility tree; IME/cursor sync (`cef.rs:3065-3067` are no-ops).
- **Structurally broken/unverified:** error text is egui-painted beneath a
  native child HWND that reconcile leaves visible, so it may be obscured (not
  live-verified). Main-frame auth relies on Chromium's own dialog; the SSL
  interstitial still offers Proceed per code comments (`cef.rs:1157-1168,
  1189-1208`).

## 5. CEF integration

- **Handlers:** 11 of the 14 named in `GAP_ANALYSIS` are wired in the working
  tree: display, life-span, load, keyboard, focus, jsdialog, dialog, request,
  permission, download, context-menu, plus an empty `browser_process_handler`
  (`cef.rs:316-434`). Unwired: drag, find, print. Context-menu is uncommitted;
  at HEAD it is 10/14.
- **Threading/lifecycle:** `multi_threaded_message_loop=1`, `no_sandbox=1`,
  `--disable-gpu`, cache `%LOCALAPPDATA%\Tessera\cef-cache`
  (`cef.rs:61-66, 278-331`). CEF wrapper objects live on CEF's UI thread in a
  thread-local `BROWSERS` map; callbacks cross to winit through
  `UiWaker`/`EventLoopProxy`; shell answers posted via
  `post_task(ThreadId::UI, ...)`; per-tab state is `Arc<Mutex<SharedState>>`;
  locks are dropped before `cont`.
- **Navigation ownership:** `should_navigate_to_session` distinguishes
  shell-initiated URL changes from page clicks/redirects so CEF is not
  navigated back (`cef.rs:218-243, 2625-2800`); display handler reports
  main-frame URL/title; sync pulls committed URL/title back into session
  (`ui/mod.rs:288-300`).
- **Popups:** gesture + allowlisted dispositions, dedicated popup
  client/state, child window creation, async tab adoption by event; self-close
  tombstones prevent resurrection (`cef.rs:1824-1947, 2039-2098, 2641-2679`).
- **Dialogs:** alert/confirm/prompt/beforeunload handled by custom egui
  modals; child HWND suspended/hidden while modal; callbacks removed before
  cont; file dialog returns 0 to accept CEF's default native Windows picker
  (`cef.rs:1309-1585`; UI `ui/mod.rs:606-951`).
- **Permissions:** media and general prompt callbacks; prompt if shell allows,
  otherwise deny; decisions keyed `(origin, media, mask)` in memory; cleanup on
  dismissal/load-start/renderer crash/tab close (`cef.rs:853-1091`; UI
  `ui/mod.rs:469-500, 553-569, 845-950`).
- **Downloads:** sanitizes path traversal, invalid/control/bidi chars,
  Windows reserved names, 120-char cap; reserves collision-free path atomically
  with `create_new` in `%USERPROFILE%\Downloads` (fallback temp); no type/scheme
  gating or status UI (`cef.rs:639-840`).
- **Request policy:** cert errors cancel continuation and surface a blocked
  message; auth returns cancel; no client cert; renderer crash surfaces an
  error unless evicted (`cef.rs:1104-1307`).
- **Context menu:** custom egui menu with Back/Forward/Reload, open/copy
  link/image, standard edit command IDs, view-source; per-tab modal
  exclusivity and dismissal (`cef.rs:447-626`; uncommitted UI
  `ui/mod.rs:951-1155`).
- **Focus/input:** explicit `FocusOwner` state; CEF key handler forwards shell
  shortcuts before the page; window focus special-cases CEF child focus;
  IME/cursor hooks empty (`engine/focus.rs`; `cef.rs:1755-1811, 3039-3067`).
- **Shutdown:** flags shutting down, posts `CloseTabTask` per tab, waits up to
  2 s for `do_close`, destroys parent HWND, waits up to 5 s for `OPEN_BROWSERS`;
  if still open calls `std::process::exit(0)` without `cef::shutdown`;
  otherwise one `cef::shutdown()` (`cef.rs:2567-2623`). Mid-run close
  hides/Destroys child HWND and removes the browser entry
  (`cef.rs:2004-2036, 2069-2076, 2171-2200`).

## 5b. Storage

- Only user setting file: `%APPDATA%\Tessera\settings.json` on Windows via
  `directories` (`platform/mod.rs:34-40`), JSON schema v2; load defaults on
  missing/unreadable/invalid with notice; sanitize forces schema 2 and
  `protect_activity=true`; save creates parent, writes `.json.tmp`, renames
  (`core/settings.rs:10, 105-125, 141-189`). Most saved toggles enforce no
  security/network behavior.
- In-memory only: `Session`/Spaces/tabs, per-tab history, permission
  decisions, toasts. CEF profile/cache is persistent at
  `%LOCALAPPDATA%\Tessera\cef-cache`. No history/bookmark/download database,
  session restore, extension store or passwords.

## 5c. Networking, security, extensions, automation, performance

- Networking is entirely Chromium/CEF; no request interception/filtering yet
  (no `on_before_browse`/resource handler); omnibox accepts only `tessera://`,
  http(s), localhost or host-like tokens, otherwise DuckDuckGo search
  (`core/mod.rs:242-330`).
- Security posture is prototype-only: sandbox disabled, software compositing,
  any Chromium-initiated download auto-saved, broad permission UI defaults to
  deny unless the user allows, no per-site persistence, default native file
  picker, custom JS dialogs, no content blocking/HTTPS-first/cookie
  partitioning/fingerprint defense. Download filename sanitization is solid
  but the destination lacks Known Folder/redirect handling.
- Extensions: none; UI and docs say so.
- Automation: none in repo; no CI; the E2E harness is outside the repo
  (`%TEMP%` per `CONTEXT.md`), not audited.
- Performance: event-driven repaint; one CEF browser per web tab; hidden
  internal tabs keep their CEF browser alive; software rendering; `spin()` is
  a no-op because CEF runs its own message loop; no memory saver.

## 6. Tests

Counted in source via grep: **57 `#[test]`** - `core/mod.rs` 18,
`core/settings.rs` 7, `engine/cef.rs` 9, `engine/focus.rs` 7,
`engine/geometry.rs` 5, `engine/mod.rs` 5, `engine/repaint.rs` 5,
`platform/mod.rs` 1. No tests in `ui/*`, `theme.rs`, `gl_context.rs`,
`main.rs`. Tests cover pure logic/helpers, not live CEF handler lifecycle, task
posting, popup/permission/download flows, UI interactions or shutdown.
Fixtures exist under `tests/fixtures/` (6 HTML probes) but no in-repo harness
consumes them. The verification gate and app launch were **not run** in this
audit.

## 7. Top improvement opportunities

1. Enable the CEF sandbox and restore the hardware GPU path after fixing the
   GPU-helper crash; add an explicit production hard block for bad certs
   (`cef.rs:286-331, 1149-1187`).
2. Add a persistent storage/service layer for history, bookmarks, downloads,
   session restore, permission decisions and settings migrations; replace the
   placeholders (`ui/content.rs:314-331`, `core/mod.rs`).
3. Enforce saved privacy/performance toggles through CEF request/resource
   handlers or clearly remove policy-only controls
   (`core/settings.rs:65-112`, `ui/content.rs:866-877`).
4. Complete downloads: prompt/type policy, progress/cancel/open-folder, library
   events, Known Folder/redirect-safe destination (`cef.rs:735-840`).
5. Split the 3,273-line `cef.rs` into focused modules; replace ad-hoc global
   `OnceLock<Mutex<...>>` registries with engine-owned state; add lifecycle
   tests.
6. Fix error-state visibility: hide/suspend the CEF child on error and render
   a real error page/retry chrome above it (`cef.rs:2782-2789, 2922-2990`).
7. Implement find/zoom/print/drag and the remaining handler wiring, plus
   shortcuts/preferences (`cef.rs:346-434`).
8. Implement IME/cursor sync and accessibility (replace the no-op
   `sync_ime`/`update_cursor`, address the AccessKit gap) (`cef.rs:3065-3067`).
9. Make search engines configurable and complete omnibox/autocomplete
   (`core/settings.rs:112-125`).
10. Add CI plus in-repo UI/CEF tests and a finite shutdown without the
    `process::exit(0)` fallback; keep docs and test counts generated from
    reality (`.github/`, `cef.rs:2567-2623`).

## 8. Doc-vs-code contradictions (working tree)

- `docs/GAP_ANALYSIS.md:3, 18-22` is a stale baseline at `72ff4e1` ("5 wired,
  9 unwired"); the working tree wires 11 of its 14 handler names (10 at HEAD),
  and `:58, 65, 130-135` ("no Download/Permission/Request/JsDialog/ContextMenu
  handler") are outdated.
- `README.md:68` and `docs/prototype/DEVELOPMENT_REPORT.md:187` say native
  menus/dialogs/file pickers are "not implemented" and a closed CEF browser
  "stays alive hidden until app exit". Code has custom JS dialogs, custom
  context menus (uncommitted), an accepted default native file picker, and
  mid-run tab close destroys the child HWND and removes the browser entry
  (`cef.rs:1395-1585, 516-626, 2004-2036, 2171-2200, 2069-2076`). Same stale
  copy in `ui/content.rs:1061`.
- Test counts conflict with code: `README.md:83` and
  `DEVELOPMENT_REPORT.md:26` say 46; `CONTEXT.md:113` says 52; source has 57.
- `CONTEXT.md:3-4` says last updated at `bb1e16a`; HEAD is `775b9bc` plus 662
  uncommitted insertions.
- `DEVELOPMENT_REPORT.md:118` describes only the older handler set;
  Request/Permission/Download/JsDialog/Dialog/ContextMenu and managed popup
  behavior are now present.
- Servo-centric knowledge base/roadmap
  (`docs/knowledge-base/03_SERVO_ENGINE_STRATEGY.md`,
  `15_ROADMAP_AND_MILESTONES.md:31-32`) predates the CEF pivot in `CONTEXT.md`.

## Unverified / could not check

- Did not run `cargo fmt --check`, `cargo clippy`, `cargo test`, a build or the
  executable; compilation, test pass count, runtime UI, shutdown and CEF helper
  behavior on this host are unconfirmed.
- Did not live-test downloads, popups, permissions, dialogs, context menu,
  cert/auth flows, multi-tab lifecycle, IME/high-DPI/150%, GPU behavior,
  AccessKit/Narrator, Windows `%APPDATA%` paths or CEF binary availability.
- Did not inspect the external E2E script, all untracked `.opencode` contents,
  full fixture bodies, every KB document, or the complete uncommitted `cef.rs`
  diff line by line; no CI exists to check.
