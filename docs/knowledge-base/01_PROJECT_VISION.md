# 01 - Project Vision

**Status:** Foundational. Adopted 2026-12-17.
**Evidence basis:** [Market landscape](02_MARKET_AND_COMPETITOR_LANDSCAPE.md), `Servo strategy` (removed 2026-12-21; see git history), [Performance research](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md), `UI/UX design system` (removed 2026-12-21; see git history).

## One sentence

**Tessera** (working codename) is a Windows desktop browser built on **Servo and Rust** that feels calm and personal, respects the user's memory, privacy, and data, and grows into a full-featured browser with real Chrome extension compatibility and deep customization.

## Why this project exists

Modern browsers have three recurring problems that our research documents:

1. **Memory and performance pain.** Users routinely run many tabs and see high RAM use. Light Browser's author-reported benchmark claims 631 MB private working set at 10 tabs versus 2,522 MB for Chrome 158 and 1,501 MB for Edge 158 on one machine - a vendor claim, not independently reproduced, but it reflects a real user complaint. **[Vendor claim]** ([Light performance page](https://lightbrowser.net/performance/), accessed 2026-12-17; see [Light research](research/LIGHT_BROWSER_RESEARCH.md)).
2. **Few independent engines.** Nearly every alternative browser - Brave, Vivaldi, Arc, Dia, Helium, ungoogled-chromium, Light, qutebrowser - is built on Chromium or Gecko (Firefox/Zen). Servo is the only actively developed independent engine in Rust with an embeddable API. **[Verified]** ([Servo research](research/SERVO_RESEARCH.md); competitor files under `research/`).
3. **Closed or fragile platforms.** Arc is being sunset on 2026-12-22 and users are being migrated to Dia; its UI was proprietary. **[Verified]** ([A farewell to Arc](https://arc.net/farewell), accessed 2026-12-17). Light Browser's source is private. Vivaldi's UI is closed. Trust requires openness and portability.

We believe a browser can be **faster and lighter by architecture, private by default, beautiful enough to enjoy every day, and customizable enough to feel like yours** - while being built in the open on a Rust-first stack.

## Target users

| Persona | Needs | How we serve them |
|---|---|---|
| **Memory-conscious power user** | 20-50 tabs, calls, docs, research, without the machine thrashing | Tab lifecycle (active/warm/frozen/discarded) with safeguards, transparent memory UI, honest benchmarks, lightweight shell |
| **Privacy-minded everyday user** | No default telemetry, strong tracker blocking, clear per-site controls | Privacy-by-default settings, Shields-style panel, permission prompts, no background contacts without disclosure |
| **Design-sensitive switcher** | A browser that feels crafted, keyboard-friendly, organized around spaces and tabs | Sidebar-first layout, Spaces/Workspaces, command bar, calm theme system, compact mode |
| **Tinkerer / developer** | Themes, shortcuts, commands, custom CSS, devtools, extension support | Token-based themes, validated user CSS, command registry, optional command-line/devtools surfaces |
| **Extension-dependent user** | Chrome extensions they rely on | Incremental, honest WebExtension runtime - starting with a capability matrix, not marketing |

Non-users for the first releases: enterprises needing managed policy today, users who require DRM video/WebRTC on day one, and anyone expecting 100% Chrome parity before the engine and extension runtime mature. **[Interpretation]**

## Product principles (in priority order)

1. **Correct and trustworthy before fast.** A fast browser that loses form data, breaks logins, or leaks data is a failure. This is why the tab-lifecycle safeguard list is strict and why we do not ship fake compatibility claims. **[Requirement]**
2. **Memory and performance by design.** Measure private working set, commit, process count, startup, input latency, and workload success. Freeze proactively, discard conservatively. Never adopt heap-halving tricks that break complex apps (Light Browser's Figma out-of-memory report is the cautionary example). **[Evidence: Performance research]**
3. **Privacy without theater.** Default-deny permissions, block third-party cookies by default, HTTPS-first, tracker/fingerprint protection, no telemetry by default, an endpoint list users can read. State plainly that Servo on Windows does not yet provide a sandbox; do not market it as sandboxed. **[Evidence: Privacy research]**
4. **Full browser functionality.** A browser must navigate, organize, remember, download, fill passwords, play media, print, run devtools, update itself, and integrate with Windows. Extensions are core functionality, not a plugin. **[Requirement]**
5. **Beauty as a feature.** The shell should have an original, cohesive identity: calm surfaces, clear hierarchy, restrained motion, crisp typography and disciplined colour. The Phase 2 prototype implements the owner's Pure Black edition (one neutral black-to-white ramp, Geist type, Lucide icons); future customization remains a goal. We take inspiration from AIX, Dia, Arc and Zen without copying trade dress. **[Requirement; Phase 2 subset implemented]**
6. **Deep customization.** Themes, density, accent colors, layout modes, command/keybinding remapping, and safe CSS snippets - all with reset-to-default. The Phase 2 shell implements density, Reduce motion and stored policy settings only; the rest is future work. **[Requirement; see Doc 11]**
7. **Open and portable.** Open source, exportable data, no forced accounts, self-hostable optional services, no vendor lock-in. **[Recommendation / requirement from Arc and Light lessons]**

## What "better" means (measurable outcomes)

We will not promise numbers we have not measured here. The target outcomes to validate in spikes and benchmarks are:

- **Memory:** at equal tab counts and workloads, compare against Chromium/Gecko browsers using the same machine, metric (private working set + commit), run count, and protection rules. Publish the raw protocol. No number is claimed until measured. **[Interpretation/Recommendation]**
- **Startup and responsiveness:** cold/warm start to interactive window, tab switch latency, and input-to-paint; measured with the protocol in [Performance research](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md).
- **Workload success:** the share of a fixed top-sites and real-task list that works (login, docs, video, maps, checkout, webmail, calls). Memory wins that lower task success do not count. **[Recommendation]**
- **Energy/CPU idle:** background tabs should approach zero CPU via freezing. **[Interpretation]**
- **Trust:** zero default telemetry; every background endpoint documented; crash/update security verified. **[Requirement]**

## Non-goals (at least through v1)

- Building on Chromium, WebView2, CEF, Gecko, or WebKit. This is a hard constraint.
- Replacing Servo with another engine behind the scenes.
- A closed-source shell or account-gated core experience.
- Being an AI-first product. AI or assistants may be optional additions later; they are not the browser's identity. Arc's pivot toward an AI-first successor is a cautionary lesson. **[Interpretation]**
- Enterprise device management, mobile browsers, or a full email client in the first releases.
- Claiming "Chrome extension compatible" before a runtime and conformance suite prove it.

## Working codename and identity

- **Name:** Tessera (working codename; trademark search required before public use).
- **Wordmark feel:** lowercase "tessera" in Geist beside a monochrome 2×2 mosaic mark on a pure-black canvas (Pure Black edition, implemented in Phase 2).
- **Tagline direction:** "Calm. Fast. Yours." (working).
- **Design inspirations:** Arc/Dia (sidebar-first spatial model, command bar, splits), Zen (calm visual language, compact mode, workspaces), Vivaldi (power-user customization and tab tools), Brave/Helium (visible privacy controls, no-nonsense defaults), Chrome/Edge (clarity and reliability), Firefox (protection-aware tab unloading and transparency). qutebrowser is **not** a UI inspiration; it was researched for its memory behaviour. All references are for ideas; our identity is original.

## Success criteria for the first prototype (Phase 2)

A Windows executable that opens a polished, browser-like window with custom title bar, tab bar, navigation controls, address bar, sidebar, new-tab page, settings interface, and a clearly labelled Servo-ready content area; builds from documented source; verified by launch, screenshot, and clean exit; with honest documentation of what is not integrated yet. The prototype does **not** yet render websites, because Servo engine integration is a separate, later stage documented in `Roadmap` (removed 2026-12-21; see git history). **[Requirement: Phase 2 brief]**

## Long-term vision

A browser that earns a place as a daily driver on Windows because it is:

- **Lean at 30 tabs** where others grow heavy;
- **Private by default** without breaking the web;
- **Extensible** with a credible path to Chrome extensions and native Rust extensions;
- **Genuinely customizable and beautiful**;
- **Built on an independent Rust engine**, contributing fixes upstream to Servo and proving the engine can power a real product.

That is the mission. The `roadmap` (removed 2026-12-21; see git history) turns it into stages.
