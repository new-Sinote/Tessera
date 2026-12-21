# Tessera Browser - Knowledge Base

**Status:** Phase 1 knowledge base complete for the 2026-12-17 research pass.
**Scope:** A new Windows desktop browser built on **Servo and Rust**, designed for memory/performance efficiency, privacy, real browser functionality, beautiful UI, and deep customization.
**Codename:** **Tessera** is a working codename (a tessera is a tile in a mosaic - many spaces and tabs forming one calm surface). It is not trademark-cleared; see [Open Questions](16_OPEN_QUESTIONS.md).

> **Prime decision:** Servo is the rendering engine. We never silently substitute Chromium, Blink, Gecko, WebKit, WebView2, or CEF. If Servo cannot do something yet, we document the gap and build toward it.

> **SUPERSEDED 2026-12-18:** the prime decision above was reversed by owner direction — Servo was removed and CEF is now the sole engine (see `docs/prototype/ENGINE_COMPARISON.md` and `decisions/README.md`). The engine-framing docs (03/04/05/08/10/11/15, ADR-0001/0002) are historical; surviving principles remain as marked in each doc.

## How to read this knowledge base

1. Start with [Project Vision](01_PROJECT_VISION.md) and [Market and Competitor Landscape](02_MARKET_AND_COMPETITOR_LANDSCAPE.md).
2. Read the engine and architecture set: `Servo Engine Strategy` (removed 2026-12-21; see git history), `Architecture Overview` (removed 2026-12-21; see git history), `Rust Tech Stack` (removed 2026-12-21; see git history).
3. Read the product/engineering pillars: [Memory and Performance](06_MEMORY_AND_PERFORMANCE.md), [Privacy and Security](07_PRIVACY_AND_SECURITY.md), `Extension Compatibility` (removed 2026-12-21; see git history).
4. Read the build-out set: [Functionality Scope](09_BROWSER_FUNCTIONALITY_SCOPE.md), `UI/UX Design System` (removed 2026-12-21; see git history), `Theming and Customization` (removed 2026-12-21; see git history), [Windows Integration](12_WINDOWS_INTEGRATION.md), [Data and Storage](13_DATA_MODEL_AND_STORAGE.md), [Testing and Quality](14_TESTING_AND_QUALITY.md).
5. Finish with `Roadmap` (removed 2026-12-21; see git history) and [Open Questions](16_OPEN_QUESTIONS.md).
6. Decisions live in [decisions/README.md](decisions/README.md); the engine decision is [ADR-0001](decisions/ADR-0001-SERVO-AS-RENDERING-ENGINE.md).
7. Raw evidence, methodology notes, and full source tables are in [`research/`](research/).

## Evidence labels used throughout

| Label | Meaning |
|---|---|
| **Confirmed / Verified** | Checked directly in official source, documentation, repository metadata, or API on 2026-12-17. |
| **Project claim / Vendor claim** | Stated or measured by a project about itself; not independently reproduced here. |
| **Independent** | Third-party measurement or reporting; cite the original, not this KB, for external use. |
| **Reported / Secondary** | Credible secondary reporting not verified against primary source in this pass. |
| **Interpretation / Assessment** | Our reasoning from cited facts; not a fact about the world. |
| **Recommendation** | Proposed decision, not implemented reality. |
| **Open question** | Unresolved; needs a spike, measurement, or decision. |

All access dates are **2026-12-17** unless stated otherwise. Release dates, stars, and versions are snapshots and will drift.

## Core documents

| # | Document | What it answers |
|---|---|---|
| 01 | [Project Vision](01_PROJECT_VISION.md) | Why this browser exists, who it is for, what "better" means, non-goals. |
| 02 | [Market and Competitor Landscape](02_MARKET_AND_COMPETITOR_LANDSCAPE.md) | How 13+ browsers/engines compare and what to learn or avoid. |
| 03 | `Servo Engine Strategy` (removed 2026-12-21; see git history) | What Servo does today, its WPT evidence, gaps, embedding route, upgrade/LTS plan. |
| 04 | `Architecture Overview` (removed 2026-12-21; see git history) | Crate boundaries, main-thread rule, engine/browser responsibilities, data flows. |
| 05 | `Rust Tech Stack` (removed 2026-12-21; see git history) | Chosen UI toolkit, core crates, versions, and why alternatives were rejected. |
| 06 | [Memory and Performance](06_MEMORY_AND_PERFORMANCE.md) | Memory sources, Windows metrics, tab lifecycle, safeguards, benchmark protocol. |
| 07 | [Privacy and Security](07_PRIVACY_AND_SECURITY.md) | Threat model, defaults, content blocking, permissions, sandbox reality, updates, credentials. |
| 08 | `Extension Compatibility` (removed 2026-12-21; see git history) | What makes Chrome extensions work, MV2/MV3 differences, runtime architecture, phased plan. |
| 09 | [Browser Functionality Scope](09_BROWSER_FUNCTIONALITY_SCOPE.md) | Full browser feature inventory with MVP / later / research tiers. |
| 10 | UI/UX Design System | Superseded — current design lives in `../../.opencode/skills/tessera-ui-design-system/SKILL.md` and `theme.rs`. |
| 11 | Theming and Customization | Superseded — current tokens/theme live in `theme.rs`; see the UI design skill. |
| 12 | [Windows Integration](12_WINDOWS_INTEGRATION.md) | Custom title bar, default browser, notifications, installer/updater, single instance. |
| 13 | [Data Model and Storage](13_DATA_MODEL_AND_STORAGE.md) | Profiles, schema, sessions, sync, import/export, secrets, migrations. |
| 14 | [Testing and Quality](14_TESTING_AND_QUALITY.md) | Test pyramid, engine conformance, performance gates, security, release criteria. |
| 15 | `Roadmap and Milestones` (removed 2026-12-21; see git history) | 14 stages from architecture validation to packaged release, dependencies and risks. No invented dates. |
| 16 | [Open Questions](16_OPEN_QUESTIONS.md) | Unresolved technical, product, legal, and organizational questions. |

