# Performance, Memory, and Benchmark Research

**Status:** Research complete for the knowledge-base phase
**Last updated:** 2026-12-17
**Scope:** Where browser memory goes on Windows, how Chromium, Firefox, Edge, WebKit, and WebView2 manage inactive tabs, what Light Browser and Servo report, how Windows memory metrics differ, and a reproducible benchmark protocol for a Rust + Servo browser.

## Evidence standard

Statements are labeled **Confirmed** (official documentation, source, or reproducible method), **Vendor claim** (self-reported, not reproduced here), **Recommendation**, or **Open question**. Numbers are comparable only when metric, workload, build, hardware, and procedure match; most browser marketing numbers are not.

---

## 1. Where browser memory goes

A browser is not one memory pool. Chromium-derived browsers run a browser process, renderer/content processes, a GPU process, a network service, and utility processes. With site isolation, renderers are typically one per site instance, not one per tab, so cross-site iframes can add processes. **Confirmed** ([Chromium process model](https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md)).

A renderer holds:

- the JavaScript heap, DOM, style, layout, and paint records;
- decoded images, fonts, compositor tiles, and GPU transfer buffers;
- network buffers, workers, service workers, media pipelines, and audio buffers;
- the back/forward cache (bfcache), which keeps a complete page alive;
- per-origin storage: cookies, localStorage, IndexedDB, Cache Storage, and quota-managed data.

The browser process holds the UI, tab strip, session-restore state, history, bookmarks, password store, extension metadata, and profile caches. The GPU process holds command buffers and surfaces. Extensions may run in their own processes or as service workers. **Confirmed** by the process-model, Page Lifecycle, and bfcache documentation cited below.

Two consequences matter:

1. **Summing process working sets double-counts shared pages.** DLLs, shared memory, and some GPU resources map into multiple processes.
2. **Discarding a tab does not return the browser to pre-tab memory.** Browser-side session state, history, caches, and profile data remain.

"Browser uses X MB" is meaningless without a stated metric and aggregation method.

---

## 2. How existing browsers manage inactive tabs

### 2.1 Chrome: Memory Saver, freezing, discarding, bfcache

Chrome's Memory Saver deactivates unused tabs and reloads them when selected. The consumer setting offers **Moderate**, **Balanced (recommended)**, and **Maximum** levels, differing in how quickly tabs become inactive. **Confirmed** ([Chrome Help](https://support.google.com/chrome/answer/12929150)).

Chrome documents these deactivation safeguards:

- active audio or video (playback or calls);
- screen sharing;
- page notifications;
- active downloads;
- partially filled forms;
- pinned tabs;
- connected USB or Bluetooth devices.

**Confirmed** (same page). This is a usable minimum lifecycle-safeguard specification, though a new browser should add more (see §7).

