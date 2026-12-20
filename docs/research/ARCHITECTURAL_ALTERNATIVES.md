# Architectural Alternatives and Decisions

**Date:** 2026-12-18. Each entry: current choice -> alternatives -> evidence ->
decision and what would change it. Sources are the documents in this library
and the upstream paths they cite. Do not change architecture for novelty.

## 1. Web engine: CEF (current) vs Servo / WebView2 / direct Chromium

- **Current:** CEF 158 through the `cef` crate (cef-rs), native child HWNDs.
- **Alternatives:** Servo (the original plan), WebView2 (removed), Chromium
  directly (no embedding API), Gecko/WebKitGTK.
- **Evidence:** `CONTEXT.md` records the 2026-12-18 user directive to remove
  Servo and use CEF. The knowledge base documents Servo's gaps (extensions,
  media, Windows sandbox guarantee, WPT 67.6%). WebView2 gives less control
  over handlers/processes and is Windows-only with no CEF-style client API.
  CEF provides Chromium rendering, networking/TLS, media, DevTools and a large
  handler surface (`CEF_INTEGRATION.md`). cef-rs is active and Apache/MIT.
- **Decision:** keep CEF.
- **What would change it:** a requirement for a fully open engine with no
  Chromium lineage, or CEF dropping a capability we cannot work around.

## 2. Embedding: windowed child HWND (current) vs off-screen rendering

- **Current:** one windowed CEF browser per web tab, native child HWND.
- **Alternative:** OSR (`windowless_rendering_enabled`, `CefRenderHandler`),
  optionally `accelerated_osr` (cef-rs feature, D3D12/wgpu texture import).
- **Evidence:** `CEF_INTEGRATION.md` section 6. CEF docs say OSR does not
  support accelerated compositing by default and may lose context menus;
  windowed mode keeps native input, IME, focus and GPU compositing. OSR gives
  in-canvas composition, deterministic screenshots and thumbnails.
- **Decision:** stay windowed. Use OSR only for tab thumbnails/previews, and
  evaluate `accelerated_osr` first if that is pursued.
- **What would change it:** a requirement for in-canvas tab compositing or
  screenshot-based AI features that OS capture cannot satisfy.

## 3. CEF binding: cef-rs (current) vs browser-window vs raw bindings

- **Evidence:** `OPEN_SOURCE_SOURCE_REVIEW.md` sections 1 and 4. cef-rs is
  active, Apache/MIT, exposes OSR, `ResourceManager` and the message router.
  `browser-window` is a multi-backend native-window toolkit, last pushed
  2025-11-17, with no OSR found.
- **Decision:** keep cef-rs.
- **What would change it:** cef-rs becoming unmaintained across a CEF upgrade.

## 4. UI: egui + winit + glutin (current) vs GPUI / iced / Tauri

- **Current:** egui 0.38, winit 0.30, glutin/glow.
- **Alternatives:** GPUI (Echo/Woven), iced (iced-cef), Tauri/web UI
  (Magnetite uses a native UI, Oya uses egui+WebView2).
- **Evidence:** egui is proven in the Servo shell lineage and gives immediate-
  mode custom chrome that matches the Pure Black design system. GPUI is macOS-
  centric in Echo (`cfg(macos)` throughout per `OPEN_SOURCE_SOURCE_REVIEW.md`);
  iced-cef is a 0-star experiment. Oya, the only egui browser found, is a
  57-file 1-star project useful for controller shapes.
- **Decision:** keep egui; borrow controller/session patterns, not frameworks.
- **What would change it:** accessibility or text-input requirements egui
  cannot meet, or a measured rendering disadvantage.

## 5. Persistence: JSON settings (current) + new SQLite profile DB

- **Current:** `settings.json` only; history/bookmarks are in-memory and
  placeholder pages.
- **Alternative:** one SQLite database for everything, or JSON for everything.
- **Evidence:** `SUBSYSTEM_INTEGRATION.md` section 4; rusqlite 0.44.0, WAL,
  one writer thread. `docs/knowledge-base/13_DATA_MODEL_AND_STORAGE.md` already
  chose rusqlite + `rusqlite_migration`. Settings are small and atomic-write
  friendly; history/bookmarks/downloads need indexed queries and FTS.
- **Decision:** keep settings JSON; add `profile.db` (SQLite/WAL) for
  history, bookmarks, downloads and permissions. Never open a DB connection on
  the CEF IO thread.
