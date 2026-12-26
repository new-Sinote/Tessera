# Tessera — current context

This is the canonical current-state handoff for Tessera. It describes the
codebase as it is now, the overall product goal, and the next work. Rules for
agents live in `AGENTS.md`; this file is the status/map owner. When docs
disagree, current code and Git win.

## Snapshot

- Date basis: 2026-12-26.
- Working branch: `agent/overnight-2026-12-20`.
- `main` is at `2354711` (unchanged). The agent branch carries the
  overnight queue and extension/uBlock Origin Lite work committed.
- Last full Rust gate: extensions 20/20, browser 307/307, GPUI 149/149
  (Task 9, 2026-12-26), fmt/clippy clean, release builds and the sandbox
  bundle passed. Rerun the gate before citing counts after the next code
  change. (Earlier gate: browser 301/301, GPUI 124/124 for welcome
  finishing items checkpoint–9, 2026-12-25.)
- Two untracked research files may exist locally
  (`docs/research/GUI_FRAMEWORK_COMPARISON.md`,
  `docs/research/PAINT_PATH_COMPARISON.md`); they are not part of the
  committed state unless later added deliberately.

## Overall goal

Build a calm, fast, private Windows desktop browser in Rust:

- Sidebar-first Zen-style chrome: optional Spaces/workspaces, pinned tabs
  shown as Essentials tiles, split view, feature discovery, and an omnibox
  that stays docked in the sidebar while editing. Glance/peek is not
  implemented yet.
- Real Chromium web content through CEF only.
- GPUI Kit is the only shipping shell.
- Local-first privacy: no telemetry, accounts, cloud sync, AI, crash-upload
  server, Safe Browsing service, bundled Tor/VPN, Widevine, or invented
  performance numbers.
- Low RAM and fast startup through discarded tabs, lazy browser/context
  creation, memory-saver lifecycle, and an on-demand extension host; further
  optimizations must be measured, not claimed.
- Honest UI: every visible control must do what it says; deferred or blocked
  capability is labelled rather than presented as working.

## What exists now

### Shell and browsing

- GPUI shell in `prototype/tessera-gpui`; shared core/engine/platform library
  in `prototype/tessera-browser`.
- The GPUI window is borderless (Slice A): the native Windows title bar is
  hidden (`TitlebarOptions { appears_transparent: true }`) while the window
  text stays "Tessera" for the taskbar/Alt-Tab label. Custom Min/Max/Close
  controls (OS `WindowControlArea` handling; Close posts WM_CLOSE into the
  clean-shutdown path) live in the sidebar header and in the
  sidebar-hidden top strip, both with a Drag region. The plain binary
  embeds `assets/app.ico`; the sandbox bundle exe is CEF `bootstrap.exe`
  and keeps CEF's icon (honest limit — do not binary-patch).
- Acrylic `Blurred` is the default window backdrop. `TESSERA_BACKDROP` can
  select `opaque`, `mica`, or `mica-alt` for comparison.
- Sidebar-first tabs and Spaces, pinned tabs/Essentials, Library pages,
  downloads, history/bookmarks, find, zoom, print, split view up to four
  panes, and internal `tessera://` pages.
- Fresh profiles start at zero named workspaces (Slice B): a built-in
  unnamed default tabs area owns the global CEF context (`""`), and named
  Spaces are created on demand via `+` (name editor). Existing profiles are
  untouched: their named Spaces (including a persisted `legacy_global`
  Studio, which keeps `""`) restore verbatim, and the default area stays
  disabled while a legacy Space exists (single-global-owner invariant).
  Named Spaces use stable `id:<n>` CEF request contexts.
- Spaces can be created, renamed, and deleted (named Spaces down to zero;
  the default area is undeletable and read-only in Settings → Spaces).
  Tabs and links file into areas via the page context menu (Move/Open in
  rows) or by dragging a tab row onto a footer dot; private tabs and sole
  tabs refuse (toast explains). Cross-context moves reload the page in the
  new context — the UI says so; zero-reload moves are not claimed.
- The omnibox supports select-all replacement, paste-and-go, Esc restore,
  ranked suggestions, and disabled-feature discovery rows.
