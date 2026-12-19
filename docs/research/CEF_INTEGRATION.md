# CEF Integration: Upstream Comparison

**Date:** 2026-12-18 · **Author:** `technical-researcher` (SubQ team),
consolidated by SubQ · **No CEF process was run**; no benchmark claims.

**Sources:** our code (`prototype/tessera-browser/src/engine/cef.rs`,
`engine/mod.rs`, `main.rs`, `core/mod.rs`, `docs/prototype/CEF_HANDLER_PROBES.md`,
`docs/knowledge-base/MISTAKES.md` 30-41); shallow clone of
`github.com/tauri-apps/cef-rs` (commit `6c4b3df`, release 158.1.1+158.0.7) in
`%TEMP%\opencode\cef-research\cef-rs`; 33 headers from
`raw.githubusercontent.com/chromiumembedded/cef/master/include/*`; CEF
`docs/general_usage.md`, `docs/sandbox_setup.md`,
`docs/javascript_integration.md`, `docs/api_versioning.md`.

Labels: **[doc]** upstream documentation · **[meas]** observed in code,
headers or repositories · **[inf]** inference.

## 0. Headline correction

**[meas, re-verified by SubQ in the local registry manifest]** The `cef` crate
we pin (`cef = "=158.1.1"`, `Cargo.toml:13`) *is* cef-rs:
`cef-158.1.1+158.0.7/Cargo.toml` has
`repository = "https://github.com/tauri-apps/cef-rs"` and
`license = "Apache-2.0 OR MIT"`. There is no "cef-rs vs our crate" choice - we
are already on it.

## 1. Handlers we do not implement, ranked by user-visible impact

Our `CefClient` (`cef.rs:346-434`) supplies display, life-span, load, keyboard,
focus, jsdialog, dialog, request, permission, download, context-menu. Missing
vs `include/cef_client.h` getters **[meas]**: find, print, drag, frame, audio,
command, input, render, accessibility.

| # | Gap | Evidence | Impact |
|---|---|---|---|
| 1 | **Find in page** - no `CefFindHandler`, never call `CefBrowserHost::Find` (`cef_browser.h:560`) | **[doc]** `cef_find_handler.h` "Called to report find results returned by CefBrowserHost::Find()" | Ctrl+F is table stakes; today it silently does nothing |
| 2 | **`OnOpenURLFromTab`** - ctrl+click / middle-click | **[doc]** `cef_request_handler.h` ~L78-92: called for "links clicked via middle-click or ctrl + left-click"; **[meas]** our probe saw no `NEW_BACKGROUND_TAB` callback (`CEF_HANDLER_PROBES.md:137-143`) - this is the real path and we don't implement it | Users cannot open links in a background tab at all |
| 3 | **Zoom** - `SetZoomLevel`/`GetZoomLevel` (`cef_browser.h:473,482`) | **[meas]** zero call sites in `src/` | Ctrl+wheel / zoom menu absent **[inf]** |
| 4 | **Print** - `CefPrintHandler`, `CefBrowserHost::Print` (`cef_browser.h:537`) | **[meas]** no handler | `window.print()` / Ctrl+P no-op **[inf]** |
| 5 | **`OnProtocolExecution`** - now on `CefResourceRequestHandler` (`cef_resource_request_handler.h:203`) | **[doc]** "SECURITY WARNING: YOU SHOULD USE THIS METHOD TO ENFORCE RESTRICTIONS BASED ON SCHEME, HOST..." | `mailto:`/`tel:` dead; any future OS execution needs this allowlist |
| 6 | **Downloads UI** - handler exists (`cef.rs:735-840`) but only wakes the shell on terminal states | **[meas]** `on_download_updated` logs behind a probe flag | No progress/cancel/library surface |
| 7 | **DragHandler** (file drop into page), **AudioHandler** (per-tab mute), **FrameHandler** (subframe lifecycle) | **[meas]** absent from `cef.rs:346-434` | DnD into page, mute-tab, precise subframe load state **[inf]** |
| 8 | **Accessibility** - `CefRenderProcessHandler::GetAccessibilityHandler` | **[doc]** `cef_render_process_handler.h`; **[meas]** our `CefHostApp` has no render-process handler (`cef.rs:334-336`) | Screen readers get nothing |
| 9 | **Extensions** | **[meas]** grep of all 33 downloaded `include/*.h` for `LoadExtension\|CefExtensionHandler`: 0 hits; no `cef_extension_handler.h` | Chrome-style extensions are not available in current CEF; re-check `docs/knowledge-base/08_EXTENSION_COMPATIBILITY.md` assumptions |
| 10 | **OSR / RenderHandler** | see §6 | Only needed for in-canvas tabs or thumbnails |

## 2. Threading and message loop

