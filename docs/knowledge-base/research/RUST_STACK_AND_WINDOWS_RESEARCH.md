# Rust Stack and Windows Integration Research

**Date:** 2026-12-17
**Purpose:** Technology research for a new Servo-based Windows desktop browser, with Linux/macOS kept feasible.
**Evidence labels:** **[Verified]** = checked against official docs, source, or crates.io on 2026-12-17. **[Project claim]** = stated by a project's own README/site, not independently tested. **[Inference]** = reasoning from verified facts. **[Recommendation]** = a proposed decision, not a fact.

No benchmark, RAM figure, or API name below is invented; where a claim could not be verified it is labelled as such.

---

## 1. Servo Embedding Reality

### 1.1 Release and API status

- **[Verified]** The `servo` crate is at **0.9.0**, published 2026-12-10, licensed **MPL-2.0**, MSRV 1.88.0. Monthly releases and an optional best-effort LTS line exist (new LTS every 6 months, ~9 months of security fixes, covering the `servo` library only — not `servoshell`).
- **[Verified]** docs.rs last built **0.4.0**; builds for 0.5.0–0.9.0 failed. Current API details must be read from `github.com/servo/servo` rather than docs.rs.
- **[Verified]** The Servo Book's embedding chapter says documentation "is sparse" and is actively in progress. The Book states embedding as a webview library is still ongoing and points embedders at `servoshell`, `tauri-runtime-verso`, or `servo-gtk`.
- **[Verified]** A C API exists: `servo-capi` **0.9.0** (MPL-2.0, ~967 lines of Rust). Its README says it wraps the native Rust API so other languages can embed Servo, with the long-term goal of a stable ABI. It is very new (first release June 2026) and low-adoption.

### 1.2 How embedding actually works (verified from `components/servo` source and examples)

- **[Verified]** The engine runs on a single thread. `Servo`/`WebView` use `Rc` and are not `Send`; the embedder drives an external platform event loop and calls `Servo::spin_event_loop`. A `ServoBuilder` takes `ServoOptions`, `ServoPreferences`, a protocol registry, and an `EventLoopWaker` (for example a winit `EventLoopProxy`).
- **[Verified]** A `WebView` is built with `WebViewBuilder::new(&servo, rendering_context)` plus `url`, `hidpi_scale_factor`, `delegate`, `user_content_manager`, and `clipboard_delegate`. It is backed by a `Rc<dyn RenderingContext>`.
- **[Verified]** Rendering contexts include `WindowRenderingContext` (OpenGL/GLES through surfman, constructed from a winit window/display handle), `OffscreenRenderingContext`, and `SoftwareRenderingContext`. The context exposes `present`, `resize`, `prepare_for_rendering`, `make_current`, GL API accessors, and `read_to_image`.
- **[Verified]** Paint flow: the delegate receives `notify_new_frame_ready`, the embedder schedules a redraw, calls `WebView::paint()`, then `RenderingContext::present()`.
- **[Verified]** Input is forwarded with `WebView::notify_input_event` and `notify_scroll_event`. `WebView` also exposes navigation (`load`, `reload`, `go_back/forward`), zoom, `evaluate_javascript`, `take_screenshot`, `set_accessibility_active`, `accesskit_tree_id`, `notify_theme_change`, and getters for URL, title, favicon, cursor, load status, and history.
- **[Verified]** `WebViewDelegate` has roughly 32 callbacks: frame/title/URL/load/cursor/favicon/history/focus/status updates, `notify_crashed`, `notify_closed`, fullscreen, navigation/unload/permission/auth requests, `request_create_new`, `request_move_to`/`resize_to`, embedder controls, `load_web_resource`, console messages, and accessibility tree updates.
- **[Verified]** The `winit_minimal.rs` example shows the minimum viable loop. It is explicitly not a full browser.
- **[Verified]** Servo's accessibility is **AccessKit**-based (servo 0.9.0 depends on `accesskit` 0.24). A UI shell that also uses AccessKit (latest 0.25.2) must bridge or align versions. **[Inference]**

### 1.3 Embedding routes

