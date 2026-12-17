# Vivaldi — Competitive Research

**Accessed:** 2026-12-17  
**Current state:** Vivaldi Desktop stable `8.3 (4191.59)`; latest source drop `vivaldi-source_8.3.4191.tar.xz` dated 2026-10-28. The 8.3 release post is dated 5 November 2026; "Minor update (7) for Desktop 8.3" (9 December 2026) moves to Chromium `156` Extended Stable with security fixes from Chromium 159.  
**Labels:** **[Confirmed]** official docs/site or observed · **[Project claim]** company statement, not independently verified here · **[Independent]** third-party report · **[Recommendation]** our advice · **[Unknown]** not established.

## What it is

**[Confirmed]** Vivaldi, from Vivaldi Technologies (Norway; self-described independent, employee-owned, European), runs on desktop, Android, iOS and automotive and is positioned as the most customizable, power-user Chromium browser. Features: tab stacks and tiling, workspaces, Quick Commands (F2), command chains, mouse gestures, notes, web panels, built-in Mail, Calendar and Feed Reader, an Ad and Tracker Blocker, and optional Proton VPN. Version 8.3 rebuilt the blocker (four levels, per-site overrides, custom lists) and added vertical-tab expand-on-hover and pinned-tab grids.

## Architecture

**[Confirmed]** Vivaldi describes three layers:

1. **Engine** — Chromium's Blink renderer and V8 engine, including the multi-process sandbox.
2. **Interface** — Vivaldi's desktop layer in web technologies (HTML, CSS, JavaScript, React); an engineer writes the UI "is built upon the popular React framework."
3. **Services** — Vivaldi-operated sync and related services, independent of Google.

**[Confirmed]** `vivaldi.com/source` publishes a Chromium tree with Vivaldi's changes. Per Vivaldi, Chromium modifications and C++ feature-backend code are BSD-licensed; the UI is closed source, shipped only obfuscated. An older blog gives roughly 92% Chromium, 3% open-source Vivaldi C++, 5% closed UI — a **[Project claim]** that may have shifted. Model: open engine fork + proprietary product layer, unlike ungoogled-chromium/Helium's all-public patch stack or Brave's mostly MPL-2.0 core.

## Languages and engine

- **[Confirmed]** C++ (Chromium, Vivaldi backend); HTML/CSS/JavaScript + React (desktop UI); Node.js/npm tooling (Wikipedia lists HTML5, Node.js, React.js, NPM). No Rust use found in official sources; **[Unknown]** for current builds.
- **[Confirmed]** Rendering: Blink + V8 on Chromium platforms; iOS uses Apple's required WebKit (not examined).

## Memory management

**[Confirmed]** Chromium's multi-process model plus **tab hibernation** — manual hibernate for a tab, Tab Stack or background tabs; **Lazy Load Restored Tabs** opens restored-session background tabs hibernated; pinned tabs can be exempt. No official benchmark. **[Independent]** Two 2026 reviews cite ~960 MB for 10 tabs vs ~2.3 GB for Brave in an unnamed test; methodology unverified, figures unreliable.

## Strengths

- **Customization depth [Confirmed]:** tab stacks, tiling, workspaces, vertical tabs with expand-on-hover, pinned-tab grids, Quick Commands, command chains, gestures, shortcuts, themes, panel placement, per-site blocker levels. The reference product for user-configurable chrome.
- **Tab management [Confirmed]:** built for very large tab counts (stacks, hibernation, session saving, periodic reload, renaming).
- **Integrated productivity [Confirmed]:** Mail, Calendar, Feed Reader, Notes built in.
- **Privacy posture [Project claim]:** "We don't collect data"; Google Topics disabled; Sync E2E-encrypted with a password never sent to Vivaldi, stored on its servers in Iceland.
- **Blocker rebuilt in 8.3 [Confirmed]:** four levels, remembered per-site overrides, custom lists.

## Weaknesses

- **[Confirmed]** UI is proprietary and obfuscated; no unified open-source license. **[Independent]** A 2026 review notes no reproducible builds, so binaries cannot be verified against published source.
- **[Confirmed]** Default blocker level is **Light** ("most known trackers and some ads"), and "Allow ads from our partners" is on by default on partner search-engine pages.
- **[Confirmed]** Tracks Chromium Extended Stable (156 while peers moved to 159), backporting fixes via minor updates; a lag window exists.
- **[Independent]** UI responsiveness with very many tabs is a recurring complaint. One review reports a near-unique fingerprint and no meaningful anti-fingerprinting mode ([Unknown] — not tested here).
- **[Confirmed]** Feature density brings a steep learning curve.

## Privacy approach

