# Design: Ren extension host on CEF + bundled uBlock Origin Lite

Date: 2026-12-25. Status: owner-approved decisions (brainstorming Q&A, same day).

## Intent

Replace Tessera's built-in ad-blocking ("our shell thing") with a real
WebExtension runtime ported from Ren Browser, ship **uBlock Origin Lite**
(Firefox build) bundled unpacked, keep the shield icon in the sidebar —
but clicking it opens the uBO Lite popup instead of the current toast
(`prototype/tessera-gpui/src/shell/sidebar.rs:216`, "origin-shield").

Why: CEF 158 exposes **no** extension APIs (verified against pinned
headers — no `cef_extension`, no `LoadExtension`), so extensions can only
exist if we host them ourselves, the way Ren does over Servo. Ren's stack
is already split engine-agnostic crates behind a `BrowserOps` trait, and
Ren proves uBO Lite works on it (network blocking, cosmetic filtering,
popup). Full uBO (MV2) is out of scope: it needs blocking `webRequest`,
which Ren does not implement.

## Owner decisions (2026-12-25)

1. **Variant:** uBlock Origin Lite (MV3, declarativeNetRequest), not full uBO.
2. **Scope:** full Ren host port (core + bridge + host) re-hosted on CEF;
   uBO Lite is the first bundled extension, general `.xpi`/`.crx` install follows.
3. **Built-in blocker:** removed. EasyList request blocking, cosmetic
   stylesheet injection, and the Shields ads/cosmetic layers go away once
   uBO Lite blocking is live-proven. Other privacy layers (cookies,
   referrer, WebRTC, param stripping) stay. If uBO Lite is removed or
   disabled, there is no ad-blocking and the UI says so.
4. **Source:** pinned unpacked uBO Lite (Firefox build) ships beside the
   app (GPL-3.0 files + notices), installed into the profile on first run.
   No download endpoint.

## Source material

Ren snapshot at `C:\Users\Me\Downloads\Ren-Browser-main` (MPL-2.0,
top-level `LICENSE` authoritative per owner snapshot rule):

- `crates/ren-ext-core` — manifest (MV2/MV3, gecko id, CRX `key` identity),
  installer (.xpi/.crx v2+v3/.zip/unpacked, zip-slip-safe, size limits),
  match patterns, i18n, declarativeNetRequest engine.
- `crates/ren-ext-bridge` — JS `chrome.*`/`browser.*` shim generation for
  content/page/background contexts; wire protocol in its `PROTOCOL.md`
  (sync `prompt()` calls JS→browser, evaluated JS for events).
- `crates/ren-ext-host` — Rust host: storage, messaging/ports, tabs/windows,
  scripting, contextMenus, alarms, permissions, DNR dynamic/session rules,
  action buttons/badges, background lifecycle. Depends only on
  `BrowserOps`.
- `src/extensions/` (Servo glue) — reference for the CEF glue below:
  scheme serving, hidden background WebViews, anchored offscreen popup,
  user-script content injection, DNR on resource loads.

## Architecture on CEF

Port the three crates into `prototype/tessera-browser/src/extensions/`
as three modules (`core`, `bridge`, `host`), keeping MPL-2.0 headers,
adding `LICENSE` (MPL text) + `NOTICE` entries. New dependencies only
where Ren needs them and versions already resolvable: `regex`, `log`,
`base64`, `getrandom` (already in lock history), `zip` (deflate only —
needs one fetch if not cached).

CEF `BrowserOps` implementation (new file `engine/cef/extensions.rs`,
following `tessera-cef-integration` rules: UI-thread affinity, tasks via
`SharedState`, `UiWaker` wakeups, `// SAFETY:` on any unsafe):

