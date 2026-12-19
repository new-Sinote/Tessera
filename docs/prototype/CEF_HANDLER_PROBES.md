# CEF Handler Probes — M1 (popup, dialogs, …)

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

## Managed popup implementation (M1 Task 2, live-verified 2026-12-18)

Implemented in `CefLifeSpanHandler::on_before_popup`: CEF creates the
popup browser with a dedicated per-popup `CefClient`/`SharedState` and a
windowed ALLOY child `WindowInfo` parented to the winit window; the
incoming CEF-populated `window_info` is mutated in place via
`set_as_child` (not replaced with a default), `WS_VISIBLE` is stripped
until `apply_tab_window` applies bounds, and `no_javascript_access` /
`settings` are left untouched. Popup tab ids come from the process-wide
`core::allocate_tab_id` counter (shell tabs draw from the same counter,
so collisions are impossible by construction). The shell adopts the tab
via `UiWaker::OpenPopupTab` into the opener tab's Space; reconcile takes
the registered `SharedState` (`take_popup_shared`) so the engine tab and
the CEF-created browser share one state and no second browser is created
(`create_posted` is preset in the popup state).

Policy: `user_gesture == 0` → cancel (return 1) — a second line of
defense, since Chromium already blocks most non-gesture opens before the
callback (case 5). Dispositions are an **allowlist** (independent review
finding: a denylist leaked UNKNOWN/OTR/IGNORE_ACTION/PiP/split-view into
normal profile tabs): only 3 NEW_FOREGROUND_TAB, 4 NEW_BACKGROUND_TAB,
5 NEW_POPUP and 6 NEW_WINDOW are allowed; everything else is cancelled.
NEW_BACKGROUND_TAB (4) adopts unselected; the other allowed
dispositions activate. Empty target URL becomes `about:blank`.
`popup_features` sizing is still ignored (tab fills the content rect),
as planned. Popups arriving while the engine is shutting down are
cancelled. If CEF passes no client/window-info slot, the popup is
cancelled rather than falling back to the opener's client (the
corruption path above).

Review fixes applied before commit: reconcile adopts an engine entry
for **every** valid popup tab (not just the active one), so a background
popup closed before ever being activated goes through the normal
`drop_tab` close path instead of orphaning its browser/HWND; a
self-closed popup's shared state is kept as a closed tombstone so a
racing reconcile cannot resurrect it; opener-close cleanup also removes
its pending popups' shared states. Synthetic Ctrl+click and
middle-click on a `target="_blank"` link did **not** produce a
`NEW_BACKGROUND_TAB` callback in this embedded build — both navigated
the current tab with no `on_before_popup` at all — so disposition 4
could not be exercised live; its code path is the same adoption loop
verified via foreground popups (M3 should re-check if a real
background-tab gesture ever appears).

Lifecycle additions forced by the probe: a page-initiated
`window.close()` now notifies the shell (`UserEvent::PageClosedTab` →
`Session::close_tab_by_id`) when the shell did not initiate the close
(`closed` flag unset), so reconcile cannot resurrect a self-closed popup
tab. Pending-popup registrations are cleaned on abort, on
`on_after_created`, and on `on_before_close`.

Re-run of the exact probe suite against the managed build (debug,
isolated profile):

| Case | Result |
|---|---|
| 1. `window.open(url,'_blank')` | `disposition=3 gesture=1`; new tab id 7, `after_created … inserted_new=true`, **no new OS window**, opener intact; `postMessage` works popup→opener (`ping-from-popup` in opener title) |
| 2. `<a target="_blank">` | Same managed-tab outcome (no top-level window) |
| 3. Named window ×2 | First click creates the managed popup tab; second click fires **no** `on_before_popup` and creates no tab — Chromium reuses the existing popup browser |
| 5. Delayed 6000ms | Click registers in the page, no callback, no tab — still blocked by Chromium before the handler, with our gesture gate behind it |
| Popup `window.close()` (CLOSE-SELF) | Popup tab closes itself via `PageClosedTab`, does not resurrect; opener page/title intact |
| Opener closed while popup open | Popup tab remains and stays functional (PING-OPENER reports "no opener"); popup tab then closes cleanly |
| App shutdown with tabs open | Debug instance exited cleanly, no leftover processes |

Known remaining gaps (accepted for M1): `popup_features` dimensions are
ignored; CURRENT_TAB/SINGLETON/SWITCH_TO_TAB/SAVE_TO_DISK dispositions
are cancelled (no current-tab navigation fallback — ordinary same-tab
link clicks do not route through this callback); named-window reuse
relies on Chromium's internal handling (verified above).

## M1 Task 3: JS dialogs + file dialog (probed 2026-12-18)

Fixture: `tests/fixtures/dialog-probe.html` (ALERT / CONFIRM / PROMPT /
ARM-UNLOAD-NAV buttons writing results into `document.title`, plus a file
input). Probe method: logging-only handlers returning 0 behind
`TESSERA_DIALOG_PROBE=1`, then the custom implementation.

**CEF defaults observed:** `alert`/`confirm`/`prompt` show Chromium's
Views dialog in-page ("127.0.0.1:8765 says", correct results: confirm
true on Enter, prompt returns the default text). `on_before_unload`
shows a separate native top-level "Leave site?" window (Enter=leave,
Esc=stay). The file dialog (mode `FILE_DIALOG_OPEN`, default path the
user profile dir, filters present) is the native Windows picker;
Esc cancels with no `change` event. All defaults *function*, but none
is Tessera UI, the unload dialog is a loose top-level window, and a
custom dialog gives correct cancellation/lifecycle control without
blocking the CEF UI thread — so JS dialogs were implemented custom and
the file picker default explicitly accepted.

**Implementation:** `CefJsDialogHandler::on_jsdialog` /
`on_before_unload_dialog` store the callback clone in a registry keyed
by a fresh request id, set `SharedState.dialog_suspended` (child HWND
hidden + page focus suppressed so the hidden child cannot retake OS
focus), wake the shell, and return 1. The shell paints a centered egui
window (origin line, message, prompt field for `prompt()`, Enter=OK,
Esc=cancel; Leave/Stay for unload) and answers via a posted CEF
UI-thread task that calls `callback.cont`. A second dialog for the same
tab while one is pending is suppressed (`suppress_message=1`, return
0). `on_reset_dialog_state` completes pending callbacks with
`cont(0)` (bindings are silent on this obligation; completing as
cancelled keeps renderer JS from hanging — verified live: omnibox
navigation with a prompt open completes and loads the new page).
`on_dialog_closed` drops any still-pending callback without `cont`.
The registry entry is always removed before `cont` runs, so a
continuation that synchronously re-enters a handler cannot deadlock.
Focus: opening a dialog calls `focus_shell()` (winit-thread
`SetFocus` on the parent) — without it, keystrokes went to the hidden
child and Enter/Esc/prompt-typing never reached egui (MISTAKES 41).

