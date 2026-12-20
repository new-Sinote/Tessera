# Tessera GPUI UI replication brief

Status: **spike-gated**. Do not start the full GPUI rewrite until the
spike exit criteria below pass on Windows. This brief tells an AI agent
(or a human) exactly what "one-for-one" means, which skills to load,
and what must not change.

## 1. Objective

Rebuild Tessera's shell UI in GPUI Kit (`gpui-kit` crate) so that the
result is **functionally one-for-one** with the current egui shell:
same screens, same navigation, same keyboard shortcuts, same dialogs
and their semantics, same settings surfaces, same visual identity
(Pure Black neutral ramp, Geist type, Lucide icons) — while using
GPUI Kit components and GPUI's entity/element model instead of egui
immediate-mode widgets.

"One-for-one" is a behavior contract, not a pixel-diff contract.
Layout may differ where GPUI Kit components dictate (component sizes,
theme tokens), but every user-visible capability, state, and
interaction path of the egui shell must have an equivalent in the
GPUI shell, and any intentional deviation must be listed in the PR
description with a reason tied to the Design Guides.

## 2. Installed skills (load before writing GPUI code)

Globally installed via `npx skills`:

- `longbridge/gpui-kit` → skills `gpui-kit` and
  `gpui-kit-design-guides` ( normative; read the referenced
  `references/coding-guides.md` and `references/design-guides.md`
  files themselves, not summaries).
- `cnwzhu/gpui-skills` → `gpui-init`, `gpui-fundamentals`,
  `gpui-entities`, `gpui-elements`, `gpui-styling`, `gpui-actions`,
  `gpui-async`, `gpui-patterns`, `gpui-testing`,
  `gpui-troubleshooting`, `gpui-code-quality`.

Existing project skills that still apply and must be loaded
alongside: `rust-best-practices`, `ponytail`,
`test-driven-development`, `tessera-ui-design-system`,
`tessera-cef-integration`, `tessera-browser-storage`,
`accessibility`, `unsafe-checker`. Where a GPUI Kit guide conflicts
with a Tessera-specific skill, the Tessera skill wins on product
facts (tokens, copy, CEF rules); GPUI Kit wins on GPUI mechanics.

Non-negotiables from the GPUI skills:

- Never invent an API. Search current GPUI Kit source/docs
  (`https://gpui-kit.com/llms.txt`, per-component `.md` pages) for
  the real signature before using a method.
- One dependency: applications depend on `gpui-kit` alone;
  `use gpui_kit::*;`, layers at `gpui_kit::component`,
  `gpui_kit::base`, `gpui_kit::assets`, `gpui_kit::platform`.
- `gpui_kit::init(cx)` before any component-backed view; one `Root`
  per window via `gpui_kit::open_window(...)`.
- Stable, domain-derived `ElementId`s for repeated elements (tabs,
  history/bookmark rows) — never list indexes.
- No raw hex/rgb colors in app code: semantic theme tokens via
  `cx.theme()` only (see §5 for the Tessera token mapping).
- Controlled components: the view owns the value, components report
  `on_change` intent; no duplicated hidden state.

## 3. What the egui shell contains today (replication source of truth)

Shell code: `prototype/tessera-browser/src/ui/` —
`mod.rs` (3,258 lines: app state, shortcuts, dialogs, context menu,
protocol prompt, toasts, command answering), `content.rs`
(3,411 lines: settings page, history, bookmarks, downloads,
permissions dashboard, sign-ins CSV), `titlebar.rs` (401),
`toolbar.rs` (367), `sidebar.rs` (403), `widgets.rs` (550).

Screens/behaviors that must exist one-for-one:

1. Custom title bar: window controls, tab strip (merge of title +
   tabs), Space switcher, pinned/audible/private indicators,
   tab close, new-tab button.
2. Toolbar: back/forward/reload, omnibox (with autocomplete from
   history/bookmarks, trust/lock indicator, HTTP warning), bookmark
   star, find-in-page bar, zoom controls, menu/settings entry.
3. Sidebar (toggleable): Spaces list with rename, recent/archived
   tabs entry points, navigation to library pages.
4. Content area: embedded CEF child window per visible pane
   (single + split view), shell error page for typed load failures.
