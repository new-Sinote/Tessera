<p align="center">
  <img src="docs/prototype/screenshots/01-newtab.png" alt="Tessera new tab — Pure Black edition" width="820">
</p>

<h1 align="center">Tessera</h1>

<p align="center">
  <strong>Calm. Fast. Yours.</strong><br>
  A Servo-first desktop browser built in Rust for Windows — currently a verified browser shell, with Servo deliberately not attached yet.
</p>

<p align="center">
  <a href="#current-state"><img src="https://img.shields.io/badge/status-Phase%202%20shell%20complete-orange?style=flat-square" alt="Status: Phase 2 shell complete"></a>
  <a href="#current-state"><img src="https://img.shields.io/badge/engine-Servo%20not%20attached-yellow?style=flat-square" alt="Engine: Servo not attached"></a>
  <a href="#requirements"><img src="https://img.shields.io/badge/platform-Windows%2011%20tested-0078D6?style=flat-square" alt="Platform: Windows 11 tested"></a>
  <a href="#building-and-running"><img src="https://img.shields.io/badge/Rust-1.95%2B-orange?style=flat-square" alt="Rust 1.95+"></a>
  <a href="#privacy-and-honesty"><img src="https://img.shields.io/badge/telemetry-none-1ed760?style=flat-square" alt="No telemetry"></a>
</p>

> **Status: Phase 2 shell complete — Servo is not attached.** The browser chrome, navigation model and settings work and were verified on Windows 11. Web pages do **not** load yet: every web URL or search opens a labelled engine-pending page while Servo integration waits on the Stage 1 embedding spike. Nothing here is presented as shipped browser functionality unless it is labelled **Implemented** and backed by the [Development Report](docs/prototype/DEVELOPMENT_REPORT.md).

---

## What is Tessera?

