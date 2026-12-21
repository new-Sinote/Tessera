# 02 - Market and Competitor Landscape

**Status:** Snapshot as of 2026-12-17.
**Evidence basis:** detailed files in [`research/`](research/). Each competitor has a dedicated research file with sources. This document synthesizes; consult the research files for citations and nuance.

## Summary table

| Browser / project | Engine / foundation | License / openness | Status at access | Primary lesson for Tessera |
|---|---|---|---|---|
| **Servo** (engine) | Servo (Rust) | MPL-2.0, open | v0.9.0, 2026-12-11; active | Our engine. Real momentum (WPT, Speedometer) but pre-1.0, no extensions, Windows sandbox gap. |
| **Galileo** | Servo-derived | Engine/browser source not public; extension catalog public (MIT) | Pre-alpha; no public release found | Direct precedent; bounded extension runtime; truthful capability labelling. Not proof of Chrome extension compatibility. |
| **Light Browser** | Chromium via WebView2, C++ shell | Closed source; no license detected | v1.31.1, 2026-12-15; 8 stars | Tab sleeping UX and memory marketing; single-machine vendor numbers; Figma OOM warning on low-end flags. Foundation rejected. |
| **ungoogled-chromium** | Chromium + patch set | BSD-3-Clause | Tag `159.0.8154.58-1`, 2026-12-09 | Domain substitution and no-service-dependency discipline; no official binaries/auto-update; disables Safe Browsing. |
| **Firefox** | Gecko + SpiderMonkey | Open source (MPL-2.0 per file) | 162.0.1 stable (2026-12-17 API), ESR 153.9; repo active | Protection-aware memory-pressure Tab Unloading; about:unloads transparency; WebExtensions differ from Chrome. |
| **Brave** | Chromium + `brave-core` | MPL-2.0 core; open | Active, tracks Chromium ~4 weeks; 1.101.x on Chromium 159 (2026-12-16) | `adblock-rust` native Rust filter engine; per-site Shields UX; fingerprinting farbling; crowded product surface is a caution. |
| **Helium** | Chromium + ungoogled heritage | GPL-3.0 original, BSD-3-Clause imported | Beta; Windows 0.23.3.1, 2026-12-16 on Chromium 159 | Privacy-by-default, no background requests without consent, signed releases, self-hostable services; password manager/sync not fully shipped. |
| **Vivaldi** | Chromium + C++ backend + HTML/JS UI | Partial: Chromium changes BSD; UI closed | Snapshot 7.9.3970 (2026-03) / stable 8.3 on Chromium 156 (Dec 2026) | Power-user customization benchmark; closed, obfuscated UI and no reproducible builds; weak default blocker. |
| **Arc** | Chromium + proprietary UI | Closed source | Sunset **2026-12-22**; migration to Dia | Sidebar-first Spaces, command bar, splits, polish; closed platform can be withdrawn. |
| **Dia** | Chromium | Closed source | Active; 1.62.0 (2026-12-15) | Work-oriented successor to Arc; UX ideas (Spaces, Splits, Peek, Auto-Archive) only. |
| **Zen Browser** | Firefox/Gecko fork | MPL-2.0 | 1.26b (2026-12-10), based on Firefox 162; Twilight 1.27t | Calm design, Workspaces, Compact Mode, Glance, Split View, Zen Mods; betas and fork maintenance cost. |
| **qutebrowser** | QtWebEngine (Chromium) + Python/Qt | GPL-3.0 | v3.7.0, 2026-04-03; active repo | Researched for its very low RAM usage / memory behaviour (QtWebEngine browser with a small shell); not a UI inspiration. Single-maintainer sustainability risk. |
| **WebView2 / Electron / Tauri default** | Chromium | Proprietary runtime / open wrappers | Mature | Runtimes, not browsers. Explicitly rejected as our foundation. |

## What the landscape tells us

### 1. Almost nobody is building an independent desktop engine