5. Internal pages (egui-drawn, no CEF): new tab, settings
   (appearance incl. density + UI zoom steps, performance, privacy:
   history retention picker, network inventory, saved sign-ins with
   CSV import/export, site permissions dashboard with revoke,
   default-browser status, external-protocol copy), history
   (search, retention, per-site clear), bookmarks (folders CRUD,
   grouped list, move-to), downloads (rows with progress,
   open-folder/remove/clear-finished), engine page.
6. Modals/overlays (single-modal-owner semantics, F10): JS dialogs
   (alert/confirm/prompt/before-unload), permission prompts
   (allow once / 1 hour / always / block), external-protocol consent
   (exact URL + target app, Block primary), custom context menu
   (back/forward/reload/pin/split/link/image/edit commands +
   sign-in fill/generate/save rows), toasts.
7. Keyboard: full shortcut map currently in `handle_shortcuts` /
   engine-forwarded shortcuts (Ctrl+T/W/L/B/R/F5, tab cycling,
   find, zoom, print, private window, F6 pane cycle, Esc handling
   per modal). Focus rings, focus-visible-on-keyboard, F6
   chrome→page→chrome cycling must survive.
8. Accessibility: named controls, roles, disabled states not
   focusable, UI zoom setting (0.8–2.0 steps), high-contrast palette
   following the OS, reduce-motion respect.

## 4. Backend seam (frozen — do not modify behavior)

The GPUI shell talks to the existing engine/core exactly as egui
does. Do not change these contracts during the rewrite; adapt the
shell to them:

- `crate::core::*`: `Session`, `Tab`, `Settings` (incl.
  `AppearanceSettings.ui_zoom` + `snap_ui_zoom`), storage
  (`ProfileStore`), vault, protocol policy, csv.
- `crate::engine::{Engine, UiWaker, ShellShortcut, JsDialogEvent,
  PermissionPromptEvent, ProtocolConsentEvent, ContextMenuEvent}`:
  the winit `UserEvent` channel in `src/app.rs` is egui-era glue;
  the GPUI host replaces the winit/egui event loop glue but must
  keep delivering the same events to the same handlers with the
  same semantics (answer-by-id, cancelled variants, focus give/
  restore paths).
- CEF embedding invariants (from `tessera-cef-integration`): one
  windowed CEF child HWND per visible pane, sized/positioned by the
  shell; content rect must stay free of shell input capture;
  page focus vs shell focus surrender rules; single modal owner.

If a needed seam change appears unavoidable, stop and record it as a
deviation in the migration notes instead of silently changing
behavior.

## 5. Visual identity mapping (tokens, not pixels)

Current egui palette (`theme.rs:22-43`, `pure_black()`):
`bg #000000`, `surface #090909`, `elevated #101010`, `hover #171717`,
`border #1C1C1C`, `border_strong #2E2E2E`, `text_primary #EEEEEE`,
`text_secondary #858585`, `text_disabled #484848`,
`selection #2A2A2A`; high-contrast variant at `theme.rs:104-117`.
Metrics: title bar 46px (38 compact), toolbar 42px (36),
sidebar 236px (212). Fonts: Geist Regular/Medium/SemiBold + Geist
Mono (`assets/fonts/`, OFL) with system fallbacks. Icons: Lucide
(egui-lucide today; `gpui-kit-assets` bundles Lucide for GPUI).

Rules for the GPUI side:

- Define ONE custom GPUI Kit theme (or theme override) mapping the
  ten tokens above onto semantic roles (`background`, `surface`/
  `group_box`, `popover`, `sidebar`, `border`, `foreground`,
  `muted_foreground`, `primary` = neutral selection, `danger` only
  for destructive semantics). No accent hues, gradients, or glows —
  this is a hard product rule from `tessera-ui-design-system`.
- Both themes (Pure Black + OS high-contrast) must exist; selection
  of the active palette follows the existing
  `platform::accessibility::high_contrast_on()` probe.
- Density (Comfortable/Compact) and UI zoom steps map to component
  sizes (`medium`/`small` etc.) and window zoom factor, not to
  per-widget pixel literals.
- Copy is preserved verbatim from the egui strings (incl. F8/F9/F23
  disclosures) unless the Design Guides' interface-language rules
  require a change — deviations listed explicitly.

## 6. Spike gate (must pass before the full rewrite)

Build a throwaway spike (separate branch or `prototype/gpui-spike/`
crate — do not disturb the egui shell) proving, on Windows:

1. GPUI window hosts a live CEF child window (reuse
   `engine::cef` creation path: `create_browser` + `CefClient`
   against a GPUI-owned parent HWND obtained via the platform
   window handle) loading a real page.
2. Resize/reposition tracks the GPUI layout immediately (no stale
   bounds, no paint-over of shell chrome), incl. DPI change and
   150% scaling.
3. Mouse + keyboard routing: clicks/keys go to the page when it has
   focus; shell accelerators (Ctrl+L etc.) still reach the shell;
   F6-style surrender/restore works both directions.
4. IME composition works in a GPUI text input (omnibox stand-in)
   with a CJK IME.
5. A GPUI overlay (dialog/menu) renders above the CEF child and
   dismisses correctly (the child HWND is a separate native window —
   verify z-order/visibility handling, the known hard problem).
6. Clean shutdown: close window → no orphaned Tessera/CEF helper
   processes (job-object kill-on-close still effective).
7. `cargo` build of the spike is green with `-D warnings`.

If any of 1–6 fails after a time-boxed attempt (suggest ≤ 3 days),
stop: keep egui, and instead do a visual-refresh pass on egui
(widgets.rs/theme). Record the spike outcome in
`docs/research/GPUI_UI_REPLICATION.md` (append results) either way.

## 7. Migration order (after the spike passes)

1. App bootstrap + window frame (custom title bar, window controls)
   + content-rect CEF embedding; single-tab navigation end-to-end.
2. Tab strip + Spaces + sidebar; split view panes.
3. Omnibox + autocomplete + trust UI; find bar; zoom; shortcuts.
4. Internal pages: new tab → settings → history → bookmarks →
   downloads → permissions/sign-ins.
5. Modals: JS dialogs, permission prompts, protocol consent,
   context menu, toasts — preserving single-owner/focus rules.
6. Accessibility pass (names/roles/focus order), UI zoom, density,
   high-contrast theme switch, reduce motion.
7. Cutover: egui shell removed only when the GPUI shell reaches
   parity on the §3 checklist; each step lands as its own commit
   (`GPUI: ...`) on the same branch discipline as the F16 work.

Verification per step: `cargo fmt --check`, `cargo clippy
--offline --all-targets -- -D warnings`, `cargo test --offline`
(keep the 150-test core/engine suite green throughout; UI tests via
`#[gpui_kit::test]`/driver screenshots for visible surfaces), plus
the live isolated-profile launch check before checking any step done.

## 8. Spike Task 4 outcome (2026-12-20): live CEF embedding, focus, IME

Build mode: **plain binary, no sandbox** — `tessera-browser` is depended
on with `default-features = false`, so `no_sandbox = 1`
(`engine/cef/init.rs:114`). The sandbox bundle cannot host this spike:
`bootstrap.exe` loads `tessera_browser.dll` whose `RunWinMain` is the
egui entry point. No sandbox parity is claimed; production bundling
remains open for the cutover decision.

Event bridge: `UiWaker` transport is now an erased
`WakeSender = Arc<dyn Fn(UserEvent) -> bool + Send + Sync>`
(`UiWaker::new` wraps the winit proxy unchanged; `UiWaker::with_sender`
takes a custom sender). GPUI's `AsyncApp` is `!Send`/`!Sync`
(`rc::Weak<AppCell>`), so the spike instead captures an
`async-channel` sender in the closure and runs a foreground listener
task (`cx.spawn_in`) on the GPUI main thread that forwards each event
into the shell via `update_in`. Delivery failure returns `false` so
engine callers roll back per their contracts.

Live checks (isolated `LOCALAPPDATA`, probes on, debug build; input
driven with the gpui-kit driver feature, screenshots via OS capture):

