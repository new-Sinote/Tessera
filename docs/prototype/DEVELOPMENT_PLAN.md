# Tessera Phase 2 - Development Plan

**Date:** 2026-12-17
**Status:** Executed. The Pure Black shell was built and verified as planned below; the original "Servo not attached" staging was then superseded the same day by real Servo 0.9.0 integration into the shell (see section 10 and [Development Report](DEVELOPMENT_REPORT.md) for final results, evidence and gaps).
**Inputs reviewed:** [PHASE_2_PROTOTYPE.md](../PHASE_2_PROTOTYPE.md), [knowledge-base README](../knowledge-base/README.md), all 16 core KB docs, the research files, and [ADR-0001](../knowledge-base/decisions/ADR-0001-SERVO-AS-RENDERING-ENGINE.md).

> **Status note (2026-12-17, later):** Sections 1-9 record the plan and history as executed for the shell-only Phase 2 prototype. Following completion of the Stage 1b Servo embedding study and the user's explicit instruction to integrate Servo into the Tessera shell, the crate now embeds Servo 0.9.0 (winit + egui_glow + Servo offscreen compositing) and renders real web pages. Read "not attached" statements below as historical baseline; section 10 records the executed integration and verification. A further explicit user request adds CEF and WebView2 comparison backends/benchmarks after the Servo integration; Servo stays available and is not silently replaced.

## 1. What the knowledge base establishes for this build

- **Engine:** Servo is the sole intended web rendering engine (ADR-0001). No Chromium, WebView2, CEF, Gecko, or WebKit may be used, even as a fallback.
- **Shell stack:** `eframe`/`egui` 0.38.1 (winit-based) is the evaluated, servoshell-proven UI toolkit for the chrome. OpenGL via `glow` is the prototype renderer; `wgpu` and offscreen compositing stay open for the Stage 1 Servo spike (KB docs 03-05).
- **Architecture:** five target crates (`browser-core`, `browser-engine`, `platform`, `browser-ui`, `browser-app`). The Phase 2 prototype expresses the same seams as modules in one small crate to keep the first build simple (KB doc 04).
- **Identity:** working codename **Tessera** ("Calm. Fast. Yours."). The current visual direction is the **Pure Black edition (AIX × Dia)**: one pure-black neutral palette, Geist typography, one monochrome Lucide icon family, restrained motion, a calm sidebar-first layout with Spaces, and a deliberately minimal new-tab page. Arc/Dia informed the sidebar-first spatial model, Zen compact/calm ideas, and AIX the flat restraint; no assets or layouts are copied. qutebrowser was researched only for memory behaviour and is not a UX reference. (KB docs 01, 02, 10, 11; `DESIGN_DIRECTION.md` (removed 2026-12-21; see git history).)
- **Memory stance:** the shell must stay lean and honest; the prototype has no web engine, so it cannot and will not claim tab sleeping or browser memory benchmarks. It shows the designed memory-saver settings and says clearly that they await Servo integration (KB doc 06).
- **Privacy stance:** privacy settings are stored policy defaults, not working protections in a shell with no network stack. The prototype performs no telemetry and no network requests (KB doc 07).
- **Extensions:** Servo has no extension support today; the prototype shows an honest capability page and claims nothing (KB doc 08).
- **Windows:** custom undecorated window with custom title bar and window buttons; no registry writes, installer, or updater in Phase 2 (KB doc 12).

## 2. Servo integration decision for Phase 2

**Decision:** build the Phase 2 deliverable as a **browser shell with a clearly labelled Servo-ready content area**; do not attach Servo in this first prototype. This is the documented staging option in the Phase 2 brief and KB doc 03, not a substitution.

**Why not embed Servo now:**

1. Servo 0.9.0 is pre-1.0 with sparse embedding documentation and no stable API; the Stage 1 spike must first prove winit/egui integration, GL vs offscreen compositing, input/IME routing, and AccessKit coexistence. That is a dedicated, measured engineering spike (KB docs 03, 05, 16 EQ-2..EQ-5).
2. Servo's Windows build needs a specific toolchain (clang/LLVM) and takes substantial compile time; media needs GStreamer packaging, and WebRTC/DRM are unresolved (KB docs 03, 16 EQ-8/EQ-9).
3. The shell is independently valuable and independently developable. It defines the product identity, interaction model, state model, and engine seam before engine risk is taken on.

