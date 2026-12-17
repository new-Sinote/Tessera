# ungoogled-chromium — Competitive Research

**Accessed:** 2026-12-17  
**Current state observed:** repository tag `159.0.8154.58-1`; `chromium_version.txt` on `master` = `159.0.8154.58`.  
**Evidence labels:** **[Confirmed]** = inspected in official repo/docs or directly observed; **[Project claim]** = stated by the project without independent verification here; **[Independent]** = third-party report; **[Recommendation]** = our own advice.

## What it is

**[Confirmed]** ungoogled-chromium is a transparent patch set and build configuration applied to upstream Chromium source. It is not a separate browser engine and does not ship its own UI. Its stated objectives, in priority order, are: Chromium without dependency on Google web services; behaviour as close as possible to default Chromium (a "drop-in replacement"); and optional privacy/control/transparency tweaks that mostly require manual activation. The common repository holds patches, configuration files, and Python tooling; platform-specific packaging lives in sibling repositories (e.g. `ungoogled-chromium-windows`, `-macos`, `-debian`, `-android`). The README explicitly says downloadable binaries are contributor-provided, not official, and may not be reproducible. **[Confirmed]** License: BSD-3-Clause. **[Independent]** Wikipedia dates the project to 14 December 2015; its infobox listed 148.0.7778.178-1 (May 2026), which is stale relative to the repository tags observed on 2026-12-17.

## Architecture

**[Confirmed]** From `docs/design.md`, the project has two parts:

1. **Configuration**
   - `chromium_version.txt`, `revision.txt`, `flags.gn` (GN build arguments).
   - **Source-file processors:** *binary pruning* removes prebuilt executables/libraries listed in `pruning.list`, replacing them with system or built alternatives; *domain substitution* rewrites Google and other domains in source to non-existent names ending in `qjz9zk`. A patch blocks requests to those domains and shows an info bar. The design doc calls domain substitution "crude" and "may not be easily undone".
   - **Patches** in GNU Quilt layout (`patches/series`) under `core/` (Google services, background requests, binaries) and `extra/` (control/transparency), with borrowed sets from Debian, Inox, Bromite, Iridium, openSUSE, Ubuntu.
2. **Packaging** — download/unpack source, prune, apply patches, substitute domains, bootstrap GN, `gn gen`, `ninja`, package.

This is a source-rewriting build system rather than a runtime feature layer.

## Languages, engine, and memory

- **Implementation languages [Confirmed]:** upstream Chromium is predominantly C++ (with WebUI assets); ungoogled-chromium's own contribution is mainly Python tooling plus patch files and config lists.
- **Rendering engine [Confirmed]:** Blink and V8 inherited from Chromium; the UI is stock Chromium Views/WebUI, only patched.
- **Memory management [Confirmed]:** nothing in `design.md` or the README describes a custom allocator, process model, or tab-suspension feature. It inherits Chromium's multi-process architecture and memory behaviour unchanged. No project-specific memory figures exist to cite; we did not benchmark it.

## Strengths

- **[Confirmed]** Very small, auditable delta on top of Chromium; easy to see exactly what changed.
- **[Confirmed]** Fail-safe runtime blocking of substituted domains, independent of whether upstream removes a Google integration.
- **[Confirmed]** Broad platform support (Linux distributions, macOS/Homebrew, Windows and Android packaging repos, BSD ports) and many distro packages.
- **[Project claim]** No telemetry or background requests to Google services; Safe Browsing disabled so no Google blacklist fetches (FAQ recommends uBlock Origin/uMatrix instead).

## Weaknesses

- **[Confirmed]** No official binaries; contributor builds' authenticity "cannot be guaranteed". No built-in auto-update (FAQ).
- **[Confirmed]** Safe Browsing is disabled with no built-in replacement; phishing/malware warning depends on user-installed extensions.
- **[Confirmed]** Chrome Web Store installation is manual (CRX URL, drag-and-drop, or the third-party `chromium-web-store` extension); extensions do not auto-update without extra tooling.
- **[Confirmed]** Widevine/DRM must be installed manually from another browser, and Google sign-in/FIDO can be broken; site data is set to delete when all windows close by default, which logs users out (FAQ).
- **[Independent]** It inherits every Chromium security update only after patches are rebased; update latency is not benchmarked here.
- **[Confirmed]** It adds no anti-fingerprinting, ad blocking, or tab-management features.

## Privacy approach

**[Confirmed]** Privacy is structural, not feature-based: remove Google service code, block substituted domains, strip prebuilt binaries, and expose flags. **[Confirmed]** It does *not* provide Brave-style fingerprint randomization or a bundled content blocker. Domain substitution is a unique defensive idea: even an unpatched call to a Google endpoint cannot resolve.

## Customization

**[Confirmed]** Additional command-line switches and `chrome://flags`, a "No Search" omnibox provider, editable search-engine suggestions URL, forced pop-ups-to-tabs, disabled omnibox URL formatting and intranet redirect detection. There is no bespoke UI customization; the UI is upstream Chromium.

## Relevant technologies

Quilt-style patch series, GN/Ninja, Python build/patch tooling, source-tree binary pruning, regex domain substitution with HSTS preload excluded (FAQ), platform packaging repos, contributor build artifacts.

## What our project can learn

- **[Recommendation]** Keep our own delta small and enumerable; separate "core" (security/privacy invariants) from "extra" (UX) changes as this project does.
- **[Recommendation]** A fail-safe allow/deny list with visible notification is a good pattern for telemetry endpoints. We should ensure no telemetry by default and document every outbound request.
- **[Recommendation]** Treat build reproducibility and signed releases as first-class, because ungoogled-chromium's biggest practical weakness is the trust gap created by contributor-only binaries and no auto-update.

## What not to copy

- **[Recommendation]** Do not disable Safe Browsing-class protection without a replacement; we should plan for local/extension-based safety lists.
- **[Recommendation]** Do not make DRM and extension installation manual chores unless forced to; those are user-visible regressions.
- **[Recommendation]** Do not copy the "tweaks are manual and off by default" stance for essential protections; privacy should be a sane default in our own UI.

## Licensing

**[Confirmed]** BSD-3-Clause for the repository. Upstream Chromium is BSD-3-Clause; borrowed patch sets retain their own licenses. This permissive license allows reuse of tooling with attribution, but any Chromium source remains under Chromium's license.

## Sources

| Source | URL | Date | Accessed | Supports |
|---|---|---|---|---|
| ungoogled-chromium GitHub README | https://github.com/ungoogled-software/ungoogled-chromium | Undated; observed 2026-12-17 | 2026-12-17 | Objectives, features, contributor binaries, BSD-3-Clause |
| Design documentation | https://github.com/ungoogled-software/ungoogled-chromium/blob/master/docs/design.md | Undated | 2026-12-17 | Patch/processor/packaging architecture |
| `chromium_version.txt` and tags API | https://github.com/ungoogled-software/ungoogled-chromium/blob/master/chromium_version.txt ; https://api.github.com/repos/ungoogled-software/ungoogled-chromium/tags | Observed 2026-12-17 | 2026-12-17 | Version 159.0.8154.58 / tag 159.0.8154.58-1 |
| Wiki FAQ | https://ungoogled-software.github.io/ungoogled-chromium-wiki/faq | © 2026 | 2026-12-17 | Safe Browsing off, extension install process, no auto-update, site-data default, Widevine |
| Wikipedia: Ungoogled Chromium | https://en.wikipedia.org/wiki/Ungoogled_Chromium | Stable release 20 May 2026 | 2026-12-17 | Initial release date, engine; noted as stale |
