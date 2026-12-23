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
| `src/ui/theme.rs` | `src/ui/theme.rs` — Ren palette, HSL/lerp math, 6×6 gradient background; Tessera dark Zen-glass sidebar tokens/metrics and Geist/Segoe font registration |
| `src/ui/icons.rs` | `src/ui/icons.rs` — 19 vector line icons (including Tessera sidebar Ellipsis, Star, Pin, FileDown) + spinner via `PathBuilder` / `paint_path` / `paint_quad` |
| `src/ui/sidebar.rs` | `src/ui/sidebar.rs` — sidebar restyled to Tessera's Zen-glass / Tarn Solid layout (header, URL pill, extension actions, Essentials tiles, tab list, footer/dots); hit regions and actions map to Ren's local behaviors where a Tessera control has one |
| `src/ui/mod.rs` | `src/ui/mod.rs` + `src/ui/paint.rs` — state, palette animation, cards, toasts, GPUI canvas painter and event routing (sidebar geometry follows Tessera metrics, not Ren's) |
| `src/ui/overlays.rs` | `src/ui/overlays.rs` — command bar, Extensions/Settings panels, context menus, select popup, dialogs, extension popup placeholder, toasts, tooltips |
| Ren `tabs.rs`, `session.rs`, `memory.rs` | `src/model.rs` — engine-free `Tabs`, `Tab`, `Workspace`, `Settings`, URL/search helpers |

Ren's `src/browser.rs` and `src/input.rs` were read for action/keyboard
semantics. All Servo, egui, glow and texture/blit code was removed.

## What is intentionally different (honesty notes)

- **No page engine.** The card shows a mock document and demo-control buttons
  instead of a web page. Back/Forward/Reload drive a small local history
  stack and a short simulated loading animation.
- **No textures or images.** Essentials tiles show the tab title's initial
  letter and tabs use a Space-tinted initial tile or loading glyph; extension
  icons fall back to the Puzzle icon; the extension popup is a labelled
  placeholder card.
- **Sidebar restyled, rest kept Ren-styled.** Only the sidebar adopts Tessera's
  dark Zen-glass / Tarn Solid design system (271 px flush column or 263 px
  opaque tinted compact panel, 42 px header, 36 px URL pill, 37 px Essentials
  tiles, 36 px tab rows, 38 px footer with Amber/Teal/Violet workspace dots).
  The page card, gradient, overlays, dialogs and panels keep Ren's palette.
  Sidebar affordances map to existing local behavior: Ellipsis and footer gear
  toggle Settings; Back/Forward/Reload drive local history; Shield shows the
  fixture's blocked-request count and a local notice; Star (bookmarks) and
  Downloads show honest local-prototype notices; Space dots switch/toggle
  workspaces; extension action buttons remain a fixture row after the URL pill.
  The Ren memory readout and footer puzzle button are intentionally replaced by
  the Tessera footer (the memory readout setting and formatter remain in
  Settings and tests for parity).
- **Text editing is a small local field editor** (typing, Backspace/Delete,
  Left/Right/Home/End, Enter, Escape). It is not a full IME/selection text
  editor; click places the caret at the end.
- **Window backdrop (Acrylic).** The window opens on the OS Acrylic backdrop
  (`WindowBackgroundAppearance::Blurred`, like shipping Tessera) so the
  translucent sidebar/card glass blurs whatever is behind it; `TESSERA_BACKDROP=opaque|mica|mica-alt`
  switches modes for comparison. In glass mode nothing paints the full-window
  ground (the backdrop shows through); opaque mode keeps Ren's painted
  gradient ground. Over a bright wallpaper the dark sidebar text loses
  contrast in glass mode — same as shipping Tessera; use `=opaque` for solid.
- **Window controls** use native Windows `WindowControlArea` hitboxes (24 px
  wide inside the width-capped sidebar header) over an overlay, plus a native
  drag strip for the empty header span between the button groups. Manual
  `WindowDrag` effects are a no-op on Windows because `gpui_platform_windows`
  does not implement `start_window_move`.
- **Custom controls** (command bar, menus, panels, sliders) are drawn on one
  GPUI canvas with manual hit regions; they are not `gpui-component` widgets.
- **Fonts.** The restyled sidebar uses the bundled Geist Regular/Medium/SemiBold
  fonts (`assets/fonts/`, SIL OFL 1.1, `assets/fonts/LICENSE.txt` and
  `assets/fonts/OFL.txt`), embedded at compile time. The untouched Ren surfaces keep reading `segoeui.ttf` and
  `seguisym.ttf` from `C:\Windows\Fonts` when present.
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
