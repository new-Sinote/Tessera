# Task 8 Report — Import preview/confirm wiring (shell + shipped HTML)

**Status: DONE_WITH_CONCERNS.** Commit `11790f1` — `feat(welcome): import preview and confirm flow` (9 files, +1128/−28). Not pushed. Concern: the brief Step 5 live CEF check is **blocked by the owner's running Tessera instance** (details below); every automated layer is green.

## Implemented

### Bridge actions (`prototype/tessera-browser/src/core/welcome_action.rs`)
- New validated variants: `ImportPreviewRequest(browser_group)` (`import_preview_request?browser=<origin-group>`, `fresh` refused) and `ImportConfirm(categories)` (`import_confirm?categories=bookmarks,history,…`; empty list = deliberate no-op; unknown/duplicate/empty-entry refused). Same discipline as existing events (allowlist enums, ≤512-byte query cap, unknown-param refusal).
- 2 new parser tests (valid shapes incl. empty confirm; invalid group ids, display names, unknown/duplicate categories).

### Payload model (`prototype/tessera-browser/src/platform/browser_import.rs`)
- `import_preview_payload(preview) -> Value`: `{status:"preview", source, snapshot_at_ms, categories:[{id, state:"available"|"blocked"|"unavailable", count?, reason?, sample?}]}`. Blocked reasons verbatim from the model; unavailable carries **no** invented reason; bookmark sample capped at 5 (preview retains all rows for apply); history sample is the already-bounded ≤5 URLs.
- `import_report_payload(report)`: per-category `{applied, skipped, reason|null}`.
- `import_error_payload(message)`: `{status:"error", message}` — no categories, so a failure can never masquerade as a partial report.
- Placed in the browser crate (has `serde_json`; GPUI crate must not gain a dependency — shell serializes via `Value::to_string()`).
- 3 new tests: full Chromium preview payload (counts, samples, verbatim blocked reason, no count on blocked), sample cap + unavailable shape, report/error payloads.

### Engine push (`engine/cef/scheme.rs`, `engine/cef/tasks.rs`, `engine/cef.rs`, `engine/mod.rs`)
- `welcome_import_preview_script(payload_json)`: parses JSON, allowlists `status ∈ {preview, report, error}`, re-serializes before interpolation, 32 KiB cap — source-profile sample text (titles/URLs) can never break out of the script string. Mirrors the Task 5 favicon script discipline.
- `WelcomeScriptTask`: UI-thread task; executes only on the welcome browser's main frame while its URL is still the exact welcome document (same gating as the favicon callback).
- `Engine::push_welcome_import_payload(&str)` + `Engine::shell_waker()` facades.

### Shell (`prototype/tessera-gpui/src/shell/welcome.rs`, `shell/mod.rs`)
- `WelcomePreview` gains `import_preview` + `import_generation`; shell gains `welcome_import_rx` (mpsc receiver).
- `request_welcome_import_preview`: resolves the origin group to the detected `BrowserProfileSource` (none → error payload + toast, nothing built); retention cutoff from the **snapshot** settings; builds via `build_import_preview` on a named worker thread (`tessera-import-preview`) over temp snapshot copies — never the GPUI thread, never live files. Worker wakes the shell via the cloned engine `UiWaker`; results are polled on the main thread (`poll_welcome_import_results`, called at the head of `drain_welcome_actions`, i.e. on every `EngineWake`). Stale generations (newer request / reset / closed welcome) are discarded. Reset clears the built preview and bumps the generation.
- `confirm_welcome_import(categories) -> Result<ImportReport, String>`: no preview built → `Err("Import preview not built yet…")`; no profile store → `Err("Profile store unavailable — nothing was imported.")`; otherwise `apply_import` with exactly the ticked categories (blocked ticked categories still write nothing — `apply_import` reports the model reason). Synchronous on the shell thread like other profile writes; only the preview build is off-thread (ruling 3 covers the build).
- Ruling 1 (Err contract): apply `Err` → message `"Import failed — some items may already have been imported. Retrying is safe: …"` pushed as an error payload **and** toasted; no counts claimed; the built preview stays so the page Confirm button retries idempotently.
- Success: report payload pushed to the page + toast (`Imported 3 bookmarks, 2 history visits. Cookies skipped — <model reason>.`); "not selected" skips omitted from the toast.
- GPUI fallback overlay copy: "Import Preview — not implemented" replaced with accurate wizard copy.

