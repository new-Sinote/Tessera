<p align="center">
  <img src="docs/prototype/screenshots/01-newtab.png" alt="Tessera new tab - Pure Black edition" width="820">
</p>

<h1 align="center">Tessera</h1>

<p align="center">
  <strong>Calm. Fast. Yours.</strong><br>
  A Servo-first desktop browser built in Rust for Windows - Phase 2 Pure Black shell with embedded Servo 0.9.0 web content.
</p>

<p align="center">
  <a href="#current-state"><img src="https://img.shields.io/badge/status-Phase%202%20shell%20%2B%20Servo%209.0-1ed760?style=flat-square" alt="Status: Phase 2 shell + Servo 0.9.0"></a>
  <a href="#current-state"><img src="https://img.shields.io/badge/engine-Servo%200.9.0%20attached-0078D6?style=flat-square" alt="Engine: Servo 0.9.0 attached"></a>
  <a href="#requirements"><img src="https://img.shields.io/badge/platform-Windows%2011%20tested-0078D6?style=flat-square" alt="Platform: Windows 11 tested"></a>
  <a href="#building-and-running"><img src="https://img.shields.io/badge/Rust-1.95%2B-orange?style=flat-square" alt="Rust 1.95+"></a>
  <a href="#privacy-and-honesty"><img src="https://img.shields.io/badge/telemetry-none-1ed760?style=flat-square" alt="No telemetry"></a>
</p>

