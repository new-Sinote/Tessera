# Welcome Page (HTML in CEF) Design

Date: 2026-12-22
Status: approved direction (owner decisions below); implementation pending plan.

## Intent

Replace the GPUI-drawn first-run welcome overlay with the HTML wizard mockup
(`docs/prototype/tessera-welcome-redesign.html`) served from the built-in
`tessera://welcome` scheme, rendered in its own CEF browser beside the live
GPUI sidebar. Picking Calm / Balanced / Workspace / Privacy-First /
Everything, a browser-origin layout, or custom density must change the real
Tessera chrome beside the page in real time, so the user sees the result —
not a miniature preview.

## Owner decisions (2026-12-22)

- Approach: **dedicated CEF welcome browser** (not tab reuse, not GPUI-native).
- Import step: **build the importer now** (see Importer section for the honest
  per-browser capability matrix; unavailable categories are labelled, never faked).
- Fonts: **subset SF Pro OTFs** (Latin, Regular/Medium, Display + Text) served
  from the scheme handler. Apple fonts are proprietary; subsetting is a
  dev-time transform (fonttools `pyftsubset`), not a runtime dependency.
  Shipping decision remains the owner's; the mockup currently carries full
  OTFs under `docs/prototype/fonts/` for design fidelity only.

## Goals

- First thing on a brand-new profile: welcome wizard in the page area, GPUI
  sidebar (271px) visible and live on the left, no white flash.
- Live preview: preset/origin/custom changes apply to real chrome immediately
  (density, letterbox, privacy switches, memory saver), persisted only on
  completion; Skip/Esc restores the pre-welcome snapshot and writes nothing.
- Zero network during setup except explicit, previewed importer reads of local
  browser profiles (snapshot copies) and host-fetched favicons.
- Bridge surface exists only for the `tessera://welcome` origin. Regular
  websites can never reach it.

## Non-goals

- Changing the first-run predicate, settings schema, or sealed-writer model.
- Reusing the active tab for the wizard (session/history/navigation risk).
- A message-router (`cefQuery`) bridge.
- Importing extensions (no extension runtime exists).

## Current state (code truth)

- First-run gate: `welcome_needed()` in `shell/welcome.rs`; existing installs
  silently migrate `welcome_completed=true` and corrupt files never show it
  (`shell/mod.rs` `BrowserShell::new`).
- GPUI overlay today: `render_welcome_page()` covers the page area; CEF panes
  are suppressed in reconcile while open. This becomes the fallback path.
- Candidates are already pure: `welcome_preset_settings` /
  `welcome_origin_settings` in `core/settings.rs`; persist goes through the
  sealed `SettingsStore::apply_and_persist`.
- `Engine::is_internal()` treats every `tessera://` URL as GPUI-drawn; the
  navigation allowlist in `engine/cef/request.rs` cancels non-http(s)
  schemes. Both need one narrow, exact exception (below).
- Existence-only detection exists in `platform/browser_detect.rs` (7 specs).

## Architecture

### Dedicated welcome browser (engine)

- New engine-owned browser, created on demand, **not** a session tab. It is
  positioned in the measured page rect with the existing child-HWND helpers
  (`SW_SHOWNOACTIVATE` show / `SW_HIDE` hide only).
- While welcome is open, reconcile shows the welcome pane spec instead of tab
  panes; real tab browsers stay alive hidden (current overlay behaviour,
  inverted).
- Session persistence never records the welcome browser or its URL.
- Destroy via the existing close-task path on dismiss; included in the
  shutdown close list before `cef::shutdown()` (never destroyed synchronously
  inside `do_close` during shutdown — MISTAKES traps apply).
- `BrowserSettings.background_color = 0xFF1F1F1F` (GPUI opaque card ground)
  so the first frame matches the page card and body background. Verify the
  exact field in the pinned `cef 158.1.1` bindings during Slice 1 spike.
- Load failure surfaces a `WelcomeLoadFailed` wake event; shell falls back to
  the GPUI welcome overlay and toasts once. GPUI fallback is deleted only
  after live proof in a later slice.

### Scheme handler (`engine/cef/scheme.rs`, new)

- Register scheme `tessera` before init (standard, secure,
  display-is-html); register the factory after init on the CEF UI thread.
  Exact cef-rs binding shapes are a Slice 1 verification item.
- Routes (all GET, `Cache-Control: no-store`, strict CSP header):
  - `/` — welcome HTML (`include_str!` from the `tessera-browser` crate).
  - `/fonts/<name>` — allowlisted subset WOFF2 files only.
  - `/favicon/<host>` — bundled starter favicons, then host-fetched cache;
    404 otherwise (page falls back to a letter tile). No third-party favicon API.
  - `/action/<event>?...` — bridge endpoint (below), returns 204.
- HTML is the mockup file with its meta CSP kept (`default-src 'none'`,
  self/data fonts and images, `connect-src tessera:`) and its inline critical
  CSS retained so first paint matches before JS runs.

### Bridge (same-origin actions, no JS injection)

Page JS already speaks `fetch("tessera://welcome/action/<event>?…")`.
Defense in depth, all required to pass:

1. `on_before_browse`: scheme `tessera` allowed **only** for the exact URL
   `tessera://welcome` in the welcome browser (engine-known browser id).
   Every other browser navigating there is cancelled.
2. `on_before_resource_load` + factory creation: `tessera://` resource
   requests only from the welcome browser's main frame.
3. Pure validator in core (`welcome_action_allowed`): event allowlist,
   parameter enums/regexes, length caps. Unit-tested without CEF.

