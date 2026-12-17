# Stage 1 Study: servoshell, Lumina, retsurf

Date: 2026-12-17. Scope: read-only source study for Servo compositing, window
sharing, input/focus, and tab lifecycle. No code from these projects has been
copied into Tessera; Stage 1b has not started. File references below are
repo-relative paths in the studied projects.

## Summary

| Project | Servo / engine | UI stack | License | Windows | egui 0.38.1 fit |
| --- | --- | --- | --- | --- | --- |
| servoshell (Servo repo) | Servo `v0.9.0` (matches our crate) | winit 0.30.13 + egui 0.34.3 + egui_glow 0.34.3 + glow 0.17.0 | MPL-2.0 | Verified upstream desktop target; our Stage 1 spike already ran its patterns on Windows 11 | Patterns directly useful; AccessKit 0.24 vs 0.25 mismatch needs bridge or deferral |
| Lumina | Servo `=0.8.0` | winit 0.30.13 + egui 0.36.2 + egui_glow 0.36.2 + glow 0.17.0 | MPL-2.0 | README says Linux (Wayland/X11) today; features only wayland/x11 | Useful architecture (per-page offscreen, focus gate); code needs porting to 0.38.1 and Windows |
| retsurf | Fork `mxmgorin/servo` tag `retsurf-main-0.13.0` (254 commits ahead of 0.9.0, 1 behind, merge base `d2dbe8ba56`) + patched surfman | SDL2 (`sdl2 0.38`) + `egui-sdl2 0.12.2` with egui 0.36.2 + glow 0.17.0 | GPL-3.0-or-later | Windows build documented (`sdl2-bundled,sdl2-static-link`); SDL2 built from source via CMake | Architecture only: GPL license, SDL2/egui-sdl2 stack, forked Servo, egui 0.36 |

## servoshell (Servo `v0.9.0`)

- **Source pin:** Servo repo tag `v0.9.0`, commit `d3c09dcb1e33f1106af961a2bb2e9db953b1edf8`
  (tag commit dated 2026-12-01); crates.io `servo 0.9.0` published 2026-12-11.
  Files read from the tag: `ports/servoshell/Cargo.toml` and desktop
  `gui.rs`, `webview_widget.rs`, `headed_window.rs` (fetched as
  `desktop__*.rs`).
- **License:** MPL-2.0 (Servo project; file-level copyleft). Reuse is allowed
  if MPL notices and file terms are preserved. Prefer reimplementing patterns;
  any copied/adapted file needs its MPL header and attribution.
- **Dependencies:** `servo = "=0.9.0"`, egui / egui-winit / egui_glow 0.34.3,
  glow 0.17.0, winit 0.30.13, accesskit 0.24.1, `vello_cpu` 0.2.0
  (`multithreading`) plus 0.0.6. egui-winit features `accesskit`, `clipboard`,
  `wayland`.
- **What we can learn:**
  - **Window + rendering contexts:** create the winit window, then
    `WindowRenderingContext`, then one
    `OffscreenRenderingContext = window_rendering_context.offscreen_context(inner_size)`
    per webview. Field order matters: `winit_window` is kept last so the
    rendering context drops first (Servo issue 36711 comment). Offscreen
    context must be sized to the webview viewport (issue 38369 comment).
  - **Shared GL between Servo and egui:** `EguiGlow::new(event_loop,
    rendering_context.glow_gl_api(), None, None, false)`; frame order is
    `make_current()` -> `parent_context().prepare_for_rendering()` ->
    `context.paint(window)` (egui) -> `parent_context().present()`.
  - **Compositing without readback:** `Gui::update` runs egui, takes
    `available_rect_before_wrap()` as the content viewport, resizes/repaits
    the active WebView, then adds an `egui::PaintCallback` on
    `LayerId::background()`. The callback (`egui_glow::CallbackFn`) converts
    `info.viewport_in_pixels()` into `rect_in_parent` using `from_bottom_px`
    and calls `render_to_parent(painter.gl(), rect_in_parent)` (the boxed
    `Fn(&glow::Context, Rect<i32>)` from `OffscreenRenderingContext`).
  - **Input/focus ownership:** each webview is a `WebViewWidget` with
    `Id::new(webview.id())`. Active+focused widget uses
    `ui.interact(rect, id, Sense::FOCUSABLE)`; otherwise hover-only.
    `request_focus()` restores egui focus when it contains focus; pointer press
    on the page marks `webview_widget_focused`; egui focus moving to another
    widget clears it. Keyboard goes to the WebView only when focused; otherwise
    egui gets first refusal. `CursorMoved` is always sent to egui for tooltips
    but forwarded to the WebView only outside the toolbar; button/wheel routing
    checks toolbar/dialog/response consumption. Mouse back/forward buttons act
    as shortcuts. Wheel line delta converts with `LINE_WIDTH`/`LINE_HEIGHT`
    (76 px per line in our Stage 1 mapping).
  - **Focus, scale, IME, AccessKit:** window `Focused` updates running state;
    scale changes are intercepted from `EguiGlow` and egui zoom is set to
    `desired_scale_factor / scale_factor`. IME maps `Enabled` -> Composition
    Start, `Preedit` -> Update, `Commit` -> Update+End, `Disabled` ->
    Dismissed only if the window input method was actually shown; window IME
    allowed/cursor area come from `InputMethodControl`. AccessKit graft uses a
    node transform with offset and `1/scale_factor`, sends tree updates before
    focusing the graft, tracks `accesskit_tree_id`, and sets the graft node
    even while the widget is inactive.
