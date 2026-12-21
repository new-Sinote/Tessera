# 03 - Servo Engine Strategy

> **SUPERSEDED (engine/shell) 2026-12-18.** The Servo/egui framing in this document is historical. Current engine/shell decisions live in `CONTEXT.md` and `docs/prototype/ENGINE_COMPARISON.md`; surviving principles (memory, privacy, data, testing) remain valid where marked otherwise.


**Status:** Strategic decision and working plan. Engine choice is fixed by [ADR-0001](decisions/ADR-0001-SERVO-AS-RENDERING-ENGINE.md).
**Evidence basis:** [SERVO_RESEARCH.md](research/SERVO_RESEARCH.md), [RUST_STACK_AND_WINDOWS_RESEARCH.md](research/RUST_STACK_AND_WINDOWS_RESEARCH.md), [PRIVACY_SECURITY_RESEARCH.md](research/PRIVACY_SECURITY_RESEARCH.md), [PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md).

## Decision

Tessera renders web content with **Servo**. The browser shell, tab/session model, privacy stack, extension runtime, and Windows integration are built in **Rust** around Servo's embedding API. We do not ship or silently fall back to Chromium, WebView2, CEF, Gecko, or WebKit. If Servo lacks a capability, we log the gap, scope the work, and either fix it upstream, implement it in our runtime, or clearly disclose the limitation.

## Why Servo

