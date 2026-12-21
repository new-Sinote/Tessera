# Borderless Window + Custom Controls Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remove the native Windows title bar from the GPUI shell, draw custom Minimize/Maximize/Close controls with a drag region in the existing chrome, and embed the app icon so taskbar/Alt-Tab/Explorer show the T mark.

**Architecture:** `TitlebarOptions { appears_transparent: true }` (verified in gpui-platform-windows 0.3.0: `hide_title_bar` defaults true when titlebar is `None`, and `appears_transparent` hides the bar while `title` still feeds `SetWindowTextW` at creation). Custom buttons are plain divs tagged `.window_control_area(WindowControlArea::Min|Max|Close)`; the header strip carries `WindowControlArea::Drag`. GPUI's `WM_NCHITTEST` handler maps those tags to `HTCAPTION/HTCLOSE/HTMAXBUTTON/HTMINBUTTON`, so drag, double-click maximize, and snap layouts are native OS behavior — no manual Win32, no new `unsafe` in the shell. Icon embedding is a build-script-only resource (`embed-resource` 3.0.12, already in lockfile transitively).

**Tech Stack:** Rust, gpui 0.3.0 / gpui-kit 1.0.0 (pinned), `embed-resource =3.0.12` (build-dependency, offline-cached), MSVC toolchain.

**Spec:** `docs/superpowers/specs/2026-12-21-borderless-window-design.md`

## Global Constraints

- `#![deny(unsafe_code)]` stays in the shell lib root; no new `unsafe` anywhere in `tessera-gpui/src`. `build.rs` is safe build code only.
- No runtime `.unwrap()`/`.expect()` outside tests (existing documented exceptions unchanged).
- Only dependency added: `embed-resource = "=3.0.12"` as `[build-dependencies]` (already resolved in `Cargo.lock` at 3.0.12 transitively — confirm no version drift in the lockfile diff; if Cargo bumps it, stop and note it in the commit).
- Density contract untouched: `tab_row` 28.0 (Compact) < 36.0 (Comfortable), `sidebar_title` 12.0 < 13.0, `toolbar == 0.0` both modes; `TOOLBAR_HEIGHT = 0.0`.
- Close must flow through the existing `on_window_should_close` → session flush → CEF teardown path (`shell/mod.rs` WM_CLOSE handling). `WindowControlArea::Close` produces the same OS close request; verify, don't bypass.
- Acrylic `Blurred` remains the default backdrop (`TESSERA_BACKDROP` comparisons unchanged).
- Every task ends with the full gate from the crate root(s) it touched:
  `cargo fmt --check` · `cargo clippy --offline --all-targets -- -D warnings` · `cargo test --offline` · `cargo build --offline --release`
  (MSVC env loaded via `vcvars64.bat`, proxy vars cleared). Current baseline: browser 188/188, GPUI 87/87.
- Branch: `agent/overnight-2026-12-20`. Commit + push per task. Never disturb the user's running profile — isolated launches use `$env:LOCALAPPDATA=<temp>`.

## Review Focus

1. **Taskbar/Alt-Tab title goes blank** — with a hidden titlebar, a careless change (e.g. `titlebar: None`) leaves `SetWindowTextW("")`, so the taskbar shows an empty label. Expected: still "Tessera". Pinned by Task 1's options construction + live check.
2. **Drag region swallows header button clicks** — if `WindowControlArea::Drag` covers the menu/toggle/back/forward/reload buttons, those stop working. Expected: buttons win; only empty strip area drags. Pinned by Task 2 placement + live click check.
3. **Sidebar-hidden mode loses controls entirely** — the right column's 32px row has no Min/Max/Close today (native bar provided them). Expected: controls present and functional with sidebar hidden. Pinned by Task 2 (shared helper) + Task 4 live check.
4. **Close bypasses graceful shutdown** — a custom close handler wired wrong could skip the session flush/CEF teardown. Expected: identical exit behavior to the native ✕. Pinned by Task 4 live clean-exit check (exit 0, no leftover helpers, `clean_exit=1`).
5. **Maximized window clips controls** — full-width header controls can run under the screen edge when maximized. Expected: all three buttons fully visible/clickable maximized. Pinned by Task 4 live check.
6. **Relic DB poison / stale exe lock** — not applicable to code, but: release build fails with "Access is denied" if a Tessera instance holds the exe. Expected: close running instance before rebuilding; never force-kill the user's profile.