- Keyboard shortcuts include Ctrl+T/W/L/B/R/`, Ctrl+Tab/Ctrl+Shift+Tab,
  Alt+Left/Right, F5, Esc, Ctrl+F, Ctrl+D, Ctrl+=/- /0, Ctrl+P,
  Ctrl+Shift+N, and F6.
- Density contract: Comfortable tab row 36.0 and sidebar title 13.0;
  Compact tab row 28.0 and sidebar title 12.0; toolbar height is 0.0 in both.

### Engine and session

- CEF 158.1.1 is the only web engine. Web tabs use native CEF child windows;
  internal pages are drawn by GPUI.
- Per-frame reconcile syncs non-private tab → Space isolation keys before
  engine reconciliation. Private tabs never receive a persistent Space key
  and use the ephemeral CEF context.
- Session persistence uses profile DB schema v8 and settings schema v2.
  Session blobs use v4 (top-level `default` area; `active_space` is an area
  index); the reader accepts v1–v4, remapping older named indices. Stable
  Space IDs and the persisted `legacy_global` flag are unchanged.
- History, bookmarks, downloads, permissions, archives, session backups,
  crash marker, split state, and sealed credentials persist locally.
- Split view works and persists. Memory saver discards idle tabs and
  auto-archives stale tabs with audible/pinned/split/private exemptions.
- Live tab feedback (Slice D): real favicons (CEF `download_image` on the
  tab's own context; memory-only PNGs, shed on close), loading glyph in
  the avatar slot, and audible/muted speaker button with click-to-mute.
- Tab ergonomics (Slice C): Ctrl+Shift+T reopens closed tabs
  (memory-only stack, cap 20; private/blank-newtab never recorded),
  Duplicate Tab / Close Other Tabs menu rows, middle-click close,
  dimmed discarded (sleeping) rows.

### Privacy and credentials

- Enforced global controls: third-party-cookie blocking on save and send,
  HTTPS-first, fingerprinting reduction, memory saver, and tracking-parameter
  stripping. Ad/tracker blocking and cosmetic filtering are provided by the
  bundled uBlock Origin Lite extension through the local extension host
  (declarativeNetRequest rules + content scripts); the Privacy "Block ads and
  trackers" toggle enables/disables that extension and reports its honest
  status ("Blocking: uBlock Origin Lite" / disabled / not installed).
- Tracking parameters are stripped in shell submission and pre-request in
  CEF `on_before_browse` for main-frame http(s) navigations. Private tabs,
  non-http(s) URLs, POSTs, and Shields-exempt hosts are not rewritten.
- Per-site Shields (Slice F4): Settings → Privacy panel toggles four
  enforced engine layers per active host (3P cookies, referrer trimming,
  WebRTC relay-only, param stripping) persisted in schema v8 and pushed to
  the engine snapshot; stored masks with the retired ads/cosmetic bits
  (bits 0 and 2) are read tolerantly. The panel also shows the blocker status
  line; per-site ads/cosmetic exemptions live in the uBlock Origin Lite
  extension popup opened from the sidebar shield icon.
- CEF request contexts separate cookie/storage by Space. Permission
  decisions persist Space-scoped (`permission_db_host`) and auto-answer;
  "Forget this site" clears origin cookies in the tab's Space context,
  Space-scoped permission decisions, and history visits (Slice F3). HTTP
  cache is per-context and is not purged. Private tabs never persist
  decisions (F21).
- Clean copy-link is live (F1): context-menu Copy link and
  Ctrl+Shift+C copy tracking-stripped URLs (private/exempt verbatim).
- Letterbox viewport (F2): `privacy.letterbox_viewport` (default off,
  Privacy-First preset) snaps pane rects to 200px steps.
- HTTPS-first exempts loopback hosts (localhost, 127.0.0.0/8, ::1).
- DPAPI-sealed credential vault with Windows Hello consent gate, exact-origin
  matching, HTTP-auth support, saved-sign-ins UI, CSV import/export, and a
  password generator. In-page autofill UI and save-on-submit capture are not
  complete.
- There is no built-in adblocker: uBlock Origin Lite DNR rules and content
  scripts are the single blocking path (`engine/cef/extensions.rs`), and the
  DNR block counter is the observable count. Baseline CEF switches keep only
  verified flags (`--disable-background-networking`, `--no-pings`,
  `--disable-sync`; `--disable-extensions` was removed in Task 9).
  Experimental memory flags remain gated behind measurements.

### Onboarding and settings

- First-run welcome offers existence-only installed-browser detection and
  preset/origin starting points. It reads no browser profiles and performs no
  network requests. Skip writes nothing; existing installs migrate silently.
- Welcome HTML architecture (Tasks 1–9): the wizard is served at
  `tessera://welcome` by the engine scheme handler
  (`engine/cef/scheme.rs`) in a dedicated CEF browser beside the live
  GPUI sidebar — not a session tab. Page actions
  (`/action/<event>`) pass three gates (welcome-browser main frame on
  the exact document, pure core validator, GET-only) and queue into
  `SharedState`; preview candidates mutate memory only and persist
  solely through `SettingsStore::apply_and_persist` on Complete.
  Essentials pin/unpin create real pinned tabs; custom-host favicons
  are fetched via CEF `download_image` on the welcome browser,
  cached memory-only, served at `/favicon/<host>`, and pushed to the
  page with `execute_javascript`. After the welcome main frame
  loads, the engine runs existence-only detection
  (`detect_installed_browsers_env`) and pushes exact per-browser
  entries (`{id, name, origin, importable}` — no profile paths) to
  `window.__tesseraDetected`; each detected browser is its own row
  and import source (stable ids `zen/chrome/edge/brave/firefox/
  floorp/vivaldi`), while the familiar-layout offer stays on the
  grouped origin id. Completion is host-confirmed: the shell
  pushes `__tesseraSaveResult` (complete/skip success or failure)
  and the page shows its done screen (or re-enables Finish) only
  from that push; the welcome browser is retained until Indulge.
  The done screen has a single Indulge button (Restart preview
  removed per owner override). Served fonts are Latin WOFF2
  subsets of the shell's bundled Geist TTFs (Regular/Medium/
  SemiBold + Geist Mono Regular, 40,640 B total) generated
  dev-time by `scripts/subset-welcome-fonts.py`; the former SF
  subsets were removed and their names fail closed (404).
  First frame: welcome `BrowserSettings`
  background `0xFF1F1F1F` == `--card: #1f1f1f` == HTML `html`
  background (live pixel sample 31,31,31, no white frame).
  **Fallback decision (Task 9): keep the GPUI welcome overlay**
  (`shell/welcome.rs::render_welcome_page`) behind the load-failure
  event. The happy path is live-proven end-to-end (renders beside
  the sidebar, Calm compacts real sidebar rows 36px→28px, Finish
  persists `welcome_completed` + compact density, relaunch keeps
  both, clean exit 0, no orphans; favicon `execute_javascript`
  push proven live: 404 → download 200 → cached → push → re-request
  200). Since Task 9 the host populates the detected list and
  every push payload is unit-tested, and the importer was verified
  against a synthetic fixture profile (preview 3 bookmarks + 2
  history, apply idempotent, source bytes unchanged — see the
  finishing report in the session temp dir). The overlay is kept
  because (a) the in-app CDP import/visual runs were not completed
  (a running owner instance held the session-wide single-instance
  mutex, so a second app could not launch without disturbing it),
  and (b) it remains the only no-blank-pane degrade path when the
  welcome browser fails to load. Revisit removal once the import
  path is live-proven in the running app.
