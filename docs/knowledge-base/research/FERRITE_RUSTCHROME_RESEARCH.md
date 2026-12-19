# Ferrite / RustChrome - Competitive Research (priority 7: lightweight implementations)

**Accessed:** 2026-12-19
**Labels:** **[Verified]** = from the project's own README/repo on 2026-12-19. **[Project claim]** = stated by the project. **[Interpretation]** = our analysis.

## Ferrite (`cmdralph/Ferrite`)

- "A desktop web browser written from scratch in Rust, with its own engine and a GPUI interface." **[Verified]** (repo About text, GitHub page 2026-12-19)
- 1 star, 0 forks, 595 commits on `main`, no releases. Repo layout: `crates/`, `docs/`, `fuzz/`, `tests/`, `vendor/`, plus `ARCHITECTURE.md`, `PROGRESS.md`, `HANDOFF.md`, `TESTING.md`. **No licence declared.** **[Verified]**
- Significance for us: a from-scratch engine is the opposite strategy to our CEF embedding - useful only as a source of ideas around fuzzing/architecture docs. The `fuzz/` + `HANDOFF.md`/`PROGRESS.md` documentation habit is worth noting. **[Interpretation]**
- Do not copy any code (no licence). Its `ARCHITECTURE.md` may be read for ideas.

## RustChrome (`RustChrome/RustChrome`)

### What it is
"A fast, private, Chrome-familiar browser - written in Rust, shipped as one small binary." **MIT**. It is a lean shell over the system engine: **WebKitGTK on Linux, Microsoft Edge WebView2 on Windows**. It explicitly is "not another Blink fork." ~1.8k lines in one GTK3 file on Linux, no framework. **[Verified]** ([README](https://github.com/RustChrome/RustChrome))

### Privacy model (their headline)
- **One generic machine, every session:** fixed 1280x800 screen, 1x pixel ratio, 2 cores, 4 GB RAM, English-only, UTC, zero plugins, **canvas reads salted with per-session noise** (stable in-session, different each launch), WebGL/WebRTC neutralised in Strict mode, media devices closed, every permission denied. User agent matches the real engine. Honest: "not anonymity - does not hide your IP."
- **Private Session by default:** on exit it clears cookies/localStorage/IndexedDB/service workers/caches/HSTS before quitting; a Standard Session setting opts into staying signed in; "New identity" wipes mid-session and rotates the canvas salt.
- **No history file at all.** Zero telemetry; no update checks.
- Documented claim-by-claim in `docs/PRIVACY.md` with verified/partial/not-implemented labels - an honesty pattern worth copying. **[Verified]**

### Features
Tabs with per-tab zoom persisted across launches, bookmarks (Ctrl+D, bar, `about:` page), find in page, six built-in themes, search engines (incl. custom), downloads straight to `~/Downloads`, userscripts from a folder or URL. Environment switches for hardware acceleration/lean mode/UI zoom. **[Verified]**

### Performance (their measurement; recorded for method, not as a claim of ours)
~0.5 s cold start, ~0% idle CPU, ~380 MB with a page open (~320 MB low-memory). The idle figure came from killing WebKitGTK's overlay-scrollbar repaint loop, which burned ~19% CPU. **[Project claim]**

### Roadmap (their list)
EasyList-based filtering, per-site zoom memory, incognito windows, keyboard tab search, optional tracker blocking with a per-site shield, packaged `.deb`/`.rpm`. **[Verified]** - i.e. they are behind us on adblock/per-site-zoom/db-backed history, ahead on the privacy-by-default philosophy.

### What our project can learn
1. **Claim-by-claim verification doc** (`PRIVACY.md` with verified/partial/not-implemented) - adopt as a KB pattern.
2. **Per-session canvas salt + generic fingerprint defaults** as a possible R6 "block fingerprinting" implementation direction (currently our toggle is not enforced).
3. **Session-by-default as a *choice*** - Tessera persists by default (human convenience); their option shows a clean way to offer "clear on exit" in settings (R1 leftover: clear-browsing-data).
4. **Environment switches for memory vs acceleration** - we already have `TESSERA_DISABLE_GPU`.
5. Docs set (`QA.md`, `SECURITY-REVIEW.md`, `PERFORMANCE.md`, `RELEASE.md`) as a template for release 1.

### What not to copy
Their engine choice (WebView2/WebKitGTK - no sandbox bootstrap of ours, no CEF handlers), their no-history default (users expect history), one-file GTK structure (we are egui).

### Licensing
RustChrome MIT - adaptable with attribution. Ferrite: no licence - ideas only.

## Sources

- https://github.com/cmdralph/Ferrite (repo page, accessed 2026-12-19)
- https://github.com/RustChrome/RustChrome (README, accessed 2026-12-19)
- RustChrome docs: PRIVACY.md, QA.md, SECURITY-REVIEW.md, PERFORMANCE.md (referenced)
