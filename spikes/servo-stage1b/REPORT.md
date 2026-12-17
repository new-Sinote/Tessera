# Stage 1b Browser Shell Spike Report

Date: 2026-12-17 (test machine local time, UTC+04:00)
Scope: isolated crate `spikes/servo-stage1b/` only. `prototype/tessera-browser/`
was not touched, and no GPL code or MPL code was copied (Servo is used only as
an unmodified MPL-2.0 dependency; egui/egui_glow/winit are used as crates).
The only files changed outside the crate are the new ADR, the decisions index,
and the mistakes log under `docs/knowledge-base/`.

## Verdict

**Conditional go** for the approved architecture: an egui 0.38.1 chrome
composited with per-tab Servo 0.9.0 `OffscreenRenderingContext` pages inside one
`winit` 0.30.13 window (`WindowRenderingContext`). See
[ADR-0002](../../docs/knowledge-base/decisions/ADR-0002-EMBEDDING-AND-COMPOSITING.md).

Evidence supporting the verdict:

- Verification gate passes: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  and `cargo test` (37 passed) all exit 0.
- The 23-step OS-level interaction test passes **23/23 on both the debug and the
  release build**, ending with WM_CLOSE and exit code 0.
- 15-site HTTPS matrix: **14/15 reached `Complete`**, 1 timeout (`github.com`,
  only `HeadParsed` after 35 s), **0 crashes**, **15/15 clean exit code 0**.
- Idle test (release, 60 s idle then 15 s sample): **0.104 % of one CPU core**
  for the process, **0 frames during the idle window**, 5 frames total (all
  within the first 0.272 s), clean exit 0.

Conditions that keep this from being an unconditional go:

- **AccessKit is not wired** (Servo 0.9.0 uses `accesskit 0.24.1`, egui 0.38.1
  uses `accesskit 0.25.2`); there is no screen-reader accessibility yet.
- **Real IME and real 150 % Windows display scaling were not exercised** on this
  host (en-US layout with no IME installed; display at 100 %). Only the unit
  tests cover those code paths. Manual steps are below.
- **Servo embedder controls other than IME** (select/color/file pickers,
  dialogs, context menus, tooltips) are ignored, leaving Servo defaults.
- **Single-tab memory is high** in release snapshots: 209–481 MB working set /
  322–588 MB private bytes across the 15 sites.
- Public sites were tested for load, title, screenshot and clean exit only —
  not for clicking/typing inside each site. `youtube.com` rendered only its
  header/search shell with a blank body, and `github.com` did not finish loading.
- One of two identical idle runs showed an unexplained 198-frame burst
  (2.39 % of one core); the second run was clean. See the idle section.

## Versions and environment

| Item | Value |
| --- | --- |
| OS | Microsoft Windows 11 Pro, version 10.0.26300 (Build 26300) |
| CPU / RAM | 16 logical processors (RAM size not recorded for this run) |
| GPU | NVIDIA GeForce RTX 5070, driver 32.0.15.9649 |
| Display mode during tests | 2560x1440, 100 % scale |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)` |
| egui stack | `egui`, `egui_glow`, `egui-winit`, `epaint` 0.38.1 |
| GL / windowing | `glow 0.17.0`, `winit 0.30.13` (single versions; no duplicate winit/glow) |
| Servo | `servo 0.9.0`, `servo-embedder-traits 0.9.0` |
| Other direct deps | `euclid 0.22.14`, `url 2.5.9`, `rustls 0.23.49` (aws-lc-rs) |
| Known duplicate crates | `accesskit 0.24.1` (Servo) and `0.25.2` (egui); `vello_cpu 0.2.0` and `0.4.0` |

Toolchain and crate versions were taken from `rustc --version`, `cargo --version`,
`Cargo.lock`, and `cargo tree -d`/`cargo tree --prefix none`.

## What was built

- `src/main.rs`: `#![forbid(unsafe_code)]`; winit event loop, initial
  1200x800 physical window, Servo `WindowRenderingContext`, rustls provider
  selection, command-line URL/file handling, `Shell` ownership, shutdown flag
  shared with the Servo waker.
