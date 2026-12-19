# Zen Browser - Competitive Research

**Accessed:** 2026-12-17; **refreshed 2026-12-19** (release notes re-read from zen-browser.app/release-notes)
**Labels:** **[Verified]** = checked against official site/repo/release notes. **[Project claim]** = stated by Zen. **[Interpretation]** = our analysis.

## Refresh 2026-12-19 (what changed since the first pass)

- **Current version: 1.27.1b (2026-12-19), on Firefox 162.0.1.** 1.27b shipped 2026-12-16; 1.26b (the version recorded below) shipped 2026-12-08 on Firefox 162.0. The project still labels builds beta and ships rapid releases. **[Verified]**
- **New features now shipped or in beta:**
  - **Integrations (1.27b):** hovering a pinned tab/Essential shows live previews (Google Calendar events, Gmail unread, Notion pages, Figma files, GitHub PR checks) and can act from the preview, using each tab's own session; per-integration switches. **[Project claim]**
  - **Site search:** type a site name/address and press Tab in the address bar. **[Project claim]**
  - **Split views can be pinned to Essentials** as one tile. **[Project claim]**
  - **Pin to Folder** from the command bar; library-wide tab moves; rename-tab shortcut. **[Project claim]**
  - **Space locking (1.26b):** lock a Space behind Touch ID / Windows Hello / PIN; relocks on sleep or 5 min idle. **[Project claim]**
  - **Split view rework (1.26b):** per-pane toolbars, stacked or side-by-side, separate panes, page-tinted toolbars. **[Project claim]**
  - **Developer Mode (1.26b):** localhost pages get a URL toolbar with Inspector/Console/Network quick access. **[Project claim]**
  - **Little Zen (1.25b):** a small always-available window for quick lookups; **own settings window** replacing Firefox's preferences page; **Library** page (1.23b) for history/media/downloads/spaces. **[Project claim]**
  - Reliability work directly relevant as lessons: session-backup recovery, tabs in split/glance views not being unloaded when memory is low, new-tab-page preload skipping for memory. **[Project claim]**
- **Correction to the Rust premise:** Zen is a Firefox fork - its chrome code is JavaScript/TypeScript/CSS on top of Mozilla's C++ engine. There is **no Rust engineering in Zen to learn from**; its value to us is purely UX/product/process. **[Verified/Interpretation]**

## What it is