| Route | What it is | Assessment |
|---|---|---|
| `servo` crate + own shell | Direct Rust API above | **[Recommendation]** Primary path: full control, Rust-native, no extra IPC. Cost: you implement chrome, tabs, input, IME, a11y. |
| `servoshell` | Servo's own winit + egui browser demo | **[Verified]** Best working reference for winit/egui integration; not a reusable library and out of LTS scope. Forking it is a fallback, not a foundation. |
| `servo-capi` | C ABI wrapper | **[Inference]** Not needed for a Rust app; too young to depend on now. |
| `tauri-runtime-verso` | Tauri runtime using Verso/Servo (`versoview` sidecar) | **[Verified]** Git dependency only, downloads a prebuilt `versoview` binary, desktop-only. README warns of hard-coded `Origin` handling for custom-protocol IPC and says not to load arbitrary websites with affected settings; per-window menus unsupported. **[Inference]** Unsuitable for a real browser today. |
| WebView2 / Tauri default / Electron | Chromium-based webviews | **[Verified]** These are not Servo. They are anti-examples for the project goal, though useful as UX benchmarks. |

**Bottom line:** Servo is embeddable in Rust today for a prototype, but the API is pre-1.0, moves monthly, and the project itself still calls the webview-embedding story a work in progress.

---

## 2. UI Toolkit Evaluation

All versions are from crates.io on 2026-12-17. "Servo fit" asks how well the toolkit can host or composite a Servo view.

| Toolkit | Version | License | Windows | Rendering | Servo fit | Maturity |
|---|---|---|---|---|---|---|
| **egui / eframe** | 0.38.1 | MIT/Apache-2.0 | Yes (winit) | wgpu or glow; immediate mode | **Strong.** Servoshell uses winit + egui; `egui-winit` handles input/IME, `egui_glow`/`egui-wgpu` paint. | High adoption, used by Servo's own shell |
| **iced** | 0.14.0 | MIT | Yes | wgpu (DX12/Vulkan/Metal) + tiny-skia | Moderate: custom widget can show a composited texture; no Servo hook | README says "currently experimental" |
| **gpui** | 0.3.0 (2026-12-09) | Apache-2.0 | Yes (DX11 / wgpu) | GPU-native, Metal/DX11/wgpu | Moderate: GPU element tree; rendering tied to Zed's needs | Pre-1.0, API churn; AccessKit example |
| **Slint** | 1.19.1 | GPLv3 / royalty-free 2.0 / commercial | Yes | femtovg (GLES), Skia, or software | Moderate: declarative DSL; embedding a GPU view needs native integration | 1.x stable; licensing needs review |
| **Dioxus (desktop)** | 0.7.10 (0.8 alpha) | MIT/Apache-2.0 | Yes | Blitz or system webview | Low–moderate: desktop usually uses a webview | 0.8 in alpha |
| **Freya** | 0.5.4 (0.6 alpha) | MIT | Yes (`windows-gnu` issue noted) | Skia | Moderate: custom `RenderCallback` canvas; no Servo integration | Smaller community, heavy Skia dependency |
| **Xilem / Masonry** | 0.5.0 | Apache-2.0 | Yes (winit) | Vello + wgpu, Parley, AccessKit | Moderate: GPU scene graph can host textures | README calls it experimental; MSRV 1.96 |
| **winit + wgpu + vello** | winit 0.30.13, wgpu 31.0.1, vello 0.12.1 | MIT/Apache-2.0 | Yes | Bare GPU compositor | Maximum control: composite Servo output yourself | You build widgets, IME, a11y — highest cost |
| **WinUI 3 / WPF / Direct2D** | Windows-only | Proprietary / MIT (WPF) | Native | Composition / D2D | **[Inference]** Needs a C++/C# host, COM, and HWND airspace work; breaks cross-platform Rust goal | Mature, wrong fit |
| **Tauri / Electron** | Tauri 2.13.1 | MIT/Apache-2.0 | Yes | WebView2 / bundled Chromium | None natively; `tauri-runtime-verso` is experimental (§1.3) | Anti-examples for a Servo engine |

### 2.1 Criteria notes

