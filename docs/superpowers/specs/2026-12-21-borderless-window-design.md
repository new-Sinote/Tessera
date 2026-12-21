# Borderless window + custom controls (Slice A) — design

Date: 2026-12-21 · Status: approved direction (owner picked slice A first)

## Intent and why

The GPUI shell currently opens with `titlebar: Some(TitlebarOptions { title: "Tessera" })`
(`prototype/tessera-gpui/src/lib.rs:113-120`), so Windows draws a native title bar
above the Zen chrome: generic placeholder icon + "Tessera" + `— □ ✕`. The design
already has zero top strip (`TOOLBAR_HEIGHT = 0.0`, sidebar flush from y=0), so the
native bar is pure duplication and visibly wrong.

Goal: no native title bar at all — GPUI-drawn custom window controls in the
existing chrome, with the OS behaviors (drag, double-click maximize, snap layouts,
minimize-to-taskbar) preserved exactly.

## Approach (Tarn-proven pattern, already in-tree as reference)

Tarn's shipping Windows pattern (`reference/tarn-ui/src/ui/controls.rs:591-619`,
`app/toolbar.rs:58-59`, `app/shared.rs:624-635`):

- Window opened with `titlebar: None`.
- Min/Max/Close buttons are plain GPUI divs tagged
  `.window_control_area(WindowControlArea::Min|Max|Close)` — GPUI/Windows handles
  the actual window commands and snap-layout hover; buttons only paint glyphs
  (close turns red on hover).
- The chrome strip carries `.window_control_area(WindowControlArea::Drag)` so it
  drags the window; double-click on a drag area toggles maximize (GPUI handles
  `titlebar_double_click` semantics for drag areas).

Alternatives considered and rejected:
- **Keep native bar, just embed the icon** — rejected by owner: the bar itself
  must go.
- **Manual Win32 calls (ShowWindow/PostMessage) for min/max/close** — rejected:
  loses snap-layout integration and duplicates what `WindowControlArea` does
  natively; higher risk around the existing `on_window_should_close` shutdown
  path.

## What changes

1. **`lib.rs`**: `titlebar: None`. Acrylic `Blurred` backdrop selection is
   independent of the titlebar and stays unchanged. Window title for taskbar/
   Alt-Tab text: GPUI still has a window title internally; confirm the exact
   field that remains (`TitlebarOptions` gone → check `WindowOptions` defaults
   in the pinned gpui 0.3.0; set title if a field exists).
2. **Custom controls** in the sidebar header (right side of the 42px header row,
   after back/forward/reload) in `shell/sidebar.rs`: three 28px-height buttons
   (Minimize line, Maximize square, Close ×) with `window_control_area` tags,
   hover fills, red close hover — geometry styled to the existing header buttons.
   The header row (or its empty flex area) gets `WindowControlArea::Drag` so the
   top strip drags the window even where buttons/gaps are.
   Note: when the sidebar is hidden, `render()` draws a 32px toggle row in the
   right column — controls must remain reachable/visible there too (same header
   component reused, or controls duplicated in that row). Decide in plan:
   simplest is one shared `window_controls()` helper used by both rows.
3. **App icon embedding**: add `embed-resource = "=3.0.12"` as a build-dependency
   of `tessera-gpui` (already in `Cargo.lock` transitively at 3.0.12 — check
   pinning against the lockfile; if Cargo resolves a newer patch, accept and
   note it) + `build.rs` embedding **only** the icon group from
   `assets/app.ico` (single canonical copy at repo-root `assets/`; the GPUI-crate duplicate was removed in the 2026-12-21 cleanup).
   No manifest, no version strings. This serves taskbar / Alt-Tab / Explorer /
   system-menu icon now that the title-bar icon surface is gone.
4. **Docs**: `CONTEXT.md` + README "Window and chrome" row updated (native bar →
   borderless custom controls).

## Invariants / non-goals

- Close must still flow through the existing `on_window_should_close` →
  shutdown flush → CEF teardown path (`shell/mod.rs` WM_CLOSE handling).
  `WindowControlArea::Close` produces the same close request; verify no bypass.
- No `unsafe` added in the shell (`#![deny(unsafe_code)]` stays). `build.rs` is
  build-script code; keep it minimal and safe.
- No changes to CEF child-HWND layout, density metrics, or page-card geometry.
  (If the thin light line under the old bar persists after the bar is gone, it
  belongs to the known CEF-corner-overhang item — separate slice, not this one.)
- Sidebar-hidden mode keeps a working drag area and controls.

## Verification

- Both crates: `cargo fmt --check`, `cargo clippy --offline --all-targets -- -D warnings`,
  `cargo test --offline` (expect 188 browser + 87 GPUI, plus any new unit tests),
  release builds.
- Live isolated-profile launch (`$env:LOCALAPPDATA=<temp>`): no native bar;
  drag moves window; double-click drag area maximizes/restores; hover over
  maximize shows snap-layout popup; minimize lands on taskbar with the T icon;
  Alt-Tab/Explorer show the T icon; custom ✕ exits cleanly (exit 0, no leftover
  helpers); sidebar-hidden mode still draggable with controls reachable.
- Unit tests: header controls exist in both sidebar-visible and -hidden renders
  (element-tree presence, following existing shell test patterns); drag-area
  tagging helper if extracted.

## Out of scope (queued after this)

- Slice B: zero-workspace model (fresh installs start with no named Spaces +
  default area; `+` creates/names on demand; menu+drag tab/link filing).
- Shields UI, copy-clean link, letterbox wiring, `tessera://engine` diagnostics,
  permission-host wiring.