Zen Browser is an open-source, Firefox-based desktop browser that markets itself as "a calmer internet": beautifully designed, privacy-focused, and packed with productivity features. Its README states plainly: "Zen is a firefox-based browser with the aim of pushing your productivity to a new level!" **[Verified]** ([README](https://github.com/zen-browser/desktop/blob/dev/README.md), [zen-browser.app](https://zen-browser.app/))

For this project, Zen is a primary **UI/UX and customization inspiration** alongside Dia and Arc. It demonstrates that a small team can build a highly distinctive, customizable browser UI on top of an existing engine. **[Interpretation]**

## Current state

GitHub API and official site, 2026-12-17:

- Repository: `zen-browser/desktop`, license **MPL-2.0**, default branch `dev`, **46,391 stars**, last push 2026-12-16. Primary language shown as C++ (because it is a Firefox fork), with UI work in TypeScript/JavaScript/CSS and supporting tooling. **[Verified metadata per summary]**
- Latest GitHub release: **1.26b**, published 2026-12-10. The project ships beta-branded builds and rapid releases. **[Verified]**
- Official release notes page currently shows **1.26b** (dated 8 December 2026, based on **Firefox 162.0**) and a **Twilight 1.27t** pre-release channel. **[Verified]** ([release notes](https://zen-browser.app/release-notes/))
- The site labels the product "Beta is now available!" **[Verified]**

## Architecture and approach

- **Firefox fork:** Zen patches Firefox's chrome (browser UI) and ships Firefox's Gecko engine. It inherits Firefox's web compatibility, process model, and extension support. **[Verified from README and release notes]**
- **UI code:** Zen-specific UI lives under `src/zen/` (workspaces, compact mode, glance, tabs, common), implemented largely in TypeScript/JavaScript/CSS with Firefox chrome integration. **[Summary from code/docs review; verify per file before quoting]**
- **Preferences/mods:** Zen exposes many UI behaviors as preferences and **Zen Mods**, CSS-based customizations installed from a community mods marketplace. Firefox themes are not supported; extensions come from addons.mozilla.org. **[Verified per summary from Zen docs]**
- **Release relationship to Firefox:** Zen 1.26b is based on Firefox 162.0, showing it tracks Firefox releases closely. **[Verified from release notes]**

Building on Firefox gives Zen years of web compatibility and extensions for free; the cost is inheriting a large C++ codebase and Mozilla's release cadence. For us, Zen is a pattern for shell/UX, not an engine choice: our engine is CEF (Chromium). **[Interpretation]**

## Features (official descriptions)

From [zen-browser.app](https://zen-browser.app/) and the release notes:

- **Workspaces** - "Organize your tabs into Workspaces to keep your projects separate and organized, and switch between them with ease." **[Project claim]**
- **Compact Mode** - hides the tab bar when not needed and reveals it when needed, giving more screen real estate. The summary notes preferences for animation and offsets. **[Project claim]**
- **Glance** - "quickly switch between your most used tabs, without having to scroll through your history." Release notes describe hovering pinned tabs/Essentials for previews. **[Project claim]**
- **Split View** - view two tabs side by side. Twilight 1.27t adds adding split views to Essentials. **[Project claim]**
- **Essentials / pinned tabs** - a top area for frequently used apps. The Twilight 1.27t notes mention Integrations previews on Essentials (Google Calendar events, Gmail unread, Notion pages, Figma files, GitHub PR status) using each tab's own session with nothing sent elsewhere, toggleable in Settings. **[Project claim]**
- **Site search** - typing a site name/address in the address bar and pressing Tab to search directly (Twilight 1.27t). **[Project claim]**
- **Pin to Folder** via command bar (Twilight 1.27t). **[Project claim]**
- **Zen Mods** - CSS-only UI customizations. **[Project claim]**
- **Compact mode and customizable layout** - hide tab bar/sidebar, control offsets and animations. **[Project claim]**

The official site's core values: "beautifully designed, privacy-focused, and packed with features… We care about your experience, not your data," balancing "beauty, performance, and privacy." **[Project claim]**

## Strengths

- **Distinctive, calm visual design** with a strong identity: rounded, spacious, card-like UI, soft color palette, compact mode. **[Verified site/observed]**
- **Genuinely deep customization** via Zen Mods and preferences, without forking the engine per user. **[Project claim]**
- **Spatial productivity model**: Workspaces, Essentials, pinned tabs, Glance, Split View. **[Verified site]**
- **Open source (MPL-2.0), active development**, large community (46k+ stars). **[Verified]**
- **Built on a compatible engine** (Gecko) so users keep extensions and websites. **[Verified]**
- **Transparent release channel** with beta/twilight builds and detailed release notes. **[Verified]**

## Weaknesses and risks

- **Beta quality** and rapid release churn; Firefox fork maintenance burden grows with every upstream change. **[Verified labels; interpretation]**
- **Firefox/Gecko foundation**, so it inherits Gecko's architecture and memory behavior and cannot adopt Servo. **[Verified]**
- **Small team dependent on upstream Mozilla**; patching UI on top of Firefox is fragile across versions. **[Interpretation]**
- **CSS mods can be powerful but break on updates** and may carry accessibility/performance costs. **[Interpretation]**
- Some features (Integrations previews, site search, split-in-Essentials) are in the pre-release Twilight channel, not yet stable. **[Verified from release notes]**

## What our project can learn

Zen is arguably the closest UX template for our desired look and feel. Adopt the principles, not the code (it is Firefox-specific XUL/CSS/JS patching).

1. **Calm, crafted visual design:** generous spacing, rounded surfaces, restrained accent color, dark mode first-class, smooth compact-mode transitions. **[Recommendation]**
2. **Workspaces/Spaces** as a top-level organizing concept with easy switching. **[Recommendation]**
3. **Compact/sidebar-collapsible layout** that gives content maximum space and reveals chrome on hover or shortcut. **[Recommendation]**
4. **A first-class theme/mod system** (tokens + optional CSS snippets) with safety and update resilience. **[Recommendation]**
5. **Pinned "Essentials" row** and quick previews (Glance-like) for fast tab switching. **[Recommendation]**
6. **Ship stable and preview channels** with clear release notes and a community feedback loop. **[Recommendation]**
7. **Keyboard + address-bar power features** (site search with Tab, command bar actions). **[Recommendation]**

## What not to copy

- Do not fork Firefox or embed Gecko. Build the shell in Rust on CEF.
- Do not imitate Zen's trade dress; build an original identity inspired by its calmness.
- Do not make CSS mods execute arbitrary unsafe code in the privileged shell; keep them declarative, sandboxed, and validated. **[Recommendation, stronger than Zen's own model]**
- Do not ship beta-only churn to mainstream users without stable channels.

## Licensing

MPL-2.0 for Zen's own code (and Firefox's MPL-2.0 for inherited code). If we reuse any code (e.g., theme token ideas or preference schemas), keep MPL notices and file-level obligations. **[Verified metadata]** We will not copy Firefox-specific chrome code into our Servo shell.

## Sources

- Zen official site: https://zen-browser.app/ (accessed 2026-12-17)
- Zen release notes: https://zen-browser.app/release-notes/ (1.26b 2026-12-08; 1.27b 2026-12-16; 1.27.1b 2026-12-19 - refreshed 2026-12-19)
- Zen GitHub repository: https://github.com/zen-browser/desktop (README on `dev`; accessed 2026-12-17)
- GitHub API metadata and latest release (queried 2026-12-17)
