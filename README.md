<p align="center">
  <img src="assets/logo.png" alt="Tessera logo" width="220">
</p>

<h1 align="center">Tessera 0.1</h1>

<p align="center">
  <strong>Calm. Fast. Yours.</strong><br>
  A CEF-based desktop browser built in Rust for Windows — sidebar-first Zen-style chrome (Spaces, Essentials, splits, command discovery), real Chromium web content, local-first privacy, zero telemetry.
</p>

<p align="center">
  <a href="#download"><img src="https://img.shields.io/badge/release-0.1.0-1ed760?style=flat-square" alt="Release: 0.1.0"></a>
  <a href="#current-state"><img src="https://img.shields.io/badge/status-R0--R6%20complete-1ed760?style=flat-square" alt="Status: R0-R6 complete"></a>
  <a href="#current-state"><img src="https://img.shields.io/badge/engine-CEF%20158.1.1%20attached-0078D6?style=flat-square" alt="Engine: CEF 158.1.1 attached"></a>
  <a href="#requirements"><img src="https://img.shields.io/badge/platform-Windows%2011%20tested-0078D6?style=flat-square" alt="Platform: Windows 11 tested"></a>
  <a href="#building-and-running"><img src="https://img.shields.io/badge/Rust-1.95%2B-orange?style=flat-square" alt="Rust 1.95+"></a>
  <a href="#privacy-and-honesty"><img src="https://img.shields.io/badge/telemetry-none-1ed760?style=flat-square" alt="No telemetry"></a>
</p>

## Download — Tessera 0.1.0 (Windows, unsigned)

**Installer:** `dist/Tessera-0.1.0-setup.exe` — per-user NSIS installer (no admin rights). Build it with `scripts/build-installer.ps1` (needs NSIS 3.x `makensis` on PATH, or set `TESSERA_MAKENSIS`). The installer is **unsigned** (no code-signing cert is configured) — Windows SmartScreen will warn; use it only if you trust the source. It installs to `%LOCALAPPDATA%\Programs\Tessera`, adds Start-menu + desktop shortcuts, and registers an uninstaller (Settings → Apps). Your profile (`%APPDATA%\Tessera`) is kept on uninstall.

**Portable bundle:** also buildable from source (below) — `prototype/tessera-gpui/target/bundled-release/` (~543 MB unpacked). No admin rights needed for either path.

