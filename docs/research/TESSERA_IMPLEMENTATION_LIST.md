# Tessera — Implementation List (GPUI Final, De-duplicated)

**Date:** 2026-12-21 · **Synced with:** `ULTIMATE_TESSERA_f8b52543.md`
**Shell decision (final):** **GPUI Kit** (`prototype/tessera-gpui/`) is the
only shell — the egui shell was deleted at `f9f9c57` and every §9.4 surface
was re-implemented on GPUI first. **Visual system:** Tarn Solid tokens
(dark/light + 10% Space tint) + Zen/Arc IA, Acrylic (`Blurred`) default
backdrop. **Engine:** CEF 158.1.1 only. **Platform:** Windows first
(macOS/Linux later, mobile out of scope).

**North star (owner, 2026-12-21):**
1. **Pleasant UX** — Zen & Arc (sidebar-first Spaces, Essentials, Glance, splits, command bar).
2. **Privacy** — Brave, Helium & Tor-inspired local principles *(no telemetry, closed network inventory, deterministic reduction; honest note: no bundled Tor onion routing/ISP anonymity)*.
3. **Very low RAM & fast startup** — *measured-not-claimed* (discarded restore, lazy Spaces, idle Memory Saver, strict off-means-dead lifecycle, shell-first paint).
4. **Stability** — MISTAKES 30–41 engine contracts, single modal owner, safe SQLite WAL migrations, Job-object cleanup, pre-wait flush, regression tests.
5. **Everything discoverable, zero bloat** — First-run **Browser-Origin Picker** (or preset) + **Feature Registry** ("off = zero UI, zero init, zero timers/handlers") + **Settings Feature Catalog** + **Command Bar discovery**.

**Status tags:** `[done]` shipped & tested · `[partial]` ships with gap ·
`[todo]` planned · `[blocked]` upstream/CEF/human/hardware gated.
**Sources:** `ULTIMATE_TESSERA`, `docs/QA.md`, `docs/research/G4_SPIKES.md`,
`docs/research/GPUI_UI_REPLICATION.md`, `THORIUM_RESEARCH.md`,
`ARDIA_RESEARCH.md`, `CRABROWSER_RESEARCH.md`, `browser_feature_checklist_v2.txt`,
review bundle, and repo research (`docs/research/*`, `docs/knowledge-base/*`).
**Doc note:** `PRIVACY.md`, `SECURITY.md`, `docs/QA.md`, `docs/RELEASE.md`,
`docs/PERFORMANCE.md`, and `docs/WINDOWS.md` exist and are cited directly by
`ULTIMATE_TESSERA`.

> **Repo sync note (added on install, 2026-12-21).** This file replaces the
> 2026-12-20 revision and was installed from the owner-supplied export
> (`TESSERA_IMPLEMENTATION_LIST_53824376.md`). Verified against code at
> `agent/overnight-2026-12-20` after the GPUI cutover commit `f9f9c57`:
>
> - **G-05 is done, not `[todo]`** — the egui §9.4 surfaces were re-implemented
>   in GPUI before retirement; `tessera-browser/src/` now holds only
>   `core/`, `engine/`, `platform/`.
> - **G-06 is done, not `[todo]`** — `app.rs`, `gl_context.rs`, `theme.rs`, and
>   `ui/` are deleted; `egui`/`winit`/`glow`/`glutin` deps removed; shared
>   crates split out as above.
> - **G-03 is partially done** — `scripts/bundle-sandbox.ps1` takes
>   `-SourceRoot/-DllName/-ExeName` and the GPUI bundle was live-verified;
>   its defaults still point at `tessera_browser.*`.
> - **G-02 still open** — `prototype/tessera-gpui/src/shell.rs` is 6,082
>   lines today (not 2,929); split by surface before the next parity slice.
> - **Counts:** `tessera-browser/src` 140 `#[test]`, `tessera-gpui/src` 53;
>   `SCHEMA_VERSION = 8` confirmed (2026-12-21). Rerun gates, do not cite these numbers.
> - Item numbering here is 1–75 plus `G-01..G-08`; older docs that say
>   "95-item merged backlog" refer to the previous numbering.
> - **#4 is done in core, not `[todo]`** — `core/mod.rs` already has an
>   immutable `Space.id: u64` (F1), id-keyed isolation
>   (`space_isolation_key` → `id:<n>`), `rename_space`, and the passing test
>   `space_ids_survive_round_trip_and_rename_keeps_key`. What is still
>   missing is the GPUI create/rename/delete Space UI, not the data model.

