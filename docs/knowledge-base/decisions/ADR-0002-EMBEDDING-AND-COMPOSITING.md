# ADR-0002: Embedding and Compositing Architecture (egui Chrome + Servo Offscreen GL Contexts)

> **SUPERSEDED 2026-12-18.** The Servo/egui architecture below was replaced
> by the CEF pivot and the later GPUI shell. See
> [`ENGINE_COMPARISON.md`](../../prototype/ENGINE_COMPARISON.md).
> Retained as a historical record only.

- **Status:** Superseded by the 2026-12-18 CEF decision and the GPUI shell migration
- **Date:** 2026-12-17
- **Deciders:** Project founder/direction (approved architecture in the Stage 1b brief); evidence from the Stage 1b prototype.
- **Related:** [ADR-0001](ADR-0001-SERVO-AS-RENDERING-ENGINE.md), `Architecture overview` (removed 2026-12-21; see git history), `Servo engine strategy` (removed 2026-12-21; see git history), [Memory and performance](../06_MEMORY_AND_PERFORMANCE.md), `UI/UX design system` (removed 2026-12-21; see git history), [Testing and quality](../14_TESTING_AND_QUALITY.md), [Open questions](../16_OPEN_QUESTIONS.md), [Servo research](../research/SERVO_RESEARCH.md), [Rust stack and Windows research](../research/RUST_STACK_AND_WINDOWS_RESEARCH.md), Stage 1b/1 reports (deleted `spikes/` tree; recoverable from git history).

## Context

Tessera is a Windows browser built on Servo with a custom, themeable UI and a
memory-efficiency goal ([ADR-0001](ADR-0001-SERVO-AS-RENDERING-ENGINE.md)).
Stage 1 proved that Servo 0.9.0 can render a single local page into a plain
`winit` 0.30 window using a `WindowRenderingContext` (shared GL surface), but it
had no chrome, tabs, overlays, address bar, DPI handling or page-vs-chrome focus
model. [Open question EQ-3](../16_OPEN_QUESTIONS.md) asked whether a shared
window GL context or per-tab offscreen contexts (possibly via wgpu textures)
should be the basis for the browser shell, and EQ-5 asked how IME should be
routed between chrome and page content.

The Stage 1b brief approved one concrete architecture and required it to be
built and tested as a standalone crate (`spikes/servo-stage1b/`) before writing
this ADR. The crate pins `egui 0.38.1` / `egui_glow 0.38.1`,
`winit 0.30.13`, `servo 0.9.0`, `glow 0.17.0` (`Cargo.lock`), forbids `unsafe`
in crate code, and was verified on Windows 11 with the commands and artifacts
recorded in `spikes/servo-stage1b/REPORT.md`.

## Decision

Adopt, **conditionally**, the following embedding and compositing architecture
for the next stage of the browser shell:

1. **One native winit window and one egui GL context for chrome.**
   The window is owned by `winit 0.30.13`; its GL surface is a Servo
   `WindowRenderingContext` used by `egui_glow::EguiGlow` with a shared
   `glow 0.17.0` context. All browser chrome (tab strip, navigation buttons,
   address bar, new-tab page, status bar, future overlays/menus) is drawn by
   egui in that window.
2. **One Servo `OffscreenRenderingContext` per tab.**
   Each tab's `WebView` is built with
   `WebViewBuilder::new(&servo, Rc<dyn RenderingContext>)` using an offscreen
   rendering context sized to the egui content viewport in physical pixels
   (`content_rect_points * scale_factor`, rounded, with a 1 px minimum).
   Inactive tabs keep their `WebView` and surface alive but hidden; closing a
   tab drops its `WebView` and rendering context.
3. **Composite the active tab into egui through a background-layer paint
   callback.**
   Each frame draws the active tab using
   `info.viewport_in_pixels()` -> `blit_rect` -> `from_bottom_px` ->
   `render_to_parent(painter.gl(), rect_in_parent)` on
   `Context::layer_painter(LayerId::background())`, so egui chrome always sits
   above page content. Frame order is:
   `rendering_context.make_current()` -> `prepare_for_rendering()` -> run egui
   (paint callback blits the active tab) -> `rendering_context.present()`.
   Tab rendering contexts and the shell's contexts are dropped before the
   winit window to avoid GL teardown ordering hazards.
4. **Explicit focus ownership and input routing.**
   `FocusOwner` is either `Chrome` or `Page`. A page receives keyboard and IME
   only when no egui widget holds focus, the window is focused, and the page's
   IME control is active. Clicking/focusing chrome text input (e.g. `Ctrl+L`
   address bar) clears page keyboard/IME; clicking the page surrenders egui
   focus (`stop_text_input`) and restores page focus. Pointer, wheel, keyboard
   and IME events are offered to egui first and then, if not consumed and
   inside the content rect, mapped from physical window pixels to Servo
   viewport coordinates and forwarded with `WebView::notify_input_event`
   (wheel lines map to 76 px per line; IME `Preedit`/`Commit`/`Disabled` map to
   balanced Servo composition Start/Update/End/Dismissed events).
