# Mistake Log

Running record of mistakes made while building the Tessera Stage 1b browser
prototype. Every new mistake gets an entry here when it is found and fixed.
Entries record what happened, how it was caught, and the correction.

## 2026-12-17 — Stage 1b shell implementation

1. **Wrong `Weak` type in the delegate bridge.**
   - What: `src/delegate.rs` imported `std::sync::Weak` while the shell uses
     `Rc<Shell>` (`std::rc::Weak`).
   - Caught by: `cargo check --all-targets` (E0308).
   - Fix: switched to `std::rc::{Rc, Weak}`.

2. **Integer literals passed to `f32` parameters in a geometry test.**
   - What: `ViewportGeometry::from_points(0.0, 88.0, 100, 50, 1.0)` used
     unsuffixed integers in the new clamped-point test.
   - Caught by: `cargo check --all-targets` (E0308).
   - Fix: changed to `100.0, 50.0`.

3. **Trait-object coercion done through `Rc::clone(&offscreen)`.**
   - What: trying to coerce `Rc<OffscreenRenderingContext>` to
     `Rc<dyn RenderingContext>` inside `Rc::clone(&offscreen)` failed because
     the expected type fixed `Rc::clone`'s receiver type.
   - Caught by: `cargo check --all-targets` (E0308).
   - Fix: clone the concrete `Rc` into an explicitly typed binding first:
     `let render_context: Rc<dyn RenderingContext> = offscreen.clone();`.

4. **Read `status_text` from the wrong struct in the UI closure.**
   - What: `snapshot.status_text` was referenced inside `paint`; `status_text`
     lives on `snapshot.active` (`ActiveSnapshot`).
   - Caught by: `cargo check --all-targets` (E0609).
   - Fix: use `snapshot.active.as_ref().and_then(|active| active.status_text.clone())`.

5. **Passed `Url` by value to a `&Url` parameter, then over-corrected with `&`.**
   - What: `Shell::new(..., page_url.clone())` expected `&Url`; after switching
     to `&page_url` while `page_url` was already a `&Url` parameter, clippy
     flagged a needless borrow.
   - Caught by: `cargo check` (E0308) and `cargo clippy` (needless_borrow).
   - Fix: pass `page_url` directly in `App::start`.

6. **Borrow of a `RefCell` temporary kept alive across a tuple expression.**
   - What: returning `(tab.webview.clone(), tab.url_text.borrow().clone())`
     from a block while `tabs` was a local `Ref` made the borrow outlive the
     `RefCell` guard scope (E0597).
   - Caught by: `cargo check --all-targets`.
   - Fix: bind `webview` and `url_text` to locals before returning the tuple.

7. **Used deprecated `egui::Id::new`.** 
   - What: `address_bar_id()` used `Id::new(ADDRESS_BAR_SALT)`, which is
     deprecated in egui 0.38.1 and would fail under `-D warnings`.
   - Caught by: compiler deprecation warning.
   - Fix: use `Id::unique(ADDRESS_BAR_SALT)`.

8. **Left dead helper methods that would trip `-D warnings`.**
   - What: `FocusState::window_focused()` was unused; `FocusState::owner()` and
     `ViewportGeometry::size()` were only used in tests, removing them would
     lose public API/tests without reason.
   - Caught by: `cargo check --all-targets` dead_code warnings.
   - Fix: used `owner()` in the status bar focus display and
     `viewport.size()` in the viewport status label; `window_focused()` was
     later restored when the trace log needed it.

9. **Unnecessary `mut` binding for `egui` in `Shell::new`.**
   - What: `mut egui: EguiGlow` was never mutated directly.
   - Caught by: compiler `unused_mut` warning.
   - Fix: removed `mut`.

10. **Clippy `single_match` in the embedder-control delegate.**
    - What: matched `EmbedderControl::InputMethod` with a catch-all `_ => {}`.
    - Caught by: `cargo clippy --all-targets -- -D warnings`.
    - Fix: rewrote as `if let` with the unsupported-control note kept above it.

