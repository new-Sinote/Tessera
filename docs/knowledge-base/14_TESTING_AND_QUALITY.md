# 14 - Testing and Quality

**Status:** Quality strategy. Phase 2 (Pure Black edition) uses the verification gate below — 27 unit tests plus a scripted Windows launch, screenshot and interaction smoke test. Engine, benchmark, extension, security, accessibility and performance suites remain future work described here.
**Evidence basis:** [Performance research](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md), [Extension research](research/EXTENSION_COMPATIBILITY_RESEARCH.md), [Privacy research](research/PRIVACY_SECURITY_RESEARCH.md), [Servo research](research/SERVO_RESEARCH.md), repository `AGENTS.md`.

## Quality principles

1. **Evidence before claims.** No feature is "done" because it compiles. It is done when the relevant tests pass and the user-visible behavior was exercised on Windows.
2. **Never weaken tests to pass.** Fix the cause; add tests for every bug and changed behavior. **[AGENTS.md rule]**
3. **Test user harm, not just code paths.** Lost forms, broken logins, broken sites, leaked requests, and failed updates matter more than unit coverage percentages.
4. **Every requirement has an owner and an automated check where possible.**
5. **Tests run locally without network by default**; network-dependent suites are explicit and use controlled/local servers. No test data or crash info leaves the machine without consent.
6. **Honest reporting:** state what was run and what was not. Screenshots and logs are evidence, not substitutes for functional tests.

## Test pyramid and layers

| Layer | Scope | Tools / method | Cadence |
|---|---|---|---|
| **Unit tests** | Pure `tessera-core` logic: URL/omnibox parser, tab/space reducers, history stack, lifecycle policy/protection matrix, settings validation/migration, bookmarks ops, permission decisions, URL matching for blockers | `cargo test`; table-driven/invariant tests; no I/O or UI | Every change, CI gate |
| **Storage tests** | SQLite schema/migrations, WAL recovery, atomic settings writes, corruption fallback, import/export round trips | `cargo test` with temp dirs; fixtures; migration tests from each prior schema version | Every change touching storage |
| **Engine contract tests** | `BrowserEngine` behavior against a mock/recording backend + real Servo harness: navigation events, history, crash recovery, lifecycle commands, new-window/permission callbacks, input mapping | Trait-level test harness; Servo `servoshell`/`winit_minimal` derived integration tests; run real pages locally | Stage 4+, CI nightly/Windows runner |
| **UI/component tests** | egui widgets logic, palette neutrality and text contrast tests, density metrics, state-to-UI mapping, keyboard command dispatch; layout snapshots where practical | Rust tests on pure view-models/tokens; evaluate `egui_kittest` and screenshot/golden comparisons; visual screenshot audit; manual/scripted review at 100%/125%/150% DPI | Every UI change; pre-release |
| **Launch smoke test** | Actual Windows binary: starts, window visible, no panic in logs, core controls respond, closes cleanly (exit code 0) within timeout | Launch via PowerShell/Python; enumerate window; capture screenshot; close main window; inspect exit code and logs | Every build; Phase 2 evidence |
| **Performance benchmarks** | Private working set, commit, process count, system headroom, startup, tab switch latency, CPU, long sessions, lifecycle behavior | Protocol in [Performance research](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md) section 6; local server; raw results stored | Stage 1 spike, Stage 8, Stage 13, every release |
| **Web conformance** | WPT focus areas and full run; CSS grid/flexbox; DOM/shadow; streams; IndexedDB; CSP; WebCrypto; WebRTC/WebXR tracking | wpt.servo.org/wpt.fyi runs pinned by revision; compare like-for-like only | Monthly / per engine upgrade |
| **Real-site task matrix** | Top sites + critical tasks: sign-in, search, docs editing, email, maps, shopping checkout, video playback, video call, banking/2FA, file upload/download, printing | Scripted/manual test matrix per browser release; record pass/fail/notes, screenshots, console errors; accessibility and locale variants | Every alpha/beta; weekly during active engine work |
| **Extension conformance** | API/lifecycle contract tests, manifest edge cases, permission enforcement, DNR precedence, content-script worlds, crash/idle worker behavior, real-extension corpus | Dedicated test harness + first-party sample extensions; published matrix | Stage 9+, every release |
| **Security testing** | Threat-model abuse cases, permission bypass, CSP, extension sandbox escapes, URL/parser fuzzing, dependency audit/license check, secret handling, update signature/rollback, TLS/HTTPS-first behavior | `cargo audit`, `cargo deny`, fuzzing targets (`cargo fuzz`), manual review, external audit before security claims | Continuous + pre-release |
| **Accessibility testing** | Keyboard-only traversal, focus order/visibility, screen reader (Narrator/NVDA), high contrast, text scaling/DPI, reduced motion | Manual assistive-tech sessions + automated checks where possible | Stage 11 polish + release gate |
| **Recovery/resilience** | Crash injection in content/browser process, corrupt profile/session, disk full, offline updates, interrupted update, killed process mid-download | Fault-injection harness; manual tests | Stage 13 + release gate |

## Verification gate (mandatory after code changes)

From the crate/workspace root: **[AGENTS.md]**

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

- Fix **everything** reported. If a command cannot run, say so and why; never claim it passed.
- For the application prototype, add: release build succeeds, actual Windows launch smoke test passes, screenshot saved, clean exit verified.
- Formatting/lint rules: no `unsafe` without prior explanation/approval and a `// SAFETY:` comment; no `unwrap`/`expect` for runtime-fallible paths. **[AGENTS.md]**
- If a dependency or toolchain issue blocks a check, record the exact error and workaround; do not silence lints globally.