> **Status: Phase 2 prototype with real Servo 0.9.0 web content.** The shell (Pure Black chrome, tabs/Spaces, sidebar, omnibox, internal pages, settings persistence) and an embedded, unmodified Servo 0.9.0 engine are integrated and verified on Windows 11 (release build, 21/21 scripted checks). Web addresses and searches load real pages through Servo; internal `tessera://` pages remain egui views. This is an early prototype, not a daily-driver browser - see [Known limits](#known-limits). Later work adds CEF and WebView2 as explicit comparison backends for the user's performance/compatibility request; Servo stays available and is not silently replaced.

---

## What is Tessera?

Tessera is an attempt to build a calm, fast, private desktop browser from scratch in Rust, with [Servo](https://servo.org/) as its rendering engine. It is a working name and not yet trademark-cleared.

Most browsers compete by stacking more features onto the same dashboard-shaped chrome. Tessera's bet is the opposite: a quiet, exact interface where hierarchy comes from typography and spacing rather than colour, tabs and Spaces stay out of the way, and resource-heavy behaviour is honest, measurable and visible. The Pure Black edition draws on AIX minimalism and Dia/Arc's sidebar-first Spaces; Zen informed compact/calm surfaces; qutebrowser was researched for low-memory behaviour only. No third-party assets, copy or exact layouts are bundled.

The repository contains:

- **Phase 1 - Sourced knowledge base.** 35 Markdown files under [`docs/knowledge-base/`](docs/knowledge-base/README.md): 16 core documents, 16 competitor/technology research reports and ADR-0001/ADR-0002. Every important claim carries a citation and evidence label; no benchmarks or APIs were invented.
- **Stage 1b - Servo embedding study.** `spikes/servo-stage1b`: winit 0.30 + `egui_glow` 0.38.1 + Servo 0.9.0 reference shell, 15-site compatibility matrix (14/15 Complete, 0 crashes), idle CPU, memory/size measurements, input/IME/focus checks, offscreen GL compositing decision (ADR-0002 "conditional go").
- **Phase 2 - Pure Black prototype with Servo attached.** `prototype/tessera-browser`: one Cargo package implementing the Tessera shell and the Servo integration, with bundled Geist type, Lucide icons, settings persistence and honest engine/limits pages.

## Screenshots

<p align="center">
  <img src="docs/prototype/screenshots/09-example-domain.png" alt="https://example.com rendered by Servo inside the Tessera shell" width="410">
  <img src="docs/prototype/screenshots/12-settings.png" alt="Appearance settings in the Pure Black edition" width="410">
</p>

All 14 final captures are in [`docs/prototype/screenshots/`](docs/prototype/screenshots/): new tab, local Servo interaction page (load, click, omnibox isolation, typing, wheel, reload), back/forward, new tab with omnibox, real `example.com` rendered by Servo, `Ctrl+Shift+Tab` switch, engine status page, settings, sidebar collapsed with Example Domain, and maximized window. The visual rationale is in [DESIGN_DIRECTION.md](docs/prototype/DESIGN_DIRECTION.md).

## Current state

| Area | What works today | Evidence |
| --- | --- | --- |
| Window and chrome | Undecorated resizable window, 1440x920 default, 1040x680 minimum; merged title + tab bar with drag, double-click maximize, minimize, maximize/restore and close; neutral hover states | Verified live, screenshot 14 |
| Tabs and Spaces | Studio, Research and Personal each own their tab strip; create, switch and close tabs with `+`, active-tab `X`, `Ctrl+T`, `Ctrl+W`; `Ctrl+Tab` / `Ctrl+Shift+Tab` cycle; tabs shrink and show `+N` when full | Verified live + unit tests |
| Sidebar | Collapsible via toolbar or `Ctrl+B`; Spaces with live tab counts; Library placeholders; "Servo 0.9.0 attached" row; Local profile footer with Settings and Extensions shortcuts | Verified live |
| Navigation | Omnibox with select-all replacement, `Ctrl+V` paste, `Enter` submit and `Esc` restore; Back / Forward / Reload across internal and web entries; brand mark returns to New Tab; internal `tessera://` pages resolve | Verified live + unit tests, screenshots 02-13 |
| Web rendering | Embedded Servo 0.9.0 renders pages in the active tab via per-tab offscreen GL contexts composited into the content area; real `https://example.com` and a local HTTP page render | Verified live, screenshots 03, 05, 06, 09, 13; Stage 1b matrix |
| Page input | Click, input focus, keyboard typing and mouse wheel routed to the active Servo view; omnibox editing stays isolated from page content; page title/URL/scroll state reported back to the shell | Verified live, screenshots 03-06 |
| New tab | Centred column with local date, search/address field, three plain-text Space links and an attributed engine-honesty footer | Verified live, screenshots 01, 08 |
| Engine status | `tessera://engine` reports Servo 0.9.0 attached, offscreen GL compositing, what works and current limits | Verified live, screenshot 11 |
| Settings | Appearance, Performance, Privacy & security, Extensions, Engine, About; Comfortable / Compact density; Reduce motion; memory-saver mode; locked active-tab protection; pinned-tab policy; four privacy policy toggles; Reset to defaults | Verified live + unit tests, screenshot 12 |
| Persistence | Every setting auto-saves atomically to `%APPDATA%\Tessera\settings.json` (schema v2); invalid files fall back to defaults with a notice | Verified live + unit tests |
| Keyboard shortcuts | `Ctrl+T`, `Ctrl+W`, `Ctrl+L`, `Ctrl+B`, `Ctrl+,`, `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Alt+Left`/`Alt+Right`, `Enter`, `Esc` | Verified live |
| Design system | One pure-black neutral palette, bundled Geist type, Lucide icons, 0.16 s motion that Reduce motion switches to 0 s | Unit tests + screenshot inspection |

**Not in this build:** working memory saver/tab sleeping, ad/tracker or cookie blocking enforcement, real history/bookmarks/downloads storage, tab session persistence, extension runtime, passwords, packaged media codecs, installer, auto-update, multi-window, native selects/context menus/dialogs, AI features. Privacy and performance settings are stored policy only and the UI says so.

## Known limits

- **Servo 0.9.0 is pre-1.0:** some sites may render incompletely, time out or show blank content; the Stage 1b 15-site matrix was 14/15 Complete.
- **Embedder controls:** only `InputMethod` is handled; native selects, menus, dialogs and file pickers are not.
- **Accessibility:** egui and Servo use incompatible AccessKit versions (0.25 vs 0.24.1), so page content is not in the screen-reader tree; custom-painted shell controls lack full Tab traversal/focus rings; no Narrator test was run.
- **IME / high-DPI:** real IME composition and 150% scaling were not verified on this host.
- **Media/DRM/WebRTC:** not integrated or tested; GStreamer packaging is unresolved.
- **Window:** edge-resize hit-testing on the undecorated window was not automated; multi-monitor drag and snap layouts untested.
- **Environment:** verified on one Windows 11 x64 machine at 100% scaling with working OpenGL. One harmless surfman GPU-selector stdout notice appears.

## Verification

The final integrated release build was produced on 2026-12-17 10:56:21 local time and verified on Windows 11 Pro (build 26300, x64) with `rustc 1.100.1` / `cargo 1.100.1`.

| Check | Result |
| --- | --- |
| `cargo fmt --check` | Passed, exit 0 |
| `cargo clippy --offline --all-targets -- -D warnings` | Passed, exit 0 |
| `cargo test --offline` | **53 passed, 0 failed, 0 ignored** |
| `cargo build --offline --release` | Finished in 21m 10s; 119,641,088-byte executable |
| Scripted Windows release run | **21 pass / 0 fail**, clean exit code 0, no leftover process |
| Visual inspection | 14 release screenshots saved and checked |

- **Executable:** `docs/prototype/bin/tessera-browser.exe` (kept in the local working tree; 119,641,088 bytes; excluded from git because it exceeds GitHub's 100 MB file limit - rebuild with `cargo build --release`).
- **SHA-256:** `663EC0F3666D858E606AB811A84EF8B81CD5306972EAAC76FB1D1B4E985DF219`
- **Full evidence, methodology and gaps:** [Development Report](docs/prototype/DEVELOPMENT_REPORT.md).

## How it works

The Phase 2 prototype is a single Cargo package (`prototype/tessera-browser`).

```mermaid
flowchart TD
    MAIN["main.rs - winit 0.30.13 event loop<br/>WindowRenderingContext + EguiGlow"] --> UI["ui + theme - egui 0.38.1 / glow<br/>Pure Black chrome, internal pages"]
    MAIN --> ENGINE["engine - Servo 0.9.0<br/>Servo + per-tab OffscreenRenderingContext"]
    UI --> CORE["core - Spaces, tabs, history,<br/>omnibox parsing, settings"]
    ENGINE -->|"title / URL / navigations"| CORE
    UI -->|"navigation commands"| ENGINE
    ENGINE -->|"PaintCallback blit<br/>render_to_parent"| UI
    CORE --> SETTINGS["%APPDATA%/Tessera/settings.json<br/>schema v2, atomic write"]
    UI --> PLATFORM["platform - app-data path, OS info"]
```

- **One window, two renderers:** egui_glow paints the chrome and internal pages; Servo's `WindowRenderingContext` shares the window/GL context. Each web tab renders offscreen to its own GL context and is composited into the content rect via an egui `PaintCallback` (`blit_rect` + `render_to_parent`).
- **Engine/session sync:** Omnibox submissions and Back/Forward are reconciled into Servo before painting; Servo URL/title/navigation events sync back into the session model without duplicating history or overwriting a freshly submitted URL.
- **Input routing:** winit events feed egui and are forwarded to the active Servo view when the page has focus; clicking the omnibox returns focus to chrome, clicking the page returns it to content; IME (`InputMethod`), wheel and cursor-icon mapping are handled.
- **Pure Black design rules:** neutral-only palette (R=G=B, unit-tested), bundled Geist typography, Lucide-only icons, flat surfaces, restrained 0.16 s motion, honest copy.
- **No hidden substitute:** only Servo is linked as a web engine in this build. No Chromium, WebView2, CEF, Gecko or WebKit dependency is present yet; the CEF/WebView2 additions are an explicit later comparison request and stay clearly selectable alongside Servo.

## Privacy and honesty

- **No telemetry, no account, no cloud.** The shell itself makes no background network requests.
- **Web requests only through Servo** when pages are loaded.
- **No fake data.** There are no invented blocked-request counts, download speeds, history entries, bookmarks, profiles or memory savings.
- **Policy settings are labelled as policy.** Blocking, HTTPS-first, cookie and memory-saver controls are stored preferences and say so.
- **Local profile only.** `%APPDATA%\Tessera\settings.json` is the only file written; tabs and Spaces live in memory for the session.

## Requirements

| | |
| --- | --- |
| **OS (tested)** | Windows 11 Pro, build 26300, x64. Windows 10 22H2 is planned and untested. |
| **Runtime (prebuilt exe)** | Windows with a working OpenGL display stack for `glow`/Servo surfman. Network access is needed only for web pages. |
| **Build from source** | Rust `rust-version = "1.95"` or newer (verified with 1.100.1), Cargo, MSVC toolchain on Windows. Release build takes ~21 minutes on this host. Fonts and icons are embedded. |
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

`target/` is git-ignored. `docs/prototype/bin/tessera-browser.exe` holds a byte-identical local copy of the verified release build, excluded from git because the Servo-attached executable exceeds GitHub's 100 MB file limit; rebuild it from the committed source with `cargo build --release`.

## Repository structure

```text
continue/
├── docs/
│   ├── PHASE_2_PROTOTYPE.md          # Phase 2 brief and acceptance rules
│   ├── knowledge-base/               # Phase 1: 35 sourced Markdown files + ADRs + MISTAKES.md
│   └── prototype/
│       ├── DESIGN_DIRECTION.md       # Pure Black rationale
│       ├── DEVELOPMENT_PLAN.md        # Phase 2 plan + Servo integration addendum
│       ├── DEVELOPMENT_REPORT.md      # verified scope, evidence, hashes, gaps
│       ├── bin/tessera-browser.exe    # delivered release build
│       └── screenshots/               # 14 final captures from the release run
├── spikes/
│   └── servo-stage1b/                 # Stage 1b Servo 0.9.0 embedding study + evidence
├── prototype/
│   └── tessera-browser/
│       ├── Cargo.toml / Cargo.lock
│       ├── assets/fonts/              # Geist TTFs + OFL.txt + LICENSE.txt
│       └── src/
│           ├── main.rs                # winit + EguiGlow + WindowRenderingContext bootstrap
│           ├── theme.rs               # Pure Black tokens, metrics, Geist setup, tests
│           ├── core/                  # tabs, Spaces, history, URL parsing, settings v2
│           ├── engine/                # Servo integration, delegate, focus, geometry, input, repaint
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
| 4 | Servo engine embedding and rendering | **Partial (initial integration done)** | Typing a URL loads a page through Servo in the active tab; back/forward/reload work; crash recovery and initial multi-tab hardening still pending |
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
- [Development Plan](docs/prototype/DEVELOPMENT_PLAN.md) - executed plan + Servo integration addendum.
- [Stage 1b report](spikes/servo-stage1b/REPORT.md) - embedding study evidence.
- [ADR-0002: Embedding and compositing](docs/knowledge-base/decisions/ADR-0002-EMBEDDING-AND-COMPOSITING.md).
- [Mistakes log](docs/knowledge-base/MISTAKES.md) - bugs hit and fixes.

### How claims are labelled

Claims carry evidence labels: **Verified** (measured on real hardware by this project, or read in official documentation), **Reported** / **Vendor claim** (third-party statement, not reproduced here), and **Recommendation** / **Planned** (proposed, not built).

## Frequently asked questions

**Is Tessera a working browser right now?**
It is a working prototype: it loads and renders web pages through Servo 0.9.0 inside a custom Rust shell. It is not yet a daily-driver replacement - storage, downloads, extensions, robust multi-tab lifecycle, media and accessibility are incomplete (see [Known limits](#known-limits)).

**What happens if I type a URL or search?**
Internal `tessera://` addresses open egui pages. Web addresses, bare domains and search queries load in the active tab's Servo WebView (searches open a DuckDuckGo search URL).

**Does it secretly use Chromium, WebView2, CEF or Gecko?**
No. This build links only Servo. Later explicit comparison work requested by the user adds CEF and WebView2 as selectable backends and benchmarks them; they are not hidden substitutes for Servo.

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
- **Servo** - MPL-2.0, linked as an unmodified dependency.
- **Other Rust dependencies** - exact versions and licenses are pinned in `Cargo.lock` and listed in [DEVELOPMENT_REPORT.md](docs/prototype/DEVELOPMENT_REPORT.md).
- **Research and competitor names** - cited for analysis only; trademarks belong to their respective owners.
