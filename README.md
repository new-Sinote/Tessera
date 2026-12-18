<p align="center">
  <img src="docs/prototype/screenshots/01-newtab.png" alt="Tessera new tab - Pure Black edition" width="820">
</p>

<h1 align="center">Tessera</h1>

<p align="center">
  <strong>Calm. Fast. Yours.</strong><br>
  A CEF-based desktop browser built in Rust for Windows - Phase 2 Pure Black shell with embedded CEF (Chromium Embedded Framework) web content.
</p>

<p align="center">
  <a href="#current-state"><img src="https://img.shields.io/badge/status-Phase%202%20shell%20%2B%20CEF%20158-1ed760?style=flat-square" alt="Status: Phase 2 shell + CEF 158"></a>
  <a href="#current-state"><img src="https://img.shields.io/badge/engine-CEF%20158.1.1%20attached-0078D6?style=flat-square" alt="Engine: CEF 158.1.1 attached"></a>
  <a href="#requirements"><img src="https://img.shields.io/badge/platform-Windows%2011%20tested-0078D6?style=flat-square" alt="Platform: Windows 11 tested"></a>
  <a href="#building-and-running"><img src="https://img.shields.io/badge/Rust-1.95%2B-orange?style=flat-square" alt="Rust 1.95+"></a>
  <a href="#privacy-and-honesty"><img src="https://img.shields.io/badge/telemetry-none-1ed760?style=flat-square" alt="No telemetry"></a>
</p>