Tessera is an attempt to build a calm, fast, private desktop browser from scratch in Rust, with [Servo](https://servo.org/) as its sole rendering engine. It is a working name and not yet trademark-cleared.

Most browsers compete by stacking more features onto the same dashboard-shaped chrome. Tessera's bet is the opposite: a quiet, exact interface where hierarchy comes from typography and spacing rather than colour, tabs and Spaces stay out of the way, and resource-heavy behaviour is honest, measurable and visible. The intended identity takes design cues from **AIX minimalism** and **Dia / Arc's sidebar-first Spaces**; Zen informed compact/calm surfaces, Vivaldi informed customization depth, and Brave / Helium informed visible privacy controls. qutebrowser was researched for low-memory behaviour only. No third-party assets, copy, or exact layouts are bundled.

The repository has completed two phases:

- **Phase 1 — Sourced knowledge base.** 35 Markdown files under [`docs/knowledge-base/`](docs/knowledge-base/README.md): 16 core documents, 16 competitor/technology research reports and ADR-0001. Every important claim carries a citation and evidence label; no benchmarks or APIs were invented. It covers Servo strategy, architecture, Rust stack, memory, privacy, extensions, UI/UX, theming, Windows integration, data storage, testing, a 14-stage roadmap and open questions.
- **Phase 2 — Pure Black shell prototype.** A real, launch-tested Windows executable built with `eframe` / `egui` 0.38.1. It implements the shell, Pure Black design system, internal pages, settings persistence and an explicit engine boundary that reports **Servo not attached** instead of pretending to render the web.

## Screenshots

<p align="center">
  <img src="docs/prototype/screenshots/02-pending-url.png" alt="Engine-pending page after submitting a URL" width="410">
  <img src="docs/prototype/screenshots/06-settings-appearance.png" alt="Appearance settings in the Pure Black edition" width="410">
</p>

All 14 final captures are in [`docs/prototype/screenshots/`](docs/prototype/screenshots/): comfortable new tab, engine-pending URL and search pages, engine status, collapsed sidebar, all six settings sections, compact density and the 1040×680 minimum window. The visual audit is in [DESIGN_DIRECTION.md](docs/prototype/DESIGN_DIRECTION.md).

## Current state

| Area | What works today | Evidence |
| --- | --- | --- |
| Window and chrome | Undecorated resizable window, 1440×920 default, 1040×680 minimum; merged title + tab bar with drag, double-click maximize, minimize, maximize/restore and close; neutral hover states | Verified live, screenshot 14 |
| Tabs and Spaces | Studio, Research and Personal each own their tab strip; create, switch and close tabs with `+`, active-tab `X`, `Ctrl+T`, `Ctrl+W`; `Ctrl+Tab` / `Ctrl+Shift+Tab` cycle; tabs shrink and show `+N` when full | Verified live |
| Sidebar | Collapsible via toolbar or `Ctrl+B`; Spaces with live tab counts; Library rows; "Servo not attached" row; Local profile footer with Settings and Extensions shortcuts | Verified live |
| Navigation | Omnibox with select-all replacement, `Enter` submit and `Esc` restore; Back / Forward / Reload with per-tab history; brand mark returns to New Tab; internal `tessera://` pages resolve | Verified live + unit tests |
| New tab | Centred column with local date, search/address field, three plain-text Space links and an engine-honesty footer | Verified live, screenshots 01 and 13 |
| Engine-pending pages | Every web URL or search stays local and shows the requested address or query, planned DuckDuckGo URL as text only, and honest status rows; "Back to new tab", "Edit address" and "Engine details" all work | Verified live + unit tests, screenshots 02 and 03 |
| Settings | Appearance, Performance, Privacy & security, Extensions, Engine, About; Comfortable / Compact density; Reduce motion; memory-saver mode; locked active-tab protection; pinned-tab policy; four privacy policy toggles; Reset to defaults | Verified live + unit tests, screenshots 06–13 |
| Persistence | Every setting auto-saves atomically to `%APPDATA%\Tessera\settings.json` (schema v2); survives relaunch; invalid files fall back to defaults with a notice | Verified live + unit tests |
| Honesty pages | `tessera://engine` status page and Bookmarks / History / Downloads placeholders state plainly what is not implemented | Verified live, screenshot 04 |
| Keyboard shortcuts | `Ctrl+T`, `Ctrl+W`, `Ctrl+L`, `Ctrl+B`, `Ctrl+,`, `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Enter`, `Esc` | Verified live |
| Design system | One pure-black neutral palette, bundled Geist type, Lucide icons, 0.16 s motion that Reduce motion switches to 0 s | Unit tests + screenshot audit |

**Not in this build:** web rendering, any network request, ad/tracker blocking, cookie handling, real history/bookmarks/downloads storage, tab session persistence, extension runtime, passwords, media playback, installer, auto-update, multi-window, AI features. Memory-saver and privacy settings are stored policy only; the UI says so.

## Feature status

| Feature | Status | Stage / notes |
| --- | --- | --- |
| Pure Black shell and internal pages | **Implemented** | Phase 2 / Stage 2 |
| Settings persistence (`settings.json` v2) | **Implemented** | Phase 2; policy-only performance and privacy values |
| Servo embedding spike | **Next** | Stage 1 — critical path |
| Core state, storage and sessions | Planned | Stage 3 — crate split, SQLite/redb choice, real history/bookmarks/downloads |
| Servo web rendering | Planned | Stage 4 — real pages in the content area, back/forward/reload, crash recovery |
| Multi-tab WebViews and Spaces restore | Planned | Stage 5 |
| Essential browser features | Planned | Stage 6 — history, downloads, search engines, autocomplete, private windows, import/export |
| Working privacy controls | Planned | Stage 7 — adblock-rust, per-site shields, HTTPS-first, permissions, cookie partitioning |
| Memory and tab lifecycle | Planned | Stage 8 — active/warm/frozen/discarded states, pressure policy, dashboard |
| Extension runtime | Planned | Stages 9–10 — bounded declarative runtime first, then WebExtension compatibility |
| Credentials, passkeys, media, PDF, DevTools, accessibility | Planned | Stage 11 |
| Customization and Windows integration | Planned | Stage 12 — command bar, remapping, validated CSS mods, single instance, jump lists |
| Hardening, conformance and security review | Planned | Stage 13 |
| Packaging, updates and beta release | Planned | Stage 14 |

## How it works

The Phase 2 prototype is a single Cargo package (`prototype/tessera-browser`) whose modules preserve the boundaries planned for the full workspace crates. No web-engine dependency exists in the crate.

```mermaid
flowchart TD
    UI["eframe / egui 0.38.1 shell<br/>Pure Black UI · Geist · Lucide"] --> CORE["core<br/>Spaces · tabs · history · omnibox parsing"]
    UI --> THEME["theme<br/>neutral palette · density metrics"]
    UI --> ENGINE["engine boundary<br/>EngineBackend trait"]
    ENGINE --> PLACEHOLDER["ServoNotAttached backend<br/>reports web rendering unavailable"]
    ENGINE -.->|"Stage 1 spike → Stage 4"| SERVO["Servo 0.9.0 WebView<br/>planned · not in repo"]
    UI --> PLATFORM["platform<br/>%APPDATA% path · OS info"]
    CORE --> SETTINGS["settings.json · schema v2<br/>atomic write"]
    UI --> PAGES["internal pages<br/>new tab · settings · engine · pending · library"]
```

- **Engine boundary by design.** `engine` exposes an `EngineBackend` trait and a `ServoNotAttached` implementation. Web and search submissions return a structured not-attached outcome and open `tessera://engine-pending?...`; there is no fallback engine and no hidden Chromium, WebView2, CEF, Gecko or WebKit code.
- **Immediate-mode shell.** egui paints all chrome and internal pages through a single custom layer; `glow` (OpenGL) is the Phase 2 renderer. Whether Servo composites through a shared GL context or an offscreen texture is the Stage 1 decision.
- **Pure data model.** URL/search/internal-page parsing, per-tab history stacks, tab/Space operations and settings validation live in `core` and are unit-tested without a window.
- **Local-only persistence.** Settings are pretty-printed JSON, written via temp file and rename, and sanitised on load. Legacy `theme` / `accent` keys from the earlier design are ignored.

### Design rules

- **One neutral palette:** `#000000` canvas through `#EEEEEE` primary text; every token has equal red, green and blue channels (unit-tested). No accent hues, gradients, glows, coloured shadows or blobs.
- **Typography and icons:** bundled Geist (Regular, Medium, SemiBold and Geist Mono; SIL OFL 1.1) and Lucide as the only icon family (ISC; 18 px at 1.6 px stroke for interface glyphs). No Windows system fonts, no emoji, no icon badges.
- **AIX × Dia restraint:** flat surfaces, generous negative space, a sidebar-first Spaces model, compact tabs, and a new-tab page reduced to a date, one field and three text links. No cards, widgets, feeds, badges, fake data or AI features.
- **States without colour:** hover, selected, active and disabled states use neutral surface steps, hairlines, a 2 px white rule, text weight and a primary/secondary/disabled text ramp.
- **Restrained motion:** egui `animation_time = 0.16 s`, set to `0.0` when Reduce motion is on. Nothing loops, pulses or shifts layout.
- **Honest copy:** sentence case, short labels without trailing periods, no hype, and explicit "Servo not attached" wording wherever it matters.

## Privacy and honesty

- **No telemetry, no account, no cloud.** This shell contains no network client at all.
- **No hidden engine.** Servo is the only intended engine (ADR-0001); nothing substitutes for it while it is absent.
- **No fake data.** There are no invented blocked-request counts, download speeds, history entries, bookmarks, profiles or memory savings.
- **Policy settings are labelled as policy.** Blocking, HTTPS-first, cookie and memory-saver controls are stored for the engine stage and say so on their pages.
- **Local profile only.** The only file written is `%APPDATA%\Tessera\settings.json`; tabs and Spaces live in memory for the current session.
- **No AI features.** There is no assistant, chat, prompt box, summarisation or AI copy anywhere in the product.
- **Known privacy limits:** with no engine there is no sandbox, no cookie jar, no permission enforcement and no content blocking to test. Those arrive — and will be described accurately — in Stages 4–8.

## Verification

The final Pure Black build was produced on 2026-12-17 and verified on Windows 11 Pro (build 26300, x64) with `rustc 1.100.1` / `cargo 1.100.1`.

| Check | Result |
| --- | --- |
| `cargo fmt --check` | Passed, exit 0 |
| `cargo clippy --all-targets -- -D warnings` | Passed, exit 0 |
| `cargo test` | **27 passed, 0 failed, 0 ignored** |
| `cargo build --release` | Built the delivered executable |
| Visual audit | 14 screenshots inspected; no FAIL items on final captures |
| Live interaction checks | Scripted pointer + keyboard pass on the final build |

- **Executable:** [`docs/prototype/bin/tessera-browser.exe`](docs/prototype/bin/tessera-browser.exe) — 9,231,360 bytes, built 2026-12-17 04:27:25 local time.
- **SHA-256:** `4F227820507DE1E6F8B6F79942306B6B1AD7E291C5CB11322F65D33AC7A963C7`
- **Full evidence, method and gaps:** [Development Report](docs/prototype/DEVELOPMENT_REPORT.md) and [Design Direction](docs/prototype/DESIGN_DIRECTION.md).

**Known gaps, stated plainly:** keyboard Tab traversal and visible focus rings across custom-painted controls are not implemented; no Narrator/screen-reader test has been run; quiet `#484848` text is below AA body contrast and is used only for non-essential labels (the informative new-tab footer should be raised in an accessibility pass); long Windows user names could overflow the single-line settings path; motion timing is configured but was not profiled frame-by-frame; verification covered one Windows 11 machine at 100% scaling, not high-DPI, multi-monitor or Windows 10.

## Performance

There are no Tessera browser benchmarks yet, and any number quoted without Servo attached would be meaningless. The 9.2 MB release binary is a shell-only fact, not a comparison with other browsers.

Once the engine exists, the project will publish raw results and methodology for: build time, binary size, startup time, private working set, commit size, idle CPU, and multi-tab stress at 10–50 tabs with tab-lifecycle protection rules. Targets will be set after a measured baseline exists, not before. Numbers from other projects' blog posts are not treated as benchmarks.

## Requirements

| | |
| --- | --- |
| **OS (tested)** | Windows 11 Pro, build 26300, x64. Windows 10 22H2 is the planned minimum and is **untested**. |
| **Runtime (prebuilt exe)** | An OpenGL-capable display stack for `eframe` / `glow`. No installer, no admin rights and no network access are required. |
| **Build from source** | Rust `rust-version = "1.95"` or newer (verified with 1.100.1) and Cargo; MSVC toolchain on Windows. Fonts and icons are embedded, so no extra asset step is needed. |
| **Tested on** | One Windows 11 machine at 100% scaling. High-DPI, Windows 10, multi-monitor drag and snap layouts are untested. |

## Building and running

Run the prebuilt prototype directly:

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

`target/` is git-ignored. `egui-lucide` rasterises SVG through `resvg` / `tiny-skia`, which makes the release build slower and larger than a plain egui shell. [`docs/prototype/bin/tessera-browser.exe`](docs/prototype/bin/tessera-browser.exe) is a byte-identical copy of the release build referenced above.

## Repository structure

```text
continue/
├── docs/
│   ├── PHASE_2_PROTOTYPE.md          # Phase 2 brief and acceptance rules
│   ├── knowledge-base/               # Phase 1: 35 sourced Markdown files
│   │   ├── 01–16_*.md                # vision, market, Servo, stack, memory, privacy,
│   │   │                             # extensions, scope, UI, theming, Windows, data,
│   │   │                             # testing, roadmap, open questions
│   │   ├── decisions/                # ADR-0001: Servo as the rendering engine
│   │   └── research/                 # 16 competitor/technology research reports
│   └── prototype/
│       ├── DESIGN_DIRECTION.md       # Pure Black rationale + screenshot PASS/FAIL audit
│       ├── DEVELOPMENT_PLAN.md       # executed Phase 2 plan
│       ├── DEVELOPMENT_REPORT.md     # final report, verification, limitations
│       ├── bin/tessera-browser.exe   # delivered release build
│       └── screenshots/              # 14 final Pure Black captures
├── prototype/
│   └── tessera-browser/
│       ├── Cargo.toml / Cargo.lock
│       ├── assets/fonts/             # Geist TTFs + OFL.txt + LICENSE.txt
│       └── src/
│           ├── main.rs               # eframe/glow entry, viewport defaults
│           ├── theme.rs              # Pure Black tokens, metrics, Geist setup, tests
│           ├── core/                 # tabs, Spaces, history, URL parsing, settings v2
│           ├── engine/               # EngineBackend trait + ServoNotAttached
│           ├── platform/             # app-data path, OS info
│           └── ui/                   # titlebar, tabs, sidebar, toolbar, pages, widgets
├── .opencode/                        # project-local agent configuration and skills
├── AGENTS.md / RUST_AGENT_RESOURCES.md / ANTI_SLOP_WEBSITES.md
└── README.md
```

## Roadmap

The roadmap is a sequence of stages with explicit exit gates. The next stage does not begin until the previous gate is met, and the Stage 1 spike is the critical path before engine work commits to an architecture.

| # | Stage | Status | Exit gate |
| --- | --- | --- | --- |
| 1 | Research and architecture validation | **Next** | Servo 0.9.0 + winit/egui spike renders real local HTML with our chrome; compositing, input/IME, AccessKit and Windows behaviour tested; build/memory baseline measured; compositing ADR and go/no-go recorded |
| 2 | Shell prototype and design system | **Done (Phase 2)** | Build, launch, screenshot and clean exit — delivered in this repository |
| 3 | Core state, storage and profile foundation | Planned | Crate split, storage/migration tests pass, full internal-page session survives restart, no blocking I/O on the UI thread |
| 4 | Servo engine embedding and rendering | Planned | Typing a URL loads the page through Servo in the active tab; back/forward/reload and crash recovery work; internal pages still work; baseline measured; no fallback engine |
| 5 | Multi-tab WebViews, Spaces and navigation | Planned | 10+ tabs across Spaces switch/close/reopen with correct content; one tab crash does not kill the UI; lazy session restore |
| 6 | Essential browser functionality | Planned | Real history, bookmarks, downloads, search engines, autocomplete, error pages, private windows, clear-data and import/export work and survive restart |
| 7 | Privacy, content blocking and security | Planned | Default lists block a measured share of test ad/tracker requests; shields, HTTPS-first, default-deny permissions and exceptions work and are tested against a local server |
| 8 | Memory and tab lifecycle system | Planned | 20–50 tab stress tests show measurable memory reduction under a published protocol; protected tabs never sleep; dashboard shows real metrics |
| 9 | Extension runtime, phase 1 | Planned | Reviewed declarative extension installs with explicit permissions, blocks test requests via static rules, applies cosmetic CSS and cannot exceed declared permissions |
| 10 | Extension runtime, phase 2 | Planned | A declared MV3 subset passes a conformance suite and a small corpus of real extensions with honest, public compatibility limits |
| 11 | Credentials, passkeys, media, PDF/printing, DevTools, accessibility | Planned | Vault works with OS storage; common media and PDF/print flows work; DevTools usable; Narrator smoke tests pass; unsupported items listed |
| 12 | Customization, UX polish and Windows integration | Planned | Optional themes/mods, command bar, remapping, single-instance, protocol arguments and Windows integration tests pass |
| 13 | Hardening, conformance, performance validation and security review | Planned | Agreed real-site threshold met; no S0/S1 defects; benchmark report and external security review published; accessibility core flows verified |
| 14 | Packaging, updates, beta and release operations | Planned | Signed installer and automatic updates work on clean Windows 10/11 VMs; default-browser flow verified; support and security docs published |

Full stage details, parallel workstreams and risks: [`docs/knowledge-base/15_ROADMAP_AND_MILESTONES.md`](docs/knowledge-base/15_ROADMAP_AND_MILESTONES.md).

## Documentation

- [Knowledge base index](docs/knowledge-base/README.md) — start here for the sourced research and design record.
- [Phase 2 Development Report](docs/prototype/DEVELOPMENT_REPORT.md) — verified scope, commands, executable hash, gaps and shutdown/publication record.
- [Design Direction](docs/prototype/DESIGN_DIRECTION.md) — Pure Black edition rationale and screenshot PASS/FAIL audit.
- [Development Plan](docs/prototype/DEVELOPMENT_PLAN.md) — the executed Phase 2 plan.
- [Servo Engine Strategy](docs/knowledge-base/03_SERVO_ENGINE_STRATEGY.md) — why Servo, embedding routes and engine gates.
- [Open Questions](docs/knowledge-base/16_OPEN_QUESTIONS.md) — what the Stage 1 spike and later stages must answer.
- [ADR-0001: Servo as the Rendering Engine](docs/knowledge-base/decisions/ADR-0001-SERVO-AS-RENDERING-ENGINE.md).

### How claims are labelled

Claims in the knowledge base and reports carry evidence labels: **Verified** (measured on real hardware by this project, or read in official documentation), **Reported** / **Vendor claim** (a third party's own statement, not reproduced here), and **Recommendation** / **Planned** (proposed, not built). A claim without evidence is not treated as a fact.

## Frequently asked questions

**Is Tessera a working browser right now?**
No. It is a verified browser shell. It has tabs, Spaces, an omnibox, internal pages and local settings, but it cannot load websites because Servo is not attached.

**What happens if I type a URL or search?**
The shell parses it, keeps it local, and opens a labelled engine-pending page showing what was requested and that nothing was fetched. No network request is made.

**Does it secretly use Chromium, WebView2, CEF or Gecko?**
No. None of those are dependencies, and there is no fallback path. Servo is the only intended engine.

**Can I use it as my daily browser?**
Not yet. Daily browsing needs Stages 4–6 at minimum: real rendering, multi-tab engine lifecycle and essential features such as history, downloads and search.

**Why are there settings for blocking and memory saver if nothing blocks or sleeps yet?**
They define and persist the product's intended policy now, and their pages state clearly that they have no runtime effect until Servo is integrated.

**Does it collect any data?**
No telemetry, analytics or accounts exist in the shell, and there is no network code to send anything.

**Will it support Chrome extensions?**
The plan is a bounded, permission-reviewed WebExtension runtime in Stages 9–10 with a published capability matrix — not a promise of full Chrome Web Store compatibility.

**Does it work on Windows 10, high-DPI displays or multiple monitors?**
Only Windows 11 at 100% scaling on one machine has been tested so far. Windows 10 22H2 and high-DPI behaviour are planned and untested.

**Who made the fonts and icons?**
Geist is by The Geist Project Authors / Vercel, used under SIL OFL 1.1 with licence texts in `prototype/tessera-browser/assets/fonts/`. Icons are from Lucide via `egui-lucide` under ISC (Feather-derived icons MIT).

## Contributing

This is an early-stage project with no contribution guide yet. The most useful contributions right now are:

- Corrections or stronger sources for claims in the knowledge base.
- Review of the Pure Black UI for accessibility, Windows high-DPI and keyboard gaps.
- Reproducing the Stage 1 Servo embedding spike on other Windows configurations.
- Later: serving as a tester on Windows 10, AMD/Intel GPUs or high-DPI setups.

Open an issue first for anything non-trivial. Never fabricate benchmarks, compatibility claims or test results — if something was not verified, say so.

## Licensing

No project-wide licence has been chosen yet. Until a `LICENSE` file is added, the Tessera source code and documentation are not licensed for redistribution or reuse.

Third-party material already carries its own terms:

- **Geist fonts** — SIL Open Font License 1.1; full texts at `prototype/tessera-browser/assets/fonts/OFL.txt` and `LICENSE.txt`.
- **Lucide icons** via `egui-lucide` — ISC; Feather-derived icons MIT. See the crate metadata for details.
- **Rust dependencies** — predominantly MIT OR Apache-2.0; exact versions are pinned in `Cargo.lock`.
- **Research and competitor names** — cited for analysis only; names, logos and trademarks belong to their respective owners.

---

<p align="center">
  <strong>Built with Rust. Designed for Windows. Evidence over adjectives.</strong><br>
  <sub>
    <a href="https://github.com/new-sinote/continue">Repository</a> ·
    <a href="docs/prototype/DEVELOPMENT_REPORT.md">Phase 2 report</a> ·
    <a href="https://github.com/new-sinote/continue/issues">Issues</a>
  </sub>
</p>