11. **Clippy `wrong_self_convention` on `ViewportGeometry` conversion methods.**
    - What: `to_page_point(&self, ...)` and `to_page_point_clamped(&self, ...)`
      on a `Copy` struct should take `self` by value.
    - Caught by: `cargo clippy --all-targets -- -D warnings`.
    - Fix: changed both receiver parameters to `self`.

12. **Address bar kept abandoned edits after focus returned to the page.**
    - What: typed text in the address bar followed by a click on the page left
      the edited address visible because `synced_url_text` still matched the
      unchanged page URL.
    - Caught by: designing the focus-handoff automation scenario; fixed before
      running the harness.
    - Fix: added `reset_address_to_active()` and call it when a page click
      takes focus back from the address bar.

13. **Earlier process slip: used a placeholder site list instead of the real
    Stage 1b list.**
    - What: the Stage 1b spec had `[list your 10-15 sites]`; a concrete
      representative 15-site list was chosen and documented instead of leaving
      the placeholder. Recorded here because the task initially carried the
      placeholder unmodified before the decision was made.
    - Fix: documented the chosen 15 sites (`example.com`, `servo.org`,
      `en.wikipedia.org`, `github.com`, `news.ycombinator.com`,
      `rust-lang.org`, `developer.mozilla.org`, `duckduckgo.com`,
      `wikipedia.org`, `google.com`, `youtube.com`, `reddit.com`,
      `cloudflare.com`, `microsoft.com`, `bing.com`) and require honest
      per-site results. Any untested or failed site is reported as such.

14. **Interaction harness appeared hung for over an hour after the test finished.**
    - What: `stage1b-interact.ps1` embedded the full ~430 KB stderr trace in
      the results object and passed it to `ConvertTo-Json`. Windows PowerShell
      5.1 spent over an hour burning one CPU core serializing that large
      multi-line string, never writing `interaction-results.json`.
    - Caught by: the user noticing the background shell had run for 1h06m and
      a standalone timing test that also failed to finish within 30 seconds.
    - Fix: keep `stderr-trace.log` and `stdout.log` as file references in the
      JSON (`trace_log`, `stdout_log`) instead of embedding their full text.
      The same hang recurred in `stage1b-idle.ps1` when it embedded raw
      `stdout.log` text; switched that result to `stdout_path` as well.

15. **Clean-exit check reported a false failure with a null exit code.**
    - What: `Start-Process -PassThru` with redirected stdout/stderr leaves
      `Process.ExitCode` null in Windows PowerShell 5.1 after `WaitForExit`,
      so the harness printed `process exited with code ` and marked exit 0 as
      `clean=false`.
    - Caught by: the first clean interaction run (all 17 UI steps passed, only
      the exit check failed).
    - Fix: access `$proc.Handle` immediately after `Start-Process` in the
      interaction, matrix, and idle harnesses so the process handle (and its
      exit code) is retained. Verified with `cmd /c exit 7`.

16. **Servo's shutdown wakes logged `stage1b: failed to wake event loop`.**
    - What: Servo worker threads called the event-loop waker while tabs were
      being destroyed after winit stopped accepting proxy events, producing
      up to 11 scary-looking error lines on every clean exit.
    - Caught by: `stderr-trace.log` from the smoke and interaction runs.
    - Fix: `Waker` now shares an `AtomicBool` shutdown flag with `Shell`;
      `Shell::drop` sets it before tearing down tabs, and the waker suppresses
      the error when shutdown is in progress.

17. **Misdiagnosed user interference as an input bug.**
    - What: during an interrupted test run the window title showed extra
      clicks and text `ahahahah...`; this was the user typing and clicking in
      the live test window, not corrupted key forwarding.
    - Caught by: the user explaining they had typed into the window.
    - Lesson: when a trace shows odd input, first check whether the window
      was touched by anyone else; keep manual interaction out of automated
      runs.