**[doc]** `docs/general_usage.md:528`: `multi_threaded_message_loop = true`
(Windows/Linux) runs the browser UI thread separately; "CefInitialize() and
CefShutdown() should still be called on the main application thread"; "You will
need to provide your own mechanism for communicating with the main application
thread". Our setup matches: settings `cef.rs:286-294`, init on main thread
`cef.rs:298`, `cef::shutdown()` on main thread `cef.rs:2621`, cross-thread
communication via `EventLoopProxy` (`engine/mod.rs:96-191`) and
`post_task(ThreadId::UI, ...)` (`cef.rs:2396-2399`). **Sound.**

Shutdown is the delicate part. **[doc]** `cef_life_span_handler.h` (DoClose
block, ~L198-240): "The application should only exit after OnBeforeClose() has
been called for all existing browsers", and DoClose "will not be called if the
browser's host window/view has already been destroyed". Our `do_close` returns
1 (`cef.rs:2004-2037`) and shutdown waits for `DO_CLOSE_COUNT`, *then* destroys
the parent HWND, then waits for `OPEN_BROWSERS == 0` (`cef.rs:2575-2610`) - a
correct ordering, but the 5 s fallback calls `std::process::exit(0)` without
`cef::shutdown()` (`cef.rs:2612-2619`), skipping cache/cookie flush. Documented
alternative: `TryCloseBrowser()`/`CloseBrowser(false)` + `IsReadyToBeClosed()`
(`cef_browser.h:377,395`).

Focus: `SetFocus(parent)` from the winit thread (`cef.rs:2505-2515`) is
thread-affine and correct because the parent belongs to that thread; the child
belongs to CEF's UI thread, hence `SW_SHOWNOACTIVATE` and `host.set_focus`
discipline (MISTAKES 32, 41). Per-tab browsers: one windowed browser per tab is
the normal CEF model; cost is one renderer process group per site. There is no
CEF "discard tab" API - background-tab memory reclamation would mean destroying
the browser and losing session history **[inf]**.

## 3. cef-rs architecture and what to reuse

**[meas]** Repo layout: `cef/`, `sys/`, `download-cef`, `export-cef-dir`,
`update-bindings`, `examples/`; bindings are per-target generated files
(`cef/src/bindings/x86_64_pc_windows_msvc.rs`, 2.99 MB) wrapped by
`wrap_client!`/`wrap_app!`-style macros (the ones we call), plus hand-written
`wrapper/`: `message_router.rs` (67 KB), `resource_manager.rs` (38 KB),
`browser_info_map.rs`, `zip_archive.rs`, `stream_resource_handler.rs`. Safety
model: refcounted Rust wrappers over the C API with runtime (not compile-time)
thread affinity; `unsafe` is confined to the crate, which is why our app keeps
`#![deny(unsafe_code)]` (`main.rs:9`) except our own `windows-sys` calls.

Maintenance **[meas]**: crates.io `cef` = 614,933 downloads, last publish
2026-12-12, version tracks CEF (`+158.0.7`); Apache-2.0 OR MIT - no license
obstacle. Adjacent crates exist (`bevy_cef*`, `waterui-browser-cef`,
`cef-resource-handlers`) but their internals were not verified.

Worth adopting without switching: `wrapper::message_router` (§5),
`wrapper::resource_manager` (§4), and the **`sandbox` feature**:
`cef/Cargo.toml` `default = ["sandbox", "build-util", "resources"]`; we build
with `default-features = false` (`Cargo.toml:13`), and
`sys/build.rs:162,209,225` defines `USE_SANDBOX` only under that feature. That
is *why* `no_sandbox = 1` (`cef.rs:288`) is currently unavoidable.

## 4. Custom schemes: `tessera://`

**[doc]** `docs/general_usage.md:1145`: "**WARNING: Use the HTTP scheme instead
of a custom scheme to avoid a range of potential issues.**" Registration
requires `CefApp::OnRegisterCustomSchemes` "in all processes" (`cef_app.h`)
plus `CefRegisterSchemeHandlerFactory("tessera","", factory)` from
`OnContextInitialized` (`cef_scheme.h`; `general_usage.md:1165-1171`),
implemented with `CefResourceHandler` (`cef_resource_handler.h`) - or
`cef::wrapper::resource_manager` for directory/zip assets.

Today internal pages never touch CEF (`engine/mod.rs:392`, `cef.rs:2626`).
That buys: zero processes, instant paint, exact egui design control, no
origin/privilege surface. It costs: no links/forms/JS in internal pages, no way
for a page or extension to deep-link `tessera://settings`, no HTML/CSS reuse.

