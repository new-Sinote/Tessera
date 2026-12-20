# G4 — CEF capability spikes (7 results)

**Date:** 2026-12-20 · **Task:** G4 (backlog §5) · **Method:** pinned
`cef 158.1.1` safe-binding audit (x86_64_pc_windows_msvc) + live checks
where a result channel exists. File refs are to that bindings file.

## 1. WebAuthn / passkey override — FAIL (no hook)

- `ImplBrowserProcessHandler` methods (L30139–30168): only
  `on_register_custom_preferences`, `on_context_initialized`,
  `on_before_child_process_launch`, `on_already_running_app_relaunch`,
  `on_schedule_message_pump_work`, `default_client`,
  `default_request_context_handler`. No authenticator hook.
- `Settings` (L915–949): no WebAuthn field. Zero `--` switch strings.
- Only traces: `COLOR_WEB_AUTHN_*` colour IDs (L58871–58896).
- **Verdict:** no CEF-level override point in the pinned bindings.
  Passkeys (F9/D-passkeys) stay **BLOCKED** on an upstream hook or a
  Chromium-level integration we are forbidden to build (D2/§2).

## 2. DomDistiller / reader mode — FAIL (absent)

- `distill*`: 0 hits. Only `READER_MODE_DEPRECATED` page-action enum
  (L53132). CEF exposes no reader-mode API.
- **Verdict:** reader mode (D) must be **our own** text extraction
  (JS DOM walk → egui page), not DomDistiller. Feasible, unscheduled.

## 3. PWA / app window — FAIL/PARTIAL (bits only)

- No manifest/install API; `manifest`: 0 hits.
- Present: permission/content-setting bits for web-app installation
  (L53578, L46578) and a `PWA_INSTALL` page-action icon (L53127).
- **Verdict:** install prompt plumbing exists at the permission layer,
  but there is no app-window API in the bindings. Sites-as-apps stay
  **BLOCKED** pending a feasibility design (windowed child + separate
  profile is possible in principle; not spiked live).

## 4. MV3 extensions — FAIL (no loading API)

- `LoadExtension` / `ExtensionHandler` / `_cef_extension*`: 0 hits.
  No Settings field, no BrowserHost method.
- **Verdict:** MV3 runtime is **BLOCKED** in this build. Extension
  stance stays: spike-first, no promise (matches KB doc 08 revised
  expectation; F23 disclosure applies).

## 5. DevTools window — PRESENT, resource pak missing (F18)

- `BrowserHost::show_dev_tools` (L13131–13137) exists and is already
  wired behind `TESSERA_DEVTOOLS=1` (show/close/query tasks).
- `devtools_resources.pak`: 0 hits; the pinned CEF distribution ships
  no such file (verified on disk earlier). `Settings.resources_dir_path`
  (L935) / `locales_dir_path` (L936) exist as plain fields.
- **Verdict:** API present, frontend assets missing → window renders
  blank/broken until a resources path is supplied. F18 owns the fix
  (locate/ship the pak or set `resources_dir_path`); live render proof
  still pending. Remote-debugging port 9222 does open (verified live:
  `DevTools listening on ws://127.0.0.1:9222/…`), but page targets are
  not exposed as `type=page` in `/json/list` in this build.

## 6. Spellcheck — PARTIAL (host APIs, no enablement switch)

- No `spellcheck_enabled`/`spellcheck_languages` in Settings or
  BrowserSettings. Present on BrowserHost:
  `replace_misspelling(word)` (L13162), `add_word_to_dictionary(word)`
  (L13164); context-menu params carry `misspelled_word`,
  `dictionary_suggestions`, `is_spell_check_enabled` (L17543+).
- **Verdict:** the chrome-side plumbing exists, but there is no
  bindings-level enable switch or dictionary path. F19 is **PARTIAL/
  BLOCKED** on finding the enablement mechanism (likely a Chromium
  pref/switch outside the safe bindings — must be verified, not assumed).

## 7. Accelerated OSR — FAIL as named; OSR itself PRESENT

- `accelerated_osr`: 0 hits. `WindowInfo.windowless_rendering_enabled`
  (L413), `shared_texture_enabled` (L414),
  `external_begin_frame_enabled` (L415) exist; `Settings` has only
  `windowless_rendering_enabled` (L923).
- `RenderHandler::on_paint` (L24128) and `on_accelerated_paint`
  (L24139, `AcceleratedPaintInfo.shared_texture_handle` L471) exist.
- **Verdict:** classic OSR is available; the `accelerated_osr` *setting*
  is not in this binding generation (shared-texture path is the
  equivalent). Per D1 we stay windowed; OSR remains thumbnail-only-if-
  measured. No live OSR spike run (would need a second render path).

## Summary for dependents

| Dependent | Status after G4 |
|---|---|
| Passkeys (D) | BLOCKED — no hook |
| Reader mode (D) | Own-JS implementation required |
| PWA apps (D) | BLOCKED pending design |
| MV3 extensions (D/F23) | BLOCKED — no loading API |
| DevTools (F18) | API ok, pak missing |
| Spellcheck (F19) | PARTIAL — host APIs, no enable switch |
| OSR thumbnails (D) | Classic OSR available; D1 says measured-first |