> **Status: Phase 2 prototype with real CEF 158.1.1 web content.** The shell (Pure Black chrome, tabs/Spaces, sidebar, omnibox, internal pages, settings persistence) and an embedded, unmodified CEF engine are integrated and verified on Windows 11 (release build, 21/21 scripted checks). Web addresses and searches load real pages through CEF native child windows; internal `tessera://` pages remain egui views. This is an early prototype, not a daily-driver browser - see [Known limits](#known-limits). On 2026-12-18 the user directed removing Servo entirely and changing the browser to CEF; see [Engine decision record](docs/prototype/ENGINE_COMPARISON.md).

---

## What is Tessera?

Tessera is an attempt to build a calm, fast, private desktop browser from scratch in Rust, with [CEF](https://bitbucket.org/chromiumembedded/cef) (Chromium Embedded Framework) as its rendering engine. It is a working name and not yet trademark-cleared.

Most browsers compete by stacking more features onto the same dashboard-shaped chrome. Tessera's bet is the opposite: a quiet, exact interface where hierarchy comes from typography and spacing rather than colour, tabs and Spaces stay out of the way, and resource-heavy behaviour is honest, measurable and visible. The Pure Black edition draws on AIX minimalism and Dia/Arc's sidebar-first Spaces; Zen informed compact/calm surfaces; qutebrowser was researched for low-memory behaviour only. No third-party assets, copy or exact layouts are bundled.

The repository contains:

- **Phase 1 - Sourced knowledge base.** 35 Markdown files under [`docs/knowledge-base/`](docs/knowledge-base/README.md): 16 core documents, 16 competitor/technology research reports and ADR-0001/ADR-0002. Every important claim carries a citation and evidence label; no benchmarks or APIs were invented.
- **Stage 1b - Servo embedding study (removed 2026-12-18).** The `spikes/servo-stage1b` study, its ~21 GB of build artifacts and the downloaded Servo crates were deleted/purged when the browser changed to CEF; its evidence remains in git history and the Phase 1 knowledge base.
- **Phase 2 - Pure Black prototype with CEF attached.** `prototype/tessera-browser`: one Cargo package implementing the Tessera shell and the CEF integration, with bundled Geist type, Lucide icons, settings persistence and honest engine/limits pages.

## Screenshots

<p align="center">
  <img src="docs/prototype/screenshots/09-example-domain.png" alt="https://example.com rendered by CEF inside the Tessera shell" width="410">
  <img src="docs/prototype/screenshots/12-settings.png" alt="Appearance settings in the Pure Black edition" width="410">
</p>

All 14 final captures are in [`docs/prototype/screenshots/`](docs/prototype/screenshots/): new tab, local CEF interaction page (load, click, omnibox isolation, typing, wheel, reload), back/forward, new tab with omnibox, real `example.com` rendered by CEF, `Ctrl+Shift+Tab` switch, engine status page, settings, sidebar collapsed with Example Domain, and maximized window. The visual rationale is in [DESIGN_DIRECTION.md](docs/prototype/DESIGN_DIRECTION.md).

## Current state

| Area | What works today | Evidence |
| --- | --- | --- |
| Window and chrome | Undecorated resizable window, 1440x920 default, 1040x680 minimum; merged title + tab bar with drag, double-click maximize, minimize, maximize/restore and close; neutral hover states | Verified live, screenshot 14 |
| Tabs and Spaces | Studio, Research and Personal each own their tab strip; create, switch and close tabs with `+`, active-tab `X`, `Ctrl+T`, `Ctrl+W`; `Ctrl+Tab` / `Ctrl+Shift+Tab` cycle; tabs shrink and show `+N` when full | Verified live + unit tests |
| Sidebar | Collapsible via toolbar or `Ctrl+B`; Spaces with live tab counts; Library placeholders; "CEF 158.1.1 attached" row; Local profile footer with Settings and Extensions shortcuts | Verified live |
| Navigation | Omnibox with select-all replacement, `Ctrl+V` paste, `Enter` submit and `Esc` restore; Back / Forward / Reload across internal and web entries; brand mark returns to New Tab; internal `tessera://` pages resolve | Verified live + unit tests, screenshots 02-13 |
| Web rendering | Embedded CEF 158.1.1 renders pages in the active tab via native child windows; real `https://example.com` and a local HTTP page render | Verified live, screenshots 03, 05, 06, 09, 13 |
| Page input | Click, input focus, keyboard typing and mouse wheel routed to the active CEF window; omnibox editing stays isolated from page content; page title/URL/scroll state reported back to the shell | Verified live, screenshots 03-06 |
| New tab | Centred column with local date, search/address field, three plain-text Space links and an attributed engine-honesty footer | Verified live, screenshots 01, 08 |
| Engine status | `tessera://engine` reports CEF 158.1.1 attached, native child HWND compositing, what works and current limits | Verified live, screenshot 11 |
| Settings | Appearance, Performance, Privacy & security, Extensions, Engine, About; Comfortable / Compact density; Reduce motion; memory-saver mode; locked active-tab protection; pinned-tab policy; four privacy policy toggles; Reset to defaults | Verified live + unit tests, screenshot 12 |
| Persistence | Every setting auto-saves atomically to `%APPDATA%\Tessera\settings.json` (schema v2); invalid files fall back to defaults with a notice | Verified live + unit tests |
| Keyboard shortcuts | `Ctrl+T`, `Ctrl+W`, `Ctrl+L`, `Ctrl+B`, `Ctrl+,`, `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Alt+Left`/`Alt+Right`, `Enter`, `Esc` | Verified live |
| Design system | One pure-black neutral palette, bundled Geist type, Lucide icons, 0.16 s motion that Reduce motion switches to 0 s | Unit tests + screenshot inspection |

**Not in this build:** working memory saver/tab sleeping, ad/tracker or cookie blocking enforcement, real history/bookmarks/downloads storage, tab session persistence, extension runtime, passwords, packaged media codecs, installer, auto-update, multi-window, native selects/context menus/dialogs, AI features. Privacy and performance settings are stored policy only and the UI says so.

## Known limits

- **CEF sandbox off (prototype):** CEF runs with `no_sandbox=1` (no sandbox bootstrap configured) - do not ship as-is.
- **`--disable-gpu`:** appended in this environment because the CEF GPU helper crashed (`0x80000003`) before first frame; forces software compositing here. Hardware GPU paths untested.
- **Native child windows:** page content is a real child HWND, so egui overlays/tooltips/menus cannot cover it; native selects, menus, dialogs and file pickers are not implemented. A CEF browser closed mid-run (tab close) stays alive hidden until app exit.
- **Accessibility:** page content is not exposed to screen readers (AccessKit version mismatch between egui and CEF); custom-painted shell controls lack full Tab traversal/focus rings; no Narrator test was run.
- **IME / high-DPI:** real IME composition and 150% scaling were not verified on this host for the CEF build.
- **Media/DRM/WebRTC:** not integrated or tested.
- **Window:** edge-resize hit-testing on the undecorated window was not automated; multi-monitor drag and snap layouts untested.
- **Environment:** verified on one Windows 11 x64 machine at 100% scaling with working OpenGL for the shell.

## Verification

The final CEF release build was produced on 2026-12-18 20:20:02 local time and verified on Windows 11 Pro (build 26300, x64) with `rustc 1.100.1` / `cargo 1.100.1`.

| Check | Result |
| --- | --- |
| `cargo fmt --check` | Passed, exit 0 |
| `cargo clippy --offline --all-targets -- -D warnings` | Passed, exit 0 |
| `cargo test --offline` | **46 passed, 0 failed, 0 ignored** |
| `cargo build --offline --release` | Finished in 2m 50s; 8,837,632-byte executable + CEF runtime files |
| Scripted Windows release run | **21 pass / 0 fail**, clean exit code 0 (clean CEF shutdown), no leftover process |
| Visual inspection | 14 release screenshots saved and checked |

- **Executable:** `docs/prototype/bin/tessera-browser.exe` (kept in the local working tree; 8,837,632 bytes, with CEF runtime DLLs/paks beside it; excluded from git - rebuild with `cargo build --release`).
- **SHA-256:** `FCED0F94B648C029A6833E27DC4E6C13C0E6090585F58FEC59B58C4BCFA7D8D4`
- **Full evidence, methodology and gaps:** [Development Report](docs/prototype/DEVELOPMENT_REPORT.md).

## How it works

The Phase 2 prototype is a single Cargo package (`prototype/tessera-browser`).

```mermaid
flowchart TD
    MAIN["main.rs - winit 0.30.13 event loop<br/>glutin WindowGl + EguiGlow"] --> UI["ui + theme - egui 0.38.1 / glow<br/>Pure Black chrome, internal pages"]
    MAIN --> ENGINE["engine - CEF 158.1.1<br/>windowed child HWND per tab"]
    UI --> CORE["core - Spaces, tabs, history,<br/>omnibox parsing, settings"]
    ENGINE -->|"title / URL / navigations"| CORE
    UI -->|"navigation commands"| ENGINE
    ENGINE -->|"native child window<br/>over content rect"| UI
    CORE --> SETTINGS["%APPDATA%/Tessera/settings.json<br/>schema v2, atomic write"]
    UI --> PLATFORM["platform - app-data path, OS info"]
```

- **One window, two surfaces:** egui_glow paints the chrome and internal pages on a glutin-created GL context; CEF renders each web tab in its own native child HWND over the content rect (CEF runs its own UI thread and helper processes). The shell blacks out the content rect behind the child window.
- **Engine/session sync:** Omnibox submissions and Back/Forward are reconciled into CEF before painting; CEF URL/title/navigation events sync back into the session model without duplicating history or overwriting a freshly submitted URL.
- **Input routing:** pointer/wheel/keyboard input goes to the CEF child window natively; shell shortcuts pressed while the page has focus are forwarded by CEF's keyboard handler to the shell; clicking the omnibox returns focus to chrome, clicking the page returns it to content.
- **Pure Black design rules:** neutral-only palette (R=G=B, unit-tested), bundled Geist typography, Lucide-only icons, flat surfaces, restrained 0.16 s motion, honest copy.
- **Explicit engine (no silent substitution):** CEF is the linked web engine in this build, chosen by the user on 2026-12-18 when Servo was removed (see [Engine decision record](docs/prototype/ENGINE_COMPARISON.md)). `--engine=servo`/`webview2` now fail with an explicit removal error instead of silently changing engines.

## Privacy and honesty

- **No telemetry, no account, no cloud.** The shell itself makes no background network requests.
- **Web requests only through CEF** when pages are loaded.
- **No fake data.** There are no invented blocked-request counts, download speeds, history entries, bookmarks, profiles or memory savings.
- **Policy settings are labelled as policy.** Blocking, HTTPS-first, cookie and memory-saver controls are stored preferences and say so.
- **Local profile only.** `%APPDATA%\Tessera\settings.json` is the only file written; tabs and Spaces live in memory for the session.

## Requirements

| | |
| --- | --- |
| **OS (tested)** | Windows 11 Pro, build 26300, x64. Windows 10 22H2 is planned and untested. |
| **Runtime (prebuilt exe)** | Windows with a working OpenGL display stack for the egui shell `glow` context, plus the CEF runtime files beside the exe. Network access is needed only for web pages. |
| **Build from source** | Rust `rust-version = "1.95"` or newer (verified with 1.100.1), Cargo, MSVC toolchain on Windows (load `vcvars64.bat`; CEF's wrapper builds with CMake). Release build takes ~3 minutes on this host. Fonts and icons are embedded. |
| **Tested on** | One Windows 11 machine at 100% scaling. High-DPI, Windows 10, multi-monitor drag and snap layouts untested. |

## Building and running

```powershell
.\docs\prototype\bin\tessera-browser.exe
```

Or build from source:

```powershell
cd prototype\tessera-browser
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
.\target\release\tessera-browser.exe
```

`target/` is git-ignored. `docs/prototype/bin/` holds a byte-identical local copy of the verified release build with its CEF runtime files, excluded from git (`libcef.dll` alone exceeds GitHub's 100 MB file limit); rebuild it from the committed source with `cargo build --release` and copy the runtime files from `target/release/` beside the exe.

## Repository structure

```text
continue/
├── docs/
│   ├── PHASE_2_PROTOTYPE.md          # Phase 2 brief and acceptance rules
│   ├── knowledge-base/               # Phase 1: 35 sourced Markdown files + ADRs + MISTAKES.md
│   └── prototype/
│       ├── DESIGN_DIRECTION.md       # Pure Black rationale
│       ├── DEVELOPMENT_PLAN.md        # Phase 2 plan + Servo/CEF pivot addenda
│       ├── DEVELOPMENT_REPORT.md      # verified scope, evidence, hashes, gaps
│       ├── ENGINE_COMPARISON.md       # CEF decision record, limits, E2E status
│       ├── bin/tessera-browser.exe    # delivered release build (+ CEF runtime, gitignored)
│       ├── logs/                      # scripted E2E run logs
│       └── screenshots/               # 14 final captures from the release run
├── prototype/
│   └── tessera-browser/
│       ├── Cargo.toml / Cargo.lock
│       ├── assets/fonts/              # Geist TTFs + OFL.txt + LICENSE.txt
│       ├── tests/fixtures/            # local interaction test page (E2E harness)
│       └── src/
│           ├── main.rs                # winit + EguiGlow + glutin WindowGl bootstrap
│           ├── gl_context.rs          # glutin GL context/window surface for the shell
│           ├── theme.rs               # Pure Black tokens, metrics, Geist setup, tests
│           ├── core/                  # tabs, Spaces, history, URL parsing, settings v2
│           ├── engine/                # CEF backend, focus, geometry, repaint
│           ├── platform/              # app-data path, OS info
│           └── ui/                    # titlebar, tabs, sidebar, toolbar, content pages, widgets
├── .opencode/                         # project-local agent configuration and skills
├── AGENTS.md / RUST_AGENT_RESOURCES.md / ANTI_SLOP_WEBSITES.md
└── README.md
```

## Roadmap

The roadmap is a sequence of stages with explicit exit gates.

| # | Stage | Status | Exit gate |
| --- | --- | --- | --- |
| 1 | Research and architecture validation | **Done** (Stage 1 / 1b) | Servo 0.9.0 + winit/egui renders real local HTML with chrome; compositing, input/focus, AccessKit and Windows behaviour tested; baseline measured; ADR-0002 recorded |
| 2 | Shell prototype and design system | **Done (Phase 2)** | Launch-tested, screenshots, clean exit, settings persistence |
| 4 | CEF engine embedding and rendering | **Partial (initial integration done)** | Typing a URL loads a page through CEF in the active tab; back/forward/reload work; crash recovery and initial multi-tab hardening still pending |
| 3 | Core state, storage and profile foundation | Planned | Crate split, storage/migration tests, session survives restart, no blocking I/O on UI thread |
| 5 | Multi-tab WebViews, Spaces and navigation | Partial | 10+ tabs switch/close/reopen; one tab crash does not kill UI; lazy session restore |
| 6 | Essential browser functionality | Planned | Real history, bookmarks, downloads, search engines, autocomplete, error pages, private windows, clear-data, import/export |
| 7 | Privacy, content blocking and security | Planned | Measured blocking with test lists; shields, HTTPS-first, default-deny permissions, exceptions |
| 8 | Memory and tab lifecycle system | Planned | 20-50 tab stress tests show measurable memory reduction; protected tabs never sleep; dashboard shows real metrics |
| 9-10 | Extension runtime | Planned | Bounded declarative runtime then a declared MV3 subset with published capability matrix |
| 11 | Credentials, passkeys, media, PDF/printing, DevTools, accessibility | Planned | OS-backed vault, media/PDF/print flows, DevTools, Narrator smoke tests |
| 12 | Customization, UX polish and Windows integration | Planned | Mods, command bar, remapping, single-instance, protocol args |
| 13 | Hardening, conformance, security review | Planned | Real-site thresholds, no S0/S1 defects, benchmark report, external review |
| 14 | Packaging, updates, beta and release | Planned | Signed installer, automatic updates, default-browser flow, support/security docs |

Full stage details: [`docs/knowledge-base/15_ROADMAP_AND_MILESTONES.md`](docs/knowledge-base/15_ROADMAP_AND_MILESTONES.md).

## Documentation

- [Knowledge base index](docs/knowledge-base/README.md) - sourced research and design record.
- [Phase 2 Development Report](docs/prototype/DEVELOPMENT_REPORT.md) - verified scope, commands, executable hash, gaps.
- [Design Direction](docs/prototype/DESIGN_DIRECTION.md) - Pure Black edition rationale.
- [Development Plan](docs/prototype/DEVELOPMENT_PLAN.md) - executed plan + Servo/CEF pivot addenda.
- [Engine Comparison / Decision Record](docs/prototype/ENGINE_COMPARISON.md) - CEF pivot record, configuration, limits, E2E status (benchmarks not measured).
- [ADR-0002: Embedding and compositing](docs/knowledge-base/decisions/ADR-0002-EMBEDDING-AND-COMPOSITING.md).
- [Mistakes log](docs/knowledge-base/MISTAKES.md) - bugs hit and fixes.

### How claims are labelled

Claims carry evidence labels: **Verified** (measured on real hardware by this project, or read in official documentation), **Reported** / **Vendor claim** (third-party statement, not reproduced here), and **Recommendation** / **Planned** (proposed, not built).

## Frequently asked questions

**Is Tessera a working browser right now?**
It is a working prototype: it loads and renders web pages through CEF inside a custom Rust shell. It is not yet a daily-driver replacement - storage, downloads, extensions, robust multi-tab lifecycle, media and accessibility are incomplete (see [Known limits](#known-limits)).

**What happens if I type a URL or search?**
Internal `tessera://` addresses open egui pages. Web addresses, bare domains and search queries load in the active tab's CEF child window (searches open a DuckDuckGo search URL).

**Does it secretly use WebView2, Gecko or WebKit?**
No. This build links only CEF as its web engine, chosen explicitly by the user on 2026-12-18 when Servo was removed (see the [Engine decision record](docs/prototype/ENGINE_COMPARISON.md)). Servo and WebView2 backends are gone; passing `--engine=servo` or `--engine=webview2` fails with an explicit removal error.

**Can I use it as my daily browser?**
Not yet. History/bookmarks/downloads storage, session restore, tab crash isolation, extension support, media and accessibility still need work.

**Why are there settings for blocking and memory saver if they are not enforced?**
They define and persist the intended policy now, and their pages state that they have no runtime effect.

**Does it collect any data?**
No telemetry, analytics or accounts exist in the shell.

**Will it support Chrome extensions?**
The plan is a bounded, permission-reviewed WebExtension runtime in Stages 9-10 with a published capability matrix - not a promise of full Chrome Web Store compatibility.

**Who made the fonts and icons?**
Geist by The Geist Project Authors / Vercel under SIL OFL 1.1 (`assets/fonts/OFL.txt`, `LICENSE.txt`). Icons are Lucide via `egui-lucide` under ISC (Feather-derived icons MIT).

## Licensing

No project-wide licence has been chosen yet. Until a `LICENSE` file is added, the Tessera source code and documentation are not licensed for redistribution or reuse. Third-party material keeps its own terms:

- **Geist fonts** - SIL Open Font License 1.1 (`prototype/tessera-browser/assets/fonts/OFL.txt`, `LICENSE.txt`).
- **Lucide icons** via `egui-lucide` - ISC; Feather-derived icons MIT.
- **CEF (Chromium Embedded Framework)** - BSD-3-Clause terms for CEF itself; Chromium runtime components keep their upstream licences. Linked as the `cef` crate dependency (CEF 158.0.7 binary distribution).
- **Other Rust dependencies** - exact versions and licenses are pinned in `Cargo.lock` and listed in [DEVELOPMENT_REPORT.md](docs/prototype/DEVELOPMENT_REPORT.md).
- **Research and competitor names** - cited for analysis only; trademarks belong to their respective owners.