If adopted: register it **standard + secure + fetch-enabled**, gate it in
`OnBeforeBrowse` (also missing - risk 7) so web content cannot navigate or
iframe privileged pages, and keep egui for the current six pages until a page
needs web-platform features. **[inf]** Without that gate, `tessera://` becomes
reachable from any page.

## 5. JS integration for AI extraction

**[doc]** Two layers: renderer-side `CefV8Handler::Execute` (`cef_v8.h`) bound
in `CefRenderProcessHandler::OnContextCreated`
(`cef_render_process_handler.h:98`), and browser-side `CefMessageRouter`
(`include/wrapper/cef_message_router.h`; `general_usage.md:895`). **[meas]**
cef-rs ports the router (`cef/src/wrapper/message_router.rs`), so the
C++-only caveat does not apply - but we have no `GetRenderProcessHandler`
(`cef.rs:334-336`), so no bridge exists; adding one means a new `CefApp`
implementation plus `on_process_message_received`.

Cheapest extraction path first: `frame.execute_java_script(js,
Some(callback), 0)` - already used for scroll reset (`cef.rs:1697-1705`) -
one-shot DOM text reads with a `CefV8Value` result, no process-wide bridge.
Move to the message router only for async/promise-style calls. Either way:
inject only into allowlisted origins, treat results as untrusted text, and never
expose a privileged function to page JS.

## 6. OSR vs our child-HWND approach

**[doc]** `docs/general_usage.md:787`: "With off-screen rendering CEF does not
create a native browser window... Off-screen rendering does not currently
support accelerated compositing so performance may suffer as compared to a
windowed browser." L790: `SetAsWindowless()`; "If no parent window is passed...
some functionality like context menus may not be available."
`cef_browser.h:707` (WasHidden): "This method is only used when window rendering
is disabled." `windowless_rendering_enabled`: "Do not enable this value if the
application does not use windowless rendering as it may reduce rendering
performance."

Windowed children (ours) win on GPU compositing, native input/IME/focus/context
menus, and zero paint plumbing; they lose on z-order/focus fights (MISTAKES
32/39/41), no in-canvas composition, and screenshots require OS capture or
DevTools. OSR wins for tab thumbnails/previews, single-surface composition,
deterministic screenshots; it costs a full `CefRenderHandler`
(GetViewRect/GetScreenInfo/OnPaint) plus input, cursor, IME, and texture upload.
**[meas]** cef-rs has an `accelerated_osr` feature (D3D12/`wgpu` texture import)
that removes the "no accelerated compositing" caveat for the GPU path.
Recommendation: stay windowed; add OSR only for thumbnails, and if so evaluate
`accelerated_osr`.

## 7. Request interception / network

**[doc]** `CefRequestHandler::GetResourceRequestHandler` runs on the IO thread
and returns a `CefResourceRequestHandler` with `OnBeforeResourceLoad`
(modify/redirect, `RV_CONTINUE/ASYNC/CANCEL`), `GetResourceHandler` (serve from
Rust), redirect/response/load-complete hooks, cookie filters, and
`OnProtocolExecution` (`cef_resource_request_handler.h:203`);
`general_usage.md:1194`, `:1161` (resource manager). Proxy/DNS: CEF exposes
proxy configuration via `CefRequestContext` preferences (`cef_preference.h`)
or command-line switches; there is no per-request DNS hook - DoH/adblock-DNS
belongs at the OS/proxy layer **[inf]**. Adblock integration point:
`OnBeforeResourceLoad` -> `RV_CANCEL` on blocklist match, `GetResourceHandler`
for scriptlet/cosmetic injection. **[meas]** our `CefRequestHandler`
(`cef.rs:1141-1307`) implements only certificate errors, auth, client certs,
renderer termination - no interception, so no adblock/privacy hook exists yet.

## 8. Top risks with fix direction

1. **Unsandboxed renderers.** ~~`no_sandbox: 1` plus
   `default-features = false` dropping cef-rs's `sandbox` feature.~~ **RESOLVED
   2026-12-19** - implemented exactly as this risk predicted (client DLL run by
   prebuilt `bootstrap.exe`, `sandbox_info` forwarded to
   `CefExecuteProcess`/`CefInitialize`, `no_sandbox = 0`). Child command lines
   verified free of `--no-sandbox`. See §9 for the verified layout and traps.
2. **`--disable-gpu` shipped to everyone** (`cef.rs:330`, MISTAKES 31). Fix:
   gate behind env/flag, attempt GPU first, fall back on GPU-process failure;
   measure.
3. **Shutdown can bypass `cef::shutdown()`** via `process::exit(0)`
   (`cef.rs:2612-2619`), against the documented exit ordering. Fix:
   `CloseBrowser(false)`/`TryCloseBrowser()` per browser plus a longer logged
   deadline before any hard exit.
