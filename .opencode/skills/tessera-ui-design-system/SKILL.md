---
name: tessera-ui-design-system
description: Tessera's Pure Black egui design system — palette tokens, Geist/Lucide rules, density metrics, motion, copy voice, and honesty constraints for any UI change in prototype/tessera-browser. Use when adding/changing screens, dialogs, menus, empty states, settings copy, or theme tokens. Tessera design rules override generic egui-ui-design guidance on conflicts.
compatibility: OpenCode
---

# Tessera UI Design System (Pure Black)

Source of truth in-repo: `docs/prototype/DESIGN_DIRECTION.md` (rationale) and
`src/theme.rs` (tokens). This skill distills them for implementation work.
When the generic `egui-ui-design` skill and this skill disagree, **this one
wins** — generic egui ergonomics (layout, IDs, accessibility mechanics)
still apply underneath.

## Palette (neutral only, R=G=B, unit-tested)

| Token | Value | Use |
|---|---|---|
| `bg` | `#000000` | Window background |
| `surface` | `#090909` | Sidebar / sunken areas |
| `elevated` | `#101010` | Cards, active tab |
| `hover` | `#171717` | Hover fills |
| `border` | `#1C1C1C` | Hairlines, resting borders |
| `border_strong` | `#2A2A2A` | Hover/focus borders |
| `text_primary` | `#EEEEEE` | Primary text |
| `text_secondary` | `#858585` | Secondary text |
| `text_disabled` | `#484848` | Disabled/hint text |

No accent hues, gradients, glows, coloured shadows, blobs, or badges.
Status must read through weight/position/wording, not colour (accent use
for links/focus states was removed deliberately — see DESIGN_DIRECTION).

## Type, icons, motion, density

- **Type:** bundled Geist Regular/Medium/SemiBold + Geist Mono (OFL, in
  `assets/fonts/`); egui defaults only as glyph fallback. No system fonts,
  no Inter/SF Pro, no italics, no 700+ weights.
- **Icons:** Lucide only (`egui-lucide`), 18px at 1.6px stroke for interface
  icons; 16px tab/window glyphs, 13px tab-close, 11px tab mosaic.
  Monochrome from palette tokens — never tinted per-feature.
- **Motion:** 0.16s egui animation; 0.0s when Reduce motion is on. Nothing
  animates decoratively; repaint only when something changed (see `egui`
  skill: no per-frame costs, no blocking in `ui`).
- **Density metrics (existing tokens, don't invent new sizes):**
  Comfortable — title/tab bar 46, toolbar 42, sidebar 236, tabs 30,
  sidebar rows 34. Compact — 38 / 36 / 212 / 26 / 28. Extend via
  `Metrics`, not literals in widgets.

## Layout & component rules

- Undecorated window, custom title/tab bar (drag region + min/max/close),
  collapsible sidebar, toolbar with sidebar toggle/back/forward/reload/
  omnibox. Content area is **not** a `CentralPanel` over the page rect —
  page clicks/wheel must reach CEF (root-rect scope pattern in
  `src/ui/content.rs`); regressions here silently eat input.
- Native child HWND covers the content rect: egui overlays/tooltips/menus
  cannot paint over web pages. Put interactive chrome in title/toolbar/
  sidebar rows, or hide the active tab's child window while a modal is up.
- Tabs: active elevated + primary Medium title + always-visible close X;
  inactive secondary, hover X; shrink to 40px min with `+N` overflow.
- Omnibox: flat `surface`, 10px radius, hairline borders; click/Ctrl+L
  selects all (first keystroke/paste replaces); Esc restores tab URL.

## Copy voice (enforced in review)

- Sentence case; short labels have **no trailing periods**; no exclamations
  or hype. Specific over vague: name the actual engine/limit
  ("CEF 158.1.1 attached — early preview; pages use a native child window").
- **Honesty constraints are design requirements:** not-implemented features
  get placeholder pages/settings copy that says exactly that (bookmarks/
  history/downloads/extensions today). Policy-only toggles must say policy
  only. Never add fake counts, fake blocked requests, or implying storage
  that doesn't exist.
- Engine wording follows the engine actually attached (sidebar row, new-tab
  footer, Settings → Engine/About, engine page) — update all together.

## Verification for UI changes

Follow the `egui` skill's version rules (we are on egui 0.38.1 — check
`Cargo.lock` first; do not guess API names). Screenshot every changed
screen at both densities via the scripted harness/release run, inspect at
100% and check disabled/focused/hover states + long-text overflow.
Run existing tests; add token tests for any palette change (contrast test
in `theme::tests` must stay green).
