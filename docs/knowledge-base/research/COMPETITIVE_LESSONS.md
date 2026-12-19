# Competitive Lessons - what to learn from each peer and apply in Tessera

**Date:** 2026-12-19 (trimmed to practical/engineering lessons)
**Purpose:** one actionable synthesis of the per-project research, in the owner's priority order. Each section says what to learn *and* how it would land in Tessera; the final matrix maps every idea to a roadmap stage (R4-R7 or a recorded leftover). Source docs: `MAGNETITE_RESEARCH.md`, `OYA_RESEARCH.md`, `WOVEN_RESEARCH.md`, `CEF_INTEGRATION.md` (§9), `IMC_BROWSE_RESEARCH.md`, `ZEN_RESEARCH.md`, `FLOORP_RESEARCH.md`, `FERRITE_RUSTCHROME_RESEARCH.md`.
**Scope:** engineering, security, data, release and process only. Visual/UX/design lessons (layout, visual language, interaction patterns) are intentionally excluded here and will live in a separate design document.
**Rule:** every entry is an idea or an observed behaviour - never copied code from copyleft/unlicensed projects. Licensing per source is in each research doc.

---

## 1. Magnetite (closest architectural peer)

**Learn:**
- Spaces as a first-class container with **per-Space session isolation** (shared / separate / private logins).
- **Archive-on-close + auto-archive**: closed tabs become searchable, restorable rows instead of disappearing.
- **Tab unloading after N hours hidden**, with Favorites and "Keep active" exempt.
- **Import from Arc / Chromium / Firefox / Zen**, reading only bookmarks/tabs/spaces - never passwords, cookies or history.
- Spec files that end with **"what this feature still lacks"**; an explicit **endpoint disclosure** list.
- **Signed update metadata + SHA256SUMS**.
- History retention policy (7/30/90 days or none) as a user-facing data control.

**Apply in Tessera:**
- R4: model Spaces with per-Space storage partitions (builds on our private request-context plumbing); add an archive table beside `visits`; feed unload policy into freeze/discard with an audible-tab exemption.
- Post-R3: import wizard; retention setting for history.
- Process: every feature doc we write ends with a "still lacks" section.

## 2. Oya (`Jatwaa/oya-browser`; egui, security)

**Learn:**
- **Consent gates for privacy-changing settings**: changing search engine, startup page, download folder or any privacy toggle requires Windows Hello/PIN.
- **Tamper-evident settings/bookmarks** sealed with a DPAPI-keyed HMAC; external edits are shown and rejected.
- **Vault done properly**: Argon2id + dual AEAD, DPAPI-bound keys, exact-origin fill, auto-lock on idle/lock/sleep.
- **Risky downloads wait for an explicit Keep**; planted-DLL checks; System32-only loads.
- **Remote debugging is consent-gated** and clearly indicated while active.
- `#![forbid(unsafe_code)]` per crate with Windows calls confined to named modules; Job Objects for the built-in renderer; an honest limits table.

**Apply in Tessera:**
- R6: Hello-gated privacy toggles + sealed `settings.json`/bookmarks; credential vault with DPAPI binding; per-site data controls.
- R5: if a debugging port is ever enabled for E2E, require an explicit dev-only flag and surface it while active.
- R0/R3: extend the download gate to name the type and offer Keep vs Save-As for medium-risk types.
- Keep: module-level unsafe confinement.

## 3. Woven (modern browser engineering)

**Learn:**
- **Rust UI under native page views**, no JS UI runtime, no background polling - independent validation of our architecture.
- **Performance gate**: hot paths tracked against a reference before any claim (we defer measurement by owner direction, but keep the gate format).
- Their Windows engine is `chrome.exe` loading `Browser.dll` - the same bootstrap + client-DLL model we ship.

**Apply in Tessera:**
- Keep the no-polling discipline: every background wake stays event-driven.
- R4+: reuse the gate format in `docs/research` when measurement resumes.

## 4. CEF / cef-rs (our engine)

**Learn (verified):**
- Windows sandbox = `bootstrap.exe` app exe + client DLL exporting `RunWinMain`, `sandbox_info` into **both** `execute_process` and `initialize`, `sandbox` as a **default** feature, bundle-cef-app file layout.
- DevTools needs `devtools_resources.pak` (cef crate `resources` feature, off by default).
- The `cef` crate is `tauri-apps/cef-rs`; `cefsimple` is the canonical reference.

**Apply in Tessera:**
- R5: enable the resources feature for dev builds so DevTools works.
- R7: package the CEF runtime + notices reproducibly; the sandbox bundle stays the only shipped layout.

## 5. IMC-Browse (practical CEF implementation)

**Learn:**
- **Hibernation policy**: audible tabs are never slept; hibernated tabs wake on click.
- **Ghost tabs** (in-memory only private tabs) - same promise as our private tabs; compare exclusion lists.
- **Signed self-updates** with a compiled-in public key; **default-browser registration**; DoH toggle; proxy/VPN kill switch.
- Staged `dist/` build (bootstrap + DLL) and compile-time `devhooks`.
- Extension conversion exists as ambition - evidence that a full extension surface is a multi-year project.

