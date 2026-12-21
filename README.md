<p align="center">
  <img src="assets/logo.png" alt="Tessera logo" width="220">
</p>

<p align="center">
  <img src="docs/prototype/screenshots/01-newtab.png" alt="Tessera new tab page" width="820">
</p>

<h1 align="center">Tessera</h1>

<p align="center">
  <strong>Calm. Fast. Yours.</strong><br>
  A CEF-based desktop browser built in Rust for Windows — a calm GPUI shell, real Chromium web content, local-first privacy.
</p>

<p align="center">
  <a href="#current-state"><img src="https://img.shields.io/badge/status-R0--R6%20complete-1ed760?style=flat-square" alt="Status: R0-R6 complete"></a>
  <a href="#current-state"><img src="https://img.shields.io/badge/engine-CEF%20158.1.1%20attached-0078D6?style=flat-square" alt="Engine: CEF 158.1.1 attached"></a>
  <a href="#requirements"><img src="https://img.shields.io/badge/platform-Windows%2011%20tested-0078D6?style=flat-square" alt="Platform: Windows 11 tested"></a>
  <a href="#building-and-running"><img src="https://img.shields.io/badge/Rust-1.95%2B-orange?style=flat-square" alt="Rust 1.95+"></a>
  <a href="#privacy-and-honesty"><img src="https://img.shields.io/badge/telemetry-none-1ed760?style=flat-square" alt="No telemetry"></a>
</p>

