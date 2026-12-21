# Tessera Phase 2 - Development Report

**Date:** 2026-12-18 (CEF pivot; original Servo build 2026-12-17 — see addendum note in §1)
**Crate:** `prototype/tessera-browser` (version 0.1.0)
**Final build:** `target/release/tessera-browser.exe`, built 2026-12-18 20:20:02 local time, copied byte-identically to [`bin/tessera-browser.exe`](https://github.com/new-Sinote/continue) (bundle rebuilt locally) with the CEF runtime files beside it
**Status:** Phase 2 prototype complete and verified on Windows for the scope below. **CEF 158.1.1 is attached** and renders real web pages inside the Tessera shell. Known gaps are listed in [Limitations and known gaps](#8-limitations-and-known-gaps).

## 1. Summary

Tessera is a Windows desktop browser prototype written in Rust. The shell uses raw `winit` 0.30.13 with `egui` 0.38.1 / `egui_glow` 0.38.1 over a glutin-created OpenGL context (`src/gl_context.rs`) for its Pure Black chrome. Web pages are rendered by an embedded, unmodified **CEF 158.1.1 (Chromium Embedded Framework 158.0.7)**: each web tab owns a windowed native child HWND inside the content area below the egui chrome. Web addresses and search queries entered in the omnibox load in CEF. Internal `tessera://` pages (New Tab, Settings, Engine status, legacy pending/placeholder pages) remain egui views.

**CEF pivot (2026-12-18):** at the user's direction, everything Servo was removed from this crate — the Servo backend, its dependencies (`servo`, `euclid`, `rustls`), the untested WebView2 backend under comparison, the `spikes/` Servo studies (~21.2 GB of build artifacts), and the downloaded Servo crates from the local cargo registry. CEF is now the only engine; `--engine` accepts only `cef`/`chromium` or omission. The earlier RAM/CPU engine-comparison benchmarks were **not** run — CEF was chosen by direct instruction, not measured results (see [`ENGINE_COMPARISON.md`](ENGINE_COMPARISON.md)). Sections below describe the current CEF build; the 2026-12-17 Servo build remains in git history (`65fa5ff`).

Phase 1's sourced knowledge base is preserved under [`docs/knowledge-base/`](../knowledge-base/README.md) (35 Markdown files including 16 research files, citations and evidence labels). Design rationale is in ``DESIGN_DIRECTION.md`` (removed 2026-12-21; see git history); the plan and its Servo-integration addendum are in [`DEVELOPMENT_PLAN.md`](DEVELOPMENT_PLAN.md).

**What is not in this build:** a general-purpose production browsing engine replacement, ad/tracker blocking enforcement, cookie policy enforcement, history/bookmark/download storage, tab session persistence, extension runtime, passwords, media codec packaging, installer/updater, or AI features. Settings for memory saver and privacy remain persisted policy choices only. No WebView2, Gecko or WebKit is used; CEF is the linked engine, chosen explicitly by the user on 2026-12-18 (see [`ENGINE_COMPARISON.md`](ENGINE_COMPARISON.md)).

## 2. Verification commands and results (gate)

Run from `prototype/tessera-browser` with `rustc 1.100.1 (20ddd0178 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)` on Windows, after the last source edit and against the final binary:

| Command | Result |
|---|---|
| `cargo fmt --check` | Passed - exit code 0, no diff |
| `cargo clippy --offline --all-targets -- -D warnings` | Passed - exit code 0, no warnings |
| `cargo test --offline` | Passed - **46 passed; 0 failed; 0 ignored** |
| `cargo build --offline --release` | Finished in 2m 50s (first CEF-only release build); produced `target/release/tessera-browser.exe` (8,837,632 bytes) plus CEF runtime files beside it |

Unit tests cover omnibox URL/search/internal-page classification, per-tab history back/forward and tab closing neighbours, tab/Space operations and cycling, engine-to-session URL/title/navigation reconciliation (canonical URL comparison avoids duplicate history entries), pending URL round-trip with Unicode and punctuation, settings defaults/validation/round-trip, corrupt-file fallback, legacy theme/accent key ignoring, Pure Black palette neutrality and text contrast, density metrics, plus engine unit tests for viewport geometry (clamping/rounding), focus ownership, CEF-only engine selection, URL comparison, internal-page detection, shell shortcut mapping, and delayed repaint scheduling.

No source code was changed after the release build was produced. Documentation edits do not affect the executable.

### Source scan for unsafe and panicking error handling

A scan of `src/**/*.rs` found `unsafe` confined to two modules with `#![allow(unsafe_code)]`: `src/engine/cef.rs` (CEF FFI glue, child-HWND Win32 calls wrapped in small safe helpers) and `src/gl_context.rs` (glutin context/surface creation). Every `unsafe` block carries a `// SAFETY:` comment stating why its invariants hold. No runtime `.unwrap()` / `.expect()` exists outside the glutin config-picker closure (whose API cannot return an error for the always-matching shell template) and `#[cfg(test)]` test modules on statically valid inputs; application paths return or propagate `Result`/`Option`. No test was deleted or weakened to pass (two fixture expectations were corrected for the CEF/example.com rename: shortened-title length and a distinct second sync domain).

## 3. Delivered executable

| Property | Value |
|---|---|
| Path (source build) | `prototype/tessera-browser/target/release/tessera-browser.exe` |
| Path (delivered copy, local working tree) | `docs/prototype/bin/tessera-browser.exe` |
| Size | 8,837,632 bytes (exe only; CEF runtime files beside it total ~443 MB locally) |
| Modified | 12/18/2026 8:20:02 PM |
| SHA-256 | `FCED0F94B648C029A6833E27DC4E6C13C0E6090585F58FEC59B58C4BCFA7D8D4` |

The delivered copy was compared with the source build by size, timestamp and SHA-256; both hashes match. The exe is not standalone: CEF runtime files (`libcef.dll`, `chrome_elf.dll`, `resources.pak`, `icudtl.dat`, `v8_context_snapshot.bin`, `d3dcompiler_47.dll`, `dxcompiler.dll`, `vulkan-1.dll`, `vk_swiftshader*`, `chrome_100/200_percent.pak`, `locales/`) must sit beside it. `cargo build --release` places them in `target/release/` automatically; for the `docs/prototype/bin/` copy they were copied alongside locally. All of `docs/prototype/bin/` artifacts (exe, DLLs, paks, locales) are git-ignored build artifacts rebuilt from committed source with `cargo build --release`.

### Rebuild and run

```powershell
cd prototype\tessera-browser
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
.\target\release\tessera-browser.exe
```

Requires a Rust toolchain supporting `rust-version = "1.95"` (verified with 1.100.1), Windows with working OpenGL for `glow`, and the Visual Studio 2022 Build Tools MSVC environment (`vcvars64.bat`) loaded in the shell: the `cef-dll-sys` build compiles CEF's C++ wrapper with CMake (project-local `.cargo/config.toml` + `cmake/msvc_dynamic_runtime.cmake` force the dynamic `/MD` CRT so the wrapper matches the Rust binary). The release profile uses `opt-level = 3`, thin LTO, one codegen unit and symbol stripping. Runtime network access is used only by CEF for web page requests. Build offline with `--offline` once crates are cached; CEF helper processes are the same exe re-invoked with `--type=...` and must stay beside the runtime DLLs.

## 4. Dependencies and licences

Versions were checked on 2026-12-18 and are pinned by `Cargo.lock`.

| Dependency | Version | Licence | Purpose |
|---|---|---|---|
| `winit` | 0.30.13 | Apache-2.0 | Native window, event loop, input, IME, clipboard/window integration |
| `egui` | 0.38.1 (`default_fonts`) | MIT OR Apache-2.0 | Immediate-mode UI chrome |
| `egui_glow` | 0.38.1 (`winit`, `clipboard`) | MIT OR Apache-2.0 | egui winit integration + OpenGL `glow` painter + clipboard for omnibox paste |
| `egui_extras` | 0.38.1 (`default-features = false`, `svg`) | MIT OR Apache-2.0 | Registers SVG loader for Lucide icons |
| `egui-lucide` | 0.2.10 | MIT AND ISC (Lucide ISC; Feather-derived icons MIT) | Monochrome Lucide SVG glyphs |
| `cef` | `=158.1.1` (CEF 158.0.7) | BSD-3-Clause (CEF/Chromium terms apply to runtime) | Embedded Chromium web rendering engine (windowed child HWNDs, separate helper processes) |
| `glow` | 0.17 | MIT OR Apache-2.0 | OpenGL bindings used by egui_glow and the shell GL context |
| `glutin` | 0.32 | MIT OR Apache-2.0 | Native OpenGL context/window surface creation for the egui shell |
| `glutin-winit` | 0.5 | MIT OR Apache-2.0 | Glutin display/window helpers for winit |
| `windows-sys` | 0.61 | MIT OR Apache-2.0 | Win32 child-HWND/focus calls for the CEF backend |
| `url` | 2.5 | MIT OR Apache-2.0 | Parsed page/omnibox URLs |
| `serde` | 1.0.230 (`derive`) | MIT OR Apache-2.0 | Settings serialization |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | Versioned JSON settings |
| `directories` | 6.0.0 | MIT OR Apache-2.0 | Per-user `%APPDATA%\Tessera` path |
| `time` | 0.3.55 (`local-offset`) | MIT OR Apache-2.0 | Local date on the New Tab page |
| Geist fonts | Regular, Medium, SemiBold, Geist Mono Regular from `vercel/geist-font` (bundled in `assets/fonts/`, not a crate) | SIL Open Font License 1.1 | Product typography, compiled in via `include_bytes!` |

`egui_glow`'s `clipboard` feature pulls `arboard`; it is required for Ctrl+V clipboard paste into the omnibox. `egui-lucide` + `egui_extras` (`svg`) pull `resvg`/`usvg`/`tiny-skia` transitively. The `cef` crate's `cef-dll-sys` build script downloads/extracts the CEF binary distribution (~300 MB `libcef.dll` plus helper files) into `target/` and builds a small C++ wrapper with CMake (dynamic CRT via project-local toolchain file). Removed in the 2026-12-18 pivot: `servo` (+ its whole tree incl. `euclid`, `rustls`/`aws-lc-rs`), `wry`, `webview2-com`, `windows`, `windows-core` — the downloaded Servo crates were also purged from the local cargo registry and `cargo build --offline` re-verified afterward.

## 5. Implemented scope (final CEF-attached Pure Black build)

### Shell visual system

- **Palette:** `Palette::pure_black()` in `src/theme.rs`: `bg #000000`, `surface #090909`, `elevated #101010`, `hover #171717`, `border #1C1C1C`, `border_strong #2E2E2E`, `text_primary #EEEEEE`, `text_secondary #858585`, `text_disabled #484848`, `selection #2A2A2A`. All tokens neutral (R = G = B), unit-tested. No accent hues, gradients, glows, coloured shadows, blobs, cards or badges.
- **Type:** bundled Geist 400/500/600 + Geist Mono; egui defaults only as glyph fallback; no Windows system fonts, no Inter/SF Pro, no italics, no 700+ weights.
- **Icons:** Lucide only, 18 px at 1.6 px stroke for interface icons (16 px tab/window glyphs, 13 px tab close, 11 px tab mosaic); monochrome from discrete tokens.
- **Motion:** egui `animation_time = 0.16 s`; `0.0` when Reduce motion is on.
- **Density:** Comfortable (title/tab bar 46 px, toolbar 42 px, sidebar 236 px, tabs 30 px, sidebar rows 34 px) and Compact (38 / 36 / 212 / 26 / 28 px).
- **Window:** undecorated, resizable; default 1440x920, minimum 1040x680; custom minimize/maximize-restore/close buttons.

### Chrome and navigation

- **Merged title + tab bar:** 16 px monotone 2x2 mosaic + lowercase `tessera` wordmark (click returns to New Tab), tabs of the active Space, `+` new-tab button, `+N` overflow count, drag region, three flush window buttons.
- **Tabs:** active tab elevated with primary Medium title and always-visible close X; inactive tabs secondary with hover close X; tabs shrink down to 40 px. Tab glyph is a Lucide page icon for web/internal pages and the mosaic for New Tab. Selecting a tab shows that tab's CEF child window or internal page; the active web tab owns its own CEF browser.
- **Sidebar:** Spaces (Studio, Research, Personal) with tab counts; Library placeholders (Bookmarks, History, Downloads); engine row "CEF 158.1.1 attached" opens Settings -> Engine; local profile opens About with Settings/Extensions icon buttons; collapsible via toolbar toggle or `Ctrl+B`.
- **Toolbar:** sidebar toggle, Back, Forward, Reload, omnibox. Back/Forward follow the active tab's session history (internal and web entries); Reload reloads the active CEF page.
- **Omnibox:** flat `surface`, 10 px radius, hover/focus hairline, 34/30 px tall. Click or `Ctrl+L` selects all; `Enter` submits - internal `tessera://` pages open as egui views, web URLs/bare domains open real URLs in CEF, search queries load a planned DuckDuckGo search URL in CEF; `Esc` restores the active tab URL. `Ctrl+V` paste works via the clipboard feature.
- **Real web content:** CEF 158.1.1 loads addresses in the active tab's child window; page title, URL (including redirects) and navigation events are reported back to the session model for tab title, omnibox and history. Per-tab forward/back stacks stay in the shell so Back/Forward also cross between internal pages and loaded CEF pages.
- **Routing/input:** pointer, wheel and keyboard input reach the page through the native child window itself; shell shortcuts pressed while the page has focus (Ctrl+L/T/W/R/B, Ctrl+Tab, Alt+Left/Right, F5) are forwarded by CEF's keyboard handler to the shell; clicking the omnibox returns keyboard focus to chrome; clicking the page returns focus to the page. Internal pages receive only egui input.

### Internal pages

- **New tab:** centred date eyebrow, 48 px search field, three Space links (open that Space with a new tab), honesty footer "CEF 158.1.1 attached — early preview; pages use a native child window" and "Engine details" link to `tessera://engine`.
- **Engine status (`tessera://engine`):** "CEF 158.1.1 is attached"; status rows (Engine, Engine version 158.1.1, Web rendering Available, Compositing Native child HWND, Network access Web pages via CEF, Engine substitution None), "What works" bullets, "Current limits" bullets (sandbox disabled, native overlays owned by the CEF child window, no screen-reader page tree due to AccessKit version mismatch, memory saver/blocking/extensions/downloads not wired), buttons "Open engine settings" and "Back to new tab".
- **Settings (`tessera://settings`):** six sections (Appearance, Performance, Privacy & security, Extensions, Engine, About) with honest copy updated to "CEF 158.1.1 attached"; Engine section notes the active backend, engine version, web rendering available, network access web pages only, no engine substitution, and current limits. Persisted policy toggles remain settings-only.
- **Legacy pending page / library placeholders:** only reachable for old `tessera://engine-pending` links; explain CEF is now attached. Library placeholders still state nothing is stored/downloaded.

### Engine integration architecture

- `src/main.rs` owns the winit event loop, the `Rc<Window>` created with its glutin GL context (`src/gl_context.rs`: WGL/EGL context + window surface + `glow` handle for `EguiGlow`), and `EguiGlow`; it translates `WindowEvent`s into egui events and engine wake/shortcut notifications; `RedrawRequested` runs `egui.run`, propagates focus/cursor, paints, then swaps GL buffers (resizing the GL surface on `Resized`). A shutdown `AtomicBool` suppresses teardown wake errors; `Runtime::drop` sets it, makes the GL context current, destroys egui, then calls `engine.shutdown()`. Window close requests exit via `event_loop.exit()` / a `take_close_requested` flag.
- `src/engine/mod.rs` is a CEF-only facade: it owns `--engine` validation (cef only), the `UiWaker` event-loop proxy (wakes + forwarded shell shortcuts), `ActiveViewState`/`same_url`, and forwards reconcile/sync/reload/paint/focus calls to `src/engine/cef.rs`. `cef.rs` owns per-tab CEF browsers as native child HWNDs: CEF runs on its own UI thread (`multi_threaded_message_loop=1`) with renderer/GPU helper processes, so browser wrapper objects stay on that thread behind `post_task` calls and a mutex-guarded shared state; life-span/load/focus/keyboard handlers report URL/title/focus back through the waker, and geometry/visibility/focus is applied to each child HWND on the CEF UI thread. The active tab's child window is shown over the egui content rect (`SW_SHOWNOACTIVATE`); internal pages leave the content area to egui and their CEF browser is kept alive hidden. The engine reconcile step runs before painting so UI navigation commands take effect in the same frame. CEF 148+ API pinning (`preflight()` in every process, before any CEF API) and `--disable-gpu` are applied at startup; details in [`ENGINE_COMPARISON.md`](ENGINE_COMPARISON.md).
- `src/engine/{cef,focus,geometry,repaint}.rs` hold the CEF backend, focus/keyboard state, viewport geometry math, and delayed repaint scheduling.
- `src/core/mod.rs` adds `shell_url_for_target` and `sync_active_tab_from_engine`, which records real navigations/redirects without duplicating history and guards against stale engine sync overwriting a newly submitted shell URL.
- `src/ui/content.rs` dispatches internal pages to egui and paints the active web page's content rect black behind the CEF child window; the content area avoids a `CentralPanel` that previously consumed pointer events over the page region (pointer clicks/wheel were being swallowed by egui hit-testing; fixed by drawing in the root available rect with an explicit scope).
- Rendering engine wording across sidebar, new-tab footer, settings, engine page and About reflects the attached CEF; no other engine is linked.

### Settings persistence

- **File:** `%APPDATA%\Tessera\settings.json` (on this machine `C:\Users\Me\AppData\Roaming\Tessera\settings.json`), schema version 2, pretty-printed, atomic write via temp file + rename.
- **Fields/behaviour:** unchanged from the earlier Phase 2 shell: density, reduce motion, memory saver policy, never-sleep-pinned, four privacy policy toggles; defaults on missing file; warnings on unreadable/invalid file; legacy `appearance.theme`/`appearance.accent` ignored; immediate save with inline status; reset to defaults.

## 6. Screenshot evidence and visual audit

14 final PNG screenshots are saved in [`screenshots/`](screenshots/), captured from the CEF release build during the scripted Windows run below (release2 run, 2026-12-18). Every image was opened and inspected. No visual FAIL items remain on the final screenshots.

| # | File | Shows |
|---|---|---|
| 1 | `01-newtab.png` | Comfortable New Tab with attributed CEF footer, full chrome |
| 2 | `02-local-loaded.png` | Local test page loaded in CEF via omnibox paste |
| 3 | `03-button-clicked.png` | Page button click forwarded to CEF (`clicks=1` in page title/tab) |
| 4 | `04-omnibox-typing.png` | Typing in omnibox does not leak into the page |
| 5 | `05-page-typed.png` | Page input focused by click, typed text reaches page (`text=tessera`) |
| 6 | `06-scrolled.png` | Mouse wheel scrolls page (`scroll=300`) and updates tab title |
| 7 | `07-back-newtab.png` | Alt+Left returns to internal New Tab |
| 8 | `08-typed-omnibox-newtab.png` | `Ctrl+T` new tab with focused omnibox |
| 9 | `09-example-domain.png` | Real `https://example.com` rendered by CEF with multilingual text |
| 10 | `10-tab-switch-back.png` | `Ctrl+Shift+Tab` tab cycling back to the local page |
| 11 | `11-engine-page.png` | `tessera://engine` status page reporting CEF 158.1.1 attached |
| 12 | `12-settings.png` | Settings Appearance page with density, Reduce motion, reset/save status |
| 13 | `13-sidebar-toggled.png` | Sidebar collapsed, content expands (paste navigation to example.com) |
| 14 | `14-maximized.png` | Custom maximize button, 2560x1392 client maximized window |

Earlier shell iterations exposed and fixed a black-on-black Primary button label, a missing em-dash glyph, colliding tab/`+` coordinates, and the superseded accent/gradient design; those fixes remain in the final build.

## 7. Interaction verification (release build, scripted Windows UI automation)

All checks were run against the final CEF release build (`RESULT engine=cef pass=21 fail=0`, script exit 0, empty stderr log, no leftover `tessera-browser` process) using PowerShell pointer/keyboard automation, window-title inspection, screen capture and process exit-code checks. No test-only hooks exist in the shipping binary. The same rewritten harness also passes 21/21 against the debug build. (The original generic harness existed only in `%TEMP%` and was lost when Temp cleared on 2026-12-18; it was rewritten for the CEF-only runs. The local test page fixture now lives in the repo at `prototype/tessera-browser/tests/fixtures/test-page-stage1b.html`, served by the harness on loopback port 8765.)

Verified checks:

- startup window titled `New Tab - Tessera` at 1440x920;
- local `http://127.0.0.1:8765/test-page-stage1b.html` loaded via omnibox paste and rendered by CEF;
- clicking the page button forwarded to CEF (`clicks=1`);
- typing in the omnibox did not reach page content;
- clicking the page input focused it in CEF (`focused=true`);
- keyboard input reached the page input (`text=tessera`);
- mouse wheel scrolled the page and updated the reported scroll position;
- `Ctrl+R` reloaded the page and reset page counters;
- `Alt+Left` navigated back to internal New Tab; `Alt+Right` returned forward to the page;
- `Ctrl+T` opened a new New Tab with focused omnibox;
- real `https://example.com` loaded in a new tab (`Example Domain - Tessera`) and rendered;
- `Ctrl+Shift+Tab` cycled to the previous tab (`Settings`), then after one more cycle back to the local test-page tab;
- `tessera://engine` internal page opened (`CEF Engine - Tessera`);
- `tessera://settings` opened Settings (`Settings - Tessera`);
- pasted navigation to `example.com` loaded it in the active tab;
- custom maximize button resized the window to `-8,-8,2576,1408`;
- custom restore button returned it to `560,260,1440,920`;
- custom close button exited the app with code 0 and no leftover process.

Earlier isolated runs also verified the full shell interactions (all six settings sections, density switch, reset, tooltips, drag, double-click maximize, minimize, library placeholders, engine row, sidebar toggle) against the pre-integration shell; settings and UI layout code paths were not removed by the CEF migration, though those individual shell edge cases were not all re-run in the final 21-step automation.

### Known automation/timing notes

- The omnibox paste test requires the `clipboard` feature (present in the final build).
- Windows `keybd_event` for Alt+Arrow requires the extended-key flag; the harness sends scan-code `0x0001`/`0x0003` for arrows. This was a harness issue, not an app defect.

## 8. Limitations and known gaps

- **CEF prototype limits:** the Windows sandbox is disabled (`no_sandbox=1`; no sandbox bootstrap configured — do not ship as-is), and `--disable-gpu` is appended because the CEF GPU helper crashed (`0x80000003`) before first frame in this test environment, forcing software compositing here (hardware GPU paths untested). The exe is small (8.8 MB) but needs the ~443 MB CEF runtime files beside it.
- **Native child HWNDs:** page content is a real native window, so egui overlays/tooltips/menus cannot be drawn over it, and shell-level native selects, context menus, dialogs and file pickers are not implemented. A CEF browser closed mid-run (tab close) stays alive hidden until app exit.
- **Screen readers:** page content is not exposed to the egui/Windows accessibility tree (AccessKit version mismatch); no Narrator test was run. Full Tab focus rings for custom-painted shell controls remain unimplemented/untested.
- **IME and high-DPI:** real IME composition and 150% display scaling were not re-tested on this host for the CEF build.
- **Policy-only settings:** memory saver, pinned-tab sleeping, ad/tracker blocking, third-party cookie blocking, HTTPS-first and fingerprinting toggles are persisted preferences only with no runtime effect. Extensions, downloads, history/bookmark storage, session persistence and password manager are not implemented.
- **Media:** codec packaging was not integrated or tested for this build.
- **Window:** undecorated window uses ViewportCommand-based minimize/maximize/close and drag regions; custom edge-resize hit-testing was not automated in the final script. High-DPI scaling, multi-monitor drag, snap layouts and Windows forced-colors/high contrast were not tested.
- **Environment:** verified only on this Windows x64 machine with a working OpenGL context for the egui shell.
- **No network controls:** the shell itself performs no telemetry or background network requests; CEF performs web page requests only when pages are loaded. No proxy, certificate or content-blocking integration exists.
- **Benchmarks not measured:** the planned Servo/CEF/WebView2 RAM/CPU comparison was superseded by the user's CEF direction on 2026-12-18 and was not run; no performance numbers are claimed (see [`ENGINE_COMPARISON.md`](ENGINE_COMPARISON.md)).

## 9. Repository, cleanup and shutdown record

- **Knowledge base:** 35 Markdown files under `docs/knowledge-base/` (16 research) with citations and evidence labels intact.
- **Documentation reconciled:** `DESIGN_DIRECTION.md`, `DEVELOPMENT_PLAN.md` (Servo integration addendum), `DEVELOPMENT_REPORT.md` (this file), `docs/knowledge-base/MISTAKES.md` (integration mistake entries).
- **Process cleanup:** the final CEF release prototype instance was closed by the scripted custom Close button (exit code 0, clean `cef::shutdown()` path, empty stderr); `Get-Process tessera-browser` returned nothing afterwards. No test processes remain.
- **Publication:** workspace committed and pushed to the public GitHub repository [`new-sinote/continue`](https://github.com/new-sinote/continue). Build artifacts under `target/` and `docs/prototype/bin/` (exe + CEF runtime DLLs/paks/locales) are excluded by `.gitignore` (`libcef.dll` alone is ~302 MB, over GitHub's 100 MB file limit); rebuild with `cargo build --release` (section 3) and copy `target/release/` runtime files beside the exe.
- **Cleanup (2026-12-18):** `spikes/` deleted (~21.2 GB Servo build artifacts + 90.8 MB mozjs download; test-page fixture preserved under `prototype/tessera-browser/tests/fixtures/`); 58 downloaded Servo crate sources/cache files purged from the local cargo registry, offline build re-verified. Historical Servo research stays in `docs/knowledge-base/` and git history.
- **Superseded follow-up:** the earlier request to add CEF/WebView2 comparison backends, benchmark RAM/CPU across Servo/CEF/WebView2, and choose on that evidence was superseded on 2026-12-18 by the direct instruction to remove Servo entirely and change to CEF. That migration is done and verified above; benchmarks remain not measured (see [`ENGINE_COMPARISON.md`](ENGINE_COMPARISON.md)).