---

### Task 1: Hidden native titlebar, title preserved

**Files:**
- Modify: `prototype/tessera-gpui/src/lib.rs` (WindowOptions construction, ~lines 113-120)
- Test: `prototype/tessera-gpui/src/lib.rs` (unit test next to existing tests, if any; otherwise a small `#[cfg(test)]` module in lib.rs)

**Interfaces:**
- Consumes: `gpui_kit::{TitlebarOptions, WindowOptions}` (already imported).
- Produces: `fn main_window_options(backdrop: WindowBackgroundAppearance) -> WindowOptions` — extracted so the titlebar shape is unit-testable without opening a window. Later tasks consume this unchanged.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn main_window_keeps_title_but_hides_native_bar() {
    let options = main_window_options(WindowBackgroundAppearance::Blurred);
    let titlebar = options.titlebar.expect("titlebar options present");
    assert!(titlebar.appears_transparent, "native bar must be hidden");
    assert_eq!(titlebar.title.as_deref(), Some("Tessera"), "taskbar label preserved");
}
```

(`TitlebarOptions` fields are `pub` in gpui 0.3.0 — verified. If `WindowOptions` fields are not directly readable in this pin, assert on the extracted builder's return via a small local struct instead and note the deviation in the commit.)

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --offline main_window_keeps_title` (from `prototype/tessera-gpui`)
Expected: FAIL — `main_window_options` not defined / native bar still shown.

- [ ] **Step 3: Implement `main_window_options` in `prototype/tessera-gpui/src/lib.rs`**

Change the options construction to:

```rust
fn main_window_options(backdrop: WindowBackgroundAppearance) -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Tessera".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_background: backdrop,
        ..Default::default()
    }
}
```

and call it from `run()`. (Verified against gpui-platform-windows 0.3.0 `window.rs:487-498`: `hide_title_bar` derives from `appears_transparent`; `window_name` comes from `titlebar.title` regardless.)

- [ ] **Step 4: Run test + full GPUI gate**

Run: `cargo test --offline` then fmt/clippy/build per Global Constraints.
Expected: new test PASS; suite 88/88 GPUI; clippy clean.

- [ ] **Step 5: Commit**

```bash
git add prototype/tessera-gpui/src/lib.rs
git commit -m "feat(gpui): hide native title bar, keep Tessera window title"
git push origin agent/overnight-2026-12-20
```

---

### Task 2: Custom window controls + drag region in chrome

**Files:**
- Modify: `prototype/tessera-gpui/src/shell/sidebar.rs` (header row, lines 47-117)
- Modify: `prototype/tessera-gpui/src/shell/mod.rs` (sidebar-hidden 32px row, lines 3425-3444)
- Modify: `prototype/tessera-gpui/src/shell/toolbar.rs` (shared button frame) or `theme.rs` (control metrics) — pick in Step 3, one home only.
- Test: shell tests in `prototype/tessera-gpui/src/shell/mod.rs` (existing `#[cfg(test)]` suite)