18. **Idle CPU/repaint test was nearly reported from one anomalous run.**
    - What: the first run of `stage1b-idle.ps1` measured 2.39 % of one CPU
      core during the 15 s idle sample because trace timestamps showed a
      one-off 198-frame burst at t=64.494-64.812 s; a single sample would have
      looked like continuous idle repainting or hidden a real bug.
    - Caught by: bucketing frame timestamps from `trace-run1.log` instead of
      trusting the aggregate CPU number.
    - Fix: reran the identical harness unchanged; the second run measured
      0.104 % of one core with 5 startup frames total (last at t=0.272 s) and
      0 frames during the 60 s idle wait and 15 s sample. Both runs are kept
      (`results-run1.json`/`trace-run1.log` and `results.json`/`trace.log`)
      and the anomaly is documented in `spikes/servo-stage1b/REPORT.md`.
      Lesson: repeat idle measurements and inspect frame timestamps.

## 2026-12-17 - Servo 0.9.0 integration into Tessera

19. **`Rc<EngineDelegate>` would not coerce at `WebViewBuilder::delegate`.** The generic parameter fixed the concrete type, so passing the `Rc<EngineDelegate>` failed to coerce to `Rc<dyn WebViewDelegate>`. Fixed by binding `let delegate: Rc<dyn servo::WebViewDelegate> = Rc::clone(&self.delegate);` before the call.

20. **egui `CursorIcon` vs winit `CursorIcon`.** Servo's embedder API and winit 0.30 use different cursor enums; passing one directly failed to compile. Added `translate_egui_cursor` mapping in `engine/mod.rs` and always restore the chrome cursor after leaving a hovered page.

21. **Missing `RenderingContext` trait import.** Calling `make_current`/`glow_gl_api`/`prepare_for_rendering`/`present` in `main.rs` failed until `servo::RenderingContext` was imported.

22. **Page click did not apply until the next frame / pointer events over the page were swallowed by egui.** Two issues: (a) the UI painted web content before reconciling engine state, so the first frame after an omnibox submit could show stale content; fixed by calling `reconcile_engine()` before the active-URL check in `content_ui`. (b) The content area used `egui::CentralPanel`, whose frame allocation made egui hit-test the whole content rect and report pointer presses as consumed (`consumed=true` in the log), so clicks and wheel events never reached Servo. Fixed by drawing the content background in the root `ui.available_rect_before_wrap()` and using a scoped `UiBuilder` with an explicit clip rect, keeping the root rect unallocated and page clicks `consumed=false`.

23. **End-of-frame URL sync overwrote a just-submitted shell URL.** Servo reports the previous URL/title until the new navigation commits; syncing blindly could replace the omnibox/tab URL the user just submitted. Added pending/expected/last-seen tracking in `Engine::sync_active_view` and canonical URL comparison in `Session::sync_active_tab_from_engine` so redirects/navigations are recorded once and stale syncs are ignored.

24. **Omnibox `Ctrl+V` paste failed without egui's clipboard feature.** `egui_glow` needs the `clipboard` feature (pulls `arboard`) for clipboard integration; without it paste did not reach the omnibox. Enabled `clipboard` on `egui_glow`.

25. **Temporary debug `eprintln!` instrumentation left in the engine.** A `dbg mouse` / `dbg key` trace was added to diagnose the swallowed-click bug and had to be removed before the final gate. Lesson: keep diagnostic logging behind a local patch and grep for `dbg`/`eprintln` before committing.

26. **`App::Running(Box<Runtime>)` and copied Stage 1b module dead code.** Clippy `large_enum_variant` required boxing the runtime; copied focus/geometry helpers that were test-only triggered `dead_code`, fixed with `#[cfg(test)]` gating or removal rather than allowing warnings.