---

## P0 — GPUI Final Shell Parity & Retirement

- **G-01 `[partial]` Forward / session-URL sync** — diagnose, per-frame sync parity, regression test, live `submit → Back → Forward → Back`.
- **G-02 `[done]` Split `prototype/tessera-gpui/src/shell.rs`** — done at `9439a54`: `src/shell/mod.rs` (3,971 lines: state/actions/helpers/prompt queue/Render/tests) + `sidebar.rs` (685) + `toolbar.rs` (57, shared chrome button) + `pages.rs` (1,155) + `dialogs.rs` (156) + `find.rs` (90) + `toasts.rs` (63); byte-audited zero-behaviour move, 53/53 tests green.
- **G-03 `[done]` GPUI sandbox bundling** — `RunWinMain` entry + `bundle-sandbox.ps1` parity: defaults flipped to `tessera_gpui.dll`/`.exe` at `0badbe1` (`-SourceRoot`/`-DllName`/`-ExeName` still select the legacy bundle); sandbox bundle assembles and launches.
- **G-04 `[partial]` GPUI live closure proofs** — tab create/switch/close bounds & zero orphans, OS-level page-click focus handoff, end-to-end dialogs (`alert` → permission; `prompt()` text entry M5 gap; M6 background-tab prompt must not steal focus & strip becomes modal), graceful shutdown (or WM_CLOSE-only note), 150% DPI re-check.
- **G-05 `[done]` GPUI §9.4 parity slices** — Settings, Downloads, Bookmarks, History, New Tab, Dialogs, Split View, Find, Zoom, and A11y re-implemented on GPUI to the legacy egui behaviour before retirement (`f9f9c57`).
- **G-06 `[done]` Crate-split & egui retirement** — done at `f9f9c57`: `app.rs`/`gl_context.rs`/`theme.rs`/`ui/` deleted, `egui`/`winit`/`glow`/`glutin` deps dropped; `tessera-browser` is now `core/`+`engine/`+`platform/` only. Still open: document `reference/tarn-ui/` (126 files, repo root) and `vendor/gpui-platform-web` repo hygiene; `reference/orbit-ui/` was removed in Tier-2 cleanup.
- **G-07 `[todo]` Move E2E harness into repo** — commit `%TEMP%\opencode\tessera-engine-test.ps1` (21 checks) into `scripts/` or `tests/` so temp cleanup cannot wipe it; add locked regression test per fix.
- **G-08 `[todo]` Doc & copy drift cleanup** — update `CONTEXT.md`/`README.md` DB version (v7, not v4), `core/vault.rs` stale header, `ui/content.rs` stale Engine limits copy, `GPUI_UI_REPLICATION.md` §9 pre-decision wording; verify Geist vs `gpui-kit` font bundling and `webdriver=undefined` vs `false` + `languages` vs UI language in `FINGERPRINT_TEST_METHOD.md`.

## P0 — Anti-Bloat Core & First-Run Feature-Pack Model

- **1 `[done]` Feature classes + lifecycle contract** (ADR-0003, `core/settings.rs` `FEATURES` registry) — core invariants / optional / security-sensitive opt-ins; "off" = no UI, no init, no handlers/timers/observers, data retained unless deleted.
- **2 `[done]` Settings-change log** (local-only, 200 cap) — single writer service, visible in Settings, clearable; records seal events.
- **3 `[done]` Settings search + tier presets** (`Simple` / `Standard` / `Everything`) — deterministic tests; security-sensitive stays off in all presets.
- **4 `[done]` Immutable Space IDs (core)** — `Space.id: u64` shipped (F1): id-keyed CEF contexts + permission keys, `rename_space` free. Remaining: GPUI create/rename/delete + icon UI (step 5), Space lock, site→Space routing.
- **5 `[todo]` Feature Registry v2 (modular packs)** — extend `FEATURES` with category, cost/network badge (`UI only` / `Local only` / `User endpoint`), `from_browser` preset tags, and real enable/disable lifecycle hooks. Keep heavy optional tools behind lean compile/runtime boundaries.
- **6 `[todo]` First-run Welcome & Browser-Origin Picker (GPUI)** — reads zero profiles and makes zero network requests until confirmed. Local existence check of installed browsers (Windows paths / Registry) offers matching feature packs (*Arc/Zen*, *Chrome/Edge*, *Firefox/Floorp*, *Vivaldi*, *Brave/Privacy*) **or** presets (*Calm*, *Balanced*, *Workspace*, *Privacy-First*, *Everything*). Only exposes built features; abandonment writes nothing; re-runnable anytime.
- **7 `[todo]` Settings → Feature Catalog** — searchable gallery showing every optional feature's `On/Off` state, cost/privacy badge, one-click toggle, and *Switch Preset / Re-run Welcome*. Zero nags/popups elsewhere.
- **8 `[todo]` Repository status matrix refresh** — keep `CONTEXT.md` synced to `SCHEMA_VERSION = 8`, GPUI-final status, and rerun test counts.
- **9 `[partial]` Media compatibility report** — separate rows for codecs (H.264/AAC unverified live — G2), EME, and Widevine. No copied CDM; "Open in default browser" (user-initiated) for blocked protected media.

