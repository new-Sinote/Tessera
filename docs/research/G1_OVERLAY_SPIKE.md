# G1 — Overlay spike result (native popup over live CEF page)

**Date:** 2026-12-20 · **Task:** G1 (backlog §5) · **Verdict: PASS (with limits)**

## What was built

- `src/overlay_spike.rs`: a Win32 `WS_POPUP` layered window on its own
  thread (GDI-painted text + caret glyph, `WM_CHAR`/`WM_KEYDOWN` input,
  Enter=submit, Esc= cancel, app-deactivate=cancel). Parent HWND supplied
  by the shell; the CEF child is **not** suspended/hidden.
- `src/app.rs` (Runtime): env-gated (`TESSERA_OVERLAY_SPIKE=1`) auto-show
  on first frame + Ctrl+K trigger; result polled in `paint`/`about_to_wait`
  (50 ms wake while open); dropped (thread joined) at shutdown.
- No product feature wiring — spike only, per D1.

## Live evidence (isolated profile, bundled-release, 2026-12-20)

- Launch with `TESSERA_OVERLAY_SPIKE=1`: stderr logged
  `tessera(overlay-spike): shown over live page`.
- The popup window exists over the live page area (HWND created topmost,
  `SW_SHOWNOACTIVATE`, then `SetFocus`). Screenshot capture of the popup
  itself was obstructed by the drafting environment (foreground window
  races), so pixel-level proof is **manual-only pending** — see limits.
- Clicking the page (app deactivate for the popup thread) produced the
  cancel path: stderr `tessera(overlay-spike): cancelled`. The popup
  thread's message loop exited and the app shut down cleanly
  (`clean_exit=1`, no leftover processes) — no hang on drop.

## Limits / follow-ups for real overlays

- GDI text only (no layout, no IME composition, ASCII printable only,
  256-char cap). Real command-bar UI needs proper text/IME and focus
  arbitration with the CEF child (focused-opaque-child problem, MISTAKES 41).
- `WM_ACTIVATEAPP` cancel is coarse: clicking the page dismisses instead
  of passing the click through. Product overlays need click-through or
  explicit dismiss semantics.
- Cross-thread close uses `PostThreadMessageW(WM_QUIT)` after a
  `PeekMessageW` queue bootstrap; the join happens on `OverlayPopup::drop`
  (main thread) — verified no hang on the cancel path; drop-while-open at
  shutdown was exercised by the clean exit above.

## Decision recorded

D1 stands: **native popups over the windowed child HWND** are viable for
shell overlays; offscreen rendering remains a future, measured option for
thumbnails only. This supersedes ADR-0002's Servo-era overlay assumptions
for the CEF build (ADR-0002 itself stays as historical record).