27. **Windows `keybd_event` Alt+Arrow needs the extended-key flag.** Harness sent arrow keys with the non-extended scan code; the app received them as Numpad4/Numpad6, so Alt+Left/Right appeared not to navigate. Fixed the automation to use `KEYEVENTF_EXTENDEDKEY` (flags `0x0001`/`0x0003`), not the app.

28. **Mouse clicks flaky in the full automation run due to cursor-move events without `WaitForInputIdle`-style pauses.** Earlier one-click probe worked while the long run failed when the cursor was moved directly to the target in one hop. The automation now nudges the cursor nearby, pauses, then moves to the target before pressing; the app-side swallowed-click fix (entry 22) was still the real bug for egui consumption.

29. **Stage 1b docs/exe/screenshots must be refreshed, not assumed.** The pre-Servo `docs/prototype` report described "Servo not attached" and old screenshots; after integration the report, plan addendum, screenshots, delivered exe and SHA-256 were all updated from the verified release run.

## 2026-12-18 — Servo removal, CEF migration (cef 158.1.1 / CEF 158.0.7)

30. **CEF API used before pinning the API version.** CEF 148+ requires `pin_api_version()` (`CEF_API_VERSION_LAST`) before any CEF API, including in `--type=` helper subprocesses.
    - Fix: `main.rs` calls `engine::cef::preflight()` first, before any CEF API.

31. **CEF GPU helper crashed (`0x80000003`) before first frame.** The GPU process died in the test environment, so no frame ever appeared.
    - Fix: append `--disable-gpu` in `on_before_command_line_processing`. Caveat: software compositing — a workaround for this environment, not a performance claim.

32. **`SW_SHOW` on CEF child windows caused a focus loop.** Showing the native child HWND stole focus and spammed `ApplyWindowTask`.
    - Fix: show children with `SW_SHOWNOACTIVATE`.

33. **Chromium preserved scroll across `reload()`.** Unlike the previous engine, reload kept the old scroll position, so reloaded tabs did not return to the top.
    - Fix: `reset_scroll_on_load` flag, plus JS `scrollTo(0,0)` on `on_load_end` for the main frame only.

34. **Parent reported unfocused while the page had focus.** winit saw the parent window as unfocused whenever a CEF child HWND held OS focus, so shell focus state was wrong during normal page interaction.
    - Fix: treat parent-is-foreground (`GetForegroundWindow == parent`) as focused.

35. **Switching a tab to an internal `tessera://` page dropped its CEF browser and appeared to hang the harness at Shot 07.** Closing/dropping the browser on the tab-switch path wedged the run at that shot.
    - Fix: keep the CEF browser alive (hidden) when switching to an internal page instead of dropping it.

36. **Shutdown hang — OPEN, not fixed.** CEF debug E2E (generic harness): 19/21 pass; FAIL custom close button exits app (process did not exit within 20 s), FAIL no leftover process (8). Under active diagnosis — do not claim fixed.

37. **Shutdown hang resolved (supersedes 36).** Root cause: no `do_close` override, so CEF's default `0` made it send `WM_CLOSE` to the top-level winit parent and wait for that window to be destroyed — which never happens while the main thread blocks in `Runtime::drop` waiting for `on_before_close`. Calling `cef::shutdown()` with live browsers then wedged permanently. Destroying the CEF child HWND synchronously inside `do_close` also wedged CEF's UI thread (cross-thread synchronous notifications blocked on the sleeping main thread), and posting `WM_CLOSE` to the child just re-entered `do_close` in a loop.
    - Fix: `do_close` returns `1` (app owns teardown) and increments a counter; `CefEngine::shutdown` waits for `do_close` to fire for every closing tab, then `DestroyWindow(parent_hwnd)` on the winit/main thread, waits for `OPEN_BROWSERS == 0` (`on_before_close` fired for all), and only then calls `cef::shutdown()` from the main thread. `egui.destroy()` now runs before engine shutdown so the GL painter is gone before its HWND is destroyed. A 5 s timeout fallback logs and `process::exit(0)`s without CEF shutdown as a last resort (not taken in verified runs).
    - Verified: rewritten harness 21/21 on debug and release builds, clean exit code 0, no leftover processes, empty stderr.

