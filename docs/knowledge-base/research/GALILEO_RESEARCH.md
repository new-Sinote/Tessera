# Galileo Browser and Engine: Public-Source Research

**Research date:** 2026-12-17  
**Scope:** Public evidence about Galileo Browser, Galileo Engine, and their reusable artifacts. Claims are separated into confirmed public facts, unverified project claims about private source, assessments, and open questions.

## Executive verdict

**Assessment:** Galileo is a 2026, Servo-derived browser project with an ambitious and unusually transparent public narrative, but it does **not** currently publish a browser engine, browser shell, or extension runtime that we can inspect or reuse. Its public GitHub organization contains only three repositories: the project website, an extension catalog with three reviewed packages, and a fork of Servo's `mozjs` SpiderMonkey bindings. There is no public Galileo Browser release. The project itself states that compatibility, isolation, performance, packaging, signing, recovery, and update security remain open gates [1][2][3][6].

The practical value for a Servo-based browser project is therefore narrower than the website's language might suggest: the catalog's packaging/review model, its manifest fixtures, the uBlock Origin compatibility target, and the `mozjs` fork's embedding/isolation work are useful references. Galileo's browser extension code is not public. Its assertions that a Manifest V2 runtime exists and runs reviewed packages come from project-controlled evidence and cannot be independently reproduced from the public repositories.

## What Galileo is

**Confirmed public fact:** The website describes two layers. *Galileo Engine* is the Servo-derived engine and integration layer; *Galileo Browser* is the desktop product built on it. The project says its fork began on 26 July 2026, and the roadmap reports 5,099 commits after the standalone import and a reviewed head at commit `99af1539f340` through 30 August 2026 [1][2].

The site is explicit that the product is not ready for everyday or security-sensitive use. The roadmap lists broad compatibility, process isolation and a complete threat model, a performance baseline, cross-platform packaging, signing, update security, recovery, and accessibility as open release gates. The browser page says plainly: “There is no public release today.” [2][3]

The project also describes its method as AI-assisted and human-owned. Its stated intention is to offer generally useful fixes back to Servo where they fit Servo's contribution policy [3]. That is a future intention, not public evidence of upstream adoption.

## Public-source inventory

| Repository at `github.com/GalileoBrowser` | What is public | Limits |
|---|---|---|
| `galileoengine-site-v2` | Project website source; the public roadmap, browser, platform, and audit pages | Marketing and self-reported evidence, not browser implementation |
| `GalileoExtensions` | Reviewed extension catalog, three extension packages, build/validation scripts, site assets | No engine runtime, manifest converter, background host, or Chrome API implementation |
| `mozjs` | Fork of `servo/mozjs` with 75 branches, including active Galileo-specific work | Default branch carries no Galileo-specific changes; no releases published |

**Confirmed public fact:** GitHub's organization API listed exactly these three public repositories on the access date. The `GalileoEngine` repository linked from the catalog README returns HTTP 404, so links to browser source are not public [4][5].

The absence of a public browser release and engine repository is the central constraint on this research. Feature descriptions on the website should be read as **project claims about private source and fixtures**, not as inspected code.

## GalileoExtensions: a catalog and compatibility fixture, not a runtime

The `GalileoExtensions` README defines the repository as the source of the official reviewed extension catalog. It says the current runtime is “intentionally bounded”: it can install reviewed Manifest V3 packages containing static `declarativeNetRequest` rules, browser-parsed `content_scripts.css`, and browser-owned toolbar metadata. It also carries digest-verified executable *runtime packages* that stay disabled until permission review and explicit enablement [4].

The catalog source (`catalog/catalog.source.json`) is marked `pre-alpha` and contains three entries [7]:

