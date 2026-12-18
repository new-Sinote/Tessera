# CEF Handler Probes — M1 Task 1: Popup Behaviour

**Date:** 2026-12-18 · **Build:** debug, CEF 158.1.1 (bindings
`cef-158.1.1+158.0.7`), probe logging enabled via `TESSERA_POPUP_PROBE=1`
(env-gated `eprintln!` in `CefLifeSpanHandler`; returns 0 = CEF default,
no policy yet). **Fixtures:** `tests/fixtures/popup-probe.html` +
`popup-echo.html`, served by `python -m http.server 8765` from
`tests/fixtures/`. Each case ran in a fresh isolated instance
(`LOCALAPPDATA` pointed at a temp profile) driven by synthetic mouse clicks;
top-level windows enumerated before/during/after each click.

## Binding facts (verified in local cef-dll-sys bindings)

- `on_before_popup(browser, frame, popup_id, target_url, target_frame_name,
  target_disposition, user_gesture, popup_features, window_info, client,
  settings, extra_info, no_javascript_access) -> c_int`:
  **0 = allow** (optionally modifying `window_info`/`client`/`settings`/
  `no_javascript_access` first), **1 = cancel**.
- Unmodified return 0: popup uses the **opener browser's client and
  settings** (documented in `_cef_life_span_handler_t` docs), in a default
  top-level window.
- `WindowOpenDisposition` (`#[repr(i32)]`): UNKNOWN=0, CURRENT_TAB=1,
  SINGLETON_TAB=2, NEW_FOREGROUND_TAB=3, NEW_BACKGROUND_TAB=4, NEW_POPUP=5,
  NEW_WINDOW=6, SAVE_TO_DISK=7, OFF_THE_RECORD=8, IGNORE_ACTION=9,
  SWITCH_TO_TAB=10, NEW_PICTURE_IN_PICTURE=11, NEW_SPLIT_VIEW=12.
- `PopupFeatures`: `x/y/width/height` (+ `*_set` flags), `is_popup`.
- `WindowInfo`: `parent_window`, `bounds`, `window_name`, `style`,
  `ex_style`, `menu`, `runtime_style` (DEFAULT=0, CHROME=1, ALLOY=2),
  `windowless_rendering_enabled` (leave 0 for windowed child).
- `Browser::identifier()` / `is_popup()` exist for logging/identification.
- `on_before_popup_aborted(browser, popup_id)`: UI thread, only when an
  allowed popup fails creation before `on_after_created`.

## Observed behavior (defaults, our handler present but returning 0)

Probe log lines are `POPUP_PROBE …` from stderr. Opener tab is tab_id=1,
identifier=1 in all cases.

| Case | `on_before_popup` parameters | Window created | Opener echo (`postMessage`) | Aftermath |
|---|---|---|---|---|
| 1. `window.open(url,'_blank')` | popup_id=1, name="", **gesture=1**, features=some, no_js_access=0 | New OS window 1920×1023 at (130,130), identifier=2, `is_popup=1` | Both directions work (`popup-loaded` on load, `ping-from-popup` on click; opener title updates) | **Corruption:** popup `on_after_created` fires on the *opener's* handler with tab_id=1 and **overwrites `BROWSERS[1]`** with the popup browser. Popup `window.close()` then fires the shared handler's `on_before_close` (resets `created=false`) and the shell **recreates the opener tab loading the popup URL** — opener page lost (title became `popup-echo`) |
| 2. `<a target="_blank">` | Identical to case 1 | New OS window 1920×1023 at (286,286) — position cascades (+156,+156) per creation | Works (`popup-loaded`) | Same overwrite/corruption pattern |
| 3. Named `window.open(url,'probe-win')` ×2 | 1st click: name=`probe-win`, gesture=1, popup_id=1. **2nd click: no callback at all** | One window 1920×1023 at (78,78), reused on 2nd click (reload; opener logs second echo) | Works both times | No new browser/callback on reuse; opener tab title overwritten to `popup-echo` (shared display-handler state: popup and opener titles race into one `state.title`) |
| 4. Delayed open, 1200ms timer | Fires at ~1172ms, **gesture=1** (transient activation still valid) | New OS window at (234,234) | Works | Same overwrite pattern |
| 5. Delayed open, 6000ms timer (fixture as committed) | **No callback, no aborted callback** | None | n/a (click registered in page log; timer fired) | Chromium's popup blocker stops non-gesture `window.open` *before* CEF invokes the handler at this delay |

Also observed in all popup cases: `after_created … inserted_new=false`
(popup replaced the opener's `BROWSERS` entry; `OPEN_BROWSERS` not
incremented for the popup), and the popup window is a plain unmanaged
top-level window (no Tessera chrome) at a cascading default position.

## Conclusions for M1 implementation

1. **Defaults are unsafe for tab accounting, not for JS.** Opener
   relationships and `postMessage` work perfectly under defaults — the
   damage is entirely in *our* state sharing: popup browsers reuse the
   opener's `CefClient`/`CefLifeSpanHandler`/`SharedState`, so
   `BROWSERS[tab_id]`, title, URL, focus epoch, and created/closed flags
   all collide between opener and popup.
2. **Managed-child approach (as planned):** in `on_before_popup`, allocate a
   new tab_id (shared atomic), construct a *new* `CefClient` for the popup
   (own `CefLifeSpanHandler`/`SharedState`), set `window_info` to a windowed
   ALLOY child of the winit parent at content-rect bounds, notify the shell
   (new `UiWaker` event) to create/adopt the tab in the opener's Space, and
   return 0 so CEF creates the browser with its opener linkage intact.
   Cancel-and-reopen via our own `create_browser`+`load_url` remains
   explicitly rejected: it would sever `window.opener`.
3. **Gesture policy:** immediate and 1.2s-delayed opens arrive with
   `user_gesture=1`; 6s-delayed opens never reach the handler (Chromium
   blocks first). A gesture gate in `on_before_popup` is still worth having
   for other paths (IPC/programmatic opens), but unsolicited timer popups
   are already stopped by Chromium before we see them. Revisit only with a
   concrete failing flow.
4. **Named windows:** reuse bypasses `on_before_popup` entirely (no callback
   on 2nd click, no new browser). With per-popup clients/states, reuse
   navigates the existing popup tab browser; its title/URL sync then goes
   to the popup tab's own state — correct by construction. Test again after
   the managed implementation.
5. **Lifecycle:** `window.close()` on the popup works under defaults;
   `on_before_popup_aborted` never fired in any case (creation never failed
   after allow). Opener-tab-close-while-popup-open was not probed (needs
   the managed design first; CEF-side it is independent once created).
6. **Popup size/position:** default is a fresh 1920×1023 top-level window
   at cascading offsets (78,78 → 130,130 → 234,234 → 286,286 across cases).
   Managed tabs ignore `popup_features` sizing in v1 (content-rect bounds),
   as planned.

## Next task

M1 implementation step 1 (per roadmap): managed popup creation —
`on_before_popup` allocates popup tab_id + per-popup client/state, sets
child `WindowInfo`, notifies shell to adopt the tab (opener's Space),
gesture gate (`user_gesture==0` → cancel), then re-run this exact probe
suite expecting: no `BROWSERS` overwrite, opener page/title intact after
popup close, named reuse landing in the popup tab, delayed-6s still blocked.

Probe instrumentation stays in `cef.rs` behind `TESSERA_POPUP_PROBE`
(silent by default) for the re-run; remove or keep gated at implementation
review.