- Settings includes Appearance, Performance, Privacy, Features, Spaces,
  Extensions, Engine, and About.
- Feature Catalog exposes the registry-backed features with honest badges for
  unavailable items. Unimplemented features are not presented as working
  toggles.
- Settings → Extensions lists installed extensions from the local
  WebExtension host (name, version, icon, enabled state, active DNR rule
  count) with enable/disable, remove, and install from file (.crx/.xpi/.zip)
  or unpacked folder. Disabling an extension suspends its rules immediately
  and stops injecting its content scripts on subsequent page loads; the panel
  shows honest enabled/disabled status.
  Drag-drop install is deferred (see `problems.md`).

### Not built / not wired yet

- Drag/double-click/snap-layout live interaction and taskbar icon visuals
  for the borderless window were screenshot-verified once (opaque backdrop,
  sidebar visible); sidebar-hidden strip, maximized clipping, snap popup,
  and mica/mica-alt contrast remain follow-up live checks. (Drag-over
  highlight on footer dots shipped with `drag_over::<DraggedTab>` in
  `shell/sidebar.rs:818,857`; pixel-proven in an isolated live run —
  sampled `#2B2B2B` vs ground on the hovered dot.)
- Built-in EasyList request blocking and stylesheet/script cosmetic
  injection were removed in Task 9. Blocking and cosmetic filtering now run
  solely through the bundled uBlock Origin Lite extension in the local
  extension host (DNR rules + injected content scripts); the old
  `adblock` Cargo dependency and `assets/easylist.txt` are gone. Third-party
  Chrome/Firefox web stores remain unsupported.
- Horizontal tab bar and Glance/peek.
- In-page autofill UI/capture, WebAuthn/passkeys, Widevine,
  multi-window, installer/updater, screen-reader page tree, and AI features.