5. **Event-driven repaint scheduling.**
   Use `RepaintScheduler` plus the egui repaint callback and
   `ControlFlow::Wait`/`WaitUntil`; Servo delegate callbacks request redraws
   only on activity. The shell must not repaint continuously while idle.
6. **IME routing is owned by the shell**, not by egui-winit or Servo alone:
   `window.set_ime_allowed(true)` when either egui has a focused text widget or
   the active page has an active Servo `InputMethod` control, and
   `set_ime_cursor_area` is derived from the active tab's Servo IME control
   bounds mapped into window coordinates, or left to egui when egui owns text
   input.

## Evidence

All evidence is on the isolated Stage 1b crate (`spikes/servo-stage1b/`,
Rust 1.100.1, Windows 11 Pro build 26300, RTX 5070); details, commands and raw
numbers are in [REPORT.md](../../../spikes/servo-stage1b/REPORT.md) and
`spikes/servo-stage1b/evidence/`.

| Check | Result |
| --- | --- |
| Verification gate (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`) | exit 0 for all; 37 unit tests passed |
| Dependency graph | single `glow 0.17.0`, single `winit 0.30.13`, egui crates all 0.38.1, `servo 0.9.0` |
| Interaction test, debug build | 23/23 checks passed, clean WM_CLOSE exit 0 |
| Interaction test, release build | 23/23 checks passed, clean WM_CLOSE exit 0 (covers page click, Ctrl+L focus handoff, page typing `tessera`, wheel scroll, resize to 940x536 viewport, two tabs with state preserved, HTTPS navigation to example.com, tab close, Back/Forward/Reload) |
| HTTPS site matrix (15 sites, release, 35 s timeout each) | 14/15 reached `Complete`; `github.com` timed out (`HeadParsed` only); 0 crashes; 15/15 clean exit 0; 209–481 MB working set and 322–588 MB private per site tree |
| Idle test (example.com, 60 s wait + 15 s sample, release) | 0.0156 s CPU over 15.02 s = 0.104 % of one core; 5 startup frames total (last at t=0.272 s); 0 frames during idle window; 208.4 MB WS / 323.9 MB private at end |
| Idle anomaly (first run) | 2.3939 % of one core with a 198-frame burst at t=64.494-64.812 s; identical rerun was clean; root cause not identified (recorded in REPORT and MISTAKES #18) |
| Release binary | 121,070,080 bytes (115.46 MiB); incremental release rebuild 11.3 s; initial full release build 18m58s |
| Clean shutdown | no `failed to wake event loop` lines after shutdown-flag fix |

## Consequences

**Positive**

- Verified working end-to-end on Windows with the exact pinned crates: chrome
  and web content composite in one window, tabs have independent state, and
  input/focus/IME routing has a concrete, tested home in the shell.
- Per-tab offscreen contexts let egui place, clip, theme, overlay and animate
  content as ordinary UI (rounded corners, shadows, custom tab surfaces,
  full-page new-tab UI) without depending on Servo's own chrome.
- Chrome is resolution-independent egui layout while page content is rendered
  at physical pixels (`points * scale_factor`), which gives a clean path for
  HiDPI.
- Idle scheduling satisfies the "no continuous repaint" requirement in the
  clean run, and shutdown order is clean.

**Negative / costs**

- Per-tab GL contexts and offscreen surfaces cost memory; measured single-tab
  release snapshots were 209–481 MB working set and 322–588 MB private bytes,
  too high for the memory-efficiency goal. Memory budgets and reduction work
  (shared caches, process reuse, lazy tabs, compositing cost) are required
  before any memory claim.
- Servo 0.9.0 still has API churn; the delegation, embedder-control and
  compositing glue will need upgrades with each Servo bump.
- The design is coupled to OpenGL (`glow`); a future move to wgpu would touch
  both the egui backend and Servo rendering context.
- One tab was only tested up to two concurrent tabs; scaling to many tabs,
  crash isolation and GL context limits are unproven.

**Follow-up work / conditions**

This ADR is a **conditional go**: proceed with the architecture for the next
shell stage, while treating the following as conditions that must be closed
before an unconditional "go" or any corresponding public claim:

1. **Accessibility (AccessKit) — open blocker.** Servo 0.9.0 depends on
   `accesskit 0.24.1`; egui 0.38.1 depends on `accesskit 0.25.2`. egui-winit's
   AccessKit integration is not enabled and Servo's web-content accessibility
   tree is not bridged. The prototype exposes no screen-reader tree for chrome
   or content; no accessibility claims until an adapter/version-alignment
   design is implemented and tested with a real screen reader.
2. **IME verification.** Real IME input (Japanese/Chinese/Korean) and candidate
   window behavior were not exercised because the test host had only the en-US
   layout. Only unit-level composition translation and plumbing exist. Manual
   steps are in REPORT.md; automate or schedule a real-IME test matrix.
3. **150 % scaling and mixed-DPI verification.** Geometry is unit-tested at
   1.25/1.5 scale, but the test host ran at 100 % and global display settings
   were not changed. Verify real 150 % rendering, hit testing, resize and
   `ScaleFactorChanged`/monitor moves manually before claiming HiDPI support.
4. **Embedder controls.** Only `EmbedderControl::InputMethod` is handled.
   Select/color/file pickers, dialogs/alerts, context menus and tooltips are
   ignored (Servo defaults remain). Implement or explicitly design these.
5. **Site compatibility.** `github.com` timed out after 35 s with only
   `HeadParsed`; `youtube.com` loaded its header shell with a blank body;
   `reddit.com` passed through an anti-bot challenge URL. Public-site coverage
   was load/title/screenshot/exit only, not interaction. Add regression checks
   and retest on newer Servo.
6. **Memory and performance.** Define per-tab memory budgets and measure
   multi-tab sessions, frame pacing, scroll/resize latency and long-running
   behavior. The idle anomaly (one unexplained 198-frame burst in two runs)
   needs a repeatable watchdog test.
7. **Out-of-scope items for Stage 1b:** no separate content-process sandbox or
   process isolation, no downloads/PDF/media/WebGL testing, no session restore,
   no settings UI beyond the shell, no bookmarks/history/find UI.
8. **Licensing compliance.** Servo is used as an unmodified MPL-2.0
   dependency; no GPL code and no MPL source code was copied. Legal review of
   MPL obligations (notably if Servo files are ever modified) is required
   before shipping.

## Alternatives considered

1. **Single shared window GL context for chrome and page (Stage 1 style).**
   Stage 1 rendered one Servo page directly to a `WindowRenderingContext` in a
   winit window. Keeping that for the browser would require either drawing UI
   inside web content (fragile, loses native egui chrome and theming) or
   manually interleaving Servo paint and a separate chrome renderer without
   egui's layout/clip/overlay system. Rejected for the shell.
2. **egui chrome + Servo offscreen contexts on GL via egui_glow (chosen).**
   Verified in Stage 1b: paint-callback blit into the egui background layer,
   per-tab contexts, explicit focus/IME model, clean idle scheduling. Chosen
   because it directly satisfies the approved Stage 1b architecture and works
   today with the pinned dependencies.
3. **egui-wgpu + Servo wgpu rendering contexts (texture compositing).**
   Not implemented or benchmarked in Stage 1b. Could decouple from OpenGL,
   improve video texture/compositing options and avoid a GL-only path, but it
   is a larger change (swap egui backend, Servo rendering context, dependency
   and Windows driver risk) and no evidence exists yet. Keep as the main
   candidate for the Stage 4 compositing/performance comparison if GL shows
   limitations.
4. **Native child window (HWND) per tab hosted behind egui chrome.**
   Classic Win32 child-window compositing. Not implemented; risks z-order and
   clipping problems with egui overlays/menus/rounded corners, DPI edge cases
   and focus/IME routing across HWND boundaries. Rejected for now given the
   verified single-window path.
5. **Chromium / WebView2 / CEF / Gecko / WebKit embedding.**
   Violates [ADR-0001](ADR-0001-SERVO-AS-RENDERING-ENGINE.md) and the
   project's engine independence goal; not considered for Stage 1b. Never
   substitute another engine for Servo to mask gaps.

## Evidence / compliance

- Honoring the decision: `spikes/servo-stage1b/src/shell.rs` is the reference
  compositing implementation (frame order, paint callback viewport math,
  focus/IME routing); `src/geometry.rs` and `src/input.rs` unit tests lock the
  coordinate and translation rules; `scripts/stage1b-interact.ps1`,
  `scripts/stage1b-matrix.ps1` and `scripts/stage1b-idle.ps1` reproduce the
  verification; `REPORT.md` and `evidence/` hold the raw results.
- Revisit triggers: closure of the AccessKit blocker; first real IME and
  mixed-DPI test results; a memory/performance comparison of GL offscreen
  contexts versus wgpu; a Servo major/minor upgrade; or any change from two
  tabs to multi-tab/sandboxed content-process architecture.
- No `prototype/tessera-browser/` files were modified to implement this
  decision; the Stage 1b work is isolated under `spikes/servo-stage1b/`.
