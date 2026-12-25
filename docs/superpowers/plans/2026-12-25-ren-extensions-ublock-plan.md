# Ren Extension Host on CEF + Bundled uBO Lite Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port Ren's WebExtension stack (core/bridge/host) onto CEF, bundle uBlock Origin Lite unpacked, open its popup from the sidebar shield icon, then remove the built-in blocker.

**Architecture:** Copy Ren's three engine-agnostic crates into a new `tessera-extensions` crate (edition 2024 — Ren's code uses let-chains; `tessera-browser` stays edition 2021 and re-exports it as `crate::extensions`); implement the host's `BrowserOps` trait over CEF (`tessera-extension://` scheme, hidden background browsers, renderer-injected content scripts, DNR in the resource-request handler, popup as anchored CEF child). Execution method chosen by owner rule (AGENTS.md autonomous, Native inline) — recorded here since no subagent dispatch was requested.

**Tech Stack:** Rust 2021 (`tessera-browser`, `tessera-gpui`) + Rust 2024 (`tessera-extensions` only), CEF `=158.1.1` pinned bindings, GPUI shell, Ren `ren-ext-core`/`ren-ext-bridge`/`ren-ext-host` (MPL-2.0) as source.

**Spec:** `docs/superpowers/specs/2026-12-25-ren-extensions-ublock-design.md`

## Global Constraints

- MPL-2.0 headers preserved on every ported file; Ren `LICENSE` text copied to `prototype/tessera-extensions/LICENSE`; `NOTICE` entry added. Tessera-original glue stays Apache-2.0. Edition 2024 only inside `tessera-extensions`.
- No new network endpoints: uBO Lite is bundled unpacked and installed offline; `core/network.rs` inventory unchanged.
- Full uBO (MV2/blocking webRequest) is out of scope; only uBO Lite (MV3/DNR) must work.
- CEF invariants: `preflight()` first in every process; UI-thread affinity via posted tasks + `UiWaker`; child windows `SW_SHOWNOACTIVATE`/`SW_HIDE` only; flush DB/session before shutdown wait; GPUI teardown before `cef::shutdown()`.
- No runtime `unwrap`/`expect` outside tests; any new `unsafe` only in `engine/cef/*` with `// SAFETY:`; GPUI crate stays `#![deny(unsafe_code)]`.
- Owner's unstaged New Tab reorder in `prototype/tessera-gpui/src/shell/sidebar.rs` must be preserved — check `git diff` there before every sidebar edit; never stage it accidentally.
- Verification gate per slice (MSVC vcvars env, proxy vars cleared): `cargo fmt --check`, `cargo clippy --offline --all-targets -- -D warnings`, `cargo test --offline` in the touched crate; engine slices also release-build + isolated temp-profile live check with clean close.
- Built-in blocker removal (Task 9) happens only after Task 5/6 live-proofs show uBO Lite blocking and cosmetics working.

## Review Focus

- **Hostile extension package** (zip-slip paths, symlinks, >512MB, CRX v2/v3 lies, nested manifests): install must reject/confine, never write outside the extension dir — Ren limits in Task 1 tests, re-verified after adaptation.
- **Untrusted page calling the bridge:** content-script shim tokens are per-extension/per-session; a page forging calls or a slow storage answer must not hang the CEF UI thread or cross extensions — Task 3 token checks + Task 4 spike live check.
- **Popup focus theft/stranding:** Esc or click-outside must close the popup, restore the tab child, and return focus to the shell (`focus_shell()`); a stuck hidden tab is a failure — Task 7 tests + live check.
- **CEF resource-type ≠ Chrome resource-type:** DNR rules keyed on the wrong type silently break (or over-block); pin the mapping with a table test like `adblock_request_type_maps_cef_resource_types` — Task 5.
- **Removal regression:** after built-in cosmetics are deleted, a page must still get uBOLite cosmetic rules (document-start injection) — Task 6 live screenshot before Task 9 deletes anything.

---

### Task 1: Port `ren-ext-core` (manifest, installer, patterns, i18n, DNR)