- **[Verified]** Custom title bars and transparency are available via winit (`decorations(false)`, transparent windows) plus egui's `ViewportBuilder`; Windows 11 details (rounded corners, snap layouts, Mica) must be tested.
- **[Verified]** winit 0.30.13 is stable (0.31 beta); egui, iced, gpui, slint, and xilem all build on winit or native equivalents.
- **[Verified]** AccessKit is the Windows accessibility bridge (`accesskit_windows` 0.35.3); egui, gpui, and xilem integrate it, and Servo emits AccessKit updates.
- **[Verified]** IME matters twice: chrome text fields and page content. winit delivers `Ime` events; **[Inference]** routing them between egui and Servo is a real integration task.
- **No RAM or frame-rate comparison was benchmarked here;** measure in the spike. **[Recommendation]**

### 2.2 Recommendation and spike plan

**[Recommendation]** Build the Phase 2 prototype on **winit + Servo `WindowRenderingContext` + egui** (the servoshell-proven combination), with the UI shell kept behind our own abstraction so the toolkit and compositing strategy can be swapped.

Spike steps:

1. Compile `servo` 0.9.0 with `winit_minimal.rs` on Windows; record build time, binary size, cold/warm RAM.
2. Run servoshell as the reference for layout, input routing, and IME behavior.
3. Add an egui chrome layer (tab strip, address bar, custom title bar) and route input by hit region: chrome to egui, viewport to Servo.
4. Evaluate Option B: Servo `OffscreenRenderingContext` → wgpu texture → egui-wgpu. One GPU API, easier transparency and multi-tab, at the cost of one GPU copy. **[Inference]**
5. Test per-monitor DPI, maximize/snap, transparency, IME in both regions, and AccessKit updates.
6. Only if egui fails a hard requirement (accessibility, text quality, theming), re-evaluate Slint or gpui.

This is reversible: the shell talks to a `BrowserEngine` trait; swapping toolkits touches only the shell crate.

---

## 3. Supporting Crates and Windows Integration

All versions verified on crates.io 2026-12-17.

| Concern | Crate(s) and version | Notes |
|---|---|---|
| Async runtime | `tokio` 1.54.2 | **[Recommendation]** Worker runtime off the UI thread; talk to the event loop via channels. |
| HTTP / TLS | `reqwest` 0.13.5, `rustls` 0.23.49, `hyper` 1.13.1 | **[Inference]** Page networking stays inside Servo; use these for browser-owned traffic (updates, sync, blocklists, favicon fallback, download metadata). |
| WebSocket | `tokio-tungstenite` 0.30.0 | Browser-owned connections only. |
| Storage | `rusqlite` 0.44.0, `rusqlite_migration` 2.9.0; `redb` 5.0.1; `sqlx` 0.9.1 | **[Recommendation]** One SQLite database in WAL mode for history, bookmarks, downloads, and session/tab state, on a worker thread. `redb` is the pure-Rust alternative; `sqlx` is async but heavier. |
| Config | `serde` 1.0.230, `toml` 1.2.3, `directories` 6.0.0 | TOML config; `directories` gives Windows (`%APPDATA%`), XDG, and macOS paths from one code path. |
| Logging | `tracing` 0.1.45, `tracing-subscriber` 0.3.24, `tracing-appender` 0.2.6 | Rolling files in the per-user data directory; never log URLs or credentials by default. **[Recommendation]** |
| Memory monitoring | `sysinfo` 0.40.5; `windows` 0.101.0 | `sysinfo` cross-platform; `GetProcessMemoryInfo` via `windows` for precise working-set/private bytes. |
| Ad blocking | `adblock` 0.13.7 (adblock-rust) | **[Inference]** Most direct reusable filter engine in Rust; needs request-interception hooks in Servo, to be verified in the spike. |
| JS for extensions | `mozjs` 0.29.1 (SpiderMonkey); `boa_engine` 0.22.0; `v8` 158.1.0 / `deno_core` 0.414.0; `rquickjs` 0.15.0 | **[Inference]** No crate supplies WebExtension APIs; that is a separate project. `mozjs` matches Servo's engine family and avoids a second JS dialect; `boa_engine` is pure Rust but ecosystem completeness is a risk for arbitrary extension code; `v8`/`deno_core` are heavy in toolchain, size, and memory. **[Recommendation]** Defer extensions past Phase 2; if needed, start with `mozjs` and a small API subset. |
| Notifications | `notify-rust` 4.19.0; `tauri-winrt-notification` 0.8.1 | Toast notifications on Windows; reliable toasts need an AppUserModelID from the installer. **[Inference]** |
| File dialogs | `rfd` 0.18.0 | Native Windows dialogs with async variants. |
| Single instance | `single-instance` 0.3.3 (2021); `interprocess` 2.4.11 | **[Recommendation]** Prefer `interprocess`, or a small `windows` named-mutex + pipe, so a second launch forwards URLs to the running window. `single-instance` is stale. |
| Windows API | `windows` 0.101.0, `windows-registry` 0.101.0 | Shell integration, `SHChangeNotify`, registry, WinRT. |
| Menus/tray | `muda` 0.22.2, `tray-icon` 0.28.0 | Optional; native menus or tray icon. |
| Accessibility | `accesskit` 0.25.2, `accesskit_windows` 0.35.3 | Align with Servo (0.24) and the toolkit. |
| Packaging/update | `self_update` 1.4.0; `cargo-packager` 0.11.8 (2025-11-27) | `self_update` handles signed release updates; `cargo-packager` is less active. |
| Secrets | `keyring` 4.2.0, `zeroize` 1.9.2, `argon2` 0.6.0, `chacha20poly1305` 0.11.0 | Cookie/password encryption if credentials are stored; Windows Credential Manager via `keyring`. |