38. **Every page-initiated link click bounced back to the original page (~0.5s).** Symptom (user-reported, then confirmed by a 912-frame video analysis of their own recording): clicking Sign in on YouTube/Roblox, links on example.com/GitHub — any same-tab anchor navigation — flashed the destination (white pane, sometimes the full Google sign-in form for ~0.15s) then returned to the starting page. Omnibox-typed navigations worked fine. Root cause in `CefEngine::reconcile`: it navigated whenever the session URL matched neither `expected_url` nor CEF's `current_url`. On a link click CEF's `current_url` moves first while the session still holds the old URL, and reconcile runs *before* sync each frame — so reconcile misread a page-initiated navigation as shell-initiated and posted a `NavigateTask` back to the old session URL.
    - Fix: track `last_session_url` per tab and decide via the pure helper `should_navigate_to_session` — only navigate when the *session* URL changed since the previous reconcile (omnibox/back/forward) and CEF isn't already there or already loading it. Page-initiated navigations are left for `sync_active_view` to pull into the session. Covered by 6 new unit tests (page-initiated / shell-initiated / already-there / pending / no-baseline / redirect).
    - Verified live on the fixed build: GitHub repo `prototype/tessera-browser` folder click, `src` folder click, and `src/main.rs` file click all navigate and stay; YouTube Sign in stays on the Google form; Roblox Sign in stays on `roblox.com/login`. No popup windows observed in any test (window enumeration + 912-frame video), so the popup hypothesis was ruled out. Harness 20/21 with the only failure being the leftover-process count while the user's own pre-existing instance was running.

39. **Closed tab's page stayed painted over the new tab (orphaned CEF child HWND).** After closing a web tab mid-run, its CEF browser window remained visible over the revealed internal page (user screenshot: Roblox homepage covering `tessera://newtab`). Cause: `drop_tab` marked the tab closed/hidden in shared state but never hid the HWND, and `do_close` returning 1 (entry 37) left app-side teardown undone for mid-run closes — the child window was only destroyed at app exit via the parent.
    - Fix: `CloseTabTask` hides the child HWND (`SW_HIDE` + `was_hidden(1)`, gated off during app shutdown) before `close_browser(1)`; `do_close` destroys the child HWND for mid-run closes (gated by `ENGINE_SHUTTING_DOWN`, since during shutdown parent destruction owns teardown and the main thread is blocked waiting). Verified live: closing an example.com tab reveals the next internal page cleanly; app shutdown still exits 0 with no leftovers (release harness shutdown occasionally takes the documented 5s fallback exit — pre-existing race, exit code and cleanup unaffected).

40. **CEF default popups corrupted the opener tab (all state shared).** Returning 0 from `on_before_popup` unmodified makes CEF create the popup with the *opener's* client, so the opener's life-span/display/load handlers receive popup events: `BROWSERS[opener_tab_id]` was overwritten with the popup browser, and popup `window.close()` reset the opener's created/closed flags — the shell then recreated the opener tab loading the popup URL, losing the opener page. Named-window reuse bypasses `on_before_popup` entirely (no second callback), so it must be verified, not assumed.
    - Fix: never allow a popup on the opener's client. In `on_before_popup`, install a dedicated per-popup `CefClient` with its own `tab_id` (process-wide counter shared with shell tabs) and fresh `SharedState`, mutate the CEF-populated `WindowInfo` in place into an ALLOY child of the winit parent (`set_as_child`, `WS_VISIBLE` stripped until apply), leave `no_javascript_access`/`settings` untouched, and return 0 so CEF creates the browser with `window.opener` intact. The shell adopts the tab via a waker event; reconcile takes the registered popup `SharedState` (`create_posted` preset) instead of creating a second browser. Page-initiated `window.close()` notifies the shell (`PageClosedTab` → `close_tab_by_id`) when `closed` is unset, or reconcile would resurrect the tab. Cancel non-gesture popups and CURRENT_TAB/SINGLETON_TAB/SAVE_TO_DISK/SWITCH_TO_TAB dispositions.
    - Verified live (managed build): `_blank`/`target=_blank` open as tabs with no new OS window, opener↔popup `postMessage` round-trip works, named reuse creates no second tab, 6s-delayed open still blocked by Chromium before the handler, popup self-close and opener-close-while-popup-open both leave consistent state, app shutdown clean. See `docs/prototype/CEF_HANDLER_PROBES.md`.