1. **Galileo Tracker Shield 0.2.0** (`network-rules-and-content-css`). Supports Manifest V3 metadata, static `declarativeNetRequest` block rules, content CSS, and browser-owned toolbar summary. It explicitly does **not** support background/service-worker scripts, JavaScript content scripts, popup execution, dynamic/session rules, or automatic updates.
2. **Galileo Haptic Feedback 0.1.0** (`runtime-package`, Android only). Uses an MV3 JavaScript content script, local extension storage, `navigator.vibrate()` feature detection, and delegated gestures. It is not for desktop.
3. **uBlock Origin 1.73.0** (`runtime-package`, Manifest V2). Listed as supporting MV2 background-page and browser-action metadata, JavaScript content-script registration, package resources/locales, and Galileo's browser-owned `webRequest`, `tabs`, `storage`, `alarms`, `contextMenus`, and `webNavigation` surfaces. The catalog explicitly lists as unsupported: full isolated-DOM and popup-to-page mediation, `filterResponseData` streaming parity, automatic updates or unattended install, and any claim of Chrome/Firefox parity [7][9].

The uBlock Origin directory is a review-first repackaging of the upstream Chromium release. Its `GALILEO_SOURCE.md` states that the upstream files are retained, that popup-to-page DOM mediation, isolated-world semantics, response-body filter streaming, and automatic updates remain browser work, and that the upstream license is GPL-3.0-or-later [8]. Its manifest is an unmodified-looking MV2 manifest with `background.page`, `browser_action.default_popup`, three content-script entries, `incognito: "split"`, `webRequestBlocking`, `unlimitedStorage`, and `<all_urls>` [9].

**Confirmed public fact:** Public repository content is catalog, package, site, build, and test material. The build creates deterministic archives whose SHA-256 digests are calculated from the exact published bytes; it does not contain Galileo's browser-side extension implementation [4]. The catalog's install link hands off to `servo:addons?catalog=<id>`, which requires Galileo's private browser shell to interpret.

**Assessment:** This is a sensible trust-oriented catalog design: fixed packages, digest checks, explicit permission review, disabled-by-default installation, and labels for missing behaviour. It is not evidence that the browser implements broad extension compatibility. The catalog's own compatibility lists should be treated as the authoritative public description of what Galileo claims to run.

**Minor verification note:** The README points to `extensions.galileobrowser.com`; that hostname did not resolve from the research environment. The GitHub Pages catalog endpoint `https://galileobrowser.github.io/GalileoExtensions/catalog.json` did respond during the same session. This may be an environment or DNS issue and should be rechecked rather than treated as a permanent defect.

## The `mozjs` fork: active public SpiderMonkey work

**Confirmed public fact:** `GalileoBrowser/mozjs` is described as “Servo's SpiderMonkey fork.” Its workspace `Cargo.toml` declares `MPL-2.0`, although GitHub's detected-license field is empty [10]. The fork is active: its last push was 16 December 2026, and it has 75 remote branches. Its default branch `main` (commit `4240999aef48`, 30 August 2026) is 29 commits *behind* upstream `servo/mozjs:main` and ahead by zero; default `main` therefore has no Galileo-specific changes [11].

The Galileo work lives on feature branches:

- `codex/galileo-spidermonkey-153` (tip `43703279c2c2`, 13 December 2026) is 59 commits ahead of and 0 behind upstream `servo/mozjs:main`. It adds Galileo glue-ABI workflow material, `mozjs-sys/GALILEO_GLUE_ABI.md`, patch `0055-galileo-embedding.patch`, build-script changes, ICU fixes, and a SpiderMonkey 153 ESR / `mozjs` 0.29.1 migration [11][12].
- `codex/integrate-main-engine` (tip `7fcb86086e83`, 6 December 2026) is 33 commits ahead and 44 behind upstream. It carries `GALILEO_GLUE_ABI.md`, trusted-script-function-argument and retained-runtime-update patches, and glue ABI tests.
- `experimental/security-main-merge-20261211` merges the main-engine branch with security work including structured-clone and string wipes. Other branches add structured-clone buffer wiping and isolated-global binding isolation [11].

The glue-ABI document is the most useful public design artifact. It describes an ABI sentinel, `GalileoMozjsGlueAbi_140_12_33`, and moves ownership, proxy, isolated-realm, JIT-teardown, and WebAssembly helpers into the shared `libjsglue` archive. It also documents a frontend-only script-compilation/stencil bridge, a native-function source policy, Explicit Resource Management, and stable `Map`/`WeakMap` insertion methods. The fork is intended to be consumed through a Cargo `[patch.crates-io]` pinned to an immutable Git revision. The document explicitly says this integration does not enable a security/Oxide browser branch or a default multiprocess isolation mode [13].

