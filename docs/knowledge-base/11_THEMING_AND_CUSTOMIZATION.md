# 11 - Theming and Customization

> **SUPERSEDED (engine/shell) 2026-12-18.** The Servo/egui framing in this document is historical. Current engine/shell decisions live in `CONTEXT.md` and `docs/prototype/ENGINE_COMPARISON.md`; surviving principles (memory, privacy, data, testing) remain valid where marked otherwise.


**Status:** Design and policy, reconciled on 2026-12-17 with the Pure Black edition. The Phase 2 prototype implements **one Pure Black theme**, two density modes, a Reduce motion toggle, and persisted performance/privacy policy settings. Additional themes, accent colours, layout modes, remappable shortcuts, CSS snippets and theme packs are future work and are labelled **[Planned]** / **[Recommendation]** below; none are in the Phase 2 binary.
**Evidence basis:** [UI/UX Design System](10_UI_UX_DESIGN_SYSTEM.md), [Design Direction](../prototype/DESIGN_DIRECTION.md), [Development Report](../prototype/DEVELOPMENT_REPORT.md), [Zen research](research/ZEN_RESEARCH.md), [Vivaldi research](research/VIVALDI_RESEARCH.md), [Arc research](research/ARC_RESEARCH.md).

## Why customization matters (product direction)

Customization is a long-term Tessera pillar: users should be able to make the browser feel like theirs without compromising security, readability, or update stability. The landscape shows two models:

- **Deep but fragile / closed:** Vivaldi exposes hundreds of settings and lets users patch UI files, but its UI is closed and customizations are wiped by updates. Zen exposes CSS-only Mods on a Firefox fork with a community store. Arc offers polished themes and a preset look. **[Verified/interpreted from research files]**
- **Our direction:** a token-based customization system that is safe, versioned and open — supported appearance/layout/behaviour settings first, validated safe CSS snippets targeting documented variables later, automatic migration and one-click reset always. No arbitrary privileged JavaScript in the shell. **[Recommendation]**

The owner's Pure Black brief deliberately pulled the Phase 2 prototype back to a single disciplined look before broader customization is designed. The implementation therefore has no theme picker, accent picker or custom colour tokens; adding those later must not regress the default Pure Black experience.

## Customization layers

| Layer | Examples | Status / safety |
|---|---|---|
| **1. Built-in presets** | Pure Black (only preset, implemented); additional presets/accents would be a later product decision | Phase 2 ships Pure Black only; any future presets must be contrast-checked |
| **2. Design tokens** | Palette ramp, spacing/density, typography scale, sidebar width, tab height, motion | Pure Black tokens + Comfortable/Compact metrics in `src/theme.rs`; user-editable token files are **[Planned]** |
| **3. Layout modes** | Sidebar visible/hidden; compact density; future left/right sidebar, tab-strip options | Sidebar toggle and compact density are **[Implemented]**; right sidebar, vertical tabs and style variants are **[Planned]** |
| **4. Behaviour** | Memory-saver mode, tab-sleep exclusions, search engine, startup, downloads, link handling | Memory-saver mode and pinned-tab policy are stored now (policy only, no engine); search engine, startup and downloads are **[Planned]** |
| **5. Commands & keybindings** | Remap shortcuts for named commands; optional vim-style hints | Fixed shortcuts **[Implemented]**; remapping and command bar are **[Planned]** |
| **6. Safe CSS snippets (advanced)** | User CSS for colours/fonts/radii on documented variables | **[Planned]**; not present in the prototype |
| **7. Theme packs / Mods (later)** | Shareable JSON theme packs + CSS mods, community gallery | **[Planned]**; signed/curated metadata, compatibility field, preview, one-click disable, no remote code |

## Current tokens (Pure Black, implemented)

All tokens live in `prototype/tessera-browser/src/theme.rs`. There is **no accent token** and no semantic hue token in Phase 2.

| Token | Value | Role |
|---|---|---|
| `bg` | `#000000` | Window and page canvas; chrome and sidebar |
| `surface` | `#090909` | Settings groups, secondary surfaces, secondary/ghost button base |
| `elevated` | `#101010` | Active tab, selected segment/radio row/nav row, off-toggle track, toast |
| `hover` | `#171717` | Hover surface for controls and rows |
| `border` | `#1C1C1C` | Hairlines and quiet outlines |
| `border_strong` | `#2E2E2E` | Selected-control outline, hover-adjacent border, note rule |
| `text_primary` | `#EEEEEE` | Primary text, active glyphs, on-toggle fill, primary button fill |
| `text_secondary` | `#858585` | Secondary text, idle icons |
| `text_disabled` | `#484848` | Disabled controls, section labels, quiet captions/counts |
| `selection` | `#2A2A2A` | Text selection wash |

Tokens are neutral greys (R = G = B), enforced by unit tests. Primary/secondary text contrast on `bg` and `surface` is unit-tested against WCAG AA; disabled text is intentionally dimmer and not asserted at AA.

