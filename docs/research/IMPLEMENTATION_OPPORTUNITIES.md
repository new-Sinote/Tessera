# Implementation Opportunities

**Date:** 2026-12-18. Ranked by user-visible impact per unit of risk, grounded
in `REPOSITORY_AUDIT.md`, `CEF_INTEGRATION.md`, `CEF_PRIVACY_SECURITY.md` and
`SUBSYSTEM_INTEGRATION.md`. Effort: S (hours), M (days), L (weeks+). Every
item names the evidence file:line from the audit.

## P0 - correctness, honesty and safety

| # | Opportunity | Evidence | Why | Effort |
|---|---|---|---|---|
| 1 | **Wire the privacy toggles or relabel them "planned"** | `core/settings.rs:65-78`, `ui/content.rs:885-919`; nothing else reads them | Three switches promise protection they do not provide; the design system's honesty rule makes this blocking | S to relabel / L to wire |
| 2 | **Make the certificate warning honest** | `cef.rs:1149-1187`; `CEF_HANDLER_PROBES.md:254-266` | We say "blocked" but Chromium's interstitial still offers Proceed, which loads the page | S-M |
| 3 | **Download safety policy + Save-As** | `cef.rs:742-812` (`can_download` always 1, no dialog) | Any Chromium download auto-saves; executables need type gating, keep/discard, MOTW check | M |
| 4 | **Finite shutdown without `process::exit(0)`** | `cef.rs:2612-2619` | The 5 s fallback skips `cef::shutdown()` and cache/cookie flush | S-M |
| 5 | **Fix error-state visibility** | `cef.rs:2782-2789, 2922-2990`; `ui/content.rs` | egui error text can be hidden under the still-visible CEF child | S |
| 6 | **Unwedge tabs after a create/load error** | `cef.rs:2339, 2750` | `state.error` blocks both creation and retry, so one failure can permanently kill a tab | S |
| 7 | **Single-instance handling for the shared profile** | `cef.rs:65`; `cef_browser_process_handler.h:119` | CEF documents data corruption when two instances share `root_cache_path` | S-M |
| 8 | **Stop calling `was_hidden` on windowed browsers** | `cef.rs:2465`; `cef_browser.h:707` | Documented no-op; it misleads maintainers into thinking background tabs are throttled | S |

## P1 - core browser capability

| # | Opportunity | Evidence | Why | Effort |
|---|---|---|---|---|
| 9 | **SQLite profile DB** (`profile.db`) for history, bookmarks, downloads, permissions, session | `SUBSYSTEM_INTEGRATION.md` section 4; `REPOSITORY_AUDIT.md` 5b | Everything in the Library pages is a placeholder; one storage layer unblocks six features | L |
| 10 | **Per-profile / private request contexts** | `CEF_PRIVACY_SECURITY.md` section 1; `cef.rs:2370-2377` | Every tab currently shares the global cookie/cache context; no private browsing possible | L |
| 11 | **Persist permission decisions** | `CEF_PRIVACY_SECURITY.md` section 4; `cef.rs:963-1091` | Decisions are lost on restart; SQLite table is the recommended source of truth | M |
| 12 | **Sandbox + crash reporting + GPU path** | `CEF_INTEGRATION.md` section 8; `CEF_PRIVACY_SECURITY.md` section 7 | Renderers are unsandboxed and crashes are invisible; `--disable-gpu` ships to everyone | M-L |
| 13 | **Find, zoom, print, drag and `OnOpenURLFromTab`/`OnBeforeBrowse`** | `CEF_INTEGRATION.md` section 1 | Ctrl+F missing, ctrl/middle-click cannot open background tabs, no scheme allowlist | M |
| 14 | **Network ad/tracker blocking** | `SUBSYSTEM_INTEGRATION.md` section 1 | Toggle exists, enforcement does not; `OnBeforeResourceLoad` is the hook | M |
| 15 | **Downloads UI and manager** | `REPOSITORY_AUDIT.md` 4; `cef.rs:735-840` | Progress, cancel, library, open-folder; pairs with #3 | M |
| 16 | **Tab freeze/discard** | `OPEN_SOURCE_SOURCE_REVIEW.md` section 3; `OPEN_SOURCE_LIBRARIES.md` (Chrome semantics) | Background tabs keep running; there is no CEF discard API, so snapshot/restore is the design. **Deferred until the app is feature-complete (owner direction 2026-12-19): build freeze/discard as a feature, but no RAM/CPU benchmarking or performance claims until the full feature set exists — measuring an unfinished app proves nothing.** | L |
| 17 | **Session restore, split view, workspaces** | `OPEN_SOURCE_SOURCE_REVIEW.md` section 2 (Magnetite's split tree + JSON compat) | In-memory sessions are lost on exit; the persistence model is documented upstream | L |

## P2 - depth and leverage

| # | Opportunity | Evidence | Why | Effort |
|---|---|---|---|---|
| 18 | **CDP DevTools / E2E testing** | `SUBSYSTEM_INTEGRATION.md` section 2 | `remote_debugging_port` + chromiumoxide gives test automation with no handler changes; needs `devtools_resources.pak` | M |
| 19 | **OSR thumbnail pipeline** | `CEF_INTEGRATION.md` section 6 | Human-facing tab previews; evaluate `accelerated_osr` first | M-L |
| 20 | **Accelerated downloads (downloadcraft)** | `SUBSYSTEM_INTEGRATION.md` section 3 | Segmented/resumable large GETs; keep CEF for everything else | L |
| 21 | **Passkeys + Windows Credential Manager vault** | `OPEN_SOURCE_LIBRARIES.md`; `OPEN_SOURCE_SOURCE_REVIEW.md` (pending wave) | Credential storage is absent and Windows-native backends exist | L |
| 22 | **Packaging, signing, updater, crash upload** | `OPEN_SOURCE_LIBRARIES.md` | Only a portable exe exists; no installer or update path | L |

## P3 - evaluate, do not assume

| # | Opportunity | Evidence | Why | Effort |
|---|---|---|---|---|
| 23 | **Extension support** | `CEF_INTEGRATION.md` section 1 #9 | Current CEF headers expose no extension handler; the knowledge-base plan must be re-checked before promising anything | L / unknown |
| 24 | **Full accessibility tree** | `CEF_INTEGRATION.md` section 1 #8 | No render-process handler means screen readers get nothing; egui AccessKit gap also open | L |

## Biggest expected impact

1. **SQLite profile DB + request contexts** - turns placeholders into real
   history/bookmarks/downloads/permissions/private browsing and is a
   prerequisite for session restore.
2. **Sandbox + crash reporting** - the largest security and diagnosability gap.
3. **Honest privacy UI + adblock enforcement** - removes a trust problem and
   delivers a headline feature.
4. **Download safety** - prevents a real malware vector.
5. **Tab freeze/discard** - the main memory lever once measured.