**Live-verified (managed build):** alert→Enter returns and JS continues
(`ALERT_DONE`); confirm→Escape yields `CONFIRM_false`; prompt with
pasted text yields `PROMPT_hello-probe`; beforeunload Escape stays on
the page, Enter leaves to the echo page; prompt-open + omnibox
navigation completes via reset; file input opens the native picker and
Esc cancels cleanly; instance exits cleanly afterwards.

**Accepted default:** file dialog returns 0 from an explicit
`CefDialogHandler` (native Windows picker). Building a custom egui
file picker is out of scope and strictly worse; revisit only if the
native picker misbehaves.

Independent-review fixes applied before commit: a stale answer task no
longer clears a newer dialog's suspension (only the owning task clears);
dialogs for background tabs are not presented (they stay queued until
their tab activates); Enter/Esc are consumed at frame start so the
toolbar/shortcuts cannot double-fire, and shell shortcuts are
suppressed while modal; dismissing a prompt explicitly restores page
keyboard ownership (`FocusState::on_dialog_dismissed`); the
beforeunload fallback is a deliberate `cont(0)` stay, never CEF's
native window; registration rolls back if the shell event loop is
already gone. Full sequence re-verified live after the refactor.

## M1 Task 4: RequestHandler — certificate errors, auth, client certs (2026-12-18)

Sys-doc semantics used (cef-dll-sys `_cef_request_handler_t`): certificate
error return 0 = cancel immediately (return 1 requires executing the
callback to continue); auth return 0 = cancel immediately; client-cert
return 1 *without* calling Select = continue without a certificate
(return 0 would show CEF's default selection dialog). `ignore_certificate_errors`
is never set.

**Policy implemented** (`CefRequestHandler`, probe log behind
`TESSERA_REQUEST_PROBE=1`): Tessera never continues a bad-cert request —
return 1 and execute the callback's `cancel()` (the C callback's
`cont()` would *continue* it; separate entry points), with
`SharedState.error` set to `Certificate error (<code>): connection
blocked for <host>` when the error belongs to the tab's current
navigation. Auth credentials are denied when the callback is consulted
(return 0 + error line; no credentials are ever supplied). Client
certificates are never presented (return 1, Select never called).
Renderer termination surfaces as `Page crashed (<detail>)` (memory
evictions excluded) without touching browser/HWND lifetime state.

**Live-verified:** local HTTPS server with a self-signed cert →
handler fired (`code=-202`), TLS handshake aborted (server saw no HTTP
request). Proceed-path probe (independent review Major 1): with the
original return-0 the Chromium interstitial's Advanced → Proceed
loaded the page; after switching to return-1 + `cancel()` the
interstitial *and* its Proceed link still survive and Proceed still
loads it (both paths verified live on CEF 158.1.1). The embedder
callback therefore cannot remove Chromium's decision point in this
build: nothing auto-continues and Tessera never continues on its own —
Proceed requires deliberate clicks through Chromium's warned
interstitial, exactly as in Chrome. Hard-blocking Proceed (remember
denied hosts, cancel in `on_before_browse`) is recorded as an M6
option. HTTP basic-auth fixture →
Chromium's own sign-in dialog appeared and `auth_credentials` **never
fired** (no probe line): in this Alloy build main-frame basic auth is
handled by Chromium itself with explicit user-typed credentials — not
a silent bypass by Tessera; Cancel yielded the 401 body. Our deny
override therefore stands for any path CEF does consult (proxy/subresource
auth), and the Chromium dialog is an accepted default for main-frame
auth until M6 builds a shell prompt. Client-certificate selection and
renderer termination were not exercised live (no local client-cert
fixture; termination needs a crashed renderer) — both are deny-by-default
documented paths covered by review. Normal http navigation regression
checked in the same instance.

## M1 Task 5: PermissionHandler — prompt, default-deny, in-memory decisions (2026-12-18)

Sys-doc semantics used: Alloy default handling denies media access and
returns IGNORE for prompts — safe but silent, with no user choice. Both
callback types are asynchronous continuations (`MediaAccessCallback`
cont/cancel; `PermissionPromptCallback` cont with
ACCEPT/DENY/DISMISS/IGNORE); media `cont` for getUserMedia must pass
the full requested mask. Media masks (`cef_media_access_permission_types_t`:
1=audio, 2=video, 4/8=desktop) are a different bit space from general
permission types — labeling uses separate decode tables
(`media_permission_names` vs `permission_names`, both unit-tested).

**Implementation:** `CefPermissionHandler` registers callbacks in a
registry (one pending prompt per tab; a second request is denied
immediately via its fallback clone), suspends the child HWND through
the shared `dialog_suspended` machinery, and wakes the shell. The
shell paints an egui prompt ("This site is asking for: microphone")
with Block (prominent) / Allow buttons. Enter and Esc both deny
*without storing* a decision — keyboard is never a grant path.
Button decisions are remembered in-memory keyed by (origin, exact
mask) for the session only (durable per-site decisions are M2's
`permissions` table); remembered decisions answer later prompts with
no UI. `on_dismiss_permission_prompt` drops the stored callback and
dismisses the shell prompt; tab close and renderer termination cancel
pending prompts (media callbacks get `cancel()`). Continuations run
from a posted CEF UI-thread task, removed-from-registry first.

**Live-verified** (`permission-probe.html`, probe log behind
`TESSERA_PERMISSION_PROBE=1`): `getUserMedia({audio})` → media prompt
(mask=1); Escape → `NotAllowedError` and a re-click prompts again
(dismissal not stored); Allow click → `MEDIA_OK` (stream resolved);
third call answered from memory with no prompt (page log shows a
second `resolved`). `Notification.requestPermission()` →
`on_show_permission_prompt` mask=32768; Escape → DENY
(`NOTIF_denied`). `getCurrentPosition` → prompt mask=256; Escape →
denied (no position; Chromium surfaced it as a timeout-class error).
All prompts hid the child HWND and instance exited cleanly.