- `src/shell.rs`: browser shell inside one winit window:
  - egui top panel with tab strip / New Tab button, Back / Forward / Reload
    buttons, address bar, status bar with active viewport size, scale factor and
    effective focus, plus a New Tab page.
  - Per-tab `WebView` built with `WebViewBuilder::new(&servo, render_context)`
    where `render_context` is a Servo `OffscreenRenderingContext` sized to the
    egui content viewport in physical pixels; tabs keep their own page state.
  - Compositing: the active tab's offscreen surface is drawn on the egui
    background layer via `PaintCallback` using
    `info.viewport_in_pixels()` -> `blit_rect` -> `from_bottom_px` ->
    `render_to_parent(painter.gl(), rect_in_parent)`. Frame order per redraw:
    `make_current` -> `prepare_for_rendering` -> egui paint -> `present`;
    rendering contexts of closed tabs and `Shell` are dropped before the winit
    window.
  - Focus model: explicit `FocusOwner` (`Chrome` / `Page`); a page receives
    keyboard and IME only when no egui widget is focused (and window focus +
    page IME control are present); clicking/focusing the address bar clears
    page keyboard/IME; clicking the page surrenders egui focus and restores
    page focus.
  - Tab switching hides and unfocuses the old page, shows/resizes the new one,
    clears pointer/IME state; `Ctrl+T`, `Ctrl+W`, `Ctrl+L`, Back/Forward/Reload
    and address-bar navigation (auto-adds `https://` when no scheme is given).
  - Resize: skip 0x0, recompute content viewport in physical pixels from the
    egui content rect and scale factor; handle `ScaleFactorChanged`.
  - Input forwarding: egui consumes chrome input first; page pointer/wheel/key
    events are mapped from physical window pixels to Servo viewport
    coordinates; wheel lines are scaled to 76 px per line; IME `Preedit` /
    `Commit` / `Enabled` / `Disabled` are translated into balanced Servo
    composition Start/Update/End/Dismissed events; `window.set_ime_allowed` and
    `set_ime_cursor_area` follow egui focus or Servo `InputMethod` embedder
    controls.
  - `src/repaint.rs` `RepaintScheduler` + egui repaint callback: idle waits with
    `ControlFlow::Wait`/`WaitUntil`; Servo delegate callbacks request redraws
    only on activity.
  - Diagnostics gated by `STAGE1B_TRACE_FRAMES=1` (frame geometry, tab/focus/
    navigation events) on stderr.
- `src/delegate.rs`: Servo `WebViewDelegate` bridge (title, URL, load status,
  history, cursor, frame-ready, crash, close, `InputMethod` embedder control).
- Supporting modules with unit tests: `focus.rs`, `geometry.rs`, `address.rs`,
  `tabs.rs`, `input.rs`, `repaint.rs`.
- `test-page-stage1b.html`: local fixture with a click button, text input with
  focus state, scrollable content and title readout
  `stage1b clicks=N text=... scroll=N focused=...` for assertions.
- `scripts/stage1b-interact.ps1`: 23-step real-input harness (Win32
  `SendInput`/`mouse_event`/`keybd_event`, `MoveWindow`, screenshots, trace
  assertions, WM_CLOSE exit check).
- `scripts/stage1b-matrix.ps1`: sequential HTTPS site matrix harness.
- `scripts/stage1b-idle.ps1`: release idle CPU / memory / frame harness.

## Build and verification gate

Run from `spikes/servo-stage1b/` on the final source (after the shutdown-wake
fix; output captured 2026-12-17):

