---
name: tessera-ui-design-system
description: Tessera's current GPUI/Zen-glass design system — Tarn Solid tokens, Acrylic backdrop, measured density, sidebar-first Zen chrome, Lucide icons, copy voice, and honesty constraints for UI work in prototype/tessera-gpui. Use when adding/changing screens, dialogs, menus, empty states, settings copy, shell layout, or theme tokens.
compatibility: OpenCode
---

# Tessera UI Design System (GPUI / Zen glass)

Current source of truth: `prototype/tessera-gpui/src/theme.rs` (tokens and
metrics), `prototype/tessera-gpui/src/shell/` (rendering), `CONTEXT.md`
(current state), and `docs/research/GPUI_UI_REPLICATION.md` §§12–13
(parity/cutover record). The retired Pure Black egui design is historical
only (`docs/prototype/DESIGN_DIRECTION.md`, knowledge-base 10/11): do not
apply its palette, metrics, merged title/tab bar, or egui component rules
to new work.

## Design intent

- **Calm, sidebar-first Zen chrome.** Navigation, search, Spaces, pinned
  Essentials, downloads, and settings live in the left sidebar; web content
  sits in a borderless floating page card on the right.
- **Hierarchy by type, spacing, surface, and weight** — not decoration,
  badges, fake counts, or hype.
- **Honest UI.** Unimplemented or blocked behavior must say so in copy and
  appearance. Never present a stub/no-op as a working feature.

## Backdrop and palette

- Default window backdrop is **Acrylic (`Blurred`)**. `TESSERA_BACKDROP`
  selects `opaque`, `mica`, or `mica-alt` only for comparison.
- Blur is window-level. GPUI has no per-element backdrop blur, so panels
  use translucent tints over the OS backdrop; opaque mode uses the themed
  solid grounds. Raw color values belong only in `theme.rs`.
- Dark glass composites include sidebar `0x24271D5C`, card
  `0xFFFFFF1A`, URL bar `0xFFFFFF1D`, tiles `0xFFFFFF1A`, active tab
  `0xFFFFFF21`, and purple-tinted text/icons (`TEXT_PRIMARY 0xCBD0D4FF`,
  `TEXT_SECONDARY 0xC8CDD1FF`, `TEXT_MUTED 0x929598FF`,
  `TEXT_MICRO 0x6E7072FF`). Opaque dark sidebar/card fallbacks are
  `0x131313FF` / `0x1F1F1FFF`.
- Light mode uses near-white glass (`0xF4F4F6` sidebar, white panels) with
  dark neutral text. Keep both modes readable.
- Space identity is intentionally restrained: colored dots plus a 6% tint
  mixed into the dark glass sidebar ground. Do not let Space tint wash out
  the neutral chrome.
- Popovers/panels are near-opaque (`0x1C1B19F2` dark, white light) so text
  over CEF remains legible. Translucent chrome overlays must not obscure
  controls or rely on blur alone for contrast.

## Typography and icons

- Bundled **Geist** Regular/Medium/SemiBold and **Geist Mono** are
  registered at startup; theme font families are `"Geist"` and
  `"Geist Mono"`. Do not introduce system fonts or new weights without an
  explicit design decision.
- Icons are the local Lucide/Tarn subset in
  `prototype/tessera-gpui/assets/icons/`, embedded through
  `tarn_icon.rs`. Reuse existing glyphs and semantic theme colors; do not
  add icon fonts, emoji, decorative badges, or per-feature tinting outside
  the established Space-dot exception.
- Favicon/avatar slots are 16px. Loading/missing/internal/private states
  must remain legible without inventing a favicon or exposing private-tab
  data on disk.

## Layout, density, and radii

- Sidebar width is **271 logical px**. Header height is **42px**, header
  buttons **28px**, URL/search pill **36px**, Essentials tiles **37px**,
  footer **38px**. There is no separate top toolbar strip; the sidebar owns
  navigation and the search/URL pill.
- Density contract is non-negotiable:
  - Comfortable: tab row **36.0**, sidebar title **13.0**, toolbar **0.0**.
  - Compact: tab row **28.0**, sidebar title **12.0**, toolbar **0.0**.
  - Keep `TOOLBAR_HEIGHT = 0.0`.
- Page card radius is **5px** with an **8px** glass inset on top/right/
  bottom. Rows/tiles use 6.5px radii; panels 12px. Do not invent ad-hoc
  sizes in widgets—extend `theme.rs` / `density_metrics` when a new token
  is justified.
- The editing omnibox is docked in the sidebar below the search pill. Never
  hide it behind the native CEF child HWND.
- CEF child HWNDs cover page content. Shell menus/dialogs must be bounded
  in sidebar/chrome areas or hide the child while open. If a sidebar-hidden
  top strip is added, subtract its exact height from the CEF content rect.

## Components and states

- Tabs: active tab uses translucent selected surface and primary text;
  inactive tabs use muted text and hover surface. Pinned tabs appear as
  Essentials tiles and pinned rows; discarded tabs should be visually quiet
  without fake memory numbers.
- Spaces: shipped model starts fresh profiles at zero named workspaces
  (built-in unnamed default area; named Spaces created on demand via `+`,
  persisted `legacy_global` Studio keeps `""` for existing profiles) and
  supports create/rename/delete. Do not copy planned/future behavior into
  shipped UI copy.
- Omnibox: select-all replacement, paste-and-go, Esc restore, ranked
  suggestions, and disabled-feature discovery. Private tabs suppress stored
  suggestions and must not leak into persistent UI state.
- Settings are grouped as Appearance, Performance, Privacy, Features,
  Spaces, Extensions, Engine, and About. Unavailable features use honest
  badges/copy (for example Extensions), never fake toggles.
- Dialogs/prompts: only the active tab's prompt is visible; background-tab
  prompts queue without stealing focus. Prompt surfaces must hide or
  bound around CEF correctly.

## Motion and accessibility

- Motion is restrained and functional; respect Reduce motion and avoid
  decorative looping/layout-shifting animation.
- Keep text hierarchy by weight, muted level, spacing, and surface—not by
  adding accent hues.
- Known limits remain honest: no page AccessKit tree, pointer-heavy shell
  controls, and incomplete keyboard focus/roles. Do not claim Narrator/NVDA
  or full keyboard accessibility until actually verified.

## Copy voice and honesty

- Sentence case; short labels have no trailing periods; no exclamations or
  hype.
- Name the actual engine/limit where relevant: CEF renders web pages in a
  borderless floating page card; internal pages are GPUI-drawn.
- Never claim bundled Tor/VPN, Safe Browsing, crash upload, Widevine,
  MV3/WebAuthn, measured RAM savings, or working horizontal tabs when they
  are absent/blocked.
- Deferred behavior must be labelled in UI copy and `CONTEXT.md`. Examples:
  live copy-clean link, letterboxing, Shields layers beyond parameter
  stripping, horizontal tab bar, and complete engine diagnostics.

## Verification for UI changes

- Run the affected crate gate: `cargo fmt --check`, clippy with
  `-D warnings`, tests, and release build.
- For visual changes, launch an isolated profile (`$env:LOCALAPPDATA=<temp>`
  and temp `APPDATA` where appropriate), inspect both densities/backdrops,
  hover/disabled/focus states, long-text overflow, and clean close.
- Update `CONTEXT.md` in the same change when current behavior changes.
- If a token/metric changes, update this skill and any test asserting the
  density/theme contract in the same change.