Every consumer alternative in the table except Firefox is Chromium-based. Firefox is Gecko. Servo is the only active independent engine with an embeddable Rust API and an explicit goal of being lightweight and embeddable. **[Verified across research files]** ([Servo site](https://servo.org/), accessed 2026-12-17)

That makes our choice simultaneously **high-risk** (engine compatibility, security, media, extensions) and **high-differentiation** (nobody else can offer a genuinely independent, Rust-first, memory-efficient browser on Windows).

Galileo shows others see the same opening, but its public evidence is early-stage. **[Galileo research](research/GALILEO_RESEARCH.md)**

### 2. Memory is a real battleground - but claims are fragile

- Light Browser markets aggressive memory wins using a WebView2 shell; its numbers are author-run, single-machine, and it openly reports trade-offs. It also had to remove a low-end memory mode after heavy apps ran out of memory. **[Vendor claim]** ([Light performance](https://lightbrowser.net/performance/); [author post](https://datunashvili.com/blog/light-browser-low-end-mode-figma-oom))
- Firefox unloads tabs reactively under memory pressure, explicitly protecting media, Picture-in-Picture, and WebRTC tabs, and exposes `about:unloads`. **[Verified]** ([Mozilla Support, updated 2026-10-16](https://support.mozilla.org/en-US/kb/unload-inactive-tabs-save-system-memory-firefox))
- Chrome/Edge have Memory Saver / sleeping tabs with safeguards, built on the same freeze/discard concepts. **[Verified per Performance research]**
- Servo reports large Servo-vs-Servo memory improvements between 0.6.0 and 0.9.0; those are not comparisons to Chrome. **[Project claim]** ([Servo 0.9.0](https://servo.org/blog/2026/12/11/servo-0.9.0-release/))

**Our stance:** memory efficiency is a core differentiator, but our claims will follow the measurement protocol in [Performance research](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md) and [Memory and Performance](06_MEMORY_AND_PERFORMANCE.md). We will never copy Light's low-end heap-halving trick or present vendor data as independent. **[Recommendation]**

### 3. Privacy features are becoming table stakes; defaults and honesty differ

- **Brave** contributes a reusable Rust filter engine (`adblock-rust`, MPL-2.0) with network + cosmetic filtering, uBO syntax extensions, and resource replacement. Brave also blocks Google account/Privacy Sandbox features. **[Verified]** ([Brave research](research/BRAVE_RESEARCH.md))
- **Helium** pushes "no background requests without consent," signed releases, self-hostable services, and zero telemetry; it is still beta and its password manager/sync were not fully shipped at research time. **[Verified/vendor claims]** ([Helium research](research/HELIUM_RESEARCH.md))
- **ungoogled-chromium** removes service dependencies via domain substitution and binary pruning, but disables Safe Browsing and ships no official auto-updating binaries. **[Verified]** ([Ungoogled research](research/UNGOOGLED_CHROMIUM_RESEARCH.md))
- **Vivaldi** defaults its blocker to a weaker level and allows partner ads; anti-fingerprinting is limited. **[Verified per Vivaldi research]**
- **Firefox** combines privacy features with documented tab-unloading protection. **[Verified]** ([Firefox research](research/FIREFOX_RESEARCH.md))

**Our stance:** privacy by default, adblock-rust natively inside the Rust shell, visible per-site controls, no secret telemetry, explicit endpoint disclosure, and a separate plain-language security section (see [Privacy and Security](07_PRIVACY_AND_SECURITY.md)). **[Recommendation]**

### 4. UX and customization are where small teams can win

- **Arc** built a beloved product on Chromium purely through UX: vertical sidebar, Spaces, pinned tabs, Split View, command bar, auto-archive, polish. It is being sunset for business/security reasons, but its ideas remain influential and migrate into Dia. **[Verified]** ([arc.net/farewell](https://arc.net/farewell))
- **Dia** carries Arc's spatial model into a work-focused, AI-capable browser; the browser features are free and AI is optional. **[Project claim]** ([Dia research](research/DIA_RESEARCH.md))
- **Zen** shows a calm, rounded, spacious visual identity plus Workspaces, Compact Mode, Glance, Split View, and CSS-only Mods on a Firefox fork. **[Verified]** ([Zen research](research/ZEN_RESEARCH.md))
- **Vivaldi** shows the ceiling of customization: tab stacks/tiling/workspaces, command chains, hibernation, panels - at the cost of a closed, heavy HTML UI. **[Verified]** ([Vivaldi research](research/VIVALDI_RESEARCH.md))
- **qutebrowser** was researched for its **very low RAM usage / memory behaviour** as a QtWebEngine-based browser, not for its keyboard-first UI. Its memory-relevant architecture is a comparison point for shell-vs-engine overhead; no independent RAM measurement was made in this pass. **[Project direction; interpretation]** ([qutebrowser research](research/QUTEBROWSER_RESEARCH.md))

**Our stance:** take the best interaction ideas - Arc/Dia's spatial sidebar and command bar, Zen's calm design and compact mode, Vivaldi's customization depth with safer implementation - and render them with our own Rust `egui` shell and original identity. Do not clone a competitor's look. **`Recommendation; see [UI/UX Design System` (removed 2026-12-21; see git history)]**

### 5. Extension compatibility is the hardest promise

- Every successful browser above except Light (minimal) and early Galileo has a substantial extension story. Firefox/Zen have Mozilla's WebExtensions; Chrome/Brave/Vivaldi/Arc/Dia/Helium/ungoogled inherit Chromium's extension support (with variations); qutebrowser has userscripts/Greasemonkey-style scripting and optional blockers.
- Servo's maintainers state it does **not** support extensions yet and it is planned for the future. **[Verified]** ([GitHub Discussion #49974](https://github.com/servo/servo/discussions/49974), maintainer reply, accessed 2026-12-17)
- Galileo's public extension catalog is a bounded runtime: static declarativeNetRequest rules, CSS content scripts, toolbar metadata, plus reviewed executable packages disabled until explicit enablement. It is not general Chrome compatibility. **[Verified]** ([GalileoExtensions README](https://github.com/GalileoBrowser/GalileoExtensions))
- Firefox, Safari/WebKit, and Lilo all document differences even with mature native extension APIs; polyfills only smooth API shape. **[Verified]** ([Extension research](research/EXTENSION_COMPATIBILITY_RESEARCH.md))

**Our stance:** build a real extension runtime around Servo and publish a capability matrix; phase from declarative/CSS and content scripts to background service workers/event pages, tabs/windows/storage APIs, UI surfaces, network hooks, and native messaging. Treat uBlock Origin-class blockers as a stress test, not the starting point. **`Recommendation; see [Extension Compatibility` (removed 2026-12-21; see git history)]**

### 6. Closed platforms fail users; open ones face sustainability risk

- **Arc** is being sunset and its UI was never open; **Light Browser** source is private with no detected license; **Vivaldi** UI is closed/obfuscated; **Dia** is Chromium-based and closed. **[Verified across research files]**
- **qutebrowser** is largely one part-time maintainer funded by donations. **Servo** is donation-funded below its stated target. **Zen** is a small team riding Firefox releases. **[Verified per research files / secondary coverage]**

**Our stance:** open source from day one (MPL-2.0 for original code where compatible with dependencies; prefer MPL/Apache/MIT deps; GPL only if deliberately accepted), public roadmap, documented governance and funding, export everywhere, self-hostable optional services. **[Recommendation]**

## Competitive positioning statement

> For Windows users who are tired of browsers that eat their RAM, track them by default, or force someone else's taste on them, **Tessera** is an open-source browser built on the independent Rust **Servo** engine. It combines a calm, sidebar-first interface with real memory-conscious tab management, privacy on by default, deep customization, and a credible path to Chrome extension compatibility - without Chromium underneath.

## Competitors to watch

- **Galileo**: closest direct Servo-browser precedent; watch for public engine/browser source and measurable compatibility.
- **Ladybird / other independent engines**: not covered in depth here; monitor if they target Windows desktop (future research item).
- **Light Browser**: watch its memory claims and whether a real open codebase appears; useful benchmark comparison if independently measured.
- **Dia**: closest UX competitor; see whether its free browser features and optional AI win Arc users.
- **Zen**: closest design/customization benchmark.
- **Helium**: closest privacy-defaults benchmark.
- **Chrome/Edge**: baseline compatibility and reliability expectations users bring.

## Research gaps in this landscape pass

- No hands-on usability testing or benchmarks were run; all competitor performance notes are document-based. **[Open question]**
- Safari/WebKit and mobile browsers were not given dedicated research files; extension research covers Safari's WebExtension model as a comparison.
- Ladybird, Flow, SigmaOS, and other niche browsers were not researched; add in a later pass if they become relevant.
- Financial/funding details are only lightly covered; verify before partnership or planning claims.

See [Open Questions](16_OPEN_QUESTIONS.md) for the maintained list.
