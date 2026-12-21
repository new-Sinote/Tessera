# Zero-Workspace Model (Slice B) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fresh profiles start with zero named workspaces — just a built-in unnamed default area where tabs open by default — and users create/name workspaces on demand via `+`, then file existing tabs or links into them.

**Architecture:** The default area is **not** a `Space`: it is the existing global-CEF-context slot (`space_key_of_tab == ""`), promoted from "the seeded Studio" to "the always-present default". Session gains an explicit `default_tabs: Vec<Tab>` + selection state living beside `spaces: Vec<Space>`; every core operation that today assumes `spaces[0]`-exists is re-pointed at a small "areas" abstraction (index 0 = default, 1.. = named Spaces, so existing index-based callers keep working). `legacy_global` remains on exactly one persisted Space in old blobs for restore compatibility (their tabs keep the global context verbatim); new profiles simply never create a legacy Space — the default area fills that role permanently. Welcome gains no workspace prompt (owner: "you shouldn't see anything about workspaces" at start); the existing `+` → name editor creates workspaces on demand. Tab filing uses core `move_tab_to_space` / `open_tab_in_space` operations behind a GPUI context-menu submenu and drag-onto-dot (gpui 0.3.0 `on_drag`/`on_drop` verified present in `elements/div.rs:638/591`).

**Tech Stack:** Rust, tessera-browser core + tessera-gpui shell, serde_json session blob v3 reader (v4 writer if Task 2 requires), gpui-kit drag/drop.

**Spec:** Owner direction 2026-12-21 (this chat): remove premade names; start at 0 workspaces; default non-workspace area; `+` creates + names when needed; add open tabs/links to workspaces. Existing profiles keep their three named groups untouched (owner confirmed: no workspace prompts/nags at start for anyone).

## Global Constraints

- **No data loss, no login breakage:** existing profiles' Studio/Research/Personal keep tabs, ids, and contexts verbatim. The legacy-first-Space restore path (`core/mod.rs:1620-1625`) stays byte-compatible.
- Fresh-profile invariant after this slice: `Session::starter()` → `spaces.is_empty()`, exactly one default area containing one New Tab, `active_area == default`.
- No session-blob v3 blob may become unrestorable: reader accepts v1|v2|v3 unchanged; writer may bump to v4 only if Task 2's design proves it necessary (prefer: encode default area as a Space-like entry with a reserved marker the v3 reader already tolerates — decide in Task 2 Step 3 and pin with a test; if v4 is needed, reader accepts 1..=4 and old readers' behavior is documented as "cannot read new profiles" — acceptable, no downgrade path exists).
- Density contract untouched (28.0 < 36.0, 12.0 < 13.0, toolbar 0.0). No new dependencies. No new `unsafe`. No runtime `unwrap`/`expect` outside tests.
- Private tabs: never persisted, never fileable into a named workspace via drag/menu (moving a private tab into an isolated Space would silently change its storage semantics — block with the same rule `space_key_sync_pairs` already applies).
- Full gate per task (fmt/clippy `-D warnings`/test/build, both crates when touched). Baseline: browser 188/188, GPUI 87/87. Many starter-based tests will need expectation updates — update assertions to the new model, **never delete coverage** (AGENTS.md rule).
- Branch `agent/overnight-2026-12-20`; commit + push per task.

## Review Focus

1. **Starter-dependent tests silently hollowed out** — dozens of tests assume 3 seeded Spaces. Expected: each updated to construct its own named Spaces explicitly; coverage of switch/rename/delete/isolation preserved. Pinned per-task by suite counts (no test-count drop beyond intentional starter-shape assertions, each explained in its commit).
2. **Legacy context orphaning on existing profiles** — if restore stops seeding `legacy_global` for old Studio blobs, logins strand in the global cache while tabs switch contexts. Expected: old blobs restore byte-identical behavior. Pinned by Task 2 restore tests (existing `legacy_global_identity_*` tests must pass unmodified).
3. **Empty-name/default confusion in UI** — sidebar must never render a blank-named "workspace" row or a deletable default. Expected: default area header reads nothing (or "Tabs" — decide in Task 5, default: no label row), dots row shows default as unmarked home position + named dots only. Pinned by Task 5 tests.
4. **Move-tab edge cases** — moving the active tab, the only tab, a pinned tab, a tab in the split tree, or across to the default area. Expected: session invariants hold (see `create_space` seed-tab invariant; serialize drops tab-less *named* Spaces — default area is never dropped). Pinned by Task 3 tests, one per case.
5. **Link filing opens in wrong privacy/context** — "Open in workspace" from a private tab's link must stay private (ephemeral context) regardless of target workspace. Expected: privacy inherits from source tab, like `new_tab_with_url`. Pinned by Task 3/4 tests.