**Metrics (`Metrics::from_density`):**

| Mode | Title + tab bar | Toolbar | Sidebar | Tab height | Sidebar row height |
|---|---|---|---|---|---|
| Comfortable (default) | 46 px | 42 px | 236 px | 30 px | 34 px |
| Compact | 38 px | 36 px | 212 px | 26 px | 28 px |

**Motion:** egui style `animation_time = 0.16 s`; `0.0` when Reduce motion is enabled. Hover/selection surface transitions and toggles use egui's animation helpers; nothing loops or moves layout.

**Typography and icons:** bundled Geist (Regular/Medium/SemiBold + Geist Mono, SIL OFL 1.1) and Lucide icons via `egui-lucide` / `egui_extras` (ISC; Feather-derived MIT). Details in [Doc 10](10_UI_UX_DESIGN_SYSTEM.md).

## Density and layout (implemented subset)

- **Comfortable (default):** title bar 46 px, toolbar 42 px, sidebar 236 px, sidebar rows 34 px, tabs 30 px. Used in screenshots 01–11 and 14.
- **Compact:** title bar 38 px, toolbar 36 px, sidebar 212 px, sidebar rows 28 px, tabs 26 px. Applied live from Settings → Appearance → Interface density and persisted; shown in screenshots 12–13. It changes density only (not auto-hide chrome).
- **Sidebar:** left side, fixed width per density, collapsible via the toolbar button or `Ctrl+B`. Collapsed state is session-only (not persisted) in Phase 2. Screenshot 05 shows the collapsed layout.
- **Title/tab bar:** merged row with brand, tabs, `+`, drag region, window controls; no "Shell preview" tag. Tabs shrink down to 40 px and show a text `+N` overflow count when a Space has more tabs than fit. Tab reordering, vertical tabs and right-side sidebar are **[Planned]**.
- **New-tab page:** one centred column with date eyebrow, search field, three plain-text Space links and honesty footer. No shortcut tiles, widgets or configurable backgrounds. User-selectable new-tab layouts/backgrounds are **[Planned]**.
- **Transparency / Mica:** not used; the window is opaque pure black. Mica/Acrylic-like backdrops are **[Open/Recommendation]** for later and would have to preserve the pure-black default and degrade gracefully on Windows 10.

## Configuration model

### Implemented settings file (Phase 2)

- **Location:** `%APPDATA%\Tessera\settings.json` (resolved with `directories`; shown in Settings → About and inline save status).
- **Format:** pretty-printed JSON, `schema_version` **2** (the Pure Black schema). Written atomically: serialize → write `settings.json.tmp` → rename over `settings.json`. Parent directories are created if missing.
- **Load behaviour:** missing file → defaults with no notice. Unreadable or invalid JSON → defaults plus a transient warning toast ("Settings are in use; saving will replace it" wording in `SettingsStore::load`); the next successful change overwrites the file. Missing fields fall back to defaults via `#[serde(default)]`. `Settings::sanitize()` forces `schema_version = 2` and `performance.protect_activity = true`.
- **Legacy keys:** `appearance.theme` and `appearance.accent` from the earlier Ink/Paper schema are ignored on load (unit-tested). Density values (`comfortable`/`compact`) remain compatible. There is no destructive migration; the file is rewritten in schema 2 form on the next save.
- **Defaults:** Comfortable density; Reduce motion off; memory saver Balanced; Protect active tabs on (locked); Never sleep pinned tabs on; all four privacy policy toggles on.
- **Save feedback:** every valid control change saves immediately. Inline status shows "Saved to {path}" or "Not saved: {error}" (with a toast on error). "Reset to defaults" restores the defaults, saves, and shows the toast "Settings restored to defaults".

Current schema (values shown are defaults):

```json
{
  "schema_version": 2,
  "appearance": {
    "density": "comfortable",
    "reduce_motion": false
  },
  "performance": {
    "memory_saver": "balanced",
    "protect_activity": true,
    "never_sleep_pinned": true
  },
  "privacy": {
    "block_ads_trackers": true,
    "block_third_party_cookies": true,
    "https_first": true,
    "block_fingerprinting": true
  }
}
```

`performance` and `privacy` values are stored policy choices only: this shell has no engine and sends no network requests, so no tab is suspended, no request is blocked and no HTTPS upgrade happens. The UI says so explicitly.

### Target configuration for the full browser (not implemented)

**[Recommendation]** Migrate to a versioned TOML settings file (`settings.toml`) with typed structs, validation/clamping, per-section reset, export/import and migrations. Any future customization fields (theme, accent, layout, new-tab, CSS mods) must be introduced through schema versions and tests; nothing below is claimed to exist today.

