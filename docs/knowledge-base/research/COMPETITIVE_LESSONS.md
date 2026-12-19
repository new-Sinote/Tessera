# Competitive Lessons - what to learn from each peer and apply in Tessera

**Date:** 2026-12-19
**Purpose:** one actionable synthesis of the per-project research, in the owner's priority order. Each section says what to learn *and* how it would land in Tessera; the final matrix maps every idea to a roadmap stage (R4-R7 or a recorded leftover). Source docs: `MAGNETITE_RESEARCH.md`, `OYA_RESEARCH.md`, `WOVEN_RESEARCH.md`, `CEF_INTEGRATION.md` (§9), `IMC_BROWSE_RESEARCH.md`, `ZEN_RESEARCH.md`, `FLOORP_RESEARCH.md`, `FERRITE_RUSTCHROME_RESEARCH.md`.
**Rule:** every entry is an idea or an observed behaviour - never copied code from copyleft/unlicensed projects. Licensing per source is in each research doc.

---

## 1. Magnetite (closest architectural peer)

**Learn:**
- Spaces as a first-class container with **per-Space session isolation** (shared / separate / private logins), not just tabs-in-groups.
- **Archive-on-close + auto-archive** for today tabs; closed means archived, searchable, restorable - a kinder lifecycle than destroy.
- **Tab unloading after N hours hidden**, with Favorites and "Keep active" exempt.
- **Import from Arc / Chromium / Firefox / Zen** at first start, reading only bookmarks/tabs/spaces.
- Spec files that end with **"what this feature still lacks"**; an explicit **endpoint disclosure** list.
- **Signed update metadata + SHA256SUMS**; sidebar downloads you can drag onto pages.
- 4-pane split view with draggable dividers; command bar with keyword site search (`gh rust`).

**Apply in Tessera:**
- R4: model Spaces with per-Space storage partitions (builds on our private request-context plumbing) and an archive table beside `visits`; unload policy as part of freeze/discard with an audible-tab exemption.
- R4: split view with draggable dividers, per-pane state.
- Post-R3: import wizard; downloads sidebar affordance; keyword search in the omnibox.
- Process: every feature doc we write ends with a "still lacks" section.

## 2. Oya (`Jatwaa/oya-browser`; egui, security, lightweight)

**Learn:**
- **Consent gates for privacy-changing settings**: changing search engine, startup page, download folder or any privacy toggle requires Windows Hello/PIN.
- **Tamper-evident settings/bookmarks** sealed with a DPAPI-keyed HMAC; external edits are shown and rejected.
- **Vault done properly**: Argon2id + dual AEAD, DPAPI-bound keys, exact-origin fill, auto-lock on idle/lock/sleep.
- **Risky downloads wait for an explicit Keep**; planted-DLL checks; System32-only loads.
- **Remote debugging is consent-gated with a persistent red "remote control is on" bar.**
- `#![forbid(unsafe_code)]` per crate with Windows calls confined to named modules; Job Objects for the built-in renderer; an honest limits table.

**Apply in Tessera:**
- R6: Hello-gated privacy toggles + sealed `settings.json`/bookmarks; credential vault with DPAPI binding; per-site data controls.
- R5: if/when we enable a debugging port for E2E, show a red indicator and require an explicit flag (dev builds only).
- R0/R3: extend the download gate to name the type and offer Keep vs Save-As for medium-risk types (our Save-As already prevents silent execution).
- Keep: our module-level unsafe confinement stays the pattern.

## 3. Woven (agent integration and modern UX)

**Learn:**
- **Rust UI under native page views** with no JS UI runtime and no background polling - independent validation of our egui-over-CEF architecture.
- **Performance gate**: every hot path tracked against a reference browser before a claim is made (we defer measurement by owner direction, but the gate format is worth keeping ready).
- **Isolated programmatic tabs that never steal focus**; permission modes (*look / act / full*); an activity log; agents never read secrets.
- Their Windows engine is `chrome.exe` loading `Browser.dll` - the same bootstrap+client-DLL model we now ship.

