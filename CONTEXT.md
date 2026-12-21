# Tessera — AI Context (read this first)

Single-file handoff for any AI/human picking up this repo. Last updated
2026-12-21 (HEAD `5e29259`, R0–R6 complete; egui deleted, GPUI-only
shell; step 5 welcome/catalog/Spaces/Enable-rows landed; performance
validation + R7 intentionally deferred). If older docs (`docs/PHASE_2_PROTOTYPE.md`,
knowledge-base ADRs) conflict with this file on the engine choice, **this file
and `docs/prototype/ENGINE_COMPARISON.md` win**: on 2026-12-18 the user
directed "remove everything Servo, change it to CEF," superseding the original
Servo plan. Everything else in those docs (verification, honesty, evidence
rules) still stands.

## The idea

Tessera is a calm, fast, private desktop browser prototype written in Rust for
Windows. The bet: a quiet, exact interface where hierarchy comes from
typography and spacing rather than colour, with tabs + Spaces sidebar-first
(Arc/Dia/Zen-informed; qutebrowser researched for low-memory behaviour only —
no third-party assets, copy, or layouts are bundled; "Tessera" is an
uncleared codename).

Non-negotiable design rules (see `docs/prototype/DESIGN_DIRECTION.md`):

- **Pure Black system:** neutral palette only (`R=G=B`, unit-tested contrast),
  bundled Geist type (OFL), Lucide icons, flat surfaces, no gradients/glows/
  coloured shadows/accent hues, 0.16s motion (0s with Reduce motion).
- **Honesty over claims:** settings that are policy-only say so in the UI;
  no invented blocked counts, speeds, or memory savings; knowledge-base
  claims are cited and evidence-labelled; never fabricate benchmarks/APIs.
- **One native window:** undecorated custom chrome (merged title/tab bar,
  drag, min/max/close), sidebar with Spaces (Studio/Research/Personal) and
  Library placeholders, omnibox with select-all replacement and paste.

## What exists now

- **Shell:** the GPUI (gpui-kit) shell in `prototype/tessera-gpui` —
  Zen-chrome `BrowserShell` over the `tessera-browser` core/engine
  library. The egui shell was **retired 2026-12-21** (owner decision;
  source remains in git history). Tabs/Spaces with per-tab history,
  back/forward/reload, shortcuts (`Ctrl+T/W/L/B/R`, `Ctrl+Tab`/
  `Ctrl+Shift+Tab`, `Alt+Left/Right`, `F5`, `Esc`).
- **Internal pages** (`tessera://newtab|settings|engine|bookmarks|history|
  downloads|engine-pending`) are always shell-drawn, never sent to the engine.
  Settings persist to `%APPDATA%\Tessera\settings.json` (schema v2, atomic
  write). Memory-saver is enforced (R4a discard/auto-archive). Privacy
  toggles are enforced (R3/R6: adblock, third-party cookies, HTTPS-first,
  fingerprinting reduction).
- **Profile DB** (`%APPDATA%\Tessera\profile.db`, schema v8): visits/FTS5,
  bookmarks, downloads, permissions, session blob (+rotated backups,
  archive, meta/crash marker), sealed DPAPI credentials. Spaces carry
  stable ids (F1) plus a durable `legacy_global` flag (exactly one
  Space — the seeded Studio — persisted in the session blob).
  Per-Space CEF contexts are live: GPUI reconcile syncs
  tab→`id:<n>` keys (`sync_space_keys`) before reconciliation;
  private tabs never sync a persistent key and always use the
  ephemeral context; the legacy Space yields an empty key and
  stays on the global context (existing cookies/storage valid).
  Permission scoping is **not** yet wired to those keys in the
  GPUI/CEF paths (`permission_db_host` has no production caller),
  so claim cookie-context separation only, not permission
  separation. Split view (R4b) works and persists. DevTools/CDP is
  env-gated (`TESSERA_DEVTOOLS=1`).
- **Step 5 surfaces (2026-12-21):** first-run welcome overlay
  (existence-only browser detection, preset/origin starting points,
  Skip writes nothing, existing installs migrated silently),
  Settings → Features catalog (searchable registry v2, honest
  non-toggle badges), Settings → Spaces (create/rename/delete,
  id-keyed), sidebar footer **+**, omnibox “Enable <feature>”
  discovery rows (reserved suggestion slot, private-tab suppressed).
  Horizontal tab bar is **not built** (Chrome/Edge pack says so
  honestly). Deferred: permission-host wiring, native WS_POPUP
  command palette (Enable rows live in the sidebar suggestion panel).