| Ren/Servo concept | CEF equivalent |
|---|---|
| `ren-extension://<host>/…` protocol | `tessera-extension://` custom scheme (register in **every** process like `tessera://`), factory in `on_context_initialized`, gated by web-accessible resources |
| Background page WebView (hidden) | Hidden CEF browser per extension (alloy windowed child never shown, or offscreen-rendered); MV3 service-worker script loaded as normal script in generated page (Ren does the same) |
| Popup offscreen WebView + blit | Small windowed CEF child browser positioned under the shield button; tab child hidden while open (CEF occlusion rule), restored on close |
| Content scripts as Servo user scripts | `CefRenderProcessHandler::on_context_created` in renderer: inject Ren bundle per matching frame (document-start semantics); renderer gets extension configs/bundles from browser process (transport decided by spike below) |
| JS→browser calls via `prompt()` | **Spike slice decides:** (a) `CefJSDialogHandler::OnJSDialog` prompt interception answered synchronously by the host (closest to Ren semantics), or (b) V8 native function → `CefProcessMessage` → browser-side handler. Fallback is (b) if (a) deadlocks/hangs the UI thread. |
| Events browser→JS via `evaluate_javascript` | `CefFrame::ExecuteJavaScript` with Ren's `dispatch_script` strings |
| DNR on resource loads | `CefResourceRequestHandler::on_before_resource_load` (existing file `engine/cef/request.rs`): evaluate host rules synchronously; RETURN_CANCEL for block, redirect via `request.set_url` |
| `tabs.*` APIs | Map host tab ids ↔ session `TabId`s in the GPUI shell / engine seam |

Extension identity/storage dirs live under the profile:
`extensions/` (installed packages, Ren layout) and `extension-storage/`
(`storage.local`/`sync`), mirroring `paths.rs` in Ren.

## Bundled uBO Lite

- Pin the Firefox-build uBOLite `.xpi` from `gorhill/uBOLite` releases at
  implementation time; record version + SHA-256 in `assets/extensions/README.md`.
- Unpacked into `assets/extensions/ublock-origin-lite/` in-tree;
  `scripts/bundle-sandbox.ps1` copies it beside the exe as
  `extensions/ublock-origin-lite/`.
- First run (installed-marker absent in profile): install from that dir
  via `ren-ext-core` `install_from_path`; never touches network. GPL-3.0
  licence file travels with the files; `NOTICE` describes the bundling.
- Shield click → host `action_clicked` for uBOLite → popup URL from its
  manifest `action.default_popup`, anchored at the shield button.
  Dashboard/options open as a normal tab on `tessera-extension://…`.

## Removal of the built-in blocker (last slice, after uBOLite live)

- `adblock` crate dependency + `AdblockRegistry` (`cef_state.rs`),
  startup `ensure_loaded` (`init.rs`), serialized cache files.
- Cosmetic stylesheet/script injection (`handlers.rs` load-end block,
  `engine/cef/network.rs` cosmetic helpers) — uBOLite content scripts
  replace it.
- Built-in request-cancellation path in `request.rs` replaced by DNR
  evaluation; blocked-count UI seam rewired to DNR match counts
  (`Host::record_match`) so counts stay honest.
- Shields panel (`pages.rs::shields_panel`): drop "allow ads/trackers"
  and "allow cosmetic filters" layers + their `SiteShieldsOverride`
  fields/use in the engine gate; copy states blocking is uBO Lite.
  Remaining layers (3p cookies, referrer, WebRTC, param stripping) stay.
- `--disable-extensions` switch removed with the "no runtime" comment;
  Settings → Extensions page becomes the real extensions panel
  (list, enable/disable, remove, install from file/folder).

## Risks / spikes

1. **Transport spike first** (throwaway, env-flagged): prove one content
   script can call `chrome.storage.local.get` and get an answer under
   CEF without hanging the UI thread. This choice gates slices 4–5.
2. Renderer sandbox: sandboxed renderers may not read profile files —
   bundles/config must arrive via process messages, not FS reads.
3. `prompt()` in CEF requires JSDialog handling; if the browser process
   is the GPUI main thread, synchronous host answers must never block on
   GPUI work (host state only, wake via `UiWaker` after).
4. Popup-as-child-window focus/escape/Esc routing must follow existing
   overlay rules (single modal owner, `focus_shell()`).
5. uBOLite Firefox build expects `browser.*` promise APIs — Ren bridge
   already serves both names as one object; keep that.

## Verification

Per slice: `cargo fmt --check`, `cargo clippy --offline --all-targets --
-D warnings`, `cargo test --offline` (browser crate; GPUI crate when
touched). Engine slices additionally: release build + isolated
temp-profile live check (never the running instance), including clean
close with no leftover processes. Blocking proof: local test page with
known ad/tracker requests, counted via DNR matches; cosmetic proof:
host-rule hide visible in screenshot. Record exact test counts in
`OVERNIGHT_LOG.md`; update `CONTEXT.md`, `problems.md`, `MISTAKES.md`.
