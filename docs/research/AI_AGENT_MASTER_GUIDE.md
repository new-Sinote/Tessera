# AI Agent Master Guide

**Date:** 2026-12-18. Permanent operating instructions for any AI coding agent
working on Tessera. Read this after `CONTEXT.md` and `AGENTS.md`, then the
research documents relevant to your task.

## 1. Before touching anything

1. Read `CONTEXT.md` (current state, traps), `AGENTS.md` (project rules) and
   `docs/GAP_ANALYSIS.md` (scope vs implementation; note its baseline commit).
2. Read the research document for your subsystem in `docs/research/`.
3. Open the actual source files you will change. Never rely on a summary in a
   doc when the code is available.
4. Check `git status` and `git log`. The working tree may contain uncommitted
   user work - do not overwrite or revert it.
5. If docs contradict code, **code wins**; record the stale doc.

## 2. Evidence rules

Every claim in a report or document carries one of: **Verified** (read in
source/docs/API), **Measured** (command output with method), **Project claim**,
**Inference**, **Recommendation**, **Unverified**. No invented benchmarks,
APIs, compatibility or star counts. If a command could not run, say so.

## 3. Where to look for each subsystem

| Subsystem | Primary references |
|---|---|
| CEF lifecycle, threading, shutdown | `CEF_INTEGRATION.md` sections 2, 8; `cef/include/cef_life_span_handler.h`, `general_usage.md` on `multi_threaded_message_loop` |
| Handlers / missing features | `CEF_INTEGRATION.md` section 1; `cef/include/cef_client.h` getter list |
| Sandbox, GPU | `CEF_INTEGRATION.md` section 8; `cef/docs/sandbox_setup.md`; cef-rs `bundle-cef-app` |
| Custom schemes / internal pages | `CEF_INTEGRATION.md` section 4; cef-rs `wrapper/resource_manager.rs`; `cef_scheme.h` |
| JS <-> Rust bridge / AI extraction | `CEF_INTEGRATION.md` section 5; cef-rs `wrapper/message_router.rs`; `cef_v8.h` |
| OSR vs windowed | `CEF_INTEGRATION.md` section 6; `cef/include/cef_render_handler.h` |
| Request interception / adblock | `SUBSYSTEM_INTEGRATION.md` sections 1; `cef_resource_request_handler.h`; brave/adblock-rust |
| Cookies, contexts, private mode | `CEF_PRIVACY_SECURITY.md` sections 1, 5; `cef_request_context.h`, `cef_cookie.h` |
| Proxy / DNS / DoH | `CEF_PRIVACY_SECURITY.md` section 2; `general_usage.md` proxy section |
| Certificates | `CEF_PRIVACY_SECURITY.md` section 3; `cef_request_handler.h`, `cef_ssl_info.h` |
| Permissions | `CEF_PRIVACY_SECURITY.md` section 4; `cef_permission_handler.h` |
| Downloads | `SUBSYSTEM_INTEGRATION.md` section 3; `cef_download_item.h`; downloadcraft `segments.rs`, `journal.rs` |
| Storage / history / bookmarks | `SUBSYSTEM_INTEGRATION.md` section 4; `docs/knowledge-base/13_DATA_MODEL_AND_STORAGE.md`; rusqlite |
| Tab suspension / memory | `OPEN_SOURCE_SOURCE_REVIEW.md` section 3 (TabRipple); Chrome `Tab.discarded` vs `Tab.frozen` |
| Session restore / split / workspaces | `OPEN_SOURCE_SOURCE_REVIEW.md` section 2 (Magnetite split tree + JSON compat) |
| Automation / DevTools / MCP | `SUBSYSTEM_INTEGRATION.md` section 2; chromiumoxide; `DEEP_SOURCE_REVIEW_2.md` section 4 |
| Profiling | `DEEP_SOURCE_REVIEW_2.md` section 2; puffin + puffin_egui |
| Passkeys / credential vault | `DEEP_SOURCE_REVIEW_2.md` section 3; passkey-rs; keyring-rs |
| Packaging / signing / updater | `DEEP_SOURCE_REVIEW_2.md` section 5; cargo-packager; msixbundle-rs |
| Licensing | `LICENSING.md` |