**Interfaces:**
- Consumes: `gpui_kit::WindowControlArea::{Drag, Min, Max, Close}` (re-exported via gpui-kit `pub use ::gpui::*` — verified) and `.window_control_area(area)` on divs (gpui 0.3.0 `elements/div.rs:1303`).
- Produces: `fn window_controls() -> impl IntoElement` (free fn or `BrowserShell` assoc fn — one shared helper) rendering Min/Max/Close; used by both header rows. Consumed by Task 4's live verification only (no other code).

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn header_renders_window_controls_with_drag_area() {
    // Render sidebar-visible and sidebar-hidden shells headlessly (existing
    // test harness patterns) and assert the rendered tree contains:
    // - three controls tagged Min / Max / Close
    // - the header strip tagged Drag
    // Exact assertion API follows the existing shell render tests; the
    // non-negotiable content: Min, Max, Close, Drag all present in BOTH modes.
}
```

If the headless harness cannot inspect control-area tags, extract the tag assignment into a pure helper (e.g. `fn header_control_areas() -> [WindowControlArea; 4]`) and test that, stating the limitation in the commit. Do not fake a pass.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --offline header_renders_window_controls`
Expected: FAIL — no control-area tags exist yet.

- [ ] **Step 3: Implement `window_controls()` and wire both rows**

In `sidebar.rs` header: after the reload button, append `window_controls()`; tag the header's empty flex spacer `.window_control_area(WindowControlArea::Drag)` (buttons keep their own hitboxes and win over the drag area — gpui hit-testing checks innermost tagged element first; verify in Step 5 live check). In `mod.rs` sidebar-hidden row: append the same helper at the row's right end and tag that row's spacer Drag.

Button form (follow Tarn `reference/tarn-ui/src/ui/controls.rs:591-619`, adapted to Tessera tokens): 28px height to match `HEADER_BUTTON`, glyphs via existing Lucide icons (`minus`/`square` equivalents already in `assets/icons/` — check `tarn_icon.rs` inventory; add only if missing, following the existing icon registration pattern), hover fill `theme.sidebar_accent`, close hover red (`0xC42B1C` Tarn value or theme token if one exists). No `on_click` handlers — the control area IS the handler. Add `.occlude()` only if the Tarn pattern needs it for hit-testing priority in this pin; test will tell.

- [ ] **Step 4: Run test + full GPUI gate**

Expected: new test PASS; GPUI suite green (88 + new); clippy `-D warnings` clean.

- [ ] **Step 5: Commit**

```bash
git add prototype/tessera-gpui/src/shell/sidebar.rs prototype/tessera-gpui/src/shell/mod.rs prototype/tessera-gpui/src/shell/toolbar.rs prototype/tessera-gpui/src/theme.rs
git commit -m "feat(gpui): custom min/max/close controls + drag region (no native bar)"
git push origin agent/overnight-2026-12-20
```

(Stage only files actually touched.)

---

### Task 3: Embed app icon via build script

**Files:**
- Create: `prototype/tessera-gpui/build.rs`
- Modify: `prototype/tessera-gpui/Cargo.toml` (`[build-dependencies]`)
- Modify: `prototype/tessera-gpui/Cargo.lock` (resolution only — expect embed-resource edges added under the root package, version stays 3.0.12)
- Asset (already staged): `assets/app.ico` (single canonical copy; the GPUI-crate duplicate was removed in the 2026-12-21 cleanup)

