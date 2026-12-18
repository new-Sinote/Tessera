---
name: tessera-cef-integration
description: Tessera-specific CEF 158 integration rules for prototype/tessera-browser — handler wiring, window lifecycle, navigation ownership, shutdown sequencing, and the traps already paid for. Use for any CEF change in this repo (lifecycle, popups, downloads, dialogs, permissions, certificates, find/print/drag), before touching src/engine/cef.rs.
compatibility: OpenCode
---

# Tessera CEF Integration

Applies to `prototype/tessera-browser` only. Background context:
`CONTEXT.md`, `docs/prototype/ENGINE_COMPARISON.md`, and the trap log in
`docs/knowledge-base/MISTAKES.md` entries 30-39 (read the relevant entry
before changing the subsystem it covers). CEF crate is pinned
`cef = "=158.1.1"` (CEF 158.0.7 binaries) in `Cargo.toml`.

## Non-negotiable invariants

1. **API pin first, every process.** CEF 148+ requires
   `api_hash(sys::CEF_API_VERSION_LAST, 0)` before *any* CEF API —
   including `--type=` helper subprocesses. `main.rs` calls
   `engine::cef::preflight()` unconditionally as its first statement.
   Never call CEF APIs before it.
2. **UI-thread affinity.** CEF runs `multi_threaded_message_loop=1`: its UI
   thread owns all `Browser`/`Host` wrapper objects. Shell code never calls
   CEF directly; it posts `cef` tasks (`post_task(ThreadId::UI, ...)`) or
   uses data in the mutexed `SharedState` (`src/engine/cef.rs`). Handler
   callbacks run on the CEF UI thread: update `SharedState`, then wake the
   shell via `UiWaker` — never block, never do I/O, never touch egui there.
3. **Child windows:** one windowed ALLOY child HWND per web tab, parented to
   the winit window, positioned to the egui content rect in physical pixels.
   Show with `SW_SHOWNOACTIVATE` only (`SW_SHOW` steals OS focus and loops
   `ApplyWindowTask`). Hide with `SW_HIDE` only — `was_hidden` is a
   documented no-op for windowed browsers (pinned cef-dll-sys headers:
   "only used when window rendering is disabled"), so do not call it.
4. **Navigation ownership (the bounce bug, MISTAKES 38):** reconcile must
   only post a navigation when the *session* URL changed
   (`last_session_url` tracking + `should_navigate_to_session` in
   `engine/cef.rs`). Page-initiated navigations (link clicks) arrive as
   `current_url` changes with the session unchanged — sync pulls them into
   the session; reconcile must never navigate back to the session URL.
   Frame order is reconcile → sync → panels → reconcile → sync
   (`src/ui/mod.rs` `ui()`); keep it.
5. **Focus:** winit reports the parent unfocused while a CEF child holds OS
   focus. `handle_window_event` treats parent-is-foreground
   (`GetForegroundWindow() == parent_hwnd`) as focused. Page keyboard =
   `FocusState::page_has_keyboard()` (window focused + owner Page + no egui
   widget focused); shell shortcuts pressed in-page are forwarded by
   `CefKeyboardHandler` as `ShellShortcut` events — never swallow them in
   the page.
6. **Reload scroll:** Chromium preserves scroll across `reload()`. The
   shell sets `reset_scroll_on_load` and the load handler runs
   `window.scrollTo(0,0)` on main-frame `on_load_end`. Keep both halves.
7. **Tab switching to internal pages:** keep the CEF browser alive (hidden
   via apply tasks). Dropping/closing it on switch wedged the E2E harness
   (MISTAKES 35). Closed tabs are different: hide in `CloseTabTask`, destroy
   in `do_close` (below).
8. **Shutdown sequence (do not improvise):** `do_close` returns 1 and
   increments `DO_CLOSE_COUNT`. `CefEngine::shutdown` sets
   `ENGINE_SHUTTING_DOWN`, posts close tasks, waits for per-tab `do_close`,
   destroys the top-level parent HWND (`DestroyWindow`), waits for
   `OPEN_BROWSERS == 0` (`on_before_close` per browser), then calls
   `cef::shutdown()` on the main thread. 5s timeout fallback:
   log + `std::process::exit(0)` (exit code is always 0; clean path is
   usual but racy in release). `egui.destroy()` runs *before* engine
   shutdown in `Runtime::drop`. Never destroy a child HWND synchronously
   inside `do_close` during shutdown (deadlocks against the blocked main
   thread) — mid-run closes may destroy it there because the winit loop
   keeps pumping.
9. **Handlers wired today:** display, life-span, load, keyboard, focus
   (`CefClient` getters in `cef.rs`) + empty browser-process handler.
   Unwired (run on CEF defaults — probe before relying): request
   (certificates/auth), dialog, jsdialog, download, drag, find, context
   menu, print, permission, and the life-span `on_before_popup` override.
   Popup design (managed tab, CEF-created browser, opener preservation,
   gesture policy) is specified in the roadmap plan M1 — implement from
   there, and record probe outcomes before changing defaults.
10. **Known compromises, do not silently "fix" without a probe:**
    `no_sandbox=1` (no sandbox bootstrap shipped), `--disable-gpu` appended
    in `on_before_command_line_processing` (GPU helper crashed
    `0x80000003` in the test environment — software compositing there).
    Native child HWNDs cannot be covered by egui overlays/tooltips/menus.
    No AccessKit page tree (version skew).

## Change checklist

- New CEF callback → handler struct via existing `wrap_*_handler!` macros,
  data through `SharedState`, wake via `UiWaker`, mutations via posted tasks.
- New `unsafe` only inside `cef.rs`/`gl_context.rs` (`#![allow(unsafe_code)]`
  modules) with a `// SAFETY:` comment per block; `main.rs` stays
  `#![deny(unsafe_code)]`. No runtime `unwrap`/`expect`.
- Verify: `cargo fmt`, clippy `-D warnings`, `cargo test`, release build,
  then live-check the affected flow in a **separate** `LOCALAPPDATA`
  profile instance (never disturb the user's running instance), including
  clean close (exit 0, no leftover `tessera-browser` processes).
- Update `MISTAKES.md` with any new trap found, same session.
