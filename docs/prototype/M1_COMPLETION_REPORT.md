# M1 Completion Report — CEF Completion

**Date:** 2026-12-19 · **HEAD:** `cd3813a` (+ this report) · **Engine:** CEF 158.1.1
(cef-rs `=158.1.1`), windowed ALLOY child HWNDs, winit + egui shell.
**Evidence base:** `docs/prototype/CEF_HANDLER_PROBES.md` (per-task probe
and implementation sections), `docs/knowledge-base/MISTAKES.md` entries
40–42, live runs in isolated profiles, unit tests, release harness.

## Completed tasks

| # | Task | Commit | Outcome |
|---|---|---|---|
| 1 | Popup behaviour probe | `2b57ec6` | Defaults documented: CEF popups reused the opener's client/state and corrupted opener tab accounting; Chromium blocks 6s-delayed opens before the handler; named reuse bypasses the callback |
| 2 | Managed popups | `a78ee08` | CEF-created popup browsers with dedicated per-popup client/state in opener's Space; gesture gate + disposition allowlist 3–6; opener/`postMessage` preserved; background-close orphan and self-close resurrection fixed after review |
| 3 | JS + file dialogs | `0438de6` | Custom egui alert/confirm/prompt/beforeunload (async continuation via posted UI task, child suspension, focus hand-back); file picker explicitly accepts CEF's native default after probing |
| 4 | Request handler | `ae4a242` | Cert errors never continued by Tessera (`cancel()`; Chromium interstitial/Proceed probed and documented); auth denied when consulted; no client cert presented; renderer crash surfaced |
| 5 | Permission handler | `f039145` | Shell prompt for media + general permissions, default-deny, Enter/Esc/Space deny without storing, Allow/Block decisions remembered in-memory per (origin, media, mask) |
| 6 | Download handler | `775b9bc` | Sanitized, atomically reserved save into `Downloads`; collision numbering; terminal-state logging |
| 7 | Context menu | `cb90c21` | Custom egui menu at click point (nav, link/image open+copy, flag-gated edit commands via CEF ids, view-source); `view-source:` taught to the omnibox parser |
| 8 | Drag/drop probe | `fb1b73f` | Internal link/text drags verified end-to-end; explicit allow-all handler policy |
| 9 | `OnOpenURLFromTab` + download cleanup | `6fdcf0b`, `cd3813a` | Ctrl/middle-click routes to managed tabs (background for disposition 4); reserved download files deleted on cancel/interrupt and on browser close |
| 10 | Sandbox spike | `a432a0b` (docs) | Feature+flag flip builds and runs but children still carry `--no-sandbox` without bootstrap.exe launch path; reverted, finding recorded for M6 |

## Skills and subagents

- **Skills:** `tessera-cef-integration` loaded for every CEF task;
  `tessera-ui-design-system` and `ponytail` for UI/code tasks; egui and
  Rust skill suites installed earlier (`87e7b3a`) and available
  throughout. Custom Tessera skills took precedence on conflicts.
- **Subagents:** popup-bindings specialist (verified
  `on_before_popup` contract, disposition/window-info/client semantics
  in the pinned bindings); dialog-bindings specialist (jsdialog/file
  callback contracts); independent reviewers for Tasks 2, 3, 4, 5, 6,
  7, 8, 9 — every review produced fixes that were applied before commit
  (notably: background-popup orphan, disposition allowlist,
  stale-answer-task suspension, modal keyboard precedence, cert
  Proceed probe, terminated-tab wedge, permission namespace collision,
  cross-registry exclusivity, view-source search fallthrough, gate
  restructure, download TOCTOU identity).