Independent-review fixes applied before commit (initial review verdict
was do-not-merge): remembered decisions are keyed by (origin, media,
mask) and never stored/answered for empty origins — media and general
masks are different namespaces and must not collide; JS-dialog and
permission registries are now mutually exclusive per tab and every
suspension clear routes through `refresh_tab_suspension`; media
prompts are cleaned up on main-frame load start (navigation dismissal,
since media has no CEF dismiss callback); dismiss lookup is scoped to
the handler's own tab; the answer task conts the entry's registered
mask; Space is consumed like Enter/Esc so keyboard can never fake-click
Allow; presentable-entry selection (first entry for the active tab) in
both queues so a background tab's prompt cannot hide a foreground one.
Sequence re-verified live after the refactor (media deny/re-prompt/
allow, JS alert regression).

## M1 Task 6: DownloadHandler — sanitized save to Downloads (2026-12-18)

Fixture: `download-probe.html` (blob downloads with normal, traversal,
and bad-character names). Sys-doc semantics used: Alloy's default
`on_before_download` handling is *cancel*, so without a handler every
download silently fails; `can_download` 1=proceed; `cont(path, 0)`
continues to an explicit path with no Save-As dialog. Probe log behind
`TESSERA_DOWNLOAD_PROBE=1`.

**Implementation:** `can_download` always proceeds (scheme/type gating
relies on Chromium policy in M1; revisit with M4 UI). `on_before_download`
sanitizes the suggested name (strip path components, replace
Windows-invalid/control/bidi-format characters, trim edge dots/spaces,
120-char cap, `download` fallback, `_` prefix for reserved device names
like CON/NUL.txt/COM1), reserves a collision-free path atomically with
`create_new` (` (1)`, ` (2)`, … — also defeats pre-planted symlink
candidates), and continues with `show_dialog=0` into
`%USERPROFILE%\Downloads` (settings override deferred to M4). Directory
creation failure cancels the download instead of handing CEF an
unwritable path. `on_download_updated` logs progress behind the probe
flag and wakes the shell only on terminal states (no M1 UI consumer;
the M4 downloads library will read state).

**Live-verified:** blob download → `Downloads\probe-file.txt` with
correct content and `complete=true` in updated logs; second click →
`probe-file (1).txt`; traversal and bad-char names arrived from
Chromium already partly sanitized (`_.._evil-probe.txt`,
`rep_ort_.txt`) and landed inside Downloads — no parent-directory
escape (our sanitizer is the second, unit-tested layer). Post-review
re-verification after atomic reservation: content still lands
correctly. Stale "downloads not implemented" shell copy updated in the
same commit. Test files cleaned up after each run.

## M1 Task 7: ContextMenuHandler — custom egui menu (2026-12-19)

Default probed first (logging handler, return 0): Alloy's default menu
is minimal — Back / Forward / Print… / View page source (model_count=5
with separator) with no link actions at all, even on a link. Params
carry x/y view coordinates and link/source/page/selection/editable
state, which the custom menu consumes directly.

**Implementation:** `run_context_menu` returns 1 (custom display):
snapshot params into a `ContextMenuEvent`, register the callback clone,
suspend the child HWND through the shared modal machinery, and wake
the shell. The shell paints a Pure Black egui menu at the click point
(content-rect origin + params x/y, clamped to the viewport): Back /
Forward (session-state enabled), Reload, then context rows — Open link
in new tab / Copy link address (link), Open image in new tab / Copy
image address (image source), standard edit commands via CEF ids
110–117 when editable (Copy for plain selection), and View page
source. Shell-direct actions execute shell-side then `cont(0)`;
standard ids are passed through `cont(id)` for CEF's default handling;
outside-click/Esc/Enter/Space dismiss via `cancel()`. Exclusivity with
JS dialogs and permission prompts is enforced in both directions
(a second modal is suppressed with `cont(0)`, never CEF's default
menu), and cleanup runs on dismiss, load start, renderer termination,
and tab close. Probe logging behind `TESSERA_CONTEXT_PROBE=1`.

**Live-verified:** link menu renders exactly at the click point with
disabled Forward greyed; "Open link in new tab" opens the echo page in
a new managed tab; "Copy link address" puts the exact link URL on the
clipboard (command id=0, dismissed logged); plain-page menu opens with
no link rows and Escape dismisses it with the page fully restored.
(Menu-row pixel coordinates were verified by screenshot pixel scan
after an initial automation miss by ~15px.)

Independent-review fixes applied before commit: `view-source:` is now
a real omnibox Web target (http/https remainder only, unit-tested) —
previously View page source fell through to a search for the literal
string; modal exclusivity is now checked in both directions across all
three registries (JS dialog / permission / context menu) with every
suspension clear routed through `refresh_tab_suspension`; menu height
for viewport clamping counts separators and global item spacing
exactly, with a lower clamp too (bottom-edge right-click verified
fully on-screen); edit rows enable from CEF's edit-state flags and
Copy link uses the unfiltered URL; a full-screen blocker layer under
the menu prevents double-activation of shell widgets underneath, and
egui focus is surrendered/restored around the menu. Suppressed-menu
dismissals are counted so CEF's id-less dismissed callback cannot drop
a real pending menu. Re-verified live after fixes: View page source
renders the source with the correct omnibox URL.

## M1 Task 8: DragHandler probe — allow-all policy (2026-12-19)

Fixture: `drag-probe.html` (draggable link + draggable text button +
HTML5 drop zone logging types/files/payloads into the page log and
title). Handler: logging-only behind `TESSERA_DRAG_PROBE=1`, returns 0
(allow) for every drag type.

**Live-verified (synthetic mouse drags, isolated profile):** link drag
into the drop zone fired `on_drag_enter` once (`link=true`, mask=19,
link URL correct) and the page `drop` event received
`text/plain,text/uri-list,text/html` with the link URI;
text-fragment drag fired `fragment=true` and dropped the exact
`text/plain` payload. Internal drags therefore behave identically
with the handler present and returning 0.

**Not exercised live:** OS file drag from Explorer into the page —
automation window management (Explorer buried under other full-screen
windows despite topmost positioning) defeated the synthetic cross-window
drag within its timebox; temp files cleaned up. The file branch takes
the same `on_drag_enter` path (`is_file`/file_name logged under the
probe flag) and the policy is allow-all, so no filtering decision
depends on it. Dragging page content *out* to other apps was likewise
not automated.

