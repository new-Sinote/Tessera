---
name: tessera-cef-integration
description: Tessera-specific CEF 158 integration rules for prototype/tessera-browser — handler wiring, window lifecycle, navigation ownership, shutdown sequencing, sandbox bundle layout, and traps already paid for. Use for any CEF change in this repo (lifecycle, popups, downloads, dialogs, permissions, certificates, find/print/drag), before touching src/engine/cef.rs or src/engine/cef/.
compatibility: OpenCode
---

# Tessera CEF Integration

Applies to the CEF engine in `prototype/tessera-browser/src/engine/`
(`cef.rs`, `cef_state.rs`, `cef/*`) as driven by the GPUI shell in
`prototype/tessera-gpui`. Background context: `CONTEXT.md`,
`docs/prototype/ENGINE_COMPARISON.md`, `docs/research/GPUI_UI_REPLICATION.md`
§§12–13, and `docs/knowledge-base/MISTAKES.md` (read the relevant entry
before changing the subsystem it covers). CEF crate is pinned
`cef = "=158.1.1"` (CEF 158.0.7 binaries) in `Cargo.toml`.

## Non-negotiable invariants

1. **API pin first, every process.** CEF 148+ requires
   `api_hash(sys::CEF_API_VERSION_LAST, 0)` before *any* CEF API —
   including `--type=` helper subprocesses. Entry points call
   `engine::cef::preflight()` before CEF initialization or helper work.
   Never call CEF APIs before it.
2. **UI-thread affinity.** CEF runs `multi_threaded_message_loop=1`: its UI
   thread owns all `Browser`/`Host` wrapper objects. Shell code never calls
   CEF directly; it posts tasks to the CEF UI thread or uses data in the
   mutexed `SharedState`. Handler callbacks run on the CEF UI thread:
   update `SharedState`, drop the guard, then wake the GPUI shell via
   `UiWaker` — never block, never do I/O, never touch GPUI there.
3. **Child windows:** one windowed ALLOY child HWND per web tab, parented to
   the GPUI host window and positioned to the measured content/page rect in
   physical pixels. Show with `SW_SHOWNOACTIVATE` only (`SW_SHOW` steals OS
   focus). Hide with `SW_HIDE` only — `was_hidden` is a documented no-op
   for windowed browsers (pinned cef-dll-sys headers: "only used when
   window rendering is disabled"), so do not call it.
4. **CEF occlusion:** native CEF child HWNDs render above GPUI-drawn
   content. Dialogs/prompts must hide the child while open, and any
   sidebar-hidden top strip must subtract its exact height from the CEF
   content rect top Y. Do not assume GPUI overlays can cover web pages.
5. **Navigation ownership (the bounce bug, MISTAKES 38):** reconcile must
   only post a navigation when the *session* URL changed
   (`last_session_url` tracking + `should_navigate_to_session`). Page-
   initiated navigations (link clicks) arrive as engine URL changes with
   the session unchanged — sync pulls them into the session; reconcile must
   never navigate back to the session URL.
6. **Focus:** the parent window can report unfocused while a CEF child holds
   OS focus; the GPUI host feeds focus through its engine seam. Page
   keyboard follows `engine/focus.rs` (`FocusState`): page keyboard only
   when the window is focused, the owner is Page, and no chrome widget is
   focused. Shell shortcuts pressed in-page are forwarded by
   `CefKeyboardHandler` as `ShellShortcut` events — never swallow them in
   the page.
7. **Reload scroll:** Chromium preserves scroll across `reload()`. Keep the
   shell reset flag and the load handler's main-frame
   `window.scrollTo(0,0)` behavior together when touching reload paths.
8. **Tab switching to internal pages:** keep the CEF browser alive (hidden)
   until the tab closes. Dropping/closing it on switch wedged the E2E
   harness (MISTAKES 35). Closed tabs are different: hide, then destroy via
   the close task / `do_close` path.
9. **Shutdown sequence (do not improvise):** flush DB/session first, run
   per-tab close tasks, wait for `on_before_close`, destroy the GPUI
   window/runtime before `cef::shutdown()`, and call `cef::shutdown()` on
   the CEF UI/main thread. A timeout fallback may log and exit, but the
   clean path must remain the normal path. Never destroy a child HWND
   synchronously inside `do_close` during shutdown (deadlocks against the
   blocked main thread).
10. **Sandbox bundle layout:** the shipping bundle is CEF `bootstrap.exe`
    renamed to `tessera_gpui.exe` beside `tessera_gpui.dll` (the GPUI
    crate's `--features sandbox --lib` cdylib exporting `RunWinMain`) plus
    CEF runtime files. Sandbox is ON there (`no_sandbox = 0`); plain-binary
    builds use `no_sandbox = 1` as an explicit escape hatch. The bundle exe
    icon may come from CEF bootstrap rather than Tessera's `.ico` — verify
    and document honestly; do not binary-patch CEF files.
11. **Request contexts:** private tabs always use the ephemeral context and
    never sync a persistent Space key. The legacy-global Space yields an
    empty key and stays on the global context; other Spaces use stable
    `id:<n>` keys synchronized before reconcile. A live browser keeps the
    context it was created in; cross-context moves recreate/reload and must
    report that honestly.
12. **Handlers wired today:** display, life-span (incl. managed popups),
    load, keyboard, focus, audio, JS dialog, dialog, request/resource,
    permission, download, drag, context menu, find, and print, plus the
    browser-process handler. Probe before relying on defaults for any new
    callback. Known gaps remain: no AccessKit page tree, incomplete live
    DevTools (missing `devtools_resources.pak`), WebAuthn/MV3 blocked by
    the pinned CEF surface, and the live copy-clean-link clipboard path is
    still a tested seam rather than a completed CEF copy flow.

## Change checklist

- New CEF callback → handler struct via the existing `wrap_*_handler!`
  macros, data through `SharedState`, wake via `UiWaker` after dropping
  guards, mutations via posted tasks.
- New `unsafe` only inside the CEF engine modules (`cef.rs` / `cef/*`) with
  a `// SAFETY:` comment per block; `prototype/tessera-gpui` stays
  `#![deny(unsafe_code)]`. No runtime `unwrap`/`expect`.
- Verify: `cargo fmt --check`, clippy `-D warnings`, `cargo test`, release
  build, then live-check the affected flow in a **separate** temp
  `LOCALAPPDATA`/`APPDATA` profile (never disturb the user's running
  instance), including clean close (exit 0, no leftover Tessera/CEF
  processes).
- Update `MISTAKES.md` with any new trap found, same session.