- **Web engine: CEF only.** `cef 158.1.1` crate (CEF 158.0.7 binaries), one
  windowed native child HWND per web tab inside the content rect,
  `multi_threaded_message_loop=1`, helper processes are the same exe
  (`--type=...`), profile/cache at `%LOCALAPPDATA%\Tessera\cef-cache`.
  Sandbox is ON in the bundled layout (bootstrap.exe +
  `tessera_gpui.dll` from `prototype/tessera-gpui --features sandbox`;
  child command lines verified free of `--no-sandbox`); the plain
  GPUI binary builds with `no_sandbox=1` as escape hatch.
  Hardware GPU is attempted by default (`--disable-gpu` only with
  `TESSERA_DISABLE_GPU=1`). `--engine` accepts only `cef`/`chromium`/
  omitted; `servo` and `webview2` fail with explicit removal errors
  (never silent substitution).
- **Delivered bundle:** the GPUI sandbox bundle (CEF bootstrap +
  `tessera_gpui.dll` client + CEF runtime files, ~443 MB total;
  `libcef.dll` alone is 302 MB, over GitHub's limit — all runtime
  artifacts are gitignored). Rebuild with
  `cargo build --release --features sandbox --lib` in
  `prototype/tessera-gpui` +
  `docs/prototype/bundle-sandbox.ps1 -Release -SourceRoot .\prototype\tessera-gpui -DllName tessera_gpui.dll -ExeName tessera_gpui.exe`.
  The stale egui bundle still sitting in `docs/prototype/bin/` is
  replaced on the next refresh.

## Architecture map

- `prototype/tessera-gpui/src/` — the production GPUI shell: `lib.rs`
  (`run` + sandbox-bundle `RunWinMain` export), `main.rs` (thin plain
  bin), `shell/` modules (`mod.rs` state/actions/tests, `sidebar.rs`,
  `toolbar.rs`, `pages.rs`, `dialogs.rs`, `find.rs`, `toasts.rs`,
  `welcome.rs`), `theme.rs` (Zen glass tokens), `assets.rs`,
  `tarn_icon.rs`. `#![deny(unsafe_code)]` at the lib root.
- `prototype/tessera-browser/src/lib.rs` — rlib only: `core`, `engine`,
  `platform`; re-exports `UserEvent`. No shell code remains here.
- `engine/mod.rs` — CEF-only facade: `Engine` (wraps `CefEngine`),
  `validate_engine_selection`, `UserEvent`, `UiWaker` (engine→shell
  transport over the GPUI host's channel; wakes + forwarded
  `ShellShortcut`s), `ActiveViewState`, `same_url`. No `unsafe` here.
- `engine/cef.rs` — all CEF FFI (`#[allow(unsafe_code)]`): per-tab browsers as
  child HWNDs on CEF's UI thread, life-span/load/focus/keyboard handlers,
  create/navigate/reload/close/apply tasks, reconcile+sync, shutdown.
  `preflight()` must run before **any** CEF API in every process (API pin).
  The GPUI host feeds focus via the `host_focus_changed` seam.
- `engine/focus.rs` — `FocusState`: page keyboard only when window focused,
  owner is Page, and no chrome widget focused.
- `core/mod.rs` — `Session`/`Space`/`Tab`, history, omnibox parsing,
  `title_for_url_with_engine`, engine→session sync (canonical URL compare,
  no duplicate history). `core/settings.rs` — persisted settings.
- `platform/mod.rs` (settings path, OS info).

Data flow: CEF callbacks (UI thread) → mutexed `SharedState` → `UiWaker` →
`UserEvent::EngineWake/EngineShortcut` → redraw. Per frame, reconcile runs
before *and* after sync; navigation ownership is the subtle part (below).

## Build & run (exact)

