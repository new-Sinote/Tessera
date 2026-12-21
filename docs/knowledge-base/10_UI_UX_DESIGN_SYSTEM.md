# 10 - UI/UX Design System

> **SUPERSEDED (engine/shell) 2026-12-18.** The Servo/egui framing in this document is historical. Current engine/shell decisions live in `CONTEXT.md` and `docs/prototype/ENGINE_COMPARISON.md`; surviving principles (memory, privacy, data, testing) remain valid where marked otherwise.


**Status:** Design direction and Phase 2 implementation record. Refreshed on 2026-12-17 for the **Pure Black edition (AIX × Dia)**; the prototype implements the tokens, typography, layout and components described here. Redesign rationale, PASS/FAIL screenshot audit and limitations: [DESIGN_DIRECTION.md](../prototype/DESIGN_DIRECTION.md). Verified results: [DEVELOPMENT_REPORT.md](../prototype/DEVELOPMENT_REPORT.md).
**Evidence labels:** Design tokens and UI behaviour in this document are **[Implemented]** in `prototype/tessera-browser` unless marked **[Planned]**. Product ideas from competitors are **[Interpretation]**; see linked research files.
**Inspirations (ideas only):** AIX minimalism (flat, calm, negative space, no decorative chrome) and Dia/Arc (sidebar-first spatial model, Spaces, quiet polish). Zen informed compact mode and calm surfaces; Vivaldi informed customization depth; Brave/Helium informed visible privacy controls; Chrome/Edge informed reliability expectations. qutebrowser is not a UX inspiration; it was researched for low-RAM behaviour only. No third-party assets, copy or exact layouts are copied.

## Identity

- **Working name:** Tessera — a tile in a mosaic; Spaces, tabs and pages forming one surface.
- **Tagline:** "Calm. Fast. Yours."
- **Personality:** calm, precise, quiet, confident. Not playful-cartoonish, not cold-enterprise, not a Chrome clone, and not dashboard-like.
- **Logo / brand mark:** a flat 2×2 mosaic of rounded square tiles, monochrome only — brightest top-left (`text_primary`), then `text_secondary`, `text_disabled`, and `border`. There is no accent tile, glow or gradient. It appears at 16 px in the title bar (clickable, returns to New Tab), 11 px on New Tab tabs, and 40 px on Settings → About, next to a lowercase `tessera` wordmark.
- **Palette:** one Pure Black neutral ramp only. No accent colour, no Space identity colours, no semantic status colours, no gradients, glows, coloured shadows or decorative blobs.
- **Icons:** one monochrome family — Lucide, via `egui-lucide` 0.2.10 and `egui_extras`' SVG loader ([Implemented]).
- **Motion:** 120–200 ms transitions; implemented at 0.16 s and set to 0.0 when Reduce motion is on. No looping, pulsing, bouncing or layout-shifting animation ([Implemented]).
- **AI features:** none. There is no assistant, chat, prompt box, summarization or AI copy anywhere in the shell.

## Pure Black colour tokens

Defined in `src/theme.rs` (`Palette::pure_black()`). Every token has equal red, green and blue channels; `theme::tests::pure_black_palette_matches_the_design_tokens` enforces this.

| Token | Hex | Use |
|---|---|---|
| `bg` | `#000000` | Window, title bar, sidebar, toolbar and page canvas |
| `surface` | `#090909` | Inputs, settings groups, secondary surfaces |
| `elevated` | `#101010` | Active tab, selected segment, selected option/nav row, toast |
| `hover` | `#171717` | Hover surface (buttons, icon buttons, rows, window controls) |
| `border` | `#1C1C1C` | Hairlines, dividers, quiet control outlines |
| `border_strong` | `#2E2E2E` | Derived neutral outline for selected segments, focused-adjacent controls and the note rule |
| `text_primary` | `#EEEEEE` | Primary text, active glyphs, primary button fill |
| `text_secondary` | `#858585` | Secondary text, idle icons, captions |
| `text_disabled` | `#484848` | Disabled controls, section labels, quiet counts/hints |
| `selection` | `#2A2A2A` | Neutral text-selection wash |