**Apply in Tessera:**
- R4: audible-tab exemption inside the freeze/discard policy.
- R7: Ed25519-signed update metadata with the public key compiled in; Windows browser registration; installer.
- Cross-check our `bundle-sandbox.ps1` runtime file list against theirs.

## 6. Zen (process and lifecycle engineering)

**Learn:**
- **Space locking** behind Windows Hello with automatic relock (sleep / idle timeout).
- **Rolling session backups** with recovery, and unload protections that keep split/glance tabs alive when memory is low.
- Beta/Twilight channels with detailed release notes.
- Zen is a Firefox fork with JS/CSS chrome - its value to us is process, not code.

**Apply in Tessera:**
- R4: rolling session backups (extend our `session_backup` table); unload guards for visible/split tabs.
- R6: Space locking with Windows Hello (same gate as Oya's consent pattern).
- R7: stable + preview channels.

## 7. Floorp (release engineering)

**Learn:**
- **Signed Windows installer** with an OSS code-signing certificate; auto-update.
- Broad packaging: winget, Scoop, Homebrew, Flatpak, PPA, AUR, tarball.
- Sponsorship-sustained development.

**Apply in Tessera:**
- R7: code signing, winget package, signed updater, uninstaller.

## 8. Ferrite / RustChrome (lightweight implementations)

**Learn:**
- **Claim-by-claim verification docs** (`PRIVACY.md` with verified/partial/not-implemented labels).
- Privacy engineering techniques: generic fingerprint constants, **per-session canvas salt**, permission denial defaults, "clear on exit" as a first-class session mode.
- Environment switches for memory vs acceleration (`LEAN`, `HWACCEL`) - we already have `TESSERA_DISABLE_GPU`.
- A complete docs set (`PRIVACY`, `QA`, `SECURITY-REVIEW`, `PERFORMANCE`, `RELEASE`, `WINDOWS`).
- Ferrite: `fuzz/` harnesses and `ARCHITECTURE`/`PROGRESS`/`HANDOFF` docs.

**Apply in Tessera:**
- R6: per-session canvas salt + generic fingerprint defaults for the "Block fingerprinting" toggle; a "clear on exit" session option for the R1 clear-data leftover.
- Release 1: adopt the doc set with per-claim verification status.
- Later: fuzz harness for the omnibox parser and download-name sanitizer.

---

## Consolidated application matrix (practical items only)

| Idea | Source(s) | Tessera stage | Priority |
|---|---|---|---|
| Active Spaces with per-Space storage partitions | Magnetite, Zen | R4 (after freeze) | High |
| Archive-on-close + auto-archive + archive search | Magnetite | R4 | High |
| Freeze/discard with audible/split/visible exemptions | IMC-Browse, Zen, Magnetite | R4 | High |
| Rolling session backups + crash restore | Zen, Magnetite | R4 | High |
| Hello-gated privacy changes, sealed settings/bookmarks | Oya, Zen (locks) | R6 | High |
| Credential vault (DPAPI + AEAD), exact-origin fill | Oya | R6 | High |
| Enforce cookie/HTTPS-first/fingerprint toggles (canvas salt, generic constants) | RustChrome, Oya | R6 | High |
| Per-site data controls + history retention policy | Magnetite, Oya | R6 | Medium |
| DevTools resources, CDP E2E | CEF, Woven | R5 | Medium |
| Debug-port consent + indicator | Oya | R5 | Low |
| Signed installer, updater, winget, default-browser registration | Floorp, IMC-Browse, Magnetite | R7 | High |
| Claim-by-claim PRIVACY doc, QA/SECURITY/RELEASE docs | RustChrome, Ferrite | R7/process | High |
| Import from Arc/Zen/Chromium/Firefox | Magnetite, Zen | Post-R3 | Medium |
| Clear-on-exit session option, clear-browsing-data | RustChrome | R1 leftover | Medium |
| Fuzz harnesses for parsers | Ferrite | Later | Low |

## Deliberately not adopted

- **Agent/AI surfaces** (Woven, Oya 2, IMC-Browse CLI): owner direction - Tessera is for humans; MCP is not planned.
- **Privileged CSS mod marketplaces** (Zen Mods, Floorp userChromeCSS): customization stays declarative and validated.
- **Forking Firefox/Gecko** (Zen, Floorp): CEF is our engine.
- **WebView2/WebKitGTK shells** (Oya, RustChrome): no sandbox bootstrap or handler control of our own.
- **Copyleft/unlicensed code**: EUPL (Magnetite), GPL (Woven), unlicensed (IMC-Browse, Ferrite) - read only.
- **GPUI migration** (Woven, Ferrite): egui is our committed UI toolkit.

## Process principles distilled

1. **Every claim gets an evidence label** - extend to release notes and PRIVACY-style docs.
2. **Every feature doc ends with what it still lacks.**
3. **Measure before claiming** - deferred until feature-complete by owner direction; keep the gate format ready.
4. **Consent for anything privacy-changing**, with visibility while a risky capability is active.
5. **Test-only capabilities are compile-time gated** (`devhooks` in IMC-Browse ≈ our env-gated probes).
