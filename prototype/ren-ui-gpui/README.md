# ren-ui-gpui

Standalone **GPUI translation of Ren Browser's egui interface**, kept in its own
prototype folder so it does not replace or modify the shipping GPUI shell in
`prototype/tessera-gpui`.

> **This is a UI prototype, not a working browser.** There is no web engine,
> no Servo/glow/egui/winit, no network, no extension runtime, and no real page
> rendering. Pages are a clearly labelled mock card, extension buttons/popup
> are demo fixtures, and the memory readout is sample data. Every interaction
> is local to the in-memory model.

## What was translated

| Ren Browser (egui, MPL-2.0) | This crate (GPUI 0.3 / gpui-kit 1.0) |
| --- | --- |
| `src/ui/theme.rs` | `src/ui/theme.rs` — palette, HSL/lerp math, 6×6 gradient background, system Segoe fonts |
| `src/ui/icons.rs` | `src/ui/icons.rs` — 15 vector line icons + spinner via `PathBuilder` / `paint_path` / `paint_quad` |
| `src/ui/sidebar.rs` | `src/ui/sidebar.rs` — header, address bar, extension actions, Essentials grid, tab list, footer/workspace switcher |
| `src/ui/mod.rs` | `src/ui/mod.rs` + `src/ui/paint.rs` — state, palette animation, cards, toasts, layout constant parity, GPUI canvas painter and event routing |
| `src/ui/overlays.rs` | `src/ui/overlays.rs` — command bar, Extensions/Settings panels, context menus, select popup, dialogs, extension popup placeholder, toasts, tooltips |
| Ren `tabs.rs`, `session.rs`, `memory.rs` | `src/model.rs` — engine-free `Tabs`, `Tab`, `Workspace`, `Settings`, URL/search helpers |

Ren's `src/browser.rs` and `src/input.rs` were read for action/keyboard
semantics. All Servo, egui, glow and texture/blit code was removed.

## What is intentionally different (honesty notes)

- **No page engine.** The card shows a mock document and demo-control buttons
  instead of a web page. Back/Forward/Reload drive a small local history
  stack and a short simulated loading animation.
- **No textures or images.** Favicons are drawn as the vector Globe icon;
  extension icons fall back to the Puzzle icon; the extension popup is a
  labelled placeholder card.
- **Text editing is a small local field editor** (typing, Backspace/Delete,
  Left/Right/Home/End, Enter, Escape). It is not a full IME/selection text
  editor; click places the caret at the end.
- **Window controls** use native Windows `WindowControlArea` hitboxes over an
  invisible overlay (same approach as `tessera-gpui`), plus native drag strips
  for the empty sidebar header and top margin. Manual `WindowDrag` effects are
  a no-op on Windows because `gpui_platform_windows` does not implement
  `start_window_move`.
- **Custom controls** (command bar, menus, panels, sliders) are drawn on one
  GPUI canvas with manual hit regions; they are not `gpui-component` widgets.
- **Fonts** are read from `C:\Windows\Fonts` at startup (`segoeui.ttf`,
  `seguisym.ttf`) and are never bundled.
- **License**: translated code keeps Ren Browser's MPL-2.0 headers and the
  upstream license text is copied to `LICENSE`. See `PROVENANCE.md`.

## Keyboard shortcuts (local)

- `Ctrl+T` — command bar (opens in a new tab)
- `Ctrl+L` / `Alt+D` / `F6` — edit address bar (command bar in compact mode)
- `Ctrl+W` — close active tab
- `Ctrl+R` / `F5` — reload
- `Ctrl+Tab` / `Ctrl+Shift+Tab` — switch tabs
- `Ctrl+1..9` — activate tab in switch order
- `Ctrl+Shift+E` — Extensions panel
- `Ctrl+,` — Settings panel
- `Ctrl+Alt+C` — toggle compact mode
- `Alt+Left` / `Alt+Right` — back / forward
- `Ctrl+Shift+D` - pin/unpin active tab
- `Esc` — close the topmost overlay / cancel edit

## Build & verify (offline)

```powershell
cd prototype\ren-ui-gpui
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo build --offline --release
```

## Controls in the demo card

The mock page card exposes buttons for every overlay that the Ren UI had to
receive from Servo: alert dialog, prompt dialog, sign-in dialog, select popup,
extension popup, toast, and simulated page loading. Right-clicking the card
opens the page context menu; right-clicking tabs or workspace dots opens their
context menus.
