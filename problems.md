# Problems — Tessera (living list)

Tracker for bugs, missing features, and verification gaps found during
live testing and analysis. Update as issues are found/confirmed/fixed.
Newest entries on top. Statuses: `open` · `confirmed` · `fixed` ·
`wontfix/blocked`.

---

## 2026-12-26 - Drag-drop extension install deferred (Task 8)

### Settings → Extensions install is file/folder picker only
- **Status:** open (deferred, not blocking)
- **Found:** Task 8 implementation (2026-12-26).
- **Gap:** The Extensions panel installs packaged extension files
  (`.crx`/`.xpi`/`.zip`) and unpacked folders through native
  file/folder pickers. Dragging a file or folder onto the window does
  not install an extension yet.
- **Why deferred:** the existing window drop path is wired to tab drag
  reordering (`shell/sidebar.rs`), and extending it safely needs a
  separate external-file-drop handler in the GPUI root plus CEF
  child-window drop routing, which is beyond the trivial panel slice.
- **Follow-up:** add a dedicated extension-drop target when external
  file drop lands; keep tab reorder untouched.

## 2026-12-25 - Clicking the search bar instantly shows `tessera://newtab` (owner report)

### Search-bar click instantly displays `tessera://newtab`; no Zen-style centered search
- **Status:** fixed (2026-12-25)
- **Found:** 2026-12-25, owner live use + screenshot
  `{C17BB126-...}.png` (Zen Browser reference).
- **Repro:** open a new tab → click the search/omnibox bar → it
  instantly shows `tessera://newtab`, which interferes with trying to
  type anything. It also edits in place in the sidebar pill.
- **Root cause:** `focus_omnibox` and `sync_omnibox_to_active_tab` in
  `shell/mod.rs` always seeded the omnibox `InputState` with
  `session.active_url()`, which is `tessera://newtab` on a fresh tab,
  and `shell/sidebar.rs` rendered that editor inline in the sidebar.
- **Fix:** internal `tessera://` URLs now seed an empty field
  (`omnibox_seed_text`), the placeholder is `Search...`, and the
  sidebar search pill stays a pill (inline editor removed). Focusing
  opens a Zen-style **centered search overlay** over the page area
  (`render_omnibox_overlay` in `shell/mod.rs`): rounded card, large
  search field, ranked existing suggestions with icons and trailing
  labels (`Switch to Tab` for open tabs, host for bookmarks/history,
  `Enable feature` for catalog discovery rows); clicking a
  `Switch to Tab` row activates the open tab by URL
  (`activate_tab_by_url`). CEF panes are hidden while the overlay is
  open (`reconcile_inputs`). Escape priority is overlay → welcome →
  find; backdrop click dismisses; Enter navigates (or enables a
  discovery row / switches tab); blur restores CEF.
- **Verification:** isolated copy `prototype/tessera-fix-omnibox`:
  `cargo fmt --check` pass; `cargo clippy --offline --all-targets --
  -D warnings` pass; `cargo test --offline` **130 passed / 0 failed**
  (6 new tests: clean seed, CEF hide/restore, Escape routing,
  overlay Enter, Switch-to-Tab activation, suggestion row
  icons/labels). Release sandbox build + bundle pass. Live isolated
  launch (own profile `%TEMP%/opencode/tessera-fix-omnibox-profile`,
  `TESSERA_BACKDROP=opaque`, own PID 19532 in `OWNER-PID.txt`;
  temporary unique single-instance mutex name in the isolated copy
  only so the already-running shared-profile Tessera stayed
  untouched): clicking the sidebar search pill on New Tab opens the
  centered card with clean `Search...` (no `tessera://newtab`),
  typing `new` shows the `New Tab` row with arrow icon + `Switch to
  Tab`, clicking it closes the overlay, Esc and backdrop clicks
  dismiss, WM_CLOSE exits 0 with no process leftover. Captures:
  `%TEMP%/opencode/omnibox-fix/live-out2/01-welcome.png` …
  `09-after-backdrop-click.png`.
- **Limits / not live-verified:** the fresh profile had only the New
  Tab entry, so bookmark/history rows and switching between populated
  tabs are covered by unit tests, not live data; `reader` has no
  catalog feature (`enableable_disabled_features` returns empty for
  it), so the `Enable feature` row was unit-tested, not
  live-captured.

## 2026-12-25 — IME live test (owner screenshot: literal `kon`, no candidates)

### Japanese IME composition never engages in the address bar
- **Status:** verified-ok — not a Tessera defect (OS Japanese IME was in
  direct/A mode); resolved-as-environmental 2026-12-25.
- **Found:** 2026-12-25, owner screenshot `{2C3CCC3F-...}.png` —
  omnibox focused (orange ring), typed `kon`, text stays literal
  Latin, no composing underline, no candidate window.