### 3.1 Windows default-browser registration

- **[Verified]** Microsoft's Default Programs documentation describes registering under `SOFTWARE\RegisteredApplications` with a `Capabilities` key containing `ApplicationDescription`, `ApplicationName`, `FileAssociations`, and `UrlAssociations` (`http`, `https`), plus ProgIDs with `URL Protocol` and an open command. The installer then calls `SHChangeNotify(SHCNE_ASSOCCHANGED, ...)` so Windows knows new handlers exist.
- **[Verified]** Since Windows 8/10, apps **cannot programmatically set themselves as default**; the user must choose in Settings. After `SHChangeNotify`, Windows may show a system notification offering the new browser. If the user dismisses it, the default is unchanged.
- **[Inference]** A "Set as default" button should open Windows Settings (`ms-settings:defaultapps`), not attempt registry force. Windows 11 also groups defaults by browser, which the registration above does not bypass.
- **[Inference / to verify]** MSIX registry virtualization can interfere with the machine-level registry writes browsers traditionally use. Verify whether a packaged build can appear in Default Apps; fall back to a WiX/MSI installer for the browser role.

### 3.2 Installer and updater

- **[Inference]** For a browser, a classic signed installer (WiX Toolset MSI or a custom bootstrapper) is the lower-risk path for registry-based default-browser registration, shortcuts, and the AppUserModelID needed for toasts. MSIX brings clean updates and containerization but may restrict the registry footprint browsers rely on.
- **[Recommendation]** Sign the executable and installer (Authenticode); use `self_update` over HTTPS with signature verification; never update silently across a running browser process without a restart prompt. Full auto-update infrastructure is out of Phase 2 scope.

---

## 4. Architecture for Cross-Platform Feasibility

**[Recommendation]** Split into crates from day one, even if the first prototype is Windows-only:

1. **`browser-core`** — no windowing, no Windows APIs. Owns tab/session model, history, bookmarks, downloads queue, config, storage (SQLite), logging setup, updater client, ad-block data. Depends on tokio, rusqlite, serde, tracing. Compiles on all three desktop targets.
2. **`browser-engine`** — trait `BrowserEngine`/`EngineView` (create view, resize, load, back/forward, paint, input, title/URL/favicon events, new-window requests) with a `servo` implementation. Everything `!Send` stays here on the UI thread. No Servo types leak into `browser-core` or the shell.
3. **`platform`** — trait `PlatformServices` (paths, notifications, file dialogs, single instance, default-browser registration, secret storage, memory stats). Implementations: `platform-windows` (`windows`, `windows-registry`), later `platform-linux`, `platform-macos`. All `#[cfg(windows)]` code confined here.
4. **`browser-ui`** — egui chrome and layout, toolkit-specific.
5. **`browser-app`** — binary: winit event loop, wires Servo waker, `spin_event_loop`, paint on `notify_new_frame_ready`, forwards input by hit region.