| Command | Result | Time |
| --- | --- | --- |
| `cargo fmt --check` | exit 0, no output | 0.2 s |
| `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings | 1.1 s (incremental) |
| `cargo test` | exit 0, **37 passed, 0 failed** | 0.9 s (incremental) |

Unit tests cover: address normalization/display helpers, focus ownership
handoff rules, viewport geometry at 100 %, 150 % and 125 % (rounding,
fractional offsets, 0x0 rejection), blit rect bottom-origin math, tab list
create/select/close behavior, mouse button/modifier/key mapping, wheel
line/pixel conversion, and IME composition start/update/end/dismiss
translation. Tests use `.unwrap()`/panic only in test assertions; runtime paths
return `Result`/`Option`.

Builds:

| Build | Command | Result | Notes |
| --- | --- | --- | --- |
| Debug | `cargo build` | exit 0 | `target/debug/servo-stage1b-gate.exe`, 209,013,760 bytes (199.33 MiB), used for the debug interaction run |
| Release (initial full) | `cargo build --release` | exit 0 | 18 min 58 s session-measured (the saved `build-release.log` was overwritten by the later incremental rebuild) |
| Release (incremental) | `cargo build --release` after shutdown-flag fix | exit 0 | 11.3 s wall, Cargo reports 11.11 s |
| Release binary | `target/release/servo-stage1b-gate.exe` | 121,070,080 bytes (115.46 MiB) | SHA-256 `8C7DE225E1672195AB1D0324D8560C989BD10648D26AB8062A6ADD458BCEE845` |

`build-release-status.txt` records `release_build_exit=0 elapsed=11.3s` for the
final incremental release rebuild. Earlier Stage 1b gate work (egui + Servo
first frame, commit `d19136b`) is recorded in `evidence/gate-results.json`.

## Interaction test (real OS input/output)

Command (from `spikes/servo-stage1b/`):

```
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\stage1b-interact.ps1 \
  -Exe (Resolve-Path target\release\servo-stage1b-gate.exe).Path \
  -EvidenceDir (Join-Path (Get-Location) 'evidence\interaction-release')
```

| Run | Exe | Result | Harness wall time | Evidence |
| --- | --- | --- | --- | --- |
| Debug | `target\debug\servo-stage1b-gate.exe` | **23/23 PASS**, exit 0 | 29.3 s | `evidence/interaction/` |
| Release | `target\release\servo-stage1b-gate.exe` | **23/23 PASS**, exit 0 | 26.3 s | `evidence/interaction-release/` |

Checks performed (identical in both runs; all passed):

1. Window brought to foreground and verified with `GetForegroundWindow`.
2. Local `test-page-stage1b.html` loaded: `clicks=0 text= scroll=0 focused=false`.
3. Page button click forwarded to Servo: `clicks=1`.
4. `Ctrl+L` focuses address bar and clears page keyboard: trace shows
   `focus effective=Chrome ... egui_focus=true`.
5. Page click surrenders address bar focus and focuses page input
   (`focused=true`); abandoned address-bar edit is discarded.
6. Typing `tessera` with real key events reaches the page input
   (`text=tessera`).
7. Mouse wheel scrolls page (`scroll=456`, 6 notches = 76 px each).
8. Mouse wheel scrolls back to top (`scroll=0`).
9. `MoveWindow` resize 1200x716 -> 940x620 outer client; viewport reported
   `940x536` physical pixels (chrome/focus preserved).
10. `Ctrl+T` creates second tab (`New Tab`).
11. Typed HTTPS URL `example.com` navigates active tab to
    `https://example.com/`; title `Example Domain`.
12. Clicking first tab restores its state:
    `stage1b clicks=1 text=tessera scroll=0 focused=true`.
13. Clicking second tab shows `Example Domain` (HTTPS still rendered).
14. `Ctrl+W` closes active tab; tab 1 becomes active with state preserved.
15. Address bar navigates existing tab to HTTPS Example Domain.
16. Back returns to the local test page (state preserved).
17. Forward returns to Example Domain.
18. Reload keeps Example Domain loaded.
19. WM_CLOSE exits cleanly within 15 s, exit code 0.
20. Trace assertion: focus handoff Chrome -> Page recorded.
21. Trace assertion: HTTPS address navigation recorded (2 `navigating-to` lines).
22. Trace assertion: two-tab create/switch/close recorded (created=1, switched=2,
    closed=1).