- **What would change it:** a need for full-text or multi-window sync that
  SQLite handles better; then migrate settings too.

## 6. Networking: CEF/Chromium (current) vs a Rust HTTP stack

- **Alternatives:** hyper/h3/quinn/hickory for our own fetching.
- **Evidence:** CEF already provides HTTP/2, HTTP/3, TLS, proxy and cookie
  handling. `CEF_PRIVACY_SECURITY.md` section 2: no CEF API for DoH; proxy is
  command-line/preferences. `OPEN_SOURCE_LIBRARIES.md` lists quinn/h3/hickory
  but notes they only matter for custom Rust-side fetching.
- **Decision:** keep CEF networking. Use a Rust HTTP client only for the
  optional accelerated-download engine (`SUBSYSTEM_INTEGRATION.md` section 3)
  where we must carry cookies/UA/referrer ourselves.
- **What would change it:** a requirement for DNS-level blocking or DoH that
  CEF cannot expose, which would mean an OS/proxy layer, not a rewrite.

## 7. Ad blocking: adblock-rust dependency

- **Evidence:** `SUBSYSTEM_INTEGRATION.md` section 1. MPL-2.0; build with
  `default-features = false, features = ["embedded-domain-resolver",
  "full-regex-handling"]` (otherwise `Engine` is not `Sync`). Network blocking
  plugs into `OnBeforeResourceLoad`; cosmetic injection is ours via JS.
- **Decision:** adopt for network blocking first.
- **What would change it:** measured memory or matching cost too high on
  EasyList, or CEF exposing native filtering.

## 8. Automation / DevTools: chromiumoxide behind a feature

- **Evidence:** `SUBSYSTEM_INTEGRATION.md` section 2. CEF exposes
  `remote_debugging_port`; chromiumoxide can `Browser::connect`. DevTools UI
  needs `devtools_resources.pak`, which our build does not ship.
- **Decision:** dev-only feature flag, port bound to localhost only, never on
  in release. Wrap in a small MCP server later; never expose raw CDP.
- **What would change it:** CEF shipping a first-class DevTools host API.

## 9. Downloads: CEF downloader (current) vs downloadcraft engine

- **Evidence:** `SUBSYSTEM_INTEGRATION.md` section 3. CEF exposes metadata but
  no response body; re-fetching loses blob/POST/auth-signed URLs and
  safe-browsing verdicts. downloadcraft is MIT but not on crates.io.
- **Decision:** keep CEF's downloader plus native pause/resume; copy
  downloadcraft's journal/segment design for our manager; vendor it only for
  explicitly accelerated large HTTP(S) GETs.

## 10. Tab lifecycle: live browsers vs discard/freeze

- **Evidence:** `OPEN_SOURCE_LIBRARIES.md` (Chrome `Tab.discarded` vs
  `Tab.frozen`), `OPEN_SOURCE_SOURCE_REVIEW.md` section 3 (TabRipple guard
  policy, zoom-aware snapshot tiling, cover-then-replace revive), and
  `CEF_INTEGRATION.md` section 2 (no CEF discard API; destroy loses history).
- **Decision:** keep live windowed browsers now. Prototype a freeze that
  snapshots (screenshot + scroll + URLs) before destroying and restores on
  activation; discard is the fallback when memory pressure is real. Measure
  background-tab CPU first (`host.was_hidden` is a documented no-op in windowed
  mode).
- **What would change it:** measurements showing hidden tabs are cheap (do
  nothing) or expensive (discard earlier).

## 11. Process model and sandbox

- **Current:** one renderer process group per site; `no_sandbox = 1`;
  `--disable-gpu`.
- **Evidence:** `CEF_INTEGRATION.md` sections 2 and 8. The cef-rs `sandbox`
  feature is disabled by our `default-features = false`, and CEF's sandbox
  needs the `bootstrap.exe` + client DLL layout.
- **Decision:** treat sandbox restoration and GPU restoration as security
  priorities, not optional polish. Do not enter real passwords while the
  sandbox is off (`CONTEXT.md`).
- **What would change it:** nothing; this is a correctness/security gap.

## Summary

The current foundation (CEF + cef-rs + windowed HWNDs + egui) is supported by
the evidence. The weakest choices are not the foundation but the missing
enforcement around it: unsandboxed rendering, decorative privacy toggles,
default-allow downloads, no persistent profile/context, and a shutdown path
that can skip CEF cleanup.
