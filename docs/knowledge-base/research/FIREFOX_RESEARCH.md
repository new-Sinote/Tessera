# Firefox Research

> Research for the Rust + Servo desktop browser knowledge base. Accessed 2026-12-17.
> Labels: **Confirmed** = primary source; **Vendor claim** = maker's own statement; **Independent** = third party; **Recommendation** = our judgement; **Unknown** = not established from reviewed sources.

## Snapshot

| Field | Value |
|---|---|
| What | General-purpose desktop/mobile browser by Mozilla |
| Engine | Gecko (includes SpiderMonkey, Necko, WebRender, Stylo) |
| Languages | C++ core, Rust components, JavaScript UI, WebIDL/IPDL; Python tooling |
| License | MPL-2.0 per-file (GitHub API reports `NOASSERTION` because licenses are mixed) |
| Current release | **162.0**, Release channel, 2026-12-08 (Confirmed) |
| Source | `mozilla-firefox/firefox` (official); `mozilla/gecko-dev` is a superseded read-only mirror |

## What it is

Firefox is Mozilla's open-source browser and the reference consumer of the Gecko engine. Mozilla positions it as an independent, nonprofit-backed browser with privacy on by default and AI features that are opt-in (Vendor claim: firefox.com). The official repository `mozilla-firefox/firefox` showed 14,160 stars, 1,935 forks and a last push of 2026-12-16 (Confirmed, GitHub API). Release notes list 162.0 (2026-12-08) and active ESR lines ending at 153.9.0 and 140.17.0 (Confirmed, release notes index).

## Architecture and implementation languages

- **Engine**: Gecko bundles HTML parsing/rendering, layout, networking (Necko with NSS for TLS), JavaScript (SpiderMonkey), DOM/WebIDL, IPC, and OS widget abstractions (Confirmed, Firefox Source Docs "Gecko").
- **UI**: large parts of the browser UI are JavaScript; Gecko's docs describe SpiderMonkey as running "the JavaScript code that makes up the bulk of the UI". The UI uses privileged "chrome" code plus WebExtensions for third-party add-ons (Confirmed, Source Docs).
- **Process model**: multi-process. Content is separated from the browser; docs list content, plugin (historical), GPU, media, VR, file and socket processes, plus a utility process. Electrolysis (e10s) shipped in 2016; Fission adds site isolation, which "requires additional processes to separate HTML and JS for different sites" (Confirmed, "Gecko Processes").
- **IPC**: IPDL for native code, JSActors for frontend/JS (Confirmed, IPC docs).
- **Quantum (2017)**: introduced the Rust CSS engine **Stylo** and the GPU renderer **WebRender**, and Mozilla claimed lower memory use than competitors (Vendor claim, Mozilla blog 2017; Stylo/WebRender usage Confirmed in docs).
- **Rust and hardening**: Rust components sit in an otherwise C++ codebase; RLBox sandboxes third-party C/C++ libraries (Confirmed, Source Docs nav/overview).

## Strengths

- Very high web compatibility, standards participation, and a large extension ecosystem (AMO/WebExtensions).
- Independent governance and privacy-by-default posture: Enhanced Tracking Protection (vendor materials), Private Browsing, and telemetry controls.
- Long-lived ESR branches give enterprises a stable security-update target.
- Unusually thorough public engineering documentation (Source Docs) covering processes, memory, graphics and build.

## Weaknesses and risks

- Very large legacy C++ codebase: XPCOM, manual reference counting, and a cycle collector; Rust and RLBox mitigate rather than remove memory-safety risk.
- Multi-process isolation costs RAM (each content process has overhead).
- UX was historically conventional; sidebar refresh and vertical tabs only arrived in Firefox 136 (2025-03-04), and tab groups are newer still, so Firefox followed rather than led the sidebar-first trend (Confirmed, release notes 136; firefox.com features page).
- Build toolchain (`mach`, Clang) is heavy and slow for small teams (Confirmed, docs structure).

## Memory management approach

Firefox does **not** rely on a tracing GC for native objects. Confirmed mechanisms:

- **Reference counting** of XPCOM objects via `nsCOMPtr`/`RefPtr` (`xpcom/refptr`).
- **Cycle collector** for reference cycles that refcounting cannot free; GC/CC logs dump JS and C++ object graphs (docs: "GC and CC logs").
- **jemalloc**: Mozilla's allocator is a fork of Jason Evans's jemalloc (`memory/build/mozjemalloc.cpp`).
- **Memory reporting**: per-component memory reporters power `about:memory`, which can measure, diff, save reports, and trigger GC/CC (docs).
- **Process isolation** as a memory and security trade-off (Fission).

## Privacy approach