**Threading rule [Verified + Recommendation]:** the winit loop, Servo, and UI run on the main thread. Tokio tasks (downloads, DB writes, updater, favicon fetches) run on worker threads and return results over channels to the UI loop. Never block the paint path on SQLite or network I/O.

**Cross-platform guardrails:**
- Use `directories` for all paths; never concatenate `\` or hard-code `C:\`.
- Keep the platform contract hand-written traits; **do not add a cross-platform framework for its own sake**. winit, wgpu, egui, rusqlite, tokio, reqwest, tracing, and directories are already cross-platform.
- Linux build readiness requires Servo's `media-gstreamer` feature and system GStreamer packages; macOS requires its own `mach bootstrap` steps. Neither is testable in this Windows-only workspace, so Phase 2 verifies structure and CI-target declarations, not compilation. **[Verified for Servo requirements; Inference for our untested setup]**
- Gate user-visible Windows features (default browser, toast notifications) behind platform traits so the UI degrades gracefully elsewhere.

---

## 5. Risks and Open Questions

**High**
1. **Servo embedding API instability.** Pre-1.0 monthly releases, failed docs.rs builds, no stable ABI. Mitigation: pin an exact version, isolate Servo behind `browser-engine`, budget upgrade time per release, consider LTS once available.
2. **Input, IME, and accessibility routing between chrome and page.** Two accessibility trees (toolkit + Servo) must coexist in one window; unproven, top spike risk.
3. **Rendering integration.** Whether egui shares a GL context with Servo's `WindowRenderingContext` cleanly or needs the offscreen + wgpu compositor. Measure, do not assume.
4. **Engine gaps vs. mainstream browsers.** Web-platform coverage, media playback, DRM/Widevine, and DevTools are weaker than Chromium/Gecko. Verify against a target-site list.
5. **No extension support.** JS engines exist as crates, but WebExtension APIs, content-script injection, and permissions are a separate large effort.

**Medium**
6. **Default browser and packaging.** Registration cannot be forced; MSIX may block it; unsigned builds trip SmartScreen.
7. **Ad-block integration** depends on Servo request-interception hooks not verified here.
8. **Memory and performance are unmeasured.** Servo + GPU compositor + egui may or may not be leaner than Electron; only the spike can say.
9. **Licensing:** GPL/commercial terms if Slint is adopted; MPL-2.0 file-level obligations for modified Servo files.
10. **AccessKit version skew** between Servo (0.24) and the ecosystem (0.25.x).

**Open questions for the spike**
- Can one winit window run Servo page rendering and egui chrome simultaneously on Windows with acceptable flicker, DPI, and IME behavior?
- What are cold/warm RAM, startup time, and binary size for `servo` 0.9.0 + egui?
- Does a transparent/custom title bar work above page content, and which Windows 11 shell features (snap layouts, rounded corners, jump lists) survive undecorated windows?
- Can Servo's `request_create_new` and permission callbacks drive a real tab model?

---

## Summary and Recommendation

Servo 0.9.0 is usable from Rust today through a low-level, single-threaded embedding API: build an `EventLoopWaker`, create a `WindowRenderingContext` from a winit window, implement `WebViewDelegate`, forward input, and paint when `notify_new_frame_ready` fires. It is not yet a drop-in webview library: the API is pre-1.0, docs lag, C API and Tauri/Verso routes are immature, and the Servo Book says so itself.

For the UI shell, **winit + egui on Servo's `WindowRenderingContext`** is the only combination with upstream proof (servoshell) and the lowest integration risk. Slint, gpui, iced, and Xilem are credible alternatives but have no Servo precedent and should not be chosen before the spike. WinUI/WPF and Chromium-based shells are rejected because they break the Rust-native, Servo-based, cross-platform goal.

Around the engine, a conventional Rust stack suffices: tokio, reqwest/rustls, rusqlite (WAL mode) for history, bookmarks, sessions, and downloads; TOML config via serde; tracing; and `windows`/`windows-registry` for default-browser registration, notifications, single-instance, and memory stats. Default-browser status can only be offered via registration plus the Windows Settings flow, never forced.

**Proceed to Phase 2 with the servoshell-style spike:** Servo window rendering plus an egui tab strip and address bar, behind a `BrowserEngine` trait, with the offscreen + wgpu compositor path evaluated in parallel. Keep the decision reversible until input, IME, accessibility, transparency, and RAM are measured on Windows.

---

## Sources

All accessed 2026-12-17 unless noted.

| # | Source | URL | Date / version |
|---|---|---|---|
| 1 | crates.io API — `servo` | https://crates.io/api/v1/crates/servo | 0.9.0, 2026-12-10 |
| 2 | crates.io API — `servo-capi` | https://crates.io/api/v1/crates/servo-capi | 0.9.0, 2026-12-10 |
| 3 | docs.rs `servo` 0.4.0 | https://docs.rs/servo/0.4.0/servo/ | last successful build |
| 4 | Servo `components/servo/lib.rs` | https://raw.githubusercontent.com/servo/servo/main/components/servo/lib.rs | main branch |
| 5 | Servo `winit_minimal.rs` example | https://github.com/servo/servo/blob/main/components/servo/examples/winit_minimal.rs | main branch |
| 6 | Servo Book — embedding overview | https://raw.githubusercontent.com/servo/book/main/src/embedding/overview.md | main branch |
| 7 | Servo Book — LTS releases | https://raw.githubusercontent.com/servo/book/main/src/embedding/lts-release.md | main branch |
| 8 | Servo `ffi/capi` README | https://raw.githubusercontent.com/servo/servo/main/ffi/capi/README.md | main branch |
| 9 | Servo Book — summary/table of contents | https://raw.githubusercontent.com/servo/book/main/src/SUMMARY.md | main branch |
| 10 | egui README | https://raw.githubusercontent.com/emilk/egui/main/README.md | main branch |
| 11 | egui docs.rs | https://docs.rs/egui/latest/egui/ | 0.38.1 |
| 12 | Iced README | https://raw.githubusercontent.com/iced-rs/iced/master/README.md | master |
| 13 | GPUI crate README | https://crates.io/api/v1/crates/gpui/0.3.0/readme | 0.3.0, 2026-12-09 |
| 14 | Slint README | https://raw.githubusercontent.com/slint-ui/slint/master/README.md | master |
| 15 | Xilem README | https://raw.githubusercontent.com/linebender/xilem/main/README.md | main |
| 16 | Freya README | https://raw.githubusercontent.com/marc2332/freya/main/README.md | main |
| 17 | Tauri Runtime Verso README | https://github.com/versotile-org/tauri-runtime-verso | repo created 2025-02-07 |
| 18 | Tauri blog — Verso integration | https://v2.tauri.app/blog/tauri-verso-integration/ | 2025-03-17 |
| 19 | crates.io API — versions for winit, wgpu, vello, eframe, tokio, reqwest, rustls, rusqlite, redb, sqlx, serde, toml, tracing, sysinfo, windows, adblock, boa_engine, rquickjs, mozjs, v8, deno_core, rfd, notify-rust, tauri-winrt-notification, single-instance, interprocess, self_update, cargo-packager, keyring, muda, tray-icon, accesskit, accesskit_windows, directories, tokio-tungstenite, hyper, ureq, rusqlite_migration, tracing-appender, zeroize, argon2, chacha20poly1305, tauri, windows-registry | https://crates.io/api/v1/crates/&lt;crate&gt; | queried 2026-12-17 |
| 20 | Microsoft Learn — Default Programs | https://learn.microsoft.com/en-us/windows/win32/shell/default-programs | Windows 10 note |
| 21 | Microsoft Learn — Registering Programs with Client Types | https://learn.microsoft.com/en-us/windows/win32/shell/reg-middleware-apps | Win32 |
| 22 | Microsoft Learn — Register Internet Browser/Email with Start Menu | https://learn.microsoft.com/en-us/windows/win32/shell/start-menu-reg | 2021-03-05 |