41. **Hidden CEF child kept OS focus, so shell dialogs got no keys.** Custom JS dialogs hide the child HWND (`dialog_suspended`) and paint an egui window — but `SetFocus` is not transferred by hiding: keystrokes (Enter/Esc, prompt typing) went to the hidden child, and `apply_page_focus` actively re-took focus for the page (`page_has_keyboard` is still true when no egui widget is focused), so the dialog could not be dismissed by keyboard and `beforeunload` dialogs appeared completely stuck.
    - Fix: two parts. `handle_js_dialog` calls `Engine::focus_shell()` (winit-thread `SetFocus(parent_hwnd)`) when a dialog opens, and `apply_page_focus` excludes dialog-suspended tabs from page-focus-desired, so the round-trip steal cannot recur. Verified live: alert Enter, confirm Esc, prompt paste+Enter (`PROMPT_hello-probe`), beforeunload Esc=stay / Enter=leave all work. Lesson: whenever the child is hidden for shell UI, focus ownership must be handed back explicitly — `SW_HIDE` alone does not do it.
    - Also learned: `on_dialog_closed`/`on_reset_dialog_state` fire after every custom dialog answer (in that order); the bindings do not say whether a stored callback must be completed on reset — completing with `cont(0)` was verified live (omnibox navigation while a prompt is open completes; JS unblocks as cancelled).

42. **Enabling CEF's `sandbox` feature and `no_sandbox = 0` does not enable the sandbox.** Spike: cef `sandbox` feature on (wrapper rebuilt with `USE_SANDBOX`), `no_sandbox: 0`, app launches and pages load — but every child process (gpu, network, storage, renderers) still carries `--no-sandbox` on its command line (verified via Win32_Process). Since M138 the Windows sandbox requires the bootstrap.exe + client-DLL launch layout (cef-rs `bundle-cef-app`); launched directly from our single exe, Chromium finds no sandbox token and disables it silently (our `log_severity: DISABLE` hides the warning).
    - Fix direction (not done in M1): restructure packaging to bootstrap.exe + client DLL, re-verify all handler flows under it, and only then drop `no_sandbox`. Until child command lines show no `--no-sandbox`, never claim sandbox coverage. Spike reverted; shipped config unchanged (`default-features = false`, `no_sandbox = 1`).