**How the shell stays honest and Servo-ready:**

- The `engine` module defines an `EngineBackend` trait and a `ServoNotAttached` backend that reports `WebRendering: unavailable` and returns a structured `EngineOutcome::NotAttached` for web navigations. No other engine code exists in the crate or its dependency tree.
- The content area is an egui panel. Internal pages (`tessera://newtab`, `tessera://settings`, `tessera://engine`, library placeholders) are egui views. When a user submits a web URL or search query, the active tab opens `tessera://engine-pending?...`, which states plainly that no website was loaded and no network request was made.
- The UI displays "Servo not attached" in the sidebar, the new-tab footer, Engine settings and the engine/pending pages rather than a status chip in the chrome. Nothing pretends to be rendered web content.
- No AI, chat, summarization or assistant feature is present or implied.

**First Stage 1 spike (next, outside Phase 2 scope):** pin `servo` 0.9.0 in a separate spike crate; open a winit window; render a local HTML page through `WindowRenderingContext`; overlay egui chrome; measure build time, binary size, private working set, commit, and startup; test keyboard/IME and Windows resize/DPI.

## 3. UI technology and visual approach

- **Toolkit:** `eframe` 0.38.1 with `default-features = false`, features `glow`, `default_fonts`, `accesskit`; `egui_extras` 0.38.1 (`default-features = false`, feature `svg`) for SVG loading; `egui-lucide` 0.2.10 for Lucide icons. Justification: smallest reliable Windows build, servoshell-proven stack, immediate-mode control needed for custom chrome.
- **Typography:** bundled **Geist** — Regular, Medium, SemiBold and Geist Mono Regular — from `vercel/geist-font` under the SIL Open Font License 1.1, compiled in from `assets/fonts/` with `OFL.txt` and `LICENSE.txt`. egui's default fonts are kept only as glyph fallbacks. No Windows system fonts and no Inter/SF Pro are loaded. Weights are 400/500/600; no italics, no all-caps tracking.
- **Icons:** one Lucide icon family (ISC licence; Feather-derived icons MIT) delivered as inline SVG by `egui-lucide` and rasterised through `egui_extras`' SVG loader. Interface glyphs are 18 px at 1.6 px stroke; dense tab/window glyphs use the smaller documented sizes. Monochrome only, painted from discrete palette tokens; no icon font, emoji or decorative icon badges.
- **Custom drawing:** shell surfaces and controls are painted with egui's painter (flat neutral surfaces, hairline borders, monochrome 2×2 mosaic mark, toggle switches, segmented control, radio option rows, custom window buttons with Lucide glyphs).
- **Pure Black palette:** `#000000` canvas, `#090909` surface, `#101010` elevated, `#171717` hover, `#1C1C1C` border, `#2E2E2E` border_strong, `#EEEEEE` primary text, `#858585` secondary, `#484848` disabled, `#2A2A2A` selection. No accent hues, gradients, glows, coloured shadows or blobs.
- **Motion:** egui animation time 0.16 s (within the 120–200 ms target), set to 0.0 by the Reduce motion toggle. No looping or layout-shifting animation.
- **Design direction and audit:** `DESIGN_DIRECTION.md` (removed 2026-12-21; see git history) records the Pure Black brief, the earlier anti-slop pass applied by hand from the upstream Unslop method (CC BY 4.0), and the screenshot-based PASS/FAIL audit. Anti-slop links in `docs/research/ANTI_SLOP_WEBSITES.md` were bookmarks only; no anti-slop skill was installed.
- **Density:** Comfortable and Compact, applied live from Settings → Appearance.

## 4. Prototype scope

### In scope (implemented in the final Pure Black build)