## Phase 2 prototype acceptance test (executed and recorded in the Development Report)

1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass.
2. `cargo build --release` produces an executable in `target/release/`; the final binary is copied to `docs/prototype/bin/tessera-browser.exe` with recorded size and SHA-256.
3. Launch the exe; after a short wait the process is alive, has a visible top-level window with expected title and 1440×920 layout, and shows no startup error or panic.
4. Screenshots (14 final PNGs under `docs/prototype/screenshots/`) pass the Pure Black visual audit in [DESIGN_DIRECTION.md](../prototype/DESIGN_DIRECTION.md): black canvas and one neutral ramp only; Geist typography; one monochrome Lucide family; merged title + tab bar with mosaic mark, tabs, new-tab button and window controls (no status badge); collapsible sidebar with Spaces, Library, quiet "Servo not attached" row and Local profile footer; toolbar with only sidebar toggle/back/forward/reload/omnibox; minimal date-led new-tab page; all six settings sections; compact density; 1040×680 minimum window; no blank primary screen.
5. Interaction checks (scripted pointer/keyboard automation on Windows, with screenshots/logs inspected): tab create/switch/close via button and `Ctrl+W`; Space switching with per-Space tab strips; sidebar collapse/expand; Library placeholder pages and their buttons; engine row, profile row, Settings/Extensions icon buttons; omnibox select-all/replace, Enter, Esc, Back/Forward/Reload, brand-to-home; pending URL and search pages and all three actions; Settings density, Reduce motion, memory-saver mode, locked protection toggle, pinned-tab toggle, four privacy toggles, Reset to defaults; persistence to `%APPDATA%\Tessera\settings.json` (schema 2) and across relaunch; window drag, minimize/restore, maximize/restore, double-click maximize, close button; `Ctrl+T/L/W/B/,/Tab/Shift+Tab`. See the Development Report for the verified list and known gaps (full Tab focus traversal, screen-reader labels, DPI variants).
6. Closing the main window terminates the process cleanly (exit code 0 within timeout); no orphan test processes remain.
7. Results, limitations, and known UI rough edges are documented honestly — including low-contrast `#484848` quiet text, a long-path overflow edge on About, and keyboard traversal limits.

## Release quality gates

### Internal prototype (Phase 2)

- Builds clean from documented steps; launches, renders, and exits cleanly on the development machine; secret/temp files not committed; honest report. No web engine is expected yet.

### Engine integration alpha (internal)

- Real websites render in tabs through Servo; back/forward/reload; crash recovery; no silent engine substitution.
- Storage (history/bookmarks/settings/session) works; data survives restart and crash.
- No P0 security defects in threat-model tests for the implemented scope.
- Baseline benchmark recorded with protocol and labelled self-comparison only.

### Public alpha/beta

- **Safety:** signed installer/updater works; update failure/rollback tested; crash recovery works; no default telemetry; endpoint list published; security policy/disclosure live.
- **Core tasks:** top-site matrix pass threshold agreed and met for the declared scope; known major breakages documented in release notes; unsupported features (e.g., WebRTC, DRM, certain extensions) clearly disclosed.
- **Data:** import/export; profile migration; uninstall; clear browsing data verified.
- **Performance:** protocol followed; regressions investigated; memory-saver protections prevent loss of audio/calls/uploads/forms/auth; long-session test passes.
- **Extensions:** capability matrix published; conformance suite passes for supported subset; no overclaiming.
- **Accessibility:** keyboard-only use and screen-reader smoke test pass for core chrome.
- **Legal:** licenses/notices (Servo MPL-2.0, GStreamer/LGPL, codec patents, adblock-rust MPL-2.0, fonts, icons), trademark search, privacy policy accurate.

### Stable release

- Sustained beta feedback addressed; security audit completed for claimed boundaries; reproducible builds or verified provenance; rollback-ready update; incident response and key rotation documented. No unresolved critical defects.

## Defect severity and triage

| Severity | Definition | Response |
|---|---|---|
| **S0** | Data loss, credential leak, exploitable remote code execution, update compromise | Stop releases; hotfix; advisory |
| **S1** | Crash on common sites, broken sign-in/checkout/calls, lost forms/uploads, failed security control, unrecoverable startup | Block release; fix before next build |
| **S2** | Feature broken with workaround, significant visual/accessibility defect, notable performance regression | Fix before stable; document in beta |
| **S3** | Minor UI/copy/edge-case defect | Backlog |

## Test data and privacy

- Never use real personal accounts/credentials in automated tests; use local test accounts, fixtures, and generated secrets.
- Crash/log artifacts stay local; any upload in future is opt-in with payload preview.
- Benchmarks publish hardware/build details but no user data.

## Open testing questions

- Which UI test tooling works best with eframe 0.38.1 (kittest vs image snapshots) and can it run headless in CI?
- What real-site task list and pass thresholds define "usable alpha"?
- How to fuzz Servo integration and our URL/parser/manifest code effectively within a small team's CI budget?
- Which third-party security audit scope is required before marketing sandbox claims?
- How to test Windows 10 vs 11, multiple DPIs, and accessibility tooling reliably?

Tracked in [Open Questions](16_OPEN_QUESTIONS.md).