> **Status: R0–R6 complete; post-R6 anti-bloat, onboarding, and Phase 6 privacy work landed 2026-12-21 (HEAD `a1f2eaa`).** The GPUI shell and embedded CEF 158.1.1 engine are integrated and verified on Windows 11. Real history, bookmarks, downloads, permissions, session restore, Spaces with isolated request contexts, split view, ad/tracker blocking, third-party-cookie blocking, HTTPS-first, fingerprinting reduction, tracking-parameter stripping, an enforced memory saver, a DPAPI-sealed credential vault with a Windows Hello gate, env-gated DevTools, a first-run Browser-Origin Picker, a Settings Feature Catalog, Space management, omnibox feature discovery, and per-site Shields overrides for parameter stripping ship with **188 browser tests + 87 GPUI tests** and live isolated-profile checks (clean exit, crash-marker recovery, onboarding, and launch verification). This is still an early prototype, not a daily-driver replacement — see [Known limits](#known-limits). Performance validation and production packaging (R7) are deliberately deferred. On 2026-12-18 the user directed removing Servo entirely and changing the browser to CEF; see [Engine decision record](docs/prototype/ENGINE_COMPARISON.md).

---

## What is Tessera?

Tessera is an attempt to build a calm, fast, private desktop browser from scratch in Rust, with [CEF](https://bitbucket.org/chromiumembedded/cef) (Chromium Embedded Framework) as its rendering engine. It is a working name and not yet trademark-cleared.

Most browsers compete by stacking more features onto the same dashboard-shaped chrome. Tessera's bet is the opposite: a quiet, exact interface where hierarchy comes from typography and spacing rather than colour, tabs and Spaces stay out of the way, and resource-heavy behaviour is honest, measurable and visible. The Pure Black edition draws on AIX minimalism and Dia/Arc's sidebar-first Spaces; Zen informed compact/calm surfaces; qutebrowser was researched for low-memory behaviour only. No third-party assets, copy or exact layouts are bundled.

The repository contains:

- **Phase 1 — Sourced knowledge base.** Markdown under [`docs/knowledge-base/`](docs/knowledge-base/README.md) (numbered docs 01–17, competitor/technology research, ADRs, `MISTAKES.md`). Every important claim carries a citation and evidence label; no benchmarks or APIs were invented.
- **R0–R6 implementation plus post-R6 slices.** `prototype/tessera-browser` is the shared core/engine library, and `prototype/tessera-gpui` is the production shell. Together they provide bundled Geist type, Lucide icons, a SQLite profile DB, enforced privacy controls, tab lifecycle, split view, per-Space isolation, tracking-parameter stripping, onboarding/catalog surfaces, and the credential vault.
- **Research libraries.** [`docs/research/`](docs/research/README.md) (audits, CEF integration notes, peer reviews, Thorium/Ardia/Cra notes, and the merged implementation list) and the knowledge-base research set.

## Screenshots

<p align="center">
  <img src="docs/prototype/screenshots/09-example-domain.png" alt="https://example.com rendered by CEF inside the Tessera shell" width="410">
  <img src="docs/prototype/screenshots/12-settings.png" alt="Appearance settings in the Pure Black edition" width="410">
</p>

Screenshots from the Phase 2 verification run are in [`docs/prototype/screenshots/`](docs/prototype/screenshots/): new tab, local CEF interaction page (load, click, omnibox isolation, typing, wheel, reload), back/forward, new tab with omnibox, real `example.com` rendered by CEF, `Ctrl+Shift+Tab` switch, engine status page, settings, sidebar collapsed with Example Domain, and maximized window. The visual rationale is in [DESIGN_DIRECTION.md](docs/prototype/DESIGN_DIRECTION.md).

## Current state

| Area | What works today | Evidence |
| --- | --- | --- |
| Window and chrome | Undecorated resizable window, 1440x920 default, 1040x680 minimum; merged title + tab bar with drag, double-click maximize, minimize, maximize/restore and close; neutral hover states | Verified live |
| Tabs and Spaces | Studio, Research, Personal plus user-created Spaces; create/rename/delete, switch/close (`+`, `X`, `Ctrl+T/W`, `Ctrl+Tab` cycle); pinned tabs; isolated CEF request contexts for non-legacy Spaces; split view (up to 4 panes, divider drag, persists across restarts) | Verified live + unit tests |
| Sidebar | Collapsible via toolbar or `Ctrl+B`; Spaces with live tab counts and footer add button; Library (bookmarks/history/downloads); engine row; Local profile footer | Verified live |
| Navigation | Omnibox with select-all replacement, paste-and-go, `Esc` restore, ranked suggestions, and disabled-feature discovery; Back/Forward/Reload; per-tab history stacks; scheme allowlist (`http/https/file/data/blob/about`); HTTPS-first upgrade of `http://` main-frame navigations; tracking parameters stripped before load | Verified live + unit tests |
| Web rendering | CEF 158.1.1 renders pages in native child windows (one per web tab, sandboxed via the bootstrap layout); PDF links use CEF's built-in viewer | Verified live |
| Page input | Click, typing, wheel routed to the CEF window; shell shortcuts forwarded from page focus; URL/title/scroll sync back to the shell with navigation ownership (no link-click bounce) | Verified live |
| Privacy engine | Ad/tracker blocking (bundled EasyList, observable counter), third-party cookie blocking (save + send), HTTPS-first, fingerprinting reduction (JS surface narrowing), tracking-parameter stripping, and per-site permission prompts with persisted decisions | Verified live + unit tests |
| Memory saver | Enforced lifecycle: discard idle tabs (browser closed, tab kept), auto-archive stale tabs (searchable Recently-closed), audible/pinned/split/private exemptions, activity protection | Verified live + unit tests |
| Profile DB | `%APPDATA%\Tessera\profile.db` (SQLite, WAL, schema v8): visits + FTS5 search, bookmarks, downloads, permissions, per-site Shields overrides, session blob with rotated backups + crash marker, archive, sealed credentials. Private tabs write nothing. | Verified live (migration + kill/relaunch checks) |
| Downloads | Progress, pause/resume/cancel, open-folder, library page, risky-type gating with explicit confirmation; Mark-of-the-Web preserved | Verified live |
| Credentials | DPAPI-sealed vault (per-user), Windows Hello consent gate, exact-origin matching, vault-backed HTTP auth, per-site delete / clear-all in Settings | Unit tests (incl. live DPAPI round-trip); UI fill pending (see limits) |
| Find / Zoom / Print | Ctrl+F find bar with counts, per-tab zoom, CEF print flow | Verified live |
| DevTools | `show_dev_tools` + CDP port 9222, both only under `TESSERA_DEVTOOLS=1` (off by default) | Unit tests (gate); live window unproven |
| Settings | Appearance, Performance (memory saver enforced), Privacy & security (all toggles enforced), Features (searchable registry catalog with honest non-toggle badges), Spaces (create/rename/delete), Extensions (honest not-implemented), Engine, About; auto-save; Reset to defaults | Verified live |
| Onboarding | First-run Browser-Origin Picker and preset starting points; existence-only installed-browser detection (no profile reads or network); Skip writes nothing; existing installs migrate silently; re-runnable from Settings → Features | Verified live + unit tests |
| Keyboard shortcuts | `Ctrl+T/W/L/B/R/,`, `Ctrl+Tab`/`Ctrl+Shift+Tab`, `Alt+Left/Right`, `F5`, `Esc`, `Ctrl+F`, plus page-forwarded shell shortcuts | Verified live |

**Not in this build:** in-page form autofill UI + save-on-submit capture (vault reaches HTTP auth only), WebAuthn/passkey authenticator, Chrome/Firefox extensions, Widevine DRM streaming, sync/accounts, multi-window, installer/auto-update, screen-reader page tree, AI features (by design — never).

## Known limits

- **Sandbox:** ON in the bundled layout (`bootstrap.exe` + client DLL; child command lines verified free of `--no-sandbox`). Plain `--no-default-features` builds run unsandboxed as an escape hatch — prefer the bundle.
- **GPU:** hardware compositing by default; `--disable-gpu` only with `TESSERA_DISABLE_GPU=1`. Verified on the dev machine only.
- **Native child windows:** page content is a real child HWND, so shell overlays/tooltips/menus cannot cover it. JS dialogs hide the child while open (focus handed back explicitly).
- **Accessibility:** no page AccessKit tree (version skew); shell controls lack full Tab traversal/focus rings; no Narrator test was run.
- **IME / high-DPI:** real IME composition and 150% scaling were not verified for the CEF build.
- **Media/DRM:** no Widevine (no `widevinecdm` in the CEF distribution; licensing path open — see `docs/research/TESSERA_IMPLEMENTATION_LIST.md`). Open codecs only: VP9/AV1/Opus/WebM as CEF provides (D2 — we do not build Chromium). H.264/AAC decoder strings exist in the pinned `libcef.dll`, but live decode is **unverified** (result channels failed in this build; see `docs/research/G2_CODEC_VERIFICATION.md`) — treat H.264/AAC playback as unsupported until measured.
- **Credentials:** DPAPI protects against other local users, not same-user malware or offline disk theft (see the vault threat model). Form autofill UI and capture-on-submit are not wired yet.
- **DevTools:** window rendering unproven (the CEF distribution ships no `devtools_resources.pak`); no CDP test client.
- **Spaces and permissions:** Spaces have stable IDs, rename/delete UI, and isolated CEF request contexts. Per-Space permission-host scoping is implemented in core but is not yet wired into every GPUI/CEF permission path, so do not rely on it as a completed isolation boundary yet.
- **Environment:** verified on one Windows 11 machine at 100% scaling.

## Verification

Gate (run from both crates with the MSVC environment loaded and proxy variables cleared):

| Check | Result |
| --- | --- |
| `cargo fmt --check` | Passed, exit 0 (both crates) |
| `cargo clippy --offline --all-targets -- -D warnings` | Passed, exit 0 (both crates) |
| `cargo test --offline` | **tessera-browser: 188 passed · tessera-gpui: 87 passed**, 0 failed |
| `cargo build --offline --release` | Passed (plain bin + `--features sandbox` cdylib) |
| Live isolated-profile runs | Split renders + survives relaunch; force-kill leaves `clean_exit=0` and relaunch recovers the session; clean exit sets `clean_exit=1` and rotates backups; schema migrates to v8; release bundle launches and exits cleanly |

- **Executable:** `tessera_gpui.exe` (CEF bootstrap) + `tessera_gpui.dll` client + CEF runtime beside it (~443 MB total; gitignored — rebuild in `prototype/tessera-gpui` with `cargo build --offline --release --features sandbox --lib` + `docs/prototype/bundle-sandbox.ps1 -Release -SourceRoot .\prototype\tessera-gpui -DllName tessera_gpui.dll -ExeName tessera_gpui.exe`).
- **History:** Phase 2 evidence in [Development Report](docs/prototype/DEVELOPMENT_REPORT.md); R0–R6 evidence in git commits and `docs/prototype/CEF_HANDLER_PROBES.md`.

## How it works

The browser is two Cargo packages: the GPUI shell (`prototype/tessera-gpui`, production shell since the egui retirement of 2026-12-21) and the shared core/engine library (`prototype/tessera-browser`).

```mermaid
flowchart TD
    MAIN["tessera-gpui - GPUI Kit shell<br/>Zen chrome, internal pages"] --> ENGINE["engine - CEF 158.1.1<br/>windowed child HWND per tab"]
    MAIN --> CORE["core - Spaces, tabs, history,<br/>omnibox parsing, settings, vault"]
    ENGINE -->|"title / URL / navigations"| CORE
    MAIN -->|"navigation commands"| ENGINE
    ENGINE -->|"native child window<br/>over content rect"| MAIN
    CORE --> STORE["%APPDATA%/Tessera/profile.db<br/>SQLite WAL, schema v8"]
    CORE --> SETTINGS["%APPDATA%/Tessera/settings.json<br/>schema v2, atomic write"]
    MAIN --> PLATFORM["platform - paths, single-instance"]
    ENGINE -.->|"UserEvent channel"| MAIN
```

- **One window, two surfaces:** the GPUI shell paints the chrome and internal pages; CEF renders each web tab in its own native child HWND over the content rect (CEF runs its own UI thread and helper processes). Split view subdivides the content rect into per-pane child windows.
- **Engine/session sync:** Omnibox submissions and Back/Forward are reconciled into CEF before painting; CEF URL/title/navigation events sync back without duplicating history or overwriting a freshly submitted URL (navigation ownership — see `MISTAKES.md` entries 30–39 and 53).
- **Input routing:** pointer/wheel/keyboard input goes to the CEF child window natively; shell shortcuts pressed while the page has focus are forwarded by CEF's keyboard handler to the shell; clicking the omnibox returns focus to chrome, clicking the page returns it to content.
- **Privacy enforcement points:** resource handler (adblock + third-party-cookie filter), `OnBeforeBrowse` (scheme allowlist, HTTPS-first, and pre-request tracking-parameter stripping), load handler (fingerprinting reduction), permission handler (persisted decisions), request handler (cert errors hard-blocked; vault-backed HTTP auth), and shell submission (tracking parameters removed before navigation).
- **Design rules:** neutral evaluated chrome (Zen glass tokens over the Acrylic window backdrop), bundled Geist typography, Lucide-only icons, flat surfaces, restrained motion, and honest copy. Post-retirement GPUI pages should not reintroduce the former egui Pure Black palette as product branding.
- **Explicit engine (no silent substitution):** CEF is the linked web engine, chosen by the user on 2026-12-18 when Servo was removed (see [Engine decision record](docs/prototype/ENGINE_COMPARISON.md)). `--engine=servo`/`webview2` fail with an explicit removal error instead of silently changing engines.

## Privacy and honesty

- **No telemetry, no account, no cloud.** The shell itself makes no background network requests. Crash reporting is not wired (opt-in only, when built).
- **Web requests only through CEF** when pages are loaded.
- **No fake data.** No invented blocked-request counts, download speeds, history entries, bookmarks, profiles or memory savings. Counters shown are real (adblock blocks this session; archive/recall counts from the DB).
- **Every visible toggle does something.** Memory saver, ad blocking, third-party cookies, HTTPS-first, fingerprinting, and tracking-parameter stripping are enforced; settings copy says how, and known limits are stated plainly.
- **Local profile only.** `%APPDATA%\Tessera\` (settings + profile.db) and `%LOCALAPPDATA%\Tessera\cef-cache`. Private tabs write nothing to disk.

## Requirements

| | |
| --- | --- |
| **OS (tested)** | Windows 11 Pro, build 26300, x64. Windows 10 22H2 is planned and untested. |
| **Runtime (prebuilt exe)** | Windows with a working GPU display stack (Direct3D 11 for GPUI), plus the CEF runtime files beside the exe. Network access is needed only for web pages. |
| **Build from source** | Rust `rust-version = "1.95"` or newer (verified with 1.100.1), Cargo, MSVC toolchain on Windows (load `vcvars64.bat`; CEF's wrapper builds with CMake). Release build takes ~1–3 minutes on this host. Fonts and icons are embedded. |
| **Tested on** | One Windows 11 machine at 100% scaling. High-DPI, Windows 10, multi-monitor drag and snap layouts untested. |

## Building and running

Bundled (sandboxed) — recommended:

```powershell
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && set' |
  ForEach-Object { if ($_ -match '^([^=]+)=(.*)$') { Set-Item -Path "Env:$($Matches[1])" -Value $Matches[2] } }
$env:HTTP_PROXY=$null; $env:HTTPS_PROXY=$null; $env:ALL_PROXY=$null   # + lowercase variants
cd prototype\tessera-gpui
cargo build --offline --release --features sandbox --lib
powershell -File ..\..\docs\prototype\bundle-sandbox.ps1 -Release -SourceRoot .\prototype\tessera-gpui -DllName tessera_gpui.dll -ExeName tessera_gpui.exe
.\target\bundled-release\tessera_gpui.exe
```

Plain (unsandboxed escape hatch): in `prototype\tessera-gpui`, `cargo build --offline --release`, then run `target\release\tessera-gpui-spike.exe`.

`target/` is git-ignored. `docs/prototype/bin/` holds a local copy of the release bundle (gitignored; `libcef.dll` alone exceeds GitHub's file limit).

## Repository structure

```text
continue/
├── docs/
│   ├── knowledge-base/               # Phase 1: numbered docs 01-17 + research/ + ADRs + MISTAKES.md
│   ├── research/                     # audits, CEF integration, peer reviews, Thorium/Ardia/Cra, implementation list
│   └── prototype/
│       ├── DESIGN_DIRECTION.md       # Pure Black rationale
│       ├── DEVELOPMENT_PLAN.md       # Phase 2 plan + Servo/CEF pivot addenda
│       ├── DEVELOPMENT_REPORT.md     # Phase 2 verified scope, evidence, hashes, gaps
│       ├── ENGINE_COMPARISON.md      # CEF decision record, limits, E2E status
│       ├── CEF_HANDLER_PROBES.md     # handler probe evidence (M1+)
│       ├── bundle-sandbox.ps1        # sandbox bundle assembly
│       ├── bin/                      # delivered release bundle (gitignored)
│       └── screenshots/              # Phase 2 captures
├── prototype/
│   ├── tessera-gpui/                 # production GPUI shell (Zen chrome)
│   │   ├── Cargo.toml / Cargo.lock
│   │   └── src/                      # lib.rs run + RunWinMain, main.rs, shell/ modules, theme.rs
│   └── tessera-browser/              # shared core/engine library (rlib)
│       ├── Cargo.toml / Cargo.lock
│       ├── assets/fonts/             # Geist TTFs + OFL.txt + LICENSE.txt
│       ├── tests/fixtures/           # local interaction test page (E2E harness)
│       └── src/
│           ├── lib.rs                # core + engine + platform (no shell)
│           ├── core/                 # tabs, Spaces, history, settings, storage (SQLite), vault (DPAPI/Hello)
│           ├── engine/               # CEF backend + focus state
│           └── platform/             # app-data paths, single-instance, OS info
├── .opencode/                         # project-local agent configuration and skills
├── AGENTS.md / RUST_AGENT_RESOURCES.md / ANTI_SLOP_WEBSITES.md
└── README.md
```

## Roadmap

R0–R6 are complete, followed by the 2026-12-21 GPUI cutover, anti-bloat/onboarding work, Phase 6 privacy wiring, and per-Space CEF context isolation. Performance validation (owner-gated, before R7) and production packaging (R7) are deliberately deferred; the research-derived backlog lives in [`docs/research/TESSERA_IMPLEMENTATION_LIST.md`](docs/research/TESSERA_IMPLEMENTATION_LIST.md), and the stage plan in [`docs/research/IMPLEMENTATION_ROADMAP.md`](docs/research/IMPLEMENTATION_ROADMAP.md).

| Stage | Scope | Status |
| --- | --- | --- |
| R0 | Baseline honesty & safety (certs, downloads, shutdown, single-instance) | **Done** |
| R1 | Data foundation (profile DB, request contexts, private mode, permissions) | **Done** |
| R2 | Engine hardening (sandbox bundle, GPU, find/zoom/print, scheme allowlist) | **Done** |
| R3 | Ad/tracker blocking + downloads UI | **Done** |
| R4 | Tab lifecycle (freeze/discard, archive), split view, session hardening, per-Space isolation | **Done** |
| R5 | DevTools (env-gated) + CDP groundwork | **Partial** (harness + live DevTools window pending) |
| R6 | Identity & privacy depth (vault, Hello gate, cookie/HTTPS/fingerprint enforcement, per-site controls) | **Done through step 10** (WebAuthn + form-autofill UI pending) |
| — | Post-R6 GPUI, onboarding/catalog, Spaces, Phase 6 privacy, isolation | **Done through the reviewed slices** (Shields layer UI/enforcement, live copy-clean path, and letterbox wiring remain follow-ups) |
| — | Performance validation (1-vs-10-tab baseline) | Deferred by owner direction |
| R7 | Production (installer/MSIX, signing, updater, CI) | Not started |

## Documentation

- [Knowledge base index](docs/knowledge-base/README.md) — sourced research and design record.
- [Phase 2 Development Report](docs/prototype/DEVELOPMENT_REPORT.md) — verified scope, commands, executable hash, gaps.
- [Design Direction](docs/prototype/DESIGN_DIRECTION.md) — Pure Black edition rationale.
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
It is a working multi-feature prototype: it loads and renders web pages through CEF inside a custom Rust shell, with real storage, privacy enforcement, memory management and credentials. It is not yet a daily-driver replacement — form autofill, WebAuthn, extensions, DRM streaming, installer/updater and screen-reader support are incomplete (see [Known limits](#known-limits)).

**What happens if I type a URL or search?**
Internal `tessera://` addresses open GPUI shell pages. Web addresses, bare domains and search queries load in the active tab's CEF child window (searches open a DuckDuckGo search URL). With HTTPS-first on (default), `http://` page addresses upgrade to `https://` before loading.

**Does it secretly use WebView2, Gecko or WebKit?**
No. This build links only CEF as its web engine, chosen explicitly by the user on 2026-12-18 when Servo was removed (see the [Engine decision record](docs/prototype/ENGINE_COMPARISON.md)). Servo and WebView2 backends are gone; passing `--engine=servo` or `--engine=webview2` fails with an explicit removal error.

**Can I use it as my daily browser?**
Not yet. Storage, privacy, memory and credentials work, but tab crash isolation beyond CEF defaults, form autofill, WebAuthn, extensions, DRM, installer/updater and accessibility still need work.

**Are the privacy switches real?**
Yes — ad/tracker blocking, third-party cookies, HTTPS-first, fingerprinting, memory saver, and tracking-parameter stripping are enforced. Per-site Shields overrides are stored and currently enforce parameter stripping; the remaining layer toggles/enforcement are follow-up work. The Extensions page honestly reports the runtime is not implemented.

**Does split view persist?**
Yes — panes, focus and divider ratio serialize with the session and restore after restart (with id remapping). Splits clear when you switch Spaces or close panes down to one.

**Does it collect any data?**
No telemetry, analytics or accounts exist in the shell. Nothing leaves the device except the web pages you visit (through CEF) — there is no crash upload, ping, or background check.

**Will it support Chrome extensions?**
Not yet. A bounded, permission-reviewed runtime would need a feasibility spike against CEF's extension surface first (current pinned headers expose none) — see the implementation list.

**What about Bitwarden or 1Password?**
Third-party password-manager extensions cannot run in Tessera because there is no extension runtime. Use Tessera's built-in vault instead (DPAPI-sealed, Windows Hello-gated; Settings → Privacy → Saved sign-ins) and import your existing vault's CSV export — Chrome, Edge, Firefox, Bitwarden and 1Password CSV formats are detected automatically, and non-login items (notes, cards) are skipped. Clear the plaintext CSV from your clipboard/downloads afterwards.

**Who made the fonts and icons?**
Geist by The Geist Project Authors / Vercel under SIL OFL 1.1 (`assets/fonts/OFL.txt`, `LICENSE.txt`). Icons are Lucide (embedded SVGs in the GPUI shell) under ISC (Feather-derived icons MIT).

## Licensing

Tessera's own code and documentation are licensed under the **Apache License 2.0** (see [`LICENSE`](LICENSE) and [`NOTICE`](NOTICE)). The name "Tessera" is provisional pending a trademark search before public launch. Third-party material keeps its own terms:

- **CEF (Chromium Embedded Framework)** - BSD-3-Clause terms for CEF itself; Chromium runtime components keep their upstream licences. Linked as the `cef` crate dependency (CEF 158.0.7 binary distribution).
- **adblock-rust** - Mozilla Public License 2.0, linked unmodified; bundled EasyList snapshot under its own terms.
- **Geist fonts** - SIL Open Font License 1.1 (`prototype/tessera-browser/assets/fonts/OFL.txt`, `LICENSE.txt`).
- **Lucide icons** (embedded SVGs) - ISC; Feather-derived icons MIT.
- **Other Rust dependencies** - exact versions and licences are pinned in `Cargo.lock`; see [`NOTICE`](NOTICE) for the principal components.
- **Research and competitor names** - cited for analysis only; trademarks belong to their respective owners.