## P0 — Security Hardening & Trust Baseline

- **10 `[done]` Settings tamper seal (F3)** — `settings.json` (schema v2) + `.trusted` copy + HMAC-SHA256 `.seal` keyed by DPAPI-protected `.sealkey`; mismatch keeps trusted copy + notice.
- **11 `[partial]` Startup DLL hardening (S1)** — `SetDllDirectoryW("")`, `SetDefaultDllDirectories(SYSTEM32 | APPLICATION_DIR)`, unexpected-DLL scan + allowlist, full `%SystemRoot%\explorer.exe` path; `ProcessImageLoadPolicy` pending GPU/sandbox proof.
- **12 `[partial]` Profile-dir ACL + vault auto-lock (S2)** — refuse world-writable profile dir; workstation-lock/idle auto-lock state machine built (live lock untested — human needed).
- **13 `[done]` Job-object containment (S3)** — `KILL_ON_JOB_CLOSE | BREAKAWAY_OK`, live-verified force-kill reaps CEF helpers.
- **14 `[done]` Network inventory & claim docs (S5)** — `PRIVACY.md` + `core/network.rs` `NETWORK_ENDPOINTS` rendered in Settings (every `https://` literal audited). Note: weekly update check and filter-list refresh are **not implemented** today (send nothing).
- **15 `[done]` Local-only crash dumps (S8)** — `crash_reporter.cfg` with no `ServerURL`, redaction helpers, `can_upload` permanently false.
- **16 `[done]` Default-browser detection & protocol allowlist (S6)** — read-only UserChoice ProgID; `OnProtocolExecution` denies by default, only `mailto`/`tel`/`webcal` offerable with exact URL + target app prompt and `Block` primary.
- **17 `[done]` Private-tab writer audit (F21)** — enumeration test confirming private tabs write to zero persistent stores.
- **18 `[todo]` Dependency hygiene & SBOM** — `cargo deny` / `cargo audit` in CI, `THIRD_PARTY_NOTICES` shipped with runtime, permissive-only dependency check (`adblock-rust` MPL-2.0 link-unmodified).
- **19 `[todo]` Fuzz harnesses** *(later)* — omnibox parser + download-name sanitizer.

## P1 — Signature UX (Zen & Arc)