- **Environment:** Microsoft Japanese IME installed (`ja` +
  IME keyboard, tray menu shows Hiragana/IME Pad/etc.). Omnibox is
  gpui-kit's `Input` (now the centered overlay in `shell/mod.rs`
  `render_omnibox_overlay`).
- **Live A/B on current centered overlay (`c8b6774`, isolated copy):**
  in a fresh process the first omnibox focus has Win32
  `ImmGetOpenStatus == 0` (direct/A input) and typing `kon` leaves
  literal `kon` — matching the owner screenshot. Toggling the OS IME
  open (`Alt+~`) sets `open=1`; the same window then composes
  underlined `こん`, Space converts to `紺`, Enter commits, and a
  second Enter navigates to DuckDuckGo results for `紺` (`duckduckgo.com`,
  tab `紺 at DuckDuckGo`). The open state persists across omnibox
  close/reopen and navigation.
- **Parity / root cause:** stock WinForms `TextBox` on this host
  behaves identically in a fresh process (`has_ctx=1 open=0`, literal
  `kon`; after `ImmSetOpenStatus(1)` it composes/converts/commits).
  `ImmAssociateContextEx(hwnd, NULL, 0)` followed by `IACE_DEFAULT`
  preserves `open=1`, so GPUI's IME enable/disable association is not
  the cause. Upstream `gpui_platform_windows 0.3.0`
  (`events.rs:698-726`) wires IME association/notifications and
  `gpui-kit`'s `Input` receives composition correctly once the OS IME
  is open. This host's fresh-process default is direct/A (tray shows
  `A`, not `あ`), which is why the first `kon` stays Latin.
- **Owner workaround / check:** make sure Microsoft Japanese IME is
  in Hiragana input mode (tray shows `あ`; `Alt+~` toggles it, or
  pick Hiragana from the tray / use `Win+Space` for the Japanese
  keyboard). No Tessera code change is needed or shipped; no
  diagnostics remain in the tree.
- **Evidence:** `%TEMP%/opencode/tessera-fix-ime-HEAD-baseline-kon-literal.png`
  (literal `kon`, `open=0`), `tessera-fix-ime-HEAD-A-open1-kon.png`
  (underlined `こん`), `tessera-fix-ime-HEAD-A-open1-space.png`
  (`紺`), `tessera-fix-ime-HEAD-A-open1-enter-commit.png`,
  `tessera-fix-ime-HEAD-A-open1-enter-navigate.png` (DuckDuckGo
  results), `%TEMP%/opencode/tessera-fix-ime-profile/ime-diag.log`;
  WinForms parity `ime-winforms-probe2.ps1` / `.log`.
- **Limits:** the OS candidate-list popup window was not separately
  captured (inline composition underline, Space conversion, Enter
  commit, and navigation were); Chinese/Korean IMEs and 150% DPI IME
  candidate placement remain untested.

## 2026-12-25 — Right-click page menu renders as full-width top bar (owner screenshot)

### Right-click opens a full-width top menu bar instead of a cursor context menu
- **Status:** fixed 2026-12-25 (anchored GPUI overlay; ported to main
  from isolated worktree commit `0217a92`)
- **Found:** 2026-12-25, owner screenshot `{BA17074A-...}.png`
  (DuckDuckGo search page `kon at DuckDuckGo`).
- **Evidence (before):** right-clicking the page showed a full-width
  horizontal bar pinned to the top of the window — `Page menu: <url>`
  on the left, then `Back · Forward · Reload · Pin tab · Open in split
  view · Duplicate Tab · Close Other Tabs · Forget this site · View
  source · Dismiss` — instead of a small context menu at the cursor.
  The page itself rendered below it.
- **Expected (owner):** a normal cursor-anchored context menu; the
  full-width bar is wrong for a rarely-used action — owner suggests an
  infrequent key (e.g. a Function key) if right-click must stay, or
  move it off right-click entirely.
- **Root cause:** `shell/dialogs.rs::render_prompt_strip` rendered
  every prompt as an in-flow horizontal strip and
  `PendingPrompt::ContextMenu` never read `ContextMenuEvent.x/y`, so
  all rows stacked across the top. CEF already carried `x`/`y`
  (view-relative DIPs); the native CEF child HWND sits above GPUI, so
  a GPUI overlay is only visible while the engine hides the child for
  an active modal.
