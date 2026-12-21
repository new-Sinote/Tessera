# Tessera UI — Pure Black edition (AIX × Dia)

Date: 2026-12-17
Status: Implemented in the Phase 2 release build; visual audit PASS on the saved screenshots; limitations listed below.

## Direction

The phase-one anti-slop pass (recorded in earlier revisions of this file) replaced the first dashboard build with a softened "Ink / Paper" theme that still used four accents, coloured Space dots, a shortcut grid and a local Segoe UI font. The owner then issued a second brief: **"UI Design Prompt — AIX × Dia Browser — Pure Black Edition | Anti-Slop Design Standard."** It asked for one pure-black neutral palette, AIX minimalism with Dia's calm composure, Geist typography, one monochrome Lucide icon family, compact browser chrome, a stripped-back new-tab page, no cards/badges/glows/gradients/accent colours, restrained 120–200 ms motion, working visible controls, no AI features, and a screenshot-based PASS/FAIL gate. That brief replaced the Ink/Paper direction in full.

Five-line direction as implemented:

- **Product.** A calm, fast, private desktop browser shell built in Rust for people who keep many tabs open and dislike browser clutter; Servo is the intended engine and is not attached in this Phase 2 shell.
- **Character.** Quiet, exact, composed — closer to a well-set book than a dashboard.
- **World.** A pure-black studio with neutral greys only: surfaces are barely lighter than the canvas, hairlines are quiet, and hierarchy comes from type and spacing rather than colour.
- **Moments.** The monochrome 2×2 mosaic mark, the active tab's `#101010` surface, and the 2 px white rule on the active Space.
- **Signature.** A date-led, single-column new-tab page surrounded by negative space, with every non-essential browser control removed.

The AIX inspiration is restraint and clarity (flat hierarchy, generous negative space, no decorative chrome). The Dia/Arc inspiration remains the sidebar-first spatial model (Spaces owning their own tabs, a calm start page). Ideas only: no third-party assets, icons, copy, or exact layouts were copied.

## Anti-slop guidance used