- **Window:** undecorated resizable Windows window, 1440×920 default, 1040×680 minimum, opaque pure-black canvas.
- **Merged title + tab bar:** 46 px comfortable / 38 px compact. Contains the 16 px monochrome mosaic mark + lowercase `tessera` wordmark (click returns to New Tab), tabs of the active Space, `+` new-tab button, computed `+N` overflow count when tabs do not fit, drag region (drag moves, double-click maximizes), and flush 44 px Lucide-glyph minimize / maximize-restore / close controls. No "Shell preview" badge; close hover is neutral, not red.
- **Tabs:** active tab uses `elevated` `#101010` fill + 1 px hairline + primary Medium text and always shows its close X; inactive tabs are transparent with secondary Regular text, brighten on hover and reveal close X on hover. Tabs shrink between 40 px and 188 px. Page glyph is the mosaic for New Tab or a Lucide page icon. `+` opens a new tab on the new-tab page and focuses the omnibox.
- **Sidebar:** 236 px / 212 px, collapsible via the toolbar toggle or `Ctrl+B`. Spaces list (Studio, Research, Personal) with tab count, active `elevated` row + 2 px white left rule, click switches Space. Library links Bookmarks, History, Downloads open placeholder pages. Bottom quiet "Servo not attached" row opens Settings → Engine. "Local profile / On this device" row opens About and carries sliders (Settings) and grid (Extensions) icon buttons. No Tools section, memory card, coloured dots or cards.
- **Toolbar:** exactly sidebar toggle, Back, Forward, Reload and the omnibox. Back/Forward have disabled states; Reload on a pending page shows a toast. No home button, bookmark star, toolbar Settings shortcut, status pill or omnibox icon.
- **Omnibox:** 34 px / 30 px tall, flat `surface` fill, 10 px radius, neutral hover/focus hairlines. Click or `Ctrl+L` selects the whole address so typing/paste/delete replaces it; `Enter` submits; `Esc` restores the active URL. Input parsing covers internal `tessera://` pages, explicit URLs, bare domains and search queries; search's planned URL is shown as text only.
- **Navigation model:** per-tab URL, title and history back/forward stacks; internal navigation model and session state; brand click returns the active tab to New Tab.
- **New-tab page:** one centered 300–600 px column with the computed local date as a quiet eyebrow (no greeting or "New tab" eyebrow), a 48 px search/address field with search icon, three plain-text Space links (click opens that Space with a new tab), and a distant honesty footer "Servo not attached — web pages open as local previews" plus "Engine details" → `tessera://engine`. No shortcut tiles, cards, feeds or fake data.
- **Engine-pending page:** shown for any web/search submission; eyebrow "Engine pending", heading "This page needs Servo", requested URL in mono or search query, planned DuckDuckGo URL as text, status rows (Engine status, Network request, Substitute engine), left-rule honesty note, and buttons Primary "Back to new tab" / Secondary "Edit address" / Ghost "Engine details". No network request is made.
- **Settings page (`tessera://settings`):** left navigation (204 px) with six sections and 18 px Lucide icons; right scrollable 340–640 px body; single-level `surface` groups; footer with Secondary "Reset to defaults" and inline save status.
  - Appearance: single pure-black theme note, Interface density (Comfortable/Compact), Reduce motion toggle. No theme or accent selectors.
  - Performance: Memory saver radio rows Relaxed/Balanced/Aggressive; notes that tab sleeping is inactive; Protect active tabs locked on; Never sleep pinned tabs toggle.
  - Privacy & security: leading note that blocking cannot be exercised without an engine; four policy toggles; Local data group with JSON path in a mono inset.
  - Extensions: four honest status rows, aims paragraph, principles bullets; no compatibility claim.
  - Engine: "Servo not attached" explanation, status rows (active backend, target release 0.9.0, boundary defined, web rendering not attached, network none, substitution none), Next step paragraph, "Open engine status page" button.
  - About: 40 px mosaic + wordmark + tagline; Version 0.1.0, Channel "Shell preview — Phase 2", Platform, Interface "egui 0.38.1 + eframe (glow)", Typography "Geist — SIL OFL 1.1", Icons "Lucide — ISC licence", Rendering engine "Servo not attached", Settings file; credits paragraph; second status group and report pointer.
  - All controls persist immediately to `%APPDATA%\Tessera\settings.json` (schema version 2) with "Saved to …" feedback; Reset restores defaults.
