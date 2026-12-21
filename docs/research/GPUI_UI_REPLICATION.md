> **SUPERSEDED IN PART.** Sections 1-9 are the historical spike record (spike-gated, conditional NO-GO, the deleted egui shell as replication source). Sections 12-13 are current: GPUI is the shipping shell and the egui shell was retired. Keep section numbers as cited elsewhere.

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

## 10. Echo/Orbit import (2026-12-21): docs, reference snapshot, live ports

Owner-directed import of the local Echo and Orbit snapshots
(license ruling: each snapshot's top-level `LICENSE` is
authoritative for that snapshot; conflicting older README/Cargo
metadata is outdated — recorded in both import indexes).

1. **Docs (commit `870f8d8`).** Echo `docs/` (72 files) +
   `DOWNLOADS_INTEGRATION.md` copied verbatim to
   `docs/research/echo/`; Orbit `docs/` (16 files incl.
   benchmarks) to `docs/research/orbit/`, each with a provenance
   `README.md`. Research reference only. (Both removed from the
   repo in the 2026-12-21 Tier-2 cleanup; recoverable from history.)
2. **Orbit UI reference snapshot (commit `9b94e75`).** 11 UI files
   / 12,242 lines from Orbit `app/src` (style, window chrome, text
   input, command bar, browser shell, downloads/page UI) copied
   verbatim to the former `prototype/tessera-gpui/reference/orbit-ui/` (removed in Tier-2 cleanup; recoverable from git history),
   outside `src/` so nothing compiles from it; removed in the same
   Tier-2 cleanup. Orbit's engine seam
   (macOS OSR / Windows WebView2) differs from Tessera's CEF 158
   child-HWND seam; agent/extensions/meeting/sync subsystems were
   not imported (no AI/agent/MCP product features by rule).