Privacy is a product pillar rather than an add-on: tracking protection, Private Browsing, and Mozilla's "Personal Data Promise" (take less, keep it safe, no secrets) on mozilla.org (Vendor claim). Firefox's site says AI features are optional (Vendor claim) and that Mozilla does not sell access to user data. Firefox 162 can import Arc spaces and favorites as bookmarks (Confirmed, 162.0 release notes). No independent audit of any specific 2026 telemetry flow was reviewed here (Unknown).

## Customization, UX and relevant technologies

- **UX**: vertical tabs, refreshed sidebar, tab groups, link previews (experimental in 139), customizable New Tab, AI chatbot choices in the sidebar (Confirmed for vertical tabs/sidebar in 136 notes; features page for tab groups/AI; link previews in 139 notes).
- **Customization**: WebExtensions, themes, `about:config`, developer tools; `userChrome.css`/`userContent.css` remain an unofficial advanced route (Confirmed, Zen docs describing the pref `toolkit.legacyUserProfileCustomizations.stylesheets`, a Firefox preference).
- **Technologies**: Stylo, WebRender, Neo (modern engine components), SpiderMonkey JIT, NSS, IPDL, Fluent localization, RLBox.

## What our Rust + Servo browser should learn

1. **Privacy by default is a differentiator**, not a settings checklist. Adopt tracker blocking and clear data-handling defaults from the start (Recommendation).
2. **The sidebar/vertical-tab direction is now validated by a major browser.** Firefox shipped it in 136 even though it did not lead there; our niche is doing it better, not merely having it (Recommendation).
3. **Process separation and a memory-reporting story matter.** With Servo embedding, confirm what isolation the embedder provides before claiming safety; plan a lightweight internal memory/accounting view from day one (Recommendation; Servo's process model for embedding is **Unknown** here).
4. **Documentation discipline**: Firefox's Source Docs are a model for explaining process model and memory accounting for future contributors (Recommendation).

## What not to copy

- Do not recreate XPCOM-style refcounting plus cycle collection; use Rust ownership, explicit handles and message passing (Recommendation).
- Do not attempt full multi-process isolation, extension compatibility, or Gecko-scale surface in an MVP; those require years and large teams (Recommendation).
- Do not treat `userChrome.css`-style raw CSS injection as a supported add-on API; it is brittle across releases (Recommendation).

## Status and maintenance

Active. 162.0 shipped 2026-12-08; repo actively pushed 2026-12-16; ESR 153.x and 140.x maintained (Confirmed). Large contributor base and formal release management (Confirmed). Mozilla's business model (search-default revenue) and sponsored content are reputational points competitors raise; no financial analysis was verified here (Unknown).

## Sources

Accessed 2026-12-17 for all.
| Name | URL | Date | Supports |
|---|---|---|---|
| Firefox 162.0 Release Notes | https://www.mozilla.org/en-US/firefox/162.0/releasenotes/ | 2026-12-08 | Version/date; Arc import; layout features |
| Firefox Release Notes index | https://www.mozilla.org/en-US/firefox/releases/ | — | Version list, ESR lines |
| Firefox 136.0 Release Notes | https://www.mozilla.org/en-US/firefox/136.0/releasenotes/ | 2025-03-04 | Updated sidebar, vertical tabs |
| Firefox 139.0 Release Notes | https://www.mozilla.org/en-US/firefox/139.0/releasenotes/ | 2025-05-27 | Link Previews (experimental), New Tab customization |
| Gecko overview | https://firefox-source-docs.mozilla.org/overview/gecko.html | — | Engine components, UI JS, e10s, Fission |
| Gecko Processes | https://firefox-source-docs.mozilla.org/ipc/processes.html | — | Process types and isolation rationale |
| IPC docs index | https://firefox-source-docs.mozilla.org/ipc/index.html | — | IPDL, JSActors, utility process |
| Reference Counting Helpers | https://firefox-source-docs.mozilla.org/xpcom/refptr.html | — | RefPtr/nsCOMPtr |
| GC and CC logs | https://firefox-source-docs.mozilla.org/performance/memory/gc_and_cc_logs.html | — | Cycle collector logging |
| about:memory | https://firefox-source-docs.mozilla.org/performance/memory/about_colon_memory.html | — | Memory reporting tools |
| mozjemalloc source | https://raw.githubusercontent.com/mozilla-firefox/firefox/main/memory/build/mozjemalloc.cpp | — | jemalloc allocator |
| Introducing Firefox Quantum | https://blog.mozilla.org/en/mozilla/introducing-firefox-quantum/ | 2017-11-14 | Stylo, WebRender, vendor memory claim |
| Firefox features page | https://www.firefox.com/en-US/ | — | Vendor privacy/AI positioning |
| Firefox private browsing page | https://www.mozilla.org/en-US/firefox/features/private/ | — | Tracking protection, data promise |
| GitHub API: mozilla-firefox/firefox, mozilla/gecko-dev | https://api.github.com/repos/... | live | Stars, push dates, mirror status |