> **Status: 0.1.0.** R0–R6 complete; post-R6 work includes the GPUI cutover, Feature Registry v2, onboarding, Privacy/Shields controls, per-Space CEF isolation, the local WebExtension host with bundled uBlock Origin Lite as the sole ad/tracker + cosmetic blocker, and an opt-in bundled Prism sidecar for accelerated public HTTPS downloads. The GPUI Kit shell and embedded CEF 158.1.1 engine are integrated and verified on Windows 11. Real history, bookmarks, downloads, permissions, session restore, Spaces with isolated CEF request contexts, split view, third-party-cookie blocking, HTTPS-first, fingerprinting reduction, pre-request tracking-parameter stripping with enforced per-site Shields layers, an enforced memory saver, a DPAPI-sealed credential vault with a Windows Hello gate, env-gated DevTools, a first-run Browser-Origin Picker, a Settings Feature Catalog and Extensions manager, Space create/rename/delete, and omnibox feature discovery ship with **22 extension-runtime + 320 browser + 149 GPUI tests** (last full gate 2026-12-27 — rerun before citing; counts move) and live isolated-profile checks (clean exit, crash-marker recovery, onboarding, uBlock Origin Lite DNR/cosmetic/shield popup, Extensions/Privacy toggles, launch verification). This is still an early (0.x) release, not a daily-driver replacement — see [Known limits](#known-limits). Performance validation remains deliberately deferred. On 2026-12-18 the user directed removing Servo entirely and changing the browser to CEF; see [Engine decision record](docs/prototype/ENGINE_COMPARISON.md).

---

## What is Tessera?

Tessera is an attempt to build a calm, fast, private desktop browser from scratch in Rust, with [CEF](https://bitbucket.org/chromiumembedded/cef) (Chromium Embedded Framework) as its rendering engine. It is a working name and not yet trademark-cleared.

Most browsers compete by stacking more features onto the same dashboard-shaped chrome. Tessera's bet is the opposite: a quiet, exact interface where hierarchy comes from typography and spacing rather than colour, tabs and Spaces stay out of the way, and resource-heavy behaviour is honest, measurable and visible. The GPUI shell follows the measured Zen Browser chrome (sidebar-first Spaces, Essential pinned sites, Glance peek, splits, Acrylic-window glass) with Arc/Dia sidebar IA. qutebrowser was researched for low-memory behaviour only. No third-party assets, copy or exact layouts are bundled.

The repository contains:

- **Phase 1 — Sourced knowledge base.** Markdown under [`docs/knowledge-base/`](docs/knowledge-base/README.md) (numbered docs 01–17, competitor/technology research, ADRs, `MISTAKES.md`). Every important claim carries a citation and evidence label; no benchmarks or APIs were invented.
- **R0–R6 implementation plus post-R6 slices.** `prototype/tessera-browser` is the shared core/engine library, and `prototype/tessera-gpui` is the production shell. Together they provide bundled Geist type, Lucide icons, a SQLite profile DB, enforced privacy controls, tab lifecycle, split view, per-Space isolation, tracking-parameter stripping, onboarding/catalog surfaces, and the credential vault.
- **Research libraries.** [`docs/research/`](docs/research/TESSERA_IMPLEMENTATION_LIST.md) (audits, CEF integration notes, peer reviews, Thorium/Ardia/Cra notes, and the merged implementation list) and the knowledge-base research set.

## Screenshots

<p align="center">
  <img src="docs/prototype/screenshots/release/01-web.png" alt="Tessera 0.1 — sidebar-first chrome rendering a web page (local fixture, opaque backdrop)" width="800">
</p>
<p align="center">
  <img src="docs/prototype/screenshots/release/02-settings.png" alt="Tessera 0.1 — Settings (Appearance section, preset pills on one line)" width="800">
</p>

Fresh 0.1 captures (2026-12-27, isolated profile, opaque backdrop for legibility; the default backdrop is Acrylic glass). The Phase 2 set in [`docs/prototype/screenshots/`](docs/prototype/screenshots/) is historical (egui-era chrome) and kept for the development record. Visual rationale: [GPUI_UI_REPLICATION.md](docs/research/GPUI_UI_REPLICATION.md) (§9.4 parity) and the GPUI design skill (`.opencode/skills/tessera-ui-design-system/SKILL.md`).

## Current state

| Area | What works today | Evidence |
| --- | --- | --- |
| Window and chrome | Borderless GPUI window with custom Min/Max/Close + drag region (native bar hidden, "Tessera" taskbar title preserved; plain exe embeds the T icon, bundle exe keeps CEF bootstrap's icon); Acrylic `Blurred` backdrop by default — `TESSERA_BACKDROP=opaque\|mica\|mica-alt` for comparison | Verified live (opaque) + unit tests |
| Tabs and Spaces | Fresh profiles start at zero named workspaces with a built-in default tabs area (global CEF context); optional named Spaces on demand (`+`, Settings → Spaces) with isolated CEF request contexts (IDs survive rename/reorder) via pre-reconcile `sync_space_keys`; existing profiles keep their groups and logins (legacy Studio stays global); file tabs/links into areas via context menu or drag-to-dot (cross-context moves reload); switch/close (`Ctrl+T/W`, `Ctrl+Tab` cycle); pinned tabs; split view (up to 4 panes, divider drag, persists) | Unit tests; legacy-profile restore verified live |
| Sidebar | Collapsible (`Ctrl+B`); Spaces with live tab counts + footer add; Library (bookmarks/history/downloads); engine row; Local profile footer; Essentials/Glance per Zen IA | Verified live |
| Navigation | Omnibox with select-all replacement, paste-and-go, `Esc` restore, ranked suggestions, and disabled-feature discovery; Back/Forward/Reload; per-tab history stacks; scheme allowlist (`http/https/file/data/blob/about`); HTTPS-first upgrade of `http://` main-frame navigations; tracking parameters stripped before load | Verified live + unit tests |
| Web rendering | CEF 158.1.1 renders pages in native child windows (one per web tab, sandboxed via the bootstrap layout); PDF links use CEF's built-in viewer | Verified live |
| Page input | Click, typing, wheel routed to the CEF window; shell shortcuts forwarded from page focus; URL/title/scroll sync back to the shell with navigation ownership (no link-click bounce) | Verified live |
| Privacy engine | Ad/tracker blocking and cosmetic filtering via the bundled uBlock Origin Lite extension (DNR rules + content scripts, observable DNR block counter), third-party cookie blocking (save + send), HTTPS-first, fingerprinting reduction (JS surface narrowing), tracking-parameter stripping (pre-request in `on_before_browse` + shell submission; private/non-http(s)/Shields-exempt hosts pass through), per-host Shields overrides persisted in schema v8 (third-party cookies, referrer, WebRTC, parameter stripping), per-site permission prompts with persisted decisions | Verified live + unit tests |
| Memory saver | Enforced lifecycle: discard idle tabs (browser closed, tab kept), auto-archive stale tabs (searchable Recently-closed), audible/pinned/split/private exemptions, activity protection | Verified live + unit tests |
| Profile DB | `%APPDATA%\Tessera\profile.db` (SQLite, WAL, schema v8): visits + FTS5 search, bookmarks, downloads, permissions, per-site Shields overrides, session blob with rotated backups + crash marker, archive, sealed credentials. Private tabs write nothing. | Verified live (migration + kill/relaunch checks) |
| Downloads | Progress, pause/resume/cancel, open-folder, library page, risky-type gating with explicit confirmation; Mark-of-the-Web preserved. Opt-in Prism sidecar (Settings → Privacy, off by default): eligible public HTTPS GET auto-save downloads hand off to the bundled Prism 1.4.4 helper; everything else stays on CEF | Verified live (CEF path) + unit tests (handoff contract) |
| Credentials | DPAPI-sealed vault (per-user), Windows Hello consent gate, exact-origin matching, vault-backed HTTP auth, per-site delete / clear-all in Settings | Unit tests (incl. live DPAPI round-trip); UI fill pending (see limits) |
| Find / Zoom / Print | Ctrl+F find bar with counts, per-tab zoom, CEF print flow | Verified live |
| DevTools | `show_dev_tools` + CDP port 9222, both only under `TESSERA_DEVTOOLS=1` (off by default) | Unit tests (gate); live window unproven |
| Settings | Appearance, Performance (memory saver enforced), Privacy & security (all toggles enforced), Features (searchable registry catalog with honest non-toggle badges), Spaces (create/rename/delete; read-only Default tabs row), Extensions (installed extensions list, enable/disable, remove, install from file/folder), Engine, About; auto-save; Reset to defaults | Verified live |
| Onboarding | First-run Browser-Origin Picker and preset starting points; existence-only installed-browser detection (no profile reads or network); Skip writes nothing; existing installs migrate silently; re-runnable from Settings → Features | Verified live + unit tests |
| Keyboard shortcuts | `Ctrl+T/W/L/B/R/,`, `Ctrl+Tab`/`Ctrl+Shift+Tab`, `Alt+Left/Right`, `F5`, `Esc`, `Ctrl+F`, `Ctrl+D` bookmark, `Ctrl+=/-/0` zoom, `Ctrl+P` print, `Ctrl+Shift+N` private tab, `F6` cycle pane, plus page-forwarded shell shortcuts | Verified live |

**Not in this build:** in-page form autofill UI + save-on-submit capture (vault reaches HTTP auth only), WebAuthn/passkey authenticator, third-party Chrome/Firefox extension stores or broad extension compatibility beyond the local host's supported APIs, Widevine DRM streaming, sync/accounts, multi-window, auto-update, screen-reader page tree, horizontal tab bar, per-site ads/cosmetic Shields UI beyond the uBlock Origin Lite popup, AI features (by design - never). The 0.1 installer is **unsigned** (no code-signing cert configured).

## Known limits

- **Sandbox:** ON in the bundled layout (`bootstrap.exe` + client DLL; child command lines verified free of `--no-sandbox`). Plain `--no-default-features` builds run unsandboxed as an escape hatch — prefer the bundle.
- **GPU:** hardware compositing by default; `--disable-gpu` only with `TESSERA_DISABLE_GPU=1`. Verified on the dev machine only.
- **Native child windows:** page content is a real child HWND, so shell overlays/tooltips/menus cannot cover it. JS dialogs hide the child while open (focus handed back explicitly).
- **Accessibility:** no page AccessKit tree (version skew); shell controls lack full Tab traversal/focus rings; no Narrator test was run.
- **IME / high-DPI:** real IME composition and 150% scaling were not verified for the CEF build.
- **Media/DRM:** no Widevine (no `widevinecdm` in the CEF distribution; licensing path open — see `docs/research/TESSERA_IMPLEMENTATION_LIST.md`). Open codecs only: VP9/AV1/Opus/WebM as CEF provides (D2 — we do not build Chromium). H.264/AAC decoder strings exist in the pinned `libcef.dll`, but live decode is **unverified** (result channels failed in this build; see `docs/research/G2_CODEC_VERIFICATION.md`) — treat H.264/AAC playback as unsupported until measured.
- **Credentials:** DPAPI protects against other local users, not same-user malware or offline disk theft (see the vault threat model). Form autofill UI and capture-on-submit are not wired yet.
- **DevTools:** window rendering unproven (the CEF distribution ships no `devtools_resources.pak`); no CDP test client.
- **Spaces and permissions:** Spaces have stable IDs (plus durable `legacy_global` identity), rename/delete UI, and isolated CEF request contexts (cookie/storage separation is live). Permission decisions persist Space-scoped through `permission_db_host` in the GPUI shell; private tabs never persist decisions. "Forget this site" fires `ClearSiteDataTask` for the origin in the active tab's Space context (deletes origin cookies; HTTP cache is per-context and is not purged), and removes that Space-scope's stored permission decisions and history visits.
- **Environment:** verified on one Windows 11 machine at 100% scaling.

## Verification

Gate (last full run 2026-12-26 after Task 9; rerun before citing - counts move):

| Check | Result |
| --- | --- |
| `cargo fmt --check` | Passed, exit 0 (all three crates) |
| `cargo clippy --offline --all-targets -- -D warnings` | Passed, exit 0 (all three crates) |
| `cargo test --offline` | **tessera-extensions: 22 passed · tessera-browser: 320 passed · tessera-gpui: 149 passed**, 0 failed |
| `cargo build --offline --release` | Passed (browser release, GPUI `--features sandbox` lib, and `scripts/bundle-sandbox.ps1 -Release`) |
| `scripts/build-installer.ps1` | NSIS 3.13 produced `dist/Tessera-0.1.0-setup.exe` (227.5 MB, unsigned); silent install to a temp dir verified (sidecar + extension + uninstaller present, installed copy launches and stops cleanly) |
| Live isolated-profile runs | Split renders + survives relaunch; force-kill leaves `clean_exit=0` and relaunch recovers the session; clean exit sets `clean_exit=1` and rotates backups; schema migrates to v8; release bundle + isolated launches exit cleanly; uBlock Origin Lite DNR blocking, cosmetic content scripts, shield popup, and Extensions/Privacy toggle status verified with clean WM_CLOSE |

- **Executable:** `tessera_gpui.exe` (CEF bootstrap) + `tessera_gpui.dll` client + CEF runtime beside it (~543 MB unpacked bundle incl. bundled uBlock Origin Lite and the Prism sidecar; gitignored — rebuild per [Building and running](#building-and-running), or install via the NSIS setup above).
- **History:** Phase 2 evidence in [Development Report](docs/prototype/DEVELOPMENT_REPORT.md); R0–R6 and post-R6 evidence in git commits and `docs/prototype/CEF_HANDLER_PROBES.md`.

## How it works

The browser is two Cargo packages: the GPUI shell (`prototype/tessera-gpui`, production shell since 2026-12-21) and the shared core/engine library (`prototype/tessera-browser`). Live status and architecture detail live in [`CONTEXT.md`](CONTEXT.md) (canonical owners below — this section is a summary, not a duplicate).

```mermaid
flowchart TD
    MAIN["tessera-gpui - GPUI Kit shell<br/>Zen chrome, internal pages"] --> ENGINE["engine - CEF 158.1.1<br/>windowed child HWND per tab"]
    MAIN --> CORE["core - Spaces, tabs, history,<br/>omnibox parsing, settings, vault"]
    ENGINE -->|"title / URL / navigations"| CORE
    MAIN -->|"sync_space_keys + reconcile"| ENGINE
    ENGINE -->|"native child window<br/>over content rect"| MAIN
    CORE --> STORE["%APPDATA%/Tessera/profile.db<br/>SQLite WAL, schema v8"]
    CORE --> SETTINGS["%APPDATA%/Tessera/settings.json<br/>schema v2, atomic write"]
    MAIN --> PLATFORM["platform - paths, single-instance"]
    ENGINE -.->|"UserEvent channel"| MAIN
```

- **One window, two surfaces:** the GPUI shell paints the chrome and internal pages; CEF renders each web tab in its own native child HWND over the content rect (CEF runs its own UI thread and helper processes). Split view subdivides the content rect into per-pane child windows.
- **Engine/session sync:** Omnibox submissions and Back/Forward are reconciled into CEF before painting; CEF URL/title/navigation events sync back without duplicating history or overwriting a freshly submitted URL (navigation ownership — see `MISTAKES.md` entries 30–39 and 53). Per-frame reconcile first syncs tab→Space isolation keys (private tabs excluded; the legacy Space yields an empty key and stays global), then reconciles browsers.
- **Input routing:** pointer/wheel/keyboard input goes to the CEF child window natively; shell shortcuts pressed while the page has focus are forwarded by CEF's keyboard handler to the shell; clicking the omnibox returns focus to chrome, clicking the page returns it to content.
- **Privacy enforcement points:** resource handler (uBlock Origin Lite extension DNR rules + third-party-cookie filter), `OnBeforeBrowse` (scheme allowlist, HTTPS-first, and pre-request tracking-parameter stripping with Shields `disable_param_stripping` exemptions), load handler (fingerprinting reduction + WebRTC relay-only patch), permission handler (persisted decisions with Space-scoped host keys; private tabs session-only), request handler (cert errors hard-blocked; vault-backed HTTP auth), and shell submission (tracking parameters removed before navigation). Baseline CEF switches keep only verified flags (`--disable-background-networking`, `--no-pings`, `--disable-sync`); experimental memory flags stay gated behind benchmarks.
- **Design rules:** Zen glass tokens over the Acrylic window backdrop (Tarn Solid dark/light + 10% Space tint), measured density contract (Comfortable tab row 36.0 / title 13.0; Compact 28.0 / 12.0; toolbar 0.0 in both — no top strip), bundled Geist typography, Lucide-only icons, flat surfaces, restrained motion, and honest copy. Design tokens live only in `prototype/tessera-gpui/src/theme.rs`.
- **Explicit engine (no silent substitution):** CEF is the linked web engine, chosen by the user on 2026-12-18 when Servo was removed (see [Engine decision record](docs/prototype/ENGINE_COMPARISON.md)). `--engine=servo`/`webview2` fail with an explicit removal error instead of silently changing engines.

## Privacy and honesty

- **No telemetry, no account, no cloud.** The shell itself makes no background network requests. Crash reporting is not wired (opt-in only, when built).
- **Web requests only through CEF** when pages are loaded.
- **No fake data.** No invented blocked-request counts, download speeds, history entries, bookmarks, profiles or memory savings. Counters shown are real (extension DNR blocks this session; archive/recall counts from the DB).
- **Every visible toggle does something.** Memory saver, ad blocking, third-party cookies, HTTPS-first, fingerprinting, and tracking-parameter stripping are enforced; settings copy says how, and known limits are stated plainly.
- **Local profile only.** `%APPDATA%\Tessera\` (settings + profile.db) and `%LOCALAPPDATA%\Tessera\cef-cache`. Private tabs write nothing to disk.
- **Honesty boundaries (never claimed):** no bundled Tor onion routing, no Safe Browsing (none), no crash-upload servers (local only), no Widevine, no MV3/WebAuthn — and no unmeasured RAM/speed numbers.

## Requirements

| | |
| --- | --- |
| **OS (tested)** | Windows 11 Pro, build 26300, x64. Windows 10 22H2 is planned and untested. |
| **Runtime (prebuilt exe)** | Windows with a working GPU display stack (Direct3D 11 for GPUI), plus the CEF runtime files beside the exe. Network access is needed only for web pages. |
| **Build from source** | Rust `rust-version = "1.95"` or newer (verified with 1.100.1), Cargo, MSVC toolchain on Windows (load `vcvars64.bat`; CEF's wrapper builds with CMake). Release build takes ~1–3 minutes on this host. Fonts and icons are embedded. Offline builds work once dependencies are cached. |
| **Tested on** | One Windows 11 machine at 100% scaling. High-DPI/150%, Windows 10, multi-monitor drag and snap layouts untested. |

## Building and running

Bundled (sandboxed) — recommended:

```powershell
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && set' |
  ForEach-Object { if ($_ -match '^([^=]+)=(.*)$') { Set-Item -Path "Env:$($Matches[1])" -Value $Matches[2] } }
$env:HTTP_PROXY=$null; $env:HTTPS_PROXY=$null; $env:ALL_PROXY=$null   # + lowercase variants
cd prototype\tessera-gpui
cargo build --offline --release --features sandbox --lib
powershell -File ..\..\scripts\bundle-sandbox.ps1 -Release   # defaults target this GPUI bundle
.\target\bundled-release\tessera_gpui.exe
```

Plain (unsandboxed escape hatch): in `prototype\tessera-gpui`, `cargo build --offline --release`, then run `target\release\tessera-gpui-spike.exe`.

Installer (0.1, unsigned NSIS, per-user):

```powershell
# Prereq: NSIS 3.x — winget install NSIS.NSIS  (or set $env:TESSERA_MAKENSIS)
powershell -File scripts\build-installer.ps1   # -> dist\Tessera-0.1.0-setup.exe
```

`target/` is git-ignored; the assembled bundle lives in `prototype/tessera-gpui/target/bundled-release/` (gitignored; `libcef.dll` alone exceeds GitHub's file limit). Isolate test launches with `$env:LOCALAPPDATA=<temp dir>` so the running profile is never disturbed.

## Repository structure

```text
continue/
├── docs/
│   ├── knowledge-base/               # Phase 1: numbered docs 01-17 + research/ + ADRs + MISTAKES.md
│   ├── research/                     # audits, CEF integration, peer reviews, Thorium/Ardia/Cra, implementation list
│   └── prototype/
│       ├── DESIGN_DIRECTION.md       # historical Phase 2 record
│       ├── DEVELOPMENT_PLAN.md       # Phase 2 plan + Servo/CEF pivot addenda
│       ├── DEVELOPMENT_REPORT.md     # Phase 2 verified scope, evidence, hashes, gaps
│       ├── ENGINE_COMPARISON.md      # CEF decision record, limits, E2E status
│       ├── CEF_HANDLER_PROBES.md     # handler probe evidence (M1+)
│       └── screenshots/              # Phase 2 captures (historical)
├── scripts/                              # bundle-sandbox.ps1, build-installer.ps1, shutdown-harness.ps1
├── reference/                            # tarn-ui/ non-compiling snapshot (provenance only)
├── assets/                               # logo.png (transparent T), app-icon.png, app.ico
├── prototype/
│   ├── tessera-gpui/                     # production GPUI shell (Zen chrome)
│   │   ├── Cargo.toml / Cargo.lock
│   │   └── src/                          # lib.rs run + RunWinMain, main.rs, shell/ modules, theme.rs
│   └── tessera-browser/                  # shared core/engine library (rlib)
│       ├── Cargo.toml / Cargo.lock
│       ├── assets/fonts/                 # Geist TTFs + OFL.txt + LICENSE.txt
│       ├── tests/fixtures/               # local interaction test page (E2E harness)
│       └── src/
│           ├── lib.rs                    # core + engine + platform (no shell)
│           ├── core/                     # tabs, Spaces, history, settings, storage (SQLite), vault (DPAPI/Hello), links/shields
│           ├── engine/                   # CEF backend + focus state + geometry helpers
│           └── platform/                   # app-data paths, single-instance, OS info, browser detection
├── .opencode/                            # project-local agent configuration and skills
├── AGENTS.md / CONTEXT.md / docs/agent-resources.md / docs/research/ANTI_SLOP_WEBSITES.md
└── README.md
```

## Roadmap

R0–R6 are complete, followed by the GPUI cutover + egui retirement, anti-bloat Feature Registry v2, onboarding/catalog/Spaces, Phase 6 privacy core, and per-Space CEF context isolation with durable legacy identity (2026-12-21–25). Post-R6 privacy slices wired Shields layer controls, clean copy-link, the letterbox viewport, and Space-scoped permission hosts. Tasks 5–9 added the local WebExtension host and made bundled uBlock Origin Lite the sole ad/tracker + cosmetic blocker (built-in EasyList/adblock removed 2026-12-26), with Settings → Extensions and shield-popup UI verified live. Remaining work: owner-gated performance validation and R7 production packaging; live DevTools window, in-page form autofill, WebAuthn, and broad third-party extension compatibility remain gated/unsupported. Full backlog: [`docs/research/TESSERA_IMPLEMENTATION_LIST.md`](docs/research/TESSERA_IMPLEMENTATION_LIST.md); stage plan: [`docs/research/IMPLEMENTATION_ROADMAP.md`](docs/research/IMPLEMENTATION_ROADMAP.md).

| Stage | Scope | Status |
| --- | --- | --- |
| R0 | Baseline honesty & safety (certs, downloads, shutdown, single-instance) | **Done** |
| R1 | Data foundation (profile DB, request contexts, private mode, permissions) | **Done** |
| R2 | Engine hardening (sandbox bundle, GPU, find/zoom/print, scheme allowlist) | **Done** |
| R3 | Ad/tracker blocking + downloads UI | **Done** |
| R4 | Tab lifecycle (freeze/discard, archive), split view, session hardening, per-Space isolation | **Done** |
| R5 | DevTools (env-gated) + CDP groundwork | **Partial** (harness + live DevTools window pending) |
| R6 | Identity & privacy depth (vault, Hello gate, cookie/HTTPS/fingerprint enforcement, per-site controls) | **Done through step 10** (WebAuthn + form-autofill UI pending) |
| — | Post-R6 GPUI, onboarding/catalog, Spaces, Phase 6 privacy core, isolation, local extension host + bundled uBlock Origin Lite | **Done through Task 9** (uBlock Origin Lite is the sole ad/tracker + cosmetic blocker; third-party Chrome/Firefox extension stores remain unsupported) |
| — | Performance validation (1-vs-10-tab baseline) | Deferred by owner direction |
| R7 | Production (installer/MSIX, signing, updater, CI) | **0.1 installer done** (unsigned NSIS); signing/updater/CI pending |

## Documentation

- [CONTEXT.md](CONTEXT.md) — canonical current-state/status owner (architecture map, traps, delete-zone history). When this README and CONTEXT disagree on current state, CONTEXT + code win.
- [Knowledge base index](docs/knowledge-base/README.md) — sourced research and design record.
- [Phase 2 Development Report](docs/prototype/DEVELOPMENT_REPORT.md) — verified scope, commands, executable hash, gaps.
- [GPUI UI Replication](docs/research/GPUI_UI_REPLICATION.md) — current Zen-chrome parity record (§9.4).
- [Development Plan](docs/prototype/DEVELOPMENT_PLAN.md) — executed plan + Servo/CEF pivot addenda.
- [Engine Comparison / Decision Record](docs/prototype/ENGINE_COMPARISON.md) — CEF pivot record, configuration, limits, E2E status (benchmarks not measured).
- [Implementation List](docs/research/TESSERA_IMPLEMENTATION_LIST.md) — merged backlog from Thorium/Ardia/Cra, the feature checklist, the review bundle, and repo research.
- [Credential Vault Threat Model](docs/knowledge-base/17_CREDENTIAL_VAULT_THREAT_MODEL.md) — R6 vault adversaries, design, residual risks.
- [ADR-0002: Embedding and compositing](docs/knowledge-base/decisions/ADR-0002-EMBEDDING-AND-COMPOSITING.md).
- [Mistakes log](docs/knowledge-base/MISTAKES.md) — bugs hit and fixes.

### How claims are labelled

Claims carry evidence labels: **Verified** (measured on real hardware by this project, or read in official documentation), **Reported** / **Vendor claim** (third-party statement, not reproduced here), and **Recommendation** / **Planned** (proposed, not built).

## Frequently asked questions

**Is Tessera a working browser right now?**
It is a working 0.1 release: it loads and renders web pages through CEF inside a custom Rust shell, with real storage, privacy enforcement, memory management and credentials, and installs via the unsigned NSIS setup above. It is not yet a daily-driver replacement — form autofill, WebAuthn, broad third-party extension compatibility, DRM streaming, auto-update and screen-reader support are incomplete (see [Known limits](#known-limits)).

**What happens if I type a URL or search?**
Internal `tessera://` addresses open GPUI shell pages. Web addresses, bare domains and search queries load in the active tab's CEF child window (searches open a DuckDuckGo search URL). With HTTPS-first on (default), `http://` page addresses upgrade to `https://` before loading; tracking parameters (e.g. `utm_*`, `fbclid`, `gclid`) are stripped pre-request for main-frame http(s) navigations unless the tab is private or the host has a Shields param-stripping exemption.

**Does it secretly use WebView2, Gecko or WebKit?**
No. This build links only CEF as its web engine, chosen explicitly by the user on 2026-12-18 when Servo was removed (see the [Engine decision record](docs/prototype/ENGINE_COMPARISON.md)). Servo and WebView2 backends are gone; passing `--engine=servo` or `--engine=webview2` fails with an explicit removal error.

**Can I use it as my daily browser?**
Not yet. Storage, privacy, memory and credentials work, and 0.1 installs via the unsigned NSIS setup, but tab crash isolation beyond CEF defaults, form autofill, WebAuthn, broad third-party extension compatibility, DRM, auto-update and accessibility still need work.

**Are the privacy switches real?**
Two different things share the name, so be precise: **global toggles** (ad/tracker blocking via the bundled uBlock Origin Lite extension, third-party cookies, HTTPS-first, fingerprinting, memory saver, tracking-parameter stripping) are enforced today. **Per-site Shields overrides** are persisted (schema v8) and all four engine layers (third-party cookies, referrer trimming, WebRTC relay-only, parameter stripping) are enforced from Settings → Privacy, which also reports the live blocker status. Per-site ads/cosmetic relaxation is handled in the uBlock Origin Lite popup opened from the sidebar shield icon. Settings → Extensions lists, enables/disables, removes, and installs local extensions through the extension host.

**Does split view persist?**
Yes — panes, focus and divider ratio serialize with the session and restore after restart (with id remapping). Splits clear when you switch Spaces or close panes down to one.

**Does it collect any data?**
No telemetry, analytics or accounts exist in the shell. Nothing leaves the device except the web pages you visit (through CEF) — there is no crash upload, ping, or background check.

**Will it support Chrome extensions?**
It supports a bounded local WebExtension host rather than full Chrome extension compatibility: the bundled uBlock Origin Lite runs live (DNR network blocking, cosmetic content scripts, popup UI), and Settings → Extensions installs/enables/disables/removes local packages. Chrome/Firefox web stores and broad third-party extension compatibility are not claimed.

**What about Bitwarden or 1Password?**
Tessera's local extension host is verified with the bundled uBlock Origin Lite; third-party password-manager extensions are not verified and Chrome/Firefox web stores are unsupported. Use Tessera's built-in vault instead (DPAPI-sealed, Windows Hello-gated; Settings → Privacy → "Saved sign-ins") and import your existing vault's CSV export — Chrome, Edge, Firefox, Bitwarden and 1Password CSV formats are detected automatically, and non-login items (notes, cards) are skipped. Clear the plaintext CSV from your clipboard/downloads afterwards.

**Who made the fonts and icons?**
Geist by The Geist Project Authors / Vercel under SIL OFL 1.1 (`assets/fonts/OFL.txt`, `LICENSE.txt`). Icons are Lucide (embedded SVGs in the GPUI shell) under ISC (Feather-derived icons MIT).

## Licensing

Tessera's own code and documentation are licensed under the **Apache License 2.0** (see [`LICENSE`](LICENSE) and [`NOTICE`](NOTICE)). The name "Tessera" is provisional pending a trademark search before public launch. Third-party material keeps its own terms:

- **CEF (Chromium Embedded Framework)** - BSD-3-Clause terms for CEF itself; Chromium runtime components keep their upstream licences. Linked as the `cef` crate (`=158.1.1`; CEF 158.0.7 binary distribution).
- **uBlock Origin Lite** - GNU General Public License v3, bundled unmodified as a separate extension payload under `assets/extensions/ublock-origin-lite/` (provenance and source SHA-256 in `assets/extensions/README.md`).
- **Geist fonts** - SIL Open Font License 1.1 (`prototype/tessera-browser/assets/fonts/OFL.txt` and `LICENSE.txt` beside the TTFs).
- **Lucide icons** (embedded SVGs) - ISC; Feather-derived icons MIT.
- **Prism download manager (bundled sidecar)** - MIT for Prism's own code; the 0.1 bundle ships `prism.exe` + `prism-native-host.exe` (v1.4.4 portable, checksum-pinned in [`assets/prism/README.md`](assets/prism/README.md)) as a separate helper process, not linked into Tessera. Its bundled/downloaded components (yt-dlp, ffmpeg, …) keep their own licences (upstream `THIRD_PARTY.md`).
- **Other Rust dependencies** - exact versions and licences are pinned in `Cargo.lock`; see [`NOTICE`](NOTICE) for the principal components.
- **Research and competitor names** - cited for analysis only; trademarks belong to their respective owners.
