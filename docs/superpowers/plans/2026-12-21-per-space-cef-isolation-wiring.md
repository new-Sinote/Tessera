# Per-Space CEF Isolation Wiring Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Wire the existing `Engine::sync_space_keys` path into GPUI reconcile so non-legacy Spaces get their intended per-Space CEF request contexts, with private tabs excluded from persistent key sync.

**Architecture:** Derive the tab-id → Space isolation key mapping from existing `Session` state inside `BrowserShell::reconcile_engine` before calling `engine.reconcile`. Reuse `Session::space_key_of_tab` and the legacy-global rule already embodied by `space_isolation_key`/`permission_db_host`; make no engine API, schema, or context-selection changes in this slice.

**Tech Stack:** Rust, GPUI shell (`prototype/tessera-gpui`), shared CEF engine facade (`prototype/tessera-browser`), existing `windows-sys` isolated launch verification.

**Spec:** User-selected “Isolation first” direction after Phase 6; `CONTEXT.md` deferred-items note written in slice 8.

## Global Constraints

- CEF remains the only engine; no Servo/WebView2/Gecko/WebKit substitution.
- No new Cargo dependencies.
- No `unsafe` changes; no runtime `unwrap`/`expect` in production code.
- Private tabs must not receive persistent per-Space keys or be treated as persistent Space members for context sync.
- Legacy Studio behavior remains unchanged: the legacy/global Space keeps the global CEF context.
- Verify with `cargo fmt --check`, `cargo clippy --offline --all-targets -- -D warnings`, `cargo test --offline`, and release builds in both crates.
- Live verification must use an isolated `APPDATA`/`LOCALAPPDATA` profile and must not disturb the user’s real profile.

## Review Focus

- Restored sessions whose Space order changed: keys must follow stable Space IDs, not display names or row positions.
- Private active/background tabs: sync must skip them entirely so no persistent context is selected for them.
- A newly created Space: its seed tab must receive the new Space key before browser creation/reconcile creates that browser.
- Deleting a Space: stale tab IDs must disappear from the next sync payload; pending engine entries are already pruned by `sync_space_keys`.
- Repeated reconcile calls with no session change must be harmless and must not recreate contexts or churn browsers.

---

### Task 1: Sync Space keys from GPUI reconcile

**Files:**
- Modify: `prototype/tessera-gpui/src/shell/mod.rs`
- Test: `prototype/tessera-gpui/src/shell/mod.rs` (`mod tests`)

**Interfaces:**
- Consumes: `Session::space_key_of_tab(tab_id) -> String`, `Session::spaces`, `Tab::private`, `Engine::sync_space_keys(&mut self, &[(u64, String)])`, existing `BrowserShell::reconcile_engine`.
- Produces: `BrowserShell::space_key_sync_pairs(&self) -> Vec<(u64, String)>` for unit testing and `reconcile_engine` calling `engine.sync_space_keys` before `engine.reconcile`.

- [ ] **Step 1: Write failing tests for the sync-pair derivation**

Add tests proving:
  - starter non-private tabs map to `id:<space-id>` keys for their owning Spaces;
  - a private tab produces no pair;
  - after `create_space_named`, the new seed tab maps to the new Space’s stable id key;
  - after deleting a Space, none of its tab IDs remain in the pairs;
  - an unknown/empty key is never emitted.

Run: `cargo test --offline --lib space_key_sync`
Expected during red phase: compile failure because `space_key_sync_pairs` does not exist.

- [ ] **Step 2: Implement the pure derivation helper**

In `BrowserShell` impl, add:

```rust
pub(crate) fn space_key_sync_pairs(&self) -> Vec<(u64, String)> {
    self.session
        .spaces
        .iter()
        .flat_map(|space| space.tabs.iter())
        .filter(|tab| !tab.private)
        .filter_map(|tab| {
            let key = self.session.space_key_of_tab(tab.id);
            (!key.is_empty()).then_some((tab.id, key))
        })
        .collect()
}
```

Adjust only if existing `Session` APIs differ; preserve the semantics above exactly.

- [ ] **Step 3: Call sync before reconcile**

Modify `reconcile_engine` so an attached engine receives, in order:

```rust
let keys = self.space_key_sync_pairs();
engine.sync_space_keys(&keys);
engine.reconcile(&valid_tabs, active_ref, &panes);
```

Do not call sync when no engine is attached. Do not change popup, private-context, or browser-creation code in this task.

- [ ] **Step 4: Run focused tests**

Run: `cargo test --offline --lib space_key_sync`
Expected: all new `space_key_sync` tests pass.

