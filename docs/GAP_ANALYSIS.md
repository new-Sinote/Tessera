# GAP_ANALYSIS — Scope vs. Implementation vs. CEF APIs

**Date:** 2026-12-18 · **Codebase state:** HEAD `72ff4e1` (plus this doc) ·
**Method:** compared `docs/knowledge-base/09_BROWSER_FUNCTIONALITY_SCOPE.md`,
the roadmap/current-state sections of `README.md`, and `CONTEXT.md` against
the implementation in `prototype/tessera-browser/src/`, and against the CEF
158.1.1 handler surface in the local `cef` crate bindings
(`cef-158.1.1+158.0.7/src/bindings/x86_64_pc_windows_msvc.rs`). No code changed.
Labels: **[verified]** = read in code/docs this session (file cited);
**[guess]** = inference about unwired-API default behavior, not yet tested live.

## Executive summary

- The Phase 2 shell subset of doc 09 is implemented and then some: a real CEF
  engine integration landed (doc 09's P1 "first runnable engine integration"
  is partially done — rendering, navigation, tabs — but its P1 engine-API
  items like find/zoom/security indicators/error pages are not wired).
- Of CEF's 14 client handlers, **5 are wired** (display, life-span, load,
  keyboard, focus) plus an empty browser-process handler. **9 are unwired**
  (request, dialog, jsdialog, download, drag, find, context-menu, print,
  permission), so those features run — or fail — on CEF defaults we have
  never chosen or tested. **[verified]** `src/engine/cef.rs:262-311`
- The two link-navigation bugs that made the browser feel broken (clicks
  bouncing back; closed-tab page staying painted) are fixed and live-verified.
  The remaining gaps are mostly *absent browser features*, not rendering bugs.
- Several docs still describe the Servo era as current. The worst offenders
  are `DESIGN_DIRECTION.md` and the knowledge-base vision/roadmap docs; the
  prototype report/plan were updated with dated addenda and are mitigated.

---

## 1. Doc 09 (functionality scope) vs. implemented

Doc 09 defines tiers P0 (prototype shell) → P4 (polish). Header status line
(`09_BROWSER_FUNCTIONALITY_SCOPE.md:3`) still says the prototype implements
"only the subset marked P0 … and none of the web-engine-dependent features" —
**stale**: a CEF engine is integrated. Its ownership table (`:21-38`) is
Servo-shaped throughout ("Servo provides … Networking/TLS?", "SpiderMonkey",
"Servo request hooks", "Depends on Servo WebAuthn support" `:27-37,98`) and
needs a CEF ownership rewrite: with CEF, Chromium provides rendering,
networking+TLS+cookies, media codecs, WebRTC, devtools protocol, find/print/
download *mechanisms*; Tessera must provide policy, prompts, and all UI.
Tier-by-tier:

| Area (09 tier) | Implemented? | Evidence / notes |
|---|---|---|
| Custom chrome, tabs, Spaces, sidebar, omnibox basics (P0) | **Yes** | `src/ui/*`, `src/core/mod.rs`; splash of P0 UI in `CONTEXT.md` "What exists now" |
| Session restore, tab folders/groups, split view, tab search, tab context menu, pinned tabs, multi-window (P1-P3, `:54-65`) | **No** | No persistence (`Session` is in-memory, `src/core/mod.rs`); no pin/group/split/tab-menu/mult-window code anywhere in `src/` **[verified by grep]** |
| Back/forward/reload/home (P0/P1, `:71`) | **Mostly** | Per-tab history stacks + shell-driven back/forward/reload work (harness checks, `DEVELOPMENT_REPORT.md` §7). Home button = brand mark/`tessera://newtab`. Stop button: **no** (reload only) **[verified: no stop handling in `src/ui/toolbar.rs` grep]** |
| Omnibox autocomplete, search-engine management (:72-73) | **No** | Parser only; single fixed DuckDuckGo template from settings **[verified]** `src/core/mod.rs` `parse_omnibox` |
| Security indicators (lock/cert/HTTP warning) (P1-P2, `:74`) | **No** | Omnibox is a plain text field with no lock/cert UI **[verified]** `src/ui/toolbar.rs` |
| Error pages (P1-P2, `:75`) | **Partial (bare)** | Load errors set `state.error`; shell paints "Could not load page: …" text behind/over the child area (`src/engine/cef.rs` load handler + `paint_active_content` error branch). No retry button, no per-kind pages, no cert interstitial handling (see §4) |
| Find in page (P1-P2, `:77`) | **No** | No Ctrl+F, no find UI, no `BrowserHost::find` call (grep: zero hits in `src/`) although CEF exposes it (bindings `:13121`) |
| Zoom (P1-P2, `:78`) | **No** | No `set_zoom_level` call (bindings `:13090`), no shortcut/UI |
| View source / save page (P2-P3, `:79`) | **Untested [guess]** | `view-source:` typed in omnibox probably loads in CEF; never verified |
| Fullscreen HTML5 video (P1-P2, `:80`) | **Untested [guess]** | No fullscreen handler/wiring; CEF windowed fullscreen behavior unverified |
| Print / Save as PDF (P2-P3, `:81`) | **No** | No print UI or `BrowserHost::print` call (bindings `:13112`); no PrintHandler (§4) |
| Downloads (P1-P2, `:82`) | **No** | `tessera://downloads` is an explicit placeholder: "Nothing has been downloaded, and links that request a file download are not saved yet" (`src/ui/content.rs:326-330`); no DownloadHandler (§4) |
| Drag & drop URLs/files (P1-P2, `:83`) | **Untested [guess]** | No DragHandler (§4); OS-file drop onto the child HWND is CEF/Chromium's path if it works at all |
| Custom protocols (P2, `:84`) | **No** | No external-protocol prompt; typed `mailto:` etc. go to CEF as navigations **[guess]** |
| History/bookmarks storage (P1-P2, `:90-91`) | **No** | Library pages are placeholders (`src/ui/content.rs` placeholder pages; sidebar links only). Only per-tab in-memory history exists |
| Clear browsing data, profiles, import/export (P2, `:93-96`) | **No** | No storage layer at all (Stage 3 roadmap) |
| Passwords/passkeys/autofill (P3-P4, `:97-100`) | **No** | No credential code in `src/`. Note: CEF/Chromium *does* provide WebAuthn/passkey plumbing natively **[guess — Chromium feature, needs a live test]**; doc 09's "Depends on Servo WebAuthn" caveat (`:98`) is obsolete under CEF |
| Blocker, cookie blocking, HTTPS-first, fingerprinting (P2-P3, `:108-111`) | **No (policy-only)** | Toggles exist and persist (`src/core/settings.rs:65-69`) but nothing enforces them; UI copy admits it (`src/ui/content.rs:877`). With CEF this is now a RequestHandler/resource-filter project, not "Servo hooks" |
| Permissions UI/default-deny (P2, `:112`) | **No** | No PermissionHandler (§4); settings have no per-site permission store |
| Private windows (P2, `:113`) | **No** | Single profile/cache dir hardcoded in `cef_cache_dir()` (`src/engine/cef.rs`) |
| DevTools host (P1-P2, `:126`) | **No** | `BrowserHost::show_dev_tools` exists (bindings `:13131`) but is never called; no F12/Ctrl+Shift+I in shell shortcuts **[verified by grep]** |
| Extensions (P3-P4, `:124-125`) | **No** | Honest placeholder page only (`src/ui/content.rs` Extensions section). Doc 08's Servo-runtime plan is moot under CEF **[guess: CEF supports Chromium extension loading APIs; entirely unevaluated here]** |
| Media playback/codecs/DRM (P2/P4, `:137,:140`) | **Untested [guess]** | CEF/Chromium ships media playback incl. H.264; our `--disable-gpu`/sandbox flag effects on media are unmeasured. Doc 09's GStreamer/licensing caveats are Servo-era |
| WebRTC (P4, `:139`) | **Untested [guess]** | Doc 09 says "not viable soon" based on *Servo* WPT numbers — stale under CEF (Chromium WebRTC exists; needs PermissionHandler for getUserMedia, and the Roblox firewall prompt suggests media/network calls already happen) |
| PDF viewer (P3, `:142`) | **Untested [guess]** | CEF windowed builds commonly render PDFs via the built-in viewer; never opened one in Tessera |
| Spellcheck, notifications, geolocation (P2-P3, `:143-145`) | **No/untested** | No wiring; notifications/geolocation need PermissionHandler (§4) |
| Accessibility (P1-P3, `:176`) | **Shell only, partial** | egui shell has no screen-reader page tree (AccessKit mismatch, documented); Narrator untested. Dragging/keyboard-only operation untested |
| Installer/default-browser/single-instance/updates (Stage 12, `:168-172`) | **No** | Portable exe + runtime folder only; no setup file exists (see `CONTEXT.md`) |