### Shipped HTML (`prototype/tessera-browser/assets/welcome.html`)
- New step 3 "Preview what will copy" after the import ask (steps renumbered 3–7 → 4–8). No ticked categories on step 2 skips the preview step entirely; otherwise Continue sends `import_preview_request` with the checked browser-group value and shows the step in "Building preview…" state.
- `window.__tesseraImportPreview(data)` renders preview/report/error payloads. All host-supplied strings via `textContent` (sample titles/URLs are untrusted). Available categories render count + bounded sample (bookmark title/folder, history URLs) with a checkbox preselected from the step-2 ticks; blocked rows show the model reason with a disabled checkbox; unavailable rows say "Not available in this profile".
- Honest snapshot copy (ruling 2): "Counts are from a snapshot taken when the preview was built. History is read again when you confirm, so its count may change slightly." Step-2 copy no longer promises an "exact preview".
- Confirm sends `import_confirm` with the ticked preview-step categories; report renders applied/skipped/reason per category and swaps Confirm for Continue; error shows the message, keeps Confirm enabled for retry (hidden when no preview was built), and claims no counts. Skip-import and Continue both advance to the layout step. The Done summary shows the landed import result when a report arrived. Restart-preview clears the preview view/state.
- Scheme test anchor for the preset-step emit updated (`step === 4` → `step === 5`) plus 2 new shipped-page tests (callback + snapshot copy + no "exact preview" promise; script-builder validation).

## TDD evidence

- **RED 1 (bridge)**: parser tests added first → compile fail `no variant ImportConfirm` (5 errors), expected missing-feature failure.
- **RED 2 (payloads)**: 3 payload tests → `cannot find function import_preview_payload/import_report_payload/import_error_payload`.
- **RED 3 (script builder + HTML)**: scheme tests → unresolved `welcome_import_preview_script`; shipped-page test failed on the missing callback. After implementation: builder tests green; the shipped-page test stayed red until the HTML step landed, then green (`cargo test import` in tessera-browser: 29 passed).
- **RED 4 (shell)**: 4 GPUI tests → compile fail (no `import_preview` field / actions / methods). First GREEN run: 1/4 — 3 failed only on test-side `remove_dir_all` while the file-backed `ProfileStore` was still open (Windows lock, OS error 32); fixed by dropping `shell.profile` before cleanup (test hygiene, no production change). Final: 4/4.
- New tests: 2 (welcome_action) + 3 (browser_import payloads) + 2 (scheme script/page) + 4 (GPUI shell) = **11 new tests**.
  - `welcome_import_preview_then_confirm_applies_only_ticked`: real worker thread builds the preview from a fixture Chrome profile dir in temp (`build_import_preview` snapshot copies) → poll lands it → confirm bookmarks+cookies → file-backed `ProfileStore` has exactly the 2 bookmarks, unticked history wrote nothing, toast reports "2 bookmarks", direct confirm report carries the cookies blocked reason **verbatim from the preview model**, source `Bookmarks` bytes still contain the fixture (untouched).
  - `welcome_import_confirm_without_preview_is_noop_error`: toast "not built", store empty.
  - `welcome_import_confirm_without_profile_store_errors_without_counts`: toast "Profile store unavailable", and no toast claims an applied count.
  - `welcome_import_preview_without_detected_profile_errors`: undetected origin group → toast "no profile found", no preview stored.
- JS: extracted the page script and `node --check` → syntax OK.

## Verification gate (MSVC env + cleared proxies)