**Files:**
- Create: `prototype/tessera-browser/src/extensions/mod.rs` (module decls + `pub mod core; pub mod bridge; pub mod host;`)
- Create: `prototype/tessera-browser/src/extensions/core/{manifest,install,patterns,i18n,dnr}.rs` (from Ren `crates/ren-ext-core/src/`, MPL headers intact)
- Create: `prototype/tessera-browser/src/extensions/LICENSE` (Ren top-level LICENSE verbatim)
- Modify: `prototype/tessera-browser/Cargo.toml` (deps: `regex = "1"`, `log = "0.4"`, `base64 = "0.22"`→ lock-resolvable, `zip = { version = "2", default-features = false, features = ["deflate"] }`)
- Modify: `prototype/tessera-browser/src/lib.rs` (`pub mod extensions;`)

**Interfaces:**
- Consumes: Ren source at `C:\Users\Me\Downloads\Ren-Browser-main\crates\ren-ext-core`.
- Produces: `parse_manifest(&str) -> Result<Manifest, ManifestError>` (MV2/MV3, `gecko_id`, `raw` retained); `install_from_path(&Path, &Path) -> Result<Installed, InstallError>`; `install_from_bytes(&[u8], &str, &Path)`; `load_installed(&Path) -> Vec<Result<Installed,(PathBuf,InstallError)>>`; `extension_host(&str) -> String`; `resolve_extension_file(&Path, &str) -> Option<PathBuf>`; DNR engine types from Ren `dnr.rs` (ruleset compile + `evaluate`).

- [ ] **Step 1: Write the failing test** — in `extensions/core/mod.rs` tests: install a crafted zip in memory containing `../evil.txt` and a symlink entry; assert `install_from_bytes` returns `Err(InstallError::Invalid(_))` and nothing exists outside the target dir. Plus: `parse_manifest` on an MV2 Firefox manifest (`browser_specific_settings.gecko.id`) yields that `gecko_id`.
- [ ] **Step 2: Run it, verify fail** (`cargo test --offline extension_install_rejects` → compile error, module missing).
- [ ] **Step 3: Copy Ren files**, adjust to edition 2021 (no 2024-only syntax expected), fix imports (`crate::extensions::core::…`), resolve deps (one online `cargo fetch` for `zip 2.x` if the cache lacks it; record versions).
- [ ] **Step 4: Run crate tests** — ported Ren unit tests (dnr/manifest/install inline tests) + Step 1 tests pass; full browser suite green.
- [ ] **Step 5: Commit** `feat(extensions): port ren-ext-core (manifest, installer, DNR) as MPL module`.

### Task 2: Port `ren-ext-bridge` (JS shim generation)