**Important caveat:** the ABI document describes an intended release tag, `galileo-mozjs-glue-abi-140.12.33`, with cross-platform assets and provenance checks, but the repository's public releases endpoint returned no releases. The default branch is not the Galileo work. Anyone using this fork must pin a specific branch commit and accept the cost of merging upstream; `main` alone is not a Galileo deliverable [11][13].

**Assessment:** the branches provide credible evidence of serious JS-engine embedding work, especially around realms, global bindings, structured-clone security, and native glue contracts. They do not disclose the browser shell, extension runtime, or engine integration code.

## Project claims versus verifiable evidence

The roadmap is more careful than a typical product page: it distinguishes source-existence counts from passing results. Even so, most numbers describe private source and cannot be independently checked.

| Claim | Source | Evidence status |
|---|---|---|
| 5,099 commits after import; 1,021 Rust test functions across 26 shell test files; 3,598 Python harness test functions; 82 extension fixture manifests | Roadmap, reviewed at `99af1539f340` | Project claim about private source; counts are test *definitions*, not pass counts |
| 286/286 selected WPT subtests in three named files (13 Aug 2026) | Roadmap | Project-reported, explicitly a fixed narrow shard, not general web compatibility |
| 54/68 feature areas observed partial (18 Aug snapshot); later changes touch 67/68 declared scopes | Roadmap and audit data [2][15] | Observed partial code is not a focused qualification pass; audit reports latest hosted qualification `unavailable-pre-execution` and no fresh passing signal |
| Manifest V2 background pages, content scripts, storage, messaging, permissions, and network interception exist; uBlock Origin 1.73.0 passed a bounded package gate | Roadmap, browser page, catalog | Private runtime plus public package; full isolated-DOM, response streaming, and update semantics are explicitly unqualified |
| Cloudflare Turnstile dummy-key canary passed 3/3 modes, and a clean-profile YouTube journey completed | Roadmap | Bounded fixtures/single-site runs; roadmap notes a 4.056-second freeze in one run and no production clearance |
| Engineering pre-alpha package is unsigned | Roadmap | Project-reported open gate |

**Assessment:** the evidence supports “an active prototype with public compatibility fixtures and JS-engine work.” It does not support claims of broad compatibility, hostile-page isolation, production performance, or release readiness. No credible independent coverage of Galileo Browser was located in searches performed for this research; the public narrative is essentially project self-published.

## Reuse and integration value

**Recommendation — do not plan to reuse Galileo browser or extension-runtime code.** None is public. The public artifacts have these realistic uses:

- **Catalog and review workflow:** the `GalileoExtensions` catalog schema, deterministic package creation, digest pinning, capability lists, disabled-by-default install, and explicit enable review are useful patterns for a trust-first extension store, subject to MIT-license attribution [4][7].
- **Compatibility test fixtures:** the three manifests and packages are concrete examples for testing manifest parsing, static DNR, content CSS, MV2 browser-action metadata, and permission review. uBlock Origin is a demanding MV2 target, but it is GPL-3.0-or-later and should be handled as a test dependency with license review rather than casually vendored [8][9].
- **`mozjs` engineering reference:** if a Servo browser uses `mozjs`, the glue-ABI branches are worth reading for realm isolation, structured-clone wiping, ABI mismatch checks, and frontend-only compilation. Direct reuse would require MPL-2.0 compliance, pinning mutable branch commits, and carrying or upstreaming divergence [10][13].
- **Roadmap as research hypotheses:** the private runtime's API list tells us which surfaces Galileo found necessary for uBlock Origin (background pages, content scripts, storage, messaging, tabs, webRequest, webNavigation, alarms, contextMenus). It is not an implementation guide or conformance proof.

## Open questions