- **Engine status page (`tessera://engine`):** centered status page as described in KB doc 10, with "Open engine settings" and "Back to new tab" buttons.
- **Library placeholders:** Bookmarks, History and Downloads pages with "Library" eyebrow, accurate "not stored in this shell" copy, and "Back to new tab" / "Open settings" buttons.
- **Keyboard shortcuts:** `Ctrl+T` new tab, `Ctrl+W` close tab, `Ctrl+L` focus/select omnibox, `Ctrl+B` toggle sidebar, `Ctrl+,` open Settings, `Ctrl+Tab` / `Ctrl+Shift+Tab` cycle tabs, `Esc` restore URL in omnibox, `Enter` submit.
- **Feedback:** neutral bottom-right toast for closed tab, reset, pending reload, and save failure/load notices.
- **Local persistence only:** no network code, no telemetry, no WebView2/Chromium, no unsafe Rust, no runtime `unwrap`/`expect` in application paths.

### Explicitly out of scope (documented in UI and report)

- Web rendering (Servo not attached), live network requests, downloads, real history/bookmark storage, tab session persistence, real ad/tracker blocking, cookie handling, permission enforcement, extension runtime, password manager, media playback, installer/default-browser registration, auto-update, notifications, multi-window, tab reordering/tearing, command bar, theme/accent switching, custom CSS, AI features.
- Full keyboard Tab traversal/focus rings for custom-painted controls and screen-reader labeling are not implemented in Phase 2; recorded as accessibility gaps.

## 5. Dependencies

Versions checked on 2026-12-17 with `cargo info`/`cargo search`; `Cargo.lock` pins the resolved graph.

| Dependency | Version | Licence | Why |
|---|---|---|---|
| `eframe` | 0.38.1 (features `glow`, `default_fonts`, `accesskit`; `default-features = false`) | MIT OR Apache-2.0 | Windowing + OpenGL + egui integration |
| `egui` | via `eframe::egui` 0.38.1 | MIT OR Apache-2.0 | Immediate-mode UI (re-exported) |
| `egui_extras` | 0.38.1 (`default-features = false`, feature `svg`) | MIT OR Apache-2.0 | Registers egui's SVG image loader for Lucide icons |
| `egui-lucide` | 0.2.10 | MIT AND ISC (Lucide ISC; Feather-derived MIT) | Lucide icon glyphs as inline SVG with runtime size, colour and stroke width |
| `serde` | 1.0.230 (`derive`) | MIT OR Apache-2.0 | Settings structs |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | Versioned local settings file |
| `directories` | 6.0.0 | MIT OR Apache-2.0 | Per-user `%APPDATA%\Tessera` path |
| `time` | 0.3.55 (`local-offset`) | MIT OR Apache-2.0 | Local date eyebrow on the new-tab page |
| Geist fonts (bundled assets, not a crate) | Geist Regular / Medium / SemiBold + Geist Mono Regular from `vercel/geist-font` | SIL Open Font License 1.1 (`assets/fonts/OFL.txt`, `LICENSE.txt`) | Product typography; compiled in via `include_bytes!` |

`egui-lucide` 0.2.10 and the Lucide set were adopted earlier at the owner's request ("try using Lucide icons") after checking `cargo info` and the licence on 2026-12-17; the Pure Black brief then made Lucide the single icon family. Geist was bundled when the Pure Black brief replaced local Windows fonts. `egui-lucide`'s SVG rendering pulls `resvg`/`usvg`/`tiny-skia` transitively through `egui_extras`' `svg` feature, which increases release binary size and build time (recorded in the Development Report). No network, async runtime, database, or web-engine dependency is included. No `unsafe` is written in this crate.

## 6. Project structure

```text
prototype/tessera-browser/
  Cargo.toml
  Cargo.lock
  assets/
    fonts/
      Geist-Regular.ttf, Geist-Medium.ttf, Geist-SemiBold.ttf, GeistMono-Regular.ttf
      OFL.txt, LICENSE.txt
  src/
    main.rs                 entry point, NativeOptions, SVG loader registration
    core/
      mod.rs                Spaces, tabs, session state, navigation/history, parsing, tests
      settings.rs           Settings schema 2, persistence store, validation, tests
    engine/
      mod.rs                EngineBackend trait + ServoNotAttached + tests
    platform/
      mod.rs                app data dir, OS info, window defaults
    theme.rs                Pure Black palette, density metrics, Geist font setup, egui style, tests
    ui/
      mod.rs                TesseraApp (eframe::App), layout, shortcuts, commands, toast
      widgets.rs            Lucide mapping/painter helpers, mosaic mark, buttons, toggle, segmented, groups
      titlebar.rs           merged title + tab bar with tabs, overflow and window buttons
      sidebar.rs            Spaces / Library / engine-row / profile footer
      toolbar.rs            sidebar toggle + Back/Forward/Reload + omnibox
      content.rs            new tab, settings, engine, pending, library placeholder pages
```