23. Trace assertion: frame lines logged with content geometry
    (8752 frames in the release interaction run).

Screenshots (release run, visually checked for the debug run and matching
content in release): `01-loaded.png`, `02-typed-page-input.png`,
`03-scrolled.png`, `04-resized.png`, `05-example-domain-tab2.png`,
`06-tab1-restored.png`, `07-after-close-tab2.png`, `08-after-back.png`,
`09-after-reload.png`. They show the custom chrome (tab strip, address bar,
status bar), `tessera` inside the page input, the scrolled page, the resized
viewport, two tabs with the first tab's state preserved, and the Example Domain
page rendered inside the content rect over HTTPS.

No `stage1b: failed to wake event loop` lines were logged in the release
interaction, idle, or matrix traces after the shutdown-flag fix.

## HTTPS site matrix

Method (`scripts/stage1b-matrix.ps1`, release exe): each site was loaded in a
fresh process with a 35 s timeout measured from launch until the stderr trace
showed a `Complete` (or `Stopped`) load status. The harness waited, brought the
window to the foreground, read the title, captured the client area, sampled
`Win32_Process` working set / private bytes for the process tree (the app plus
the `conhost.exe` created by redirected stdio = 2 processes), sent WM_CLOSE and
verified exit code 0. Tracing was enabled with `STAGE1B_TRACE_FRAMES=1`.
The original brief contained the placeholder `[list your 10-15 sites]`; the
replacement list of 15 sites below was chosen and documented in
`docs/knowledge-base/MISTAKES.md` (#13).

| # | Site | Result | Load status sequence | Detect s | WS / Private MB | Screenshot notes |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | https://example.com | Complete | HeadParsed, Complete | 0.02 | 209.27 / 326.95 | Simple page rendered |
| 2 | https://servo.org | Complete | HeadParsed, Complete | 1.03 | 368.25 / 537.79 | Page rendered |
| 3 | https://en.wikipedia.org/wiki/Web_browser | Complete | (HeadParsed, Complete) x3 | 0.41 | 356.21 / 472.86 | Article rendered; multiple load events |
| 4 | https://github.com | **Timeout (35 s)** | HeadParsed only | 35.16 | 480.93 / 558.63 | Header/nav rendered, body empty, "Loading..." + progress bar |
| 5 | https://news.ycombinator.com | Complete | HeadParsed, Complete | 2.05 | 223.76 / 321.98 | Feed rendered |
| 6 | https://www.rust-lang.org | Complete | HeadParsed, Complete | 1.85 | 242.45 / 363.57 | Page rendered |
| 7 | https://developer.mozilla.org | Complete | HeadParsed, Complete | 1.24 | 276.24 / 421.02 | Page rendered |
| 8 | https://duckduckgo.com | Complete | HeadParsed, Complete | 1.23 | 381.18 / 536.29 | Homepage rendered |
| 9 | https://www.wikipedia.org | Complete | HeadParsed, Complete | 0.83 | 249.99 / 375.16 | Portal rendered |
| 10 | https://www.google.com | Complete | HeadParsed, Complete | 0.62 | 286.00 / 391.41 | Search homepage rendered, geo-localized Arabic |
| 11 | https://www.youtube.com | Complete | HeadParsed, Complete | 1.23 | 460.31 / 587.20 | Header, search box and Sign in rendered; main body blank (no video feed) |
| 12 | https://www.reddit.com | Complete | HeadParsed, Complete, Started, HeadParsed, Complete | 0.21 | 422.84 / 540.95 | Feed rendered after redirect to anti-bot challenge URL (`/r/.../solution=...&js_challenge=1...`) |
| 13 | https://www.cloudflare.com | Complete | HeadParsed, Complete | 0.21 | 417.47 / 545.96 | Hero page rendered |
| 14 | https://www.microsoft.com | Complete, then trailing HeadParsed | HeadParsed, Complete, HeadParsed | 0.00 | 392.95 / 427.00 | Homepage rendered; a follow-up navigation was in progress at close |
| 15 | https://www.bing.com | Complete | HeadParsed, Complete, HeadParsed, Complete | 0.00 | 302.59 / 483.75 | Localized Arabic homepage with Image of the Day rendered |

Summary: **total=15, complete=14, timeout=1, stopped=0, crashed=0, clean_exit=15**.
"Detect s" is the harness's wall-clock detection time from launch to observing
`Complete` (coarse polling latency, not a page-load benchmark). Failures were
recorded honestly; no site substituted another engine. One site trace logged a
403 network error for a consent script (`wcp-consent.js` on microsoft.com),
which did not prevent rendering. Screenshots for all 15 sites are under
`evidence/matrix/<slug>/screenshot.png`; per-site `trace.log`/`stdout.log`
remain local-only (ignored `*.log`), with paths in `evidence/matrix/results.json`.

## Idle CPU, repaint and memory

Method (`scripts/stage1b-idle.ps1`, release exe, `https://example.com`): wait
until load status `Complete`, wait 60 s idle, then sample process CPU time and
memory over a 15 s window with no synthetic input, read title/memory, take a
screenshot, send WM_CLOSE and verify exit 0. Trace frame timestamps are
relative to process start.

| Run | CPU during 15 s sample | CPU % of one core | System-normalized % (16 CPUs) | Working set start -> end | Private start -> end | Threads | Frames total / last frame | Clean exit |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Run 2 (primary) | 0.0156 s over 15.02 s | **0.104 %** | 0.0065 % | 208.41 -> 208.42 MB | 323.89 -> 323.89 MB | 69 | **5 total**, last at t=0.272 s (0.068 s after load Complete); **0 in idle window** | yes, code 0 |
| Run 1 (anomaly) | 0.3594 s over 15.012 s | 2.3939 % | 0.1496 % | 208.77 -> 224.97 MB | 326.23 -> 311.37 MB | 69 | 203 total; 198-frame burst at t=64.494-64.812 s, then no frames | yes, code 0 |

Interpretation and honesty notes:

- Run 2 shows the intended behavior: egui/Servo draw 5 frames during startup
  (first 0.272 s), then the event loop stays asleep for the whole 60 s idle
  wait and 15 s sample (0 additional frames). `evidence/idle/results.json`,
  `trace.log`, and `idle.png` belong to run 2; run 1 is kept as
  `results-run1.json` / `trace-run1.log`.
- Run 1 had a single unexplained ~0.32 s burst of 198 frames starting ~64.5 s
  after process launch (about 4 s into the idle sample window), measured
  2.39 % of one core, then no frames for the rest of the run. The same harness
  was rerun unchanged and did not reproduce it; the cause was not identified
  (possible transient external/system event or one-off redraw request). The
  0.104 % run is treated as representative of a quiet idle session, but this
  single anomaly is recorded rather than hidden; see `MISTAKES.md` #18.
- Memory samples are single snapshots, not peaks or a benchmark. Only the app
  (and conhost from redirected stdio) appeared in the process tree; no separate
  Servo content process was spawned in this configuration.
- The idle screenshot (`evidence/idle/idle.png`) shows the loaded Example
  Domain page in the shell with the status bar reporting
  `1200x716 px @ 1.00x`.

## What worked

- Building and linking Servo 0.9.0 + egui 0.38.1/egui_glow 0.38.1 on
  winit 0.30.13 in one binary with a single `glow 0.17.0` and `winit 0.30.13`.
- Per-tab Servo offscreen rendering composited into egui at the correct
  position/size on both debug and release builds; Chrome and Page focus
  handoff, keyboard input, wheel scroll, resize and tab lifecycle all behaved
  deterministically under real OS input.
- HTTPS navigation on real sites (14/15 reached Complete), title updates, and
  clean WM_CLOSE exit with no wake-error spam after the shutdown-flag fix.
- Idle event loop sleeping with zero repaint frames in the clean run, 0.104 %
  of one core over 15 s.
- Feature-gated trace logging (`STAGE1B_TRACE_FRAMES=1`) gave machine-readable
  state for automation without debug-build-only behavior.

## What failed, and limitations

- **GitHub timed out** at the 35 s budget with only `HeadParsed` (header/nav
  visible, body not painted). Cause not investigated in Stage 1b (could be
  scripts/network/anti-bot or engine gaps); needs retest and diagnosis.
- **YouTube rendered only its shell** (header/search/sign-in, blank body).
- **Reddit** reached an anti-bot JS challenge URL before rendering; it worked
  in this run but indicates bot-detection friction.
- **Real IME input was not tested** — this Windows install has only the en-US
  keyboard layout (no IME enabled), and changing system language settings was
  out of scope. Composition translation and IME allow/area plumbing are
  covered only by unit tests and code review.
- **Real 150 % display scaling / mixed-DPI monitor moves were not tested** —
  the display ran at 100 % (2560x1440) and global display settings were not
  changed. Geometry math at 1.5 and 1.25 is unit-tested only.
- **AccessKit is unimplemented/deferred** (see below).
- **Servo embedder controls other than IME are ignored** (see below).
- **Public-site testing was load + title + screenshot + clean exit only**; no
  in-page interactions (login, video playback, search submission, scrolling,
  WebGL/canvas, PDF, audio, downloads, file upload, context menus) were tested.
- **No performance or latency benchmark** (frame pacing, scroll smoothness,
  input latency, resize under load) was measured; release build size is
  115.46 MiB, debug 199.33 MiB.
- Only one window, at most two tabs in the interaction test, no tab-crash or
  recovery UI assertion beyond delegate handling, no session restore, no
  history UI beyond Back/Forward, no reload error page, no find-in-page, no
  bookmarks, no downloads, no settings persistence.
- `winit` + egui + Servo share one process and one GL context in this design;
  sandboxing/process isolation is not addressed in Stage 1b.
- The interaction harness needs the window foreground and the cursor/person
  undisturbed; during an earlier interrupted run, manual typing into the test
  window was initially misread as an input bug (`MISTAKES.md` #17).
- Idle run 1 anomaly described above; root cause not established.
- The one-shot build/run environment did not benchmark the full release build
  again after the incremental fix; the final binary hash is recorded above.

## Open blocker: AccessKit / accessibility

egui 0.38.1 depends on `accesskit 0.25.2`, while Servo 0.9.0 depends on
`accesskit 0.24.1` (`cargo tree -d`). egui-winit's AccessKit integration is
not enabled in this crate, and the Servo web content accessibility tree is not
bridged into egui's AccessKit tree. Result: **no screen-reader accessibility
tree is exposed for either chrome or page content** in the Stage 1b prototype.
This is deferred as an explicit blocker; no accessibility claims should be
made for the product until an adapter/version-alignment design is implemented
and tested with a screen reader.

## Unsupported Servo embedder controls

`src/delegate.rs` handles only `EmbedderControl::InputMethod`. Other embedder
controls (select dropdowns, color pickers, file pickers, dialogs/alerts,
context menus, tooltips) are intentionally ignored in Stage 1b, leaving
Servo's default behavior in place. These behaviors were not tested on live
sites and must be implemented or explicitly designed before feature parity
claims. `hide_embedder_control` currently clears stored IME info for any
hidden control ID; this is safe for IME-only tracking but would need revisiting
when other controls are supported.

## Manual test steps (not automatable on this host)

Host state verified before writing this section: `HKCU\Control Panel\International\User Profile`
lists only `en-US`; `HKCU\Keyboard Layout\Preload` has only `00000409` (US);
display bounds are 2560x1440 at 100 %. Global system settings were not
changed by this spike.

### IME composition (untested — manual)

1. Enable an IME (e.g., Japanese Microsoft IME or Chinese Pinyin) in Windows
   Settings -> Time & language -> Language & region; switch with `Win+Space`.
2. Launch `target\release\servo-stage1b-gate.exe` (optionally set
   `STAGE1B_TRACE_FRAMES=1` in the environment to log focus/frames).
3. Click the address bar and type with the IME active: verify the candidate
   window appears near the address bar, preedit is underlined/visible in the
   bar, committing inserts the text, and Escape cancels composition.
4. Navigate to a page with a text field (e.g., the local
   `test-page-stage1b.html` input, or a site search box). Click the field and
   type with the IME: verify preedit and committed characters reach the page
   (the local test page title should update to `stage1b ... text=<committed>`),
   the candidate window is near the Servo IME cursor area, and commits are not
   duplicated.
5. While composing in the page, press `Ctrl+L` and click the page to switch
   focus back and forth: verify active composition is dismissed cleanly, page
   keyboard/IME stops when the address bar is focused, and resumes on the page.
6. Expected limitation to observe: candidate-window placement uses Servo's
   reported IME bounds mapped to window coordinates, not per-character caret
   metrics; note actual placement behavior.

### 150 % display scaling (untested — manual)

1. Settings -> System -> Display -> Scale -> 150 % (sign out/in or restart the
   app as Windows prompts).
2. Launch `target\release\servo-stage1b-gate.exe`. Confirm the status bar shows
   the content viewport in physical pixels and `@ 1.50x` (e.g., a 1200x800
   point window yields a larger physical viewport rather than a stretched one),
   chrome text/borders are crisp, and the page fills the content rect without
   clipping or offset at the top-left and bottom-right edges.
3. Click page controls and the address bar and type text: verify hit targets
   and pointer coordinates align. Scroll with the wheel and resize the window:
   verify the viewport updates in physical pixels and the page reflows.
4. If two monitors with different scaling are available, drag the window
   between them and repeat checks 2-3 (tests `ScaleFactorChanged` and ordering
   of resize/scale events).
5. Record any mismatch between status bar geometry, screenshot pixels and
   actual window client size.

### Embedder controls (untested — manual, after implementation)

Open a page with `<select>`, `<input type=color>`, `<input type=file>`,
`alert()`/`confirm()`, right-click context menu, and `title` tooltip; verify
each behavior and record which fall back to Servo defaults today.

## Files added or changed (all under `spikes/servo-stage1b/` unless noted)

- `src/main.rs` (modified since gate commit), `src/shell.rs`, `src/delegate.rs`,
  `src/focus.rs`, `src/geometry.rs`, `src/address.rs`, `src/tabs.rs`,
  `src/input.rs`, `src/repaint.rs`
- `test-page-stage1b.html`
- `scripts/stage1b-interact.ps1`, `scripts/stage1b-matrix.ps1`,
  `scripts/stage1b-idle.ps1`
- `evidence/interaction/` (screenshots, `interaction-results.json`; local-only
  logs), `evidence/interaction-release/`, `evidence/matrix/` (15 site
  screenshots + `results.json`; per-site local-only logs), `evidence/idle/`
  (`idle.png`, `results.json`, `results-run1.json`, `trace-run1.log`; local
  logs), `build-release-status.txt`, `REPORT.md`
- `docs/knowledge-base/decisions/ADR-0002-EMBEDDING-AND-COMPOSITING.md` (new),
  `docs/knowledge-base/decisions/README.md` (index updated),
  `docs/knowledge-base/MISTAKES.md` (new mistake log)
- Local-only/ignored: `target/` (debug and release binaries, ~1 GB+ build
  cache), root `*.log` files, and `.log` files inside `evidence/` (ignored by
  repo-level `*.log`).

## Mistakes log

See [docs/knowledge-base/MISTAKES.md](../../docs/knowledge-base/MISTAKES.md)
entries 1-18, added as mistakes were found and fixed (including the address-bar
edit leak, PowerShell JSON hang, null exit code, shutdown wake spam, user
interference misdiagnosis, and the idle-run anomaly).