| Reason | Evidence |
|---|---|
| Only active independent Rust browser engine | Servo v0.9.0, 38,937 stars, 585 commits between 0.8.0 and 0.9.0; Google Docs support behind a flag; monthly releases and an LTS line. **[Verified]** ([Servo 0.9.0 post](https://servo.org/blog/2026/12/11/servo-0.9.0-release/), 2026-12-11) |
| Embeddable by design | `servo` crate exposes a low-level Rust embedding API; used by servoshell, servo-gtk, Verso experiments. **[Verified]** ([Rust stack research](research/RUST_STACK_AND_WINDOWS_RESEARCH.md)) |
| Real conformance trajectory | WPT stored runs improved from 59.1% tests / 89.0% subtests (2026-09-29, 0.6.0) to 67.6% / 93.8% (2026-12-16, 0.9.0). **[Verified from wpt.servo.org/scores.json]** |
| Memory potential | Project-reported Servo-vs-Servo average memory fell 2,833 MB -> 1,063 MB and peak 4,883 MB -> 1,255 MB between 0.6.0 and 0.9.0 on its benchmark laptop. **[Project claim]** (not a comparison with Chrome) |
| Shared values | Memory safety, parallelism, modular architecture, web standards, open source (MPL-2.0). **[Verified]** ([servo.org](https://servo.org/)) |
| Precedent | Galileo Browser is attempting a Servo-derived desktop browser; its existence shows feasibility while its early status shows the size of the task. **[Verified]** ([Galileo research](research/GALILEO_RESEARCH.md)) |

## What Servo provides today (as of 0.9.0, 2026-12-11)

- HTML parsing, CSS style/layout, WebRender GPU painting, compositing, event handling; core web APIs.
- SpiderMonkey JavaScript in content processes.
- Multiprocess architecture: Constellation, script threads, renderer/compositor; multiprocess mode is optional.
- A Rust embedding surface: `ServoBuilder`, `WebViewBuilder`, `Servo`, `WebView`, `ServoDelegate`/`WebViewDelegate`, rendering contexts (`WindowRenderingContext` via OpenGL/surfman, `OffscreenRenderingContext`, `SoftwareRenderingContext`), navigation, zoom, input events, `evaluate_javascript`, screenshots, AccessKit accessibility tree, DevTools (Inspector/Console/Debugger).
- GStreamer-based media when built with `media-gstreamer` (not enabled by default in plain Cargo builds; Windows needs GStreamer setup).

**[Verified from Servo Book/source/Rust stack research]** ([Servo Book](https://book.servo.org/print.html), accessed 2026-12-17)

## What Servo does not provide

| Missing capability | Status / evidence | Our response |
|---|---|---|
| Browser chrome/UI | Servo is an engine; servoshell is only a demo. **[Verified]** | Build our own Rust shell (`eframe`/`egui`), not servoshell. |
| Extensions / WebExtensions | Maintainer on 2026-11-10 discussion #49974: "We do not support extensions yet. It is planned for the future." **[Verified]** | Build our own extension host/runtime around Servo; see doc 08. |
| Windows sandbox | Servo's multiprocess/sandboxing is not available/default on Windows; source guards/panics on Windows per Privacy research. **[Verified per PRIVACY_SECURITY_RESEARCH.md]** | Do not claim sandboxing; make Windows sandbox hardening a dedicated late-stage workstream. |
| Stable embedding API / 1.0 | Pre-1.0; docs sparse; docs.rs builds lag; monthly breaking changes. **[Verified]** | Pin revisions, wrap behind `BrowserEngine` trait, test migrations. |
| Password manager, autofill, passkeys | Not an engine feature. **[Verified/interpretation]** | Build credential storage, autofill UI, WebAuthn/passkey integration. |
| Content blocking product | Not built in. | Integrate `adblock-rust` and request hooks. |
| Updater, installer, default-browser registration, notifications | OS/product features. | Build in `platform` layer. |
| Full media/DRM | GStreamer feature-gated; codec/DRM packaging unresolved. **[Verified per Rust stack research]** | Dedicated media spike with GStreamer on Windows; DRM decision open. |
| Complete compatibility | WPT 67.6% tests / 93.8% subtests overall; WebRTC 4.8% tests / 15.6% subtests; CSS grid 48.2%. **[Verified scores.json, 2026-12-16 run]** | Compatibility matrix and site-fix loop; set honest expectations. |

## Compatibility evidence: what the WPT numbers mean

From [wpt.servo.org/scores.json](https://wpt.servo.org/scores.json) (latest stored run 2026-12-16, product `0.9.0-f414f44ac`):

- **All WPT tests:** 67.6% test score, 93.8% subtests passed (2,111,296 / 2,251,656).
- **CSS:** 67.7% tests / 70.6% subtests; Flexbox 83.6% / 76.0%; Grid 48.2% / 62.7%.
- **Shadow DOM:** 58.2% tests / 95.8% subtests; **Streams** 91.2% / 93.1%; **WebCryptoAPI** 97.2% / 97.1%; **IndexedDB** 75.4% / 73.4%; **CSP** 78.3% / 75.3%.
- **WebRTC:** 4.8% tests / 15.6% subtests; **WebXR** 45.4% / 59.6%.

Caveats: Servo's page computes scores against **enabled** tests in its run; test/subtest weighting differs; wpt.fyi runs have their own revision and configuration. Do not compare these percentages directly to another browser's marketing WPT figure. **[Verified numbers; interpretation]** ([Servo WPT page](https://servo.org/wpt/), [wpt.fyi](https://wpt.fyi/results/?product=servo))

**Implication:** modern heavy sites, video conferencing, and some CSS-grid-heavy layouts are expected to break or degrade initially. Product messaging and system requirements must be honest. WebRTC is so weak that video calls cannot be promised in early releases. **[Interpretation]**

## Embedding route

### Primary: direct `servo` crate behind `BrowserEngine`

The servoshell-proven pattern is winit event loop + `WindowRenderingContext` + paint on `WebViewDelegate::notify_new_frame_ready`, with egui rendering the chrome. The engine and UI share the main thread; the API is `!Send`/`Rc`-based. Our `browser-engine` wrapper owns all Servo types so they never leak into core or UI crates. **[Verified from Rust stack research]**

```text
winit/eframe event loop (UI thread)
  |-- egui chrome (tab strip, sidebar, omnibox, pages)
  |-- Servo shell (spin_event_loop, waker)
  |     |-- WebView per tab -> WindowRenderingContext (or OffscreenRenderingContext)
  |     `-- WebViewDelegate -> events over channels to browser-core/UI
  `-- tokio worker runtime (DB, network, updates, downloads)
```

Two compositing paths must be evaluated in the engine spike:

- **A. WindowRenderingContext + egui on the same GL surface** (servoshell style): lowest latency, but context/framebuffer coordination and custom-title-bar transparency must be proven.
- **B. OffscreenRenderingContext -> GPU texture -> egui_wgpu/wgpu**: uniform GPU API, easier multi-tab composition and rounded/transparent chrome, at the cost of a GPU copy and more memory. **[Inference]**

The choice is deferred until measured (Stage 4). Our Phase 2 prototype uses the `engine` module with an explicit `ServoBackendStatus` and a placeholder content surface; it is **not** a working web view and is labelled as such in the UI. **[Prototype scope]**

### Rejected routes

- **`servoshell` fork:** useful reference, but it is a demo browser, not a product foundation, and out of LTS scope. **[Verified]**
- **`tauri-runtime-verso`:** git-only, prebuilt `versoview` sidecar, README warns about origin handling; not suitable for a real browser today. **[Verified per Rust stack research]**
- **`servo-capi`:** C ABI hedge, very young; unnecessary for a Rust UI.
- **WebView2/Chromium wrappers:** explicitly prohibited by project decision.

### Build and media notes

- Use plain Cargo with the `servo` crate for a minimal spike; `./mach` enables `media-gstreamer` and other defaults. Decide early whether the product build uses `./mach`/vendored Servo or Cargo git dependencies. **[Verified]**
- Windows media requires GStreamer; plugin-directory initialization exists in `components/servo/servo.rs`. Bundle strategy, licensing (codecs), and hardware decode are open. **[Verified; open questions]**
- LTS line: new LTS every 6 months, ~9 months of security fixes, covering the `servo` library and deps, crates.io publishing not guaranteed (git deps possible). Adopt an LTS base for stable channels once our integration is mature. **[Verified]** ([Servo Book](https://book.servo.org/print.html))

## Versioning, upgrades, and upstream strategy

1. **Pin an exact Servo revision/tag** in `Cargo.toml`/lockfile for every release. Track upstream monthly releases on a branch; never float on `main` for users. **[Recommendation]**
2. **Wrap all engine types** in `tessera-engine`; public traits and event enums are ours. Budget one migration spike per Servo release (the 0.1 -> 0.6 notes show feature-flag, enum, preference, MSRV/clang changes). **[Verified migration notes per Rust stack research]**
3. **Keep patches minimal and upstreamable.** Maintain a public `servo-patches/` list with rationale and tests, like a smaller version of Brave's deviation log. **[Recommendation]**
4. **Contribute upstream**: compatibility fixes, Windows sandbox work, extension hooks, media fixes. Upstream contributions reduce our rebase cost and strengthen the ecosystem. **[Recommendation]**
5. **Use LTS for stable channel** after validating that we do not depend on post-LTS features without backporting. **[Recommendation]**
6. **Security response**: subscribe to Servo security advisories; ship engine updates on a defined cadence; treat engine update as a browser update. **[Recommendation]**

## Engine integration stages (detailed in Roadmap)

- **Stage 1 (research/architecture validation):** embedding spike with `servo` 0.9.0 + winit/egui on Windows; measure build size, RAM, startup, input, rendering; prove window context and AccessKit/IME path. Gate: a window showing real Servo-rendered HTML with our chrome around it.
- **Stage 3-4:** multi-tab WebView management, offscreen compositing evaluation, navigation/delegate wiring, crash handling.
- **Stage 5+:** functionality, media, privacy hooks, extension hooks, sandbox research, optimization.

**Phase 2 status note:** the prototype delivered with this KB is the browser shell only. It does not embed Servo yet. This is a documented staging decision, not a silent substitution. The shell defines where Servo will render and never displays Chromium/WebView2 content.

## Key risks and mitigations

| Risk | Severity | Mitigation |
|---|---|---|
| Site compatibility / WebRTC gaps | High | Compatibility matrix, top-site task suite, staged rollout, honest messaging, upstream fixes |
| Security / no Windows sandbox | High | Threat model, no sandbox claims, sandbox workstream, prompt updates, narrow extension permissions |
| Pre-1.0 API churn | High | Pin, wrap, migration budget, LTS, upstream involvement |
| Media/GStreamer packaging | Medium-High | Early Windows media spike; choose codec/DRM policy; bundle verified plugin set |
| Extension runtime scope explosion | High | Phased capability contract, contract tests, dedicated owner, no overclaiming |
| Engine funding/sustainability | Medium | Track project health, contribute, have contingency (fork/LTS) but no engine switch |
| Performance unknown for full browser | Medium | Measure shell + engine early; no unverified claims |

## Success gates for the engine strategy

1. A real page renders in a Tessera window on Windows with our chrome, input, and IME working (Stage 1/4 gate).
2. Cold/warm start, private working set, and commit are measured and published for the shell + Servo at 1/5/10 tabs (Stage 7/13).
3. A documented top-site suite passes at an agreed threshold before public beta (threshold set in Stage 1).
4. Extension runtime supports a declared API subset with conformance tests (Stage 8-9).
5. Security posture and limitations are published on the website and in settings before any "secure browser" claim (Stage 13).