- **Does not fit Windows + egui 0.38.1:**
  - Pinned to egui 0.34.3; APIs moved. Confirmed in egui-winit 0.38.1:
    `State::new(egui_ctx, viewport_id, display_target, native_pixels_per_point,
    theme, max_texture_side)` takes 6 arguments. Confirmed in egui_glow 0.38.1:
    `EguiGlow::new(event_loop, gl, shader_version, native_pixels_per_point,
    dithering)` is still 5 arguments, `CallbackFn::new(Fn(PaintCallbackInfo,
    &Painter))`, `Painter::gl()`, and `register_native_texture` still exist.
  - **AccessKit version split:** Servo 0.9.0 re-exports AccessKit **0.24.1**
    (our Stage 1 `Cargo.lock`), while egui / egui-winit 0.38.1 use AccessKit
    **0.25.2** (egui-winit -> accesskit_winit 0.34.2 -> accesskit ^0.25.2).
    Both crates can coexist in Cargo, but the 0.24 tree/node types from Servo
    cannot be fed directly into egui-winit 0.38.1's `Adapter`. Grafting needs
    a 0.24->0.25 tree conversion or must be deferred and documented as a gap.
  - servoshell is shell code, not a reusable library; its multi-window,
    child-webview, dialog, and Wayland paths are out of scope for a Windows
    single-window Stage 1b.

## Lumina (`GalaxySal/Lumina`)

- **Source pin:** commit `31668a765201e1023b1b9076df0b34979f90e2ac`
  (2026-11-14; the clone contains one commit, "Add tabs").
  Files read: `Cargo.toml`, `crates/lumina-engine/src/{engine,view}.rs`,
  `crates/lumina/src/{app,tabs}.rs`, `CLAUDE.md`.
- **License:** MPL-2.0 (per prior license check).
- **Engine/UI versions:** `servo = "=0.8.0"` with `webgl`, winit 0.30.13,
  egui / egui-winit / egui_glow 0.36.2, glow 0.17.0, `vello_cpu` both 0.1.0
  and 0.2.0; repo toolchain file pins Rust 1.99.1.
- **Important comment from `Cargo.toml`:** egui is held at 0.36 because it must
  use the same `glow` major as Servo to share one GL context, and must NOT
  share Servo's `vello_cpu 0.2`, because Servo enables vello_cpu's
  `multithreading` feature and egui 0.37's glyph rasteriser panics on the first
  frame under that feature. egui 0.36 uses a separate `vello_cpu 0.1`.
