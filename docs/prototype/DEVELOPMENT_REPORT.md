# Tessera Phase 2 - Development Report

**Date:** 2026-12-17
**Crate:** `prototype/tessera-browser` (version 0.1.0)
**Final build:** `target/release/tessera-browser.exe`, built 2026-12-17 10:56:21 local time, copied byte-identically to [`bin/tessera-browser.exe`](bin/tessera-browser.exe)
**Status:** Phase 2 prototype complete and verified on Windows for the scope below. **Servo 0.9.0 is attached** and renders real web pages inside the Tessera shell. Known gaps are listed in [Limitations and known gaps](#8-limitations-and-known-gaps).

## 1. Summary

Tessera is a Windows desktop browser prototype written in Rust. The shell uses raw `winit` 0.30.13 with `egui` 0.38.1 / `egui_glow` 0.38.1 (OpenGL via `glow`) for its Pure Black chrome, and the same window and GL context host an embedded, unmodified **Servo 0.9.0** web engine for page content. Web addresses and search queries entered in the omnibox load in Servo; each tab renders to its own offscreen GL context and is composited into the content area below the egui chrome. Internal `tessera://` pages (New Tab, Settings, Engine status, legacy pending/placeholder pages) remain egui views.

The integration follows the Stage 1b architecture verified in `spikes/servo-stage1b` (winit + `egui_glow` + `WindowRenderingContext` + per-tab `OffscreenRenderingContext`, compositing through an egui `PaintCallback` that blits the offscreen texture with `render_to_parent`). `spikes/servo-stage1b` remains the evidence baseline for the 15-site compatibility matrix, idle CPU, release binary size/memory, and ADR-0002 ("conditional go"); this report records the integration into the product shell.

Phase 1's sourced knowledge base is preserved under [`docs/knowledge-base/`](../knowledge-base/README.md) (35 Markdown files including 16 research files, citations and evidence labels). Design rationale is in [`DESIGN_DIRECTION.md`](DESIGN_DIRECTION.md); the plan and its Servo-integration addendum are in [`DEVELOPMENT_PLAN.md`](DEVELOPMENT_PLAN.md).

**What is not in this build:** a general-purpose production browsing engine replacement, ad/tracker blocking enforcement, cookie policy enforcement, history/bookmark/download storage, tab session persistence, extension runtime, passwords, media codec packaging, installer/updater, or AI features. Settings for memory saver and privacy remain persisted policy choices only. No Chromium, WebView2, CEF, Gecko or WebKit is used as a substitute for Servo.

## 2. Verification commands and results (gate)

Run from `prototype/tessera-browser` with `rustc 1.100.1 (20ddd0178 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)` on Windows, after the last source edit and against the final binary:

| Command | Result |
|---|---|
| `cargo fmt --check` | Passed - exit code 0, no diff |
| `cargo clippy --offline --all-targets -- -D warnings` | Passed - exit code 0, no warnings |
| `cargo test --offline` | Passed - **53 passed; 0 failed; 0 ignored** |
| `cargo build --offline --release` | Finished in 21m 10s; produced `target/release/tessera-browser.exe` (119,641,088 bytes) |

Unit tests cover omnibox URL/search/internal-page classification, per-tab history back/forward and tab closing neighbours, tab/Space operations and cycling, engine-to-session URL/title/navigation reconciliation (canonical URL comparison avoids duplicate history entries), pending URL round-trip with Unicode and punctuation, settings defaults/validation/round-trip, corrupt-file fallback, legacy theme/accent key ignoring, Pure Black palette neutrality and text contrast, density metrics, plus Stage 1b-derived engine unit tests for viewport geometry (clamping/rounding), focus ownership, input translation, and delayed repaint scheduling.

No source code was changed after the release build was produced. Documentation edits do not affect the executable.

### Source scan for unsafe and panicking error handling

A scan of `src/**/*.rs` found **no `unsafe` blocks or functions** (the only occurrence of the word is a doc comment in `src/engine/mod.rs` stating none is written) and no runtime `.unwrap()` / `.expect()`. The 13 `.expect(...)`/`.unwrap()` calls found are all inside `#[cfg(test)]` test modules (`src/core/mod.rs`, `src/engine/geometry.rs`) on statically valid inputs; application paths return or propagate `Result`/`Option`. No test was deleted or weakened.

## 3. Delivered executable

| Property | Value |
|---|---|
| Path (source build) | `prototype/tessera-browser/target/release/tessera-browser.exe` |
| Path (delivered copy, local working tree) | `docs/prototype/bin/tessera-browser.exe` |
| Size | 119,641,088 bytes |
| Modified | 12/17/2026 10:56:21 AM |
| SHA-256 | `663EC0F3666D858E606AB811A84EF8B81CD5306972EAAC76FB1D1B4E985DF219` |

The delivered copy was compared with the source build by size, timestamp and SHA-256; both hashes match. Because the Servo-attached executable is 114.1 MiB (over GitHub's 100 MB per-file limit), `docs/prototype/bin/*.exe` is git-ignored: the binary is kept in the local working tree and is rebuilt byte-identically from the committed source with `cargo build --release` (no source changes after the build). The earlier 9 MB shell-only binary was removed from tracking in the same commit.

### Rebuild and run

```powershell
cd prototype\tessera-browser
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
.\target\release\tessera-browser.exe
```

Requires a Rust toolchain supporting `rust-version = "1.95"` (verified with 1.100.1) and Windows with working OpenGL for `glow`. The release profile uses `opt-level = 3`, thin LTO, one codegen unit and symbol stripping. Runtime network access is used only by Servo for web page requests.

## 4. Dependencies and licences

Versions were checked on 2026-12-17 and are pinned by `Cargo.lock`.

| Dependency | Version | Licence | Purpose |
|---|---|---|---|
| `winit` | 0.30.13 | Apache-2.0 | Native window, event loop, input, IME, clipboard/window integration |
| `egui` | 0.38.1 (`default_fonts`) | MIT OR Apache-2.0 | Immediate-mode UI chrome |
| `egui_glow` | 0.38.1 (`winit`, `clipboard`) | MIT OR Apache-2.0 | egui winit integration + OpenGL `glow` painter + clipboard for omnibox paste |
| `egui_extras` | 0.38.1 (`default-features = false`, `svg`) | MIT OR Apache-2.0 | Registers SVG loader for Lucide icons |
| `egui-lucide` | 0.2.10 | MIT AND ISC (Lucide ISC; Feather-derived icons MIT) | Monochrome Lucide SVG glyphs |
| `servo` | `=0.9.0` | MPL-2.0 | Embedded web rendering engine (linked unmodified) |
| `euclid` | 0.22 | MIT OR Apache-2.0 | Geometry types shared with Servo API |
| `url` | 2.5 | MIT OR Apache-2.0 | Parsed page/omnibox URLs |
| `rustls` | 0.23 (`default-features = false`, `aws_lc_rs`, `std`) | Apache-2.0 OR ISC OR MIT | TLS provider for Servo's network stack |
| `serde` | 1.0.230 (`derive`) | MIT OR Apache-2.0 | Settings serialization |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | Versioned JSON settings |
| `directories` | 6.0.0 | MIT OR Apache-2.0 | Per-user `%APPDATA%\Tessera` path |
| `time` | 0.3.55 (`local-offset`) | MIT OR Apache-2.0 | Local date on the New Tab page |
| Geist fonts | Regular, Medium, SemiBold, Geist Mono Regular from `vercel/geist-font` (bundled in `assets/fonts/`, not a crate) | SIL Open Font License 1.1 | Product typography, compiled in via `include_bytes!` |

`egui_glow`'s `clipboard` feature pulls `arboard` (already present in the offline registry and pulled transitively by egui integration); it is required for Ctrl+V clipboard paste into the omnibox. `egui-lucide` + `egui_extras` (`svg`) pull `resvg`/`usvg`/`tiny-skia` transitively. Servo brings its own dependency tree (including `surfman`, `servo`, networking, `rustls`/`aws-lc-rs`, etc.) which dominates release binary size and build time. No `unsafe` is written in this crate.

## 5. Implemented scope (final Servo-attached Pure Black build)

### Shell visual system

- **Palette:** `Palette::pure_black()` in `src/theme.rs`: `bg #000000`, `surface #090909`, `elevated #101010`, `hover #171717`, `border #1C1C1C`, `border_strong #2E2E2E`, `text_primary #EEEEEE`, `text_secondary #858585`, `text_disabled #484848`, `selection #2A2A2A`. All tokens neutral (R = G = B), unit-tested. No accent hues, gradients, glows, coloured shadows, blobs, cards or badges.
- **Type:** bundled Geist 400/500/600 + Geist Mono; egui defaults only as glyph fallback; no Windows system fonts, no Inter/SF Pro, no italics, no 700+ weights.
- **Icons:** Lucide only, 18 px at 1.6 px stroke for interface icons (16 px tab/window glyphs, 13 px tab close, 11 px tab mosaic); monochrome from discrete tokens.
- **Motion:** egui `animation_time = 0.16 s`; `0.0` when Reduce motion is on.
- **Density:** Comfortable (title/tab bar 46 px, toolbar 42 px, sidebar 236 px, tabs 30 px, sidebar rows 34 px) and Compact (38 / 36 / 212 / 26 / 28 px).
- **Window:** undecorated, resizable; default 1440x920, minimum 1040x680; custom minimize/maximize-restore/close buttons.

### Chrome and navigation

- **Merged title + tab bar:** 16 px monotone 2x2 mosaic + lowercase `tessera` wordmark (click returns to New Tab), tabs of the active Space, `+` new-tab button, `+N` overflow count, drag region, three flush window buttons.
- **Tabs:** active tab elevated with primary Medium title and always-visible close X; inactive tabs secondary with hover close X; tabs shrink down to 40 px. Tab glyph is a Lucide page icon for web/internal pages and the mosaic for New Tab. Selecting a tab shows that tab's Servo view or internal page; the active tab owns its own Servo `WebView` + offscreen GL context.
- **Sidebar:** Spaces (Studio, Research, Personal) with tab counts; Library placeholders (Bookmarks, History, Downloads); engine row "Servo 0.9.0 attached" opens Settings -> Engine; local profile opens About with Settings/Extensions icon buttons; collapsible via toolbar toggle or `Ctrl+B`.
- **Toolbar:** sidebar toggle, Back, Forward, Reload, omnibox. Back/Forward follow the active tab's session history (internal and web entries); Reload reloads the active Servo view.
- **Omnibox:** flat `surface`, 10 px radius, hover/focus hairline, 34/30 px tall. Click or `Ctrl+L` selects all; `Enter` submits - internal `tessera://` pages open as egui views, web URLs/bare domains open real URLs in Servo, search queries load a planned DuckDuckGo search URL in Servo; `Esc` restores the active tab URL. `Ctrl+V` paste works via the clipboard feature.
- **Real web content:** Servo 0.9.0 loads addresses in the active tab's `WebView`; page title, URL (including redirects) and navigation events are reported back to the session model for tab title, omnibox and history. Per-tab forward/back stacks stay in the shell so Back/Forward also cross between internal pages and loaded Servo pages.
- **Routing/input:** pointer move/click, wheel, keyboard, text/IME input and cursor icon are routed to the active page when it occupies the content area and has focus; clicking the omnibox returns keyboard focus to chrome; clicking the page returns focus to the page. Internal pages receive only egui input.

### Internal pages

- **New tab:** centred date eyebrow, 48 px search field, three Space links (open that Space with a new tab), honesty footer "Servo 0.9.0 attached - early preview, some sites may not render" and "Engine details" link to `tessera://engine`.
- **Engine status (`tessera://engine`):** "Servo 0.9.0 is attached"; status rows (Engine, Target release 0.9.0, Web rendering Available, Compositing Offscreen GL per tab, Network access Web pages via Servo, Engine substitution None), "What works" bullets, "Current limits" bullets (only `InputMethod` embedder control, no screen-reader page tree due to AccessKit version mismatch, memory saver/blocking/extensions/downloads not wired, some sites may not render fully), buttons "Open engine settings" and "Back to new tab".
- **Settings (`tessera://settings`):** six sections (Appearance, Performance, Privacy & security, Extensions, Engine, About) with honest copy updated to "Servo 0.9.0 attached"; Engine section notes the active backend, target release, web rendering available, network access web pages only, no engine substitution, and current limits. Persisted policy toggles remain settings-only.
- **Legacy pending page / library placeholders:** only reachable for old `tessera://engine-pending` links; explain Servo is now attached. Library placeholders still state nothing is stored/downloaded.

### Engine integration architecture

- `src/main.rs` owns the winit event loop, the `Rc<Window>`, `WindowRenderingContext` (from `servo::window_rendering_context`) and `EguiGlow`; it translates `WindowEvent`s into egui events and engine input/IME/modifier/tab updates; `RedrawRequested` runs `egui.run`, propagates focus/cursor, paints, then presents. A shutdown `AtomicBool` suppresses teardown wake errors; `Runtime::drop` sets it, makes the context current, calls `engine.shutdown()`, then destroys egui. Window close requests exit via `event_loop.exit()` / a `take_close_requested` flag.
- `src/engine/mod.rs` owns the `servo::Servo` instance, per-tab `EngineTab` (`WebView` + `OffscreenRenderingContext`), a `WebViewDelegate` implementation (load/url/title/navigation/closed events), URL sync between shell session and engine, focus ownership (chrome vs page, including IME state), input/cursor translation, and the egui `PaintCallback` that makes the tab's offscreen context current, blits it (`blit_rect`), and composites it with `render_to_parent` into the content rect. The active tab's view is drawn only in web-rendering state; internal pages leave the content area to egui. The engine reconcile step runs before painting so UI navigation commands take effect in the same frame.
- `src/engine/{delegate,focus,geometry,input,repaint}.rs` hold the delegate bridge, focus/keyboard state, viewport geometry math, input event translation, and delayed repaint scheduling; `repaint::DelayedRepaint` handles Servo's delayed wakeups deterministically.
- `src/core/mod.rs` adds `shell_url_for_target` and `sync_active_tab_from_engine`, which records real navigations/redirects without duplicating history and guards against stale engine sync overwriting a newly submitted shell URL.
- `src/ui/content.rs` dispatches internal pages to egui and paints the active web page via the engine's paint callback; the content area avoids a `CentralPanel` that previously consumed pointer events over the page region (pointer clicks/wheel were being swallowed by egui hit-testing; fixed by drawing in the root available rect with an explicit scope).
- Rendering engine wording across sidebar, new-tab footer, settings, engine page and About reflects the attached Servo; no hidden engine substitute exists.

### Settings persistence

- **File:** `%APPDATA%\Tessera\settings.json` (on this machine `C:\Users\Me\AppData\Roaming\Tessera\settings.json`), schema version 2, pretty-printed, atomic write via temp file + rename.
- **Fields/behaviour:** unchanged from the earlier Phase 2 shell: density, reduce motion, memory saver policy, never-sleep-pinned, four privacy policy toggles; defaults on missing file; warnings on unreadable/invalid file; legacy `appearance.theme`/`appearance.accent` ignored; immediate save with inline status; reset to defaults.

## 6. Screenshot evidence and visual audit

14 final PNG screenshots are saved in [`screenshots/`](screenshots/), captured from the release build during the scripted Windows run below. Every image was opened and inspected. No visual FAIL items remain on the final screenshots.

| # | File | Shows |
|---|---|---|
| 1 | `01-newtab.png` | Comfortable New Tab with attributed Servo footer, full chrome |
| 2 | `02-local-loaded.png` | Local test page loaded in Servo via omnibox paste |
| 3 | `03-button-clicked.png` | Page button click forwarded to Servo (`clicks=1` in page title/tab) |
| 4 | `04-omnibox-typing.png` | Typing in omnibox does not leak into the page |
| 5 | `05-page-typed.png` | Page input focused by click, typed text reaches page (`text=tessera`) |
| 6 | `06-scrolled.png` | Mouse wheel scrolls page (`scroll=228`) and updates tab title |
| 7 | `07-back-newtab.png` | Alt+Left returns to internal New Tab |
| 8 | `08-typed-omnibox-newtab.png` | `Ctrl+T` new tab with focused omnibox |
| 9 | `09-example-domain.png` | Real `https://example.com` rendered by Servo with multilingual text |
| 10 | `10-tab-switch-back.png` | `Ctrl+Shift+Tab` tab cycling back to the local page |
| 11 | `11-engine-page.png` | `tessera://engine` status page reporting Servo 0.9.0 attached |
| 12 | `12-settings.png` | Settings Appearance page with density, Reduce motion, reset/save status |
| 13 | `13-sidebar-toggled.png` | Sidebar collapsed, content expands (paste navigation to example.com) |
| 14 | `14-maximized.png` | Custom maximize button, 2560x1392 client maximized window |

Earlier shell iterations exposed and fixed a black-on-black Primary button label, a missing em-dash glyph, colliding tab/`+` coordinates, and the superseded accent/gradient design; those fixes remain in the final build.

## 7. Interaction verification (release build, scripted Windows UI automation)

All checks were run against the 10:56:21 release build (`RESULT pass=21 fail=0`, script exit 0, empty stderr log, no leftover `tessera-browser` process) using PowerShell pointer/keyboard automation, window-title inspection, screen capture and process exit-code checks. No test-only hooks exist in the shipping binary.

Verified checks:

- startup window titled `New Tab - Tessera` at 1440x920;
- local `http://127.0.0.1:8765/test-page-stage1b.html` loaded via omnibox paste and rendered by Servo;
- clicking the page button forwarded to Servo (`clicks=1`);
- typing in the omnibox did not reach page content;
- clicking the page input focused it in Servo (`focused=true`);
- keyboard input reached the page input (`text=tessera`);
- mouse wheel scrolled the page and updated the reported scroll position;
- `Ctrl+R` reloaded the page and reset page counters;
- `Alt+Left` navigated back to internal New Tab; `Alt+Right` returned forward to the page;
- `Ctrl+T` opened a new New Tab with focused omnibox;
- real `https://example.com` loaded in a new tab (`Example Domain - Tessera`) and rendered;
- `Ctrl+Shift+Tab` cycled to the previous tab (`Settings`), then after one more cycle back to the local test-page tab;
- `tessera://engine` internal page opened (`Servo Engine - Tessera`);
- `tessera://settings` opened Settings (`Settings - Tessera`);
- pasted navigation to `example.com` loaded it in the active tab;
- custom maximize button resized the window to `-8,-8,2576,1408`;
- custom restore button returned it to `560,260,1440,920`;
- custom close button exited the app with code 0 and no leftover process.

Earlier isolated runs also verified the full shell interactions (all six settings sections, density switch, reset, tooltips, drag, double-click maximize, minimize, library placeholders, engine row, sidebar toggle) against the pre-integration shell; settings and UI layout code paths were not removed by the Servo integration, though those individual shell edge cases were not all re-run in the final 21-step automation.

### Known automation/timing notes

- The omnibox paste test requires the `clipboard` feature (present in the final build).
- Windows `keybd_event` for Alt+Arrow requires the extended-key flag; the harness sends scan-code `0x0001`/`0x0003` for arrows. This was a harness issue, not an app defect.

## 8. Limitations and known gaps

- **Servo is pre-1.0 (0.9.0).** Its Stage 1b 15-site matrix was 14/15 Complete with 0 crashes; some sites may render incompletely, time out or show blank content. The release binary is large (about 120 MB) and release builds take ~21 minutes on this machine.
- **Embedder controls:** only the `InputMethod` embedder control is handled. Native selects, context menus, dialogs, file pickers and similar browser-initiated controls are not implemented.
- **Screen readers:** egui uses AccessKit 0.25.x while Servo 0.9.0 uses AccessKit 0.24.1, so page content is not exposed to the egui/Windows accessibility tree; no Narrator test was run. Full Tab focus rings for custom-painted shell controls remain unimplemented/untested.
- **IME and high-DPI:** real Chinese/Japanese IME composition and 150% display scaling were not re-tested on this host for the integrated build; Stage 1b recorded them as unresolved on the host.
- **Policy-only settings:** memory saver, pinned-tab sleeping, ad/tracker blocking, third-party cookie blocking, HTTPS-first and fingerprinting toggles are persisted preferences only with no runtime effect. Extensions, downloads, history/bookmark storage, session persistence and password manager are not implemented.
- **Media:** GStreamer/media packaging and codecs were not integrated or tested; DRM/WebRTC remain unresolved upstream.
- **Window:** undecorated window uses ViewportCommand-based minimize/maximize/close and drag regions; custom edge-resize hit-testing was not automated in the final script. High-DPI scaling, multi-monitor drag, snap layouts and Windows forced-colors/high contrast were not tested.
- **Environment:** verified only on this Windows x64 machine with a working OpenGL context. One surfman startup notice about missing NVIDIA/AMD GPU selection symbols is printed to stdout; rendering works.
- **No network controls:** the shell itself performs no telemetry or background network requests; Servo performs web page requests only when pages are loaded. No proxy, certificate or content-blocking integration exists.

## 9. Repository, cleanup and shutdown record

- **Knowledge base:** 35 Markdown files under `docs/knowledge-base/` (16 research) with citations and evidence labels intact.
- **Documentation reconciled:** `DESIGN_DIRECTION.md`, `DEVELOPMENT_PLAN.md` (Servo integration addendum), `DEVELOPMENT_REPORT.md` (this file), `docs/knowledge-base/MISTAKES.md` (integration mistake entries).
- **Process cleanup:** the final release prototype instance was closed by the scripted custom Close button (exit code 0); `Get-Process tessera-browser` returned nothing afterwards. No test processes remain.
- **Publication:** workspace committed and pushed to the public GitHub repository [`new-sinote/continue`](https://github.com/new-sinote/continue). Build artifacts under `target/` are excluded by `.gitignore`; the 119.6 MB executable exceeds GitHub's 100 MB file limit, so it is kept in the local working tree at `docs/prototype/bin/tessera-browser.exe` and excluded from git (`docs/prototype/bin/*.exe`), with full rebuild instructions in section 3.
- **Follow-up work (explicit later user request):** add CEF and WebView2 comparison backends to the Tessera shell, benchmark idle/load RAM and CPU, compare performance versus compatibility against Servo, choose an engine on that evidence, and document all results. Servo remains available and is not silently replaced.