| Check | Result | Evidence |
| --- | --- | --- |
| Window opens, title "Tessera" | PASS | Process/window enumeration |
| HTTPS page loads in CEF child | PASS | `REQUEST_PROBE before_browse ... url=https://example.com/`; screenshot shows example.com rendered in child; tab title synced to "Example Domain" |
| Submit navigation | PASS | Pill click → type → Enter; Back enabled; URL synced to pill |
| Back | PASS | After Back, Ctrl+L input value = `tessera://newtab` |
| Reload | PASS | Second `before_browse` with `transition=8` |
| Forward | NOT PERFORMED | Not driven live (session logic unit-tested) |
| Tab create/switch/close | PARTIAL | Ctrl+T dispatched live; sidebar tab activation unit-tested; close not driven live |
| Space switch | PASS (incidental) | Probe `tab=4` shows Research space became active after row click |
| Resize tracks content area | PASS | Child rect before 881,366-1911,1099 → after resize 881,366-1631,999 (exact −280×−100 delta) |
| CJK IME in omnibox | NOT PERFORMED | Driver typing bypasses IME composition; no CJK IME automation available on this host |
| Ctrl+L focuses omnibox | PASS (driver-delivered) | At startup and after submit: text-input focused with synced value. Note: required a root `FocusHandle` focused at startup + refocused after submit — GPUI does not auto-focus |
| Page-click focus detection | NOT PERFORMED live | Implemented (foreground-window check + GPUI focus state) and unit-tested; driver cannot click the native CEF child |
| JS/permission/context/protocol prompts | NOT PERFORMED live | Queue + minimal strip UI + `answer_*` wiring implemented and unit-tested; no page dialog driven |
| Clean shutdown, no orphans | PASS with concern | WM_CLOSE and driver quit both exit; zero tessera processes remain. Concern: with a live browser, engine shutdown used the 5s timeout fallback (`1 CEF browser(s) did not close in time; exiting without CEF shutdown`, exit 0) instead of completing `cef::shutdown()` — same racy path documented for egui |

### Fix round 1 (2026-12-21, controller-verified)

Code fixes landed and independently verified (spike tests 15/15, egui
suite 153/153, fmt/clippy clean both crates):

- Finding C: ContextMenu "Dismiss" now cancels (`approve=false` →
  `answer_context_menu(.., None)`), never command `0`. Regression test
  `context_menu_dismiss_button_cancels_instead_of_command_zero`.
- Finding D: `NewPrivateTab` now creates a genuinely private tab
  (`Session::new_private_tab` + `engine.set_tab_private` before
  reconcile), exiting omnibox edit mode. Regression test
  `new_private_tab_creates_private_active_tab`.
- Finding B diagnosis + fix: GPUI destroys the platform window before
  the root entity drops, so Drop-time shutdown destroyed a dead HWND
  and `on_before_close` never fired (the 5s fallback). Shutdown now
  runs from `on_window_should_close` / `on_app_quit` hooks while the
  HWND is alive (`shutdown_engine`, idempotent via `Option::take`;
  Drop remains last resort). Controller live re-check: WM_CLOSE exit
  in ~1s, no fallback message, zero processes remaining — graceful
  `cef::shutdown()` path now evidenced on the WM_CLOSE route. Driver
  `quit` still leaves the window up until WM_CLOSE (observed: driver
  quit + explicit WM_CLOSE needed; both end clean).

Remaining live gaps after genuine driver attempts (controller waiver
for Task 5 adjudication — these stay FAIL/PARTIAL inputs, not passes):

- Forward: NOT PERFORMED live. Driver `alt-right` was accepted but
  Back/Forward stayed disabled in a driver session because the
  session URL never synced from the engine (Back disabled after
  typing `https://example.com` + Enter in that session, unlike the
  Task 4 screenshot session). Root cause not isolated headlessly;
  session history logic itself is unit-tested.
- Tab create/close/switch live: PARTIAL. Driver Ctrl+T/Ctrl+W
  accepted and shell stayed responsive; sidebar activation remains
  unit-tested only.
- CJK IME: NOT PERFORMED. CJK TIPs are registered on this host but
  the user preload is en-US only and no IME composition automation
  was available; driver typing bypasses composition by design.
- Page-click focus: NOT PERFORMED live (native child cannot be
  clicked by the driver; foreground-check heuristic remains
  disclosed spike-grade).
- Live dialogs: NOT PERFORMED. Queue/strip/`answer_*` wiring is
  implemented and unit-tested; no page dialog was driven.
- `cef.rs` duplicate `panes.iter().find` removed (reviewer Minor,
  folded into this round).

Engine change beyond the spike crate: `cef.rs` reconcile now also
records the active pane's bounds into its `SharedState` (previously
only egui's `paint_active_content` wrote them, from the same map).
Required for GPUI resize tracking; egui behavior unchanged (identical
values). The egui suite stays green: 153 passed (151 + 2 new UiWaker
seam tests); spike: 13 passed.
