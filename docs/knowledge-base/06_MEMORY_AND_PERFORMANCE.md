# 06 - Memory and Performance

**Status:** Strategy and benchmark protocol. No browser-level memory numbers are claimed yet; Phase 2 shell has not been benchmarked against other browsers.
**Evidence basis:** [PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md) (full sources and methodology tables), [LIGHT_BROWSER_RESEARCH.md](research/LIGHT_BROWSER_RESEARCH.md), [FIREFOX_RESEARCH.md](research/FIREFOX_RESEARCH.md), [SERVO_RESEARCH.md](research/SERVO_RESEARCH.md).

## Why memory is the flagship feature

Users experience browser memory as "my machine slows down when I open tabs." The real sources are spread across processes and subsystems. A memory-first browser must understand each source, choose the right Windows metric, and protect user work when reclaiming memory. **[Interpretation based on performance research]**

### Where browser memory goes

| Source | What consumes memory | Reclaim strategy |
|---|---|---|
| Web content renderer | DOM, style, layout, JS heap, images, fonts, canvas, workers, media buffers, bfcache | Discard/freeze under policy; avoid duplicate decoding; lazy load |
| GPU/compositor | Compositor surfaces, textures, WebRender resources, tiles | Share/cull surfaces; cap hidden-window resources; release on discard |
| Browser/UI process | egui state, tab metadata, session data, history/bookmarks caches, favicons, extension metadata, downloads | Bounded caches; lazy favicons; compact data structures; DB on disk |
| Extensions | Background JS heaps, content-script worlds, caches | Per-extension process/storage budgets; suspend idle workers per MV3 semantics |
| bfcache / navigation cache | Full retained pages for instant back/forward | Separate budget; pressure eviction |
| Network/cache buffers | HTTP cache, media buffers, download buffers | Disk cache limits; streaming downloads/uploads |

**[Confirmed categories; reclaim strategies are recommendations]** (see [Performance research](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md) sections 1 and 7)

### Windows memory metrics are not interchangeable

| Metric | Meaning | Use |
|---|---|---|
| **Working set** | Physical pages mapped into the process, including shared pages | Snapshot only; summing across processes double-counts shared pages |
| **Private working set** | Subset of working set private to the process; excludes shared pages | Primary per-app "RAM freed if closed" metric; Task Manager-style "Memory" is closest to this |
| **Commit size / private bytes** | Virtual commit charge (RAM + pagefile); can exceed physical RAM | Leak/reservation/worst-case tracking; never mix with private working set in one table |
| **Process count** | Number of browser processes | Overhead indicator; more processes can isolate crashes but add baseline cost |
| **System available memory / commit headroom** | Machine-level pressure signal | Trigger for policy decisions and benchmark context |