**Contrast:** primary `#EEEEEE` and secondary `#858585` text clear WCAG AA 4.5:1 on both `#000000` and `#090909` (unit-tested in `theme::tests`). Disabled text `#484848` is intentionally below body contrast (about 2.2:1 on black) and is used for non-essential labels, locked states and the new-tab honesty footer; raising that footer in an accessibility pass is noted as a limitation in the [Design Direction](../prototype/DESIGN_DIRECTION.md).

Primary buttons use `text_primary` fill with `bg`-coloured label; secondary buttons use `surface` + `border`; ghost buttons are transparent until hover. Focus indicator for text fields is a neutral `text_secondary` hairline. [Implemented]

## Typography

- **Family:** bundled **Geist** from [`vercel/geist-font`](https://github.com/vercel/geist-font) — Regular (400), Medium (500), SemiBold (600) and Geist Mono Regular — under the **SIL Open Font License 1.1**. Font files and `OFL.txt` / `LICENSE.txt` live in `prototype/tessera-browser/assets/fonts/` and are compiled in with `include_bytes!`.
- **Fallback:** egui's default fonts remain behind Geist as glyph fallbacks only. The shell never loads Windows system fonts (`Segoe UI`, `Consolas`) or Inter/SF Pro.
- **Families:** `theme::font` (Geist Regular), `theme::medium` (Geist Medium), `theme::semibold` (Geist SemiBold), `theme::mono` (Geist Mono).
- **Weights:** 400, 500, 600 only; no 700+, no italic, no all-caps letter-spaced headings.
- **Scale (as implemented):** page titles 26–28 px SemiBold; settings nav brand 18 px SemiBold; section/card headings 13–15 px Medium; body copy 12.5–13.5 px Regular; tabs 12.5 px Medium when active, Regular otherwise; controls/labels 12–13 px Medium; eyebrow/context labels 11.5–13 px; mono technical text 12–14 px; About credits 11.5 px.
- **Copy rules:** sentence case ("Spaces", "Library", "New tab", "Engine pending"), no exclamation marks, no hype, no trailing periods on short labels, no greeting headline. The new-tab page uses a computed local date instead of a time-of-day greeting.

## Iconography

- **Source:** Lucide inline SVG through `egui-lucide` 0.2.10; rasterised by `egui_extras` 0.38.1 (`svg` feature). Licence: ISC; Feather-derived icons MIT. Credit: Lucide Icons and Contributors, <https://lucide.dev>, <https://github.com/lucide-icons/lucide>.
- **Sizes:** interface icons are 18 px at 1.6 px screen stroke (toolbar, sidebar navigation and Library, settings navigation, settings buttons, new-tab search field). Dense chrome uses 16 px for tab page icons and window minimize/maximize glyphs, 13 px for the tab close X, and 11 px for the mosaic mark on New Tab tabs. Toggle knobs, radio marks and bullets are painted primitives, not icons.
- **Mapping:** Back `ArrowLeft`, Forward `ArrowRight`, Reload `RotateCw`, Sidebar `PanelLeft`, Plus `Plus`, Close `X`, Search `Search`, Shield `ShieldCheck`, Settings `SlidersHorizontal`, Extensions `LayoutGrid`, Bookmark `Bookmark`, History `Clock`, Download `Download`, Performance `Zap`, Appearance `Palette`, Engine `Cpu`, About `Info`, Engine row `ChevronRight`, generic page `Globe`.
- **Colour:** icons use discrete palette tokens (never per-frame interpolated colours) so the SVG texture cache stays bounded; no icon fonts, emoji, multi-colour icons or decorative icon badges.

## Layout and density

Plain pure-black surfaces with hairline separators, not nested cards.

```text
+----------------------------------------------------------------------------------+
| [mosaic] tessera | (o) New Tab x | (o) Servo Engine | (o) Settings | +            - [] X |  46 px title + tab bar (38 compact)
+---------------------+------------------------------------------------------------+
| Spaces              |  [=]  <-  ->  C  [ Search or enter address              ]  |  42 px toolbar (36 compact)
|   Studio         3  +------------------------------------------------------------+
|   Research       2  |                                                            |
|   Personal       1  |                         content canvas                       |
| ------------------- |            internal page or labelled engine-pending page    |
| Library             |                  pure black, no decorative frame           |
|   Bookmarks         |                                                            |
|   History           |                                                            |
|   Downloads         |                                                            |
|                     |                                                            |
| Servo not attached >|                                                            |
| Local profile   = # |                                                            |
+---------------------+------------------------------------------------------------+
  236 px wide (212 compact)
```

- **Window:** undecorated, resizable Windows window; default inner size 1440×920, minimum 1040×680 (`src/main.rs`).
- **Chrome metrics:** merged title + tab bar **46 px comfortable / 38 px compact**; toolbar **42 px / 36 px**; sidebar **236 px / 212 px**. Tabs are 30 px tall (26 compact); sidebar rows 34 px (28 compact); Space rows have 2 px gaps. Settings navigation is 204 px wide (capped at 32% of content width).
- **Spacing:** 4 px rhythm (4, 8, 12, 16, 24, 32 px). Sidebar inner padding 10×14 px; settings group padding 16 px horizontal, 14 px vertical; settings rows separated by 14 px + 1 px hairline + 14 px; page columns are capped (new tab 300–600 px; settings 340–640 px; engine/pending 320–620 px; placeholders 320–580 px) and centered inside the content pane.
- **Radii:** controls and active/selected rows 7–8 px; omnibox, new-tab search, groups and toast 10 px; toggles and segmented/radio marks pill or circle; no nested panel-inside-panel radii.
- **Scrollbars:** egui scroll areas with quiet neutral styling; internal pages scroll vertically.

## Window chrome (implemented)

- **Merged title + tab bar:** one row. Left to right: monochrome mosaic mark + lowercase `tessera` wordmark (click returns to New Tab), 1 px divider, tabs of the active Space, `+` new-tab button, computed `+N` overflow text when tabs do not fit, empty drag region (drag moves the window; double-click toggles maximize), and three flush 44 px window controls — Minimize (`Minus`), Maximize/Restore (`Square` / `Copy`), Close (`X`) — with neutral `hover` background and no red close hover. There is no "Shell preview" tag or status chip in the chrome.
- **Tabs:** 30 px tall (26 compact), 4 px gaps, width computed to fit between 40 px and 188 px. Active tab: `elevated` fill, 1 px `border`, `text_primary` title, close X always visible. Inactive: transparent, `text_secondary` title, icon brightens on hover, close X revealed on hover. Tab glyph is the mono mosaic for New Tab, otherwise a Lucide page icon. Clicking a non-active tab switches; close X or active-tab `Ctrl+W` closes.
- **Sidebar:** collapsible via the toolbar toggle or `Ctrl+B`; no right-side option or persisted state yet. Sections:
  - **Spaces** — quiet `text_disabled` Medium label; rows Studio, Research, Personal with name and right-aligned tab count. Active row uses `elevated` fill, a 2 px `text_primary` left rule and Medium primary text; inactive rows use secondary text. No coloured dots.
  - **Library** — Bookmarks, History, Downloads rows with 18 px Lucide icons and active-row treatment; they open their internal placeholder pages.
  - **Engine row** — quiet "Servo not attached" text with a right chevron; opens Settings → Engine.
  - **Profile footer** — "Local profile" / "On this device" text block (click opens Settings → About; tooltip gives total tabs across Spaces) with a sliders icon (Settings, active unless Extensions is open) and a grid icon (Extensions settings).
- **Toolbar:** exactly sidebar toggle, Back, Forward, Reload, and the omnibox. Back/Forward disable to `text_disabled` when no history exists. Reload on a pending page shows the toast "Nothing to reload yet - Servo is not attached."
- **Omnibox:** 34 px tall (30 compact), 10 px radius, `surface` fill with `elevated` hover fill and a 1 px hairline (`border`, `border_strong` on hover, `text_secondary` when focused). No leading/trailing icon. Placeholder "Search or enter address". Gaining focus via click or `Ctrl+L` makes the whole address behave as selected (neutral selection wash); the first typed character, paste, Backspace or Delete replaces it. `Enter` submits through the navigation parser; `Esc` restores the active tab's URL.
- **Content:** fills the remaining pane on pure black; no rounded outer frame. Pages are internal egui views. No web content is rendered in Phase 2.

## Internal pages (implemented)

### New-tab page (`tessera://newtab`)

A single centred column (300–600 px wide) with no dashboard or fake data:

1. 132 px top space, then the computed local date as a quiet 13 px secondary eyebrow (e.g. "Thursday 17 December"). No greeting headline and no "New tab" eyebrow.
2. 48 px search/address field (`surface` fill, 10 px radius, 18 px `Search` icon, 14.5 px text, placeholder "Search or enter address"; border becomes `border_strong` on hover and `text_secondary` when focused). `Enter` routes through the same parser as the omnibox.
3. 18 px below: three plain-text Space links — Studio, Research, Personal. Active Space is Medium primary; others Regular secondary and brighten on hover. No dots, counts, cards or icons. Clicking a Space link switches to that Space and opens a new tab there (tooltip: "Open {Space} with a new tab").
4. 220 px lower: honesty footer "Servo not attached — web pages open as local previews" in 12 px `text_disabled` plus an "Engine details" Medium link in `text_secondary` → `text_primary` on hover, opening `tessera://engine`.

No shortcut grid, shortcut-card tiles, widgets, feed, weather, AI prompt or other decoration.

### Settings page (`tessera://settings`)

Two-pane layout: a 204 px left navigation pane with a vertical hairline (title "Settings" 18 px SemiBold, then Appearance, Performance, Privacy & security, Extensions, Engine, About with 18 px Lucide icons; active row is an `elevated` 7 px-radius surface), and a scrollable body with a centered 340–640 px column. Section header: 26 px SemiBold title, 13 px secondary subtitle, 24 px gap. Controls sit in single-level `surface` groups (`widgets::group`: 1 px `border`, 10 px radius, 16×14 px margin). Below the section: hairline, 16 px gap, a Secondary "Reset to defaults" button and inline save status — Idle: "Changes are saved as you make them." (`text_disabled`); Saved: "Saved to {settings path}" (`text_secondary`); Error: "Not saved: {error}" (`text_primary`) with a toast.

- **Appearance:** subtitle "One pure-black theme. Adjust density and motion; changes apply instantly and save to your profile." One group with **Interface density** segmented control (Comfortable / Compact); one group with **Reduce motion** toggle ("Turns off hover and switch animations so state changes are instant."). There are no theme or accent selectors.
- **Performance:** "Memory saver" radio rows — Relaxed, Balanced, Aggressive — each with a descriptive caption; a note "Saved now. Tab sleeping is not active in this shell; no tab is suspended."; then **Protect active tabs** (locked on, disabled dimmed toggle, caption "Always on…") and **Never sleep pinned tabs** toggle; closing note "Memory saver has no visible effect until Servo is attached. The setting is stored for the engine stage."
- **Privacy & security:** leading note that nothing is fetched in this shell so blocking cannot yet be exercised; toggles **Block ads and trackers**, **Block third-party cookies**, **HTTPS-first mode**, **Block fingerprinting**; a **Local data** group explaining that settings live in one JSON file and no history/telemetry/account is kept, with the path in a mono inset field. These are stored policy choices, not active protections.
- **Extensions:** four `status_row` entries — Extension runtime: Not implemented; Chrome Web Store installs: Not supported yet; WebExtension API layer: Planned; Bundled Chromium / V8 engine: None. "What we are aiming for" paragraph (Manifest V3 subset inside a Rust runtime around Servo; Galileo research caveat; no compatibility claim today). "Principles" bullets (capability-based permissions, no bundled Chromium/Blink/V8, no direct access to Tessera internals, compatibility claims only from verified tests).
- **Engine:** "Servo not attached" 15 px Medium heading and explanation that web addresses go to a labelled pending page and no other engine is substituted; status rows Active backend, Target release `0.9.0`, Engine boundary Defined, Web rendering Not attached, Network access None, Engine substitution None; "Next step" paragraph describing the Stage 1 Servo embedding spike; Secondary button "Open engine status page" with `Cpu` icon → `tessera://engine`.
- **About:** brand row (40 px mono mosaic, `tessera` 24 px SemiBold, "Calm. Fast. Yours."), then status rows: Version `0.1.0`; Channel `Shell preview — Phase 2`; Platform (e.g. `Windows — x86_64`); Interface `egui 0.38.1 + eframe (glow)`; Typography `Geist — SIL OFL 1.1`; Icons `Lucide — ISC licence`; Rendering engine `Servo not attached`; Settings file path. A credits paragraph notes the working codename, non-trademark-cleared status, Arc/Dia/Zen/qutebrowser research inspiration, and bundled third-party assets (Geist, Lucide only). A second group repeats Rendering engine `Servo (ADR-0001)`, Web engine attached `No`, Network / telemetry `None`, and points to `docs/prototype/DEVELOPMENT_REPORT.md`.

All settings auto-save immediately and atomically to `%APPDATA%\Tessera\settings.json` (schema version 2); Reset restores defaults and shows the toast "Settings restored to defaults". See [Doc 11](11_THEMING_AND_CUSTOMIZATION.md) for the schema.

### Engine-pending page (`tessera://engine-pending?...`)

Shown for every web URL or search query submitted in the prototype:

- Centered 320–620 px column: eyebrow "Engine pending" (12 px Medium secondary), 28 px SemiBold heading "This page needs Servo", explanation "The shell captured your request. Nothing was fetched or rendered, and no other engine was substituted."
- A `surface` group showing "Requested address" with the URL in mono 14 px (plus "When the engine is attached, Servo will request this address and paint the result here.") or "Search query" in Medium 18 px, then "Planned search URL, not requested:" and a mono inset field (DuckDuckGo `https://duckduckgo.com/?q=…` as text only). Below a hairline: status rows Engine status `Servo not attached`, Network request `Not sent`, Substitute engine `None`.
- A left-rule note: "Tessera's Phase 2 prototype is the browser shell only. Servo is not attached and no other engine is used in its place, so this request stays on this page and is not sent anywhere."
- Centered buttons: Primary "Back to new tab", Secondary "Edit address" (focuses/selects the omnibox), Ghost "Engine details" (opens `tessera://engine`). No decorative icon badge.
- No network request is made.

### Engine status page (`tessera://engine`)

Centered column: eyebrow "Engine status", heading "Servo is not attached yet", supporting line, status group (Engine `Servo (planned)`, Target release `0.9.0`, Engine boundary `EngineBackend trait — defined`, Web rendering `Not attached`, Network access `None`, Engine substitution `None`), "What works in this shell" bullets, "What comes next" Stage 1 paragraph, centered buttons Primary "Open engine settings" (Settings → Engine) and Secondary "Back to new tab", and a quiet caption that no engine is bundled and none substitutes for Servo.

### Library placeholders

- `tessera://bookmarks` — lead "Saved pages will appear here once the library store is implemented."; detail states nothing is bookmarked and no bookmark data is stored.
- `tessera://history` — lead "Visited pages will appear here once history storage is implemented."; detail states no browsing history is recorded in memory or on disk.
- `tessera://downloads` — lead "Downloads will be handled by the Servo engine stage."; detail states nothing has been downloaded and no download manager is attached.

Each is a centered 320–580 px column with "Library" eyebrow, 28 px SemiBold title, lead, one `surface` group explaining the honest placeholder, and centered buttons Primary "Back to new tab" and Secondary "Open settings". No dead buttons.

## Components and states

- **Buttons:** 34 px tall, 8 px radius, 30 px horizontal padding, 12.5 px Medium Geist label, optional 18 px Lucide icon.
  - Primary: `text_primary` fill (`#EEEEEE`), hover `#FFFFFF`, `bg` (`#000000`) icon/label.
  - Secondary: `surface` fill + 1 px `border`, hover `hover`; primary text.
  - Ghost: transparent, hover `hover`, label `text_secondary` → `text_primary`.
  - No accent variant.
- **Icon buttons:** 28–30 px hit box, 7 px radius inner hover surface; active state is an `elevated` fill; disabled glyph is `text_disabled` with no hover; hover/pressed glyph is `text_primary`; 18 px Lucide glyph at 1.6 px stroke; tooltip on hover.
- **Omnibox / text inputs:** flat filled `surface`, 1 px hairline, 10 px radius, neutral focus border, no heavy shadow.
- **Segmented control:** 30 px tall container (`surface`, 1 px `border`, 8 px radius, 3 px inset, 2 px gaps); selected segment is `elevated` with `border_strong` at 6 px radius; selected text is primary Medium, unselected secondary; disabled text `text_disabled`.
- **Toggle:** 38×22 px pill; off track `elevated` + 1 px `border`, knob `text_secondary`; on track animates to `text_primary`, knob to `bg`; disabled dims to 0.45 and ignores clicks. Position + caption convey state.
- **Radio option rows:** full-width 8 px-radius row; selected = `elevated` + 1 px `border` + inner 3.5 px white dot in a 7.5 px primary ring; unselected = transparent with `border_strong` ring, hover wash; 13 px Medium title, 12 px secondary caption.
- **Groups:** `surface` fill, 1 px `border`, 10 px radius, 16×14 px margin; single level only. Notes use a 2 px `border_strong` left rule on the canvas, not a card.
- **Mono inset:** 34 px tall, `bg` fill, 1 px `border`, 8 px radius, 12 px Geist Mono secondary text, ellipsized to width (used for planned URL and local data path; About's status path is plain text and not ellipsized).
- **Toast:** bottom-right, `elevated` fill, 1 px border (`border_strong` for info/warning, `text_secondary` for error), 10 px radius, 14×10 px margin, 12.5 px primary text wrapping at 420 px. Auto-dismisses after about 3.2 s. No coloured dot.
- **Tooltips:** egui hover tooltips for icon-only controls, Space links, profile totals and pending-page actions.
- **Focus / disabled / states:** neutral hairline focus on text fields; disabled controls are visibly dimmer and non-interactive; selected rows combine surface, type weight and text tone rather than colour alone.

## Interaction model

- **Mouse:** every control painted as interactive has a click action: brand, tabs, close X, `+`, window buttons, toolbar buttons, omnibox, new-tab search/Space links/footer link, sidebar Spaces/Library/engine row/profile/icons, settings navigation/toggles/segmented/radio/reset, all pending/engine/placeholder buttons. Drag empty title bar moves the window; double-click toggles maximize. Hover feedback is a neutral surface step.
- **Keyboard shortcuts (implemented and exercised in Phase 2):**
  - `Ctrl+T` — new tab and focus omnibox
  - `Ctrl+W` — close active tab
  - `Ctrl+L` — focus and select the omnibox
  - `Ctrl+B` — toggle sidebar
  - `Ctrl+,` — open Settings
  - `Ctrl+Tab` / `Ctrl+Shift+Tab` — cycle to next / previous tab
  - `Enter` (omnibox or new-tab field) — submit; `Esc` (omnibox) — restore current tab URL
  - `+` button also opens New Tab; active-tab close X and `Ctrl+W` close.
- **Keyboard focus traversal:** global shortcuts work, but Tab traversal with visible keyboard focus rings across custom-painted rows/buttons and screen-reader labels is **not implemented or verified** in Phase 2. Recorded as an accessibility gap in the Development Report.
- **Navigation model:** `parse_omnibox` classifies internal `tessera://` URLs, explicit URLs, bare domains and search queries; each tab has its own back/forward history stack. Web and search targets call the `EngineBackend` seam (which reports not attached) and open the labelled pending page. `reload_active` re-renders the internal page, or shows the "Nothing to reload yet" toast on a pending page.
- **Feedback:** neutral toast bottom-right for closed tabs ("Closed \"{title}\""), Reset ("Settings restored to defaults"), pending reload, and settings-save failures/notices. Settings save state is inline as well.
- **Command registry:** every action is a method on `TesseraApp`; shortcuts call the same methods as UI controls. A full remappable registry and `Ctrl+K` command bar remain roadmap work.

## Accessibility

- **Implemented/tested:** primary and secondary text contrast on `bg` and `surface` (unit tests); non-colour selection cues (surface, rule, weight, ring/dot); readable focus hairline on text fields; Reduce motion toggle; keyboard shortcuts listed above; tooltips for icon-only controls.
- **Open / not verified:** full Tab focus traversal and visible focus ring for custom-painted controls; screen-reader roles/labels (egui accesskit feature is enabled, but no Narrator test was run); Windows high-contrast/forced-colors following; UI scale/zoom; a full WCAG audit (including the `#484848` quiet text noted above). **[Open]**

## Prototype honesty in UI

- Sidebar row reads "Servo not attached"; New-tab footer reads "Servo not attached — web pages open as local previews"; Engine settings says "Servo not attached"; Engine page says "Servo is not attached yet"; every pending page states nothing was fetched or rendered and no other engine was substituted.
- No fake blocked-request counts, download speeds, user names, extension icons, history entries, bookmarks, memory savings or AI features appear anywhere.
- The title bar no longer shows a "Shell preview" badge; About carries the Channel "Shell preview — Phase 2" value instead.

## Design references

- AIX minimalism and Dia calmer direction: design brief + [DIA_RESEARCH.md](research/DIA_RESEARCH.md), [ARC_RESEARCH.md](research/ARC_RESEARCH.md).
- Zen compact/calm ideas: [ZEN_RESEARCH.md](research/ZEN_RESEARCH.md).
- Brave/Helium privacy UX, Vivaldi customization depth: respective research files.
- Geist: <https://github.com/vercel/geist-font> (SIL OFL 1.1; licence texts bundled in `assets/fonts/`).
- Lucide: <https://lucide.dev>, <https://github.com/lucide-icons/lucide> (ISC; Feather-derived icons MIT).
- Anti-slop direction, audit and limitations: [DESIGN_DIRECTION.md](../prototype/DESIGN_DIRECTION.md). `docs/research/ANTI_SLOP_WEBSITES.md` is a bookmark list; no anti-slop skill or tool was installed.

## Acceptance criteria for the Phase 2 UI

1. Launch shows the complete browser-like shell: pure-black canvas, merged title + tab bar, sidebar, toolbar with only sidebar toggle/back/forward/reload/omnibox, and the minimal new-tab page — [x] verified (`01-newtab.png`).
2. Window controls (minimize, maximize/restore, close), title-bar drag and double-click maximize work — [x] verified live.
3. Tabs can be created, selected, closed and overflow to `+N`; Spaces switch tab sets; sidebar collapses — [x] verified live.
4. Omnibox accepts input with select-all replacement; internal pages navigate; URL/search input opens the labelled engine-pending page; Back/Forward/Reload and logo-home behave sensibly — [x] verified live.
5. Settings controls actually change density, Reduce motion, memory-saver mode and stored toggles, and persist; Reset works — [x] verified live and via settings file.
6. Primary screens are intentional, uncluttered and coherent at 1440×920, in compact density and at 1040×680 minimum; one neutral palette, Geist typography and Lucide icons — [x] visual PASS (`DESIGN_DIRECTION.md`).
7. Clean exit; no panics/crashes — [x] verified via window Close button.
8. Evidence saved in [screenshots/](../prototype/screenshots/), [DEVELOPMENT_REPORT.md](../prototype/DEVELOPMENT_REPORT.md) and [bin/tessera-browser.exe](https://github.com/new-Sinote/continue) (bundle rebuilt locally).
