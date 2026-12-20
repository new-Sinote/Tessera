# Open-Source Project Source Review

**Date:** 2026-12-18 · **Author:** `open-source-researcher` (SubQ team),
consolidated by SubQ · **Method:** shallow clones into
`%TEMP%\opencode\research\`, then source reading. Our repository was not
edited. "Verified" = read in cloned source at the stated commit; "Inference" =
the agent's judgement. Short SHAs are clone HEADs.

## 1. tauri-apps/cef-rs @ `6c4b3df` - primary dependency candidate

**Stack (Verified):** Rust workspace; `cef/` (safe API), `sys/` (bindings),
`examples/{cefsimple,osr,tests_shared}`. Dual `LICENSE-APACHE`/`LICENSE-MIT`
present - reuse permitted with notices.

**Architecture (Verified):** Builder-pattern traits over raw CEF
(`ClientBuilder`, `BrowserSideHandler`, `MessageRouterBrowserSide`);
thread-affinity enforced by
`debug_assert_ne!(currently_on(ThreadId::IO), 0, ...)` in IO-thread entry
points.

**Traced feature - OSR + JS bridge + custom content:**
- `examples/osr/src/main.rs:273-306` - `WindowInfo{ windowless_rendering_enabled:
  true, shared_texture_enabled: accelerated_osr, external_begin_frame_enabled:
  accelerated_osr }`, then `cef::browser_host_create_browser_sync(...)` with an
  `OsrRenderHandler`; resize forwards `host.was_resized()` (`:331-340`),
  redraw calls `host.send_external_begin_frame()` (`:323-329`). This is exactly
  the host loop an egui OSR backend must replicate.
- `cef/src/wrapper/resource_manager.rs:906-950` -
  `ResourceManager::on_before_resource_load` (IO thread) walks registered
  providers in order (`ContentProvider`, `DirectoryProvider`,
  `ArchiveProvider`, `:259/:312/:478`), returning `RV_CONTINUE_ASYNC` when a
  provider may handle the request - the sanctioned way to serve custom
  schemes/content without our own scheme handler.
- `cef/src/wrapper/message_router.rs:17-27,85` -
  `MessageRouterConfig{ js_query_function: "cefQuery", ... }`; JS->Rust via
  `BrowserSideHandler::on_query_str/on_query_binary`, answered through
  `BrowserSideCallback::success_str/failure` (`:62-72`). This is our
  internal-page <-> Rust bridge.

**Learn/reuse:** direct dependency (Apache/MIT). The OSR example is the
reference for painting CEF into an egui/wgpu frame; `ResourceManager` +
message router cover custom schemes and internal pages.
**Risk:** low license risk. Maintenance: very active (last push 2026-12-12).
**Inference:** API churn between CEF versions is the main cost; pin the CEF
version deliberately.

## 2. magnetite-browser/magnetite @ `efd72c0` - study only (EUPL-1.2)

**Stack (Verified):** Rust workspace (`crates/{app,core,engine,ui,importer,
windows}`); engine `Cargo.toml:21` pins a **fork** of cef-rs
(`magnetite-browser/cef-rs` rev `893437b...`) and `adblock = 0.13` (Brave's
engine) at `crates/engine/Cargo.toml:32`. Exact CEF version: **UNVERIFIED**.

**Architecture (Verified):** Clean layering - pure `magnetite_core` model
(`core/src/{model,sidebar,split,archive}.rs`) vs `crates/app/src/state/*.rs`
state machines vs `crates/engine/src/{cef_app,client,bootstrap,...}.rs` CEF
hosting. Persistence is **JSON, not SQLite**: `state.json` (`Persisted` struct,
`crates/app/src/state/persist.rs:19-63`, `load_or_default:129`) and per-profile
`history.json` (`crates/app/src/state/history.rs:1-65`, `record():103`).

**Traced feature - split view:** `SplitNode<Id>` tree persisted with a
backwards-compatible deserializer `splits_compat` (`persist.rs:67-80`, accepts
the old per-space map shape). Mutations in `crates/app/src/state/splits.rs`:
`split_insert(:117)`, `split_reorder(:159)`, `split_swap(:167)`,
`split_remove(:190)`. Tab lifecycle in `state/tabs.rs`:
`tabs_to_load_at_start(:763)`, `tabs_to_unload(:792)`, `open_tab_from(:335)`,
`tab_after_close(:514)` - a complete session/unload policy surface.

**Learn (patterns only):** the split-tree as pure data plus a JSON
`Persisted` snapshot with compat shims is a strong template for our session
restore; `tabs_to_unload` pressure policy informs tab suspension.
**License risk: HIGH for copying** (EUPL-1.2 copyleft) - reimplement the
ideas. Maintenance: very active (2026-12-17). More study of
`engine/src/client.rs` CEF hosting is worth it under study-only discipline.

## 3. PBJ-2/tabripple-desktop @ `10ec67c` - Apache-2.0, CDP-centric

**Stack (Verified):** `app/Cargo.toml:26` depends on `cef = 156.4.0` (plus a
vendored `cef-dll-sys`); `core/` is a CDP-driven controller
(`self.cdp.page(session, ...)` throughout). Most code comments are Korean - a
real maintenance/usability cost for our team.

**Architecture (Verified):** `core/src/controller.rs` (`FrozenRt:26`,
`copy_bytes():1686`) coordinates `freeze.rs`, `policy.rs` (`Skip` enum `:9`),
`revive.rs`, `capture.rs`, `store.rs`, `frozen_url.rs`.

**Traced feature - freeze/revive cycle:**
- Freeze: `freeze_now` (`freeze.rs:560`) -> `freeze_claimed_within(:578)`
  (semaphore `freeze_slots`, timeout measured *after* slot acquisition) ->
  `do_freeze(:692)` runs a guard gauntlet (`policy::why_not`, `editor_skip`,
  `guard_skip`, private-tab skip `:700-746`) before capturing.
- Snapshot (Verified, key detail): screenshots via CDP
  `Page.captureScreenshot` with zoom-aware tiling - `tile_params(:196-199)`
  computes clip rects in zoom-scaled device units, `capture_screenshot(:665)`
  serializes captures per tab via `capture_locks`. Outcome recorded as
  `FreezeOutcome::Frozen{ copy, bytes, tiles, links, texts, replaced, ... }`
  (`:161-178`); copies are encrypted on disk (comment `:763`, mechanism
  **UNVERIFIED**).
- Revive: `revive()` (`revive.rs:383`) -> `do_revive(:397)` reads stored
  scroll/`history.state` from `Meta`, prepares a "cover" screenshot so the
  reload transition is invisible, restores scroll (`restore_scroll:581`);
  POST-result docs revive by GET with fallback to the frozen copy
  (`:413-415`).

**Learn/reuse (Apache-2.0, reusable):** the guard-policy + outcome-enum
design, zoom-correct tiling math, and cover-then-replace revive sequence
transfer directly to a CEF tab-freezer. **Caveat (Inference):** freezing here
leans on CDP instrumentation of a live Chromium tab; under pure CEF we would
need the equivalent via `CefRenderHandler`/JS eval - feasible but not a
drop-in. Windows support is **UNVERIFIED** (app comments reference macOS
tooling). Worth a focused prototype spike.

## 4. bamidev/browser-window @ `a470d4f` - MIT, dated

**Stack (Verified):** Rust 2018 crate v0.12.3 over a **C FFI library** (`c/`,
`browser-window-c =0.3.2`); Cargo features select the backend: `cef`,
`edge2` (WebView2), `webkitgtk` (`Cargo.toml:15-20`). Multiple backends behind
one API - it is *not* CEF-only.

**Architecture (Verified):** three layers: public `src/browser.rs`
(`BrowserWindow`, event accessors `on_navigation_end()` etc. `:128-256`,
`navigate():312`, `exec_js():309`), optional threaded wrapper
`BrowserWindowThreaded` with `dispatch/delegate` (`:329-407`), and per-backend
impls in `src/core/browser_window/{c,webkit,edge2}.rs`. Construction via
`BrowserWindowBuilder::build/build_async/build_threaded/build_sync`
(`src/browser/builder.rs:34-126`).

**Traced feature - window creation:** `builder.rs:62` `build(app)` ->
backend constructor in `core/browser_window/c.rs:140` (`new(...)` returning
the C-backed handle) -> events surfaced as typed `*Event` handles in
`browser.rs`. Offscreen/OSR support: **not found** in the searched files -
**UNVERIFIED/absent**; this is a native-child-window toolkit, not an OSR one.

**vs raw cef-rs (Verified + Inference):** you trade cef-rs's
OSR/custom-scheme/message-router power for a small synchronous API and free
WebView2/WebKit backends. For an egui OSR browser that trade is wrong
(**Inference**); as a reference for event-handler ergonomics (`on_*`
accessors, `Rc` owner/handle split `browser.rs:50-94`) it is useful.
Maintenance: last push 2025-11-17 - over a year stale. MIT = safe to
read/copy small bits. Low priority.

## 5. hungry-detective/downloadcraft @ `21844cf` - MIT, best reusable download engine

**Stack (Verified):** Rust workspace with standalone engine crate
`crates/downloadcraft-engine/src/{download,segments,journal,limiter,file,zip,
sniff}.rs` (egui app in `src/`). License file present; prior API check: MIT.

**Traced feature - segmented download with resume:**
- Scheduler core `segments.rs:224` `SegmentMap::claim(worker, speed)` -
  verified algorithm: (1) orphaned segments first, biggest-first (`:226-238`);
  (2) split the slowest-finishing owned segment proportionally to owner vs
  average speed (`keep = rem * owner_speed/(owner_speed+avg)`, `:253-257`),
  with an "endgame" mode that splits crawling tails down to `ENDGAME_MIN`
  (`best_split:287-315`, `claimable:205`).
- Resume/integrity: unfinished ranges exported via `journal_ranges(:213)` ->
  `journal.rs` `Journal::save/load` (`:37-45`); `download.rs`
  `load_resume(:627)`, `run_once(:633)` rebuilds the map from the journal,
  emits `Event::Resumed`.
- HTTP correctness (Verified): `fetch(:1203)` validates `206` +
  `Content-Range` (`:1309`), treats `200`-to-Range as `Fail::RangeIgnored`
  (`:1327`) and falls back to single-stream, honours `Retry-After` on throttle
  (`:1259-1265`, `Fail::Throttled:250`), sends strong-ETag `If-Range`
  (`:432`), per-worker stats + speed limiter (`limiter.rs`, `WorkerStat:209`).

**Reuse verdict:** `segments.rs` + `journal.rs` are pure, dependency-light
logic - directly reusable (MIT) behind a CEF `DownloadHandler`, which would
feed it URL/headers/cookies while the engine does ranged fetching (CEF itself
only gives a single-stream item callback - **Inference** on integration
shape). Checksum/integrity verification of completed files: **UNVERIFIED** (no
hash check seen). Actively maintained (2026-12-14). High value; budget a spike
to drive it from CEF callbacks.

## 6a. GR0SST/Echo @ `55c624d` - study only (NOASSERTION)

**Stack (Verified):** Rust workspace; `crates/engine/src/lib.rs:1-5` -
"Chromium (via CEF) web views embedded as child views of a native window...
CEF is configured with an external message pump." GPUI app in
`crates/browser/src/lib.rs` (80+ feature modules incl. `split_layout`, `split`,
`peek`, `history`, `password_manager`).

**Traced feature - CEF hosting:** `Engine` struct (`engine/src/lib.rs:377`);
`Engine::pump()` (`:614`) drives CEF with an external pump (macOS
event-tracking guard `:625-637`); view creation at `:910`
`browser_host_create_browser_sync(...)` with per-role clients (page vs
DevTools inspector `:880-884`), downloads pre-bound to the browser *before*
creation and verified after (`bind` + `is_same` request-context check
`:926-938`) - a genuinely careful pattern for attributing downloads to tabs.

**Transfer to egui (Inference):** the engine/app split (app talks to engine
"only through this crate", `:2`) and pre-bind-then-verify download
attribution transfer well. Native-child-view hosting does **not** transfer to
our egui compositing needs. Split-view internals: `split_layout.rs` exists but
yielded no `pub` items in grep - function-level details **UNVERIFIED**.
Windows: heavily `cfg(macos)` - Windows path **UNVERIFIED**. Study patterns;
copy nothing (license unclear).

## 6b. Jatwaa/oya-browser @ `1a13307` - Apache-2.0 (+MIT files), egui shell reference

**Stack (Verified):** eframe/egui + `wry` 0.57/WebView2
(`crates/rc_browser/Cargo.toml:13,28-31`); workspace of `rc_*` crates
(browser, cdp, dom, ipc, js, layout, net, renderer, sandbox, vault). This is
the 57-file `Jatwaa/oya-browser`, **not** the TypeScript
`oya-browser/oya-browser` org repo.

**Traced feature - tab/session controller:**
`crates/rc_browser/src/tab_manager.rs` - `TabState(:543)`,
`BrowserController(:587)` with `new_tab(:644)`, `duplicate_tab(:662)`,
`close_tab(:672)`, `discard_idle_renderers(:685)`, `navigate(:696)`;
`BrowserSettings::load/save` (`:391-401`) JSON persistence; UI in `gui.rs` as
`impl eframe::App for RustChromeApp` (`:2449`, legacy name) with
`new(initial_url, StartupSecurity)` (`:1129`).

**Transfer to egui (Verified shapes, Inference on value):** the only target
actually built on **egui**, so its controller/settings/tab-state shapes map
1:1 onto our shell (minus WebView2 lifecycle calls). `discard_idle_renderers`
is a neat minimal tab-suspension hook. Apache-2.0 = reusable. Small codebase
(57 files), 1★, last push 2026-11-16 - a patterns reference, not a dependency.
Windows-native (WebView2) helps shell ergonomics, irrelevant for CEF hosting.

## Bottom line

Build on **cef-rs (OSR + ResourceManager + message router)**; take **designs**
from Magnetite (session/split persistence model) and Echo (engine/app boundary,
download pre-binding) without copying their code; prototype **TabRipple's
freeze guards** and **DownloadCraft's segment scheduler/journal** as the two
reusable algorithms (both permissively licensed). browser-window and Oya are
secondary references (event API ergonomics; egui tab controller respectively).