```toml
# Illustrative future shape only - not the Phase 2 file.
[appearance]
density = "comfortable"   # comfortable | compact
reduce_motion = false
# Future customization keys would be versioned here.

[performance]
memory_saver = "balanced" # relaxed | balanced | aggressive
never_sleep_pinned = true

[privacy]
block_ads_trackers = true
block_third_party_cookies = true
https_first = true
block_fingerprinting = true
# telemetry is absent by design; any future telemetry would require explicit opt-in.
```

- **Profiles:** per-profile settings later; defaults shipped read-only in code.
- **Reset:** full "Reset to defaults" is implemented; per-section reset and confirmation for destructive resets are **[Planned]**.
- **Import/export:** settings/theme import/export with validation preview is **[Planned]**.
- **Enterprise/policy overrides:** **[Planned]**; not in first releases.
- **Safe mode:** if a future theme or mod is broken, start without custom CSS and show a non-blocking warning. **[Planned]**

## Keyboard and commands

- **Implemented command dispatch:** each UI action is a method on `TesseraApp`; shortcuts and pointer controls call the same methods. Current shortcuts: `Ctrl+T` (new tab + focus omnibox), `Ctrl+W` (close active tab), `Ctrl+L` (focus/select omnibox), `Ctrl+B` (toggle sidebar), `Ctrl+,` (open Settings), `Ctrl+Tab` / `Ctrl+Shift+Tab` (cycle tabs), `Enter` (submit), `Esc` (restore tab URL in omnibox). Verified list in [Development Report](../prototype/DEVELOPMENT_REPORT.md).
- **Command registry and remapping [Planned]:** stable IDs, labels, categories, default bindings and enablement predicates; menus, command bar, shortcuts and settings would share the registry; conflict detection, reset path, warnings for OS/browser-critical conflicts.
- **Command bar (`Ctrl+K`) [Planned]:** fuzzy action/tab search with shortcut hints, inspired by Arc/Dia concepts on our own registry (not qutebrowser).

## Safe CSS snippets (planned, not implemented)

Zen's CSS Mods show demand for visual customization. Tessera's intended approach is stricter than patching browser files **[Recommendation]**:

- Expose documented CSS custom properties on a stable shell root (colours, radii, spacing, fonts) and a small set of stable state attributes/classes. **No `--tessera-*` variables exist in Phase 2**; names and API will be defined with the feature.
- Accept a restricted CSS subset (custom properties, colours, fonts, borders, radii, backgrounds; simple selectors for documented targets). Reject `url()` remote fetches, `@import`, `expression()`, script-bearing constructs or anything that could exfiltrate local data. Any local background images go through an explicit picker and into profile storage.
- Limit size and scope; apply in a separate style layer; never expose privileged browser internals or JS hooks.
- Version the mod API and mark compatibility; invalid mods are ignored with a non-blocking warning and "Disable mod"; safe mode starts without custom CSS.
- A future curated gallery carries metadata, previews, licences and no remote code execution. **[Planned]**

## Accessibility and themes

- Never encode meaning by colour alone: toggles use position + caption, active tabs use surface + border + weight, active Spaces use surface + 2 px rule + weight, radio rows use ring + dot + surface, and errors include text.
- Respect reduced motion (implemented toggle sets animation time to zero) and plan to follow Windows high-contrast/forced-colours and reduced-motion system settings. **[Open]**
- Future user themes must keep focus indicators visible and preserve contrast. Font-size/UI-scale settings are **[Planned]**; page zoom belongs to the Servo stage.
- Full Tab traversal across custom-painted controls, screen-reader labeling and a Narrator smoke test are open accessibility gaps in Phase 2 (see Development Report).

## Prototype implemented subset

- Single Pure Black palette and layout in `src/theme.rs`; no theme/accent switching. **[Implemented]**
- Comfortable/Compact density applied live and persisted. **[Implemented and verified]**
- Reduce motion disables the 0.16 s animations and is persisted. **[Implemented and verified for state/persistence]**
- Memory-saver mode (Relaxed/Balanced/Aggressive), locked Protect active tabs, and Never sleep pinned tabs toggles persisted as future policy. **[Implemented; no runtime effect yet]**
- Privacy policy toggles persisted; no actual blocking. **[Implemented; no runtime effect yet]**
- Settings persist to `%APPDATA%\Tessera\settings.json` schema 2 with atomic writes; Reset restores defaults; file survives relaunch. **[Implemented and verified]**
- No custom CSS editor, theme gallery, custom colours, command remapping or background customization in Phase 2; none are advertised as working in the UI. **[Honest scope]**

## Open questions

- Which customization targets become a stable public mod API, how are they versioned, and how is the Pure Black default protected?
- Should background images be copied into profile data or referenced by path?
- Do we need a separate compact/auto-hide chrome mode distinct from density?
- How are theme packs signed, distributed and moderated?
- Windows Mica/backdrop support vs rendering cost and pure-black clarity.
- What is the right Windows system-integration for reduced motion and high contrast?

See [Open Questions](16_OPEN_QUESTIONS.md).