The Page Lifecycle API defines **active**, **passive**, **hidden**, **frozen**, and **discarded** states. Freezing suspends task queues; resuming restarts them. A discarded page is removed and must reload; `document.wasDiscarded` lets it restore state. **Confirmed** ([Page Lifecycle API](https://developer.chrome.com/docs/web-platform/page-lifecycle-api)).

The bfcache is different: it keeps an entire page — DOM, JavaScript heap, and pending work — alive so back/forward is instant. It is not a discard; memory is retained and the entry is evicted under pressure. **Confirmed** ([web.dev: bfcache](https://web.dev/articles/bfcache)). Budget for it separately.

### 2.2 Firefox: unloading as a last resort

Firefox unloads tabs only under memory pressure, not on a routine timeout. The policy is LRU-based with weighting and exceptions for media, picture-in-picture, WebRTC, and pinned tabs; `about:unloads` exposes the list. **Confirmed** ([Firefox tab unloading](https://source.firefox.dev/docs/browser/components/tabbrowser/docs/tab-unloading.html), [Mozilla Hacks](https://hacks.mozilla.org/2021/10/tab-unloading-in-firefox-93/)).

The trigger is commit-space pressure, not a tab count: the documentation references `browser.low_commit_space_threshold_mb`, and on Windows Firefox can use `CreateMemoryResourceNotification`. **Confirmed**. Chrome and Edge act proactively on inactivity; Firefox reacts near exhaustion.

Fission moved cross-site frames into separate content processes, approaching Chromium-style site isolation. **Confirmed** ([Firefox process model](https://firefox-source-docs.mozilla.org/dom/ipc/process_model.html)).

### 2.3 Edge: sleeping tabs and auto-discard

Edge's sleeping tabs build on Chromium freezing: script timers pause, CPU drops, some memory can be reclaimed, and the tab resumes quickly. A discarded tab releases page content and must reload. **Confirmed** ([Microsoft Support: Edge performance](https://support.microsoft.com/en-us/edge/learn-about-performance-features-in-microsoft-edge)).

Activities that prevent sleep: the page is visible; shares a BrowsingInstance; is an intranet site; is being inspected by DevTools; is playing audio; is capturing a window or screen; is capturing user media; is being mirrored; is on the user's block list; or is using WebUSB. **Confirmed**.

There is a documentation discrepancy: the consumer page says tabs sleep after **two hours**, while the `SleepingTabsTimeout` policy documents a default of **900 seconds (15 minutes)**, and `SleepingTabsEnabled` says sleeping is on by default. **Confirmed** ([SleepingTabsTimeout](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-policies/sleepingtabstimeout), [SleepingTabsEnabled](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-policies/sleepingtabsenabled)). The effective value is build-, policy-, and energy-saver-dependent; record the actual setting.

Edge auto-discard removes an eligible background tab after three consecutive browsing sessions, where a new session begins after 12 hours (18 hours on devices with at least 16 GB). **Confirmed** ([AutoDiscardSleepingTabsEnabled](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-policies/autodiscardsleepingtabsenabled)).

### 2.4 Safari/WebKit: throttling and pressure-driven suspension

WebKit throttles background tabs rather than exposing a user-facing "suspend tab" command. A 2016 WebKit bug discussion confirms background activity is throttled and throttled tabs use minimal CPU. **Confirmed** ([WebKit bug 162865](https://bugs.webkit.org/show_bug.cgi?id=162865)).

Source changes show specifics: a 2021 change reduces the memory footprint of processes containing only non-visible pages after a 120-second cleanup delay, excluding bfcache and cached-process cases; a 2024 change suspends processes aggressively under critical pressure; a 2025 change attempts suspension rather than killing processes above a background threshold. **Confirmed** ([changeset 276788](https://trac.webkit.org/changeset/276788/webkit), [PR 35389](https://github.com/WebKit/WebKit/pull/35389), [PR 39471](https://github.com/WebKit/WebKit/pull/39471)).

No official Apple document describes a user-configurable tab-suspension feature equivalent to Memory Saver. **Confirmed absence** in the sources reviewed; treat this as "not documented," not "does not exist."

### 2.5 WebView2: suspend and memory target (comparative only)

WebView2 exposes two distinct controls:

- `TrySuspendAsync()` / `Resume()`: asks the WebView to consume less memory while suspended.
- `MemoryUsageTargetLevel`: set to `Low` or `Normal` to indicate a desired memory level while scripts continue to run.

Microsoft documents both as **best-effort** and asynchronous. Setting `Low` may swap browser-process memory to disk; scripts still run but performance may suffer until the level returns to `Normal`. Choose either suspend/resume or the memory-target pair, not both; setting the target while suspended is ignored. **Confirmed** ([TrySuspendAsync](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2.trysuspendasync), [MemoryUsageTargetLevel](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2.memoryusagetargetlevel)).

This is a comparative reference for API shape, not an architecture precedent: WebView2 is a Chromium/Edge component with its own process model.

---

## 3. Light Browser: a WebView2 shell and its author-reported numbers

Light Browser is a thin Win32/C++ shell around Microsoft Edge WebView2. Its public repository is a shell project; the browser source is not published as an auditable tree, and distribution is release-based. **Confirmed** ([repository](https://github.com/ddatunashvili/light_browser)). It is a comparative data point, not an architecture precedent.

The project's performance page reports measurements from 29–30 November 2026, comparing Light 1.18.0 with Chrome and Edge 158 on one machine (i7-10700K, 32 GB), using **private working set**, a **three-run median**, and **ten named sites**:

| Metric | Light 1.18.0 | Chrome 158 | Edge 158 |
|---|---:|---:|---:|
| Memory, 10 tabs | 631 MB | 2,522 MB | 1,501 MB |
| Process count | 22 | 60 | 27 |
| CPU, idle | 0.64% | 4.73% | 5.60% |
| Cold start | 166 ms | not captured in source | not captured in source |

**Vendor claim** ([performance page](http://lightbrowser.net/performance/)). These are author-run, single-machine, three-run medians. They are plausible for a shell that delegates rendering to WebView2, but they are not independently reproduced and no raw traces are published.

The same page reports where Light is **not** ahead: an empty tab used 109 MB versus Chrome's 103 MB, and private bytes were 1.66 GB versus 3.07 GB (Chrome) and 1.83 GB (Edge). **Vendor claim**. This is useful honesty: process-count and working-set wins do not automatically lower commit charge.

A separate author post describes a September 2026 optimization that cut idle memory from about **390 MB to about 320 MB**, and to about **75 MB when minimized**. It used `--enable-low-end-device-mode`, which also halves V8 heap limits. Heavy web apps then ran out of memory — the author cites Figma — and the flag was removed the next day; the renderer cap was raised from 4 to 16 and the memory cascade was throttled. **Vendor claim / author report** ([author post](https://datunashvili.com/blog/light-browser-low-end-mode-figma-oom)).

The lesson is more valuable than the numbers: **a memory knob that reduces measured MB can reduce task success**. Evaluate discard and heap-limit policies on both memory and whether complex apps still work.

---

## 4. Servo: project-reported progress and 2024 comparison

Servo 0.9.0 shipped on 11 December 2026. Comparing 0.6.0 (September 2026) with 0.9.0 on the project's own test laptop, Servo reports:

- Speedometer 3.1: **7.66 → 11.84**;
- Speedometer iteration time: **10.65 s → 2.68 s**;
- average memory: **2,833 MB → 1,063 MB**;
- peak memory: **4,883 MB → 1,255 MB**.

The release notes attribute part of the gain to HarfRust text shaping, shared system fonts, cached selectors, and an image-deduplication memory fix. **Vendor claim** ([Servo 0.9.0](https://servo.org/blog/2026/12/11/servo-0.9.0-release/)).

These are **not** Chrome comparisons. They are Servo-versus-Servo measurements on the project's hardware, with memory averaged/peaked over its workload. They are useful as evidence of trajectory: a Rust engine can move both speed and memory substantially in one cycle.

The cautionary comparison is Servo's October 2024 report, which compared two servoshell builds with Google Chrome 128.0.6613.113 on four sites. The newer Servo build was 20% faster in First Contentful Paint and 29% faster in overall rendering than the older build. Against Chromium, FCP was 35% faster on one page, 68% slower on another, 49% faster on a third, and 15% faster on a fourth; overall rendering was less favourable. **Vendor claim** ([Servo benchmarking report](https://github.com/servo/servo/wiki/Servo-Benchmarking-Report-(October-2024))).

The report notes its limits: four pages, servoshell rather than a full browser, small sample. Cite it as a directional engine comparison, not a browser-product benchmark.

---

## 5. Windows memory metrics are not interchangeable

| Metric | What it counts | Can exceed RAM? | Useful for |
|---|---|---|---|
| Working set | Physical pages mapped into the process, including shared pages | No | Resident footprint snapshot |
| Private working set | Subset of the working set private to the process, excluding shared pages | No | Per-app pressure; "RAM freed if this exits" |
| Commit size / private bytes | Virtual commit charge backed by RAM plus pagefile | Yes | Leak detection, reservation, worst-case commit |
| Paged/nonpaged pool | System-wide kernel pools | n/a | Driver/system diagnosis |
| Pagefile usage | Memory set aside in the paging file | n/a | Pressure and paging behavior |

Microsoft defines the working set as "the amount of memory physically mapped to the process context at a given time," and pagefile usage as memory set aside in the system paging file. **Confirmed** ([Process Memory Usage Information](https://learn.microsoft.com/en-us/windows/win32/psapi/process-memory-usage-information), [Memory Performance Information](https://learn.microsoft.com/en-us/windows/win32/memory/memory-performance-information)).

Rules:

- **Do not mix private working set and private bytes in one table.** They can differ by gigabytes.
- **Do not sum working sets without noting shared-page double counting.** Private working set is safer per process but excludes shared DLLs and GPU resources.
- **Commit charge is not RAM pressure.** A process can have large commit and small residency, or vice versa.
- **Report the tool.** Task Manager, Resource Monitor, `GetProcessMemoryInfo`, ETW, and other tools can disagree.

The minimum defensible set: **private working set**, **commit/private bytes**, **process count**, and **system available memory/commit headroom**.

---

## 6. A reproducible benchmark protocol

### 6.1 Fixed conditions

Record CPU, GPU, RAM, storage, display resolution/refresh, Windows build, power plan, browser build/channel/profile/flags/extensions, hardware acceleration, network type/throttling (or offline local server), background apps/antivirus, scaling/window size, cold vs warm start, and the exact tab set/site versions.

Run each condition at least three times, interleave browser order to avoid thermal/order bias, and report median plus min/max or interquartile range. Discard externally disturbed runs and say so.

### 6.2 Scenarios

| Scenario | Tests | Primary metrics |
|---|---|---|
| Idle, one blank tab | Shell + engine overhead | Private working set, commit, process count, idle CPU |
| 1/5/10/20/50 tabs | Scaling and per-tab cost | Memory slope, process count, tab-switch latency |
| Inactive tabs | Cost of keeping pages alive | Memory, CPU, timer activity |
| Frozen tabs | Freeze effectiveness | Memory, CPU, resume latency |
| Discarded tabs | Reclaim effectiveness | Memory freed, reload time, state restoration |
| Restored session | Session-restore cost | Startup time, memory after restore |
| Cold vs warm start | Launch cost | Time to first window, time to interactive |
| Navigation | Page-load cost | FCP, LCP, load, TTFB (local server) |
| Tab switch | Responsiveness | Input-to-paint latency |
| Long session (1/4/8 h) | Leaks and growth | Memory slope per hour, process growth |
| Memory pressure | Policy behavior | Which tabs freeze/discard; disruption |

### 6.3 Workloads

- **Speedometer 3.1** — Web application responsiveness across TodoMVC, editors, charts, and a news site; explicitly not a measure of concurrent worker performance. **Confirmed** ([Speedometer 3.1](https://browserbench.org/Speedometer3.1/), [About](https://browserbench.org/Speedometer3.1/about.html)).
- **MotionMark 1.3.1** — graphics/animation capability at a target frame rate. **Confirmed** ([MotionMark](https://browserbench.org/MotionMark1.3.1/)).
- **JetStream 2.2** — JavaScript and WebAssembly throughput for advanced web apps. **Confirmed** ([JetStream 2.2](https://browserbench.org/JetStream2.2/)).
- **WebXPRT 5** — HTML5/JavaScript/WebAssembly scenarios including AI-assisted photo and document tasks; WebXPRT 4 results remain available for historical comparison. **Confirmed** ([WebXPRT](https://www.principledtechnologies.com/benchmarkxprt/webxprt/)).
- **Real-site traces** — fixed heavy sites (video, maps, docs, social feed, webmail) with recorded network and interaction scripts. This is the only workload that catches real-world memory behavior.

Report synthetic scores and memory footprints separately. A browser can win Speedometer and lose on 50-tab memory.

### 6.4 Statistics

Report median, spread, and sample size. Do not claim a difference from one run. For A/B, use the same machine, interleave runs, and treat a difference smaller than run-to-run spread as noise. For long sessions, plot memory over time; a leak and a stable high-water mark look identical at the endpoint.

---

## 7. Tab lifecycle design for the new browser

| State | Renderer | Scripts/timers | Memory | Restore |
|---|---|---|---|---|
| **Active** | Running | Full | Full | n/a |
| **Warm** (hidden) | Running, throttled | Throttled | Full | Instant |
| **Frozen** | Suspended task queues | Stopped except frozen-aware work | Mostly retained, CPU near zero | Fast resume |
| **Discarded** | Gone | None | Lowest | Reload + state restoration |

bfcache is orthogonal: it retains a full page for back/forward and needs its own budget.

**Recommended safeguards before freezing or discarding** (a superset of the confirmed Chrome and Edge lists):

- audible audio/video, including calls;
- screen capture, camera, or microphone use;
- active WebRTC peer connections;
- active downloads or uploads;
- partially filled forms, including password and payment fields;
- an in-progress authentication or checkout flow;
- pinned tabs and user-excluded sites;
- pages holding a Web Lock, IndexedDB transaction, or work that cannot safely resume;
- active notifications or background sync;
- USB/Bluetooth/serial device connections;
- DevTools-inspected pages;
- intranet/private-network sites where reload may fail.

**Recommendation:** freeze before discarding, discard only under measured pressure or long inactivity, and make restoration explicit. A discarded tab that loses scroll, form, or media position is a functional regression even if MB improve.

**Recommendation:** avoid global heap-limit flags as a memory strategy. The Light Browser Figma incident is direct evidence that halving V8 heap limits can turn a memory win into an out-of-memory failure.

---

## 8. Recommendations

1. **Measure private working set, commit, process count, and system headroom together.** Publish the metric definition and tool.
2. **Benchmark at 1/5/10/20/50 tabs, plus frozen, discarded, and restored states.**
3. **Include a long-session test.** Memory growth over 8 hours is the failure users actually experience.
4. **Use at least one real-site trace.** Synthetic scores do not predict 50-tab behavior.
5. **Freeze proactively; discard conservatively.** Follow the safeguard list and prefer reversible behavior.
6. **Budget bfcache separately.** Instant back/forward is a memory cost.
7. **Do not copy low-end-mode heap halving.** Evaluate policies on task success as well as MB.
8. **Report Servo numbers as self-comparisons unless a controlled cross-engine run exists.**

---

## 9. Open questions

- What is the actual default sleeping-tab timeout in current Edge builds, given the 2-hour support page versus 15-minute policy documentation?
- How much of Servo 0.9.0's memory reduction survives a full browser UI, session restore, and 20 tabs?
- What is the per-tab cost of Servo multiprocess mode on Windows, where sandboxed multiprocess is not currently supported?
- Which Windows pressure signal should the browser use: commit headroom, available physical memory, or both?
- How should bfcache interact with discard so back/forward stays fast without retaining too many pages?
- What is the right user-visible indicator for frozen versus discarded tabs, and how should restoration failures surface?

---

## Sources

All URLs accessed 2026-12-17.

| Source | URL | Date | Supports |
|---|---|---|---|
| Chrome Help — performance | https://support.google.com/chrome/answer/12929150 | n.d. | Memory Saver levels; safeguards |
| Chrome — Page Lifecycle API | https://developer.chrome.com/docs/web-platform/page-lifecycle-api | n.d. | Lifecycle states; freeze/resume; `wasDiscarded` |
| web.dev — bfcache | https://web.dev/articles/bfcache | n.d. | Full-page retention; pressure eviction |
| Chromium — process model | https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md | n.d. | Process types; site isolation |
| Firefox — tab unloading | https://source.firefox.dev/docs/browser/components/tabbrowser/docs/tab-unloading.html | n.d. | LRU; exceptions; `about:unloads`; commit threshold |
| Mozilla Hacks — tab unloading | https://hacks.mozilla.org/2021/10/tab-unloading-in-firefox-93/ | 2021-10 | Reactive policy |
| Firefox — process model | https://firefox-source-docs.mozilla.org/dom/ipc/process_model.html | n.d. | Fission/site isolation |
| Microsoft Support — Edge performance | https://support.microsoft.com/en-us/edge/learn-about-performance-features-in-microsoft-edge | n.d. | Sleep vs discard; safeguards; 2-hour claim |
| Edge — SleepingTabsEnabled | https://learn.microsoft.com/en-us/deployedge/microsoft-edge-policies/sleepingtabsenabled | 2026-05-22 | Default on; heuristics |
| Edge — SleepingTabsTimeout | https://learn.microsoft.com/en-us/deployedge/microsoft-edge-policies/sleepingtabstimeout | 2026-10-07 | 900-second default |
| Edge — AutoDiscardSleepingTabsEnabled | https://learn.microsoft.com/en-us/deployedge/microsoft-edge-policies/autodiscardsleepingtabsenabled | 2026-10-07 | Three-session discard |
| WebKit bug 162865 | https://bugs.webkit.org/show_bug.cgi?id=162865 | 2016-10-03 | Background throttling |
| WebKit changeset 276788 | https://trac.webkit.org/changeset/276788/webkit | 2021-04-29 | 120-second cleanup |
| WebKit PR 35389 | https://github.com/WebKit/WebKit/pull/35389 | 2024-10-18 | Critical-pressure suspension |
| WebKit PR 39471 | https://github.com/WebKit/WebKit/pull/39471 | 2025-01-23 | Suspend instead of kill |
| WebView2 — TrySuspendAsync | https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2.trysuspendasync | 2026-12-14 | Suspend/resume |
| WebView2 — MemoryUsageTargetLevel | https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2.memoryusagetargetlevel | 2026-12-14 | Low/Normal; best-effort; don't mix |
| Light Browser repository | https://github.com/ddatunashvili/light_browser | n.d. | WebView2 shell; releases |
| Light Browser performance | http://lightbrowser.net/performance/ | 2026-11-30 | 10-tab memory/process/CPU/startup |
| Author post — low-end mode OOM | https://datunashvili.com/blog/light-browser-low-end-mode-figma-oom | 2026-11-11 | 390→320 MB; heap-limit regression |
| Servo 0.9.0 | https://servo.org/blog/2026/12/11/servo-0.9.0-release/ | 2026-12-11 | Speedometer and memory gains |
| Servo 2024 report | https://github.com/servo/servo/wiki/Servo-Benchmarking-Report-(October-2024) | 2024-10-11 | Servo vs Chrome 128; caveats |
| Microsoft — process memory | https://learn.microsoft.com/en-us/windows/win32/psapi/process-memory-usage-information | 2025-03-11 | Working set; pagefile |
| Microsoft — memory performance | https://learn.microsoft.com/en-us/windows/win32/memory/memory-performance-information | 2025-04-15 | Counters; `GetProcessMemoryInfo` |
| Speedometer 3.1 | https://browserbench.org/Speedometer3.1/ | n.d. | Benchmark scope |
| Speedometer 3.1 — About | https://browserbench.org/Speedometer3.1/about.html | n.d. | Workloads; limits |
| MotionMark 1.3.1 | https://browserbench.org/MotionMark1.3.1/ | n.d. | Graphics benchmark |
| JetStream 2.2 | https://browserbench.org/JetStream2.2/ | n.d. | JS/Wasm benchmark |
| WebXPRT | https://www.principledtechnologies.com/benchmarkxprt/webxprt/ | 2026-12-16 | WebXPRT 5 scope |