---

### Task 1: Core session — default area + `starter()` at zero

**Files:**
- Modify: `prototype/tessera-browser/src/core/mod.rs` (Session/Space, `starter()`, area accessors, `serialize_session`, `restore_session_policy`)
- Test: core tests in same file

**Interfaces:**
- Produces (consumed by Tasks 2-5):
  - `Session::starter()` → zero named Spaces; default area seeded with one New Tab.
  - Area indexing: area `0` = default; areas `1..=spaces.len()` = `spaces[area-1]`. Public helpers: `area_count()`, `active_area` semantics preserved via existing `active_space` field **redefined** as active-area index (0 = default). `switch_space(index)` keeps its signature but takes an *area* index — document the remap at every call site touched.
  - `default_tabs: Vec<Tab>` + `default_active_tab: usize` on `Session` (names final in this task; later tasks must use exactly these).
  - `space_key_of_tab` returns `""` for default-area tabs (unchanged behavior for legacy-flagged Spaces).
- Preserves: `Space`, `Space.id`, `legacy_global`, all existing pub signatures except where the area remap changes meaning (listed exhaustively in the commit message).

- [ ] **Step 1: Write failing tests**

```rust
#[test]
fn starter_has_zero_named_spaces_and_one_default_tab() {
    let session = Session::starter();
    assert!(session.spaces.is_empty());
    assert_eq!(session.default_tabs.len(), 1);
    assert_eq!(session.active_area(), 0);
    assert_eq!(session.active_tab().map(|t| t.url.as_str()), Some(NEWTAB_URL));
}

#[test]
fn starter_default_tab_uses_global_context() {
    let session = Session::starter();
    let tab_id = session.default_tabs[0].id;
    assert_eq!(session.space_key_of_tab(tab_id), "");
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test --offline starter_has_zero_named_spaces` (browser crate). Expected: FAIL (3 seeded Spaces today).

- [ ] **Step 3: Implement**

`starter()`: no `push_seed_space` calls; seed default area with one New Tab; `active_space = 0` now means default. Re-point `active_space()`/`active_space_mut()`/`active_tab()` family at the area abstraction (area 0 → default fields; else `spaces[area-1]`). `new_tab()`/`new_private_tab()`/`new_tab_with_url()` target the active area. `close_tab`/`close_tab_by_id` last-tab replacement applies per-area (default area included — it is never allowed to be empty in memory). `switch_space` takes area index; `create_space` appends named Space and returns its **area** index (`spaces.len()` after push); `delete_space(area)` refuses area 0 (default) and the last remaining area **only if** it is also the default with default_tabs… simpler invariant: default area is undeletable, period; named Spaces deletable down to zero. `serialize_session`: emit default area per Task 2 decision; emit `active_space` as area index. `restore_session_policy`: reconstruct default area from the marker (Task 2) or synthesize empty default + legacy Space as-is (old blobs).

Update the doc comment on `Space::legacy_global` (core/mod.rs:781-786): "...or the Space named Studio in a pre-F1 blob" stays; add "Fresh profiles have no legacy Space; the default area occupies the global slot."

- [ ] **Step 4: Run tests + gate**

Expected: new tests PASS. Starter-shape assertions elsewhere updated to the new model (construct named Spaces via `create_space` where the test needs them); suite count must not drop — report before/after counts in the commit message.

- [ ] **Step 5: Commit**

```bash
git add prototype/tessera-browser/src/core/mod.rs
git commit -m "refactor(core): zero-workspace starter with built-in default area"
git push origin agent/overnight-2026-12-20
```

---

### Task 2: Session blob round-trip for the default area

**Files:**
- Modify: `prototype/tessera-browser/src/core/mod.rs` (`serialize_session`, `restore_session_policy`)
- Test: core tests in same file