- `tessera-browser`: `cargo fmt --check` 0 · `cargo clippy --offline --all-targets -- -D warnings` 0 · `cargo test --offline` **282 passed, 0 failed** (275 prior + 7 new) · `cargo build --offline --release` 0.
- `tessera-gpui`: `cargo fmt --check` 0 · `cargo clippy --offline --all-targets -- -D warnings` 0 · `cargo test --offline` **120 passed, 0 failed** (116 prior + 4 new) · `cargo build --offline --release` 0 · sandbox `--lib` release build 0; bundle assembled to a temp `-OutDir` (default `target/bundled-release` copy is locked by the owner's running instance — `libcef.dll` in use).

## Live check (brief Step 5): BLOCKED by environment, attempted twice

Fixture and launch were real; the app never got past the single-instance gate:

- Fixture profile created under `%TEMP%\opencode\tessera-task8-live` (`LOCALAPPDATA=<root>\local`, `APPDATA=<root>\roaming`): fake Chrome `User Data\Default\Bookmarks` (3 bookmarks) + a genuine Chromium-schema `History` SQLite (2 rows, recent timestamps for the 30-day retention cutoff). SHA-256 before: Bookmarks `66152d59…8062`, History `2eb10a92…115d`; **after all attempts: byte-identical** (verified by re-hash — the app never reached any read/write).
- Attempt 1 (bundled exe, fresh temp bundle, `TESSERA_DEVTOOLS=1` for CDP :9222): process exited immediately; plain release exe captured the reason on stderr: `tessera-gpui: another instance is already running`. The owner's Tessera (PID 15064, window title "Tessera", started 16:01 today, plus 5 CEF helper processes) holds the session-wide named mutex `Local\Tessera.SingleInstance` (`platform/single_instance.rs` — deliberately profile-independent). CDP port stayed down; no welcome target ever appeared.
- Attempt 2 (session-0 scheduled task, separate `Local\` namespace): task created/ran (result 0) but produced no CDP listener and no process — a GPUI window cannot be created on the non-interactive session-0 desktop. Task deleted afterwards; nothing of the owner's was touched in either attempt (no process killed, no real profile accessed).
- A CDP Node driver for the full wizard flow (Start → browser → tick history → preview counts/blocked reason → Confirm → report → Finish → summary) was written and syntax-checked but could not be pointed at a live page.

**Substitute evidence for the flow**: the GPUI integration tests above exercise the identical code path in-process (bridge action → worker thread → `build_import_preview` on temp copies → main-thread poll → payload built → `apply_import` into a real file-backed `ProfileStore`), and the engine push mirrors the Task 5 favicon push that was live-proven there (UI-thread task, welcome-frame URL recheck). Residual risk is confined to the CEF `execute_java_script` delivery + page rendering under a real CEF instance, and to the worker-wake arriving via `EngineWake` in the live shell (the poll also runs on every action drain, so a missed wake degrades to "preview appears on next interaction" rather than loss).

## Rulings compliance

1. **Err contract**: confirm `Err` → honest toast + page error payload, explicit "some items may already have been imported. Retrying is safe", zero counts claimed, preview retained for retry. ✓
2. **History drift**: page copy says counts are snapshot-at-preview and history is re-read at confirm (may differ slightly); step-2 no longer says "exact preview". The model has no `visited_at_ms > snapshot_at_ms` filter available to the shell (apply re-snapshots with the preview cutoff only) — documented here and in the page copy. ✓
3. **Off-thread preview**: worker thread + temp snapshot copies only; confirm applies only ticked categories against the built preview; blocked reasons come verbatim from `ImportPreview`/`ImportReport` model strings (payload test pins the Chromium reason byte-for-byte), never page-invented. ✓
4. **Host-to-page push**: `window.__tesseraImportPreview(data)` only, payload parsed + status-allowlisted + re-serialized + size-capped engine-side, frame URL rechecked in the UI-thread task — same discipline as the favicon push. ✓

## Files changed (commit `11790f1`)

- Modify: `prototype/tessera-browser/src/core/welcome_action.rs` (2 actions + parser tests)
- Modify: `prototype/tessera-browser/src/platform/browser_import.rs` (payload builders + 3 tests)
- Modify: `prototype/tessera-browser/src/engine/cef/scheme.rs` (script builder, shipped-page tests, preset-step anchor)
- Modify: `prototype/tessera-browser/src/engine/cef/tasks.rs` (`WelcomeScriptTask`)
- Modify: `prototype/tessera-browser/src/engine/cef.rs` (`push_welcome_import_payload`, `shell_waker`)
- Modify: `prototype/tessera-browser/src/engine/mod.rs` (facades)
- Modify: `prototype/tessera-gpui/src/shell/welcome.rs` (request/poll/confirm + toast builder + fallback copy)
- Modify: `prototype/tessera-gpui/src/shell/mod.rs` (receiver field, drain poll, 4 tests + fixture helper)
- Modify: `prototype/tessera-browser/assets/welcome.html` (step 3 preview UI + renumber)

No `Cargo.toml`/`Cargo.lock` changes (no new crates); no new `unsafe`; no runtime `unwrap`/`expect` added; no tests weakened (one test anchor updated for the step renumber, assertions unchanged in strength). Unrelated dirty files (`shell/sidebar.rs`, `.opencode/`, `ren-ui-gpui/`, `docs/prototype/`, untracked research docs) untouched and uncommitted; temp fixture/bundle/task/CDP artifacts deleted.

## Self-review

- Diff re-read end-to-end: generation guards discard stale worker results; channel replacement per request makes superseded sends harmless; confirm with zero ticked categories returns an honest all-"not selected" report rather than erroring; error payloads carry no `categories` key (test-pinned); page renders all host data via `textContent`.
- Confirm applies synchronously on the GPUI thread (history re-snapshot copy + profile writes). This matches the shell's existing profile-write pattern and ruling 3 only mandates the preview build off-thread; worst case is a brief UI stall on a large History copy — noted as a follow-up candidate (move apply to the worker with the store handed over, or accept).
- `import_report_toast` includes full model reason strings (the Chromium app-bound reason is long); toasts stack newest-last and are capped, so this is verbose but honest.

## Concerns

1. **Live CEF flow unverified** (blocked above): when no owner instance holds the mutex, re-run the isolated live check — fixture + CDP driver approach is recorded under "Live check"; the driver script itself was deleted with temp cleanup and would need rewriting (~30 lines, shape recorded in this report).
2. **History drift** (ruling 2): rows added between preview and confirm import against the preview cutoff; counts on the preview step are snapshot-at-preview only. No code fix available without a model change (`snapshot_at_ms` filter does not exist on the apply path).
3. **GPUI-thread confirm IO**: synchronous history re-snapshot at confirm; acceptable for v1, revisit if profiles are large.
4. Unverified human/hardware gates unchanged: 150% DPI, IME in welcome fields, Narrator/NVDA, Windows Hello (passwords remain blocked upstream regardless).

---

# Fix round 1 (review: Needs fixes — 2 Important findings)

Commit: `fix(welcome): clear stale import preview and strengthen evidence` (this round). Not pushed.

## Finding 1 — stale preview survives a new request: FIXED

- `request_welcome_import_preview` now clears `import_preview` together with the generation bump, so a failed/pending rebuild can never leave a stale preview confirmable. A current-generation poll `Err` also clears `import_preview`. Retention after a confirm `Err` is preserved (that path does not go through request/poll-error clearing), keeping idempotent retry intact.
- Regression test `welcome_import_failed_rebuild_clears_stale_preview`: build preview A (fixture Chrome profile) → request undetected `vivaldi` (fails) → assert stored preview is `None` → confirm errors "not built" and the profile store stays empty. **RED first**: failed at "failed rebuild clears the stale preview" (stale A retained). **GREEN** after the fix.
- Source-untouched assertion strengthened in `welcome_import_preview_then_confirm_applies_only_ticked`: full `Bookmarks` bytes captured before the preview and compared byte-for-byte after confirm (was a substring check).

## Finding 2 — live check incomplete: re-attempted, then DOM-harness substitute

- Re-check first: **no Tessera process was running** (mutex free), so the isolated live check was re-attempted per instructions: fresh sandbox bundle (temp `-OutDir`), fixture Chrome profile (Bookmarks + genuine Chromium `History` SQLite) under an isolated temp `LOCALAPPDATA`/`APPDATA`, `TESSERA_DEVTOOLS=1` CDP. The instance launched alive (window "Tessera", :9222 listener owned by our PID), but `/json/list` showed only a foreign target (`http://127.0.0.1:8765/test-page-stage1b.html`, chrome-error) — a concurrent external harness attached to this instance's CDP and created targets; the `tessera://welcome` target never appeared in a 30 s poll and no `SCHEME_PROBE` lines were emitted. Our instance was then closed cleanly (`CloseMainWindow`, exited; no processes left, owner never disturbed — there was no owner instance during this attempt). Fixture SHA-256 before/after: Bookmarks `66152d59…8062`, History `e086b91d…7a40` — **both unchanged**.
- Substitute evidence (prescribed): the extracted shipped page script was executed in Node against a minimal hand-written DOM stub (element tree, classList, textContent-only rendering, restricted `innerHTML` template parsing, selector matching for the script's actual queries, click/change dispatch with bubbling, fetch capture). **33/33 assertions PASS**, including: step flow 0→1→2→3; `import_preview_request?browser=chromeedge` fetched; Confirm disabled while building; preview payload renders counts + "from preview snapshot" label + bookmark sample + verbatim blocked reason, with bookmarks/history enabled+checked and cookies/passwords disabled; unticking history → `import_confirm?categories=bookmarks`; Confirm disabled while importing; error payload shows the retry-safe message and re-enables Confirm with Continue still hidden; report payload renders applied/reason rows, hides Confirm, shows Continue; Continue → layout → essentials → `complete` fetched → Done summary shows "3 Bookmarks imported"; Restart-preview clears the preview list; build-error payload hides Confirm and offers Continue. (Harness lived in temp and was deleted after the run, per hygiene; method + assertions recorded here.)
- **CEF-delivery gap remains explicitly open and is carried into Task 9**: the `execute_java_script` push (`WelcomeScriptTask`), the worker-wake via `EngineWake` in a live shell, and real-Chromium rendering of the preview step are still unproven live. The DOM harness proves page-side state transitions; the in-process GPUI tests prove shell→worker→apply. Task 9 (or the next live window with no concurrent CDP user) must run the isolated CDP wizard drive end-to-end.

## Minors

- **Oversize payload truncation**: `import_preview_payload` now truncates sample title/url/folder and history sample URLs to 256 chars (`truncate_sample_text`, char-boundary safe; display-only — apply uses retained preview rows). Test `preview_payload_truncates_oversize_sample_text` (RED first: 160,391-byte payload → GREEN: < 32 KiB, fields ≤256 chars).
- **Misplaced doc comment**: favicon doc moved to `fetch_welcome_favicon` in `engine/cef.rs`; `shell_waker` doc corrected (returns `UiWaker`, never fails; dropped the stale "`None` only before…" wording).
- **Confirm-on-UI-thread stall**: explicitly **accepted** for this round (documented, not restructured): confirm re-snapshots history and writes synchronously on the GPUI thread; worst case is a brief stall on a large History copy. Revisit only with a measured need.

## Verification (MSVC env + cleared proxies)

- Focused while iterating: `welcome_import` GPUI tests 5/5 (incl. new regression), browser `payload` tests 5/5 (incl. truncation).
- Full gate before commit: `tessera-browser` — fmt 0, clippy `-D warnings` 0, **283 passed** (282 + truncation test), release build 0. `tessera-gpui` — fmt 0, clippy `-D warnings` 0, **121 passed** (120 + stale-preview regression), release build 0.
- Diff is exactly the 4 Task 8 code files + this report; unrelated dirty files (ren-ui-gpui, `shell/sidebar.rs`, `.opencode/`, `docs/prototype/*`) untouched/uncommitted. Temp fixture/bundle/harness/driver artifacts deleted; no Tessera processes left running.
