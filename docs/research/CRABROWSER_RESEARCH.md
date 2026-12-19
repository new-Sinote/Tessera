# Cra (crabrowser.app) — Research Note

**Date:** 2026-12-20 · **Type:** evidence-labelled research (primary site/repo
docs + quoted secondary). **For:** Tessera prior-art — feature-parity
checklist for Arc-style UX; CEF→Chrome-framework migration case study.

## What it is

- Native **macOS browser** (Swift/AppKit+SwiftUI) — one-person project
  (Victor Kildahl, Denmark), **MIT**, free, GitHub Sponsors funding.
  ~1.3k stars at fetch. **Not Rust** (the "Cra" name is not a Rust reference;
  "Arc backwards" is community inference, unconfirmed by maintainer). [P]
- **Engine: Chrome's own framework** (`//chrome:chrome_framework`, Chromium
  159 in latest release) with a thin Cra layer (`//cra`) + patches. Briefly
  used CEF (until Nov 2026); moved to Chrome framework 15 Nov, CEF builds
  removed 17 Dec 2026. Reasons documented: CEF skipped Chromium 157, ~4 MB/tab
  overhead, hidden-Browser CHECK crashes. [P]
- **Secondary engine:** WebKit per-site; DRM streaming (Netflix/Disney+/Prime)
  plays via Safari engine + FairPlay; sites whose Widevine fails auto-move. [P]
- Platforms: macOS 14+ Apple Silicon + Intel (signed + notarized), iPhone/iPad
  (App Store, WebKit-only). **No Windows/Linux/Android** — roadmap "Later"
  (likely Rust rewrite, undated). [P]
- Status: 0.1.0 early access 25 Oct 2026 → **1.0 stable 15 Dec 2026** →
  1.0.2 (18 Dec). ~3,000 Macs/day claimed (unverified). [P-Claim]

## Features (195-feature wall — richest Arc-parity list published)

- **Spaces:** own favorites/pinned/Today list/colour/icon per space, ⌃1–9
  switch, swipe, per-space search engine; profile-per-space (separate
  cookies/sign-ins) *or* Firefox-style containers (Personal/Work/Banking/
  Shopping). [P]
- **Tabs:** pinned tabs reset to home URL ("Back to Pinned URL"), Today tabs
  auto-archive 12h–30d into searchable Library, folders (nested, live folders
  for GitHub/GitLab/Jira/RSS), favorites grid per space, ⌘T command bar
  (tabs/archive/history/actions, learned ranking, %-search tabs in space),
  tab switcher across all spaces, hover cards, sleeping tabs.
- **Split view ≤4 panes** (side-by-side/stacked/grid, pin a split, drag to
  resize, remembers layout), **Peek** (⇧-click preview, captureable),
  **Little Windows** (external links; ⌘O keeps into a space; works over
  fullscreen), **Air Traffic Control** routing, PiP auto-pop-out.
- **Boosts** (per-site CSS/JS), Easels (canvas), Zap element remover,
  Reader mode, websites-as-apps, extension side panels.
- **Import:** from Arc (spaces/pinned/folders/favorites/archive/passwords),
  Dia, Chrome, Brave, Edge, Opera, Vivaldi, Helium, Zen/Firefox, Safari,
  Yab, Ardia, Phi, Crest — spaces merge by name, duplicates skipped. [P]
- **Privacy:** no account; built-in blocker 22,000+ domains (Standard/Strict,
  custom lists), cookie-banner blocking, fingerprinting noise, HTTPS-only
  mode, Keychain-encrypted passwords/cookies, sandbox + site isolation.
  Caveat: daily random-ID user-count ping unless opted out; opt-in stats/
  crash reports; self-hosted "Phantom" site analytics. [P]
- **Sync:** iCloud (Drive files or CloudKit opt-in from 1.0.1) between Macs +
  Mac→iPhone spaces. No Cra-operated service. [P]
- **AI:** no built-in assistant by design; on-device Apple Intelligence
  (Ask on Page, Tidy Tabs, Translate); external "Ask ChatGPT" shortcut; MCP
  server letting external agents drive real tabs (off until consented). [P]
- **Testing discipline (notable):** every bug fix ships with a failing-without-
  it test locked in `Tests/promises/`; release gate exercises uploads/print/
  dialogs/permissions; opt-in crash reports tied to fix IDs. [P]

## Architecture / ops

- SwiftPM app + ObjC/Swift bridge to prebuilt Chrome framework (~110 MB
  engine; ~197 MiB DMG); `scripts/build-chromium.sh` builds from source
  (~2.5–4 h, ~45 GB). Signed + notarized; Sparkle updates (8 h checks,
  own signing key). Chromium security fixes checked hourly, shipped signed
  with openly published lag issues. [P]
- Benchmarks (own, M2 Max): 1-tab 199 MB (vs Helium 378/Arc 264/Dia 350);
  cold launch 834 ms; Speedometer 3.1 37.6 (Helium 46.0 wins several rows,
  disclosed). [Claim]

## Reputation

Strongly positive Nov–Dec 2026 coverage (Master.dev/Chris Coyier "most direct
Arc clone", PiunikaWeb, byearc Pick 2027, Reddit/HN small but positive).
No controversies found. One-person sustainability + Chromium-release treadmill
is the known risk pattern. [S]

## Borrow for Tessera

- **195-feature wall as parity checklist** — map each item in our feature list
  (done in `TESSERA_IMPLEMENTATION_LIST.md`).
- **Arc import scope + merge semantics** (merge by name, skip dupes, every
  step skippable) — same target as Ardia's, independently validated.
- **Little Windows / Peek / pinned-reset / learned command bar / live folders**
  as the signature-interaction set, in priority order.
- **Testing discipline**: locked regression tests per fix ("promises"), release
  gate exercising page-requested surfaces. Cheap to adopt on our gate.
- **Open lag-issue practice** for Chromium security patches (publish when behind).
- **CEF→framework migration writeup** (`docs/chromium-engine.md`) — cautionary
  prior art for our CEF decisions; endpoint is macOS-specific, not portable.

## Do not copy

- Swift/AppKit shell + Chrome-framework embedding (macOS-only).
- Daily ping by default (ours: nothing leaves the device, period).
- MCP/agent surface in product (owner rule: humans only; dev CDP harness only).

## Sources

crabrowser.app (home, /features, /privacy, /security, /roadmap, /agents,
/release-notes) · github.com/VictorKildahl/cra (README, docs/chromium-engine.md,
LICENSE) · HN 50904304 · Master.dev/PiunikaWeb coverage.
