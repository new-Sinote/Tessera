# Engine Comparison / Decision Record — Tessera CEF Migration

Status: **record, not verified benchmark.** Evidence labels: `[verified]`
observed in this repo/test env, `[config]` set in code, `[TODO]` not measured.

## Decision

On 2026-12-18 the user directed: remove everything Servo, change the browser
to CEF. The prototype previously shipped Servo 0.9.0 (committed `65fa5ff`)
`[verified]`. This supersedes the earlier "never silently substitute
Chromium/WebView2/CEF for Servo" rule in `PHASE_2_PROTOTYPE.md` by explicit
user direction.

## What was removed — Servo removal `[verified]`

- Servo backend and WebView2 backend (wry 0.58.2, untested) removed in the
  migration.
- `rustls` provider install removed (was only for Servo networking).
- Servo's `WindowRenderingContext` replaced by a new glutin-based `WindowGl`
  (`glutin 0.32`, `glow 0.17`, `glutin-winit 0.5`) in `src/gl_context.rs`.
- Deps removed: `euclid`, `windows`, `windows-core`, `wry`, `webview2-com`.
- `--engine` now accepts only `cef`/`chromium` or omission; `servo`/`webview2`
  give explicit removal errors.

## CEF configuration `[config]`

- Crate: `cef 158.1.1` (CEF 158.0.7).
- One windowed native child HWND per tab.
- `multi_threaded_message_loop=1`.
- `no_sandbox=1` — prototype limitation (see below).
- `--disable-gpu` appended in `on_before_command_line_processing` because the
  CEF GPU helper crashed (`0x80000003`) before first frame in the test
  environment.
- CEF 148+ requires `pin_api_version()` (api_hash `CEF_API_VERSION_LAST`)
  before any CEF API, including in `--type=` helper subprocesses;
  `main.rs` calls `engine::cef::preflight()` first.
- Child windows shown with `SW_SHOWNOACTIVATE` (`SW_SHOW` stole focus and
  spammed `ApplyWindowTask`).
- Chromium preserves scroll across `reload()`; fixed with
  `reset_scroll_on_load` + JS `scrollTo(0,0)` on `on_load_end` for the main
  frame.
- winit reports the parent unfocused when a CEF child holds OS focus; fixed
  by treating parent-is-foreground (`GetForegroundWindow == parent`) as
  focused.
- A CEF browser is kept alive (hidden) when switching a tab to an internal
  `tessera://` page; previously dropping/closing it is what appeared to hang
  the harness at Shot 07.
- Page-initiated navigations (link clicks) are pulled into the session by
  sync; reconcile only navigates back when the *session* URL itself changed
  (`last_session_url` tracking + `should_navigate_to_session`). Before this,
  every link click bounced back to the original page within ~0.5s.
- Clean shutdown sequence `[verified]`: `do_close` returns 1 (app owns
  teardown); shutdown waits for `do_close` to fire for every closing tab,
  then destroys the top-level winit parent window (`DestroyWindow`), which
  destroys the CEF child windows and drives `on_before_close`; only then is
  `cef::shutdown()` called from the main thread. Mid-run tab closes hide the
  child HWND in `CloseTabTask` and destroy it in `do_close` (gated off during
  app shutdown, where parent destruction owns teardown); a closed tab's page
  no longer stays painted over the shell.

## Known prototype limits

- **Sandbox off** (`no_sandbox=1`): prototype-only; renderer sandboxing is
  not in effect. Do not ship as-is.
- **`--disable-gpu`**: forces software compositing. Workaround for the GPU
  helper crash in the test environment, not a performance claim; GPU paths
  may behave differently elsewhere.
- **Native child HWND overlay**: page content is a real native child window,
  not egui-drawn. Z-order/focus/overlay behaviour is constrained by that
  (e.g. focus handling above, `SW_SHOWNOACTIVATE`).
- **Accessibility**: no AccessKit page screen-reader tree for CEF content;
  shell accessibility does not cover page content.

## E2E status `[verified]`

Rewritten generic harness against the CEF-only build: **21/21 pass** on both
debug (2026-12-18 new3 run) and release (release2 run), including custom
close button exiting with code 0 and no leftover process, with empty app
stderr. The earlier 19/21 shutdown hang is **resolved** by the
`do_close` + parent-destroy sequence above. A last-resort fallback remains:
if browsers still have not closed after 5 s, the process logs and exits
without `cef::shutdown()` rather than wedging (not taken in the verified
runs).

## Benchmarks — NOT measured `[TODO]`

RAM/CPU comparison of engines was planned but **not done**. No numbers exist
in this repo for this migration; do not fabricate any.

Planned method (TODO):

- Measure the full process tree (main + CEF subprocesses): working set and
  private bytes per process, summed per engine configuration.
- CPU: idle (no input, steady state) and under scripted load (same page set /
  scripted navigations across engines), as % of one core and total.
- Repeat runs and report variance; single anomalous samples are not results.
