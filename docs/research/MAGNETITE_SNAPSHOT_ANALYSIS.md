# Magnetite snapshot analysis (local `magnetite-main`, 2026-12-21)

Full read of the local snapshot at `C:\Users\Me\Downloads\magnetite-main`,
extending the Phase-1 study (`docs/knowledge-base/research/MAGNETITE_RESEARCH.md`,
2026-12-19). This document is analysis in my own words with file-path
evidence; **no Magnetite code or doc text is copied into this repo**
(see the license note — verbatim import needs an owner ruling first).

## 0. License conflict — resolved by the owner's permanent ruling

- Snapshot top-level `LICENSE` (17 bytes): "Its free to use."
- Workspace metadata (`Cargo.toml`): `license = "EUPL-1.2"`,
  version `0.0.30`; `docs/adr/0006-license.md` records a deliberate
  EUPL-1.2 decision (whole-work copyleft incl. network use,
  EU-law certainty, compatibility list; `deny.toml` enforces
  permissive + MPL-2.0 only, no GPL/LGPL/AGPL in binaries).
- **Owner ruling (2026-12-21, permanent, recorded in `AGENTS.md`):**
  for any supplied snapshot, the top-level `LICENSE` file is
  authoritative; conflicting README/Cargo/ADR texts are outdated.
  Applied here: Magnetite's `docs/` tree was imported verbatim at
  `docs/research/magnetite/` (57 files) with a provenance README, and the
  full snapshot mirror at `docs/research/magnetite/snapshot/` (513 files);
  both were removed from the repo in the 2026-12-21 Tier-2 cleanup and
  remain recoverable from git history. Rust source remains uncopied
  (patterns cited by path only).

## 1. Census (verified from the snapshot)

- 190 Rust files / **83,807 lines**; React/TS UI 70 `.tsx` / 14,491
  lines; 66 Markdown files (788 KB incl. `THIRD_PARTY_NOTICES.md`);
  25 shell scripts; total tree ~6.7 MB.
- Crates: `app` 56 rs / 35,041 lines (the `magnetite` binary +
  `magnetite-helper`), `engine` 98 rs / 39,201, `core` 10 rs /
  3,943, `importer` 23 rs / 5,283, `ui` 2 rs / 303 (hosts the
  `crates/ui/web` React app), `windows` 1 rs / 36.
- ~615 `#[test]`s. Test gate (`scripts/test.sh`): fmt, clippy
  (warnings = errors), `cargo test --locked`, UI typecheck+build,
  `cargo deny check`, third-party-notices freshness. A `--no-cef`
  mode skips engine/app crates for quick checks.
- Toolchain: edition 2024, `rust-version 1.88`, workspace lints
  (clippy `all`+`pedantic` warn, targeted allows), release profile
  thin-LTO / codegen-units 1 (same shape as the Tessera spike).

## 2. Architecture (ADR-0001/0002/0004, `docs/architecture.md`)

Unlike Tessera's egui/GPUI shell over a windowed CEF child,
Magnetite's shell is **CEF Views itself**:

- One frameless Chrome-style `CefWindow` (CEF-owned) holds a
  **sidebar** and an otherwise-empty content panel. Chrome style
  is required for extensions/PDF/permissions (ADR-0003) and is
  only reachable via Views on macOS — which is why no native Rust
  toolkit can own the window (ADR-0002's spike-verified constraint
  list is worth reading before any Tessera Views experiment).
- **Sidebar = bundled React+TS+Tailwind app** (`crates/ui/web`,
  70 tsx) served from a custom `magnetite://ui/` scheme in an
  Alloy-style BrowserView; state pushed whole as JSON
  (`window.__magnetite.setState`), commands return via CEF
  message router (`magnetiteQuery`). Cost measured by the project:
  ~+120 MB RSS for the extra renderer (debug build).
- **One content window per loaded tab** (ADR-0004): frameless
  Chrome-style child windows positioned over the panel; only
  active/split/peek panes visible, the rest hidden. This mirrors
  Tessera's child-HWND-per-tab model, reached from the opposite
  direction (Views-owned windows vs winit-owned parent).
