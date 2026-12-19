# Magnetite - Competitive Research (priority 1: closest architectural reference)

**Accessed:** 2026-12-19
**Labels:** **[Verified]** = from the project's own README/repo/docs on 2026-12-19. **[Project claim]** = stated by the project but not independently checked. **[Interpretation]** = our analysis.

## What it is

Magnetite is an open-source desktop browser written in **Rust on CEF (Chromium)**, built around a sidebar. It began as "a new home for the workflow of the Arc browser" and has grown into an independent product. License **EUPL-1.2**; project marks held by StackForge UG (Germany). **[Verified]** ([README](https://github.com/magnetite-browser/magnetite), [magnetitebrowser.org](https://magnetitebrowser.org))

It is the closest architectural peer to Tessera in the reference set: same engine family (CEF), same language for the shell (Rust), same sidebar/Spaces-first product shape. **[Interpretation]**

## Current state

- Runs on **its own CEF build** (`magnetite-browser/magnetite-cef`: official CEF plus H.264/AAC/HEVC decoders and Magnetite's patches), pinned by `scripts/cef.sh`. Recent release notes cite **CEF 156.0.31 (Chromium 156.0.8078.x)**. **[Verified]**
- **No public releases yet**; users build from source. The README warns to expect breaking changes, including to the on-disk data format. **[Verified]**
- Developed and used daily on **macOS (Apple silicon)**; Linux and Windows builds start and pass the tests. **[Verified]** Windows installer is **not code-signed yet** (SmartScreen warning). **[Verified]**
- ADR-driven process (`docs/adr/`), per-feature specs in `docs/spec/` that end with "what it still lacks", and a written security model (`docs/design/security.md`). **[Verified]** This documentation discipline is itself a model worth adopting. **[Interpretation]**

## Features (from the README)

- **Sidebar model:** Spaces (own icon, colour, pinned tabs, today tabs), Favorites grid shared across Spaces, pinned tabs and folders, "today" tabs that auto-archive after 12h (configurable), per-Space bookmarks, sidebar hide/slide-out. **[Project claim]**
- **Command bar** (`Cmd+T`) for addresses, searches, open tabs, bookmarks, history, archive, commands; keyword site search (`gh rust`). **[Project claim]**
- **Split view up to four panes** with draggable dividers; **Peek** (Shift+click preview); mini windows; clean-link copy. **[Project claim]**
- **Archive on close** with searchable archive and reopen; history retention 7/30/90 days or none, never synced. **[Project claim]**
- **Downloads in the sidebar**: drag a finished download onto a page or another app; pause/cancel; trash. **[Project claim]**
- **Tab unloading** after 4h hidden (Favorites/"Keep active" exempt). **[Project claim]**
- **Logins kept apart per Space**: shared, separate, or forgotten-on-quit; a Favorite can hold its own account; site controls (permissions, zoom, clear site data) behind the address row. **[Project claim]**
- **Optional E2E-encrypted sync** with a 24-word key, no account, self-hostable server, per-Space opt-in. **[Project claim]**
- **Chrome extensions** (MV2 unpacked supported), Chromium find/PDF/DevTools, passwords/autofill, media controls, PiP, protected video via the system engine when a service demands a "verified browser", capture, smart folders (GitHub/GitLab/Jira/YouTrack). **[Project claim]**
- **Import** from Arc, Chromium browsers, Firefox and Zen (spaces, tabs, groups, bookmarks); never reads passwords, cookies or history. **[Project claim]**

## Privacy posture

No telemetry, analytics or account. Network contacts are limited to: sites opened, user-connected services (sync, smart folders), GitHub for update checks, and Google's component server (Widevine + certificate lists). Page translation and Safe Browsing are deliberately left out because they would need Google services. **[Verified]** This "list every endpoint you talk to" honesty matches Tessera's design rules. **[Interpretation]**

## Strengths

- The only reference doing **everything Tessera plans to do with the same engine and language** at once: Spaces, split view, unloading, per-Space isolation, archive, sync, imports. **[Interpretation]**
- Maintains its own CEF build and Rust bindings fork, so it can include proprietary codecs and patches we currently cannot (our protected-video gap). **[Verified/Interpretation]**
- Strong spec/ADR/security-doc culture; signed update list with SHA256SUMS. **[Verified]**
- Clear privacy-by-default story with an explicit endpoint list. **[Verified]**

## Weaknesses and risks

- Pre-1.0, no releases, on-disk format unstable. **[Verified]**
- Windows support is secondary (macOS is the daily driver): "builds start and pass tests" is weaker than "used daily" on Windows. For Tessera, whose only platform is Windows, this is a caution against trusting cross-platform claims without per-OS evidence. **[Interpretation]**
- Maintaining a CEF fork plus custom bindings is a large ongoing cost. **[Interpretation]**
- EUPL-1.2 is a copyleft licence: code copied into a distributed product must be offered under EUPL with source. **[Verified metadata]**

## What our project can learn

Adopt the *ideas* (never the code, EUPL):

1. **Spaces as the top-level container with per-Space session isolation** - our private context is a start; per-Space contexts are the deeper pattern. **[Recommendation]**
2. **Archive-on-close + auto-archive** as a tab-lifecycle policy for R4 (freeze/discard) - complements unloading. **[Recommendation]**
3. **Import from Arc/Zen/Chromium/Firefox** - a differentiator for onboarding (post-R3). **[Recommendation]**
4. **Spec files that end with "what it still lacks"** - honest documentation pattern we should copy. **[Recommendation]**
5. **Endpoint disclosure list** - we already do this in settings copy; keep it.
6. **Signed update metadata + SHA256SUMS** for R7 packaging.

## What not to copy

- Its CEF fork/own-bindings approach unless we need codecs badly enough to take on that maintenance.
- EUPL-licensed code into our tree.
- Declaring multi-OS support without per-OS daily-driver evidence.

## Licensing

EUPL-1.2 (copyleft, per-file source obligations on distribution). Ideas, patterns and observed behaviour are not restricted; code reuse requires EUPL compliance. We do not copy its code. **[Verified metadata]**

## Sources

- README: https://github.com/magnetite-browser/magnetite (accessed 2026-12-19)
- Site: https://magnetitebrowser.org (accessed 2026-12-19)
- CEF build fork: https://github.com/magnetite-browser/magnetite-cef (accessed 2026-12-19)
- Security model: https://github.com/magnetite-browser/magnetite/blob/v0.0.26/docs/design/security.md (via search snippet, 2026-12-19)