## Research library (`research/`)

### Engine and browser projects

| File | Subject | Headline finding |
|---|---|---|
| [SERVO_RESEARCH.md](research/SERVO_RESEARCH.md) | Servo engine | v0.9.0 (2026-12-11); WPT latest run 67.6% tests / 93.8% subtests; WebRTC 4.8%; no extensions; no Windows sandbox guarantee; embeddable via `!Send` Rust API. |
| [GALILEO_RESEARCH.md](research/GALILEO_RESEARCH.md) | Galileo (Servo-derived) | Promising but early; no public engine/browser source or release; extension catalog is a bounded reviewed subset, not general Chrome compatibility. |
| [LIGHT_BROWSER_RESEARCH.md](research/LIGHT_BROWSER_RESEARCH.md) | Light Browser | Closed-source C++ shell on WebView2; author-reported memory wins; useful tab-sleeping/methodology lessons, wrong foundation for us. |
| [UNGOOGLED_CHROMIUM_RESEARCH.md](research/UNGOOGLED_CHROMIUM_RESEARCH.md) | ungoogled-chromium | Patch set removing Google service dependencies; no official binaries/auto-update; Safe Browsing removed. |
| [FIREFOX_RESEARCH.md](research/FIREFOX_RESEARCH.md) | Firefox / Gecko | Independent engine benchmark; pressure-driven, protection-aware Tab Unloading; WebExtensions compatibility is not identical to Chrome. |
| [BRAVE_RESEARCH.md](research/BRAVE_RESEARCH.md) | Brave | Chromium + `brave-core`; native Rust `adblock-rust`; per-site Shields UX and fingerprinting defense reference. |
| [HELIUM_RESEARCH.md](research/HELIUM_RESEARCH.md) | Helium | Chromium-based privacy-focused beta; "no background requests without consent", signed releases, self-hostable services. |
| [VIVALDI_RESEARCH.md](research/VIVALDI_RESEARCH.md) | Vivaldi | Customization benchmark (stacks, workspaces, command chains, hibernation); closed HTML/JS UI over Chromium. |
| [ARC_RESEARCH.md](research/ARC_RESEARCH.md) | Arc | Primary UX inspiration (Spaces, sidebar, command bar, splits); sunset 2026-12-22, cautionary tale on closed platforms. |
| [DIA_RESEARCH.md](research/DIA_RESEARCH.md) | Dia | Chromium-based successor to Arc; work-oriented UX inspiration; proprietary engine is not reusable. |
| [ZEN_RESEARCH.md](research/ZEN_RESEARCH.md) | Zen Browser | Firefox fork; calm design, Workspaces, Compact Mode, Glance, Split View, Zen Mods; UI inspiration. Refreshed 2026-12-19 (1.27.1b / Firefox 162.0.1). |
| [MAGNETITE_RESEARCH.md](research/MAGNETITE_RESEARCH.md) | Magnetite | Closest architectural peer: Rust shell on its own CEF build; Spaces, 4-pane split, archive-on-close, unloading, per-Space logins, E2E sync. EUPL-1.2 - ideas only. |
| [OYA_RESEARCH.md](research/OYA_RESEARCH.md) | Oya | Two same-named projects: `Jatwaa/oya-browser` (egui + WebView2, MIT/Apache, security-first shell: Hello consent gates, sealed settings, DPAPI vault) and the org Oya AI-agent product (context only). |
| [WOVEN_RESEARCH.md](research/WOVEN_RESEARCH.md) | Woven | Arc-style ungoogled-chromium + GPUI Rust UI; Windows uses chrome.exe + Browser.dll (same bootstrap pattern we ship); agent threads with permission modes. GPL-3.0 - ideas only. |
| [IMC_BROWSE_RESEARCH.md](research/IMC_BROWSE_RESEARCH.md) | IMC-Browse | Practical Windows CEF browser: sandbox, hibernation, ghost tabs, extensions, signed updates; also bootstrap+DLL layout. Unlicensed - ideas only. |
| [FLOORP_RESEARCH.md](research/FLOORP_RESEARCH.md) | Floorp | Firefox fork with signed installer, notarized macOS, broad packaging, sponsorship model; release-engineering reference. MPL-2.0. |
| [FERRITE_RUSTCHROME_RESEARCH.md](research/FERRITE_RUSTCHROME_RESEARCH.md) | Ferrite / RustChrome | Lightweight implementations: Ferrite (from-scratch Rust engine, GPUI, no licence); RustChrome (MIT shell on WebKitGTK/WebView2, privacy-by-default, claim-by-claim verification docs). |
| [QUTEBROWSER_RESEARCH.md](research/QUTEBROWSER_RESEARCH.md) | qutebrowser | Included to study its very low RAM usage/memory behaviour as a QtWebEngine browser; not a UI or keyboard inspiration. |

