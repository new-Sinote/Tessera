# Implementation Roadmap

**Date:** 2026-12-18. Research-derived sequence, not a promise of dates. Each
stage has an exit criterion that can be verified. It complements the product
roadmap in `README.md` / `docs/knowledge-base/15_ROADMAP_AND_MILESTONES.md`
rather than replacing it. Item numbers refer to `IMPLEMENTATION_OPPORTUNITIES.md`.

> **Historical evidence note (2026-12-21):** `VERIFICATION.md`, `REPOSITORY_AUDIT.md`, `CEF_PRIVACY_SECURITY.md`, `OPEN_SOURCE_LIBRARIES.md`, and `OPEN_SOURCE_SOURCE_REVIEW.md` cited below are not present in this repository; those citations are historical input references, not available evidence. Current status/tests/schema live in `CONTEXT.md`.

## R0 - Baseline honesty and safety

**Scope:** #1 relabel (or wire) privacy toggles, #2 cert warning, #3 download
policy, #4 shutdown, #5 error visibility, #6 tab wedge, #7 single instance,
#8 remove the `was_hidden` no-op.

**Exit criteria:**
- No settings switch claims an effect that is not implemented.
- No download of a risky type saves without user confirmation.
- Shutdown always reaches `cef::shutdown()` on the clean path; the fallback is
  logged and rare.
- A failed load can be retried in the same tab.
- `cargo fmt --check`, clippy `-D warnings`, and `cargo test` pass (currently
  60 tests, all green - `VERIFICATION.md`).

**Evidence:** `REPOSITORY_AUDIT.md` sections 4-8, `CEF_PRIVACY_SECURITY.md`
section 8, `CEF_INTEGRATION.md` section 8.

## R1 - Data foundation

**Scope:** #9 `profile.db` (rusqlite, WAL, one writer thread), #10 request
contexts and private mode, #11 persisted permissions, plus settings migration
and clear-browsing-data actions.

**Exit criteria:**
- History, bookmarks, downloads and permission decisions survive restart.
- Private window writes nothing to disk; its cookies vanish on close.
- FTS5 search returns CJK/Arabic results correctly.
- No database call runs on the CEF IO thread.

**Evidence:** `SUBSYSTEM_INTEGRATION.md` section 4, `CEF_PRIVACY_SECURITY.md`
sections 1, 4, 5, `docs/knowledge-base/13_DATA_MODEL_AND_STORAGE.md`.

## R2 - Engine hardening

**Scope:** #12 sandbox + crash reporting + GPU restoration, #13 `OnBeforeBrowse`
and `OnOpenURLFromTab`, find/zoom.

**Exit criteria:**
- `no_sandbox` is gone; the bootstrap/DLL layout from `docs/sandbox_setup.md`
  is shipped and renderers run sandboxed.
- A GPU-enabled run is attempted first and falls back only on a logged failure.
- `crash_reporter.cfg` exists and a forced renderer crash produces a report.
- Ctrl/middle-click opens a background tab; non-web schemes are allowlisted.
- Ctrl+F has a working find bar with match counts; zoom persists per tab.

**Evidence:** `CEF_INTEGRATION.md` sections 1, 2, 8, `CEF_PRIVACY_SECURITY.md`
section 7.

## R3 - Core daily-driver features

**Scope:** #14 adblock network blocking, #15 downloads UI, #13 print/drag.

**Exit criteria:**
- EasyList loads; blocked requests are observable; the toggle actually
  controls it.
- Downloads show progress, support cancel/pause/resume and open-folder.
- Print and file-drop have defined policies (not just CEF defaults).

**Evidence:** `SUBSYSTEM_INTEGRATION.md` sections 1 and 3.

## R4 - Tabs, memory and sessions

**Scope:** #16 freeze/discard, #17 session restore/split/workspaces.

**Exit criteria:**
- Freeze snapshots and restores scroll/URL/title with a guard policy; the
  user sees no blank flash.
- Session restore reopens tabs after a crash with a compat shim for schema
  changes.
- *Performance validation deferred (owner direction 2026-12-19): no
  RAM/CPU benchmarking and no performance claims until the app is
  feature-complete (after R6). The 1-vs-10-tab baseline measurement
  moves to just before R7; freeze/discard still ships as a feature in
  this stage, verified functionally (state preserved, guards hold)
  rather than by benchmark.*

**Evidence:** `OPEN_SOURCE_SOURCE_REVIEW.md` sections 2-3,
`OPEN_SOURCE_LIBRARIES.md`, Chrome `Tab.discarded`/`Tab.frozen` docs.

## R5 - DevTools and testing

Human-first: this stage is about developer/human tooling, not AI agents.
No MCP/AI-assistant surface is planned in the product (removed
2026-12-19 at the owner's direction).

**Scope:** #18 CDP DevTools/E2E, #19 OSR tab previews, page extraction.

**Exit criteria:**
- DevTools works in a dev build with `devtools_resources.pak`.
- An automated E2E test drives the real browser over CDP and asserts page
  state (CI-friendly, replacing screen-driving scripts).
- OSR thumbnails render for human-facing tab previews if - and only if -
  measurement shows the cost is acceptable.

**Evidence:** `SUBSYSTEM_INTEGRATION.md` section 2, `CEF_INTEGRATION.md`
sections 5-6.

## R6 - Identity and privacy depth

**Scope:** #21 passkeys/vault, fingerprinting/third-party-cookie enforcement,
HTTPS-first, per-site data controls.

**Exit criteria:**
- WebAuthn requests reach a native authenticator with user consent.
- Third-party cookie policy and HTTPS-first are enforced, not decorative.
- A written threat model exists for the credential store.

**Evidence:** `OPEN_SOURCE_LIBRARIES.md`, `CEF_PRIVACY_SECURITY.md` sections
2-4.

## R7 - Production

**Scope:** #22 packaging, MSIX, signing, updater, crash upload, CI.

**Exit criteria:**
- Reproducible release bundle including CEF runtime + notices.
- Signed installer and a working update check.
- CI runs fmt/clippy/test and the E2E harness.
- Crash uploads are opt-in and documented.

**Evidence:** `OPEN_SOURCE_LIBRARIES.md`, `REPOSITORY_AUDIT.md` section 6.

## Sequencing rules

- R1 before R4: session restore needs a database.
- R2 sandbox before any real-world use: `CONTEXT.md` warns against real
  passwords while the sandbox is off.
- No performance claims until the app is feature-complete (post-R6);
  benchmarking an unfinished app measures throwaway architecture.
- Extension work (#23) stays in evaluation until CEF's extension surface is
  verified; do not schedule it.