- `magnetite-core` is engine-free pure data + sidebar operations
  (serde only) — the same layering instinct as Tessera's
  `core/` vs `engine/`, and the reason its model is unit-testable
  without CEF (616-test suite largely lives here and in app state).
- Engine discipline mirrors Tessera's invariants independently:
  all calls/callbacks on the CEF UI thread, delegate events posted
  to the message loop and never delivered re-entrantly
  (`crates/engine/src/lib.rs`, `engine.rs` `EngineDelegate`).

## 3. Engine: own CEF fork, pinned hard (ADR-0001)

- Bindings from their own `cef-rs` fork (pinned by git rev in
  `crates/engine/Cargo.toml`), because upstream `cef-dll-sys`
  refuses a CEF newer than the last published binding.
- **Pinned build is newer than the Dec-19 study recorded:**
  `scripts/cef.sh` pins `RELEASE=160.1.0-2`,
  `cef_binary_160.1.0+g2ac1e63+chromium-160.0.8195.80` with per-arch
  SHA-256s (supersedes the CEF 156.0.31 pin). The build adds
  H.264/AAC/HEVC decoders + H.264 encoder + project patches on top
  of official CEF (`magnetite-cef` repo); Windows x86_64, macOS
  arm64/x64, Linux x64/arm64.
- `scripts/cef-pin.sh` + hourly CI workflow auto-proposes pin bumps
  (attestation-checked downloads only) — a worked example of the
  "track Chromium security fixes fast" automation Tessera's G6
  policy (7d critical / 14d high) currently does manually.
- Windows sandbox parity: same `bootstrap.exe` sandbox-info
  handoff (`bootstrap.rs` `set_sandbox_info`) Tessera uses; macOS
  uses a `LibraryLoader` + signed bundles with 5 helper apps.
- Adblocking uses Brave's `adblock` Rust crate (MPL-2.0, allowed
  by their deny policy) with embedded domain resolver; requests
  checked on CEF's IO thread while lists compile elsewhere.

## 4. Windows specifics worth Tessera's attention