## Architecture map

- `prototype/tessera-gpui/src/lib.rs` — GPUI app/window startup and sandbox
  `RunWinMain` entry.
- `prototype/tessera-gpui/src/shell/` — `BrowserShell` state/actions/render
  plus sidebar, toolbar, pages, dialogs, find, toasts, and welcome modules.
- `prototype/tessera-gpui/src/theme.rs` — Zen glass tokens and measured
  density metrics.
- `prototype/tessera-gpui/src/tarn_icon.rs` and `assets.rs` — icon/assets
  registration.
- `prototype/tessera-browser/src/core/mod.rs` — Session, Space, Tab,
  history, omnibox parsing, session serialization/restore, and Space keys.
- `prototype/tessera-browser/src/core/settings.rs` — persisted settings,
  Feature Registry v2, presets/origin packs, welcome helpers, and the single
  settings writer path.
- `prototype/tessera-browser/src/core/storage.rs` — SQLite profile DB,
  schema v8 migrations, session/archive/permissions/Shields persistence.
- `prototype/tessera-browser/src/core/links.rs` — tracking-parameter
  stripping.
- `prototype/tessera-browser/src/core/shields.rs` — per-site Shields data,
  masks, and host keys.
- `prototype/tessera-browser/src/core/network.rs` — closed network-endpoint
  inventory.
- `prototype/tessera-browser/src/core/vault.rs` — DPAPI credential vault.
- `prototype/tessera-browser/src/engine/mod.rs` — CEF-only engine facade.
- `prototype/tessera-browser/src/engine/cef.rs` and `engine/cef/` — CEF FFI,
  contexts, creation, requests, downloads, dialogs, popups, permissions,
  tasks, shutdown, and the `tessera://welcome` scheme handler
  (`engine/cef/scheme.rs`) with its dedicated welcome browser.
- `prototype/tessera-browser/src/engine/geometry.rs` — pure letterbox helper.
- `prototype/tessera-browser/src/platform/` — paths, single instance, DLL
  hardening, job object, profile ACL, session watch, accessibility helpers,
  and existence-only browser detection.
- `assets/logo.png` — transparent T used by the README.
- `assets/app-icon.png` and `assets/app.ico` — app-icon artwork/source
  (single canonical `.ico`; the duplicate GPUI-crate copy was removed in
  the 2026-12-21 repo cleanup).
- `reference/tarn-ui/` — non-compiling Tarn reference snapshot (provenance
  for live icons/tokens); not built.
- `docs/superpowers/specs/2026-12-21-borderless-window-design.md` — Slice A
  design.
- `docs/superpowers/plans/2026-12-21-borderless-window.md` — Slice A plan.
- `docs/superpowers/plans/2026-12-21-zero-workspace-model.md` — Slice B plan.
- `docs/research/TESSERA_IMPLEMENTATION_LIST.md` — full backlog.
- `docs/research/IMPLEMENTATION_ROADMAP.md` — stage roadmap.
- `docs/research/GPUI_UI_REPLICATION.md` — GPUI parity record.
- `scripts/bundle-sandbox.ps1` — sandbox bundle assembly; its defaults
  assemble the current GPUI bundle.
- `docs/prototype/screenshots/` — older verification captures; fresh GPUI
  screenshots are still needed.

### Data flow

CEF callbacks update mutexed engine state, wake the GPUI shell through
`UiWaker`/`UserEvent`, and the shell reconciles session ↔ engine each frame.
Reconcile must preserve navigation ownership: only navigate CEF when the
session URL changed; pull page-initiated navigations back into the session
without duplicating history.

Before reading `engine/cef.rs`, read the relevant entries in
`docs/knowledge-base/MISTAKES.md`. The critical traps are CEF `preflight()`
before any CEF API, non-activating child-window show flags, navigation
ownership, split/close cleanup, and flushing DB/session before CEF shutdown.

## Build, run, and verification

Load the MSVC environment and clear proxy variables before Cargo commands.
From `prototype/tessera-gpui`:

```powershell
cargo build --offline --release --features sandbox --lib
powershell -File ..\..\scripts\bundle-sandbox.ps1 -Release
.\target\bundled-release\tessera_gpui.exe
```

Plain unsandboxed escape hatch:

```powershell
cargo build --offline --release
.\target\release\tessera-gpui-spike.exe
```

Verification gate after any code change, from each affected crate root:

```sh
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo build --offline --release
```