- **Fix:** `shell/dialogs.rs`: context menu removed from the prompt
  strip; compact panel (240 px, 28 px rows, `theme.popover`, 12 px
  panel / 6.5 px row radii, scrollable rows) rendered as a full-window
  click-away overlay (`render_context_menu_overlay`), placed by
  `place_context_menu(page_origin, click, menu_size, window_size,
  margin)` using `context_menu_page_origin` (measured logical
  page-card origin + letterbox inset). Anchors at the click point and
  shifts left/up at window edges; tiny windows narrow the panel and
  cap its height. `shell/mod.rs`: `UserEvent::ContextMenu` focuses
  root, reconciles engine and notifies; `EngineWake` reconciles after
  `sync_from_engine` so the child returns once CEF resets the modal
  slot; `ContextMenuCancelled` reconciles; Esc (`CloseFindAction`)
  checks `dismiss_context_menu` first (before omnibox/welcome/find);
  click-away layer and row clicks dismiss and restore root focus;
  `take_visible_context_menu` only removes the active tab's request
  (background-tab menus stay queued); replaced the two runtime
  `.expect()` calls in this path with `Option` handling. No engine
  changes, no new dependencies, no `unsafe`.
- **Anchored vs fallback:** real click-anchored placement is used
  (not a rebind or top-strip fallback). Documented limitation: while
  the menu is open the engine hides the native CEF child (existing
  modal contract), so the page area behind the menu shows the GPUI
  placeholder and returns to the live page on dismiss.
