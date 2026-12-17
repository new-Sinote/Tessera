# Helium — Competitive Research

**Accessed:** 2026-12-17  
**Current state:** `imputnet/helium-windows` release `0.23.3.1`, published 16 December 2026; `chromium_version.txt` = `159.0.8154.107` (build notes confirm updating ungoogled-chromium and Chromium to 159.0.8154.107). Self-described **beta**.  
**Labels:** **[Confirmed]** official repo/site or observed · **[Project claim]** project statement, not independently verified here · **[Independent]** third-party report · **[Recommendation]** our advice · **[Unknown]** not established.

## What it is

**[Confirmed]** Helium is a desktop browser from imput (imputnet) for macOS, Windows and Linux, "built around privacy, consent, and comfort." It branched off **ungoogled-chromium** and borrows patches from Inox, Debian, Bromite, Iridium and Brave. The official site pitches "a privacy-first browser without distractions": ads, trackers, cookie banners and third-party cookies blocked by default, fingerprinting tampering, no data collection, no browser ads, and no background requests without consent.

**Repositories [Confirmed]:** platform packaging (`helium-macos`, `helium-windows`, `helium-linux`); self-hostable `helium-services` (extension proxy, !bangs, filter lists, updates, crash reports); a uBlock Origin soft-fork (`imputnet/uBlock`, GPL-3.0) with Helium filters, defaults and CNAME uncloaking; onboarding; legal docs. All public, signed immutable releases, no CLA. Helium-original code is GPL-3.0; imported parts retain their licenses.

## Architecture

**[Confirmed]** A patch stack and build wrapper around Chromium, inheriting ungoogled-chromium's config (`pruning.list`, `domain_regex.list`, `flags.gn`, `revision.txt`) and Quilt-style `patches/series`. A `chromium/` tree holds Helium-authored files; patches are sorted by vendor. The 0.23.3.1 build log shows granular overrides: UI restyling and centralised Views layout metrics; page preloading disabled; containers with separate, clearable data and pins; per-storage-partition "noise" (audio `baseLatency` changed only where noise is on); a private sync coordinator in progress; Web Push re-enabled; unused WebUI removed. This is a small team shipping specific Chromium patches, not a new engine.

## Languages and engine

- **[Confirmed]** C++ (Chromium/Helium patches), Python (build tooling), JavaScript (uBlock fork, services), Svelte for onboarding/landing components (`helium-prism`).
- **[Confirmed]** Rendering: Blink + V8 via Chromium. UI is Chromium Views + WebUI, restyled by patches — not a Vivaldi-style web-tech UI.

## Strengths

- **Privacy by default [Project claim]:** ads, trackers, cookie banners and third-party cookies blocked out of the box; fingerprint tampering; no data collection or browser ads; no background requests without consent. **[Confirmed]** The transparency post commits to public copyleft source, no UI ads, and no biased blocking exceptions.
- **[Confirmed]** Tracks Chromium closely: 159.0.8154.107 shipped 16 Dec 2026, the same day as peer forks.
- **[Confirmed]** Small-team velocity and open process: descriptive commits, public PRs, reproducible build instructions, self-hostable services.
- **[Project claim]** Minimal interface, 13,000+ locally processed !bangs, split view, tab groups, web-app installs. **[Independent]** Techlore found performance roughly similar to Brave and called it "bare bones" in a good way.

## Weaknesses

- **[Confirmed]** Beta; the README warns of unexpected issues.
- **[Confirmed/Independent]** No shipped account sync or password manager in the reviewed period. The FAQ answered "Not yet" on sync (SupaSidebar, Nov 2026), but 16 Dec 2026 commits add a sync provider, "private sync coordinator" and "vault transport" — sync is in development. **[Recommendation]** Do not call sync available until the official FAQ changes.
- **[Unresolved]** DRM: official FAQ text conflicts — one answer says Helium does not support Widevine (Google licensing restrictions); another says it offers to install Widevine on first use, per-site, removable. Which applies to a given build is unverified; test the target build.
- **[Independent]** No mobile build; memory/startup comparisons disagree (one review found parity with Brave, another higher RAM and slower startup than Firefox).
- **[Confirmed]** Patch rebasing is a heavy, recurring burden, visible in the build log.

## Memory management