**Files:**
- Create: `prototype/tessera-browser/src/extensions/bridge.rs` (from Ren `crates/ren-ext-bridge/src/lib.rs`)
- Create: `prototype/tessera-browser/src/extensions/PROTOCOL.md` (Ren's, copied for reference)

**Interfaces:**
- Consumes: Task 1 `Manifest`, `ContentScript` types.
- Produces: `ExtensionConfig`, `content_script_bundle(&ExtensionConfig, &[ContentScriptSource]) -> String`, `page_shim(&ExtensionConfig, PageContext) -> String`, `background_page_html(&BackgroundSpec) -> String`, `inject_shim(&str) -> String`, `dispatch_script(token, &Value) -> String`, `execute_script_code(...)`. Scheme base becomes `tessera-extension://<host>/`; `browserInfo.name` = "Tessera".

- [ ] **Step 1: Failing test** — `page_shim` output contains `tessera-extension://` base and both `chrome` and `browser` bindings; `content_script_bundle` wraps extension code with shim params and never assigns `window.chrome`.
- [ ] **Step 2: Run, verify fail.**
- [ ] **Step 3: Copy + adapt** (config literal keys unchanged except base/browserInfo; keep token/iid logic verbatim).
- [ ] **Step 4: Tests pass.**
- [ ] **Step 5: Commit** `feat(extensions): port ren-ext-bridge JS shim generation`.

### Task 3: Port `ren-ext-host` (API host state machine)

**Files:**
- Create: `prototype/tessera-browser/src/extensions/host/{mod,api,routing,rules,resources,ui}.rs` (from Ren `crates/ren-ext-host/src/`)
- Test: ported Ren `tests.rs` adapted to a mock `BrowserOps` in-file.

**Interfaces:**
- Consumes: Tasks 1–2.
- Produces: `trait BrowserOps` (Ren's, verbatim signatures: `tabs/create_tab/update_tab/remove_tab/reload_tab/duplicate_tab/evaluate/start_background/stop_background/open_popup/close_popup/notify/ui_changed/content_scripts_changed/rules_changed`); `Host::new(extensions_dir, storage_dir, locale, version)`, `Host::resources()`, `startup(&mut dyn BrowserOps)`, `install`, `set_enabled`, `uninstall`, `extensions()`, `action_buttons(tab_id)`, `action_clicked`, `user_script(key)`, `handle_prompt` (name kept from Ren; CEF transport may rename the entry at the glue layer, host API unchanged), `evaluate_request(&RequestInfo) -> Outcome`, `record_match`, `options_url`, `tick`, `shutdown`.

- [ ] **Step 1: Failing tests** — port Ren `tests.rs` first (storage roundtrip, messaging smoke, DNR dynamic rule block decision, token-mismatch prompt rejected).
- [ ] **Step 2: Run, verify fail.**
- [ ] **Step 3: Copy + adapt** (`url` scheme strings `ren-extension`→`tessera-extension` where host-owned; keep `ExtKey`/`ViewId` semantics).
- [ ] **Step 4: Tests pass** (host suite + browser suite).
- [ ] **Step 5: Commit** `feat(extensions): port ren-ext-host behind BrowserOps`.

### Task 4: CEF transport spike (decision gate)

**Files:**
- Modify (behind `TESSERA_EXT_SPIKE=1` env gate, removable): `prototype/tessera-browser/src/engine/cef/init.rs` (register render-process handler when gated), new `engine/cef/renderer.rs` + `engine/cef/jsdialog.rs` as needed.

**Interfaces:**
- Consumes: Task 3 `Host` with a stub `BrowserOps` whose `evaluate` answers `storage.local` via the transport under test.
- Produces: recorded decision — (a) `CefJSDialogHandler::OnJSDialog` prompt interception answered synchronously by host, or (b) V8 native fn + `CefProcessMessage` both ways. Decision + evidence-size note appended to `OVERNIGHT_LOG.md` and this plan's Task 5/6 steps updated to the winner.
- **DECISION (2026-12-25): (a) wins.** Live proof: local HTTP page `prompt()` roundtripped synchronously (`SPIKE-REPLY:{"ok":"SPIKE-OK"}`), UI responsive, clean close. Tasks 5–6 answer bridge prompts in `on_jsdialog` via `Host::handle_prompt`; Task 5 removes the canned spike reply.

- [ ] **Step 1: Failing check** — local test page whose content script calls `chrome.storage.local.set` then `get`; assert value round-trips (live, isolated profile). Baseline today: no answer (shim absent) → fail.
- [ ] **Step 2: Implement (a)**; live-check with 5s UI-thread watchdog (window title/fps probe): if the UI thread stalls >2s or renderer hangs on prompt, abandon (a).
- [ ] **Step 3: Implement (b) if needed**; same live check.
- [ ] **Step 4: Keep only the winning transport**, remove the loser + spike gate; run browser gate.
- [ ] **Step 5: Commit** `spike(extensions): prove CEF bridge transport (<chosen>)` incl. decision note.

### Task 5: CEF glue A — scheme, BrowserOps, DNR, bundled uBO Lite install

**Files:**
- Create: `prototype/tessera-browser/src/engine/cef/extensions.rs` (`BrowserOps` impl over CEF/session seam; scheme factory following `scheme.rs` pattern)
- Create: `assets/extensions/ublock-origin-lite/` (pinned unpacked Firefox-build uBOLite) + `assets/extensions/README.md` (version, SHA-256 of source `.xpi`, upstream URL, GPL-3.0 note)
- Modify: `scripts/bundle-sandbox.ps1` (copy `extensions/ublock-origin-lite/` beside exe)
- Modify: `engine/cef/handlers.rs` (register `tessera-extension` scheme in every process; remove `--disable-extensions` switch only when Task 9 lands — here just note it), `engine/cef/request.rs` (DNR evaluation in `on_before_resource_load` when host present; built-in adblock still active behind it), `engine/cef_state.rs` (hold `Option<Host>` + `Arc<Resources>`; first-run install marker in profile `extensions/`), `core/network.rs` (no new endpoints — assert unchanged), `NOTICE`
- Test: `cef_resource_type_maps_to_dnr_type` table test beside existing `adblock_request_type` test.

**Interfaces:**
- Consumes: Tasks 1–4 winners.
- Produces: `ExtensionHost` handle in `CefState`; engine methods used by shell: `open_extension_popup(key)`, `extension_action(url)`, blocked-count now from `Host::record_match`.

- [ ] **Step 1: Failing tests** — resource-type mapping table; scheme factory refuses non-web-accessible files (Ren `Resources` rules).
- [ ] **Step 2: Run, verify fail.**
- [ ] **Step 3: Fetch pinned uBOLite** (gorhill/uBOLite latest release `uBOLite.firefox.xpi` at implementation time), record SHA-256, unpack to `assets/extensions/ublock-origin-lite/`, verify its `manifest.json` parses with Task 1 parser (MV3).
- [ ] **Step 4: Implement glue** (scheme registration in `on_register_custom_schemes` for every process; factory in `on_context_initialized`; `BrowserOps::{start_background}` creates hidden browser; DNR eval order: host rules first, built-in second while both exist).
- [ ] **Step 5: Live check** — isolated profile: uBOLite auto-installed, test page ad/tracker requests blocked by DNR (count > 0 via engine seam), clean close, no leftover processes.
- [ ] **Step 6: Commit** `feat(extensions): CEF scheme + BrowserOps + DNR, bundled uBO Lite`.

### Task 6: Content scripts + background messaging

**Files:**
- Create: `prototype/tessera-browser/src/engine/cef/renderer.rs` (render-process handler: `on_context_created` injects matching bundles; receives config from browser process per Task 4 decision)
- Modify: `engine/cef/handlers.rs` (`get_render_process_handler`), `engine/cef/extensions.rs` (push configs on install/enable/content_scripts_changed)

**Interfaces:**
- Consumes: Task 2 `content_script_bundle`, Task 3 `user_script(key)`, Task 5 scheme.
- Produces: document-start injection of enabled extensions' content scripts per manifest matches/run_at/frames; background pages receive/send `runtime` messages.

- [ ] **Step 1: Failing live check** — test page where uBOLite cosmetic rules should hide a known element; baseline screenshot shows it visible.
- [ ] **Step 2: Implement renderer injection.**
- [ ] **Step 3: Live check** — cosmetic hide visible; content-script `chrome.storage` roundtrip works on a real site; no UI-thread stall.
- [ ] **Step 4: Browser gate.**
- [ ] **Step 5: Commit** `feat(extensions): content-script injection + background messaging on CEF`.

### Task 7: Shield popup (GPUI)

**Files:**
- Modify: `prototype/tessera-gpui/src/shell/sidebar.rs` (shield button at "origin-shield": replace toast with engine `open_extension_popup` for uBOLite; **preserve owner's unstaged New Tab reorder hunks**)
- Create: `prototype/tessera-gpui/src/shell/ext_popup.rs` (GPUI-side popup state: anchored rect, Esc/outside-click close routing via existing overlay rules; CEF child shown/hidden by engine seam)
- Modify: `prototype/tessera-gpui/src/shell/mod.rs` (popup request handling, `focus_shell()` on close)

**Interfaces:**
- Consumes: Task 5 `open_extension_popup(key)`; uBOLite `ExtKey` resolved by manifest id `uBlock0@raymondhill.net` (Ren PROTOCOL example) or by action-button lookup.
- Produces: clicking shield opens uBOLite popup anchored under the button; Esc/click-outside closes and restores tab focus.

- [ ] **Step 1: Failing test** — shell unit test: shield action requests popup for the uBOLite key (mock seam records request), not a toast.
- [ ] **Step 2: Run, verify fail.**
- [ ] **Step 3: Implement** (engine popup child create/show/hide in `engine/cef/popup.rs` pattern; hide tab child while open per occlusion rule).
- [ ] **Step 4: GPUI gate** (fmt/clippy/test) + live isolated check: popup visible, toggles uBOLite per-site state, Esc restores page.
- [ ] **Step 5: Commit** `feat(shell): shield icon opens uBO Lite popup` (sidebar.rs staged by hunk if owner reorder still unstaged).

### Task 8: Extensions settings panel + honesty copy

**Files:**
- Modify: `prototype/tessera-gpui/src/shell/pages.rs` (Settings → Extensions: real list from host summaries — name/version/enabled/icon/rule_count, enable toggle, remove, install from file/folder buttons; delete "Not implemented" copy at line ~484)
- Modify: `prototype/tessera-gpui/src/shell/pages.rs` engine page line (~1451): replace "extensions: blocked by pinned CEF 158" with extension-host status; `CONTEXT.md` known-limits update.

**Interfaces:**
- Consumes: Task 3 `Host::extensions()` summaries via engine seam.
- Produces: panel actions wired to `set_enabled`/`uninstall`/`install`; drag-drop install only if trivial via existing drop path, else deferred note in `problems.md`.

- [ ] **Step 1: Failing test** — panel model test: summaries map to rows with honest enabled state; unimplemented badges gone.
- [ ] **Step 2: Run, verify fail.**
- [ ] **Step 3: Implement panel + copy.**
- [ ] **Step 4: GPUI gate + live check** (disable uBOLite from panel → blocking stops, UI says so).
- [ ] **Step 5: Commit** `feat(settings): real Extensions panel over extension host`.

### Task 9: Remove built-in blocker

**Files:**
- Modify: `prototype/tessera-browser/Cargo.toml` (drop `adblock` dep), `engine/cef_state.rs` (drop `AdblockRegistry`), `engine/cef/init.rs` (drop `ensure_loaded`), `engine/cef/request.rs` (built-in cancel path deleted; DNR only), `engine/cef/handlers.rs` (cosmetic injection block + `--disable-extensions` switch/comment; loader switches kept), `engine/cef/network.rs` (cosmetic helpers deleted), `engine/mod.rs` (`adblock_enabled/set_adblock_enabled` replaced by extension-host status; blocked count from DNR)
- Modify: `prototype/tessera-gpui/src/shell/pages.rs` (`shields_panel`: remove ads/cosmetic layers + copy "Blocking: uBlock Origin Lite"), `prototype/tessera-browser/src/core/shields.rs` (remove `allow_ads_trackers`/`allow_cosmetic_filters` fields + mask bits; migration: old stored masks read tolerantly)
- Modify: `CONTEXT.md`, `problems.md`, `docs/knowledge-base/MISTAKES.md` (CEF-has-no-extension-APIs trap + transport decision), `OVERNIGHT_LOG.md`

**Interfaces:**
- Consumes: Tasks 5–8 live-proofs.
- Produces: single blocking path (uBOLite DNR + its content scripts).

- [ ] **Step 1: Failing tests** — shields mask roundtrip without ads/cosmetic bits; engine status reports uBO Lite as blocker.
- [ ] **Step 2: Run, verify fail.**
- [ ] **Step 3: Delete** built-in paths listed above; grep proves no `adblock` references remain outside history docs.
- [ ] **Step 4: Both gates full** (browser + GPUI fmt/clippy/test, release build) + live checks: blocking, cosmetics, popup, panel disable/enable, clean close no leftovers.
- [ ] **Step 5: Commit** `refactor(engine): remove built-in adblock; uBO Lite is the blocker` + docs commit.