- **Verification:** RED first (new tests failed on missing
  `dialogs::place_context_menu`), then GREEN. Isolated worktree gate:
  fmt/clippy clean, **129 passed**. Ported to main and re-gated here:
  fmt/clippy clean, **144 passed** (7 context-menu tests incl.
  `context_menu_geometry_anchors_at_click_and_clamps_to_window`,
  `context_menu_page_origin_accounts_for_letterbox_inset`,
  `dismiss_visible_context_menu_cancels_active_menu_and_restores_focus`,
  `dismiss_visible_context_menu_never_answers_other_prompts`,
  `take_visible_context_menu_skips_background_requests`). Isolated
  live proof (worktree bundle, own PID, clean exit): CEF probe at
  click `(700,500)` → compact panel anchored at the click; Esc
  dismissed and live page returned; second open + TogglePin persisted
  `"pinned":true`; bottom-right click `(2490,1370)` clamped inside
  the 2560x1440 window. Evidence:
  `C:\Users\Me\AppData\Local\Temp\opencode\tessera-fix-menu-live\`.
- **Remaining / unverified:** live proof at 100% DPI only; 150% DPI
  mapping is unit-tested but not live-captured. Main-tree live
  re-check pending a bundle rebuild (running main-profile instance
  untouched).

## 2026-12-25 — 150% DPI live test (owner screenshots)

### Maximized bottom-edge clipping hides sidebar footer
- **Status:** fixed (2026-12-25)
- **Found:** 2026-12-25, owner screenshots `{238ABACF-...}.png`,
  `{A850C98A-...}.png` + live rect measurement.
- **Evidence:** maximized borderless window rect `-7,-7 .. 1714,968`
  vs work area `0,0 .. 1707,960` at 150% DPI (window DPI 144).
  Overlap: 7 px right, 8 px bottom, 7 px top/left. The sidebar
  footer (gear, Space dots, add/downloads) sits at the very bottom
  edge and is obscured by the taskbar when maximized. Reproduced live
  at 150% on 2560x1440: physical window rect `(-11,-11)-(2571,1451)`,
  client `(0,0)-(2560,1440)`, auto-hidden taskbar hidden
  `(0,1438)-(2560,1510)` / revealed `(0,1368)-(2560,1440)` (48 logical
  px thick); a desktop capture with the taskbar revealed showed the
  entire footer hidden behind it.
- **Root cause:** upstream `gpui_platform_windows 0.3.0`
  (`events.rs:779-800`, `handle_calc_client_size`) restores the saved
  client top and adds frame thickness only to the top while maximized,
  never clamping to the work area. Windows also keeps `rcWork` at the
  full monitor while the taskbar is auto-hidden, so the content bottom
  sits under the revealed taskbar.
- **Fix:** new `prototype/tessera-gpui/src/window_clip.rs` trims a
  docked overlapping taskbar band from the monitor work area, computes
  maximized content insets from physical rects + window scale factor
  (mixed-DPI safe, ceiled to whole logical px), and `shell/mod.rs`
  applies them as root padding only while `window.is_maximized()`;
  windowed windows are never inset. Taskbar/monitor geometry uses
  read-only Win32 queries through the existing `windows-sys` dependency
  (features `Win32_Foundation`, `Win32_Graphics_Gdi` added), all
  `unsafe` blocks SAFETY-commented; the upstream crate is not forked.
- **Verification:** RED tests first (5 failing in `window_clip`), then
  `cargo fmt --check`, `cargo clippy --offline --all-targets -- -D
  warnings`, `cargo test --offline`: **137 passed / 0 failed** (9 new
  `window_clip` tests). Own-build isolated live check at 150% maximized
  (own profile, own PID): footer drawn with content bottom at logical
  `912` / physical `1368` (taskbar top), full footer visible above the
  revealed taskbar; synthetic click at footer gear physical `(34,1331)`
  opened Settings; windowed 100% restore rect matched baseline
  `(529,194)-(2081,1297)` with no inset.

### 150% DPI rendering itself
- **Status:** verified-ok (no issue)
- **Evidence:** window DPI reports 144, matching the monitor; text
  and icons are sharp (not bitmap-scaled), no clipping of
  pill/tabs/welcome content in owner screenshots.
- Caveat: system/taskbar overall scale is 100% while the window is
  150%, so relative sizes vs the taskbar look off — expected for a
  per-window DPI test, not a Tessera defect.

---

## Tessera missing / blocked (from CONTEXT.md, carried in)

### Cosmetic filtering — owned by bundled uBlock Origin Lite
- **Status:** fixed/rescoped 2026-12-26 (Task 9)
- Built-in EasyList host-rule injection (`cosmetic_stylesheet`) was removed
  along with the `adblock` dependency and `assets/easylist.txt`. Cosmetic
  filtering and request blocking now run through the bundled uBlock Origin
  Lite extension (DNR rules + content scripts). Per-site ads/cosmetic
  exemptions are handled in the extension popup; Tessera's Shields panel
  toggles only the remaining engine layers (3P cookies, referrer, WebRTC,
  param stripping).

### Extensions runtime
- **Status:** fixed 2026-12-26 (Tasks 5–9)
- Pinned CEF exposes no extension API, so Tessera runs its own local
  WebExtension host (`tessera-extensions`) bridged through the CEF
  prompt transport; Settings → Extensions manages installed extensions.
  Third-party Chrome/Firefox web stores remain unsupported.

### WebAuthn / passkeys, Widevine
- **Status:** blocked by pinned CEF 158 surface / DRM licensing open.

### Horizontal tab bar, Glance/peek
- **Status:** not built. Tabs stay sidebar-only; welcome copy says so.

### In-page autofill UI/capture incomplete
- **Status:** partial — vault + HTTP-auth done; full in-page autofill
  and save-on-submit capture not complete.

### Developer tools live window unproven
- **Status:** blocked — CEF distribution lacks `devtools_resources.pak`;
  no CDP test client.

### Multi-window, installer/updater/signing
- **Status:** not built. Installer choice recorded: **NSIS** (owner,
  2026-12-25). Signing keys are owner-held.

### Screen-reader page tree + shell keyboard focus gaps
- **Status:** wontfix-deferred (owner, 2026-12-25 — low expected usage;
  not planned). No AccessKit page tree; shell keyboard-focus gaps remain
  as an accepted limitation.

### HTML welcome import preview payload not populated
- **Status:** partial — GPUI fallback detector works; the CEF welcome
  page's detected-browser list stays empty, so import steps are
  unreachable in the CEF flow. GPUI overlay kept as fallback (owner
  working on the HTML side).

### SF Pro font distribution paperwork
- **Status:** open with R7 — owner approved SF Pro use 2026-12-25;
  subsetting/licence paperwork still tracked for release.

### Borderless window follow-ups (live checks outstanding)
- **Status:** open — sidebar-hidden CEF top-Y offset, snap-popup
  behavior, mica/mica-alt contrast, bundle exe icon (CEF bootstrap's).
  Drag-over footer-dot highlight shipped (CONTEXT corrected).

### Hardware verification outstanding (owner-gated)
- **Status:** open — Windows Hello live prompts, real-site login
  fills, Windows 10, multi-monitor behavior, live H.264/AAC decode
  (treat as unsupported until measured); Chinese/Korean IMEs untested
  (Japanese IME omnibox composition/conversion/navigation live-verified
  2026-12-25 once the OS IME is in Hiragana mode — see IME entry).
  Verified so far: one Windows 11 machine at 100% scaling + 150% DPI
  window render (above).
- **Codec probe (2026-12-25, owner screenshots): FAIL.**
  `Big_Buck_Bunny_720_10s_1MB.mp4` (H.264) renders only the empty
  grey `<video>` placeholder at `0:00` — no frame, play does nothing.
  The file never decoded, consistent with the documented status:
  H.264/AAC live decode unverified/unsupported in this CEF build.
  Treat H.264/AAC as unsupported until a sample actually plays frame
  + sound.
- Narrator/NVDA owner testing **removed from scope 2026-12-25 by owner**
  (low expected usage). Session accessibility remains partial (no
  AccessKit page tree, shell keyboard-focus gaps) — recorded here as an
  accepted limitation, not a planned fix.