3. **Live ports into `prototype/tessera-gpui/src/shell/`**
   (adapted to Tessera `Session`/`Engine`, keeping the frozen
   focus/bounds/shutdown contracts):
   - **Sidebar Pinned/Today sections** (Echo/Orbit model): pinned
     tabs render under a "Pinned" header with a pin icon, the rest
     under "Today"; identity stays by stable tab id.
   - **Per-Space tint backdrop** (Orbit `render_backdrop`):
     window ground carries the active Space's colour
     (`theme::space_backdrop`, light/dark washes) plus a colour
     dot per Space row (`theme::space_dot`).
   - **Toast strips** (Orbit `show_toast`/`render_toast`): capped
     stack under the toolbar with manual dismiss; download ends
     earn a toast via the active-snapshot diff
     (`note_download_changes`).
   - **Sidebar download rows** (Orbit `downloads_ui`): live
     `Engine::active_downloads` snapshot with percent/status and
     pause/resume/cancel wired to the engine download actions.
   - **Find bar** (Orbit `render_find_bar`): Ctrl+F toggle +
     engine Find/CloseFind shortcuts, live search on typing,
     Enter = next, Close stops finding
     (`Engine::find_active`/`stop_finding_active`).
   - **Omnibox suggestions** (Orbit command-bar ranking via
     Tessera's shared `omnibox_suggestions`): read-only
     history/bookmark caches loaded on omnibox focus
     (`ProfileStore::open_read_only` — never creates/mutates the
     DB), then open-tab matches; private tabs get none (F21).
   - **Per-frame engine→session sync** (Orbit `render_open` and
     egui both sync per frame; the spike synced only on
     EngineWake): `sync_from_engine` now also runs inside
     `render`, addressing the §9.3 item-1 session-URL-sync gap
     behind the Forward/Back enablement failure.

Gate (2026-12-21): spike fmt/clippy clean, spike tests 24/24
(18 + 6 new), egui suite 154/154 unchanged, both release builds
green (spike release 12m10s). Live isolated-profile launch
(release binary, fresh `LOCALAPPDATA`): window opens titled
"Tessera" and stays responsive; screenshot shows the Space
colour dots (amber/teal/violet), the Today section header over
the starter tabs, and the Amber Space backdrop tinting the
chrome (full-strength ground, stronger than Orbit's 0–30%
strength dial — visual delta noted, not a gate item). WM_CLOSE
exits cleanly with zero Tessera processes remaining and empty
stderr. Not driven this run: web navigation/find/downloads
(prior Task-4 session proved the CEF child load; these ports
are unit-proven surfaces on the same seam).
Verdict unchanged: **CONDITIONAL NO-GO** — these ports add
surfaces, they do not close the §9.3 live gaps (CJK IME,
page-click typing, live dialogs, DPI/150%, sandbox bundle).

## 11. Tarn rebuild (2026-12-21): previous UI discarded, Tarn UI copied

Owner direction superseding §10's ports: ignore the previous
(Orbit/Echo-pattern) UI entirely; rebuild the spike shell from
Tarn's code one-for-one ("basically code copy"), no logos.
Snapshot `C:\Users\Me\Downloads\tarn-browser-main` (top-level
LICENSE authoritative per the permanent rule).

1. **Reference snapshot (commit `6a8cc55`).** Tarn `crates/ui`
   (theme/glass/controls/icon/menu/motion/glide/progress/text/
   text_input) + generic `icons/*.svg` + window-shell files from
   `crates/app` (browser/toolbar/sidebar/tabs/spaces/content/
   address/toast/command-bar) verbatim under
   `reference/tarn-ui/` (126 files).
   Brand marks, service logos (`brand/`, `brands/`), AI assistant,
   sync, and extensions excluded by product rule. The 37 generic
   glyph SVGs the shell draws are embedded live from
   `prototype/tessera-gpui/assets/icons/`.
2. **Live copy.** `src/tarn_icon.rs` is Tarn's `icon.rs` macro +
   `icon()` kept whole (subset enum), served first by
   `src/assets.rs`; spike gains a direct `gpui = "0.3.0"` dep
   (the version gpui-kit already pulls) so Tarn's raw-GPUI calls
   compile. `src/theme.rs` is rewritten on Tarn's `browser-core`
   `Tokens` DARK/LIGHT values (Solid style; Liquid Glass needs
   Tarn's vendored-GPUI `paint_glass`, unavailable in gpui-kit)
   plus Tarn metrics (toolbar 46, sidebar 256/6px margin, tab
   row 30, radii 6/9/12/14/16, type scale 17/13/12/11).
   `src/shell.rs` rendering is rebuilt Tarn-style — floating
   sidebar card (header toggle/title/new-tab, Pinned/Today 30px
   rows with initial avatars, footer downloads toggle + space
   dots + profile avatar), classic toolbar (nav left, centred
   origin chip max-560 with shield/host/star, actions right),
   page card on the `page` token — with every handler, engine
   bridge, focus, bounds, prompt, find, toast, download, and
   suggestion behaviour from §§8–10 unchanged underneath.
   Space tint is Tarn's sidebar tint at 10% (softened after the
   first live screenshot read too strong at 18%).
3. **Deviations from literal Tarn (named, per §1 rule):** Solid
   instead of Liquid Glass (platform painting unavailable);
   gpui-kit `Input` instead of Tarn's copied `text_input.rs`
   (the copy sits in the reference snapshot; the spike's focus
   contract is built on gpui-kit's input); favicons are initial
   avatars (Tessera `Session` carries no favicon); shield/star
   actions navigate/toast honestly instead of popovers.

Gate: fmt/clippy clean, spike tests 24/24, egui suite untouched
(154/154, verified before this rebuild), release build green.
Live: isolated-profile debug launch renders the Tarn shell
(floating tinted card, Today rows, centred chip, footer dots);
instance left running fronted for the owner at capture time.
Verdict unchanged: **CONDITIONAL NO-GO** (§9.3 gaps stand; this
rebuild changes the spike's visual source, not its exit gates).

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
seam tests); spike: 15 passed. (Superseded by the final-wave counts
in §9.2: spike 18, egui suite 154.)

### Final whole-branch fix wave (2026-12-21)

Final-reviewer Important items fixed, tests green both crates
(spike 18/18, egui suite 154/154, fmt/clippy clean, egui release
build PASS), verdict unchanged: CONDITIONAL NO-GO.

- **Engine host-focus seam (Important 1).** `FocusState::apply_host_focus`
  + `CefEngine::host_focus_changed` / `Engine::host_focus_changed`,
  driven from the GPUI shell after each `FocusTransfer` transition;
  `on_page_click` mirrors the click signal into the engine. Unit
  test `host_focus_seam_enables_page_keyboard_after_tab_switch`.
  Gate item 3 remains PARTIAL (§9.3 item 0).
- **Omnibox focus restore (Important 2).** `leave_omnibox` helper
  (leave edit mode + focus root); blank Enter now also leaves edit
  mode and restores root focus (`enter_omnibox`). Test
  `blank_enter_leaves_edit_mode_without_navigating`; live-proven by
  driver Ctrl+L refocus after a blank Enter.
- **Spike startup hardening parity (Important 3).** Spike `main`
  now mirrors `run_app`: `dll_hardening::apply()` before preflight,
  single-instance acquire (secondary activates + exits; spike can
  no longer run beside the egui shell against the shared CEF cache —
  accepted parity trade-off), `scan_beside_exe` (primary only),
  kill-on-close job for process lifetime. Live-proven: second launch
  exited while the primary stayed up; WM_CLOSE exit left zero
  processes. Force-kill reaping NOT live-proven (§9.1 item 6).
- Minors: M1 Orbit-glass wording in spec/plan; M2 gate mapping
  corrected above; M4 requirement-vs-resolved lockfile versions in
  §9.2; M5 `prompt()` text-entry gap noted in §9.3 item 5; M7
  `main.rs` module doc updated; M10 redundant `pane_bounds.insert`
  dropped (the map is rebuilt from the same `panes` slice each
  reconcile, so the insert re-wrote the identical entry); M9 pure
  tests `prompt_buttons_cover_js_and_consent_kinds` +
  `activating_unknown_tab_returns_false`; M8 GPUI wording added to
  the `cef.rs` shutdown SAFETY comment. M6 deferred (§9.3 item 0).

## 9. Spike decision (2026-12-21): CONDITIONAL NO-GO for cutover

**Verdict: NO-GO for replacing the egui shell at this time.** The core
seam is proven live — a CEF child under a GPUI-owned parent loads real
pages, tracks resize, and shuts down gracefully — so the GPUI direction
is viable and the spike is not a concept failure. But §6 gate items 3
(mouse/keyboard routing incl. Forward and page-click focus), 4 (CJK
IME), and 5 (overlay above the CEF child) are not proven live, and the
production sandbox bundle mode is unproven. Those are cutover blockers,
not polish. The egui shell remains the production shell; the smallest
steps that close each named gap are listed below and must pass before
any GO and before any egui removal. Parked Tasks 1–4 review minors are
tracked in the SDD ledger (`.superpowers/sdd/2026-12-20-tessera-gpui-spike/progress.md`)
and are deferred to the separate final whole-branch review; none is
fixed by this record.

### 9.1 Live-check results (restated from §8 — not re-litigated)

Source: §8 outcome table and Fix round 1 subsection above. Labels are
carried over unchanged; the only updates are where Fix round 1 recorded
new live evidence (shutdown route) or a diagnosed blocker (session URL
sync behind Forward).

| Check | Result | Basis (§8) |
| --- | --- | --- |
| Window opens, title "Tessera" | PASS | Process/window enumeration |
| HTTPS page loads in CEF child | PASS | `before_browse` probe + screenshot; tab title synced |
| Submit navigation | PASS | Pill click → type → Enter; URL synced to pill |
| Back | PASS (Task 4 session) | Post-Back omnibox = `tessera://newtab`. Fix-round driver session showed Back disabled (session URL never synced from engine) — same gap as Forward below |
| Reload | PASS | Second `before_browse`, `transition=8` |
| Forward | NOT PERFORMED | Never driven live; blocked by the session URL-sync gap (Back/Forward stayed disabled after submit in the fix-round driver session; session history logic itself is unit-tested) |
| Tab create/switch/close | PARTIAL | Ctrl+T/Ctrl+W dispatched live via driver and shell stayed responsive; sidebar activation unit-tested only; close not driven end-to-end live |
| Space switch | PASS (incidental) | Probe `tab=4`: Research space active after row click |
| Resize tracks content area | PASS | Child rect delta exactly −280×−100 on window resize |
| CJK IME in omnibox | NOT PERFORMED | Driver typing bypasses IME composition; host user preload is en-US only, no CJK IME automation available |
| Ctrl+L focuses omnibox | PASS (driver-delivered) | Text input focused with synced value at startup and after submit (required explicit root `FocusHandle` management) |
| Page-click focus detection | PARTIAL (seam wired, live click/typing not performed) | Engine host-focus seam added in the final whole-branch fix wave (`Engine::host_focus_changed` / `CefEngine::host_focus_changed` + `FocusState::apply_host_focus`, driven from the GPUI shell after the shell `FocusTransfer` transition); live keyboard-to-page still needs a live click/typing check to PASS — this final wave's live smoke confirmed window open, CEF page load, single-instance, and WM_CLOSE shutdown, but did not drive a page click or typing into the page |
| JS/permission/context/protocol prompts | NOT PERFORMED live | Queue + minimal strip UI + `answer_*` wiring implemented and unit-tested; no page dialog driven |
| Clean shutdown, no orphans | PASS (WM_CLOSE route) | Fix round 1: WM_CLOSE exits in ~1s with graceful `cef::shutdown()`, no fallback message, zero processes remaining. Caveat: driver `quit` still leaves the window up until an explicit WM_CLOSE |
| Sandbox bundle mode | NOT PERFORMED | Spike ran plain-binary only (`default-features = false`, `no_sandbox = 1`); see §9.2 |

Gate mapping (§6): item 1 (live CEF child) is met; item 2 (resize/DPI
tracking — resize proven, DPI change/150% scaling not proven) is only
partially met; item 6 is met in its clean-WM_CLOSE-shutdown half
(final-wave live smoke: WM_CLOSE exit, zero processes remaining) —
kill-on-close job and single-instance are now wired in the spike
`main` (Important 3) but are NOT live-proven under force-kill; item 7
(green build — spike tests 18/18, browser suite 154/154, `@cargo
test --offline`, verified in the final fix wave) is met. Item 3 is
not met live: the engine host-focus seam is now wired (see §9.3 item
0) but live keyboard handoff is still PARTIAL. Items 4, 5 are not
met live.

### 9.2 Exact versions and bundle mode tested

Verified 2026-12-21 from `prototype/tessera-gpui/Cargo.lock`,
`prototype/tessera-gpui/Cargo.toml`, and `prototype/tessera-browser/Cargo.toml`:

| Component | Version | Source |
| --- | --- | --- |
| `gpui-kit` | 1.0.0 | spike `Cargo.toml` = `"1.0.0"`; lockfile 1.0.0 |
| `gpui-component` | 1.0.0 | transitive (lockfile), via `gpui-kit` |
| `gpui` | 0.3.0 | transitive (lockfile) |
| `cef` crate | 158.1.1+158.0.7 | `tessera-browser` pins `=158.1.1`; lockfile 158.1.1+158.0.7 (CEF 158.0.7 binaries) |
| `raw-window-handle` | requirement 0.6 → resolved 0.6.2 | spike `Cargo.toml` / lockfile |
| `async-channel` | requirement 2 → resolved 2.5.0 | spike `Cargo.toml` / lockfile |
| `windows-sys` | requirement 0.61 → resolved 0.61.2 | both crates (lockfile; older 0.48/0.52/0.59/0.101 entries are transitive from other deps) |

Bundle mode: **plain binary, no sandbox** — the spike depends on
`tessera-browser` with `default-features = false`, so `no_sandbox = 1`
(§8). The sandbox bundle (`bootstrap.exe` → `tessera_browser.dll`
exporting `RunWinMain`, currently the egui entry) cannot host this
spike and was not tested. No sandbox parity is claimed.

Test counts (verified in the final whole-branch fix wave): spike
**18 passed** (15 + 3 new: `blank_enter_leaves_edit_mode_without_navigating`,
`prompt_buttons_cover_js_and_consent_kinds`,
`activating_unknown_tab_returns_false`; `cargo test --offline` in
`prototype/tessera-gpui`); egui suite **154 passed** (150 + 3 since
baseline —
`validate_parent_hwnd_rejects_null_handle` + 2 `UiWaker` seam tests —
plus 1 new host-focus-seam test; `cargo test --offline` in
`prototype/tessera-browser`). Egui release build re-verified after
the fix wave: `cargo build --offline --release` in
`prototype/tessera-browser` — PASS (exit 0), proving the spike did
not disturb the current shell.

### 9.3 Smallest next steps to close each open item

In dependency order; each step ends with a live check, not only unit
tests. No step starts the §9.4 parity slices.

0. **Engine focus path under the GPUI host (final-review Important 1 —
   seam wired; gate item 3 still PARTIAL).** Root cause: the engine
   focus state was only ever fed by the egui/winit paths
   (`sync_focus_from_egui`, `handle_window_event`), so under GPUI
   `window_focused` stayed false, `page_has_keyboard()` was always
   false, and `apply_page_focus` always computed `want_focus=false`
   — the shell's `FocusTransfer` ran in parallel and was never fed
   into `Engine::focus`. Fix landed in the final wave:
   `Engine::host_focus_changed(window_focused, chrome_focused)` /
   `CefEngine::host_focus_changed` (+ `FocusState::apply_host_focus`),
   driven from the GPUI shell after each `FocusTransfer` transition
   (startup, omnibox Focus/Blur, prompt queue/drain, tab
   activation/switch, submit), plus `on_page_click` for the
   foreground-check click signal. Remaining to PASS gate item 3: a
   live click into the CEF child + typing-in-page check (unchanged
   from item 4 below — §6 item 3 stays PARTIAL, not PASS).
   Also recorded here (M6 deferral): prompts queued from background
   tabs must not steal shell focus, and the non-modal prompt strip
   must become modal — docs-only deferral, not fixed by this wave.
1. **Forward / session URL sync (unblocks Back+Forward enablement).**
   Diagnose why the session URL did not sync from the engine in the
   fix-round driver session. Reference behavior: egui calls
   `sync_engine_to_session()` in its frame flow
   (`prototype/tessera-browser/src/ui/mod.rs:783`, call sites `:3148`,
   `:3221`) in addition to reconcile; the spike syncs only on
   `EngineWake`. Smallest change: mirror the engine→session sync point
   in the spike shell (on wake and/or per frame), add a regression
   test for submit → Back enabled, then live-drive
   submit → Back → Forward → Back and record button states.
2. **Tab create/switch/close live.** Drive Ctrl+T, activate a tab via
   the sidebar, Ctrl+W close; verify CEF child count/bounds per pane
   and no orphaned panes after close.
3. **CJK IME.** Enable a CJK text-input layout/TIP on the host
   (e.g. Japanese or Chinese Pinyin), compose in the omnibox, and
   prove: composition does not submit/navigate, Enter commits,
   cancel restores the pre-composition text, parent focus is retained.
   (Driver typing cannot prove this; needs real IME input.)
4. **Page-click focus.** Click the native CEF child with OS-level
   synthetic input (the gpui-kit driver cannot click a native child
   window) and prove Chrome→Page and Page→Chrome ownership transfer
   both directions, incl. the F6-style surrender/restore paths.
5. **Live dialogs.** Drive one real page dialog end-to-end from a
   local fixture page (alert first, then permission prompt): strip
   renders above the CEF child (z-order, §6 item 5), `answer_*`
   round-trips, focus restores to the prior owner on dismiss. Parity
   gap (M5): the spike has no text entry for `prompt()` — it answers
   with the dialog's default text.
6. **Sandbox bundle decision.** Decide the GPUI `RunWinMain` entry
   (the bundle loads the client DLL whose `RunWinMain` is the egui
   entry today), then prove one bundle-mode launch. Until then,
   production bundling of a GPUI shell is unproven even if the plain
   binary works.
7. **Driver-quit shutdown route.** Make the app-quit path complete
   graceful `cef::shutdown()` without requiring an explicit WM_CLOSE,
   or record WM_CLOSE-only evidence as an accepted limitation with a
   named follow-up. Also re-check the 150%-scaling/DPI sub-clause of
   §6 item 2 with a DPI change.

### 9.4 If the GO criteria are met — follow-up parity slices (future work, not started)

Only after §9.3 items 1–7 pass live may a GO be reconsidered. The
remaining §3 one-for-one parity work is then done as separate slices,
in the §7 migration order — explicitly **not** started by this spike
or this record: settings page (appearance/density/UI zoom,
performance, privacy incl. history retention, network inventory,
saved sign-ins CSV, permissions dashboard, default-browser status);
downloads page; bookmarks/history pages; new-tab page; full dialog
parity (JS dialogs, permission prompts, protocol consent, context
menu, toasts with single-modal-owner semantics); split view;
find-in-page, zoom, full shortcut map; accessibility pass (names,
roles, focus order, high-contrast theme, reduce motion). The egui
shell is removed only at §7 step 7 parity, never before.

## 12. Zen GPUI rebuild parity + sandbox bundle (2026-12-21, M8)

Owner direction (2026-12-21) superseded the §9 spike verdict's
sequencing: instead of gating the rewrite on the §9.3 live proofs,
the GPUI shell was rebuilt to the full egui feature surface wearing
the Zen UI (plan `tessera-zen-gpui-rebuild.md`, milestones M0–M8,
commits `8001a1e`…M8 on `agent/overnight-2026-12-20`). This section
is the parity record; §9 above remains the spike-era evidence.

| Surface (plan §4) | Milestone | State |
| --- | --- | --- |
| Session save/restore, lifecycle | M0/M5 | Done: profile open mirrors egui (ACL refusal, quarantine, checkpoint, purge, crash marker), ActiveOnly restore, 500 ms debounce, exit rotation; lifecycle discard pass from `memory_saver` thresholds |
| Zen chrome: sidebar, Space row, search pill, essentials, pinned/Today | M1 | Done: glass theme (`theme.rs`), flush sidebar, workspace switching |
| Command bar ranking + full shortcut map, zoom/print/bookmark | M2 | Done: open tabs > bookmarks > history > search; private tabs suppress stored suggestions |
| Settings page (sections, presets, sealed persistence, search) | M3a | Done via shared `SettingsStore` |
| Newtab/history/bookmarks/downloads/engine pages | M3b | Done (`refresh_library`, grouped bookmarks, download remove/clear) |
| Prompts: JS (incl. `prompt()` text entry), permission, protocol, context menu map | M4 | Done: active-tab-only visibility (background prompts queued, no focus steal), full egui choice map incl. edit commands 110–117 |
| Split view ≤4 panes + toggle + pane specs | M5 | Done (core `SplitTree`; egui `split_rects` twin) |
| Credentials fill/generate/harvest, downloads persistence, permissions dashboard, sign-ins panel | M6 | Done; Hello prompt + real-site fill remain human-blocked (below) |
| Density metrics, UI-zoom factor, i18n titles | M7 | Done; gpui-kit `Window` has no zoom API — factor computed/clamped, applied at render call sites |
| Sandbox bundle `RunWinMain` | M8 | Done (below); egui entry retained until owner cutover review |

**Sandbox bundle (M8).** The GPUI crate is now a library
(`tessera_gpui::run`) + thin bin (`src/main.rs`) + cdylib exporting
`RunWinMain` under `--features sandbox`. That feature enables
`tessera-browser/sandbox` (CEF wrapper `USE_SANDBOX`,
`no_sandbox = 0`) and a new `gpui-shell` feature that suppresses
the egui `RunWinMain` export so the bundle DLL has exactly one
entry (verified: `dumpbin /exports` shows a single `RunWinMain`).
`scripts/bundle-sandbox.ps1` gained `-SourceRoot` /
`-DllName` / `-ExeName` parameters (defaults preserve the egui
bundle byte-for-byte in behavior). Live proof (2026-12-21,
isolated `LOCALAPPDATA`): bundled `tessera_gpui.exe --engine=cef`
opened the "Tessera" window with GPU/utility/renderer helpers
running and **no `--no-sandbox` flag on any child command line**
(Chromium sandbox on), then WM_CLOSE exited cleanly with zero
Tessera processes remaining. This also repaired a latent break:
M1 renamed `apply_system_tarn` → `apply_system_glass` in
`theme.rs` while the `main.rs` call fix stayed uncommitted, so
HEAD did not compile until the M8 lib refactor.

**Gate (2026-12-21).** GPUI crate: `cargo fmt --check`,
`cargo clippy --offline --all-targets -- -D warnings`, 53/53 tests,
release build (plain bin + `--features sandbox --lib` cdylib) —
all pass. Egui crate: fmt/clippy clean, 154/154 tests pass
(unchanged suite; the only egui-side changes are the additive
`gpui-shell` feature and its `not(...)` cfg on `RunWinMain`).
Isolated live launches: plain binary (screenshot shows Zen
sidebar + Settings page on a restored session) and sandbox bundle
(above), both clean WM_CLOSE exits, zero orphans. Screenshots are
kept local under `%TEMP%\opencode\`, never committed.

**Remaining gaps (unchanged, honestly open):** CJK IME
composition, Narrator/NVDA, Windows Hello consent prompt,
DPI/150% and multi-monitor, real-site login fills, two-pane live
split drive (unit-proven; needs page interaction), CSV
import/export UI (core `csv` module exists; GPUI panel lists +
deletes sign-ins but has no file picker yet), and the
DevTools/spellcheck CEF resource gaps. **Cutover was pending** at M8 close:
the egui shell remains the shipping bundle (`tessera_browser.dll`
via unchanged script defaults) and the parity reference, per the
plan's M8 exit condition — the owner reviews this live GPUI build
before egui is retired or the default bundle switches.


## 13. egui retired, GPUI is production (2026-12-21)

Owner decision (2026-12-21): "We have officially retired Egui fully
we are going all in on GPUI." Executed the same session on
`agent/overnight-2026-12-20`:

- **Deleted** the egui shell from `prototype/tessera-browser`:
  `src/app.rs`, `src/main.rs`, `src/theme.rs`, `src/gl_context.rs`,
  `src/overlay_spike.rs`, `src/engine/repaint.rs`,
  `src/engine/geometry.rs`, and all of `src/ui/` (mod, content,
  titlebar, toolbar, sidebar, widgets). Source remains in git
  history (pre-cutover HEAD `a43816b`).
- **Engine seams simplified to the GPUI host:** `UserEvent` moved
  from `app.rs` into `engine/mod.rs` (re-exported at the crate
  root); removed `Engine::new(winit Window)`,
  `paint_active_content`, `sync_focus_from_egui`,
  `handle_window_event`, `sync_ime`, `update_cursor`,
  `parent_window_drag`/`drag_parent_window`, `set_window_title`,
  `CefEngine::new(Rc<Window>)`, the `window` field, and the
  winit-proxy `UiWaker::new` (GPUI channel transport only, via
  `with_sender`). `request_redraw` is a documented no-op (the GPUI
  host repaints on its own schedule). `focus.rs` fields/methods
  renamed `egui_*` -> `chrome_*` (behavior identical; the test
  getter is `#[cfg(test)]`, mirroring the existing `owner()`
  precedent). `geometry.rs` deleted (only the egui paint pass
  consumed it).
- **Manifests:** `tessera-browser` is rlib-only (was cdylib+rlib);
  removed deps `egui`, `egui_glow`, `egui_extras`, `egui-lucide`,
  `winit`, `glow`, `glutin`, `glutin-winit`, and `time` (unused
  after the shell left -- verified by the compiler's
  unused-dependency warning, no source references). The temporary
  `gpui-shell` feature is gone; `sandbox` remains for the CEF
  wrapper. windows-sys gained `Win32_Graphics_Gdi` (WNDCLASSEXW
  was previously unified in via egui/glutin feature sets).
  Packager metadata now points at the GPUI bundle output.
  `tessera-gpui` drops the `gpui-shell` pass-through; its cdylib
  is the bundle's only DLL.
- **Docs:** `CONTEXT.md`, `README.md`, and `AGENTS.md` routing
  updated (GPUI is the shell; egui skills no longer routed).
- **Gate (2026-12-21):** both crates fmt/clippy `-D warnings`
  clean; `tessera-browser` 140/140 tests (154 pre-cutover minus 14
  egui-shell-only tests; no assertions weakened), `tessera-gpui`
  53/53; plain release + sandbox cdylib builds pass, `dumpbin`
  shows the single `RunWinMain`; `cargo tree -i egui` finds no
  egui in either dependency tree. Live proof: bundle-sandbox
  layout launched in an isolated profile (window up, all helpers
  without `--no-sandbox`, clean WM_CLOSE, zero orphans).
- **Not done (unchanged):** the stale egui bundle in
  `docs/prototype/bin/` is gitignored and left in place until the
  next bundle refresh replaces it with the GPUI layout; the §9.3
  human-blocked live proofs (CJK IME, Narrator, Hello, DPI) and
  the CSV file-picker UI remain open items. A merge to `main` was
  not performed (separately instructed per branch discipline).