- The `docs/research/` library (user's research team) was read in full
  during Task 7 and directly shaped Tasks 9–10.

## Tests and live verification

- Unit: **61 passed** (`cargo test --offline`), incl. new tests for
  navigation ownership (pre-existing), popup adoption/close-by-id,
  dialog focus restore, cert message, permission-name tables,
  download sanitization/reservation, `view-source:` parsing, and the
  `on_open_urlfrom_tab` gate matrix.
- Gate: `cargo fmt --check` clean; `cargo clippy --offline
  --all-targets -- -D warnings` clean; debug + release builds succeed.
- E2E harness (release exe): **21/21 pass**, clean exit 0, no leftover
  processes.
- Live per task (isolated profiles, synthetic clicks): popup
  round-trip/named reuse/delayed-block/self-close/opener-close;
  alert/confirm/prompt/beforeunload/file-picker; self-signed cert
  block + Proceed probe; HTTP-auth Chromium dialog outcome; media
  grant/deny/memory, notifications, geolocation; blob download
  save/collision/traversal containment + server-kill interrupt and
  tab-close cleanup; context-menu link copy/open/plain/Esc/bottom
  clamp/view-source; internal link/text drags; ctrl/middle-click
  background tabs; sandbox child command lines. Final smoke: YouTube
  loads on the release build. (GitHub/Roblox were verified live before
  M1 for the navigation-ownership fix; M1 did not touch that code path.)

## Changed files (M1 implementation commits)

- `prototype/tessera-browser/src/engine/cef.rs` — all handlers, registries, tasks
- `prototype/tessera-browser/src/engine/mod.rs` — event types, waker, facade
- `prototype/tessera-browser/src/engine/focus.rs` — dialog focus restore
- `prototype/tessera-browser/src/main.rs` — `UserEvent` routing
- `prototype/tessera-browser/src/ui/mod.rs` — dialog/permission/context-menu UI
- `prototype/tessera-browser/src/ui/content.rs` — downloads copy honesty
- `prototype/tessera-browser/src/core/mod.rs` — tab-id counter, popup adoption, close-by-id, view-source parsing
- `prototype/tessera-browser/tests/fixtures/{popup-probe,popup-echo,dialog-probe,permission-probe,download-probe,drag-probe}.html`
- `docs/prototype/CEF_HANDLER_PROBES.md`, `docs/knowledge-base/MISTAKES.md` (40–42)
- `Cargo.toml`/`Cargo.lock`: unchanged net (sandbox spike reverted)

## Known limitations and deferred decisions

- **Sandbox still off** (`no_sandbox = 1`, `--disable-gpu` software
  compositing): real enablement needs the bootstrap.exe + client-DLL
  restructure (M6/R2). Do not enter real credentials meanwhile.
- Cert Proceed path remains inside Chromium's interstitial (embedder
  cannot remove it in CEF 158 Alloy; hard-block via
  `on_before_browse` recorded as M6 option).
- Main-frame HTTP basic auth is Chromium-handled (explicit user
  typing); our deny override covers consulted paths only.
- Client-certificate selection and renderer-termination were not
  exercised live (deny-by-default + error surfacing, review-covered).
- OS file drag *into* the page and drags *out* of the page were not
  exercised live (automation limits); internal drags verified.
- Popup `popup_features` sizing ignored; dispositions 1/2/7/10 cancel
  in `on_before_popup`.
- Permission decisions are in-memory only; downloads have no UI, type
  gating, or settings dir (M2 storage + M4 downloads UI).
- Find/zoom/print/DevTools remain unwired (M5 by roadmap).
- Pre-existing: shutdown 5 s fallback race occasionally logs and exits
  0 without `cef::shutdown()`; E2E harness lives outside the repo.

## Is M1 genuinely complete?

**Yes, as scoped.** Roadmap M1 acceptance: (a) real-site flows pass
(YouTube/example.com re-verified on release; GitHub/Roblox pre-M1
evidence stands, code paths untouched); (b) OAuth-style
opener↔popup `postMessage` round-trip works; (c) non-gesture popups
create no window/tab; (d) cert fixture blocked, never auto-continued;
(e) permission prompt defaults deny and grants work in-session;
(f) every default replaced or explicitly accepted and documented in
`CEF_HANDLER_PROBES.md`. Remaining handler gaps (find/print) are M5
scope by the roadmap, not M1.

## Next milestone

**M2 — Storage foundation (SQLite) + session persistence.**
First task: add rusqlite (bundled, per research decision) behind a
`core/storage.rs` module — schema v1 via `PRAGMA user_version`
(visits, bookmarks, session blob, downloads, permissions), WAL mode,
main-thread-only writes, history recording at the existing sync commit
point, and session save/restore replacing `Session::starter` seeding
(restored web tabs discarded until activated). Settings stay JSON.