Use an isolated `$env:LOCALAPPDATA=<temp>` profile for live checks so the
user's running profile is never disturbed. Close any running Tessera before
rebuilding a locked release executable. Never claim a check passed unless it
was run.

The E2E harness lives in-repo at `scripts/tessera-engine-test.ps1`
(Slice E). It drives the GPUI bundle (`-Exe` defaults to
`target/bundled-release/tessera_gpui.exe`) with synthesized Win32
input + screenshots; page-state checks are screenshot-verified
because the GPUI window title is the constant "Tessera". Recreate
notes: `docs/prototype/DEVELOPMENT_REPORT.md` §7.

## Known limits and blockers

- Borderless window follow-ups: sidebar-hidden CEF top-Y offset, maximized
  clipping, snap-popup behavior, and mica/mica-alt contrast need live
  checks; bundle exe icon remains CEF bootstrap's.
- Drag-to-file dots highlight on drag-over (`drag_over::<DraggedTab>` in
  `shell/sidebar.rs:818,857`; live pixel-proven). Isolated live checks use
  `TESSERA_PROFILE_DIR` (DB + CEF cache under one temp dir); fresh-profile
  first paint is screenshot-verified.
- Ads/tracker blocking and cosmetic filtering depend on the bundled uBlock
  Origin Lite extension (see above); per-site ads/cosmetic relaxation is done
  in the extension popup, not in Tessera's Shields panel.
- HTML welcome in-app verification: the detected-browsers push,
  exact-id import resolution, confirmed completion, fonts, and the
  visual pass are implemented and unit/DOM-verified, but the
  isolated-app CDP runs (real import in the running app; every
  screen screenshot in the app) were blocked by a running owner
  Tessera instance holding the session-wide single-instance mutex
  (`Local\Tessera.SingleInstance`, no env bypass). Headless-Chrome
  DOM/screenshot evidence stands in; rerun in-app once no owner
  instance is running.
- Glance/peek is not implemented.
- Developer tools are environment-gated and the live DevTools window is
  unproven because the CEF distribution lacks `devtools_resources.pak`;
  there is no CDP test client.
- WebAuthn/passkeys are blocked by the pinned CEF surface; extensions run
  through Tessera's local WebExtension host (manage in Settings → Extensions).
- In-page autofill UI/capture is incomplete; vault support reaches HTTP auth.
- Native CEF child HWNDs sit above GPUI-drawn content, so shell overlays
  cannot cover web pages. Dialogs hide the child while open.
- No AccessKit page tree. Shell controls still have keyboard-focus gaps.
- CJK IME, 150% DPI, Narrator/NVDA, Windows Hello live prompts, real-site
  login fills, Windows 10, multi-monitor behavior, and live codec decode
  remain human/hardware verification items.
- H.264/AAC live decode is unverified; treat it as unsupported until
  measured. Widevine is not included.
- Environment is verified on one Windows 11 machine at 100% scaling.

## Next slices

1. **Carry-over items**: per-site HTTP-cache purge beyond cookies on
   "Forget this site" (cache is per-context today), and general third-party
   extension compatibility beyond the bundled uBlock Origin Lite/local host
   APIs.
2. **Closure/hygiene**: GPUI live proofs, move the E2E harness into the repo,
   refresh screenshots, and finish repository/doc hygiene.
3. **Daily-driver gaps**: in-page autofill; WebAuthn/DevTools/CDP only if
   their CEF blockers are resolved.
4. **Benchmark gate**: create and run `BENCHMARKS.md` before performance
   claims or experimental low-RAM flags.
5. **R7 production**: reproducible bundle, NSIS installer (owner-chosen
   2026-12-25 over WiX), signing, signed update rehearsal, CI,
   SBOM/dependency checks, and winget.

## Working rules

- Follow `AGENTS.md` for mandatory skill routing, Rust rules, verification,
  and commit discipline.
- Smallest complete change; test-first where behavior changes; never weaken
  or delete tests to make a suite pass.
- No new dependency without checking the current version and lockfile impact.
- No new `unsafe` in the GPUI shell. Any approved `unsafe` elsewhere needs a
  concise `// SAFETY:` comment; `unsafe fn` needs a `# Safety` section.
- No runtime `unwrap`/`expect` for recoverable runtime failures.
- Keep configuration project-local; do not modify global OpenCode config,
  credentials, service registration, or databases.
- Do not reintroduce retired shell, engine, or theme paths. GPUI + CEF are
  the only shipping paths.
- For supplied third-party snapshots, the snapshot's top-level `LICENSE`
  file is authoritative for that local snapshot.