- `docs/research/ANTI_SLOP_WEBSITES.md` is a bookmark list saved from an X feed. **Nothing in it was installed** in this workspace, and `.opencode/installed-skills.md` records only the separately installed Rust/skills groups. No anti-slop CLI, plugin, hook or MCP server was run.
- The upstream **Unslop** skill by Damir Sokolovsky ([`heydamir/unslop`](https://github.com/heydamir/unslop), CC BY 4.0) was read in full during the first pass (`SKILL.md`, `references/signs.md`, `references/tokens.md`) and its audit / five-line direction / fix-pass method was applied by hand. The Pure Black pass reused that method against the owner's stricter brief.
- One other bookmarked rulebook informed the audit-format expectations without being installed or executed: [`miqdadbadjuber/anti-slop`](https://github.com/miqdadbadjuber/anti-slop) (MIT; tiered anti-slop rules and a mandatory PASS/FAIL report). No claim is made that every rule from it was applied; the table below records what was actually checked.
- The Pure Black prompt's own constraints were treated as the acceptance standard, including the screenshot-based PASS/FAIL gate.

## What changed in the Pure Black pass

1. **One monochrome palette.** `Palette::pure_black()` is the only palette. The Ink/Paper themes, the four accents, Space identity dots, semantic status colours and accent swatches were deleted from the code and the UI. Every token has equal red, green and blue channels (unit-tested). There are no gradients, glows, coloured shadows, blobs or decorative imagery.
2. **Typography.** Local Windows fonts were removed. Geist Regular, Medium and SemiBold plus Geist Mono Regular are bundled in `assets/fonts/` from `vercel/geist-font` under the SIL Open Font License 1.1, with `OFL.txt` and `LICENSE.txt` alongside. egui's default fonts remain only as glyph fallbacks. Weights are 400/500/600; no italics, no 700+, no tracked uppercase headings. The Inter/SF Pro alternatives named in the brief were not used; Geist was chosen from the brief's list.
3. **Icons.** One family: Lucide, via `egui-lucide` 0.2.10 and `egui_extras`' SVG loader. Interface glyphs are 18 px at 1.6 px stroke, monochrome, and painted from discrete palette tokens so the SVG cache stays bounded. Smaller glyphs are limited to the dense tab strip (16 px tab icons, 13 px close X) and titlebar window controls (16–18 px). No emoji, no icon fonts, no decorative icon containers or rounded-square badges.
4. **Chrome simplified.** The merged title + tab bar keeps the mosaic mark, tabs, `+`, drag region and flush window buttons. The "Shell preview" tag and the red close-button hover were removed. The toolbar now holds **only** sidebar toggle, back, forward, reload and the omnibox: the home button, bookmark star and toolbar Settings shortcut are gone. The omnibox has no leading shield or search icon and focuses with a neutral `#858585` hairline.
5. **Tabs and sidebar.** Tabs shrink to fit and show a quiet `+N` text overflow count. The active tab is `#101010` with a hairline and primary text; inactive tabs are transparent and secondary, brightening on hover. The sidebar keeps Spaces, Library, a quiet "Servo not attached" row and the "Local profile / On this device" footer with sliders (Settings) and grid (Extensions) icon buttons. Space dots and coloured counts are gone; the active Space uses an elevated row plus a 2 px white rule.
6. **New-tab subtraction.** The shortcut grid and Spaces panel were removed. The page is now one 300–600 px column: the date as a quiet eyebrow, a single 48 px search field, three plain-text Space links and a distant honesty footer with an "Engine details" link. No greeting, weather, news, feed, AI prompt or fake data.
7. **Settings flattened.** Appearance now carries only Interface density and Reduce motion (no theme or accent selectors). Performance, Privacy & security, Extensions, Engine and About keep single-level `#090909` groups with hairline borders, plain radio rows and neutral toggles. Reset and save status sit on one line at the bottom.
8. **States and motion.** Hover, selected, active-navigation and disabled states are distinguished by neutral surface steps, a white rule, text weight and a primary/secondary/disabled text ramp. Transitions use egui's `animation_time = 0.16 s` (within the 120–200 ms brief); Reduce motion sets it to `0.0`. Nothing loops, pulses, scales or shifts layout. The toast is a neutral `#101010` surface with a light border, no coloured dot.
9. **Copy.** Sentence case throughout; short labels have no trailing periods; no exclamation marks or hype. Engine honesty copy is specific: "Servo not attached — web pages open as local previews" (em dash rendered by Geist), "Engine pending", "This page needs Servo". Nothing in the UI mentions AI features because none exist.

## Screenshot-based visual audit (PASS/FAIL)

Screenshots audited are the 14 files in [`screenshots/`](screenshots/), captured from the final 04:27:25 release binary (`target/release/tessera-browser.exe`, copied to [`bin/tessera-browser.exe`](https://github.com/new-Sinote/continue) (bundle rebuilt locally)). Each image was opened and inspected against the brief.

| # | Criterion | Result | Evidence and notes |
|---|---|---|---|
| V1 | One pure-black neutral palette; no accent hues, gradients, glows, coloured shadows or blobs | **PASS** | `01-newtab.png`, `06-settings-appearance.png`, `11-settings-about.png`, `14-window-min-size.png`, and all other shots show black canvas, neutral grey surfaces/text only. Token unit test asserts equal RGB channels on every palette entry. |
| V2 | Geist typography, restrained weights, no Inter default or local Segoe look | **PASS** | `01-newtab.png`, `06`–`13`: geometric Geist headings/body; `11-settings-about.png` lists "Geist — SIL OFL 1.1". Fonts are compiled in via `include_bytes!`; no Windows font path is loaded. |
| V3 | One monochrome Lucide icon family, 18 px interface icons at 1.6 px stroke, no emoji or decorative icon badges | **PASS** | `04-engine-status.png`, `06`–`11`, `14`: single-weight outline glyphs in sidebar, toolbar, settings nav, buttons and window controls. No emoji; no icon tiles. Dense tab/close/window glyphs use the documented smaller sizes. |
| V4 | AIX × Dia character: flat surfaces, negative space, calm sidebar-first layout; no decorative cards or badges | **PASS** | `01-newtab.png` and `05-sidebar-collapsed.png` show the quiet canvas with no dashboard, chips or badges. `06`–`11` use single-level settings groups as functional form sections only; nothing is nested. |
| V5 | Minimal navigation: only sidebar toggle, back, forward, reload and omnibox in the toolbar | **PASS** | `01-newtab.png`, `14-window-min-size.png`: no home button, no star, no toolbar Settings shortcut, no status pill. Sidebar toggle sits at the toolbar's left edge. |
| V6 | Compact tabs with subtle active state and working overflow | **PASS** | `01-newtab.png`, `12-settings-compact.png`, `14-window-min-size.png`: 30/26 px tabs, active surface `#101010` + hairline, close X on active tab. Overflow was also exercised live with 16+ tabs: tabs shrink and `+N` appears. |
| V7 | Extremely clean new-tab page; no shortcut-card grid, widgets, AI features or fake data | **PASS** | `01-newtab.png` and `13-newtab-compact.png`: date, search field, three text Space links, honesty footer. Large uncluttered areas; nothing else. |
| V8 | Flat settings pages; every section complete and readable | **PASS** | `06`–`11` cover Appearance, Performance, Privacy & security, Extensions, Engine, About at 1440×920; `12-settings-compact.png` shows compact density. Disabled "Protect active tabs" reads as locked via dimmed toggle and caption. |
| V9 | Compact density applies across chrome, sidebar and pages | **PASS** | `12-settings-compact.png` (38 px title bar, 36 px toolbar, 212 px sidebar) and `13-newtab-compact.png` (new-tab layout reflows cleanly). |
| V10 | Minimum window size 1040×680 renders without clipping chrome or blank content | **PASS** | `14-window-min-size.png` captured after resizing the live window to 1040×680: full chrome, sidebar, tabs and engine page visible; page copy wraps; content scrolls vertically as designed. |
| V11 | Restrained motion 120–200 ms and Reduce motion support | **PASS (implementation)** | Code uses 0.16 s animation time and sets it to 0.0 when Reduce motion is on. `12-settings-compact.png` shows the enabled Reduce motion toggle; the preference was also verified to persist in `settings.json` and to be restored on relaunch. Static screenshots cannot time transitions frame by frame; this was not measured with a frame profiler. |
| V12 | No dead or decorative controls on the audited screens | **PASS** | Every interactive element visible in `01`–`14` was exercised live or is covered by the interaction checks in the Development Report (brand home, tabs, tab close, `+`, window buttons, toolbar, omnibox, new-tab search/Space links/footer link, sidebar rows and icon buttons, settings nav and controls, pending/engine/placeholder buttons). The audit was scripted pointer + keyboard checks on one Windows machine, not a UI test framework. |
| V13 | No AI/chat features or AI copy | **PASS** | No AI, prompt, assistant or chat element appears in any screenshot, source file or UI string. |

No visual **FAIL** items were recorded on the final screenshots. Earlier intermediate captures exposed and fixed: a black-on-black Primary button label (label now painted explicitly), a missing em-dash glyph (Geist's glyph is now used), colliding tab/plus coordinates, and the old accent/gradient design.

## Interaction evidence attached to the audit

- Omnibox: typed `example.com` → pending URL page; typed `servo browser memory` → pending search page with planned DuckDuckGo URL; **Back to new tab** and **Edit address** work; typing after Edit address replaces the selected address.
- Tabs/Spaces: `+` and `Ctrl+T` create tabs, clicking switches, active close X and `Ctrl+W` close (toast shown), `Ctrl+Tab`/`Ctrl+Shift+Tab` cycle, overflow shows `+N`, each Space keeps its own tab strip, and each sidebar Space row switches Space.
- Sidebar: engine row opens Settings → Engine; sliders icon opens Settings; grid icon opens Extensions; profile row opens About; Library rows open their placeholder pages with working **Back to new tab** / **Open settings**.
- Settings: density Comfortable/Compact; Reduce motion; Memory saver Relaxed/Balanced/Aggressive; Protect active tabs locked on; Never sleep pinned tabs; four Privacy toggles; Reset to defaults. Changes write `%APPDATA%\Tessera\settings.json` (schema 2) and survive relaunch.
- Window: drag, double-click maximize/restore, maximize button, minimize/restore, close button (process exits), and resize to 1040×680.
- Keyboard: `Ctrl+T`, `Ctrl+W`, `Ctrl+L`, `Ctrl+B`, `Ctrl+,`, `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Enter`, `Esc`.

## Known limits and honest gaps

- **Keyboard traversal and screen readers.** Global shortcuts and omnibox focus work, but most custom-painted rows and buttons are pointer-driven (`ui.interact` click senses, not egui focusable widgets). Full Tab/Shift+Tab traversal with a visible keyboard focus ring across every chrome control and a Narrator smoke test are **not implemented or verified** in Phase 2.
- **Contrast nuance.** Primary and secondary text pass WCAG AA on `#000000` and `#090909` (unit-tested). Disabled text, section labels and the new-tab footer honesty line deliberately use `#484848` (about 2.2:1) for quiet hierarchy; the footer wording is informative, so an accessibility pass should raise it or test it with assistive users. No formal WCAG audit was run.
- **Long settings path.** The About "Settings file" value and the "Saved to …" line are single-line text without ellipsis; the tested path fits, but a much longer Windows user name could overflow the group horizontally.
- **Motion timing.** 160 ms is configured in code and Reduce motion was behaviourally verified by persistence, but transition duration was not instrumented frame-by-frame.
- **One environment.** Verified only on this Windows machine at the default and compact densities and at 1040×680; high-DPI scaling, Windows 10, multi-monitor drag and snap layouts were not tested.
- **Engine honesty.** No web page is rendered. Every web address or search opens the labelled pending page; Servo attachment is Stage 1 work.

## Catalogue

- `01-newtab.png` — comfortable new tab, full chrome.
- `02-pending-url.png` — URL `example.com` on the engine-pending page.
- `03-pending-search.png` — search query on the engine-pending page with planned search URL.
- `04-engine-status.png` — `tessera://engine` status page.
- `05-sidebar-collapsed.png` — toolbar toggle with the sidebar hidden; content expands.
- `06-settings-appearance.png` — Appearance (density + Reduce motion only).
- `07-settings-performance.png` — Performance policy controls.
- `08-settings-privacy.png` — Privacy & security toggles and local data path.
- `09-settings-extensions.png` — Extensions capability page.
- `10-settings-engine.png` — Engine settings page.
- `11-settings-about.png` — About page with credits and settings path.
- `12-settings-compact.png` — compact density applied to chrome and Appearance.
- `13-newtab-compact.png` — compact new tab.
- `14-window-min-size.png` — live window resized to the 1040×680 minimum.

## Third-party assets and licences

- **Geist** font family (`Geist-Regular.ttf`, `Geist-Medium.ttf`, `Geist-SemiBold.ttf`, `GeistMono-Regular.ttf`) — Copyright 2026 The Geist Project Authors, <https://github.com/vercel/geist-font>, SIL Open Font License 1.1. Full licence texts are bundled at `prototype/tessera-browser/assets/fonts/OFL.txt` and `LICENSE.txt`.
- **Lucide** icons via `egui-lucide` 0.2.10 — Lucide Icons and Contributors, <https://lucide.dev>, <https://github.com/lucide-icons/lucide>, ISC licence; Feather-derived icons MIT. The crate's licence metadata is `MIT AND ISC`.
- No stock photography, generated imagery, icon packs, UI kits or third-party trademarks are bundled.