**Policy:** allow all drag types into web content in M1 (links, text,
files) — no type filtering, since nothing misbehaved. The handler
makes that an explicit, logged decision rather than an unwired
default. Revisit only if a concrete harmful drag case appears.

## M1 Task 9: OnOpenURLFromTab (ctrl/middle-click) + download reservation cleanup (2026-12-19)

Research-derived (`docs/research/CEF_INTEGRATION.md` §1 #2): ctrl+click
and middle-click intents do not reach `on_before_popup`; without
`OnOpenURLFromTab` they silently navigated the current tab (probed in
Task 1). Implemented on the existing `CefRequestHandler`: dispositions
3–6 with a user gesture allocate a tab id, register popup shared state
(`create_posted=false` — the shell create path builds the browser after
adoption, unlike CEF-created popups), notify the shell to adopt the tab
in the opener's Space (background for disposition 4, foreground
otherwise), and return 1 to cancel the same-tab navigation. All other
dispositions, non-gesture calls, empty URLs, and shutdown return 0
(proceed in source). Shared registration factored into
`register_popup_shared_state` used by both paths.

**Live-verified:** ctrl+click and middle-click on the probe
`target=_blank` link both logged `disposition=4 gesture=1`, left the
source tab untouched, and produced two background tabs that loaded the
echo page on activation.

Download reservation cleanup (`CEF_INTEGRATION` §8.4): reserved paths
are tracked by download id (owning tab + path). Terminal
canceled/interrupted updates delete the reserved file; completed
downloads keep theirs. **Live-verified** with a throttled local server:
killing the server mid-download fired `interrupted=true` and removed
the reserved file. Tab-close path probed separately: CEF silently
aborts downloads on browser destruction (server saw the connection
abort, no terminal callback ever fires), so `on_before_close` also
deletes still-reserved files for the closing tab — re-verified live
(slow download + Ctrl+W leaves no reserved file behind).

Independent-review fixes applied before commit: the gate is a pure
predicate (`open_urlfrom_tab_action`, unit-tested matrix) where a
refused new-tab intent cancels (1) instead of proceeding in the source
tab; the waker send result is checked with registration rollback;
download registry keys are (tab, id) and deletions verify the file's
creation-time identity so a user-replaced file is never unlinked.

## Post-M1 hardening Task 1: was_hidden removal, debug log severity, privacy captions (2026-12-19)

Research-derived (`CEF_INTEGRATION` §6/§8.6, `IMPLEMENTATION_OPPORTUNITIES`
#8, `CEF_PRIVACY_SECURITY` §8.1). Pinned-header verification
(cef-dll-sys bindings line 26977): `was_hidden` is "only used when
window rendering is disabled" — Tessera is windowed, so both call sites
(`CloseTabTask` hide path, `apply_tab_window` visibility branch) were
no-ops; `SW_HIDE` remains solely responsible for hiding. Calls removed;
the tessera-cef-integration skill invariant corrected to match.
`log_severity` is now `WARNING` under `debug_assertions` (CEF writes
`debug.log` beside the executable on Windows; verified present after a
debug run) and stays `DISABLE` in release. The three privacy captions
(third-party cookies, HTTPS-first, fingerprinting) now end with "Not
enforced yet." — the section already disclosed policy-only status, the
captions now say it per-row. Live-verified: page load, tab switch to
Settings and back, and tab close all hide/show/reveal cleanly with no
orphaned child HWND; clean exit.

## Post-M1 hardening Task 2: browser-creation retry reliability (2026-12-19)

Audit-first design (repository-researcher traced every write to
`SharedState.error`/`create_posted`): a synchronous create failure set
`error` but left `create_posted=true`, and both the `create_browser`
early-return and the reconcile gate keyed off the shared load-`error`
slot — so no user action (reload, new URL, tab switch) could ever retry
creation; the tab wedged on "Starting CEF..." forever.

Fix: a dedicated `create_error` field, separate from load `error`.
`create_browser` no longer early-returns on load errors; synchronous
failure and missing-browser/host successes-nowhere paths set
`create_error` and reset `create_posted=false`; the reconcile gate is
the pure predicate `should_create_browser(create_posted, created,
has_create_error)` (unit-tested matrix incl. retry-after-clear).
`create_error` clears only on explicit user actions — navigate branch,
reload — and on successful `on_after_created` (which now also clears
stale load `error`) and `on_before_close`, giving at most one retry per
user action with no per-frame loop. `on_load_error` gained the same
`!closed && tab_url_matches` guard as `set_tab_error`. Paint shows
"Could not create page: …" for create errors ahead of load errors.

Live-verified: normal creation/load unchanged; load-error page
(ERR_UNSAFE_PORT) renders; recovery navigation and reload paths behave
identically to the pre-fix release binary (discriminating test: the
shipped `bin/` exe shows the same post-error-page navigation
non-recovery — a pre-existing Chromium-frame behavior unrelated to
this change, recorded here so it is not mistaken for a regression).
A synchronous CEF create failure itself could not be forced live;
retry eligibility is covered by the predicate tests and the
reset-on-failure code paths. Review fix: the host-`None`
`on_after_created` path registers the (hostless) browser as created
instead of flipping it retry-eligible — flipping would let reconcile
build a second browser beside the orphan, whose later
`on_before_close` would evict the live entry and corrupt the shutdown
count. The synchronous-failure stamp is also guarded by `!created`,
and `on_load_error` treats an empty failed URL like an absent one.

## Post-M1 hardening Task 3: single-instance protection (2026-12-19)

Research-derived (`IMPLEMENTATION_OPPORTUNITIES` #7, `CEF_PRIVACY_SECURITY`
§7). Design from specialist investigation of the pinned windows-sys 0.61
and CEF 158 bindings: a named session mutex is the gate —
`CreateMutexW(null, FALSE, "Local\\Tessera.SingleInstance")` with
`GetLastError()` captured immediately after; `ERROR_ALREADY_EXISTS`
means a live instance owns it, a null handle is a genuine failure
(startup aborts rather than running unsingletoned). Existence-only
detection (no ownership wait) means `WAIT_ABANDONED` cannot occur and a
crashed primary leaves no stale lock. The guard is an RAII handle held
by a named binding in `main()` for the process lifetime, acquired
after CEF helper preflight (helpers bypass entirely) and before any
CEF initialization or profile access — a second launch therefore
never initializes a second CEF singleton against the shared
`root_cache_path`. Deviation from the hybrid recommendation: window
activation uses hardened `EnumWindows` matching by executable image
path (`QueryFullProcessImageNameW`, immune to the dynamic tab-title
window text) instead of CEF's `on_already_running_app_relaunch`
transport, avoiding the initialize-before-window startup restructure;
the CEF callback remains unwired documentation for a future
packaging pass. New windows-sys features (same crate, no new
dependency): `Win32_System_Threading`, `Win32_Security`. Raw calls
live in `platform/single_instance.rs` (`#![allow(unsafe_code)]` with
per-block SAFETY comments); `main.rs` stays deny-unsafe.

**Live-verified:** instance A launches normally; instance B (same
profile) exits within seconds with no window and no CEF startup errors
while A stays alive and responsive; after A closes cleanly, a fresh
instance C launches and loads pages normally; no leftover processes.
Mutex squatting by another local user and elevated/non-elevated
instance mixes remain documented residual risks.

Independent-review fixes applied before commit: activation matching
was narrower than the session-wide mutex (exact exe-path only) — now
two-tier (exact normalized path, then exe file name + Tessera title
suffix) with a title gate in both tiers so CEF's invisible helper
windows cannot win matching; console windows are skipped by class;
the image-query buffer grows on `ERROR_INSUFFICIENT_BUFFER` with
clamped slicing; `SetLastError(0)` precedes creation; missed
foreground rights fall back to taskbar flashing; a same-process
double-acquire unit test covers the gate (skips gracefully when a
real instance is running). Re-verified live after fixes: minimized
primary restored by a same-path second launch and by a cross-path
copy launch (both secondaries exit silently, primary stays alive).

## Post-M1 hardening Task 4: certificate details from ssl_info (2026-12-19)

`on_certificate_error` previously discarded `_ssl_info` and reported
only the numeric code. It now extracts the presented certificate via
the pinned bindings (`Sslinfo::x509_certificate` →
`X509Certificate::subject/issuer` display names via
`X509CertPrincipal::display_name`, expiry via `valid_expiry`) and
includes `subject: …; issuer: …; expires: YYYY-MM-DD` in the error
message and probe log. Absent/empty fields are skipped; nothing about
displaying details implies validation (the request is still canceled
by Tessera exactly as in Task 4 of M1).

Binding trap found live: the safe wrapper `time_from_basetime`
clones its out-param, converts the clone, and never copies back — the
caller's `Time` stays zeroed while returning success (verified:
rc=1, fields 0). `basetime_ymd` therefore calls the sys-level
`cef_time_from_basetime` directly (SAFETY-commented). The raw expiry
value itself was correct all along.

