# Brave — Competitive Research

**Accessed:** 2026-12-17  
**Current state:** Brave desktop `v1.101.66` (16 December 2026), Chromium `159.0.8154.107` per official release notes.  
**Labels:** **[Confirmed]** official repo/docs or directly observed · **[Project claim]** company statement, not independently verified here · **[Independent]** third-party report · **[Recommendation]** our advice.

## What it is

**[Confirmed]** Brave is a commercial, open-source Chromium browser from Brave Software, Inc. for Windows, macOS, Linux, Android and iOS. `brave/brave-browser` holds issues, releases and wiki; the browser code is in `brave/brave-core`, "a set of changes, APIs, and scripts used for customizing Chromium to make the Brave browser." Desktop and Android use Chromium; iOS uses WebKit under Apple's rules. Differentiation comes from **Shields** (default ad/tracker/fingerprint protection), client-side-encrypted Sync, private windows with Tor, and a wider business: Brave Search, Brave Ads/Rewards, Wallet, Leo AI, VPN and the paid "Brave Origin" build. Brave is a product platform as much as a browser.

## Architecture

**[Confirmed]** From the `brave-core` README and the "Deviations from Chromium" wiki:

- `pnpm run init/build/sync` fetches upstream Chromium via `depot_tools`, mounts `brave-core` at `src/brave`, applies `patches/`, then builds with GN/Ninja.
- Brave code lives in `browser/`, `components/`, `renderer/`, `ui/`, `net/`, `services/`; overrides of upstream files live in `chromium_src/`.
- **adblock-rust** implements the filter engine and is linked to C++ via `adblock-rust-ffi`; Brave's Rust guide recommends `cxx` for the Rust↔C++ boundary and requires approval for new crates.
- Chromium features removed or changed by patching include Privacy Sandbox APIs, Google account integration (GAIA), DNS prefetching, URL tracking, metrics reporting, WebBluetooth and direct/raw sockets. Safe Browsing, geolocation, certificate revocation, spellcheck dictionaries, component updates and DevTools requests are proxied through Brave servers (Brave says Google cannot see the client IP). Some Google-domain requests remain for extension updates.

## Languages and engine

**[Confirmed]** C++ (Chromium and Brave features), TypeScript/JavaScript (WebUI and build tooling), Rust (adblock core and selected components), Python (tooling, tests). Rendering is Blink + V8 on desktop/Android; WebKit on iOS. Memory is inherited Chromium multi-process, plus Brave's Memory Saver and Energy Saver.

## Strengths

- **[Confirmed]** Productised privacy: Shields Standard/Aggressive modes, cookie partitioning, ephemeral third-party storage, fingerprint randomization, bounce-tracking defences, query-parameter stripping, referrer tightening.
- **[Confirmed]** Disciplined Chromium cadence: releases roughly every four weeks; the release schedule maps Brave 1.101 to Chromium 159 and 1.102 to Chromium 160.
- **[Confirmed]** Real engineering depth: Rust ad-block engine with FFI and a detailed public list of upstream deviations.
- **[Project claim]** Tor windows, client-side-encrypted Sync, and research cited as showing the least first-run backend traffic among popular browsers.

## Weaknesses

- **[Confirmed]** Crowded surface — wallet, Rewards/Ads, Leo AI, VPN, News, Talk, Origin upsell. Users wanting a lean browser must disable much of it; reviewers and forum users cite this as a reason to leave.
- **[Confirmed]** P3A analytics and the daily usage ping are opt-out, not opt-in; enterprise policy documentation says P3A is enabled by default when unset. Brave calls P3A privacy-preserving; independent reviews still flag "usage data by default."
- **[Confirmed]** Brave runs an ad network and search engine — a business-model conflict that Helium and Vivaldi do not have.
- **[Independent]** The large patch/override surface is a maintenance and security-review burden; residual Google requests for extension updates are acknowledged by Brave.
- **[Recommendation]** Strict Rust rules exist partly because Chromium builds with GN, not Cargo; adding Rust to a Chromium fork is non-trivial.

## Memory management

**[Confirmed]** Chromium's multi-process model (browser, renderer, GPU, network, utility) plus **Memory Saver**: inactive tabs are deactivated, reloaded on access, support an exclusion list and show a dotted-circle favicon marker; a group policy can force maximum savings. No Brave-specific benchmark exists in official sources; third-party figures are not settled.