```powershell
# Load MSVC env first (cef-dll-sys builds a C++ wrapper with CMake;
# project-local .cargo/config.toml + cmake/msvc_dynamic_runtime.cmake force /MD CRT)
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && set' |
  ForEach-Object { if ($_ -match '^([^=]+)=(.*)$') { Set-Item -Path "Env:$($Matches[1])" -Value $Matches[2] } }
$env:HTTP_PROXY=$null; $env:HTTPS_PROXY=$null; $env:ALL_PROXY=$null   # + lowercase variants
cd prototype\tessera-gpui
cargo build --offline --release --features sandbox --lib
powershell -File ..\..\docs\prototype\bundle-sandbox.ps1 -Release -SourceRoot .\prototype\tessera-gpui -DllName tessera_gpui.dll -ExeName tessera_gpui.exe
.\target\bundled-release\tessera_gpui.exe   # sandboxed bundle (bootstrap + client DLL)
# Plain direct binary (unsandboxed escape hatch): cargo build --offline --release
```

- Toolchain: `rust-version = "1.95"`, verified with rustc/cargo 1.100.1.
- A first run of a *new exe path* may trigger the Windows Firewall prompt on
  network-heavy sites (Roblox did) — it lives on the secure desktop; only a
  human click (Allow/Cancel) dismisses it, synthetic clicks cannot.
- Two instances sharing the default CEF profile conflict: isolate tests with
  `$env:LOCALAPPDATA=<temp dir>` before launching.

## Verification

Gate after any code change, from `prototype/tessera-browser` (VS env loaded):

```sh
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline        # 186 browser + 87 GPUI tests (2026-12-21; rerun, don't cite stale)
cargo build --offline --release
```

E2E harness: 21 checks (startup, local page via omnibox paste, click, omnibox
isolation, page focus/typing, wheel, reload, Alt+Left/Right, Ctrl+T,
example.com, tab cycling, `tessera://engine`/`settings`, paste nav, sidebar
toggle, maximize/restore, custom close exit 0 + no leftovers). The script
lives **outside the repo** at `%TEMP%\opencode\tessera-engine-test.ps1`
(rewritten 2026-12-18 after the original was lost in a Temp clear; recreate
from `DEVELOPMENT_REPORT.md` §7 if gone). It serves
`tests/fixtures/test-page-stage1b.html` via `python -m http.server 8765`.
Screenshots: `docs/prototype/screenshots/01-14*.png`. Result at last full run:
21/21 (a 20/21 run was solely the leftover count including a concurrently
running user instance). Never claim untested results; never weaken tests.

## History & decisions (short)

1. **Phase 1:** sourced knowledge base (`docs/knowledge-base/`, 37 md files:
   core docs, competitor research, ADRs, `MISTAKES.md`). ADR-0002: Servo
   "conditional go" from the Stage 1b spike.
2. **Servo build:** shell + Servo 0.9.0 integrated (`65fa5ff`, 21/21 E2E).
   Servo code survives only in git history.
3. **CEF pivot (2026-12-18, `8dfc598`):** user directed removing Servo
   entirely (backend, deps, `spikes/` ~21 GB, downloaded crates purged from
   the local registry) and switching to CEF. The planned RAM/CPU comparison
   was **not** run — no benchmark numbers exist; see
   `docs/prototype/ENGINE_COMPARISON.md`. WebView2 backend (untested) removed
   in the same change.
4. **Fixes since:** link-click bounce (`a8c02ca`, navigation ownership below),
   closed-tab orphan HWND (`bb1e16a`), clean CEF shutdown sequence (entries
   30-39 in `MISTAKES.md` are the detailed trap log — read before touching
   `cef.rs`).
5. **R0–R6 (2026-12-19/20):** safety/data/engine/daily-driver foundation
   (R0 `618b69a`–R3), tab lifecycle + split view + session hardening +
   per-Space isolation (R4 `9641ceb`–`a70d48a`), env-gated DevTools and
   the R6 vault/privacy stack through step 10 (`b655686`). Deferred by
   owner direction: performance validation (before R7) and R7 production
   packaging. Known partials: no WebAuthn authenticator, no in-page form
   autofill UI/capture flow, no CDP test client, OSR previews unbuilt.