**Interfaces:**
- Consumes: `embed_resource::compile_for_everything("tessera-gpui.rc", embed_resource::NONE)` — no, use the minimal form: `embed_resource::compile("app.rc", embed_resource::NONE)` per the 3.0.12 API (`compile_for_everything` is for lib+bin coverage; this crate is cdylib + bin — the "everything" variant exists precisely for that. Use `compile_for_everything` and state why in a comment.) RC content: `1 ICON "assets/app.ico"` (icon group id 1 = main), generated from `build.rs` itself or a checked-in `app.rc` next to it — prefer checked-in `app.rc` (reviewable) + `cargo:rerun-if-changed`.
- Produces: icon group embedded in both the plain bin and the sandbox cdylib (bundle `tessera_gpui.exe` is CEF bootstrap; its icon comes from `bootstrap.exe` — **verify in Task 4** whether the bundle exe shows the T; if bootstrap's own icon wins, note it as a known bundle limitation, do not patch CEF binaries).

- [ ] **Step 1: Write the failing check (build-level, no unit test fits)**

Add to `build.rs` a `cargo:warning` guard? No — the failing check is: link a release build and inspect the exe's resource directory for RT_ICON. Pre-change expected result: no icon group (exit/record "absent"). Record the pre-change output in the task notes before editing.

Run: `cargo build --offline --release` (crate root), then inspect `target\release\tessera-gpui-spike.exe` resources with the same tool Task 4 uses (PowerShell `[System.Reflection.Assembly]::LoadFile` won't read native resources — use `mt.exe`/Resource Hacker if present, else dumpbin via VS tools, else postpone the mechanical check to Task 4's visual proof and say so).

- [ ] **Step 2: Implement**

In `Cargo.toml`:

```toml
[build-dependencies]
embed-resource = "=3.0.12"
```

`build.rs`:

```rust
fn main() {
    #[cfg(windows)]
    embed_resource::compile_for_everything("app.rc", embed_resource::NONE);
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");
}
```

`app.rc`: `1 ICON "assets/app.ico"` (path relative to crate root; embed-resource resolves relative to the rc location — verify against 3.0.12 docs in the cached source before assuming).

- [ ] **Step 3: Run + verify**

Rebuild release (both plain and `--features sandbox --lib` cdylib). Expected: builds clean; mechanical icon check now finds RT_ICON; `Cargo.lock` diff shows only edge additions at 3.0.12.

- [ ] **Step 4: Full gates + commit**

```bash
git add prototype/tessera-gpui/build.rs prototype/tessera-gpui/app.rc prototype/tessera-gpui/Cargo.toml prototype/tessera-gpui/Cargo.lock
git commit -m "feat(gpui): embed T app icon in exe resources (taskbar/Alt-Tab)"
git push origin agent/overnight-2026-12-20
```

---

### Task 4: Live verification + docs sync

**Files:**
- Modify: `CONTEXT.md` (Window/chrome + traps entries)
- Modify: `README.md` ("Window and chrome" row)

**Interfaces:**
- Consumes: Tasks 1-3 outputs. Produces: verified behavior + truthful docs.

- [ ] **Step 1: Isolated live check (plain binary)**

Close any running Tessera first (exe lock). Launch with `$env:LOCALAPPDATA=<temp-isolated>`:
- No native bar; custom controls visible top-right; **T icon + "Tessera" on taskbar**; Alt-Tab shows T.
- Drag by header empty area moves window; menu/toggle/back/forward/reload still click.
- Double-click drag area maximizes/restores; hover maximize → snap-layout popup appears and snapping works.
- Sidebar hidden (`Ctrl+B`): drag area + controls still work.
- Maximized: all controls fully visible/clickable.
- Close via custom ✕: exit 0, no leftover helper processes, `clean_exit=1` in the isolated profile DB.

- [ ] **Step 2: Isolated live check (sandbox bundle)**

Rebuild bundle (`cargo build --offline --release --features sandbox --lib` + `bundle-sandbox.ps1 -Release` with GPUI defaults). Launch bundle isolated: same chrome checks; record whether bundle exe icon is the T or CEF bootstrap's default (honest note either way — see Task 3).

- [ ] **Step 3: Docs sync**

`CONTEXT.md`: window/chrome bullet → borderless + custom controls + embedded icon; remove any "OS titlebar buttons" wording. `README.md`: "Window and chrome" row likewise. Both: note bundle-exe icon result truthfully.

- [ ] **Step 4: Final gate + commit**

Both crates full gate (fmt/clippy/test/build). Commit docs, push both branches (`main` fast-forward after agent branch, per owner-established pattern).

---

## Self-review notes

- Spec coverage: hidden bar (T1), custom controls + drag + snap (T2), icon (T3), close-path preservation (Review Focus 4 + T4), docs (T4). Nothing in the spec lacks a task.
- Type consistency: `main_window_options`, `window_controls()`, `WindowControlArea::{Min,Max,Close,Drag}` used identically across tasks.
- Open mechanical unknowns are pinned to verification steps (headless tag inspection, RC path resolution, bundle icon) instead of assumed — each says what to do if the assumption fails.