**[Project claim]** No profiling or data collection; no Google dependency for sync; Google Topics disabled. **[Confirmed]** Blocker defaults to Light; partner-search ads allowed unless disabled; per-site levels; Copy Sanitized Link strips tracking parameters. **[Independent]** The list-based blocker lacks uBlock Origin's element picker/cosmetic filtering depth; previously installed Manifest V2 extensions warn after updating but can be re-enabled. Overall: good anti-tracking defaults, weaker anti-fingerprinting, less open than Brave or Helium.

## Customization

**[Confirmed]** Broadest in this set: toolbar/panel/tab-bar placement, stacks, tiling, workspaces, themes, UI density, command palette, mouse gestures, per-site blocker levels, custom blocklists, extensions. **[Independent]** Community mods edit UI JS/CSS under `resources/vivaldi` (e.g. Vivaldi Hooks); these can break on updates.

## Relevant technologies

Chromium/Blink/V8, React UI layer, C++ backend, Chromium sync engine adapted for Vivaldi servers, list-based blocker engine, tab hibernation, source-drop distribution.

## What our project can learn

- **[Recommendation]** Vivaldi proves a web-tech UI over an engine can deliver unmatched customization. Our Rust UI should offer configurable chrome (tab bar placement, compact mode, command palette) from the start, with native performance and typed state rather than a React DOM over thousands of tabs.
- **[Recommendation]** Copy the tab model: hibernation, lazy-load restored tabs, stacks/workspaces as first-class data, per-tab memory state.
- **[Recommendation]** Show blocker level in the address bar, allow per-site overrides, accept user filter lists.
- **[Recommendation]** If we add sync, make it E2E-encrypted with a user-held key; publish our code under an OSI license.

## What not to copy

- **[Recommendation]** Do not close or obfuscate the UI; closed UI blocks contribution and review.
- **[Recommendation]** Do not default the blocker to a weak "Light" level or exempt partner ads; default strong with easy relaxation.
- **[Recommendation]** Do not bundle mail, calendar, feeds, notes and VPN into the core; keep optional modules separate.
- **[Recommendation]** Avoid a DOM-based UI for all browser chrome; Vivaldi's responsiveness complaints are a cautionary tale.
- **[Recommendation]** Do not trail upstream security releases by multiple milestones.

## Licensing

**[Confirmed]** Chromium is BSD-3-Clause; Vivaldi's Chromium changes and C++ backend are published under BSD. The UI layer is proprietary and obfuscated; no unified OSS license. Third-party components are credited in `vivaldi://credits` and the source package. Only BSD-licensed portions are reusable with attribution.

## Sources

| Source | URL | Date | Accessed | Supports |
|---|---|---|---|---|
| Vivaldi 8.3 for Desktop post | https://vivaldi.com/blog/vivaldi-on-desktop-8-3/ | 5 Nov 2026 | 2026-12-17 | 8.3 features, blocker, tabs |
| Vivaldi source code page | https://vivaldi.com/source/ | Files dated 2026-10-28 | 2026-12-17 | Source tarballs, current drop |
| Is Vivaldi Open Source? | https://help.vivaldi.com/article/is-vivaldi-open-source | Undated | 2026-12-17 | Licensing layers, proprietary UI |
| Why isn't Vivaldi open-source? | https://vivaldi.com/blog/technology/why-isnt-vivaldi-browser-open-source | Undated | 2026-12-17 | 92/3/5 split, obfuscation rationale |
| Vivaldi Desktop blog | https://vivaldi.com/blog/desktop | 9 Dec 2026 | 2026-12-17 | Stable 8.3, Chromium 156 + 159 fixes |
| Ad and Tracker Blocker page | https://vivaldi.com/features/ad-blocker | Undated | 2026-12-17 | Light default, partner ads, levels |
| Tab Features help | https://help.vivaldi.com/desktop/tabs/tab-features/ | Undated | 2026-12-17 | Hibernation, lazy loading |
| Sync help | https://help.vivaldi.com/desktop/tools/sync | Undated | 2026-12-17 | E2E encryption, Iceland servers |
| Building buttons that move | https://vivaldi.com/blog/building-buttons-that-move | Undated | 2026-12-17 | React-based UI |
| Wikipedia: Vivaldi | https://en.wikipedia.org/wiki/Vivaldi_(web_browser) | Undated | 2026-12-17 | HTML5/Node.js/React/NPM stack |
| PrivacyPick review | https://privacypick.com/browsers/vivaldi | 2026 | 2026-12-17 | Reproducible builds, fingerprinting |
| UpdateStar 8.3 review | https://news.updatestar.com/post/vivaldi-8-3-review-the-ad-blocker-finally-gets-serious | Nov 2026 | 2026-12-17 | Blocker depth, MV2 warning |