4. **Download reservation creates the target file before CEF writes**
   (`cef.rs:700-724`): canceled/failed downloads leave 0-byte files, no
   `.crdownload` semantics. Fix: delete on `is_canceled()/is_interrupted()` in
   `on_download_updated` (`cef.rs:835-838`), or reserve a temp name and rename
   on completion.
5. **A failed load can permanently wedge a tab**: `create_browser` returns
   early when `state.error.is_some()` (`cef.rs:2339`) and reconcile requires
   `error.is_none()` to create (`cef.rs:2750`), so a create/load failure has no
   retry path. Fix: separate `create_error` from `load_error`.
6. **`host.was_hidden()` on a windowed browser is a documented no-op**
   (`cef.rs:2465`; `cef_browser.h:707`). Hidden tabs may keep rAF/timers
   running - **[inf], unmeasured**. Fix: measure CPU with 10 background tabs;
   if hot, plan discard/restore (history loss) and remove the misleading call
   or document it.
7. **No `OnBeforeBrowse` / no `OnOpenURLFromTab`** (`cef.rs:1141-1307`).
   Consequences: middle/ctrl+click dead (§1 #2), no scheme allowlist, no way to
   gate a future `tessera://` handler. Fix: implement both; allowlist
   http/https/(file) and route new-tab intents.
8. **Three parallel modal registries** (`cef.rs:461-465`, `880-901`,
   `1316-1318`) each independently hide the child and must remember
   `focus_shell()`/`SetFocus` - the bug class in MISTAKES 41; the next modal
   (find bar, print preview, download prompt) will re-earn it. Fix: one
   shell-modal owner (counter + single suspension/focus path).
9. **Minor:** `log_severity: DISABLE` (`cef.rs:292`) hides CEF warnings - use
   WARNING in debug builds.

## Open questions / not verified

- No live run: OSR-vs-windowed performance, background-tab timer behavior, and
  GPU-path viability are unmeasured.
- Whether CEF *removed* extension support or relocated it: **[meas]** zero
  `LoadExtension`/`CefExtensionHandler` hits across current `include/*.h`;
  removal is **[inf]** from that absence.
- `bevy_cef*` / `waterui-browser-cef` internals unverified (crates.io metadata
  only).
- CEF DoH/proxy preference keys not inspected (`cef_preference.h` not
  downloaded).

## 9. Sandbox bundle layout - verified on Windows (2026-12-19)

Source for the contract: the cefsimple example in the cef crate's upstream
repo (`tauri-apps/cef-rs`, `examples/cefsimple`) plus live experiments in this
repo. **[verified locally]**

- **Process layout:** the shipped app exe is CEF's `bootstrap.exe` (renamed,
  e.g. `tessera_browser.exe`); it loads our client DLL (`tessera_browser.dll`,
  a `cdylib`) and calls the exported
  `RunWinMain(HINSTANCE, *const u8 command_line, i32 show, *mut u8 sandbox_info)`.
  `bootstrap.exe` resolves the DLL by name next to itself.
- **sandbox_info must be threaded into BOTH** `cef_execute_process(...,
  sandbox_info)` and `cef_initialize(..., sandbox_info)`. Passing null in
  either place leaves Chromium without the sandbox token and every child
  silently gets `--no-sandbox`.
- **The `sandbox` crate feature must be a DEFAULT feature.** `bundle-cef-app`
  rebuilds the lib with a plain `cargo build --lib` and passes no features
  through; a non-default feature would silently produce a DLL without
  `RunWinMain`. Upstream cefsimple does exactly this (`default = ["sandbox"]`),
  with `--no-default-features` as the unsandboxed escape hatch.
- **Bundle contents** (what `bundle-cef-app`'s `copy_app` produces on Windows):
  all non-exe files from the CEF dist (libcef.dll, chrome_elf.dll, the .pak
  files, icudtl.dat, snapshot, swiftshader/vulkan, d3dcompiler/dxcompiler), the
  `locales/` folder, the client DLL (+pdb in dev), `bootstrap.exe` renamed to
  the app exe name, and `<app>.exe.manifest` (from `cef::build_util::win`).
- **In this environment** `bundle-cef-app` itself fails: it re-resolves the
  `cef` package from the registry checkout and its cef-dll-sys build script
  cannot find cmake. We assemble the identical layout with
  `docs/prototype/bundle-sandbox.ps1` instead.
- **Verification method:** inspect child command lines of the running
  bootstrap process (`Win32_Process` filtered by ParentProcessId) for
  `--no-sandbox`; all gpu/utility/renderer children must be clean.
- **Dev workflow caveat:** with `sandbox` default, `cargo build` produces a
  placeholder bin plus the DLL; `cargo run`/the bin does nothing useful - launch
  the bundle. (IMC-Browse documents the same caveat independently.)