- **What we can learn:**
  - **Per-page offscreen contexts:** `Engine` owns `Servo` plus
    `Rc<WindowRenderingContext>`. Each `PageView` owns its own WebView and its
    own `Rc<OffscreenRenderingContext>` created with
    `window_context.offscreen_context(window_context.size())`, plus area,
    pointer, modifier, composing, and visibility state.
  - **Page operations:** `set_area` resizes the WebView when the area changes;
    `paint()` calls `webview.paint()`; `blit(gl, window_height)` uses
    `render_to_parent_callback()` into the page's area rect in GL coordinates;
    `set_visible` calls `webview.show()/hide()`; `set_focused` forwards focus;
    `handle_window_event` maps scaled/relative pointer, buttons, wheel,
    keyboard, and IME.
  - **Frame:** `engine.begin_frame()` (`make_current` +
    `prepare_for_rendering`) -> `painter.clear` -> `view.blit` for front/other
    page -> `painter.paint_and_update_textures` -> `engine.present()`. Content
    area comes from the egui rect multiplied by `pixels_per_point`.
  - **Explicit keyboard focus gate:** shortcuts are checked first;
    keyboard/IME go to the page only when `page_has_keyboard`;
    `interface_focused = context.memory(|m| m.focused().is_some())`;
    `page_has_keyboard = show_page && !interface_focused`; page is focused only
    when `page_has_keyboard && window_focused`. Pointer over page is computed
    from the page area and `egui_ctx.is_using_pointer()`. Pressing the page
    gives it the keyboard and surrenders egui focus via
    `memory.surrender_focus(id)`. IME allowed/cursor area comes from the
    focused text field. Switching/restoring tabs clears focus, pointer, and
    IME; idle hidden pages are dropped after `DISCARD_AFTER`.
  - **Engine-agnostic tab model:** `Browser` owns `TabSet<Tab>` (ordered
    tabs/ids, active index, closed-stack limit 25, pins/groups,
    move/cycle/select, side-by-side split). `Tab` lazily owns
    `Option<PageView>`; restored/inactive tabs load on demand via
    `ensure_view`; per-tab event queue; closing drops `PageView` and ends the
    engine page. Useful reference for later tab-lifecycle work; not needed in
    full for Stage 1b.
- **Does not fit Windows + egui 0.38.1:**
  - README states it currently targets Linux (Wayland/X11); `egui-winit` is
    built with only `wayland`/`x11` features. No Windows-specific handling was
    found or verified.
  - Servo 0.8.0 vs our pinned 0.9.0, and egui 0.36.2 vs our 0.38.1: code would
    need porting anyway.
  - The `vello_cpu` warning applies to our target directly: epaint 0.38.1
    depends on `vello_cpu 0.4.0`, a different semver major from Servo 0.9.0's
    `vello_cpu 0.2.0`, so Cargo should keep them separate and avoid feature
    unification (see compatibility section below; not yet compile-verified).

## retsurf (`mxmgorin/retsurf`)

- **Source pin:** v0.13.0, commit `df40380f3d7e57cae9494e5641361cd04c8fa9ee`
  (2026-12-15); Rust edition 2024. Files read: `Cargo.toml`, `Cargo.lock`,
  `README.md`, `docs/RENDERING.md`, `docs/BUILDING.md`,
  `src/browser/{mod,compositing,tabs,input}.rs`,
  `src/platform/render/sdl.rs`, `src/platform/window/{mod,gl}.rs`,
  `src/ui/mod.rs`, `src/app/mod.rs`.
- **License:** GPL-3.0-or-later (workspace package metadata; repo LICENSE is
  GPL-3). **Do not copy retsurf code into Tessera** without a deliberate
  licensing decision; use it for architectural learning only.
- **Servo version:** not crates.io Servo. It uses a fork:
  `github.com/mxmgorin/servo` tag `retsurf-main-0.13.0` (tag object
  `613612ebb4f3d665c918a44293cfd86cbafa1fe2`, peeled commit
  `38813aa53be00daa26cbfa36cba60f98f5f429b4`, commit dated 2026-12-12) for
  `servo`, `servo-base`, `servo-malloc-size-of`, `servo-media`,
  `servo-media-dummy`, with features `bundled_freetype`, `clipboard`,
  `gamepad`, `js_jit`, `subtlecrypto`. GitHub compare against `servo/servo`
  `v0.9.0`: diverged, **254 ahead / 1 behind**, merge base
  `d2dbe8ba56` ("release: Bump version to 0.9.0 (#50383)", 2026-12-01). It also
  patches `surfman` to `mxmgorin/surfman` tag `retsurf-main-0.11.0`.