## Privacy approach

**[Confirmed]** Default-on Shields using EasyList/EasyPrivacy, uBlock Origin lists and Brave's own lists; fingerprint randomization per session/site; third-party cookies blocked with ephemeral partitioned storage offered instead; `.onion` referrer/origin stripped; WebRTC, Web Serial, Storage Access API and sensors restricted; Sync encrypted client-side; Tor private windows. **[Confirmed]** Brave also sends opt-out P3A and daily ping and offers opt-in Web Discovery Project. Stronger than stock Chromium, but not "zero network traffic."

## Customization

**[Confirmed]** Per-site Shields toggles and global defaults, themes/appearance, extensions, Brave Sidebar (Chromium side panel merged into it), Focus Mode, custom filters. UI layout customization is far narrower than Vivaldi's; Brave keeps Chromium's native Views UI with added panels.

## Relevant technologies

Chromium patch/override build, Rust `adblock-rust` via `cxx` FFI, filter-list compilation, network-state partitioning, ephemeral storage, encrypted sync chain, Tor integration, proxy services for Google endpoints, Chromium release-train alignment.

## What our project can learn

- **[Recommendation]** Adopt "privacy by default, visible per-site control"; Brave's Shields panel is a strong reference for showing what was blocked and allowing exceptions.
- **[Recommendation]** A blocking engine is a good Rust boundary: pure Rust core, small interface. On Servo we can run it in-process without FFI — an architectural advantage.
- **[Recommendation]** Keep a public, specific "deviations from upstream" document; it is invaluable for audits and trust.
- **[Recommendation]** Copy the release discipline: track upstream security fixes on a predictable train.

## What not to copy

- **[Recommendation]** Do not bundle an ad network, wallet, AI assistant or VPN into the core browser; keep integrations optional.
- **[Recommendation]** Make analytics opt-in or absent, never opt-out.
- **[Recommendation]** Avoid a massive override/patch surface; every deviation is future maintenance.

## Licensing

**[Confirmed]** `brave-core` and `brave-browser` are MPL-2.0 (file-level copyleft: modified MPL files stay MPL; new files may carry other licenses). Chromium is BSD-3-Clause. `adblock-rust` is MPL-2.0; the uBlock fork is GPL-3.0. MPL permits combining with other-licensed code at file granularity, but MPL files must remain open.

## Sources

| Source | URL | Date | Accessed | Supports |
|---|---|---|---|---|
| Brave Core README | https://github.com/brave/brave-core | Observed 2026-12-17 | 2026-12-17 | Architecture, build flow, adblock-rust FFI, MPL-2.0 |
| Brave Rust usage guide | https://github.com/brave/brave-core/blob/master/docs/rust.md | Undated | 2026-12-17 | Rust rules, cxx FFI, adblock engine |
| Brave Release Notes | https://brave.com/latest/ | 2–16 Dec 2026 | 2026-12-17 | v1.101.66, Chromium 159.0.8154.107 |
| Deviations from Chromium wiki | https://github.com/brave/brave-browser/wiki/Deviations-from-Chromium-(features-we-disable-or-remove) | Edited 25 Nov 2026 | 2026-12-17 | Disabled/proxied/modified features, residual Google requests |
| Brave Shields | https://brave.com/shields/ | Undated | 2026-12-17 | Shield features, fingerprint randomization, filter lists |
| Brave Advanced privacy | https://brave.com/privacy-features/ | Undated | 2026-12-17 | Sync encryption, P3A description, Tor, partitioning |
| Memory Saver help | https://support.brave.com/hc/en-us/articles/13383683902733 | Undated | 2026-12-17 | Memory Saver behaviour and site exceptions |
| P3A policy documentation (ADMX mirror) | https://gpedit.tplant.com.au/en-us/policy/BraveSoftware.Policies.Brave/BraveP3AEnabled | Undated | 2026-12-17 | P3A enabled by default when policy unset |
| Brave Release Schedule wiki | https://github.com/brave/brave-browser/wiki/Brave-Release-Schedule | 2026–2027 rows | 2026-12-17 | Chromium mapping and cadence |
