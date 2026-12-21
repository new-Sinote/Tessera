> **EXECUTED / SUPERSEDED.** This spike plan was executed; the GPUI shell shipped. Retained as the dated plan record.

# Tessera GPUI Spike Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build an isolated GPUI Kit shell prototype modeled on Orbit's sidebar-first layout while preserving Tessera's existing CEF 158 engine and proving live navigation, focus, IME, resize, and shutdown on Windows.

**Architecture:** Create `prototype/tessera-gpui` as a separate spike crate. Generalize the existing CEF engine constructor to accept a parent HWND directly, then drive it from a GPUI-owned top-level window. The GPUI shell owns Tessera's `Session`, omnibox input entity, sidebar state, and content-rect tracking; it calls existing reconcile/navigation APIs in physical pixels. The current egui application remains untouched until the spike passes.

**Tech Stack:** Rust 2021, `gpui-kit = 1.0.0`, `gpui-component = 1.0.0`, existing Tessera `core`/`engine`, CEF `158.1.1`, Windows HWND child windows.

**Spec:** `docs/superpowers/specs/2026-12-20-tessera-gpui-spike-design.md`

## Global Constraints

- Tessera remains CEF-only; do not introduce WebView2.
- Do not copy Orbit source code or assets; reimplement only the observed layout/interaction pattern.
- Keep the current egui shell buildable and unchanged until the spike exit criteria pass.
- Use semantic GPUI Kit theme tokens; raw colors only in the Tessera theme definition.
- Visual identity for the spike follows Orbit's glass language (translucent surfaces, system light/dark, Space-tinted backdrop). Do not carry Tessera's Pure Black palette into the GPUI spike.
- Preserve CEF invariants: API pin before CEF calls, helper preflight before window/event-loop creation, UI-thread task posting, one child HWND per visible pane, physical-pixel bounds, and the existing shutdown sequence.
- Use stable domain IDs for repeated GPUI elements; never use list indexes as identity.

## Review Focus

- GPUI window handle unavailable or not Win32: startup must fail with a clear error and must not initialize CEF against the wrong parent.
- Content rect changes during resize/DPI transitions: CEF child must track without covering shell chrome or leaving stale bounds.
- Focus races between GPUI input, page, and dialogs: page keyboard must be surrendered whenever a GPUI text field/dialog owns focus and restored only by explicit submit/click/tab-switch paths.
- IME composition in the omnibox: composing text must not submit, navigate, or lose the parent window focus state.
- Window close while a page/dialog is active: engine shutdown must complete without orphaned CEF helper processes.

---

### Task 1: Generalize the CEF engine parent-window seam

**Files:**
- Modify: `prototype/tessera-browser/src/engine/cef.rs`
- Modify: `prototype/tessera-browser/src/engine/mod.rs`
- Test: `prototype/tessera-browser/src/engine/mod.rs` (existing tests only; no new CEF integration test in this task)

**Interfaces:**
- Consumes: `UiWaker`, existing `CefEngine::new(Rc<Window>, UiWaker)`.
- Produces: `CefEngine::with_parent_hwnd(parent_hwnd: isize, waker: UiWaker) -> Result<Self, String>` and `Engine::with_parent_hwnd(parent_hwnd: isize, waker: &UiWaker) -> Result<Self, String>`. Existing `CefEngine::new` and `Engine::new` remain and delegate to the HWND constructor after extracting the Win32 handle from the winit window.

- [ ] **Step 1: Add a focused constructor test for invalid parent handles**

Add a unit test near the existing engine tests asserting the new constructor returns `Err` for `parent_hwnd == 0` without touching CEF globals. If constructing the full engine in a unit test would initialize CEF, gate the test to only call a small validation helper extracted for this purpose: `fn validate_parent_hwnd(parent_hwnd: isize) -> Result<(), String>`.

- [ ] **Step 2: Run the focused test and verify it fails**

Run: `cargo test --offline engine::tests::`
Expected: FAIL because `with_parent_hwnd` / `validate_parent_hwnd` does not exist yet.

- [ ] **Step 3: Implement the HWND constructor seam**