- **System-engine pages (ADR-0015, `crates/engine/src/win/webview2.rs`
  1,899 lines):** pages that refuse Magnetite's unverified Chromium
  (Widevine "Verified Media Path", e.g. Netflix error M7701-1003)
  are re-opened in **WebView2** (PlayReady + Edge's Widevine) as a
  "system page" — one WebView2 controller per page in a plain child
  window, its own profile folder per Magnetite profile, private
  profiles `InPrivate`. macOS does the same with WebKit/FairPlay.
  **Conflict for Tessera:** product rules are CEF-only with no
  Widevine bundling/claims (G2) — this is a reference for *how* the
  problem is solved elsewhere, not an adoptable feature.
- `win/` also carries DWM rounded corners + window regions for
  floating pages, a CBT hook for window-lifecycle edge cases,
  global hotkey registration (quick-search mini window), default
  browser handling, share/trash helpers, and a running-marker for
  installer flow. Python-adjacent lesson: their CBT-hook
  forwarding is the same class of Win32 focus/lifecycle trap
  Tessera's MISTAKES log documents from the other side.

## 5. Domain model patterns (core + specs)

- **Profiles are first-class** (`core/src/model.rs`): a Space
  picks a profile (shared/separate/ephemeral-private/isolated);
  profile colour auto-assigned from a 10-colour palette. Tessera's
  per-Space request contexts (R4d) are a narrower version of this.
- **Forward-compatible persistence:** every model struct carries a
  flattened `Other` JSON map that round-trips unknown fields, so a
  newer version's data survives an older version writing the file
  (sync-chain safety, ADR-0009/0016). Directly relevant pattern if
  Tessera's session/settings formats ever face cross-version write
  sharing — G3/F3 currently solve this with versioned schemas.
- **Specs as contracts:** 30 feature specs in `docs/spec/` (sidebar
  863 lines is the flagship: tab kinds table — Favorites/Pinned/
  Today/Shared — multi-select, drag moves, context menus, hide/
  resize/peek-at-edge; spaces 445; site-controls 460;
  extensions 388; sync 385; settings 300 with per-section code
  pointers; command-bar, archive, split-view incl. pinned splits,
  peek, mini-windows, smart folders, protected-video, DNS,
  tracking-protection, passwords/autofill, import).
  Storage defaults worth noting: Today tabs auto-archive after
  **12 h** unused (chosen), unloading after **4 h** hidden,
  history retention 7/30/90 d or none, never synced.
- **Importer (`crates/importer`)**: Arc (`StorableSidebar.json`
  format fully documented in `spec/arc-sidebar-format.md` incl.
  untrusted-input handling), Chromium-family (incl. session files),
  Firefox (bookmarks + mozlz4 session decode via safe-d decode
  `lz4_flex`), Zen; exporters to magnetite JSON + bookmarks HTML;
  ships a `magnetite-import` CLI. This is the most complete
  open-source reference for Tessera's F23/importer work if the
  owner ever expands import scope beyond CSV credentials.

## 6. Sync, updates, release (precedents, mostly non-adoptable)

- **Sync (ADR-0005/0008/0009/0016):** optional, self-hostable,
  zero-knowledge (Brave-sync-v2-derived chain), public server +
  Postgres, QR-code pairing, merged-sidebar conflict model.
  Tessera has no account/sync by product rule — reference only.
- **Updates (`crates/app/src/update.rs`, `scripts/release/`):**
  signed manifest precedent directly relevant to Tessera R4/R5:
  `latest.json` + Ed25519 signature with a pinned release public
  key, packages verified by hash+size from the manifest, checks
  at start + every 5 h (disableable, generic UA, nothing
  identifying), per-platform install paths (in-place bundle
  replace on macOS, silent installer run on Windows, AppImage
  replace / package-manager repo on Linux). Key scripts
  (`new-update-key.sh`, `sign-manifest.sh`, `verify-manifest.sh`)
  show the operational shape Tessera's owner-held-key flow needs.
- **Agent bridge (ADR-0014): withdrawn.** Built, released in
  0.0.7, then removed 2026-11-17 after deciding the reach (local
  socket in data dir letting coding agents read pages) didn't fit
  the "nothing outside the process reaches a page" rule — the
  reasoning is recorded and worth reading before any Tessera
  CDP/agent-surface proposal. (Tessera: no AI/agent/MCP product
  features regardless.)
- Release engineering: Inno Setup on Windows (`packaging/windows/
  magnetite.iss` + exe branding), Homebrew cask template, signed
  Linux repos, macOS notarization scripts, `share` via signed
  URLs, fingerprint probe tool (`tools/fingerprint/`) echoing
  Tessera S7's method.

## 7. Security model (`docs/design/security.md`, 29 KB)

Headings are the checklist: privileged UI origin (the
`magnetite://` sidebar is trusted code; pages/extensions are
untrusted input), addresses classified by provenance, private
profiles leave nothing behind, files/logs hygiene, dev features
gated (private DevTools pipe per ADR-0007 instead of a port),
system-engine pages isolated, network/DNS policy, downloads,
permission prompts, updates, Chromium-fix tracking. Two things
Tessera can lift as *method* (not code): the provenance-based
address classification idea behind their `direct.rs`/`applink.rs`,
and the explicit "what leaves the computer" accounting in
`update.rs` (mirrors Tessera's S5 network inventory).

## 8. Bottom line for Tessera

Magnetite remains the closest architectural peer, now at CEF 160
vs Tessera's pinned CEF 158 — the protocolling gap is in their
fork-based pin pipeline, not in shell design. Adoptable *patterns*
without license/product conflicts: core/engine layering with a
pure model crate, whole-state push + command-query UI contract
(the shape the GPUI spike's bridge approximates), forward-compatible
unknown-field round-tripping, spec-per-feature docs discipline,
CEF pin automation, and the signed-manifest update flow as the
R4/R5 rehearsal reference. Non-adoptable by product rule: sync,
system-engine (WebView2/WebKit) pages, agent bridge, React sidebar
(EUPL + Tessera's native-shell direction). Supersedes the Dec-19
study's CEF-156 pin and pre-dates this snapshot's 0.0.30 tree.