- [ ] **Step 5: Run full GPUI gate**

Run from `prototype/tessera-gpui` with MSVC env loaded and proxy vars cleared:
`cargo fmt --check`; `cargo clippy --offline --all-targets -- -D warnings`; `cargo test --offline`; `cargo build --offline --release`.
Expected: GPUI test count increases only by the new tests; no failures.

- [ ] **Step 6: Commit**

```bash
git add prototype/tessera-gpui/src/shell/mod.rs
git commit -m "feat(gpui): sync per-Space CEF context keys on reconcile"
```

### Task 2: Verify engine-side key application and live behavior

**Files:**
- Modify only if Task 1 evidence exposes a defect: `prototype/tessera-browser/src/engine/cef.rs`, `prototype/tessera-browser/src/engine/mod.rs`
- Test: existing engine/context tests in `prototype/tessera-browser/src/engine/cef.rs` and `prototype/tessera-browser/src/engine/cef/contexts.rs` where applicable

**Interfaces:**
- Consumes: `CefEngine::sync_space_keys`, pending-key registration, `take_pending_space_key`, browser creation context selection.
- Produces: verified evidence that synced keys are applied to existing tabs in place and pending tabs at registration, with no engine behavior change unless a bug is proven.

- [ ] **Step 1: Audit the existing sync application paths**

Read `sync_space_keys`, `take_pending_space_key`, tab registration, and browser creation. Confirm:
  - existing tabs update `SharedState.space_key` in place;
  - unregistered tabs retain pending keys until registration;
  - stale pending keys are pruned on later syncs;
  - private tabs use the ephemeral context regardless of any stale key state;
  - legacy/global Space keys do not unexpectedly create named persistent contexts.

- [ ] **Step 2: Add or adjust tests only for a proven gap**

If existing coverage does not prove pending-key application or stale pruning, add the narrowest engine unit test that fails before the fix and passes after it. Do not refactor engine context code without failing evidence.

- [ ] **Step 3: Run browser-crate gate**

Run from `prototype/tessera-browser` with MSVC env loaded and proxy vars cleared:
`cargo fmt --check`; `cargo clippy --offline --all-targets -- -D warnings`; `cargo test --offline`; `cargo build --offline --release`.
Expected: all browser tests pass.

- [ ] **Step 4: Isolated live launch**

Build the GPUI release binary if needed, then launch it with both `APPDATA` and `LOCALAPPDATA` pointed at a fresh temp directory. Confirm the window appears, the process stays alive, stderr has no new errors beyond the known benign stray-DLL warning, and closing the window exits cleanly with code 0. Do not claim visual proof of cookie isolation from this launch alone.

- [ ] **Step 5: Commit only if Task 2 changed files**

```bash
git add prototype/tessera-browser/src/engine/cef.rs prototype/tessera-browser/src/engine/mod.rs
git commit -m "fix(engine): apply synced Space keys at registration"
```

Skip this commit if no defect or test-only change is needed; record that outcome in the slice report instead.

### Task 3: Review, document, and close the slice

**Files:**
- Modify: `CONTEXT.md`

**Interfaces:**
- Consumes: Tasks 1–2 results and exact test counts.
- Produces: updated deferred-items wording: per-Space CEF context sync is wired in GPUI; any remaining gap is explicitly named.

- [ ] **Step 1: Independent review**

Send the complete slice diff to `code-reviewer` on `opencode/deepseek-v4.1-flash-free`. Ask specifically for navigation/reconcile regressions, private-tab leaks, stale-key handling, and test honesty.

- [ ] **Step 2: Fix blocking findings and re-run gates**

Apply only blocking or clearly correct fixes. Re-run `cargo fmt --check`, `cargo clippy --offline --all-targets -- -D warnings`, `cargo test --offline`, and release builds for affected crates.

- [ ] **Step 3: Update `CONTEXT.md`**

Replace the “sync_space_keys has no caller / not live in GPUI” wording with the verified state. Keep deferred items that remain true (for example, permission-row migration or cache cleanup) separate and explicit; do not overclaim cookie isolation beyond what the live/headless evidence proves.

- [ ] **Step 4: Final commit and push**

```bash
git add CONTEXT.md
git commit -m "docs: record GPUI per-Space context sync wiring"
git push origin agent/overnight-2026-12-20
```

- [ ] **Step 5: Report and pause**

Report changed files, exact test counts, live-launch result, reviewer verdict, and remaining deferred items. Do not start Shields UI until the user confirms the next slice.