In `cef.rs`, extract validation and HWND-based construction from `CefEngine::new`. Keep the single-engine debug guard, `CefState` creation, and `ensure_initialized(&state)` ordering unchanged. The winit constructor extracts `RawWindowHandle::Win32` and delegates. In `engine/mod.rs`, add the facade constructor and keep the existing winit constructor delegating to `CefEngine::new`.

- [ ] **Step 4: Run the engine tests**

Run: `cargo test --offline engine::tests::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add prototype/tessera-browser/src/engine/cef.rs prototype/tessera-browser/src/engine/mod.rs
git commit -m "F16: add HWND-based CEF engine constructor for GPUI host"
```

### Task 2: Scaffold the isolated GPUI spike crate

**Files:**
- Create: `prototype/tessera-gpui/Cargo.toml`
- Create: `prototype/tessera-gpui/src/main.rs`
- Create: `prototype/tessera-gpui/src/theme.rs`
- Create: `prototype/tessera-gpui/src/assets.rs`

**Interfaces:**
- Consumes: `gpui-kit = 1.0.0`, `gpui-component = 1.0.0`, Tessera library crate via path dependency.
- Produces: a compilable GPUI Kit application binary named `tessera-gpui-spike` with an empty shell view and Orbit-glass theme registration.

- [ ] **Step 1: Check dependency versions with Cargo**

Run: `cargo info gpui-kit` and `cargo info gpui` from `prototype/tessera-browser`.
Expected: `gpui-kit 1.0.0` and GPUI `0.3.0` are available; record the exact versions in the spike crate manifest.

- [ ] **Step 2: Create the spike manifest and entry point**

Create the crate with `gpui-kit` default component/assets features. `main.rs` must call Tessera's existing helper preflight before creating any GPUI window, then call `gpui_kit::init(cx)` before opening the window. Register Geist font bytes from the existing Tessera assets if GPUI exposes a font-registration API in the pinned version; otherwise record the fallback in code comments and continue with the default font for the spike.

- [ ] **Step 3: Define the Orbit-style glass GPUI theme**

Define light and dark GPUI Kit themes from the observed Orbit palette roles (translucent glass surfaces, near-opaque menu ground, hairline stroke, top-edge highlight, restrained shadow, dim/faint text tiers, neutral selection wash, Space-tinted backdrop where cheap to wire). Keep raw color values only in `theme.rs`. Do not port Tessera's Pure Black token ramp.

- [ ] **Step 4: Verify the empty shell builds**

Run: `cargo build` in `prototype/tessera-gpui` after loading vcvars and clearing proxy variables.
Expected: PASS with no warnings treated as errors by the spike crate.

- [ ] **Step 5: Commit**

```bash
git add prototype/tessera-gpui/Cargo.toml prototype/tessera-gpui/src/main.rs prototype/tessera-gpui/src/theme.rs prototype/tessera-gpui/src/assets.rs
git commit -m "GPUI: scaffold isolated Tessera GPUI spike"
```

### Task 3: Build the Orbit-pattern shell frame and session wiring

**Files:**
- Create: `prototype/tessera-gpui/src/shell.rs`
- Modify: `prototype/tessera-gpui/src/main.rs`

**Interfaces:**
- Consumes: `Session::starter()`, `Session::active_tab()`, `Session::new_tab()`, `Session::close_tab_by_id(usize)` equivalents via existing public APIs, `Engine::with_parent_hwnd(isize, &UiWaker)`, GPUI `Entity<InputState>` from `gpui_component::input`.
- Produces: `BrowserShell` entity with `sidebar_visible: bool`, `session: Session`, `engine: Engine`, `omnibox: Entity<InputState>`, and a `content_bounds: Option<Bounds<Pixels>>` updated from layout/prepaint.

- [ ] **Step 1: Write shell-state tests for tab/space actions**

Add unit tests in `shell.rs` for: toggling the sidebar does not change the active tab; activating a tab row selects that tab; closing the active tab follows existing `Session` replacement semantics; submitting an omnibox string uses `parse_omnibox` and updates the active tab URL.

- [ ] **Step 2: Run the shell-state tests and verify they fail**

Run: `cargo test` in `prototype/tessera-gpui`.
Expected: FAIL because `BrowserShell` does not exist.

- [ ] **Step 3: Implement the shell frame**