**Apply in Tessera:**
- R4: apply the "never steal focus" invariant to popups, freeze restoration and split-view activation; add a permission-scope concept only where it serves humans (e.g. DevTools in R5), never an agent surface.
- Keep the no-polling discipline: every background wake must be event-driven (we already gate CEF wakes).

## 4. CEF / cef-rs (our engine)

**Learn (verified):**
- Windows sandbox = `bootstrap.exe` app exe + client DLL exporting `RunWinMain`, `sandbox_info` into **both** `execute_process` and `initialize`, `sandbox` as a **default** feature, and the bundle-cef-app file layout.
- DevTools needs `devtools_resources.pak`; the `cef` crate's `resources` feature is off by default.
- The `cef` crate is `tauri-apps/cef-rs`; `cefsimple` is the canonical reference.

**Apply in Tessera:**
- R5: add the resources feature for dev builds so DevTools works.
- R7: package CEF runtime + notices reproducibly; keep the sandbox bundle the only shipped layout.

## 5. IMC-Browse (practical CEF implementation)

**Learn:**
- **Hibernation with a visible badge**, never sleeping audible tabs.
- **Ghost tabs** (in-memory only private tabs) - the same promise our private tabs make; compare exclusion lists.
- **Signed self-updates** with a compiled-in public key; **default-browser registration**; DoH toggle; proxy/VPN kill switch.
- Staged `dist/` build (bootstrap + DLL) and `devhooks` test-only features.
- Extension conversion exists as ambition - evidence that a full extension surface is a multi-year project, not an R-item.

**Apply in Tessera:**
- R4: badge + audible-tab exemption in the freeze/discard policy.
- R7: Ed25519-signed update metadata with the public key compiled in; Windows browser registration; installer.
- Cross-check our `bundle-sandbox.ps1` runtime file list against theirs.

## 6. Zen (UX/product/process only - no Rust engineering)

**Learn:**
- **Per-pane split view** where every pane has its own toolbar, layout menu and can stack or sit side by side; splits pinnable to Essentials.
- **Space locking** behind Windows Hello with automatic relock (sleep / 5 min idle).
- **Library** as the single home for history, downloads, spaces and archived tabs.
- **Session backups** with recovery, and protections that keep split/glance tabs from being unloaded when memory is low.
- Compact mode, Essentials row, Glance previews, command bar, `about:keyboard` discoverability.
- Beta/Twilight channels with detailed release notes.