| [COMPETITIVE_LESSONS.md](research/COMPETITIVE_LESSONS.md) | Synthesis of all peer studies | What to learn from each project and apply in Tessera, mapped to roadmap stages (R4-R7), plus what we deliberately do not adopt. Start here when planning a stage. |

### Technical research

| File | Subject | Headline finding |
|---|---|---|
| [RUST_STACK_AND_WINDOWS_RESEARCH.md](research/RUST_STACK_AND_WINDOWS_RESEARCH.md) | Servo embedding, UI toolkits, crates, Windows APIs | Servo embedding is low-level and moving; winit + egui is the servoshell-proven shell; five-crate architecture; default browser must be user-chosen. |
| [PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md) | Memory, tab lifecycle, benchmarks | Working set, private working set, and commit are different; freeze proactively, discard conservatively; Windows benchmark protocol. |
| [PRIVACY_SECURITY_RESEARCH.md](research/PRIVACY_SECURITY_RESEARCH.md) | Privacy/security techniques and limits | Defaults, adblock-rust, HTTPS-first, partitioning, permissions, sandbox gap, Safe Browsing tradeoff, secure updates, credentials. |
| [EXTENSION_COMPATIBILITY_RESEARCH.md](research/EXTENSION_COMPATIBILITY_RESEARCH.md) | Chrome/WebExtension compatibility | Compatibility is a runtime (isolated worlds, background lifecycle, privileged brokers, permissions, UI, network hooks), not a polyfill; phased architecture. |

## Non-negotiable project constraints

1. **Servo is the engine.** No silent substitution with Chromium, WebView2, CEF, Gecko, or WebKit. See [ADR-0001](decisions/ADR-0001-SERVO-AS-RENDERING-ENGINE.md).
2. **Rust-first.** Shell, core, engine glue, sandbox-host logic, and extension broker are Rust. C/C++ only where an upstream dependency requires it.
3. **Memory and performance are the highest priorities**, measured honestly with defined Windows metrics and workload success.
4. **Chrome extension compatibility is a real architecture goal**, implemented as a browser-owned runtime around Servo. Never claim compatibility beyond tested evidence; Galileo is not proof of full compatibility.
5. **Privacy by default, with no secret telemetry.** Every network contact must be user-requested, functional, and disclosed.
6. **Beauty and deep customization are features, not decoration.** The UI has its own identity inspired by Dia, Arc, Zen, Brave, Helium, Chrome/Edge, and Vivaldi - never a generic widget demo, never a clone.
7. **Full browser functionality** is the end state: navigation, tabs/spaces, sessions, history, bookmarks, downloads, passwords/autofill/passkeys, media, extensions, printing/PDF, devtools, Windows integration, updates.
8. **No fabricated evidence.** Benchmarks keep their metric, tool, hardware, and source; vendor claims are labelled as such.

## Current status and next step

- Phase 1 research and KB: this directory. Research files are evidence notes; core docs are the synthesis.
- Phase 2: the first Windows shell prototype and its plan/report live under `docs/prototype/`: [Development Plan](../prototype/DEVELOPMENT_PLAN.md), [UI design skill](../../.opencode/skills/tessera-ui-design-system/SKILL.md), [Development Report](../prototype/DEVELOPMENT_REPORT.md), [executable](https://github.com/new-Sinote/continue) (bundle rebuilt locally; `docs/prototype/bin/` copy removed in cleanup) and [14 screenshots](../prototype/screenshots/). The final build implements the Pure Black edition (AIX × Dia) shell. Project overview, current state and roadmap are summarized in the top-level [`README.md`](../../README.md).
- The prototype's content area is clearly labelled and is **not** a rendering engine: Servo is not attached in Phase 2. See the Development Report for verified scope, commands and known gaps (keyboard traversal, screen readers, DPI).

## Maintenance rules

- Add new sources with title, URL, publication/release date when available, access date, and what they support.
- Never overwrite a research file's evidence with a stronger claim than its label.
- Update [Open Questions](16_OPEN_QUESTIONS.md) when a decision is made and add an ADR where appropriate.
- Re-verify version numbers, release dates, and benchmark figures at each planning milestone; they are snapshots.