**[Confirmed]** Microsoft definitions: [Process Memory Usage Information](https://learn.microsoft.com/en-us/windows/win32/psapi/process-memory-usage-information), [Memory Performance Information](https://learn.microsoft.com/en-us/windows/win32/memory/memory-performance-information), accessed 2026-12-17.

**Rule:** every published benchmark states metric, tool, build/commit, profile, extensions, flags, hardware, and run count. It reports **private working set, commit/private bytes, process count, and system headroom** together. **[Recommendation; confirmed rationale in performance research]**

## Evidence from others (and its limits)

- **Chrome Memory Saver / Page Lifecycle API:** pages move active/hidden/frozen/discarded; freezing stops freezable tasks; bfcache retains full pages; discarded pages reload on return with `wasDiscarded`. **[Confirmed]** ([Chrome Page Lifecycle API](https://developer.chrome.com/docs/web-platform/page-lifecycle-api), accessed 2026-12-17)
- **Edge Sleeping Tabs:** puts inactive tabs to sleep; safeguards protect certain activity; policy docs describe 900-second default timeout while a consumer page cites a different default - an inconsistency worth verifying in any comparison. **[Confirmed docs; open question]**
- **Firefox Tab Unloading:** reactive under system memory pressure, protects tabs playing media, using Picture-in-Picture, or using WebRTC; `about:unloads` exposes priority, last access, and per-tab memory; source docs describe LRU/commit-threshold behavior. **[Confirmed]** ([Mozilla Support, updated 2026-10-16](https://support.mozilla.org/en-US/kb/unload-inactive-tabs-save-system-memory-firefox); [Hacks 2021](https://hacks.mozilla.org/2021/10/tab-unloading-in-firefox-93/))
- **WebKit/WebKitGTK:** source history shows background throttling and pressure-driven suspension; no single user-facing doc comparable to Chrome/Firefox. **[Confirmed source evidence per research]**
- **Light Browser:** author-run, single machine, private working set, three-run medians, 10 named sites: 631 MB (Light) vs 2,522 MB (Chrome 158) vs 1,501 MB (Edge 158); private bytes ~1.66 GB vs ~3.07 GB vs ~1.83 GB; it also lost on empty-tab RAM and had to remove `--enable-low-end-device-mode` after Figma OOMs. **Vendor claim; not independently reproduced.** ([Light performance](https://lightbrowser.net/performance/); [author post](https://datunashvili.com/blog/light-browser-low-end-mode-figma-oom))
- **Servo 0.9.0:** project reports Speedometer 3.1 7.66 -> 11.84 and average memory 2,833 -> 1,063 MB / peak 4,883 -> 1,255 MB from 0.6.0 LTS to 0.9.0 on its laptop. **Servo-vs-Servo project claim; not a Chrome comparison.** ([Servo 0.9.0 post](https://servo.org/blog/2026/12/11/servo-0.9.0-release/), 2026-12-11)
- **Servo vs Chrome (October 2024):** two servoshell builds vs Chrome 128 on four pages; mixed first-contentful-paint results (one page 35% faster, another 68% slower) and small sample; directions only. **Project claim.** ([Servo benchmarking report, 2024-10-11](https://github.com/servo/servo/wiki/Servo-Benchmarking-Report-(October-2024)))

### The user's ~600 MB WebView2 observation

A user-reported observation of roughly 600 MB idle WebView2 memory is **that user's own environment observation**, not a universal benchmark for WebView2, Chromium, or any engine. It is not used as a comparative benchmark anywhere in this KB. **[Context note]**

## Tab lifecycle design

Four runtime states plus orthogonal bfcache retention:

| State | Renderer | Scripts/timers | Memory | Restore | UI indicator |
|---|---|---|---|---|---|
| **Active** | Running | Full | Full | n/a | normal tab |
| **Warm** (hidden) | Running, throttled | Throttled | Full | Instant | subtle dot / "idle" |
| **Frozen** | Suspended task queues | Stopped except frozen-aware work | Mostly retained, CPU near zero | Fast resume | pause/z z icon, tooltip |
| **Discarded** | Gone | None | Lowest | Reload + restore session/form where possible | dimmed tab icon, "Reloading when opened" |

**[Recommendation based on Chrome/Firefox patterns in performance research]**

### Lifecycle policy

1. **Freeze proactively; discard conservatively.** Warm -> Frozen after configurable inactivity (default to be determined by measurement; Edge policy uses 900 s as one reference point - do not copy blindly). Discard only under measured memory pressure or long inactivity **and** only when the tab is unprotected and restorable. **[Recommendation]**
2. **Memory pressure is a signal, not a single number.** Combine commit headroom, available physical memory, process working sets, and user-configured aggressiveness; prefer gentle freeze before discard. Which Windows signal(s) to use is an open question. **[Recommendation/Open question]**
3. **bfcache gets its own budget** and is evicted under pressure; never count bfcache as "free" instant navigation. **[Recommendation]**
4. **User control:** per-site exclusion ("Never sleep this site"), per-tab "Keep awake", global mode (Relaxed/Balanced/Aggressive), pause when on battery? (desktop: AC/battery optional), visible memory dashboard. **[Recommendation; adapts Firefox about:unloads and Edge settings]**
5. **Never halve JS heaps or globally cap renderer memory** (no `--enable-low-end-device-mode`-style trick). It broke complex apps for Light Browser. **[Recommendation; supported by Light author report]**

### Mandatory safeguards: never freeze or discard a tab that is

- playing **audio or video**, or has audible media/active playback;
- in a **video call / WebRTC** session (camera/mic in use, active peer connection, screen capture/share);
- uploading or downloading, or holding an incomplete file transfer;
- holding **unsaved form data** (dirty inputs, password/payment fields, rich-text editors, drafts);
- inside an **authentication, checkout, or payment flow** (including OAuth popups/redirects);
- **pinned** (by default) or user-excluded ("Never sleep");
- holding a **Web Lock**, open IndexedDB transaction, or other non-resumable critical work;
- with active **notifications, background sync, or push** work;
- connected to **USB/Bluetooth/serial/HID** devices;
- being inspected by **DevTools**, or running an active debugging session;
- on an **intranet/private-network** origin where automatic reload may fail or lose state;
- otherwise flagged **critical** by the engine (e.g., payment request, WebAuthn ceremony, beforeunload).

**[Recommendation; superset of Chrome/Edge/Firefox safeguards in performance research]**

### Restoration quality

Discarding must preserve, where technically possible: URL, scroll position, form values, history, zoom, muted state, and media position (for resumable media). The engine integration must define what Servo can serialize/restore; until proven, discard is restricted to pages without unresolved state. **A discarded tab that loses user work is a functional regression even if memory improves.** **[Requirement/Interpretation]**

## Performance areas beyond RAM

- **Startup:** cold/warm time to first interactive UI; defer DB migrations, favicon loads, engine warm-up; measure with ETW or high-resolution timers.
- **Tab switch / input latency:** target interactive under 100 ms for warm/active tabs; measure real input-to-paint. Frozen tabs should show a clear resume state rather than jank.
- **Rendering smoothness:** GPU compositing, no unnecessary full-window repaints; evaluate MotionMark once Servo rendering is integrated.
- **CPU/energy:** near-zero CPU for hidden/frozen tabs; audit timers, animations, and polling; respect reduced-motion settings.
- **Disk/network:** bounded HTTP cache, blocklist delta updates, no background requests without consent.
- **Binary/install size:** thin shell, optional components, measure installer and installed footprint (no claims yet).

## Reproducible benchmark protocol (summary)

Full protocol: [Performance research](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md) section 6.

1. **Fixed conditions:** CPU, GPU, RAM, storage, display resolution/refresh, Windows build, power plan, browser build/flags/extensions/profile, hardware acceleration setting, network or local server conditions.
2. **Interleaved runs:** at least 3 runs per browser, alternating order; report median, min/max or spread, and sample size. Never claim a difference from one run.
3. **Metrics together:** private working set, commit/private bytes, process count, system available memory/commit headroom, plus startup time and CPU.
4. **Scenarios:** cold/warm start; idle; 1/5/10/20/50 tabs; tabs in active/warm/frozen/discarded states; restore from discard; 1/4/8-hour sessions; memory-pressure behavior.
5. **Workloads:** Speedometer 3.1, MotionMark 1.3.1, JetStream 2.2, WebXPRT 5, and real-site traces (video, maps, docs, social feed, webmail, video call). Synthetic scores and memory reported separately.
6. **Task success:** record whether tabs reload, forms survive, media resumes, calls stay connected, and uploads/downloads finish. A memory policy that fails tasks is a failed policy.
7. **Publish raw protocol/traces** (or a reproducible script) and hardware details. Mark vendor-run data as vendor-run.

## Prototype measurement plan (Phase 2/early Stage 1)

- The Phase 2 shell is too small to prove browser memory superiority. Record its executable size, cold start time, and private working set as a **shell baseline only**, clearly labelled "shell without web engine".
- Stage 1 Servo spike compares embedding routes (offscreen vs window context) and records build time, binary size, idle RAM, and per-tab RAM at 1/5/10 tabs.
- Stage 7 implements lifecycle state machines, pressure detection, protections, dashboard.
- Stage 13 runs the full benchmark protocol before any public performance claim.

## Current status

- Lifecycle model and protection list: designed (this doc).
- Prototype: only a visual "Memory Saver" setting/placeholder; no tab suspension of web content exists yet because no web content engine is attached. Do not describe the prototype as having working tab sleeping. **[Honest status]**
- No published memory benchmarks exist yet. **[Open]**