Render: left sidebar (toggle, Space rows, vertical tab rows, new-tab button), top drag strip with back/forward/reload icon buttons, address pill, and a flexible rounded page area. The page area must expose its laid-out bounds through a GPUI element prepaint/layout callback or an equivalent measured-bounds mechanism available in the pinned GPUI version. Internal `tessera://` pages render a GPUI placeholder surface instead of a CEF pane.

- [ ] **Step 4: Wire session actions**

Tab activation, Space switching, new/close tab, back/forward/reload, and omnibox submit must call existing `Session` methods and then notify. After every session mutation, call the engine reconcile helper with valid tab IDs, the active `(id, url)` pair, and pane specs derived from the latest content bounds and window scale factor.

- [ ] **Step 5: Run tests**

Run: `cargo test` in `prototype/tessera-gpui` and `cargo test --offline` in `prototype/tessera-browser`.
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add prototype/tessera-gpui/src/main.rs prototype/tessera-gpui/src/shell.rs
git commit -m "GPUI: add Orbit-pattern shell frame wired to Tessera session"
```

### Task 4: Prove live CEF embedding, focus, and IME

**Files:**
- Modify: `prototype/tessera-gpui/src/shell.rs`
- Modify: `prototype/tessera-gpui/src/main.rs`

**Interfaces:**
- Consumes: Task 3 `BrowserShell`, Task 1 `Engine::with_parent_hwnd`, existing `UiWaker` event delivery, GPUI window handle access.
- Produces: a live spike build path (plain binary or sandbox bundle, recorded in `docs/research/GPUI_UI_REPLICATION.md`) that loads a real HTTPS page in the CEF child window.

- [ ] **Step 1: Add focus/IME state tests**

Add tests for the shell's focus-transfer helper: focusing the omnibox marks chrome ownership; submitting marks page ownership; opening a dialog marks chrome ownership; dismissing it restores the prior owner only when the prior owner was the page.

- [ ] **Step 2: Implement GPUI↔CEF focus transfer**

On omnibox focus, surrender page keyboard ownership. On submit, call the existing address-submitted focus path. On page click (detected via GPUI focus loss to the native child or explicit content-area mouse handling), mark page ownership. Dialog open/close must use the same explicit restore rules as the egui shell.

- [ ] **Step 3: Build the spike in the intended CEF mode**

Run the crate build with the same feature selection intended for production (sandbox bundle if the existing bundle script can target the spike DLL; otherwise document the plain-binary limitation explicitly). The check is not complete on a plain binary alone if production will ship the sandbox bundle.

- [ ] **Step 4: Perform the isolated live check**

Launch with a temporary `LOCALAPPDATA`. Verify: window appears; HTTPS page loads; address navigation, Back/Forward/Reload work; tab create/close/switch and Space switch work; resize tracks the page area; CJK IME composition works in the omnibox; Ctrl+L focuses/selects the omnibox; closing the window leaves no Tessera/CEF processes.

- [ ] **Step 5: Record the outcome**

Append the dated result, exact build mode, and any failed check to `docs/research/GPUI_UI_REPLICATION.md`. If a check fails, stop and do not proceed to Task 5.

- [ ] **Step 6: Commit**

```bash
git add prototype/tessera-gpui/src/main.rs prototype/tessera-gpui/src/shell.rs docs/research/GPUI_UI_REPLICATION.md
git commit -m "GPUI: prove CEF embedding, focus, IME, and clean shutdown in spike"
```

### Task 5: Spike report and cutover decision

**Files:**
- Modify: `docs/research/GPUI_UI_REPLICATION.md`

**Interfaces:**
- Consumes: Task 4 live-check results.
- Produces: a go/no-go record for replacing the egui shell.

- [ ] **Step 1: Write the decision record**

State PASS or FAIL for each live check from Task 4, the exact GPUI/CEF versions used, the bundle mode tested, and the smallest next step if FAIL. If PASS, list the remaining parity gaps (settings, downloads, permissions, dialogs, split view) as follow-up slices rather than starting them inside the spike.

- [ ] **Step 2: Verify the existing egui app still builds**

Run: `cargo build --offline --release` in `prototype/tessera-browser`.
Expected: PASS, proving the spike did not disturb the current shell.

- [ ] **Step 3: Commit**

```bash
git add docs/research/GPUI_UI_REPLICATION.md
git commit -m "docs: record GPUI spike result and cutover decision"
```