Events: `select_browser`, `preview_preset`, `preview_origin`,
`preview_custom` (density/saver), `toggle_essential`, `add_essential`
(host), `import_preview_request`, `import_confirm`, `complete`,
`open_new_tab`, `skip`, `reset_preview`.
Validated actions enqueue into `SharedState` and wake the shell via the
existing `UiWaker` path (guard dropped before waking, per MISTAKES T4).

Host-to-page pushes use `execute_javascript` on the welcome browser only:
favicon arrived for a custom host, and persist-failure text on only.

### Live preview semantics (shell)

State at open: `snapshot = settings.clone()`, `created_tab_ids = []`.

| Event | Effect |
|---|---|
| `preview_preset` / `preview_origin` / `preview_custom` | Candidate = pure core helper over the **snapshot** (strip `welcome_completed` for preview), assign in memory, `sanitize()`, sync the four engine privacy switches. No persist, no log. Density/letterbox/switches re-render beside the page immediately. |
| `toggle_essential` / `add_essential` | Create/remove a real pinned tab in session (track created ids). Pinned tabs stay unloaded until opened. Host requests favicon via existing CEF `download_image`; bytes cached and served at `/favicon/<host>`, then push-notify page. |
| `complete` (Finish) | Persist final candidate through the sealed writer (`welcome_completed=true`). Pinned tabs persist via normal session save. Failure: welcome stays open, GPUI toast explains. |
| `open_new_tab` (Indulge) | Ensure completion persisted, destroy welcome browser, restore panes and focus. |
| `skip` / Esc ownership | Restore snapshot in memory, sync switches, remove created pinned tabs, destroy welcome browser, write nothing. Page Esc and shell Esc must have one owner (shell, per `CloseFindAction` priority today); the page handler is removed in the shipped HTML. |
| `reset_preview` (Restart preview) | Restore snapshot live; page resets its own form state likewise. |

The sealed-writer exception is explicit: preview mutates memory only; every
persisted change still flows through `apply_and_persist` and the change log.

### Importer (`platform/browser_import.rs`, new)

Explicit opt-in only, after the ask step, with a **preview before any copy**:
counts and a sample list per category, then Confirm.

- Snapshot first: copy source profile files to a temp dir and read the copies
  (never lock or read live DBs in place); delete copies after import.
- Capability matrix (honest labels where blocked):

| Source | Bookmarks | History | Cookies | Passwords |
|---|---|---|---|---|
| Chrome / Edge / Brave (Chromium) | JSON file | History SQLite copy | DPAPI pre-v20 where present; app-bound v20 expected blocked | Same as cookies; expected blocked |
| Firefox / Floorp / Zen | `places.sqlite` | `places.sqlite` | `cookies.sqlite` | `logins.json`+NSS: out of scope v1, labelled unavailable |

- Apply targets: bookmarks → profile bookmark store; history → history store
  honoring retention cutoff; cookies → CEF cookie manager for the default
  Space context; passwords → DPAPI-sealed vault only if a decrypt spike
  succeeds and vault unlock (Windows Hello gate) passes, else skipped with a
  stated reason in the preview.
- Source browser running does not block the snapshot copy; preview states the
  snapshot time. All parsing is pure functions over copied files, unit-tested
  with fixture DBs/JSON generated in temp — never against a real user profile.

### Fresh-profile entry and exit

- Open: predicate true → snapshot → create welcome browser **before** initial
  reconcile loads any restored web tab (no surprising network on welcome,
  same invariant as today).
- Exit paths all end with: welcome browser destroyed, panes reconciled,
  host focus reasserted, session dirty only if completion persisted.

## Phased implementation

1. **Spike:** scheme registration + factory serving the static mockup at
   `tessera://welcome` in a dedicated browser; allowlist exception; measure
   first frame. Live-check on an isolated profile (screenshot, clean exit 0,
   no orphan processes). Verify pinned-cef binding shapes here.
2. **Bridge + validator:** action endpoint, `SharedState` queue, shell drain,
   pure validator unit tests. Actions initially surface as toasts.
3. **Live preview:** snapshot/candidate/restore, persist-on-complete,
   skip/restart semantics, GPUI unit tests (preview does not touch the
   settings file; skip restores byte-identical settings).
4. **Essentials + favicons:** pinned-tab live pin/unpin, bundled starter
   favicons served locally, custom-host favicon fetch + push.
5. **Importer:** snapshot readers + parsers (bookmarks/history first),
   cookies/passwords spike with honest labels, preview UI step in the HTML,
   apply targets, fixture tests.
6. **Fonts + polish:** subset SF Pro OTFs to WOFF2 (Latin, Display/Text
   Regular+Medium), serve from handler, first-frame colour alignment,
   fallback removal decision, E2E harness fresh-profile scenario
   (Calm click visibly compacts the real sidebar), `CONTEXT.md` update.

Each slice: `cargo fmt --check`, clippy `-D warnings`, tests, release build,
isolated-profile live check, no introduced `unsafe` outside `engine/cef*`
with `// SAFETY:` comments.

## Risks and open spike items

- Exact cef-rs 158.1.1 shapes: custom-scheme registration callback,
  factory registration timing, `BrowserSettings.background_color`,
  resource-handler request access. All verified in Slice 1 before committing
  to the design.
- Chromium app-bound encryption (v20) likely blocks cookie/password import;
  the importer must say so in the preview instead of failing silently.
- Welcome browser in the shutdown close list; a missed path deadlocks exit
  (known MISTAKES trap family).
- Font licensing for distribution is an owner decision; subsetting reduces
  size, not rights.
- 150% DPI, IME in the welcome page fields, and screen-reader behaviour of
  CEF content remain human/hardware gates (no AccessKit page tree exists).