The `ui` module borrows `core` state and mutates app state through command methods, keeping model logic unit-testable.

## 7. Implementation sequence

1. Create crate, module skeleton, model/settings/engine/platform code with unit tests.
2. Build any initial shell; run the first anti-slop UI pass and Lucide icon integration; verify gate and capture screenshots.
3. Apply the owner's **Pure Black edition** brief as a full redesign: replace the Ink/Paper palettes and four accents with `Palette::pure_black()`; bundle Geist and remove local Windows font loading; unify Lucide sizes/stroke; simplify title bar, toolbar, sidebar, new-tab page and settings; implement neutral states, 0.16 s motion, overflow handling; bump settings schema to 2 (ignore legacy theme/accent keys).
4. Update unit tests for palette neutrality, contrast, compact metrics, schema-2 defaults/legacy-key ignoring; run verification gate (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`).
5. Release build, launch on Windows, scripted pointer/keyboard interaction checks, window-management checks, persistence/relaunch checks.
6. Capture 14 final Pure Black screenshots into `docs/prototype/screenshots/`; inspect each and record PASS/FAIL audit.
7. Reconcile KB, design direction and this plan with the final build; write Development Report; copy release exe to `docs/prototype/bin/`; record hashes; close processes; commit and push the workspace; shut Windows down gracefully.

## 8. Verification plan (executed; results in Development Report)

- **Automated:** unit tests for omnibox parsing, URL/search/internal-page classification, per-tab history/back-forward, tab/Space operations, settings defaults/validation/reset and temp-file round trip, corrupt-file fallback, legacy-key ignoring, engine placeholder contract (never reports web rendering available, web navigation yields pending target and never a URL load), Pure Black token equality/contrast, and density metrics — 27 tests.
- **Gate commands from `prototype/tessera-browser`:** `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings`; `cargo test`; `cargo build --release`.
- **Launch smoke test:** start `target/release/tessera-browser.exe`, confirm process alive and top-level window "Tessera" has the expected rect; capture window to PNG; inspect images; close via titlebar Close button and confirm the process exits.
- **Interaction checks:** PowerShell/SendInput automation with screenshots and settings-file readback; every interaction listed in the report was exercised on the final build. No test-only hooks are compiled into the shipping binary.
- **Window checks:** drag, double-click maximize/restore, maximize button, minimize/restore, live resize to 1040×680. (An early programmatic `MoveWindow` helper reported an anomalous 32767 px height; a follow-up `WM_GETMINMAXINFO` query returned minTrackSize 1040×680 and normal resize/SetWindowPos produced clean 1040×680 and 1440×920 rects. The final evidence is `14-window-min-size.png`; the anomaly is recorded in the report.)
- **Evidence saved:** 14 screenshots under `docs/prototype/screenshots/`, executable copy under `docs/prototype/bin/`, report at `docs/prototype/DEVELOPMENT_REPORT.md`, settings path documented (`%APPDATA%\Tessera\settings.json`).
- **Shutdown:** only after gate passes, final build launches, screenshots/report are saved, prototype process is closed, and (per the owner's later request) the workspace is committed and pushed to the public GitHub repository `continue`.

## 9. Risks and mitigations

| Risk | Mitigation |
|---|---|
| egui 0.38 API differences from older examples | Inspect locally downloaded crate source for exact signatures before use; compile early and iterate |
| OpenGL context failure on test machine | Document honestly; if glow fails, capture error and consider eframe `wgpu` (still Rust UI, not a web engine) |
| Undecorated window cannot be moved/closed | Use egui/ViewportCommand; test StartDrag, Minimized, Maximized, Close; keep native decorations only as a documented last resort |
| Fonts fail to load or lack punctuation | Bundle Geist under OFL with licence texts; verify glyphs (em dash, ellipsis, arrows) and keep egui fallback fonts |
| Lucide SVG cache growth from animated colours | Paint icons only with discrete palette tokens; animate surrounding surfaces, never pass interpolated colours to icons |
| Custom-painted controls lack keyboard focus/screen-reader labels | Recorded as known gaps; plan focusable widget wrappers/labels and Narrator testing for the accessibility pass (not claimed in Phase 2) |
| Screenshot tooling captures wrong window | Enumerate top-level windows by PID and class, capture with `GetWindowRect` + `System.Drawing`, inspect PNG; do not trust `Process.MainWindowHandle` for this undecorated winit window |
| Time/token budget | Keep scope to the shell; do not expand into Servo embedding; document remaining polish and gaps honestly |

## 10. Servo 0.9.0 integration addendum (executed 2026-12-17)

**Trigger:** Stage 1b study (`spikes/servo-stage1b`, ADR-0002 "conditional go") completed, and the user instructed: build the Servo-based Windows browser in `prototype/tessera-browser` with the verified Servo 0.9.0 capability integrated into the Tessera shell. Later the same user requested adding CEF and WebView2 comparison backends after this integration; Servo remains in the crate.

**Plan executed:**

1. Review Stage 1b's verified architecture and evidence (winit 0.30.13 + `egui_glow::EguiGlow` 0.38.1, `WindowRenderingContext` sharing the window/GL context, per-tab `OffscreenRenderingContext`, compositing via egui `PaintCallback` → `blit_rect` → `render_to_parent`).
2. Replace `eframe` in `prototype/tessera-browser` with raw `winit` + `egui_glow` (features `winit`, `clipboard`) and add `servo = "=0.9.0"`, `euclid 0.22`, `url 2.5`, `rustls 0.23` (`aws_lc_rs`, `std`). Keep egui, egui_extras, egui-lucide, serde, directories, time, and bundled Geist assets.
3. Rework `src/main.rs` into a winit event loop with `EguiGlow`, `WindowRenderingContext`, event routing to egui and engine, IME, cursor, window close/maximize/minimize, clean shutdown flag and strict drop order (runtime → engine → egui → GL context → window).
4. Add `src/engine/{delegate,focus,geometry,input,repaint}.rs` and rebuild `src/engine/mod.rs` around Servo's `Servo`, `WebViewBuilder`, `WebViewDelegate` and per-tab offscreen views. Internal `tessera://` pages remain egui views; web/search navigation creates/uses Servo views. Reconcile engine state before painting so UI commands apply same-frame.
5. Route page pointer/wheel/keyboard/IME/cursor input, focus ownership between chrome and page, and sync real URL/title/navigations back into `Session` (canonical URL comparison to avoid duplicate history; stale-sync guard for shell-submitted URLs).
6. Update every UI honesty string to reflect attached Servo 0.9.0 and the verified limits; keep palette, typography, layout and Pure Black design unchanged. Keep content area out of `CentralPanel` so egui does not consume pointer events over page content.
7. Run gate from `prototype/tessera-browser`: `cargo fmt --check`, `cargo clippy --offline --all-targets -- -D warnings`, `cargo test --offline` (53 passed), `cargo build --offline --release` (21m 10s).
8. Scripted release-build Windows verification (21 checks: startup, local page load/paste, page click, omnibox isolation, page focus/typing, wheel, reload, Alt+Left/Right, Ctrl+T, real example.com, Ctrl+Shift+Tab, tessera://engine, tessera://settings, paste navigation, sidebar toggle, maximize/restore/close via custom buttons, clean exit code 0, no leftover process) - 21 pass / 0 fail; capture 14 screenshots.
9. Update `DEVELOPMENT_REPORT.md`, this addendum, KB `MISTAKES.md`, screenshots, delivered exe copy and hashes; commit and push. Because the 119.6 MB release exe exceeds GitHub's 100 MB limit, the local `docs/prototype/bin/tessera-browser.exe` copy is git-ignored and rebuilt from committed source.

**Verified result:** Servo 0.9.0 renders real pages in the Tessera shell (`http://127.0.0.1:8765/test-page-stage1b.html` and `https://example.com` rendered; click, typing, wheel, tab navigation, internal pages, window controls, clean exit all passed). Release executable 119,641,088 bytes, SHA-256 `663EC0F3666D858E606AB811A84EF8B81CD5306972EAAC76FB1D1B4E985DF219`. Gaps are recorded in the Development Report (AccessKit mismatch, only InputMethod embedder control handled, untested real IME/high-DPI, policy-only settings, early Servo renderer limits).

**Next (new user request):** add CEF and WebView2 backends to Tessera as additional engine options, verify they load/behave in the same shell, measure idle and load RAM and CPU for Servo, CEF and WebView2, compare performance against compatibility, choose the winner on that evidence, and document all three honestly.

## 11. CEF pivot addendum (executed 2026-12-18)

**Trigger:** the user changed plans: "Remove everything to do with servo, everything we downloaded, and change it to CEF." This supersedes section 10's "Servo remains in the crate" and the benchmark-first plan above. The RAM/CPU engine comparison was **not** performed; CEF was chosen by direct user instruction, not by measured benchmarks (see `ENGINE_COMPARISON.md`).

**Plan executed:**

1. Remove the Servo backend (`src/engine/servo.rs`, `delegate.rs`, `input.rs`), the untested WebView2 backend (`src/engine/webview2.rs`), and the deps `servo`, `euclid`, `rustls`, `wry`, `webview2-com`, `windows`, `windows-core` from `Cargo.toml`/`Cargo.lock`. `ActiveViewState`/`same_url` moved into `src/engine/mod.rs`; `Engine` is now a CEF-only facade and `--engine` accepts only `cef`/`chromium` or omission (removed engines error explicitly, never silently substitute).
2. Replace Servo's `WindowRenderingContext` (previously also the egui GL context) with a glutin-based `WindowGl` in `src/gl_context.rs` (`glutin 0.32`, `glow 0.17`, `glutin-winit 0.5`, all already in the offline registry via the old dependency tree). `main.rs` paints egui via `make_current`/`swap_buffers` and resizes the GL surface on `Resized`.
3. CEF fixes carried over from the comparison work: API-version pin + `preflight()` before any CEF API in every process, `--disable-gpu` (GPU helper crashed `0x80000003` in this environment), `SW_SHOWNOACTIVATE` child windows, reload scroll reset, parent-is-foreground focus correction, browsers kept alive (hidden) across internal-page tab switches.
4. Clean shutdown: `do_close` returns 1; shutdown waits for `do_close` per closing tab, destroys the top-level parent window, waits for `on_before_close` for all browsers, then calls `cef::shutdown()` on the main thread (5 s timeout fallback exits without CEF shutdown). See KB `MISTAKES.md` entries 30-37.
5. Delete `spikes/` entirely (Servo stage spikes, ~21.2 GB of `target/` build artifacts plus the 90.8 MB mozjs download). The stage1b interaction test page was preserved first at `prototype/tessera-browser/tests/fixtures/test-page-stage1b.html`. Purge downloaded Servo crates from the local cargo registry (56 `servo-*` 0.9.0 + `servo_arc` sources and cache files); verified the offline build still succeeds afterward. Historical Servo research remains in `docs/knowledge-base/` and git history (`65fa5ff`).
6. Update UI honesty copy to CEF everywhere (sidebar, new-tab footer, settings Engine/Extensions/About, engine status page, pending page); session starter/engine defaults renamed Servo -> CEF.
7. Verification: `cargo fmt --check` pass, `cargo clippy --offline --all-targets -- -D warnings` pass, `cargo test --offline` 46 passed, `cargo build --offline --release` pass (exe 8,837,632 bytes + CEF runtime DLLs beside it in `target/release/`). The original generic E2E harness existed only in `%TEMP%` and was lost when Temp cleared; it was rewritten (21 checks) and passes 21/21 on debug and release builds, including clean close (exit 0, no leftover process, empty stderr). 14 fresh screenshots saved under `docs/prototype/screenshots/`; release exe copied to `docs/prototype/bin/` with CEF runtime files (gitignored).

**Known limits (prototype):** CEF Windows sandbox disabled (`no_sandbox=1`); `--disable-gpu` software compositing in this environment; native child HWNDs cannot be covered by egui overlays; no AccessKit page screen-reader tree; a CEF browser closed mid-run (tab close) stays alive hidden until app exit; RAM/CPU benchmarks not measured. Details in `ENGINE_COMPARISON.md` and `DEVELOPMENT_REPORT.md`.
