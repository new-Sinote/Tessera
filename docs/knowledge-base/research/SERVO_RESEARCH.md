# Servo - Engine Research

**Accessed:** 2026-12-17
**Labels:** **[Verified]** = checked in official source/docs/metadata on 2026-12-17. **[Project claim]** = stated by the Servo project, not independently measured here. **[Interpretation]** = our analysis. **[Recommendation]** = proposed decision.

## What it is

Servo is an independent, parallel browser engine written primarily in Rust, originally started at Mozilla Research and now maintained by Servo maintainers with Linux Foundation support (project history is described on the [Servo site](https://servo.org/) and the [Servo Book](https://book.servo.org/)). **[Verified]**

It is the chosen rendering engine for this project. It is **not** Chromium, Blink, Gecko, WebKit, WebView2, or CEF. **[Project decision, see ADR-0001](../decisions/ADR-0001-SERVO-AS-RENDERING-ENGINE.md)**

## Current state (December 2026)

| Fact | Value | Source |
|---|---|---|
| Latest release | `v0.9.0`, published 2026-12-11 | [GitHub releases](https://github.com/servo/servo/releases/tag/v0.9.0), GitHub API |
| License | MPL-2.0 | GitHub API |
| Stars / forks / open issues | 38,937 / 3,985 / 3,203 (at query) | GitHub API, 2026-12-17 |
| Default branch activity | last push 2026-12-16 | GitHub API |
| Workspace version / edition / MSRV | 0.9.0 / Rust 2024 / 1.88.0 | repository metadata per [Rust stack research](RUST_STACK_AND_WINDOWS_RESEARCH.md) and release notes |
| Release cadence | Monthly since 2026; optional LTS line, new LTS every 6 months, ~9 months of security fixes | [Servo Book](https://book.servo.org/print.html) |
| LTS scope | `servo` library and dependencies; `servoshell` is out of scope; crates.io publishing not guaranteed | [Servo Book](https://book.servo.org/print.html) |
| Windows download | Windows x86_64 release assets exist (servoshell demo binaries) | GitHub release assets |

The project explicitly warns that Servo is provided **"AS IS"**, has a **security policy** but no security guarantees, and has **not reached 1.0**. The Book advises evaluating it carefully for production and notes the risk differs between trusted content and arbitrary web content. **[Verified]** ([Servo Book](https://book.servo.org/print.html))

## What Servo 0.9.0 reports

The 0.9.0 release post (2026-12-11) lists 585 commits since 0.8.0 and highlights popovers, CSS `align-content`, `text-underline-offset`, `random()`, smarter forms, and Google Docs behind a flag. It reports, comparing Servo 0.6.0 LTS with 0.9.0 on the project's own test machine:

- Speedometer 3.1: 7.66 -> 11.84;
- Speedometer iteration time: 10.65 s -> 2.68 s;
- average memory: 2,833 MB -> 1,063 MB;
- peak memory: 4,883 MB -> 1,255 MB.

These are **project-reported Servo-vs-Servo results**, not a comparison with Chrome, Edge, or any shipping browser. **[Project claim]** ([Servo 0.9.0 release post](https://servo.org/blog/2026/12/11/servo-0.9.0-release/)). See [Performance research](PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md) for the separate October 2024 Chrome comparison and its caveats.

## Conformance evidence

Servo publishes WPT pass rates at [servo.org/wpt](https://servo.org/wpt/), backed by [wpt.servo.org/scores.json](https://wpt.servo.org/scores.json) and [wpt.fyi results for Servo](https://wpt.fyi/results/?product=servo). **[Verified]**

From `scores.json` at access time (latest stored run 2026-12-16, product `0.9.0-f414f44ac`):

| Focus area | Test score | Subtests |
|---|---:|---:|
| All WPT tests | 67.6% | 93.8% (2,111,296 / 2,251,656) |
| `/css/` | 67.7% | 70.6% |
| `/css/css-flexbox/` | 83.6% | 76.0% |
| `/css/css-grid/` | 48.2% | 62.7% |
| `/shadow-dom/` | 58.2% | 95.8% |
| `/streams/` | 91.2% | 93.1% |
| `/WebCryptoAPI/` | 97.2% | 97.1% |
| `/IndexedDB/` | 75.4% | 73.4% |
| `/content-security-policy/` | 78.3% | 75.3% |
| `/webrtc/` | 4.8% | 15.6% |
| `/webxr/` | 45.4% | 59.6% |

The Servo page defines scores as percentages of **enabled** tests in the run and explains test/subtest weighting. These figures are **not directly comparable** to another browser's published WPT number without the same WPT revision, enabled-test set, and scoring rules. In particular, WebRTC is very weak in this snapshot, which directly affects video-call requirements. **[Verified numbers; interpretation]**

The 2026-09-29 run (product `0.6.0-f9954865d`) showed 59.1% test score / 89.0% subtests overall and 59.8% / 56.8% for `/css/`, showing real momentum. **[Verified from scores.json]**

## Architecture

From the [Servo Book](https://book.servo.org/print.html) and source inspection summarized in [RUST_STACK_AND_WINDOWS_RESEARCH.md](RUST_STACK_AND_WINDOWS_RESEARCH.md):

- **Constellation**: one per Servo instance; manages web content processes, frames, and WebViews.
- **Script threads**: one per web content process; per-process pipeline management, DOM, JavaScript, layout coordination. In multiprocess mode each script thread runs in its own web content process; in single-process mode all script threads run in the embedder process.
- **JavaScript**: SpiderMonkey, one runtime per content process. Pluggable engines are a long-term, low-priority idea.
- **Layout**: builds the box/fragment tree and display list.
- **Renderer/compositor**: one per Servo instance using WebRender (GPU) across rendering contexts; renders on the embedder UI thread, which receives input first.
- **Media**: GStreamer backend. `./mach` enables `media-gstreamer` (not default with plain Cargo builds); Windows requires GStreamer and has plugin-directory initialization code in `components/servo/servo.rs`. Plain Cargo embedding does not automatically give working media.
- **Concurrency model**: task-based actors. Sandboxing/OS isolation facilities are intended but are not complete guarantees.
- **DevTools**: Inspector, Console, and Debugger are supported; the February 2026 project blog describes localhost-only-by-default DevTools, pause/resume, object previews, and a dialog command.

## Embedding API and maturity

- The `servo` crate exposes `ServoBuilder`, `ServoOptions`, `ServoPreferences`, `WebViewBuilder`, `WebViewDelegate`, `RenderingContext` implementations (`WindowRenderingContext` with OpenGL/GLES via surfman, `OffscreenRenderingContext`, `SoftwareRenderingContext`), navigation, input, zoom, `evaluate_javascript`, screenshots, accessibility (AccessKit), and callbacks such as `notify_new_frame_ready`, `notify_url_changed`, `notify_history_changed`, and `notify_crashed`. **[Verified from source per Rust stack research]**
- The API is **single-threaded and `!Send`** (`Rc`-based): the embedder owns the UI/event loop and calls `Servo::spin_event_loop` and `WebView::paint`. **[Verified]**
- The [Servo Book embedding chapter](https://book.servo.org/print.html) says documentation is sparse and work is ongoing. It points readers to `servoshell` (winit + egui) as the runnable browser and to `servo-gtk` and `tauri-runtime-verso` as embedding references. docs.rs builds have not succeeded for recent versions, so source and examples are the current API reference. **[Verified per Rust stack research]**
- `servo-capi` 0.9.0 exposes a C ABI aimed at a future stable ABI; it is very new. **[Verified per Rust stack research]**
- `servoshell` is a demo browser, not a reusable browser product and not covered by LTS. It is the best reference for integrating Servo with egui/winit. **[Verified]**

### Features Servo provides vs. what our browser must provide

| Area | Servo provides | Our browser must provide |
|---|---|---|
| Parsing, style, layout, paint | Core engine via WebRender | Embed, size, composite, lifecycle |
| JavaScript | SpiderMonkey per content process | Extension/content-script isolated worlds |
| Networking primitives / Fetch | Engine-level networking | Proxy policy, per-site data controls, request accounting for adblock/HTTPS upgrades |
| Navigation and history | Per-WebView API and history | Tabs, sessions, crash restore, cross-tab UI |
| Browser UI | None (servoshell has demo egui UI) | Custom title bar, tabs, sidebar, address bar, settings, new-tab page |
| Extensions | None; maintainer `jdm` stated on 2026-11-10 discussion #49974: "We do not support extensions yet. It is planned for the future." | Full WebExtension runtime compatibility layer and/or native extension APIs |
| Content blocking | No built-in consumer adblock product | Rule engine integration (e.g. adblock-rust), cosmetic filtering, per-site controls |
| Passwords/autofill/passkeys | None | Secure storage, autofill, passkey integration (WebAuthn verification needed) |
| Media/codecs | GStreamer pipeline in builds with feature enabled | Bundled/configured GStreamer, codec licensing, hardware decode strategy, Windows packaging |
| Site isolation/sandbox | Multiprocess architecture; incomplete OS sandbox guarantees | Process model, sandbox hardening, crash handling |
| Updates, default browser, install | None | Installer, signed updater, protocol registration, Windows integration |
| Accessibility | AccessKit tree from web content | Merge engine + shell trees, bridge version mismatch |
| DevTools | Embedded inspector/console/debugger | Host UI for DevTools, extension debugging |

**[Interpretation]** The engine is only the middle of the browser. The surrounding shell, privacy stack, extension runtime, media, updater, and Windows integration are first-order work, not polish.

## Known gaps and risks for this project

1. **Compatibility is the dominant risk.** 67.6% of enabled WPT tests and 4.8% of WebRTC tests mean many real sites will fail or degrade. Every product requirement that assumes "the web works" must be verified site-by-site. **[Verified numbers; interpretation]**
2. **Security model not complete.** The project itself gives no security guarantees. A browser handling arbitrary web content, logins, and payments inherits that risk. **[Verified]**
3. **Pre-1.0 API churn.** The 0.1 -> 0.6 migration notes show feature flags, renamed types, changed preference behavior, and a newer MSRV/clang requirement. Pin a commit, budget migration work, and wrap the API behind our own `BrowserEngine` trait. **[Verified]**
4. **Embedding docs are sparse.** Expect reading `components/servo` and `servoshell` source. **[Verified]**
5. **Media.** Windows builds need GStreamer and feature flags; WebRTC readiness is weak. **[Verified]**
6. **Extensions.** No extension support in Servo today. Chrome/Edge extension compatibility is our largest architectural burden. **[Verified]**
7. **Accessibility + IME.** Both must bridge between the Rust shell and web content; neither is turnkey. **[Interpretation]**
8. **Funding.** The project is donation-funded and reports operating below its funding goal (secondary coverage of the 0.9.0 post); long-term sustainability is a strategic dependency. **[Secondary report; verify before planning around it]**

## What our project should take from Servo

- Use Servo, and only Servo, as the web engine; never silently swap in Chromium/WebView2. **[Project decision]**
- Wrap it behind a `BrowserEngine` trait and pin an exact Servo revision; keep upgrades deliberate. **[Recommendation]**
- Track WPT focus areas plus real-site compatibility as release gates. **[Recommendation]**
- Treat extension support, media, security hardening, and accessibility as explicit multi-stage workstreams. **[Recommendation]**
- Contribute fixes upstream where possible and keep browser-specific patches minimal so monthly/LTS updates stay feasible. **[Recommendation]**

## Sources

- Servo GitHub repository and releases: https://github.com/servo/servo (accessed 2026-12-17)
- Servo 0.9.0 release post, 2026-12-11: https://servo.org/blog/2026/12/11/servo-0.9.0-release/
- Servo official site: https://servo.org/
- Servo Book (print view): https://book.servo.org/print.html
- Servo WPT pass rates: https://servo.org/wpt/ and raw data https://wpt.servo.org/scores.json
- wpt.fyi Servo results: https://wpt.fyi/results/?product=servo
- GitHub Discussion #49974 "Webextension support" (created 2026-11-10; maintainer reply quoted): https://github.com/servo/servo/discussions/49974
