# Ardia — Research Note

**Date:** 2026-12-20 · **Type:** evidence-labelled research (primary site/repo
docs + secondary). **For:** Tessera prior-art — closest living Rust-native
Arc/Dia-class shell.

## What it is

- Full desktop browser: **Chromium fork ("ArdiaCore") + native Rust/GPUI shell**
  (Zed's UI framework, vendored fork). Explicitly *not* CEF, *not* Electron,
  *not* WebKit-first: "Chromium 159, on Chrome's own framework", real Chrome
  tabs (`WebContents`) hosted in GPUI windows. [P]
- Name = Arc + Dia. Not affiliated with Google/The Browser Company. [P]
- Operator: Mantra Patel (named in Privacy/Terms); small team + many outside
  contributors. ~4.9k stars, 641 forks at fetch. [P]
- License: **split** — app as distributed **GPL-3.0** (Helium GPL patches in
  engine), Ardia's own files Apache-2.0. Corresponding source published per
  release. Plugins repo Apache-2.0. [P]
- Status: pre-1.0, very rapid cadence. First shipped 25 Sep 2026; latest
  stable **0.2.51 (13 Dec 2026)**, nightly 0.2.52-nightly.9 (19 Dec). macOS
  stable is the mature channel; Windows labelled early/alpha. [P]
- Free, no account/subscription. Donations (Stripe) + sponsors. [P]

## Platform / engine

- macOS 14+ (Apple Silicon + Intel, signed + notarized DMG), Windows 10/11
  x64+Arm64 (per-user installer, **unsigned** — SmartScreen warning), Linux
  x86-64 Wayland/X11 (deb/AppImage/tarball/signed pacman+RPM repos, Flatpak,
  Nix), iPhone/iPad TestFlight, Android signed APK (no Play Store). [P]
- Engine base: **Helium privacy patches** (de-Googled Chromium) + Ardia patches;
  full **uBlock Origin bundled** (GPL-3.0, separate extension).
- **Per-site WebKit fallback (Mac):** streaming/DRM sites open in WebKit
  (View › Open Page in WebKit, per-site memory) — solves DRM without Widevine. [P]
- Self-updating (Stable/Nightly channels; Sparkle on Mac). Downgrading
  nightly→stable can break newer profiles. [P]

## Features

- **Sidebar/Spaces:** Arc-style sidebar (left/right/top layouts), sections
  Top Apps → Pinned → Today's tabs; nested folders/groups (drop tab on tab);
  profiles=Spaces with own logins/cookies/passwords/extensions/history/theme,
  swipe/⌃1–9 switch; containers (two accounts same site side-by-side [0.2.51]).
- **Split View ≤3 panes, Peek, Little Ardia mini-window**, auto-PiP, sleeping/
  freezing tabs, command bar (⌘T/⌘L: tabs/history/bookmarks/settings/quick-math/
  !bangs), Clean Up Tabs, live folders, install-page-as-app, mouse gestures.
- **Arc import (headline):** spaces→profiles, pinned + nested folders,
  favorites, split views, Air Traffic Control rules, archived tabs, bookmarks/
  history/passwords/cookies (Mac). No Boosts/Easels import. [P]
- **Privacy:** no account/ads; Helium de-Googling; uBO with custom lists,
  per-site disable, element hiding; cookie-banner toggles.
- **Sync:** E2E encrypted, **no Ardia server** — encrypted files in a
  user-chosen folder (iCloud Drive default Mac; OneDrive/Dropbox/Syncthing/
  Nextcloud on Win/Linux), 24-word recovery phrase lock. Syncs bookmarks,
  90-day history, tabs, passwords, extensions, settings; per-profile opt-in.
  Android does not sync yet. [P]
- **Extensions + plugins:** Chrome Web Store native, per-profile extensions,
  load-unpacked/.crx, side panels; sandboxed native plugin system
  (`plugin.json`, consent sheet, hot load/unload). Official plugin = CLI.
- **AI:** desktop **no built-in AI** ("bring your own agent"); optional
  Command Line plugin exposes `ardia browse` (tabs/CDP) + `ardia computer`
  (macOS app control) for user's own Claude Code/Codex, with permission prompt
  + visible control pill + Stop. Mobile: optional on-device AI (Apple
  Intelligence/Gemini Nano), ChatGPT only if user connects it. [P]
- **Customization:** per-profile gradient themes (≤3 colours, blur/grain),
  Glass vs Classic, sidebar position/width, Minimalism mode, icon picker,
  full shortcut remapping, theme files in `~/.config/ardia/themes/`.

## Performance (vendor-claimed, methodology published)

Own benchmarks (M4 Mac mini, medians, losing rows published): cold
launch→window 278 ms vs Dia 1,811/Helium 450; 1-tab memory 240 MB vs 361/331;
Speedometer 3 photo-finish; idle power 3.5 mW vs Dia 848 (median of 2 — weak).
None independently reproduced. [Claim]

## Telemetry / trust flags

- FAQ + Privacy Policy: crash reports + feature counts **ON by default** after
  first setup on desktop; `docs/privacy` says off unless asked. Conflict
  unverified empirically. Daily anonymous version ping; update checks log
  version/day/first-install flag. Never sites/searches (claimed). [P-conflict]
- Website: self-hosted analytics, session replays 30 days, masked text, no IPs.
- Windows unsigned; docs-vs-reality drift on plugins/telemetry/channel status.
- Growth driven by Arc refugees (Arc sunset 22 Dec 2026). No security incident
  found; no independent security audit found. Impersonator download scams noted
  on r/ArdiaBrowser (unverified mirrors).

## Borrow for Tessera

- **Folder-based E2E sync model** (user-chosen folder + recovery phrase, no
  server) — directly maps to our sync decision; spec it in doc 17's terms.
- **Arc import scope** (spaces/pinned/nested folders/favorites/archive/rules)
  as the import-wizard target list.
- **Per-site engine fallback idea** — not applicable to CEF-only Tessera, but
  "open in default browser" for DRM pages is the Windows equivalent.
- **Plugin consent model** (consent sheet listing tabs/hosts, visible control
  pill, Stop button) for any future automation surface — note: our rules keep
  agent surfaces out of the product; dev-only CDP harness only.
- **Benchmark honesty pattern**: publish methodology + losing rows.

## Do not copy

- GPL-3.0 distribution contagion via Helium patches (license decision needed).
- Telemetry-on-by-default ambiguity; unsigned Windows "stable" labelling.
- Bundled uBlock-as-extension (we block natively — keep).

## Sources

ardia.dev (home, docs/, benchmarks, release notes, privacy/terms, press) ·
github.com/ardia-browser/ardia (README, NOTICE, Cargo.toml, SECURITY.md) ·
github.com/ardia-browser/plugins · HN threads · PiunikaWeb/Macfolio coverage.