**Minimum viable daily-driver checklist (doc 09 `:184-192`)**: items 1
(render+back/forward/reload yes; **crash recovery no** — no
render-process-terminated handling wired), 2 (persist — no), 3 (passwords —
no, and UI does not warn about it beyond limits text), 4 (blocking/
permissions — no), 5 (media — untested), 6 (signed updates/installer — no),
7 (extensions — honestly labelled not-supported, the one checklist item whose
"or clearly labelled" escape hatch we meet), 8 (no unverified claims — met).

## 2. README roadmap vs. implemented

`README.md:187-201` stages: 1 Done (historical, Servo spike — accurate as
history), 2 Done (shell — accurate), **4 CEF embedding Partial** — accurate
(typing/clicking loads pages, back/forward/reload work; exit gate's "crash
recovery and initial multi-tab hardening still pending" is correct and
self-aware), 3 Planned (storage — accurate; note the table prints stage 4
above stage 3, cosmetic pre-existing ordering), 5 Partial (multi-tab:
switch/close/reopen-with-session work in-memory; "10+ tabs", crash isolation,
lazy restore from the exit gate are **not** done — "Partial" is fair but the
gate is far), 6–14 Planned (accurate; nothing in 6–14 is implemented beyond
placeholder pages/settings toggles). `README.md` Current-state/Known-limits
sections were rewritten for CEF on 2026-12-18 and are consistent with code
**[verified]**; roadmap is the most honest of the three documents compared.

## 3. CONTEXT.md vs. implemented (self-audit)

`CONTEXT.md` was written 2026-12-18 from verified state; checking it now:

- **Stale already:** its HEAD reference "`bb1e16a`" — since superseded by
  `72ff4e1` (this doc's commit series). Everything citing bb1e16a as "last
  updated" should be read as "at least bb1e16a." **[verified]**
- **Accurate:** CEF-only engine + explicit `--engine` errors; 52 tests at
  writing (still 52 after the orphan fix — it added no unit tests);
  "21/21 at last full run" (true for `orphanfix3`, clean stderr; two
  intervening release runs took the shutdown fallback — CONTEXT's trap list
  already documents the fallback race) **[verified]**; harness-outside-repo
  and fixture path; no installer; sandbox/`--disable-gpu` caveats.
- **Missing from CONTEXT (gap, not error):** it does not state that
  9 of 14 CEF client handlers are unwired (§4 below) or that find/zoom/
  downloads/print/devtools have no shell entry points at all. This analysis
  is the companion detail.

## 4. CEF handler APIs: wired vs. default behavior

Our `CefClient` (`src/engine/cef.rs:268-311`) returns exactly five handlers:
`display_handler` (address/title change), `life_span_handler` (create/close
lifecycle + popup hook point), `load_handler` (load end/error/loading state),
`keyboard_handler` (shell-shortcut forwarding), `focus_handler` (focus epoch),
plus an empty `browser_process_handler` (`:262-266`, init-time only).
CEF 158.1.1's `Client` offers 14 getters (bindings `:28779-28839`).
Unwired nine, with the method(s) that matter:

| Handler (bindings) | Key methods | Our state | Behavior today [guess unless noted] |
|---|---|---|---|
| **Request** (`:28839`) | `on_certificate_error` (`:27766`), `get_auth_credentials`, `on_select_client_certificate`, `on_before_browse` | **Unwired** | Cert errors → Chromium interstitial inside the child (our shell error text may also paint behind it). HTTP-auth/basic-auth sites: no credential prompt path wired — likely fails or hangs **[guess]**. `on_before_browse` is also the hook a popup/new-window *policy* would use |
| **LifeSpan popup** (`on_before_popup` `:21648`) | `on_before_popup`, `on_before_popup_aborted` | **Unwired override** (handler wired, method default) | Default: CEF opens a new top-level browser window unmanaged by Tessera tabs. Never observed on YouTube/Roblox/GitHub (all same-tab) — popup flows (e.g. Roblox "Google" button) are **untested** |
| **Download** (`:28791`) | `on_before_download` (`:19435`), `on_download_updated` | **Unwired** | Default CEF download path/behavior unverified; UI placeholder promises "not saved yet" (`content.rs:330`) **[verified text]** — behavior may contradict the placeholder **[guess]** |
| **Permission** (`:28811`) | `on_show_permission_prompt` (`:22831`), `on_request_media_access_permission` | **Unwired** | Camera/mic/location/notification prompts: CEF default ([guess] likely deny/no prompt surface in windowed mode). Roblox/WebRTC-style access untested beyond the one observed firewall prompt |
| **ContextMenu** (`:28779`) | `on_before_context_menu` (`:16885`), `on_context_menu_command` | **Unwired** | Chromium's default right-click menu inside the child window (bypasses Tessera chrome; DevTools entry would appear there) **[guess]** |
| **Dialog** (`:28783`) | `on_file_dialog` (`:17936`) | **Unwired** | `<input type=file>` chooser: CEF default OS dialog **[guess]**; our engine-page copy claims file pickers "not implemented" (`content.rs:1061`) — may be wrong in practice |
| **JsDialog** (`:28815`) | `on_jsdialog` (`:21034`), `on_before_unload_dialog` | **Unwired** | `alert/confirm/prompt` and beforeunload: CEF default typically suppresses/dismisses without a handler **[guess]** — sites relying on `confirm()` silently get "cancel" |
| **Find** (`:28799`) | `on_find_result` (`:19944`) + `BrowserHost::find` (`:13121`) | **Unwired, no UI** | Find is entirely absent from the shell (no Ctrl+F) **[verified]** |
| **Print** (`:28831`) | `on_print_dialog` (`:23705`) + `BrowserHost::print` (`:13112`) | **Unwired, no UI** | No print path; Ctrl+P goes to the page/CEF default **[guess]** |
| **Drag** (`:28795`) | `on_drag_enter` (`:19728`) | **Unwired** | Drag of links/images/text handled by Chromium inside the child; OS-file drop behavior unverified **[guess]** |

Also unwired `BrowserHost` APIs with no shell surface: `set_zoom_level`
(`:13090`), `show_dev_tools` (`:13131`), `stop_finding`, favicon/title are
handled (display), `get_visible_navigation_entry` for security-info (unused).

Wired-and-verified behaviors worth stating: keyboard handler forwards shell
shortcuts from page focus (verified live); load handler drives title/URL sync
(verified); life-span `do_close`/shutdown sequencing (verified, with the
documented release fallback race).

## 5. Stale-document register (post Servo→CEF switch)

Severity = risk a reader/agent acts on the stale claim as current truth.

| Doc | Stale claim | Severity | Suggested action |
|---|---|---|---|
| `docs/prototype/DESIGN_DIRECTION.md:12,33,37,77` | "Servo is the intended engine and is not attached… No web page is rendered" — describes the shell-only era as present tense | **High** | Add a supersession banner (design language itself is still valid) |
| `docs/PHASE_2_PROTOTYPE.md:13,32,51` | "content area prepared for Servo", "Do not silently substitute Chromium or WebView2" | **Medium** (mitigated: flagged in `AGENTS.md` + `CONTEXT.md`, brief itself unamended) | Banner noting the engine clause superseded 2026-12-18 |
| `docs/knowledge-base/01_PROJECT_VISION.md:8,36,55,70,80` | Vision built on Servo; "without Chromium underneath" (`02_…:81` pitch) | **Medium** (historical record, but read as intent) | Banner in KB index pointing at `CONTEXT.md`; keep body as history |
| `docs/knowledge-base/09_BROWSER_FUNCTIONALITY_SCOPE.md` (whole doc) | Servo ownership table, tiers referencing Servo hooks/WPT/GStreamer (`:21-44,82,98,108-110,136-142`) | **Medium** | Rewrite ownership columns for CEF (this analysis §1 is the input); keep tier *intent* |
| `docs/knowledge-base/15_ROADMAP_AND_MILESTONES.md:51` Stage 4 | "Servo engine embedding and rendering" | Low-Medium | Retitle per README's CEF stage 4 |
| `docs/knowledge-base/decisions/ADR-0001-SERVO-AS-RENDERING-ENGINE.md` | Servo chosen as engine | **Medium** | Write ADR-0003 (CEF supersedes ADR-0001); link both ways |
| `docs/knowledge-base/decisions/ADR-0002-EMBEDDING-AND-COMPOSITING.md` | Servo offscreen-GL compositing decision | Low-Medium | Mark superseded-by-implementation (native child HWND) |
| `docs/knowledge-base/02_MARKET_AND_COMPETITOR_LANDSCAPE.md:10,28,70,81` | "Our engine: Servo"; extension stance "build runtime around Servo" | Low (research record, dated) | Leave; KB index banner covers it |
| KB `research/*` (BRAVE/HELIUM/FIREFOX/GALILEO/PRIVACY_SECURITY/RUST_STACK…: "On Servo we can…") | Conditional Servo recommendations | Low | Leave as dated research; do not rewrite history |
| `docs/prototype/DEVELOPMENT_PLAN.md` §§1-9, §10 | Shell-only/Servo-era plan as executed | Low | Already mitigated by status notes (`:4,:7`) + §11 CEF addendum; no action |
| `docs/prototype/DEVELOPMENT_REPORT.md` | — | **Current** (rewritten for CEF; Servo mentions are historical/accurate) | None |
| `README.md` | — | **Current** (roadmap stage 4 = CEF Partial; stage 1 Servo wording is historical-done) | None |
| `CONTEXT.md` | HEAD hash `bb1e16a` | Low | Bump on next touch |
| `AGENTS.md` mission item 1 | "Servo + Rust Windows browser" | Low | Flagged in Phase 2 section; mission text left historical |

Not stale: `ENGINE_COMPARISON.md`, `MISTAKES.md` (entries are dated records;
entry 36 explicitly superseded by 37), README current-state/limits sections.

## 6. Priorities (recommendations — labelled guesses/opinions)

Ordered by user-visible breakage-per-effort under CEF, not by doc 09's tiers:

1. **P0 — Popup policy (`on_before_popup`).** Decide: deny popups, open in a
   new Tessera tab, or allow CEF window. Test with a known popup flow first
   (already have the harness pattern). Small, unblocks auth flows that use
   popups; today behavior is CEF-default and unmanaged.
2. **P0 — JS dialogs + file dialog defaults test.** One live probe page
   (`alert/confirm/prompt`, `<input type=file>`, beforeunload) tells us what
   unwired defaults actually do; wire `JsdialogHandler`/`DialogHandler` only
   where defaults are wrong. Cheap certainty before code.
3. **P0/P1 — Certificate + auth errors (`RequestHandler`).** Wire
   `on_certificate_error` to an honest interstitial decision (never
   auto-continue), and `get_auth_credentials` for HTTP auth. Security-visible;
   currently delegated blindly to Chromium defaults.
4. **P1 — Downloads (DownloadHandler + replace placeholder).** The UI already
   has the page; CEF can stream IDs/progress to it. Includes cancel/open
   actions later; default path/safety policy is ours to set.
5. **P1 — Permission prompts (PermissionHandler, default-deny).** Needed
   before any WebRTC/media/notification claim; store per-site decisions
   (settings schema bump). Test camera/mic/location prompts live.
6. **P1 — Find (Ctrl+F bar) + Zoom (`set_zoom_level`).** Both are
   one-API-call features with handlers for counts; high daily-driver value,
   low risk. Zoom persistence defaults to per-tab session-only first.
7. **P1 — Context menu policy.** Replace Chromium's menu with a Tessera menu
   (Back/Forward/Reload, Copy link/address, View source/Inspect) via
   `on_before_context_menu`; at minimum stop leaking "Inspect" surprises.
8. **P2 — Storage foundation (roadmap stage 3) then History/Bookmarks/
   session restore (stage 6).** Everything in doc 09's data section depends
   on it; also fixes "history is in-memory only."
9. **P2 — Print + PDF check.** Probe CEF's built-in PDF viewer and
   `BrowserHost::print` with `PrintHandler`; wire Ctrl+P only if the dialog
   path behaves. Print-preview embedding is the expensive part — defer.
10. **P2 — DevTools host (`show_dev_tools`).** One API call gives a separate
    DevTools window; tab-embedded host UI is the larger later decision.
11. **P2 — Drag & drop policy** (`DragHandler` + OS drop): decide allow/deny
    per type, especially file drops onto pages. Probe first.
12. **P3 — Security hardening proper:** enable CEF sandbox (retire
    `no_sandbox=1`), retest `--disable-gpu` on other GPUs, per-site data
    controls, HTTPS-first enforcement (CEF has its own; ours is policy text).
13. **P3 — Blocking/extensions/media** per doc 09 tiers, re-scoped for CEF
    (resource interception vs. adblock-rust; CEF extension loading evaluated
    behind a flag). **P4 — installer/single-instance/default-browser**
    (roadmap stage 14) once the above settle.

Explicit non-priority: re-running the Servo/CEF/WebView2 benchmark — the
engine choice is made; benchmarks only matter again for the *memory-saver*
feature (stage 8), measured on CEF process trees when that feature is built.

---

*Evidence basis: `09_BROWSER_FUNCTIONALITY_SCOPE.md` (full read),
`README.md:183-201`, `CONTEXT.md`, `prototype/tessera-browser/src/**`
(handler wiring `engine/cef.rs:262-311`, settings `core/settings.rs:65-69`,
placeholders/limits copy `ui/content.rs:326-330,877,1061`), CEF bindings
`x86_64_pc_windows_msvc.rs` (client getters `:28779-28839`; method lines in
§4). Anything marked [guess] about unwired-API defaults needs a live probe
before being relied on.*