- **UI stack:** SDL2 (`sdl2 0.38.0`), `egui-sdl2 0.12.2` with `glow-backend`
  (lock has egui 0.36.2 / epaint 0.36.2), glow 0.17, gleam 0.15, surfman 0.14,
  `egui-phosphor` git fork. Default feature `webgl`; opt-in `software` =
  swgl 0.70 + egui-sdl2 canvas backend; `sdl2-bundled` and
  `sdl2-static-link` build/link SDL2 statically.
- **Windows build story:** documented in `docs/BUILDING.md` ("Windows: SDL2
  is built from source and linked statically, so no SDL2 DLL is needed":
  `cargo build --release --features sdl2-bundled,sdl2-static-link`; if CMake
  4.x rejects bundled SDL2 set `CMAKE_POLICY_VERSION_MINIMUM=3.5`). README
  lists a `retsurf-windows-x86_64.zip` release. I did not build retsurf.
- **What we can learn:**
  - **Single GL context, custom `RenderingContext` over SDL:** SDL owns the
    context; one loader feeds glow (egui) and gleam (Servo/WebRender).
    `SdlRenderingContext` renders Servo into an offscreen FBO with a color
    texture in that context, plus a surfman connection for WebGL front buffers
    where EGL is available. `docs/RENDERING.md`: one context, no compositor,
    no CPU readback on the GPU path.
  - **Texture compositing instead of callback blit:** `GlBackend` registers the
    FBO color texture once via `painter.register_native_texture(color_texture)`;
    egui draws it with `ui.painter().image(tex, page_rect, uv, WHITE)` and a
    vertically flipped UV (WebRender renders bottom-up). Before egui draws,
    `GlBackend::paint` restores the default framebuffer
    (`bind_framebuffer(FRAMEBUFFER, None)`), clears, paints/updates textures,
    then swaps. The comment notes Servo leaves its context current and its FBO
    bound, so the backend must restore both.
  - **One shared context, one shown tab:** `src/browser/tabs.rs` states all tabs
    share one rendering context, so exactly one is shown at a time. New
    webviews start hidden and unfocused; switching hides/unfocuses the old
    WebView and shows/focuses the new one. `compositing.rs` pumps
    `servo.spin_event_loop()` and paints the active tab only when
    `repaint_pending` is set, marking `painted`. No per-tab offscreen contexts.
  - **Routing by a `Focus` state enum:** `Focus::{Page, Home, Hub, overlays,
    ...}` gates gamepad/keyboard/pointer routing; page input is sent through
    `notify_input_event` with coordinates scaled by HiDPI; scrolling uses
    Servo's native compositor scroll (`WebView::notify_scroll_event`) in
    addition to the DOM wheel event. This is a useful pattern for ensuring
    egui overlays/settings capture input before the page.
  - **Frame pacing/fallback ideas:** vsync via swap interval plus panel
    refresh-rate interval; opt-in software path (swgl + egui canvas) and
    readback module. Not needed for Stage 1b on Windows with a GPU.
- **Does not fit Windows + egui 0.38.1:**
  - GPL-3.0-or-later: do not copy code; architecture only.
  - SDL2 + `egui-sdl2` replaces our winit + egui-winit stack; `egui-sdl2`
    pins egui 0.36.2, not 0.38.1. Adopting it would also add a CMake-built
    SDL2 dependency on Windows, against our minimal winit + egui_glow setup.
  - Uses a forked Servo (`mxmgorin/servo` tag) and patched surfman, not
    crates.io Servo 0.9.0; we should stay on upstream `servo = "=0.9.0"`
    unless a concrete blocker forces a fork.
  - The egui texture-registration approach needs a raw GL texture handle,
    which Servo's upstream `OffscreenRenderingContext` does not expose
    publicly; on upstream Servo 0.9.0 we use the `render_to_parent_callback`
    PaintCallback path (as servoshell does). Gamepad-first and on-screen
    keyboard UI are out of scope for our Windows shell.

## Cross-cutting check: Servo 0.9.0 + egui 0.38.1

Checked via crates.io API metadata on 2026-12-17; **not yet compiled or run
together** (that is the first gate of Stage 1b):