- **20 `[todo]` Command bar / quick switcher (`Ctrl+K` / `Ctrl+T`-class)** — search open tabs, archive, history, bookmarks, actions, **and disabled Feature Catalog items** (*"Enable Reader mode"*); learned ranking. *Needs G1 native `WS_POPUP` overlay over CEF child HWND.*
- **21 `[todo]` Pinned tabs reset to home URL** — "Back to Pinned URL" + wandered marker.
- **22 `[partial]` Today tabs + auto-archive tuning** — archive/discard core done (R4a); add `Off` / `12 h–30 d` window UX (so tab hoarders can disable auto-archive) and searchable Library restore.
- **23 `[todo]` Essentials (shared pinned ≤12)** — cross-Space pinned apps, persists across restarts.
- **24 `[todo]` Space rename, icon, separate history & nested tab folders** — depends on **#4 Immutable Space IDs**; move folders between Spaces, archive folder in one go, optional per-Space history isolation, zero-server **JSON export/import** of Spaces/folders/pinned tabs.
- **25 `[todo]` Live folders (RSS / GitHub / REST)** — user-configured named endpoints only (no default background polling; respects closed network inventory).
- **26 `[todo]` Glance / Peek** — `Shift`-click link preview overlay without creating a tab, `Ctrl+O` expand to tab; keyboard modifier hint. *Needs G1 native `WS_POPUP` overlay.*
- **27 `[todo]` Air Traffic Control (site→Space routing)** — domain rules → Space/context (depends on #4).
- **28 `[todo]` Tab search + `Ctrl+Tab` MRU + cross-Space switcher** with previews.
- **29 `[partial]` Drag-and-drop tabs + never-reload-moved-tabs** — sidebar-internal reorder now; drag-onto-page → split; drag-out → new window needs #59 multi-window. Guarantee moving tabs never forces reload (top Zen poll).
- **30 `[todo]` Tab polish pack + layout options** — **optional Horizontal Tab Bar layout** (default in *Chrome/Edge* preset; eliminates vertical-tab muscle-memory shock), optional Floorp-style multi-row tabs, neutral tab groups, two-level tab stacks, tree tabs (opener-indented), duplicate detection, per-tab + browser-wide mute, hover cards, unread dots, sleeping-tab fade, vertical-tab auto-scroll to active tab, keep-new-tab-button-at-top toggle.
- **31 `[partial]` Split view polish** — core done (R4b: ≤4 panes, divider drag, persists); add pin-split-as-one, hide per-pane toolbars, swap panes, 2×2 grid, expand-pane-to-window, open-link-in-split.
- **32 `[todo]` Compact mode (hover-reveal chrome)** — auto-hide sidebar/toolbar (Zen timers), hide individual elements, Arc-style hover-to-expand downloads/history in sidebar, Win11 DWM corners/borders optional. *Hover chrome over page needs G1 native `WS_POPUP` overlay.*
- **33 `[todo]` Import wizard** — per-browser modules + `ImportError` classification + read-only preview → selective apply (Chrome, Edge, Firefox, Brave, Arc, Zen, etc.); passwords only via supported CSV/consent flows. *(Connected to #6 Browser-Origin Picker.)*
- **34 `[todo]` Unified Library surface** — one GPUI surface for history, downloads, bookmarks, media, spaces, and site routing.
- **35 `[todo]` Space lock (Windows Hello / PIN)** — build on vault lock state machine (S2), depends on #4; auto-relock.
- **36 `[todo]` Little Windows** — external-app links open mini-window; keep-in-Space action; remembers placement (needs #59 multi-window).
- **36b `[todo]` Vivaldi QoL micro-pack** — find-in-page as you type, finer zoom steps (±5%), auto-close idle tabs rules, mouse/rocker gestures (opt-in).

## P1 — Privacy Depth (Brave, Helium & Tor-Inspired Local Principles)

- **37 `[todo]` Tracking-parameter stripping** — curated list (`fbclid`/`gclid`/`msclkid`/`utm_*`/`mtm_*`), copy-clean-link, per-site exceptions, breakage report.
- **38 `[todo]` Privacy report widget** — surface real local counters (ads/trackers/cookies blocked, HTTPS upgrades), per-site view.
- **39 `[todo]` Cookie-banner + social-embed blocking** — filter rules + toggles.
- **40 `[todo]` Custom block lists** — user-added EasyList URL/file on top of bundled list (explicit user consent/endpoint).
- **41 `[todo]` DoH + proxy settings** — DoH provider choice & fallback visibility; system/custom HTTP & SOCKS proxy + per-Space rules *(useful for users routing through an external Tor/proxy daemon without bundling Tor)*.
- **42 `[todo]` Locked private windows + clear-on-close** — Hello re-open (documented as convenience lock, not OS-compromise protection); per-site exceptions.
- **43 `[todo]` Wayback prompt on 404/dead page** — user-initiated lookup only.
- **44 `[todo]` Cosmetic filtering** — inject adblock `hide_selectors`/scriptlets via `frame.execute_java_script` at document-created (CEF has no CSS API); serialize adblock engine (flatbuffers cache for fast startup).
- **45 `[todo]` Hello-consented privacy-changing settings** — search engine, startup page, download folder, and privacy toggles behind Hello/PIN confirm.
- **46 `[partial]` Fingerprint reduction (S7) & optional letterboxing** — deterministic reduction active; verify `webdriver=undefined` vs `false` and `languages: en-US,en` vs UI `language` setting. Keep reduction-only (no randomization); add **opt-in Tor/Mullvad-style letterboxing** (snapped viewport inside neutral margins, ON in *Privacy-First* preset only).
- **46b `[todo]` WebRTC IP-leak prevention, strict Referrer trimming & bounce-tracking cleanup** — `disable_non_proxied_udp` policy knob for proxies/VPNs, cross-origin Referer origin-only/strip toggle, and redirect-tracker cookie/storage purging (Mullvad/LibreWolf parity).
- **46c `[todo]` Granular per-site Shields quick-toggle** — toolbar shield popover allowing per-origin relaxation of a single layer (3p cookies, cosmetic filters, referrer, WebRTC) without dropping all blocking; fixes the #1 "broken site loop" switching churn.
- **47 `[partial]` Document `Studio` global context exception** — non-legacy Spaces are isolated (`R4d`), `Studio` uses legacy global CEF context; account for this in clear-data/migration UX.

## P1 — Low RAM, Fast Startup & Stability

- **48 `[todo]` Benchmark protocol (`BENCHMARKS.md`)** — startup-to-first-paint, idle CPU, RAM/tab at 1/5/10/20, discard savings vs revive latency, SQLite latencies, adblock parse/match cost, frame profiling; one variable per run, median+spread, raw output saved. Owner-gated before any performance claims.
- **49 `[todo]` Startup critical-path audit & CEF low-RAM flags** — paint GPUI shell immediately, defer non-essential DB/adblock-cache init off first frame, lazy per-Space CEF request contexts (instantiate on first entry). Apply safe switches (`--disable-extensions`, `--disable-background-networking`, `--no-pings`, `--disable-sync`, keep background timer throttling ON; **do not** disable PDF plugin). Benchmark before enabling `--renderer-process-limit`, `--enable-low-end-device-mode`, or V8 `--max_old_space_size`.
- **50 `[todo]` Memory dashboard + budget discarding** — `about:unloads`-style tab priority/memory view, per-site *Never sleep / Keep awake*, optional LRU discarding past threshold (after #48).
- **51 `[todo]` Task manager** — per-tab/process memory & CPU, kill tab (`sysinfo` / `GetProcessMemoryInfo`).
- **52 `[done]` Storage & session stability (F12, F13)** — SQLite WAL (`SCHEMA_VERSION = 8`), backup-before-migrate, `quick_check` + quarantine fallback; discarded-on-restore, active loads only, ~500 ms debounce, crash recovery marker (`clean_exit`).
- **53 `[done]` Single shell-modal owner (F10) & shutdown sequence** — verify DB/session flush happens *before* entering the 5 s `process::exit(0)` fallback wait.
- **54 `[partial]` Engine correctness & patch-cadence transparency** — honest certificate-error surface (`ssl_info`, remember denied hosts in `OnBeforeBrowse`); `log_severity: WARNING` in debug; replace global `OnceLock<Mutex<...>>` registries with engine-owned state & split `cef.rs`; `FrameHandler` subframe precision; search-template encoding test vectors (`a&b=c#d`, `Straße`); one-shot JS message-router discipline; **CEF version/age "Patch Cadence" row in `tessera://engine`** (answers #1 Helium security critique).

## P1 — Library, Downloads & UI Correctness

- **55 `[partial]` History & Bookmarks polish (F14)** — retention picker UI (`7/30/90 d/KeepAll`), never-remember hosts list, per-site clear + FTS rebuild; bookmark folder CRUD + move-to + HTML/JSON export.
- **56 `[partial]` Downloads (F11) & depth** — `.crdownload` temp → same-volume rename, 0-byte cleanup, MOTW preserved, risky-type Keep done core; add live-UI pixel proof, speed/scheduling/caps/checksums/per-site Known-Folder destination/OS toast, optional segmented `downloadcraft` journal for large plain GETs.
- **57 `[partial]` Error pages & omnibox trust (F7, F8)** — pixel proofs for DNS/TLS/offline/crash pages, autocomplete dropdown, lock/cert details/HTTP warning; `tessera://engine` diagnostics + cache-size control.
- **58 `[partial]` Saved sign-ins & permissions UI (F9, F15, F23)** — vault DPAPI + Hello export + CSV import/export + password generator done; complete in-page autofill UI, permissions dashboard pixel/in-use chips (where CEF allows).

## P2 — Productivity & Platform Depth

- **59 `[todo]` Multi-window refactor** — tracked windows instead of single window; unlocks drag-tab-out, Little Windows (#36), always-on-top, PiP windows, window-specific profiles. Big — do last.
- **60 `[todo]` Reader mode (own JS extraction → GPUI page) + Read Aloud (SAPI)** — DomDistiller absent (G4 §2); local Windows voices only, no AI/cloud TTS.
- **61 `[todo]` PiP / floating video + SMTC media keys** — auto-pop on tab switch, global play/pause + mute.
- **62 `[todo]` Screenshots & Easels** — window/region capture to Library; canvas later.
- **63 `[todo]` Boosts (per-site CSS/JS + Zap)** — Security-Sensitive Opt-In class, off until individually confirmed.
- **64 `[todo]` Force dark mode** for light-only pages; **per-site zoom memory** (per-tab exists).
- **65 `[todo]` Bangs + custom search engines** — per-Space engine, paste-and-go vs paste-and-search.
- **66 `[todo]` Reading list / Collections / highlights / minimap**.
- **67 `[todo]` Remappable shortcuts + mouse gestures** — preserve page-first-chance keys & Tessera's `F6` focus cycling; per-key App-first / Page-first conflict policy (Magnetite model).
- **68 `[todo]` Zero-upload share link** (Magnetite pattern) — local base64 link, caps 500 tabs / 512 KB, strict http(s), no server.
- **69 `[todo]` PDF tools (split/merge)** — dependency/system-tool decision required.
- **70 `[todo]` Folder-based encrypted sync (decision item)** — user-chosen folder, recovery phrase, no server/account; spec before building.
- **71 `[todo]` OSR thumbnails** *(measured-first)* — classic OSR only (`accelerated_osr` absent per G4 §7); keep windowed child HWND default.
- **72 `[todo]` CDP E2E client & real-site task matrix** — dev-only `chromiumoxide` client + login/search/video/calls/2FA/upload/download/print matrix (blocked on `devtools_resources.pak`, see G4 below).

## P2 — Release Ops (R7, Owner-Gated)

- **73 `[todo]` Packaging & signing** — `cargo-packager` (NSIS/WiX first; per-user, no-admin, HKCU-only, Authenticode + timestamp; MSIX deferred); winget package at release.
- **74 `[todo]` Signed self-update manifest & pipeline rehearsal** — Ed25519 `update.json` + `.sig`, SHA-256 + size verify, monotonic rollback counter, staged `dist/` cross-check vs `bundle-sandbox.ps1`. Publish severity SLA only after two rehearsals.
- **75 `[todo]` macOS / Linux ports** *(later, out of v1 Windows-only scope)*.

---

## Blocked (G4 Spikes / Upstream / Human / Hardware)

- **`[blocked]` WebAuthn / passkeys (G4 §1)** — no CEF hook in pinned bindings (`passkey-rs` + Windows Credential Manager deferred).
- **`[blocked]` Chrome/MV3 extensions (G4 §4)** — no extension-loading API in pinned CEF; honestly marked "Not implemented".
- **`[blocked]` DevTools window & F17 CDP matrix (G4 §5, F18)** — `devtools_resources.pak` missing from distribution (confirm archive vs packaging).
- **`[blocked]` Spellcheck enable/dictionaries (G4 §6)** — host replace API exists, no enable switch/dict path in pinned bindings.
- **`[blocked]` PWA install & side-panel web apps (G4)** — `FAIL-PARTIAL` spike.
- **`[blocked]` DomDistiller (G4 §2) & `accelerated_osr` (G4 §7)** — absent in pinned CEF (use own JS extraction for Reader #60; classic OSR only for #71).
- **`[blocked]` Human/hardware QA gates** — Accessibility Narrator/NVDA smoke (F5), CJK IME / 150% DPI / Win10 / multi-monitor (F6), live-site logins (F9), Windows Hello live prompts (S4), live codec decode matrix (G2: H.264/AAC treated unsupported).

---

## Explicitly NOT Building

- **Tor network / onion routing / built-in VPN** *(Tor inspiration = local privacy principles only, never ISP/IP anonymity claims)*.
- **Safe Browsing lookups or shipped list (G5)**; **crash-report upload server (S8 — local-only permanently)**.
- **Widevine/DRM bundling or claims** without written Google authorization (formal inquiry only).
- **Built-in AI assistants / agents in product** (dev-only CDP harness allowed).
- **Telemetry / analytics / pings of any kind**; **accounts / cloud sync servers**.
- **Firefox / Safari extensions**; **hard CPU/bandwidth limiters**.
- **User CSS marketplace / wallpaper theming** (Tarn Solid tokens on GPUI are fixed; semantic token discipline adopted).
- **Mobile apps**; **non-CEF engines** (Servo/WebView2/Gecko/WebKit).
