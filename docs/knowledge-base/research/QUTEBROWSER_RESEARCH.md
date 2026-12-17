# qutebrowser - Memory-Focused Competitive Research

**Accessed:** 2026-12-17
**Research focus (correction):** qutebrowser was selected for this project to investigate its **very low RAM usage / memory behaviour** as a browser, **not** as a keyboard-integration or command-UX inspiration. Earlier drafts of this file and the core docs over-emphasised keyboard/command features; that framing has been removed. Keyboard-first UI is only noted as product background. **[Project direction, 2026-12-17]**
**Labels:** **[Verified]** = checked against official site/repo on 2026-12-17. **[Interpretation]** = our analysis. **[Open]** = requires measurement.

## What it is

qutebrowser is a Python + Qt browser using **QtWebEngine** (Chromium) as its default web engine, with a keyboard-oriented minimal-GUI interface. It is free software under GPL-3.0 and available on Linux, Windows, macOS, and BSD. **[Verified]** ([qutebrowser.org](https://qutebrowser.org/), [README](https://github.com/qutebrowser/qutebrowser/blob/main/README.asciidoc))

## Snapshot

| Field | Value | Evidence |
|---|---|---|
| Repository | `qutebrowser/qutebrowser` | GitHub API, 2026-12-17 |
| License | GPL-3.0 | GitHub API |
| Stars / activity | 11,805 stars; last push 2026-12-14 | GitHub API, 2026-12-17 |
| Latest release | v3.7.0, published 2026-04-03 | GitHub API |
| Languages | Python (primary), Qt/QML/JS assets | GitHub API / README |
| Engine | QtWebEngine (Chromium). QtWebKit optional but explicitly not recommended due to known unpatched vulnerabilities | README |
| Requirements | Python 3.10+, Qt 6.2+ (or Qt 5.15), PyQt 6.2.2+, QtWebEngine; optional `adblock`, `pygments`, `jinja2`, `PyYAML` | README |
| Funding | Primary maintainer works part-time, funded by donations | qutebrowser.org |

## Why it is relevant to a memory-first browser

qutebrowser is a long-lived, relatively small browser product built on a large Chromium-based web engine. That makes it a useful reference point for questions about **how much of a browser's RAM is the engine versus the shell**, and what a lean shell can and cannot control. The project included it for its reported low RAM usage; this note records the memory-relevant architecture and the limits of the available evidence. **[Project direction; interpretation]**

### Memory-relevant architecture

| Layer | qutebrowser approach | Memory implication |
|---|---|---|
| Web engine | QtWebEngine, Chromium-based; runs its own renderer/GPU/utility processes via Qt | Engine process tree dominates baseline and per-tab RAM, similar to other Chromium embedders. The shell cannot make Chromium renderers arbitrarily small without engine-level lifecycle controls. **[Interpretation]** |
| Shell / UI | Python + Qt widgets/webengine; minimal GUI | Shell likely adds modest code/data over the engine, but Python object overhead and Qt must be measured. **[Open]** |
| Process model | Inherits QtWebEngine/Chromium process isolation and sandboxing where configured | Multi-process safety comes with baseline per-process memory; shared pages complicate accounting. **[Interpretation]** |
| Tab loading / sessions | Sessions, lazy restore options, tabs, private windows documented | Session restore/lazy loading can reduce startup work; exact memory effect needs measurement. **[Interpretation]** |
| Resource loading | Optional content blocking via the Python `adblock` library (ABP syntax) and host lists | Blocking ads/trackers reduces page memory and CPU, but qutebrowser's blocker is optional and not a full modern cosmetic stack. **[Verified README]** |
| Configurability | `config.py` and `:set` options can disable UI/features and adjust engine settings | Power users can trim the shell; whether this yields large RAM savings is unverified here. **[Open]** |
| Codecs / builds | Windows builds have historically lacked some proprietary codecs unless self-built with QtWebEngine codec support | Affects media compatibility, not RAM; verify current release notes before citing. **[Earlier research summary; verify]** |

### What we did **not** verify

- No independent or first-party benchmark of qutebrowser's RAM was run in this research pass. The statement that it uses very low RAM relative to other browsers is treated as the project's reason for investigating it and must be backed by a reproducible measurement before appearing in outward-facing material. **[Open]**
- No comparison against Chrome/Edge/Firefox at matched tabs/sites has been recorded here. QtWebEngine being Chromium-based means any low-RAM advantage would most likely come from shell discipline, process settings, blocking, lazy restore, or workload differences; the exact contribution is unknown. **[Open question]**
- Exact current release contents (v3.7.0 Qt/Chromium versions, codecs) were taken from earlier review of release notes and should be refreshed before external citation. **[Open verification]**

## Strengths relevant to memory

- Mature, small-team project with a minimal shell around a full web engine - useful evidence that a lean product layer over Chromium is viable. **[Verified product existence; interpretation]**
- Deep configuration lets users disable features and tune engine behaviour. **[Verified]**
- Optional blocker reduces page weight when configured. **[Verified README]**
- Long-lived sessions/bookmarks/quickmarks architecture keeps persistent data in SQLite rather than in-memory-only structures. **[Verified product docs]**
- Cross-platform packaging shows a QtWebEngine browser can ship on Windows without bundling a complete Chrome UI. **[Verified]**

## Weaknesses / risks

- Any RAM claim must distinguish **shell overhead** from **engine overhead**; with QtWebEngine, renderer memory is still the biggest variable. **[Interpretation]**
- Small, donation-funded team with a single primary maintainer - sustainability risk. **[Verified site]**
- Optional, ABP-style ad blocking is narrower than modern extension-based blockers. **[Verified]**
- GPL-3.0 license; no code reuse planned. **[Verified metadata]**
- Release cadence and Qt/Chromium security lag; Windows codec gaps. **[Earlier research; verify]**

## What our project should take from qutebrowser (memory angle)

1. **Measure shell vs engine separately** in every benchmark: browser-process overhead, per-renderer cost, GPU, utility, and shared pages. qutebrowser's architecture is a reminder that the shell can be lean while the engine still dominates. **[Recommendation]**
2. **Test the hypothesis that a lean Rust shell + Servo can beat Chromium-embedding browsers on RAM** rather than assuming it; use the protocol in [Performance research](PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md). **[Recommendation]**
3. **Make lazy session restore and optional content blocking default-sensible features**, and measure their memory effect. **[Recommendation]**
4. **Do not import qutebrowser's keyboard-first UX assumptions** into our design; UI inspiration comes from Arc/Dia/Zen as documented in [UI/UX Design System](../10_UI_UX_DESIGN_SYSTEM.md). **[Correction]**
5. **Avoid command-keyboard features being described as derived from qutebrowser** in future docs; if our command palette exists, it is inspired by Arc/Dia and our own command registry design. **[Correction]**

## What not to copy

- Do not use QtWebEngine/Chromium or Python for Tessera's core.
- Do not repeat unmeasured low-RAM claims as facts; verify and label.
- Do not rely on a single part-time maintainer or executable `config.py` as a security model.
- Do not treat qutebrowser as UI inspiration; its role here is memory behaviour only.

## Licensing

GPL-3.0. No code reuse planned; design/architecture observations only. **[Verified metadata]**

## Sources

- qutebrowser official site: https://qutebrowser.org/ (accessed 2026-12-17)
- qutebrowser README: https://github.com/qutebrowser/qutebrowser/blob/main/README.asciidoc (raw `main`, accessed 2026-12-17)
- GitHub repository and releases: https://github.com/qutebrowser/qutebrowser (API metadata, 2026-12-17; latest release v3.7.0, 2026-04-03)
- qutebrowser documentation: https://qutebrowser.org/doc/ (accessed 2026-12-17)