**[Confirmed]** Inherited Chromium multi-process model; no custom allocator claimed. **[Confirmed via official site]** Helium exposes **Memory Saver** and a tab context-menu **Hibernate** option, and disables page preloading. **[Independent]** Techlore reports Memory Saver in balanced mode by default. No official benchmark figures found.

## Privacy approach

**[Project claim]** No data collection, no browser ads, no background traffic without consent; ad blocking with no paid exceptions; anti-fingerprinting via "noise"; third-party cookies and cookie banners blocked; Chrome Web Store requests proxied through Helium services; containers isolate data. **[Confirmed]** uBlock fork with Helium defaults and CNAME uncloaking; default service endpoints can be replaced with self-hosted instances before any request. **[Independent]** PrivacyTools and browsers.to rate it highly for private defaults, noting it is young and Chromium-based.

## Customization

**[Confirmed]** Layout/appearance settings, Memory Saver modes, per-site controls, containers, tab groups, split view, web-app installs, !bangs; a "zen mode" patch exists. **[Independent]** More minimal than Vivaldi; vertical tabs are not foregrounded the same way.

## Relevant technologies

Quilt patches on ungoogled-Chromium; Python source processors; Chromium Views/WebUI restyling; uBlock Origin filter engine; CNAME uncloaking with DNS lookup; per-partition fingerprint noise; containers; Svelte onboarding; signed immutable releases.

## What our project can learn

- **[Recommendation]** Helium is the closest cultural fit: small, honest, privacy-default, calm UI. Adopt its "consent before any background request" rule and replaceable service endpoints from day one.
- **[Recommendation]** Keep blocking in-tree and default-on, with visible controls and no paid exceptions. On Servo we can implement the filter engine natively in Rust without FFI — an advantage over Helium's JS uBlock fork inside Chromium.
- **[Recommendation]** Make "no proprietary blobs, signed releases, self-hostable services" release requirements.
- **[Recommendation]** Imitate its transparent build log, where per-patch commits explain user-visible changes; build tab hibernation early.

## What not to copy

- **[Recommendation]** Contradictory official answers (DRM/sync) create trust risk; publish one clear policy and update it when behavior changes.
- **[Recommendation]** GPL-3.0 on all original code blocks permissive or proprietary reuse; it also applies to the uBlock fork.
- **[Recommendation]** Don't inherit another project's patch stack without budgeting rebase work every six weeks; don't ship a "beta" without a stability policy.

## Licensing

**[Confirmed]** Helium-original code, patches and modified portions: GPL-3.0. Imported content keeps its original license (ungoogled-chromium parts: BSD-3-Clause; uBlock fork: GPL-3.0). Overall copyleft: redistributing modified Helium requires source for Helium-original parts.

## Sources

| Source | URL | Date | Accessed | Supports |
|---|---|---|---|---|
| Helium GitHub README | https://github.com/imputnet/helium | Observed 2026-12-17 | 2026-12-17 | Scope, ungoogled-chromium origin, repos, GPL-3.0/BSD |
| Official site | https://helium.computer/ | Undated | 2026-12-17 | Positioning, privacy claims, !bangs, Memory Saver/Hibernate |
| Transparency post | https://helium.computer/blog/transparency | 8 July 2026 | 2026-12-17 | Source/build/service transparency commitments |
| `chromium_version.txt` | https://github.com/imputnet/helium/blob/main/chromium_version.txt | Observed 2026-12-17 | 2026-12-17 | Chromium 159.0.8154.107 |
| helium-windows latest release API | https://api.github.com/repos/imputnet/helium-windows/releases/latest | 16 Dec 2026 | 2026-12-17 | 0.23.3.1, patch/changelog detail, containers, noise, sync work |
| Helium uBlock fork | https://github.com/imputnet/uBlock | Undated | 2026-12-17 | Soft-fork purpose, GPL-3.0 |
| Techlore review | https://techlore.tech/helium-browser-review-a-truly-minimal-privacy-focused-chromium-browser | Undated | 2026-12-17 | Independent UX/performance impression, Memory Saver balanced |
| SupaSidebar review | https://supasidebar.com/blog/helium-browser-mac-review-2026 | 6 Nov 2026 | 2026-12-17 | FAQ quotes on sync/DRM, beta status |
| Wisevoter update note | https://wisevoter.com/world/2026/12/04/helium-browser-0-22-6-chromium-158-update | 4 Dec 2026 | 2026-12-17 | Prior release cadence (0.22.6, Chromium 158) |