## 4. How to audit code before changing it

- Read the whole module, not just the function. Our `cef.rs` is ~3,300 lines and
  has three parallel modal registries; understand them before adding a fourth.
- Trace data flow: UI event -> engine task -> CEF callback -> shared state ->
  waker -> UI. `REPOSITORY_AUDIT.md` section 1 has the real flow.
- Check thread affinity. CEF wrapper objects live on CEF's UI thread; the shell
  is on winit's thread. `post_task(ThreadId::UI, ...)` and `UiWaker` are the
  crossings. Never block the CEF IO thread (it serves all networking).
- Search for existing handling before writing new code
  (`grep` the handler name, the URL scheme, the setting key).
- Read the tests around the area; 60 tests pass today (`VERIFICATION.md`).

## 5. Evaluating a dependency

Check, in order: license (`LICENSING.md`), maintenance (last push, releases),
does it actually do what its README says (read the source), size of the
dependency tree, platform support (Windows), safety model (`unsafe` usage),
alternatives, and how we would remove it later. Ask before adding a
dependency (AGENTS.md), and verify the version with `cargo info <crate>` or
the local registry - never guess a version.

Prefer a dependency over copied code. Prefer a small crate over a framework.
For copyleft (MPL/EUPL/GPL), reimplement the idea instead of copying.

## 6. Reuse rules

- Copy only from permissive sources (MIT/Apache/BSD) and record URL + commit +
  license + what was taken.
- Adapt algorithms, not whole modules. Rewrite in our style with tests.
- Never vendor GPL/EUPL code. Study-only projects are listed in
  `LICENSING.md`.
- Keep third-party notices.

## 7. Measuring instead of guessing

No performance claim without a number produced on this machine with a stated
method. Use `BENCHMARKS.md`. Baseline first (current commit), one variable per
run, record hardware, OS, build profile, repetitions and variance. Distinguish
working set, private working set and commit. For background-tab questions,
measure CPU before building suspension.

## 8. Validation gate

From `prototype/tessera-browser` with the MSVC environment loaded:

```powershell
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo build --offline --release
```

Then launch and check the affected UI flow, plus the E2E harness when the
change touches navigation/tabs. Never weaken a test to pass. If a command
cannot run, report why.

## 9. Documentation and decisions

- Append findings to the relevant `docs/research/` document with the date and
  evidence label; do not rewrite history.
- Add an entry to `DECISION_LOG.md` for architectural decisions, including
  alternatives rejected and what would change the decision.
- Update `README.md` in this directory when adding a document.
- Keep `CONTEXT.md` current when the state changes materially.
- If a source is superseded, say so explicitly rather than deleting it.

## 10. Known traps

- `no_sandbox = 1` and `--disable-gpu` are shipped today; do not build features
  that assume they are fixed, and do not enter real credentials.
- Windowed CEF children fight egui for focus and z-order (MISTAKES 32, 39, 41).
- `host.was_hidden()` is a no-op in windowed mode.
- `process::exit(0)` can skip `cef::shutdown()` (cache/cookie flush).
- Privacy switches are currently decorative; do not cite them as enforcement.
- Several knowledge-base documents predate the CEF pivot; `CONTEXT.md` wins on
  the engine.
- Test counts in docs are stale; the test binary is authoritative (60).

## 11. Stop conditions

Stop and report rather than guess when: a model/dependency version cannot be
verified; a command needs credentials or an interactive dialog only a human
can complete; a change would be destructive or irreversible without a backup;
or subagent usage is blocked (restart the same agent; never take over its
work).