- Will Galileo publish `GalileoEngine`, or an installable browser/pre-alpha package, and under what license?
- Can its private test harness and retained evidence be reproduced independently? What are the contents of the 82 extension manifests and the uBlock package gate?
- How are extension processes isolated, how is host permission scoped to frames/tabs, and how are updates signed and revoked?
- Does the `mozjs` fork intend to submit changes upstream, or remain a pinned downstream divergence?
- Which branch/commit is the intended stable base for the 153 ESR migration, given the lack of releases and the split between `main`, 153, and security branches?

## Sources

| # | Source | URL | Date | What it supports |
|---|---|---|---|---|
| 1 | Galileo homepage | https://galileobrowser.com/ | Undated; accessed 2026-12-17 | Project identity, 26 Jul 2026 fork date, development status, AI-assisted/human-owned method |
| 2 | Galileo Roadmap | https://galileobrowser.com/roadmap/ | Undated, current through 30 Aug 2026; accessed 2026-12-17 | Gates, commit/test counts, bounded WPT, Turnstile and YouTube claims, no public release |
| 3 | Galileo Browser page | https://galileobrowser.com/galileo-browser/ | Undated; accessed 2026-12-17 | Product scope, private MV2 runtime claims, uBlock preview limits, no public release |
| 4 | Galileo Extensions README | https://github.com/GalileoBrowser/GalileoExtensions | Undated; accessed 2026-12-17 | Bounded runtime description, install review, digest verification, uBlock limits, license |
| 5 | GitHub organization and repository API | https://github.com/GalileoBrowser | Undated; queried and accessed 2026-12-17 | Only three public repos; `GalileoEngine` link returns 404 |
| 6 | Galileo Platform page | https://galileobrowser.com/platform/ | Undated; accessed 2026-12-17 | Engine/product boundary, private-source framing, open gates |
| 7 | Catalog source | https://github.com/GalileoBrowser/GalileoExtensions/blob/main/catalog/catalog.source.json | Undated; accessed 2026-12-17 | Pre-alpha status and capability lists for all three packages |
| 8 | uBlock Origin source record | https://github.com/GalileoBrowser/GalileoExtensions/blob/main/extensions/ublock-origin/GALILEO_SOURCE.md | Undated; accessed 2026-12-17 | Upstream 1.73.0 provenance, GPL-3.0-or-later, remaining compatibility gaps |
| 9 | uBlock Origin package manifest | https://github.com/GalileoBrowser/GalileoExtensions/blob/main/extensions/ublock-origin/manifest.json | Undated; accessed 2026-12-17 | MV2 structure, background page, popup, permissions, content scripts |
| 10 | `mozjs` repository and workspace | https://github.com/GalileoBrowser/mozjs | Undated; accessed 2026-12-17 | Fork description, MPL-2.0 workspace declaration, no detected license |
| 11 | `mozjs` branches, commits, and compare API | https://github.com/GalileoBrowser/mozjs/branches | Branch tips dated 2026-10-11 to 2026-12-13; accessed 2026-12-17 | Branch tips/dates, 75 branches, ahead/behind counts, no releases, `main` behind upstream |
| 12 | SpiderMonkey 153 branch | https://github.com/GalileoBrowser/mozjs/tree/codex/galileo-spidermonkey-153 | Tip 2026-12-13; accessed 2026-12-17 | 153 ESR/`mozjs` 0.29.1 work, workflow material, embedding patch |
| 13 | Galileo glue ABI document | https://github.com/GalileoBrowser/mozjs/blob/codex/integrate-main-engine/mozjs-sys/GALILEO_GLUE_ABI.md | Undated; accessed 2026-12-17 | ABI design, realm/glue helpers, pinning method, no default multiprocess/security mode |
| 14 | Extensions commit history | https://github.com/GalileoBrowser/GalileoExtensions/commits/main | Commits 2026-08-16 to 2026-08-24; accessed 2026-12-17 | Eight catalog commits; public activity window |
| 15 | Galileo audit data | https://github.com/GalileoBrowser/galileoengine-site-v2/blob/main/data/galileo-audit.json | Captured 2026-08-18 and 2026-08-31; accessed 2026-12-17 | 54/68 partial snapshot, test-definition counts, 67/68 source-path activity, latest hosted qualification status |