43. **Borrow after move when restructuring a probe handler (R2 scheme allowlist).** Extracting `url` once for the allowlist check, then moving it into `BrowseProbeFields` for the probe line and borrowing it again for the blocked log → E0382. Lesson: compute every derived value (scheme, allowed) *before* moving owned strings into structs; the compiler catches it, but restructuring handlers should extract-then-derive-then-move in that order.
44. **Harness scenario labels lied about live browsers (Task 6, caught by review).** "Multi-tab" cycles opened internal `tessera://` tabs, which create no CEF browser — shutdown was exercised with 0–1 browsers, not 3. Lesson: define harness scenarios by live engine resources and gate on evidence (distinct probe tab ids), never on shell-tab counts.
45. **Snapshot-based `do_close` quota fix regressed a race (Task 6, reverted).** `min(tabs, OPEN_BROWSERS)` at shutdown start is not a cut: browsers created after the snapshot (before their tab is marked closed) produce `do_close`s the quota never awaited → early parent destroy. The deterministic 2 s latency it fixed needs a lifecycle-driven wait, not a snapshot. Reverted; bounded latency documented.
46. **Windows PowerShell 5.1 process APIs are traps in harnesses.** `Process.ExitCode` returned null and `WaitForExit(int)` is void under `powershell` (PS 5.1/.NET Framework), silently corrupting exit classification; a generic `Func<...>` EnumWindows delegate also refuses to marshal from C# snippets. Fixes that work on both editions: poll `HasExited`, capture the raw handle at launch and read the code via `GetExitCodeProcess`, and use a named delegate type with `[UnmanagedFunctionPointer]`.
47. **Ctrl+D (and shell shortcuts generally) do nothing under page focus — by design, easily misread as a bug.** When the CEF child owns keyboard focus, shell `consume_key` shortcuts never fire (keys go to the page); a driver that foregrounds the parent may or may not win that race per press. Verify shortcuts from both focus states; bookmarking from page focus needs the focus model to route the chord, not a new handler.
48. **egui overlays cannot float over the CEF child window.** The R2 find bar was first built as a foreground `egui::Area` over the content rect — invisible in live testing because the native CEF child HWND sits above the egui GL surface and covers that rect (same reason JS dialogs hide the child while open, entry 41). Fix: put the find bar in a chrome-area top panel (it shrinks the content rect; reconcile adapts the child bounds). Rule: anything that must be seen over web content either lives in the chrome panels or hides the child first.
49. **A modal native print dialog blocks CEF shutdown until dismissed (verified, not a hang).** After Ctrl+P opened the Windows print flow, app close stalled until the dialog was dismissed (WM_CLOSE to the dialog), then shutdown completed cleanly. Expected modal behavior; do not "fix" by force-killing the dialog.
50. **Window drag broken twice over (titlebar).** (a) Click-only tab/brand widgets layered over the drag region swallowed drags starting on tabs. (b) Even with `drag_started` firing, egui's queued `ViewportCommand::StartDrag` never moved the window, and a direct synchronous `SendMessageW(WM_NCLBUTTONDOWN, HTCAPTION)` moved it only on *alternating* grabs — winit's own `WM_NCLBUTTONDOWN` handler posts a dummy `WM_MOUSEMOVE(0)` that cancels the modal move loop and desyncs its `dragging` flag (user symptom: "alt-tab away and back and it works"). Fix that held: forward `drag_started` to winit's own posted path (`Window::drag_window()` via the engine), keeping winit's state machine consistent — 6/6 consecutive tab drags moved the window in automated verification. Lesson: probe the pointer layer separately from the OS layer; `drag_started=true` in logs does not mean the OS entered capture.
52. **Idle windows never run the lifecycle pass.** R4a's discard/auto-archive policy runs inside `ui()`, but with `ControlFlow::Wait` an idle window produces no frames - thresholds never expire while the user is away (exactly when discard matters). Fix: while more than one tab exists, `ui()` ends with `request_repaint_after(1s)` (1 fps poll) so the pass keeps firing. Same class as entry 47's focus gotchas: frame-driven logic must schedule its own frames.
51. **Sandbox bundle tooling + driver window-finding both differ under the bootstrap layout.** (a) `bundle-cef-app` rebuilds the cef package from the registry dir and dies on the cmake PATH issue here; assembling its exact `copy_app` output by hand (bootstrap.exe renamed + client DLL + runtime + manifest, see `scripts/bundle-sandbox.ps1`) works and is verifiable by child command lines. (b) The screen driver reports NO_WINDOW_FOUND for the bootstrap-hosted window while ctypes `EnumWindows` finds it (`New Tab - Tessera`, correct pid) — driver focus/visibility heuristics don't survive the bootstrap process shape; drive bundled instances via ctypes + WM_CLOSE instead. Also: the bundle tool rebuilds the lib via plain `cargo build --lib` with no feature passthrough, so `sandbox` must be a *default* crate feature (cefsimple's trick) or the client DLL silently lacks `RunWinMain`.
54. **Custom schemes must register in helper processes too, or the renderer never commits.** (Welcome HTML Task 1) `preflight()` passed `None` as the app to `execute_process`, so renderer/GPU helpers never ran `on_register_custom_schemes` (cef_app_capi.h: "called on the main thread for each process"). Symptom: the browser process served `tessera://welcome/` fully (factory/open/headers/read all fired, 200 + full body) yet the renderer stayed on `about:blank` (CDP title empty, readyState complete on the blank doc) — a blank card-ground pane with no error. Fix: pass a real `CefHostApp` into `execute_process` in preflight. Lesson: when a custom-scheme page loads in the browser process but not the renderer, check per-process registration first; verify with CDP `document.title`/`readyState`, not just handler probes.
55. **A `\t` escape where a line-continuation was meant silently kills injected JS.** (Welcome HTML Task 2, drive-by) `WEBRTC_UDP_RESTRICT_SCRIPT` began `"\try{…`: Rust reads `\t` as a tab, so the executed script was `<TAB>ry{…` — an Uncaught SyntaxError on every frame load and the WebRTC UDP patch never applied anywhere. The fingerprint script beside it uses the correct `"\<newline>try{…` continuation form. Any multi-line JS string literal must start `"\` + newline, never a same-line escape letter. Caught only because the welcome live check enables CDP `Runtime` events; pinned by `injected_scripts_start_with_try`.
53. **Split-view secondary pane rendered black: CEF re-hides the child behind applied state.** (R4b) The unfocused pane HWND ended IsWindowVisible==false with correct bounds while applied_visible already read true - CEF re-hides a windowed ALLOY child created without WS_VISIBLE shortly after our apply ShowWindow, and our apply only re-showed on an applied_visible transition, so it never recovered; focusing the pane masked it. Fix: apply_needed also fires when desired-visible but IsWindowVisible(hwnd)==0, and apply_tab_window re-shows then (a manual ShowWindow sticks, converges in one extra apply). Also: the second per-frame rect-less reconcile_engine() must reuse the cached content rect/scale or it empties the pane list and hides secondaries; and per-tab ids must be serialized in the session blob (old->fresh remap on restore) or a restored split can never match its leaves.

56. **Pinned CEF exposes no extension-loading API — hand-rolling a blocker is duplicated debt.** cef 158 has no extension runtime, so Tessera's first answer was a separate adblock-rust/EasyList path in `network.rs` plus manual cosmetic CSS injection. That duplicated what a real blocker needs and drifted from the extension stack. Fix direction (Tasks 5-9): in-process local WebExtension host (`tessera-extensions`) with `declarativeNetRequest` evaluation in `on_before_resource_load` and content-script injection via process messages; bundled uBlock Origin Lite is the only ads/cosmetics blocker. Built-in adblock removed in Task 9 (`adblock` dependency, `assets/easylist.txt`, `AdblockRegistry`, `cosmetic_*` helpers, `--disable-extensions` switch). Do not reintroduce a second blocking path: DNR is the single decision point and `dnr_blocked_count` is the observable counter.

57. **Extension-host bridge transport decision: synchronous `prompt` interception (transport a) wins.** Extension APIs are bridged from page content scripts through `window.prompt("\u{1}REN-EXT\u{1}" + JSON)` intercepted in `CefJsDialogHandler::on_jsdialog`, answered synchronously with host state only (no GPUI work in the answer). Proven live with no UI-thread hang (extension transport spike, 2026-12-25); a message-loop/DOM-event transport was rejected because the renderer needs a synchronous reply while CEF's UI thread stays free. Task 9 corollary: when an engine switch is deleted, rewire every UI/settings caller in the same slice — `privacy.block_ads_trackers` now enables/disables the bundled uBlock Origin Lite and stays synced with Settings -> Extensions, never a no-op toggle.