**Live-verified:** self-signed local HTTPS → probe line
`details=subject: 127.0.0.1; issuer: 127.0.0.1; expires: 2026-12-20`
(matching the generated cert's real expiry instant in UTC); valid-cert
load (example.com) unaffected with no handler invocation.

## M1 Task 10: Sandbox spike — feature+flag flip is NOT sufficient (2026-12-19)

Spike per `docs/research/CEF_INTEGRATION.md` §8.1: enabled cef's
`sandbox` feature (`default-features = false, features = ["sandbox"]`,
which defines `USE_SANDBOX` for the cef-dll-sys wrapper build) and set
`no_sandbox = 0`. The wrapper rebuilt successfully (~2 min, VS-bundled
cmake on PATH) and the app launched and loaded pages normally in an
isolated profile.

**Decisive negative result:** every child process command line still
carried `--no-sandbox` (gpu-process, network/storage utility processes,
all renderers — inspected via Win32_Process in the running instance).
Without the bootstrap.exe launch path (client DLL loaded by CEF's
prebuilt bootstrap, forwarding `sandbox_info` — the `bundle-cef-app`
layout since M138), Chromium detects no sandbox token and disables the
sandbox regardless of the embedder setting. The windowed single-exe
architecture (helpers re-executed from the same binary via
`execute_process`) is therefore incompatible with sandboxed children
as-is.

**Decision:** spike reverted (feature off, `no_sandbox = 1` restored —
shipped behavior unchanged). Enabling the sandbox for real is a
packaging restructure: split the app into a client DLL plus
`bootstrap.exe` entry (cef-rs `bundle-cef-app` builds that pair),
re-verify every handler/flow under it, and only then remove
`no_sandbox`. Recorded for M6/R2; do not claim sandbox coverage until
child command lines show no `--no-sandbox`.

## Post-M1 hardening Task 5: OnBeforeBrowse probe (2026-12-19)

Added a logging-only `on_before_browse` to `CefRequestHandler`:
always returns 0 (allow), never mutates the read-only request. When
`TESSERA_REQUEST_PROBE=1` it logs tab, main-frame flag, user gesture,
redirect flag, raw transition type, resource type, method, scheme
and URL (control chars flattened). Pure helpers `url_scheme` /
`before_browse_probe_line` carry unit tests. No allowlist or blocking
behavior was added.

**Live evidence** (probe lines; transitions are raw `cef_transition_type_t`):

- Omnibox typed nav: `main=true gesture=0 transition=33554433`
  (TT_EXPLICIT | TT_DIRECT_LOAD_FLAG) `resource=0`.
- In-page link click: `gesture=1 transition=0` (TT_LINK).
- Toolbar reload: `gesture=0 transition=8` (TT_RELOAD).
- Server redirect (301 directory): second request with `redirect=1`,
  transition unchanged.
- Meta refresh: `redirect=0` but `transition=1073741824`
  (TT_CLIENT_REDIRECT_FLAG) — the `is_redirect` param alone does not
  cover client redirects; check the transition qualifier too.
- `window.open` popup: fires in the new popup tab's handler
  (`gesture=1 transition=0`), so per-tab handlers see popup navigations.
- Subframe loads also fire it: `main=false resource=1 transition=3`
  (TT_AUTO_SUBFRAME, observed on a DuckDuckGo iframe). Any future
  policy must decide explicitly whether subframes are in scope.
- Downloads do NOT fire it: a `<a download>` click produced no line
  (the file downloaded normally; downloads stay with the download
  handler).
- `view-source:` typed nav: CEF strips the scheme before this
  callback — the request URL is the inner `http://…` URL with a
  normal-navigation transition. OnBeforeBrowse cannot distinguish
  view-source from a plain navigation by URL.
- `mailto:` link click: fires as an ordinary main-frame navigation
  (`scheme=mailto`, `gesture=1`); nothing handed off to a mail app
  (no mail process appeared) and the tab ended on the resulting
  error page. This is the choke point where a future scheme policy
  could block external protocols before CEF acts on them.
- Typed `mailto:…` never reaches CEF: the omnibox layer turns it into
  a search (`https://duckduckgo.com/?q=mailto%3A…`). Typed
  `tessera://settings` is an internal page, also no CEF navigation.

Incidental (pre-existing, not Task 5): omnibox navigation out of the
mailto error page and out of a view-source page did not navigate the
CEF page (same wedge class as the Task 2 error-page bug); a fresh tab
worked. Probe instance exited cleanly afterwards.

## Post-M1 hardening Task 6: finite shutdown — harness-verified (2026-12-19)

Current sequence (`Runtime::drop` → `CefEngine::shutdown`):
1. `ENGINE_SHUTTING_DOWN = true`; mark every tab `closed`.
2. Post one `CloseTabTask` per tab to CEF's UI thread →
   `host.close_browser(1)` (force; JS unload prompts skipped;
   no-op for tabs with no browser/host).
3. Main thread waits ≤2 s for the expected `do_close` count
   (`DO_CLOSE_COUNT`, one per tab — see bounded-latency note below)
   or `OPEN_BROWSERS == 0`, whichever first.
4. Destroy the winit parent HWND (destroys CEF child windows, which
   drives `on_before_close` on CEF's UI thread while the main thread
   is blocked — `do_close` returns 1, so the app owns teardown).
5. Wait ≤5 s for `OPEN_BROWSERS == 0`; then `cef::shutdown()`
   (once, via the `SHUTDOWN_DONE` guard). If browsers remain after
   5 s: log + `process::exit(0)` without CEF shutdown (the bounded
   last resort — `cef::shutdown()` with live browsers blocks forever).

Known bounded latency: step 3 expects one `do_close` per *tab*,
including tabs whose browser was never created (failed creation,
internal pages), whose `CloseTabTask` returns without `do_close`.
The unreachable quota normally doesn't matter — the loop also exits
on `OPEN_BROWSERS == 0` — but with an orphan/hostless browser
keeping `OPEN_BROWSERS > 0` it can burn the full 2 s. A
snapshot-`min(tabs, open)` fix was tried and reverted on review:
the non-atomic snapshot makes late-created browsers (created after
the snapshot, before their tab is marked closed) miss the quota,
trading a narrow latency case for an early-parent-destroy race.
Bounded 2 s latency kept deliberately; revisit only with a
lifecycle-driven (not snapshot-driven) wait.

Lifecycle notes (pinned headers): `try_close_browser()` is
`close_browser(false)` + a status return reflecting whether close
will be delayed (JS unload handlers pending); our Alloy `do_close`
returning 1 already puts
teardown ownership on the app, and app-shutdown force-close is the
intended semantic (window close already requested by the user), so
`CloseTabTask`'s force close stands. `is_ready_to_be_closed` matters
for mandatory-close partial states; with `do_close == 1` + parent
destroy, step 4 is our mandatory-close completion.

Repeatable harness: `docs/prototype/shutdown-harness.ps1`
(launch → WM_CLOSE cycles per live-browser scenario below; per-cycle
exit path gated on stderr fallback/`startup failed` absence + exit
code 0 + expected navigation/browsers verified via the Task 5 probe).

Scenarios are defined by *live browsers*, not shell tabs (internal
`tessera://` tabs create no browser): single = 0 browsers (gated:
zero `before_browse` tab ids in the probe log), multi = 3 web tabs
= 3 live browsers (gated: ≥3 distinct tab ids), pending = 1 browser
whose navigation to an unroutable host started (gated:
`before_browse` for the URL fired and ≥1 tab id seen; still-in-flight
at close is inferred by construction — the driver returns ~2 s after
Enter, far inside a typical unroutable-connect failure — rather than
proven by a load-state assertion, and a fail-fast nav error before
close would still classify clean).

**Results:** final gated run (on the rebuilt debug binary; `src/` is
unchanged by Task 6) **11/11 clean exits** (no fallback line, no
`startup failed`, exit code 0 via `GetExitCodeProcess`, scenario
gates above met), each ≤0.25 s: single 0.12–0.25 s,
multi (3 browsers) 0.19 s, pending 0.17–0.19 s. Residual inference,
stated honestly: no shutdown-path marker is logged, so
"via `cef::shutdown()`" is inferred from exit-0-without-fallback
plus the scenario gates (strongest for multi, weaker for
single/pending). Earlier ungated runs (22 cycles, same timings)
corroborate; 0 fallback exits and 0 timeouts across every run.

Decision: no shutdown-sequence code change (changing the
`do_close == 1` / parent-destroy model without a failing case would
be risk without evidence; the one candidate fix was reverted, see
above). The 5 s `process::exit(0)` fallback is retained
deliberately: it is the finiteness guarantee. Removing it would
make a genuinely wedged browser hang shutdown forever
(`cef::shutdown()` blocks); keeping a never-taken bounded exit is
the safer finite bound. Re-run the harness after any future
shutdown-path change; investigate first if `FALLBACK-exit`,
`BAD-exit`, or `TIMEOUT` ever appears.

## R0 #3: download safety policy (2026-12-19)

Pure predicate `download_policy(url, sanitized_name)`:
- **Block** — non-download schemes (`javascript:`, `mailto:`,
  custom app schemes, empty) refused in `can_download` (return 0).
  Allowed: `http`, `https`, `blob`, `data`, `file`.
- **SaveAs** — executable/script extensions (exe, msi, bat/cmd,
  ps1, vbs/js family, jar, dll/sys, lnk, hta, inf, msc, ~28 total,
  case-insensitive, final extension) route to the native Save-As
  dialog via `callback.cont(path, show_dialog=1)`. No reservation
  file is created and nothing is written until the user confirms a
  destination; canceling the dialog cancels the download.
- **AutoSave** — everything else keeps the M1 behavior (sanitized,
  atomically reserved unique name in Downloads).

Unit tests cover the scheme/extension matrix incl. uppercase and
double extensions. **Live-verified:** `safe.txt` auto-saved
(complete=true, 28 bytes in Downloads); `fake.exe` produced the
Save-As dialog prefilled with `fake.exe` (probe `policy=save-as`),
Esc-cancel → `canceled=true` and no file written; blob `.txt`
download regression passed (auto-save, complete=true).

Residuals, honestly: policy is name/scheme-based only (no MIME or
content sniffing; extensionless downloads auto-save); CEF did not
stamp a Mark-of-the-Web `Zone.Identifier` stream on the saved test
file, so MOTW protection is absent — the Save-As gate is the
mitigation for executables, and a Downloads UI (R3) should revisit
both. The dialog ignores our suggested directory (opens at the
profile folder) but honors the file name.

## R1 (M2): SQLite profile store + session persistence (2026-12-19)

`core/storage.rs` — rusqlite 0.38 (bundled SQLite), `profile.db`
beside `settings.json` (`%APPDATA%\Tessera\`), WAL + synchronous
NORMAL, schema v1 via `PRAGMA user_version` (newer versions refused):
`visits` (+ standalone FTS5 `visits_fts`, written in the same
transaction), `bookmarks` (unique URL, upsert), `downloads`,
`permissions` (host × kind[general|media] × granted/denied masks —
tri-state per bit; mixed masks prompt again), `session` (single-row
JSON blob). Search: FTS5 MATCH with quoted terms, LIKE fallback so
CJK/Arabic substrings still find visits (unit-tested both scripts).
All DB access is main-thread only; CEF threads queue terminal
download records for the shell to drain.

Wiring: committed navigations record history once per (url,title)
at the existing sync point; session saves on committed navigation
and in `Runtime::drop`, restores at startup (corrupt/blob-v99 →
starter session; restored web tabs get browsers lazily via the
existing reconcile). History page (search box + clickable rows),
Bookmarks page (Ctrl+D toggles, Remove buttons), Downloads page
(list + Open folder) replace the placeholders. Remembered permission
answers persist and are consulted before prompting (memory first,
then DB; empty origin never persisted or auto-answered).

**Live-verified:** example.com visit recorded and listed on
`tessera://history`; Ctrl+D bookmark persisted (shell-focus;
page-focused Ctrl+D goes to the page under the existing focus
model, like other shell shortcuts); downloaded `safe.txt` listed
`complete` on `tessera://downloads`; after relaunch the previous
active tab (Downloads) and all DB content were restored. 76 unit
tests pass (8 new storage + session blob round-trip/garbage cases).

Private request contexts (#10) landed after R1 core (see below).
Clear-browsing-data and import/export likewise not yet built. Test
artifacts were removed from the real profile dir after verification
(the known-folder `APPDATA` is not overridable, so live tests write
the real `profile.db`).

## R1 #10: private tabs with ephemeral request context (2026-12-19)

Ctrl+Shift+N (also forwarded from page focus) opens a private tab:
`Tab.private` + engine `SharedState.private`, applied before browser
creation via a pending-private set in the engine (registration may
lag a frame). `create_browser` passes a shared singleton
`cef_request_context_create_context` (empty cache path,
`persist_session_cookies = 0`) for private tabs — cookies/cache/
storage live only in memory for that context. Private tabs are
excluded from history recording, bookmarks (guarded with a toast),
download recording/active-tracking, and the session blob (filtered
at serialize time with active-index remap). Popups inherit privacy
from the opener (both CEF-created and shell-intercepted paths).
Tab strip shows a "· private" suffix.

**Live-verified (bundled build):** Ctrl+Shift+N → tab badge visible,
example.com loads in the private tab, `visits` table stays empty,
and the persisted session blob after close contains only the six
starter tabs (private tab excluded). 80 unit tests pass (incl.
private-exclusion round-trip).

## R2: navigation scheme allowlist in on_before_browse (2026-12-19)

`browse_scheme_allowed` permits http/https/file/data/blob/about for
main-frame and subframe navigations alike; everything else
(mailto:, tel:, custom schemes, unknown/empty) returns 1 (cancel)
from `on_before_browse` before CEF acts. Probe logging gains a
`before_browse_blocked` line. Pure predicate unit-tested.

**Live-verified:** mailto link click → probe shows the request,
then `before_browse_blocked scheme=mailto`; page title/content stay
on the probe page (previously the tab navigated to the mailto error
view). HTTPS link click immediately after loads normally.

## R2: find bar, zoom, print (2026-12-19)

- **Find:** `CefFindHandler` stores (active ordinal, count) into
  `SharedState`; `FindTask`/`StopFindTask` drive
  `host.find`/`stop_finding` on the UI thread. Shell: Ctrl+F opens a
  chrome top-panel strip (it cannot overlay the native CEF child —
  MISTAKES 48), text edit with prev/next, live count, Enter = next,
  Esc = close + clear selection. Counts sync via `ActiveViewState`.
- **Zoom:** per-tab CEF level (`Tab.zoom_level`, persisted in the
  session blob, clamped ±4 on restore), Chrome percent steps
  (25…500) via pure `zoom_step_level`/`zoom_percent_for_level`
  helpers (unit-tested). Ctrl+=/Ctrl+−/Ctrl+0 adjust + toast; the
  level is applied once per (tab, level) on activation (CEF zoom is
  per-browser).
- **Print:** Ctrl+P posts `host.print()`; `CefPrintHandler` uses all
  defaults (native dialog/job flow).

**Live-verified:** find "documentation" on example.com → bar shows
query + `0/2` with both matches highlighted in-page; Ctrl+= twice →
page reflows to 125%, Ctrl+0 resets; Ctrl+P opens the native print
dialog (this machine has no usable printer, so the dialog itself
reported "selected printer not available" — flow verified, printing
not). Closing the app while that modal dialog is open stalls
shutdown until the dialog is dismissed, then exits cleanly
(MISTAKES 49). Shortcuts follow the existing focus model: with the
page focused they go to the page (MISTAKES 47).

## R2: GPU attempt + crash reporting + sandbox (2026-12-19; sandbox completed same day)

- **GPU:** `--disable-gpu` is now appended only when
  `TESSERA_DISABLE_GPU=1`. Live probe: without the flag the
  `--type=gpu-process` child stays alive (no `--disable-gpu` on its
  command line) and the restored example.com page renders correctly
  at 175% zoom. The historical `0x80000003` GPU-helper failure does
  not reproduce with CEF 158 on this machine; the env switch remains
  as the documented fallback for machines where it does.
- **Crash reporting:** `crash_reporter.cfg` is written beside the
  exe at init when missing (`ProductName=Tessera`, `AppName=Tessera`,
  20 MB / 5 day caps, **no ServerURL — dumps stay local** under
  `%LOCALAPPDATA%\Tessera\User Data`). Live probe: a
  `--type=crashpad-handler` child spawns on startup. A forced
  renderer crash was not exercised (no safe in-app trigger; the
  scheme allowlist blocks `chrome://crash`).
- **Sandbox: DONE (same day, after fetching the cefsimple example
  from tauri-apps/cef-rs).** Restructure mirrors upstream: crate is
  now lib (`tessera_browser`, cdylib+rlib) + thin bin; lib exports
  `RunWinMain(instance, cmdline, show, sandbox_info)` which forwards
  to the former `main` body (`app::run_app`) with `sandbox_info`
  stored and threaded through `execute_process` and `initialize`;
  `sandbox` is a default feature (`cef/sandbox`) mapping to
  `no_sandbox = 0` (`--no-default-features` builds the plain binary
  with `no_sandbox = 1` as escape hatch). Bundle assembled by
  `docs/prototype/bundle-sandbox.ps1` (mirrors bundle-cef-app's
  `copy_app`: CEF `bootstrap.exe` renamed `tessera_browser.exe` +
  `tessera_browser.dll`/.pdb + runtime + manifest) because the
  upstream tool's cef-package rebuild hits the cmake PATH issue in
  this environment. **Live-verified (debug and release bundles):**
  child command lines for gpu/utility/renderer processes contain
  **no `--no-sandbox`**; shell window renders with the restored
  session tab; clean shutdown via WM_CLOSE with no leftover
  processes. (Interactive navigation typing was not completed under
  the bootstrap layout — the screen driver cannot find/focus the
  bootstrap-hosted window; rendering uses the same CEF paths as the
  plain binary.) The single-instance gate
  still runs after `execute_process`, so helpers never contend for
  the mutex. Dev workflow: `cargo build` produces placeholder bin +
  DLL; launch via `target\bundled[-release]\tessera_browser.exe`
  (harness scripts updated accordingly).

## R4a steps 1-3: schema v2 + archive-on-close (2026-12-19)

- **Schema v2**: `archive(id, url, title, space_name, closed_at_ms)`
  (no index - prune/list order by id) and `meta(key, value)`. v1→v2
  migration runs in one transaction; the fresh-create DDL is the
  v1 set plus the same additions. Archive rows are bounded to the
  newest 2000 (insert + prune in one transaction).
- **Archive-on-close**: user close (`close_tab_at`) and page-initiated
  close (`handle_page_closed_tab`) snapshot the tab before removal
  and archive non-private web tabs. Private tabs are never archived;
  internal pages/blank are skipped in storage.
- **History page** gains a "Recently closed" section (newest 50) with
  Restore buttons that navigate the active tab to the URL.

**Live-verified (debug bundle against a backup of the real v1
profile):** migration to schema 2 preserved all 28 visits; a normal
tab close archived `https://example.com/` (Studio); a private tab
close added no archive row and no visit row. 83 unit tests pass.

## R4a steps 4-8: auto-archive, discard, pin (2026-12-19)

- **Activity tracking**: `Tab.last_active_ms` stamped on activation
  and committed navigation (touch in `select_tab`/lifecycle pass);
  `Tab.pinned` persisted in the session blob; context menu gains
  Pin/Unpin tab; the tab strip shows `· sleeping` / `· private` /
  `· pinned`.
- **Pure predicates** in core: `should_auto_archive` /
  `should_discard` with exemptions (active, private, pinned,
  audible, in-split; already-discarded; unknown activity).
  Thresholds come from the Memory Saver setting: Relaxed 2h/24h,
  Balanced 30m/12h, Aggressive 5m/1h. Auto-archive reuses the
  `archive_closing_tab` path and never closes the active tab.
- **Discard**: engine-side `discard_tab` marks `SharedState.discarded`
  and posts the existing close task (browser closed, tab kept);
  `on_after_created` clears the flag, so recreation on next
  activation (existing reconcile create path) restores the page.
  Audibility comes from `CefAudioHandler` stream callbacks into
  `SharedState.audible`, synced to the session tab (the exemption).
- **Idle-frame fix** (MISTAKES 52): with >1 tab, `ui()` ends with
  `request_repaint_after(1s)` so the policy fires while idle.

**Live-verified (debug bundle, temporary 15 s thresholds):** two
loaded tabs → renderer count dropped 3→1 with no input (discard
fired); clicking the sleeping tab recreated its browser (back to 2
renderers, page reloaded). Audible exemption is unit-tested via the
predicate; the AudioHandler wiring is code-verified (no live audio
page exercised).

## R3: adblock enforcement + downloads UI completion (2026-12-19)

**Adblock (`adblock` 0.13.9, network blocking only):** bundled
EasyList snapshot (`assets/easylist.txt`, 2.18 MB fetched
2026-12-19 from easylist.to; an `easylist.txt` beside the exe
overrides it for updates). Engine parsed once at init, serialized
cache (`easylist.bin`) in the CEF cache dir. `CefResourceRequestHandler`
installed per request only while enabled (disabled = CEF default
handling untouched); navigations always continue; matched
subresources get `RV_CANCEL` and increment the session counter shown
in Settings → Privacy ("Blocked this session: N", only counted on
actual cancels). The existing `block_ads_trackers` setting (default
on) drives the engine switch per frame. Cosmetic filtering is not
wired (network rules only — say so plainly). **Live-verified:**
local probe page's `pagead2.googlesyndication.com` script and
`tpc.googlesyndication.com` image canceled (probe lines + counter
3 in settings); toggling the setting off produced zero new blocks;
toggling back on restored the saved setting.

**Downloads UI:** in-progress downloads tracked engine-side
(latest `DownloadItemCallback` + record per (tab,id)); the
Downloads page shows live progress (received/total), Pause/Resume
toggle, and Cancel for active rows, terminal DB records below with
Open Folder. Pause/resume/cancel run via a UI-thread task calling
the CEF callback. **Live-verified** against a trickling local
server: pause froze the byte count (Resume button appears), resume
continued to completion, cancel-from-paused → `canceled=true` and
the partial file was removed.

**Print/drag policies (defined, mostly CEF defaults):** print =
Ctrl+P → `host.print()` native dialog (verified; modal dialog
blocks shutdown until dismissed, MISTAKES 49). Drag-in (OS files /
text into page) and drag-out keep CEF/Chromium defaults — no custom
drag handler policy beyond M1's internal-drag/tombstone handling;
OS file drag was not exercised live (automation limits) and remains
default Chromium behavior, documented as such rather than claimed
tested.