**Apply in Tessera:**
- R4: per-pane toolbar model in split view (two real toolbars, not one shared); Essentials/pinned row; Library page consolidation; rolling session backups.
- R6: Space locking with Windows Hello (same gate as Oya's consent pattern).
- R4: unload guards that never discard tabs in split view or visible previews.
- R7: stable + preview release channels.

## 7. Floorp (release engineering)

**Learn:**
- **Signed Windows installer** with an OSS code-signing certificate; notarized macOS; auto-update.
- Broad packaging: winget, Scoop, Homebrew, Flatpak, PPA, AUR, tarball.
- Sponsorship-sustained development; user customization culture (userChromeCSS) - powerful but fragile.

**Apply in Tessera:**
- R7: code signing (cert plan), winget package, signed updater, uninstaller.
- Keep customization **declarative and validated** (our stance), not privileged CSS mods.

## 8. Ferrite / RustChrome (lightweight implementations)

**Learn:**
- **Claim-by-claim verification docs** (`PRIVACY.md` with verified/partial/not-implemented labels).
- Privacy-by-default techniques: generic fingerprint constants, **per-session canvas salt**, permission denial defaults, "clear on exit" as a first-class session mode.
- Environment switches for memory vs acceleration (`LEAN`, `HWACCEL`) - we already have `TESSERA_DISABLE_GPU`.
- A complete docs set (`PRIVACY`, `QA`, `SECURITY-REVIEW`, `PERFORMANCE`, `RELEASE`, `WINDOWS`).
- Ferrite: `fuzz/` harnesses and `ARCHITECTURE`/`PROGRESS`/`HANDOFF` docs.

**Apply in Tessera:**
- R6: per-session canvas salt + generic fingerprint defaults for the "Block fingerprinting" toggle; a "clear on exit" session option for the R1 clear-data leftover.
- Release 1: adopt the doc set - `PRIVACY.md` with per-claim verification status, `QA.md`, `SECURITY-REVIEW.md`, `RELEASE.md`.
- Later: fuzz harness for the omnibox parser and download-name sanitizer.

---

## Consolidated application matrix

| Idea | Source(s) | Tessera stage | Priority |
|---|---|---|---|
| Active Space/Spaces with per-Space storage partitions | Magnetite, Zen | R4 (after freeze) | High |
| Archive-on-close + auto-archive + archive search | Magnetite | R4 | High |
| Freeze/discard with badge, audible/split/view exemptions | IMC-Browse, Zen, Magnetite | R4 | High |
| Split view with per-pane toolbar, stacked/side-by-side, pin to Essentials | Zen, Magnetite | R4 | High |
| Essentials/pinned row + Library page consolidation | Zen | R4 | Medium |
| Rolling session backups + crash restore | Zen, Magnetite | R4 | High |
| Hello-gated privacy changes, sealed settings/bookmarks | Oya, Zen (locks) | R6 | High |
| Credential vault (DPAPI + AEAD), exact-origin fill | Oya | R6 | High |
| Enforce cookie/HTTPS-first/fingerprint toggles (canvas salt, generic constants) | RustChrome, Oya | R6 | High |
| Per-site data controls | Magnetite, Oya | R6 | Medium |
| DevTools resources, CDP E2E | CEF, Woven | R5 | Medium |
| Red remote-control indicator + consent | Oya | R5 | Low |
| Signed installer, updater, winget, default-browser registration | Floorp, IMC-Browse, Magnetite | R7 | High |
| Claim-by-claim PRIVACY doc, QA/SECURITY/RELEASE docs | RustChrome, Ferrite | R7/process | High |
| Import from Arc/Zen/Chromium/Firefox | Magnetite, Zen | Post-R3 | Medium |
| Clear-on-exit session option, clear-browsing-data | RustChrome | R1 leftover | Medium |
| Fuzz harnesses for parsers | Ferrite | Later | Low |
| Command bar with keyword site search | Magnetite, Zen | Post-R3 | Medium |

## Deliberately not adopted

- **Agent/AI surfaces** (Woven, Oya 2, IMC-Browse CLI, Magnetite smart-folder previews as background data): owner direction - Tessera is for humans. MCP is not planned.
- **Privileged CSS mod marketplaces** (Zen Mods, Floorp userChromeCSS): customization stays declarative and validated.
- **Forking Firefox/Gecko or Goanna** (Zen, Floorp): CEF is our engine.
- **WebView2/WebKitGTK shells** (Oya, RustChrome): no sandbox bootstrap or handler control of our own.
- **Copyleft/unlicensed code**: EUPL (Magnetite), GPL (Woven), unlicensed (IMC-Browse, Ferrite) - read only.
- **GPUI migration** (Woven, Ferrite): egui is our committed UI toolkit.

## Process principles distilled

1. **Every claim gets an evidence label** - we already do this in the KB; extend it to release notes and PRIVACY-style docs.
2. **Every feature doc ends with what it still lacks.**
3. **Measure before claiming** - deferred until feature-complete by owner direction, but the gate format stays ready.
4. **Consent for anything privacy-changing**, with a visible indicator while a risky capability is active.
5. **Test-only capabilities are compile-time gated** (`devhooks` in IMC-Browse ≈ our env-gated probes).