- **glow:** `egui_glow 0.38.1` requires `glow ^0.17.0`; Servo 0.9.0 uses
  `glow 0.17.0` in our Stage 1 lock. Same major, so the shared-GL-context
  requirement is satisfied.
- **winit:** `egui-winit 0.38.1` requires `winit ^0.30.13`, matching Stage 1's
  `winit 0.30.13`.
- **vello_cpu:** `epaint 0.38.1` requires `vello_cpu 0.4.0` (`std`,
  `u8_pipeline`, `f32_pipeline`); Servo 0.9.0's lock has `vello_cpu 0.2.0` and
  `vello_common 0.2.0`. Different semver majors can coexist in Cargo without
  feature unification, so Lumina's shared-`vello_cpu 0.2` multithreading panic
  should not apply. Verify the resolved lock (expect both 0.2.0 and 0.4.0) and
  run a first-frame smoke test before relying on it.
- **AccessKit:** Servo 0.9.0 re-exports accesskit 0.24.1; egui 0.38.1 requires
  accesskit ^0.25.2 (via accesskit_winit 0.34.2, which pins accesskit ^0.25.2
  and accesskit_windows ^0.35.2). The two crates can coexist, but the webview
  tree graft cannot pass Servo's 0.24 updates directly to egui-winit 0.38.1's
  adapter. Stage 1b should either implement a conversion or explicitly defer
  full AccessKit grafting and document the gap.
- **API/version requirements:** egui/epaint/egui_glow/egui-winit 0.38.1
  declare `rust-version = 1.95`; this machine has rustc 1.100.1, so that is
  satisfied. egui 0.38 added `EmbeddedView` for native widget embedding, but
  the servoshell-style `PaintCallback` + `render_to_parent` blit remains the
  simpler, proven path for our GL setup.

## Implications for Stage 1b (proposed, not started)

- Base the compositing path on servoshell 0.9.0's pattern (window GL context,
  per-view offscreen context sized to the content rect, `PaintCallback` with
  `rect_in_parent` from `viewport_in_pixels`, `make_current` ->
  `prepare_for_rendering` -> egui paint -> `present`) but write our own code
  with egui 0.38.1 APIs.
- Use Lumina's explicit keyboard-focus gate (egui focus takes precedence; page
  gets keyboard only when no egui widget is focused and the window is focused;
  clicking the page surrenders egui focus) rather than copying servoshell's
  widget graft wholesale.
- Start with one window, egui chrome (address bar/toolbar + content viewport)
  and one or two local pages; keep tab lifecycle minimal in Stage 1b, borrowing
  Lumina's lazy `Option<PageView>` idea only if two tabs are included.
- First build gate: confirm combined dependency resolution (glow 0.17 single
  version, winit 0.30.13, two vello_cpu majors, accesskit 0.24.1 + 0.25.x) and
  a first-frame render before building out input features.
- Treat AccessKit grafting as follow-up unless the 0.24->0.25 bridge proves
  small; report it honestly as not covered if deferred.
- Do not copy retsurf code (GPL). Avoid verbatim servoshell copying where a
  clean reimplementation works; if adapting MPL code, preserve headers and
  note it.

## Sources

- Servo repo `v0.9.0` (tag commit `d3c09dcb1e33f1106af961a2bb2e9db953b1edf8`):
  `ports/servoshell/Cargo.toml`, desktop `gui.rs`, `webview_widget.rs`,
  `headed_window.rs`; servo 0.9.0 crate docs/API (`RenderingContext`,
  `WebView::setup_accesskit_tree` docs).
- `GalaxySal/Lumina` @ `31668a765201e1023b1b9076df0b34979f90e2ac`.
- `mxmgorin/retsurf` @ `df40380f3d7e57cae9494e5641361cd04c8fa9ee`; GitHub API
  compare `servo/servo:v0.9.0...mxmgorin:servo:retsurf-main-0.13.0`;
  `mxmgorin/servo` tag `retsurf-main-0.13.0`.
- crates.io API metadata for `egui`, `epaint`, `egui_glow`, `egui-winit`,
  `egui-sdl2`, `accesskit_winit` (queried 2026-12-17).
- `spikes/servo-stage1/REPORT.md` for our own Stage 1 measurements.