6. **Step 5 (2026-12-21):** anti-bloat foundation + first-run surfaces:
   registry v2 (`1d5dd77`), master prompt in `AGENTS.md` (`6ec9d60`),
   settings/welcome helpers (`0029b0f`), browser detector (`5e0ab45`),
   core Space CRUD (`e4ac1b9`), welcome overlay (`76e70fa`), Feature
   Catalog (`ff4bd2b`), Spaces UI (`c46ae88`), Enable rows (`5e29259`).
   Earlier same-day: egui deleted/GPUI cutover (`f9f9c57`), Zen-guide
   chrome (`5cc931d`–`713b45a`), bundle defaults (`0badbe1`), shell
   split (`9439a54`), doc sync (`7b89d53`).

## Traps (hard-won; see MISTAKES 30-39)

- **API pin first:** CEF 148+ needs `api_hash(CEF_API_VERSION_LAST)` before
  any CEF call, including `--type=` helpers — `main.rs` calls
  `engine::cef::preflight()` unconditionally, before everything.
- **Child windows:** show with `SW_SHOWNOACTIVATE` (`SW_SHOW` steals focus);
  parent-is-foreground counts as focused (winit loses focus to the child).
- **Reload scroll:** Chromium preserves scroll across `reload()`;
  `reset_scroll_on_load` + JS `scrollTo(0,0)` on main-frame `on_load_end`.
- **Navigation ownership:** reconcile must only navigate when the *session*
  URL changed (`last_session_url` + `should_navigate_to_session`); page-
  initiated navigations are pulled in by sync. Getting this backwards was
  the every-link-bounces bug.
- **Tab switching:** internal-page tabs keep their CEF browser hidden (not
  dropped — dropping hung the harness). Closed tabs: hide in `CloseTabTask`
  + destroy HWND in `do_close` mid-run.
- **Shutdown:** `do_close` returns 1; wait for per-tab `do_close`, destroy
  the top-level parent, wait `on_before_close`, then `cef::shutdown()` on the
  main thread. 5s fallback logs + `process::exit(0)` (exit code is always 0;
  clean path is usual but racy in release — pre-existing).
- **Known limits:** plain-binary builds (`--no-default-features`) run
  unsandboxed — use the bundled layout for sandboxing; GPU path
  verified on the dev machine only; popups are managed tabs (verified
  in M1 probes); no AccessKit page tree; tab title can lag the page
  title after link navigations (cosmetic); IME/150% scaling untested;
  no extensions/media yet; no WebAuthn authenticator or in-page form
  autofill (vault reaches HTTP-auth only); DevTools window rendering
  unproven (no `devtools_resources.pak` in the CEF distribution);
  per-Space permission scoping not yet wired (`permission_db_host`
  has no production caller — contexts are separated, permission
  rows are not yet Space-scoped in GPUI/CEF paths); horizontal
  tab bar not built; settings pointer-only controls lack keyboard
  focus/roles (app-wide pattern).

## Repo map

- `CONTEXT.md` (this file) · `AGENTS.md` (agent rules; engine clause
  superseded) · `README.md` (public overview, screenshots, roadmap)
- `docs/knowledge-base/` — Phase 1 research + ADRs + `MISTAKES.md`
- `docs/prototype/` — `DEVELOPMENT_REPORT.md` (verified scope/gate/hashes),
  `DEVELOPMENT_PLAN.md` (incl. CEF pivot addendum §11), `ENGINE_COMPARISON.md`
  (decision record + limits), `DESIGN_DIRECTION.md`, `bin/` (exe + runtime,
  gitignored), `screenshots/`, `logs/` (gitignored)
- `prototype/tessera-browser/` — the crate (`src/`, `assets/fonts/`,
  `tests/fixtures/`, `.cargo/`, `cmake/`)
- `.opencode/skills/` — project-local skills incl. `analyzing-video`
  (with `WINDOWS.md` for Git Bash/python3-shim notes) · `spikes/` deleted
  2026-12-18 (git history only)

## How to continue

R0–R6 are complete (`docs/research/IMPLEMENTATION_ROADMAP.md`); next by
plan is performance validation (1-vs-10-tab baseline, owner-gated), then
R7 production (installer/MSIX, signing, updater, CI). Sensible engineering
steps before that: WebAuthn authenticator wiring, in-page autofill UI +
capture-on-submit, CDP-driven E2E client, title-sync lag. Conventions:
smallest complete change; explain every `unsafe` with `// SAFETY:`; no
runtime `unwrap`/`expect` (two documented exceptions: glutin
config-picker closure, tests); commit + push per change.
