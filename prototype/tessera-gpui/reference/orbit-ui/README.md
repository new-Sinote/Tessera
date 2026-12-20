# Orbit UI reference snapshot (NOT compiled)

Verbatim copy of Orbit's GPUI browser-shell UI source, imported
2026-12-21 at the owner's direction ("import Orbit's GPUI UI source
into `prototype/tessera-gpui`").

- **Source snapshot:** `C:\Users\Me\Downloads\orbit-main\app\src`
  (read-only source; this directory is the import)
- **Contents:** 11 files / 12,242 lines — `style.rs`,
  `window_chrome.rs`, `text_input.rs`, `command_bar.rs`,
  `browser.rs`, `actions.rs`, `assets.rs`, and
  `browser/{downloads_ui,page_ui,shared,pages}.rs`, unchanged.
- **License ruling (owner, 2026-12-21):** Orbit's top-level
  `LICENSE` ("Free of Use Fully") is authoritative for this local
  snapshot; the snapshot's stale Cargo `GPL-3.0-only` metadata is
  outdated and does not govern this import.
- **Status: reference only — this tree is outside `src/`, is not
  compiled, and must never be wired into the spike crate as-is.**
  Orbit's engine seam differs from Tessera's: the snapshot renders
  pages via macOS CEF OSR (Windows: WebView2/wry child HWND),
  while Tessera keeps its pinned CEF 158 windowed child HWND under
  a GPUI-owned parent on Windows (`tessera-cef-integration`).
  Orbit-only subsystems (agent tools, extensions store, meeting,
  sync/sharing) are deliberately not imported: Tessera has no
  AI/agent/MCP product features by product rule.
- **Live ports:** patterns from this snapshot are adapted onto
  Tessera's `Session`/`Engine` APIs in `../../src/shell.rs`
  (sidebar Pinned/Today sections, per-Space tint backdrop, toast
  strip, sidebar download rows, find bar, omnibox suggestions).
  Each port keeps Tessera's focus/bounds/shutdown contracts; the
  spike verdict in `docs/research/GPUI_UI_REPLICATION.md` §9
  (CONDITIONAL NO-GO for cutover) is unchanged by this import.