**Interfaces:**
- Consumes: Task 1's `Session` fields.
- Produces: blob format decision + tests. **Decision rule:** try v3-compatible encoding first — default area serialized as a pseudo-Space entry `{"id":0,"default":true,"name":"","tabs":[...]}` **only if** the current reader can be taught to recognize it without rejecting any existing blob; else bump writer to `"v":4`, reader accepts `1..=4`, and a v3-blob restore test proves old profiles still load (including legacy Studio landing as a *named* Space, tabs intact, `legacy_global` preserved).
- Invariant: a blob with only the default area round-trips; private-only default area serializes to... default area with zero kept tabs must still emit (empty `tabs: []` would fail today's restore guard `tabs_json.is_empty() → None` — the reader must special-case the default marker to allow the synthesized New Tab).

- [ ] **Step 1: Write failing tests**

```rust
#[test]
fn default_only_session_round_trips() {
    let mut session = Session::starter();
    session.new_tab(); // 2 default tabs, 0 named
    let restored = restore_session(&serialize_session(&session)).expect("restores");
    assert!(restored.spaces.is_empty());
    assert_eq!(restored.default_tabs.len(), 2);
    assert_eq!(restored.active_area(), 0);
}

#[test]
fn legacy_studio_blob_still_restores_as_legacy_named_space() {
    // Hand-built pre-F1 blob (existing test fixture, core/mod.rs ~2001):
    // restores with spaces[0].name == "Studio", legacy_global == true,
    // space_key_of_tab == "" — UNCHANGED expectations, must pass as-is.
}
```

- [ ] **Step 2: Run to verify failure** (first test fails; second already passes — it is the regression guard).

- [ ] **Step 3: Implement** the encoding decided by the rule above; keep `active_space` in the blob as the **area** index and remap on restore. Split-tree remap (`id_map`) must cover default-area tab ids too.

- [ ] **Step 4: Gate + commit** (`refactor(core): persist default area in session blob`).

---

### Task 3: Core tab filing operations

**Files:**
- Modify: `prototype/tessera-browser/src/core/mod.rs`
- Test: core tests in same file

**Interfaces:**
- Produces (consumed by Task 4):
  - `pub fn move_tab_to_area(&mut self, tab_id: u64, target_area: usize) -> bool` — moves the tab object (history, title, zoom, pinned preserved); false for: unknown tab/area, private tab, target == containing area, or source area would be left empty (named Spaces keep the seed invariant by *also* moving-replacing: if source is a named Space with 1 tab, the move is refused — state this in the doc comment; default area never empties the same way because close-replacement logic applies... decide: refuse moving the last tab out of any area, message surfaces in UI toast).
  - `pub fn open_tab_in_area(&mut self, url: String, target_area: usize, private: bool) -> Option<u64>` — new tab directly in target area (link filing); does not switch active area unless target == active area (link opens are background unless user is looking at that area — pin: never switch away from the user's current area on link filing).
  - Split-tree interaction: `remove_from_split(tab_id)` on move-out (existing helper).
  - Active-tab fixups in both areas follow `close_tab_by_id`'s existing index rules.

- [ ] **Step 1: Write failing tests** — one per Review Focus case 4 + 5:

```rust
#[test] fn move_tab_between_default_and_named_preserves_history() { /* … */ }
#[test] fn move_last_tab_out_of_named_space_is_refused() { /* … */ }
#[test] fn move_pinned_tab_keeps_pin_and_essentials_slot() { /* … */ }
#[test] fn move_tab_in_split_removes_leaf() { /* … */ }
#[test] fn move_private_tab_is_refused() { /* … */ }
#[test] fn open_tab_in_named_area_keeps_active_area_and_privacy() { /* … */ }
#[test] fn moved_tab_keeps_global_key_in_default_area() { /* space_key_of_tab == "" after move to default; id:<n> after move to named */ }
```

- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** both operations; wire `remove_from_split` + dirty-marking conventions of neighboring mutators.
- [ ] **Step 4: Gate + commit** (`feat(core): move/open tabs in a target area (tab filing)`).

---

### Task 4: GPUI filing surfaces — context menus + drag onto dots

**Files:**
- Modify: `prototype/tessera-gpui/src/shell/mod.rs` (context-menu rows + `run_context_menu_choice`, `OpenLink` no-op at line ~2463)
- Modify: `prototype/tessera-gpui/src/shell/sidebar.rs` (tab rows ~408-490, footer dots ~654-705)
- Modify: `prototype/tessera-gpui/src/shell/dialogs.rs` (menu rendering, if submenu needs a home)
- Test: shell tests in `mod.rs`

**Interfaces:**
- Consumes: Task 3's `move_tab_to_area` / `open_tab_in_area`; gpui drag API (`on_drag`, `on_drop` — signatures per gpui 0.3.0 `elements/div.rs:638/591`; payload type = newtype `DraggedTab(pub u64)` defined in `sidebar.rs`).
- Produces:
  - Tab-row context rows (page context menu with `tab_id` known): "Add to workspace ▸" expanding to one row per named area + "Default tabs" row — implementation choice in Step 3: flat extra rows when areas ≤ 8, submenu otherwise (state the threshold; no submenu primitive exists today, flat rows following `context_menu_rows` shape are the default).
  - Link rows: "Open link here" (existing behavior fixed: actually opens via `new_tab_with_url`) + "Open link in workspace ▸" rows per area via `open_tab_in_area`, privacy inherited from source tab.
  - Drag: tab rows `.on_drag` with `DraggedTab(tab_id)`; footer dots `.on_drop` → `move_tab_to_area` + toast on refusal (reason string from core return — bool today; extend to `Result<(), &'static str>` in Task 3 if toasts need reasons — decide in Task 3, not here).

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn tab_menu_lists_target_areas_including_default() { /* rows contain per-area entries */ }
#[test] fn open_link_in_workspace_uses_source_privacy() { /* private source → private target tab */ }
#[test] fn drop_tab_on_dot_moves_and_marks_dirty() { /* shell-level: invoke the drop handler path */ }
#[test] fn file_refusal_shows_toast_and_keeps_tab() { /* last-tab move refused */ }
```

- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement** menu rows + handlers + drag/drop; reconcile engine after every successful file (context key change must reach CEF via existing `sync_space_keys` on next reconcile — verify the moved tab's browser re-registers in the new context; a live browser keeps its creation context per engine rules, so filing a *live* tab changes where its next reload/new-window lands — UX copy must not overpromise).
- [ ] **Step 4: Gate + commit** (`feat(gpui): file tabs/links into workspaces via menu + drag`).

---

### Task 5: Sidebar/welcome/Settings surfaces for zero-workspace

**Files:**
- Modify: `prototype/tessera-gpui/src/shell/sidebar.rs` (space label row ~362-375, dots ~654-705)
- Modify: `prototype/tessera-gpui/src/shell/pages.rs` (Spaces settings ~693-907, new-tab links ~977-1001)
- Modify: `prototype/tessera-gpui/src/shell/welcome.rs` (**no workspace prompt added** — verify copy doesn't mention premade Spaces; re-run surface unchanged)
- Modify: `CONTEXT.md`, `README.md` (Spaces rows)
- Test: shell tests

**Interfaces:**
- Consumes: Tasks 1-4.
- Produces: UI truth — default area rendered without a name and without delete affordances; named-area dots only when areas exist; `+` (existing `space-add`, sidebar.rs:688-705) remains the only creation path and needs **no welcome hook**; Settings → Spaces gains a "Default tabs (not a workspace)" read-only row when named areas exist (count only, no rename/delete).

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn zero_workspace_sidebar_shows_default_without_space_label() { /* … */ }
#[test] fn settings_spaces_lists_default_readonly_row() { /* … */ }
#[test] fn deleting_last_named_space_returns_to_default_area() { /* … */ }
#[test] fn switch_to_default_area_selects_default_tab() { /* … */ }
```

- [ ] **Step 2: Run to verify failure.**
- [ ] **Step 3: Implement:** label row suppressed for default (or "Tabs" — pick "Tabs" only if the owner-visible empty space looks broken in live check; default decision: suppress); dots: home-position marker for default + named dots; `switch_space` call sites audited for the area-index remap (footer dots, new-tab links, Settings rows, keyboard cycle if any); delete-last-named lands on default; docs updated (CONTEXT "What exists now" Spaces bullet, README Tabs row + limits).
- [ ] **Step 4: Gate + isolated live check** (fresh temp profile: zero workspaces at first paint, `+` creates named workspace, file a tab in/out, restart → round-trip; existing-profile smoke with a copied profile dir: Studio/Research/Personal untouched, default area present and empty-but-usable).
- [ ] **Step 5: Commit + push both branches** (`feat(gpui+core): optional workspaces — start at zero in default area`).

---

## Sequencing with Slice A

Slice A (borderless window plan) is independent of this plan's file set except `sidebar.rs` header/dots and `lib.rs` — as long as A lands first (owner's choice), B's Task 4/5 edits apply cleanly on top. No combined mega-branch.

## Self-review notes

- Spec coverage: zero premade (T1 starter), default area (T1/T2), `+` on-demand naming (existing editor, T5 surfaces only), file open tabs (T3+T4 drag/menu), file links (T3+T4), existing profiles untouched (T2 guard test), no welcome workspace prompt (T5 verification step).
- The `active_space` field keeps its name but changes meaning to active-area index — flagged explicitly in T1 Interfaces so call-site audit in T5 is mechanical, not rediscovered.
- Open decisions are pinned to their owning task with a default + tie-break rule (blob v3-vs-v4 in T2; flat rows vs submenu in T4; label suppression in T5) rather than left as TBDs.
