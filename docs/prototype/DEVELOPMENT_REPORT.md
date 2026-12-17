# Tessera Phase 2 — Development Report

**Date:** 2026-12-17
**Crate:** `prototype/tessera-browser` (version 0.1.0)
**Final build:** `target/release/tessera-browser.exe`, built 2026-12-17 04:27:25 local time, copied byte-identically to [`bin/tessera-browser.exe`](bin/tessera-browser.exe)
**Status:** Phase 2 shell prototype complete and verified on Windows for the scope below. **Servo is not attached**; web pages are not rendered. Known gaps are listed in [Limitations and known gaps](#limitations-and-known-gaps).

## 1. Summary

Tessera is a Windows desktop browser-shell prototype written in Rust with `eframe`/`egui` 0.38.1 (OpenGL via `glow`). It implements the **Pure Black edition (AIX × Dia)** visual direction: one pure-black neutral palette, bundled Geist typography, one monochrome Lucide icon family, compact merged title/tab chrome, a collapsible sidebar with Spaces and Library links, a minimal toolbar and date-led new-tab page, six settings sections, and honest engine-pending / engine-status / library-placeholder pages.

Phase 1's sourced knowledge base is preserved under [`docs/knowledge-base/`](../knowledge-base/README.md) (35 Markdown files including 16 research files, citations and evidence labels) and was reconciled with the Pure Black build where Phase 2 wording overlapped. Design rationale and the screenshot PASS/FAIL audit are in [`DESIGN_DIRECTION.md`](DESIGN_DIRECTION.md); the executed plan is in [`DEVELOPMENT_PLAN.md`](DEVELOPMENT_PLAN.md).

**What is not in this build:** web rendering, network requests of any kind, a real rendering engine (Chromium/WebView2/CEF or otherwise), ad/tracker blocking, cookie handling, history/bookmark/download storage, tab session persistence, extension runtime, passwords, media playback, installer/updater, AI features. Settings for memory saver and privacy are persisted policy choices only; the UI says so.

## 2. Verification commands and results (gate)

Run from `prototype/tessera-browser` with `rustc 1.100.1 (20ddd0178 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)` on Windows, after the last source edit and against the final binary:

| Command | Result |
|---|---|
| `cargo fmt --check` | Passed — exit code 0, no diff |
| `cargo clippy --all-targets -- -D warnings` | Passed — exit code 0, no warnings |
| `cargo test` | Passed — **27 passed; 0 failed; 0 ignored** |
| `cargo build --release` | Produced `target/release/tessera-browser.exe` (9,231,360 bytes) |

Unit tests cover omnibox URL/search/internal-page classification, pending URL encoding/round-trip with Unicode and punctuation, per-tab history back/forward and tab closing neighbours, tab/Space operations and cycling, settings defaults/policy, round-trip persistence, corrupt-file fallback, legacy theme/accent key ignoring, engine placeholder contract (never reports web rendering available; web navigation yields a pending target, not a URL load), Pure Black palette neutrality and text contrast, and density metrics.

No source code was changed after the release build was produced. Documentation edits do not affect the executable.

### Source scan for unsafe and panicking error handling

A scan of `src/**/*.rs` found **no `unsafe` blocks or functions** and no runtime `.unwrap()`. Four `.expect(...)` calls remain in unit tests and test fixtures inside `src/ui/mod.rs` (lines 672, 768, 771, 840) on statically valid inputs; application/runtime paths return or propagate `Result`/`Option`. No test was deleted or weakened.

## 3. Delivered executable

| Property | Value |
|---|---|
| Path (source build) | `prototype/tessera-browser/target/release/tessera-browser.exe` |
| Path (delivered copy) | `docs/prototype/bin/tessera-browser.exe` |
| Size | 9,231,360 bytes |
| Modified | 12/17/2026 4:27:25 AM |
| SHA-256 | `4F227820507DE1E6F8B6F79942306B6B1AD7E291C5CB11322F65D33AC7A963C7` |

The delivered copy was compared with the source build by size, timestamp and SHA-256; both hashes match.

### Rebuild and run

```powershell
cd prototype\tessera-browser
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
.\target\release\tessera-browser.exe
```

Requires a Rust toolchain supporting `rust-version = "1.95"` (verified with 1.100.1) and Windows with working OpenGL for `glow`. The release profile uses `opt-level = 3`, thin LTO, one codegen unit and symbol stripping. No network access is needed at runtime.

## 4. Dependencies and licences

Versions were checked on 2026-12-17 and are pinned by `Cargo.lock`.

| Dependency / asset | Version | Licence | Purpose |
|---|---|---|---|
| `eframe` | 0.38.1 (`glow`, `default_fonts`, `accesskit`; `default-features = false`) | MIT OR Apache-2.0 | Window, OpenGL context, egui integration |
| `egui` | 0.38.1 (via `eframe::egui`) | MIT OR Apache-2.0 | Immediate-mode UI |
| `egui_extras` | 0.38.1 (`svg`; `default-features = false`) | MIT OR Apache-2.0 | Registers SVG loader for Lucide icons |
| `egui-lucide` | 0.2.10 | MIT AND ISC (Lucide ISC; Feather-derived icons MIT) | Monochrome Lucide SVG glyphs |
| `serde` | 1.0.230 (`derive`) | MIT OR Apache-2.0 | Settings serialization |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | Versioned JSON settings |
| `directories` | 6.0.0 | MIT OR Apache-2.0 | Per-user `%APPDATA%` path |
| `time` | 0.3.55 (`local-offset`) | MIT OR Apache-2.0 | Local date on the new-tab page |
| Geist fonts | Regular, Medium, SemiBold, Geist Mono Regular from `vercel/geist-font` | SIL Open Font License 1.1 | Product typography, compiled in via `include_bytes!`; `OFL.txt` and `LICENSE.txt` bundled in `assets/fonts/` |

`egui-lucide` + `egui_extras` (`svg`) pull `resvg`/`usvg`/`tiny-skia` transitively, which accounts for a large part of the release binary size and compile time. There is no network, async runtime, database, or web-engine dependency. No anti-slop tool, skill or CLI was installed; `ANTI_SLOP_WEBSITES.md` remains a bookmark list and the anti-slop method was applied by hand (see `DESIGN_DIRECTION.md` for sources and attribution).

## 5. Implemented scope (final Pure Black build)

### Visual system

- **Palette:** `Palette::pure_black()` in `src/theme.rs`: `bg #000000`, `surface #090909`, `elevated #101010`, `hover #171717`, `border #1C1C1C`, `border_strong #2E2E2E`, `text_primary #EEEEEE`, `text_secondary #858585`, `text_disabled #484848`, `selection #2A2A2A`. All tokens are neutral (R = G = B), unit-tested. No accent hues, gradients, glows, coloured shadows, blobs, cards or badges.
- **Type:** bundled Geist 400/500/600 + Geist Mono; egui defaults only as glyph fallback; no Windows system fonts, no Inter/SF Pro, no italics, no 700+ weights.
- **Icons:** Lucide only, 18 px at 1.6 px stroke for interface icons (16 px tab page icons and window minimize/maximize glyphs, 13 px tab close, 11 px tab mosaic); monochrome from discrete tokens.
- **Motion:** egui `animation_time = 0.16 s`; `0.0` when Reduce motion is on. No looping, pulsing or layout-shifting animation.
- **Density:** Comfortable — title/tab bar 46 px, toolbar 42 px, sidebar 236 px, tabs 30 px, sidebar rows 34 px; Compact — 38 / 36 / 212 / 26 / 28 px.
- **Window:** undecorated, resizable; default 1440×920, minimum 1040×680.

### Chrome and navigation

- **Merged title + tab bar:** 16 px monotone 2×2 mosaic + lowercase `tessera` wordmark (click returns to New Tab), 1 px divider, tabs of the active Space, `+` new-tab button, `+N` text overflow count when tabs do not fit, drag region, three flush 44 px window buttons (Minimize, Maximize/Restore, Close) with neutral hover. No "Shell preview" badge, no red close hover.
- **Tabs:** active tab `#101010` + hairline + primary Medium title + always-visible close X; inactive tabs transparent with secondary Regular text, close X on hover; tabs shrink between 40 and 188 px. Tab glyph is the mosaic on New Tab or a Lucide page icon. `+` opens New Tab and focuses the omnibox.
- **Sidebar:** Spaces (Studio, Research, Personal) with tab counts; active row elevated with a 2 px white left rule; selecting a Space switches its own tab strip. Library: Bookmarks, History, Downloads opening honest placeholder pages. Engine row "Servo not attached" opens Settings → Engine. Footer "Local profile / On this device" opens About (tooltip gives total tab count) with sliders (Settings) and grid (Extensions) icon buttons. Collapsible via toolbar toggle or `Ctrl+B`; collapsed state is session-only.
- **Toolbar:** only sidebar toggle, Back, Forward, Reload, omnibox. Back/Forward disabled state at history bounds; Reload on a pending page shows the toast "Nothing to reload yet - Servo is not attached."
- **Omnibox:** flat `surface`, 10 px radius, neutral hover/focus hairline, 34/30 px tall. Click or `Ctrl+L` selects all so the first typed character/paste/delete replaces it; `Enter` submits; `Esc` restores the active tab URL. Parses internal `tessera://` pages, explicit URLs, bare domains and search queries.
- **History/navigation:** each tab has its own URL, title and back/forward stack. Web/search submissions route through the `EngineBackend` seam to `tessera://engine-pending?...`.

### Internal pages

- **New tab:** single centred 300–600 px column — local date eyebrow, 48 px search field with `Search` icon, three plain-text Space links (open that Space with a new tab), honesty footer "Servo not attached — web pages open as local previews" and "Engine details" link to `tessera://engine`. No greeting, shortcut tiles, widgets, feed or fake data.
- **Engine pending:** eyebrow "Engine pending", heading "This page needs Servo"; shows requested address in mono or search query, and for search the planned DuckDuckGo URL as text only; status rows Engine status `Servo not attached`, Network request `Not sent`, Substitute engine `None`; left-rule honesty note; buttons Primary "Back to new tab", Secondary "Edit address" (focuses/selects omnibox), Ghost "Engine details". No request is sent.
- **Engine status (`tessera://engine`):** "Servo is not attached yet", status group (Servo planned, target release 0.9.0, EngineBackend trait defined, web rendering not attached, network none, substitution none), what-works bullets, Stage 1 next step, buttons "Open engine settings" and "Back to new tab".
- **Settings (`tessera://settings`):** 204 px navigation + scrollable 340–640 px body, single-level `surface` groups, 26 px section titles, footer with "Reset to defaults" and inline save status.
  - **Appearance:** Interface density (Comfortable / Compact); Reduce motion toggle. No theme or accent controls.
  - **Performance:** Memory saver radio rows Relaxed / Balanced / Aggressive; notes that tab sleeping is inactive; Protect active tabs locked on (disabled toggle); Never sleep pinned tabs toggle.
  - **Privacy & security:** note that nothing is fetched/blocked in this shell; toggles Block ads and trackers, Block third-party cookies, HTTPS-first mode, Block fingerprinting; Local data group with JSON path in mono inset.
  - **Extensions:** status rows (runtime not implemented, Chrome Web Store installs not supported yet, WebExtension API layer planned, no bundled Chromium/V8), aims paragraph, principles bullets.
  - **Engine:** "Servo not attached" explanation, capability rows, Stage 1 next-step paragraph, "Open engine status page" button.
  - **About:** 40 px mosaic + wordmark + tagline; Version 0.1.0, Channel "Shell preview — Phase 2", Platform, Interface "egui 0.38.1 + eframe (glow)", Typography "Geist — SIL OFL 1.1", Icons "Lucide — ISC licence", Rendering engine "Servo not attached", Settings file path; credits paragraph and second status group pointing to this report.
- **Library placeholders:** Bookmarks, History, Downloads — each states that nothing is stored/recorded/downloaded in this shell, with "Back to new tab" and "Open settings" buttons.
- **Toast:** neutral bottom-right surface (no colour dot) for closed tab, reset, pending reload, and settings load/save warnings; auto-dismisses after about 3.2 s.

### Engine honesty

`src/engine/mod.rs` defines the `EngineBackend` trait and `ServoNotAttached` backend. Capability report: web rendering unavailable, network none. The crate contains no Servo code and no substitute engine (no Chromium, WebView2, CEF, Gecko, WebKit or network client). Every web/search submission remains local and opens the labelled pending page. The UI repeats "Servo not attached" in sidebar, new-tab footer, settings, engine and pending pages.

### Settings persistence

- **File:** `%APPDATA%\Tessera\settings.json` (resolved with `directories`; on this machine `C:\Users\Me\AppData\Roaming\Tessera\settings.json`).
- **Schema:** pretty-printed JSON, `schema_version: 2`, written atomically (serialize → `settings.json.tmp` → rename). Fields: `appearance.density` (`comfortable`/`compact`), `appearance.reduce_motion`, `performance.memory_saver` (`relaxed`/`balanced`/`aggressive`), `performance.protect_activity` (forced `true`), `performance.never_sleep_pinned`, `privacy.block_ads_trackers`, `privacy.block_third_party_cookies`, `privacy.https_first`, `privacy.block_fingerprinting`.
- **Behaviour:** missing file → defaults silently. Unreadable/invalid file → defaults with a toast: "Could not read settings ({err}). Using defaults for this session." or "Settings file was invalid ({err}). Defaults are in use; saving will replace it." Legacy `appearance.theme` / `appearance.accent` keys from the earlier design are ignored (tested). Every change saves immediately; inline status shows "Changes are saved as you make them.", "Saved to {path}", or "Not saved: {error}". Reset restores defaults, saves and shows "Settings restored to defaults".
- **State at handoff:** the file was reset to defaults at 4:40:48 AM (371 bytes; comfortable density, reduce motion off, balanced memory saver, protection locked on, pinned tabs never sleep, all four privacy toggles true). Persistence across relaunch was verified earlier with Compact + Reduce motion enabled, then settings were reset for a clean default state.

## 6. Screenshot evidence and visual audit

14 final PNG screenshots are saved in [`screenshots/`](screenshots/), captured from the 04:27:25 release binary. Every image was opened and inspected. The detailed PASS/FAIL table is in [`DESIGN_DIRECTION.md`](DESIGN_DIRECTION.md#screenshot-based-visual-audit-passfail); **no visual FAIL items** remain on the final screenshots.

| # | File | Shows | Audit |
|---|---|---|---|
| 1 | `01-newtab.png` | Comfortable new tab, full chrome | PASS |
| 2 | `02-pending-url.png` | URL `example.com` → engine-pending page | PASS |
| 3 | `03-pending-search.png` | Search `servo browser memory` → pending page with planned DDG URL | PASS |
| 4 | `04-engine-status.png` | `tessera://engine` status page | PASS |
| 5 | `05-sidebar-collapsed.png` | Sidebar collapsed; toolbar and content expand | PASS |
| 6 | `06-settings-appearance.png` | Appearance: density + Reduce motion only | PASS |
| 7 | `07-settings-performance.png` | Performance policy controls | PASS |
| 8 | `08-settings-privacy.png` | Privacy & security toggles and local data path | PASS |
| 9 | `09-settings-extensions.png` | Extensions capability page | PASS |
| 10 | `10-settings-engine.png` | Engine settings page | PASS |
| 11 | `11-settings-about.png` | About, credits, settings file path | PASS |
| 12 | `12-settings-compact.png` | Compact density applied to chrome + Appearance (Reduce motion on) | PASS |
| 13 | `13-newtab-compact.png` | Compact new tab | PASS |
| 14 | `14-window-min-size.png` | Live window resized to 1040×680 minimum | PASS |

Earlier intermediate captures exposed and fixed: a black-on-black Primary button label, a missing em-dash glyph, colliding tab/`+` coordinates, and the superseded accent/gradient design.

## 7. Interaction verification (final build, scripted Windows UI automation)

All checks were run against the 04:27:25 release build using PowerShell pointer/keyboard automation, window capture and settings-file readback. No test-only hooks exist in the shipping binary.

- **Omnibox:** typed URL and search → honest pending pages; "Back to new tab", "Edit address" (focus + select-all; typing replaces) and "Engine details" all work.
- **Tabs and Spaces:** `+` and `Ctrl+T` create tabs; click switches; active-tab close X and `Ctrl+W` close with toast; `Ctrl+Tab` / `Ctrl+Shift+Tab` cycle; 16+ tabs shrink and show `+N`; each Space keeps its own tab set and count; clicking a Space switches; new-tab Space links open that Space with a new tab.
- **Navigation:** brand mark/wordmark returns home; Back/Forward traversal and disabled states; Reload works and shows the honest toast on pending pages.
- **Toolbar/sidebar:** sidebar toggle and `Ctrl+B` collapse/expand with content filling width; Library rows open Bookmarks/History/Downloads placeholders; placeholder "Back to new tab" and "Open settings" work; engine row opens Settings → Engine; footer sliders icon opens Settings; grid icon opens Extensions; profile body opens About.
- **Engine page:** reached from new-tab footer and from Settings → Engine "Open engine status page"; scrolls to bottom via mouse wheel; "Open engine settings" opens Settings → Engine; "Back to new tab" works.
- **Settings:** all six sections render; Comfortable/Compact applies 46/42/236 vs 38/36/212 px live; Reduce motion toggles and persists; Memory saver radio rows, locked Protect active tabs, Never sleep pinned tabs, and all four privacy toggles persist; save status displays the real path; Reset works; relaunch restored Compact + Reduce motion during testing.
- **Window:** drag moves window; double-click title bar maximizes/restores; maximize button zooms to 2576×1408 with full layout; minimize/restore works; titlebar Close exits the process cleanly.
- **Hover/tooltips:** hover states and tooltips sampled and screenshots reviewed.
- **Keyboard:** `Ctrl+T`, `Ctrl+W`, `Ctrl+L`, `Ctrl+B`, `Ctrl+,`, `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Enter`, `Esc` exercised.

### Minimum window size

`WM_GETMINMAXINFO` for the running window reports `minTrackSize = 1040×680`. `SetWindowPos`/`MoveWindow` to 1040×680 produced a normal 1040×680 window captured in `14-window-min-size.png`: chrome, tabs, sidebar and page content remain present; copy wraps and scrolls. An earlier programmatic `MoveWindow`/`ShowWindow` helper produced anomalous 32767/65535-px height reports on the undecorated window; follow-up `WM_GETMINMAXINFO` and `SetWindowPos` checks showed those were artifacts of that helper, not the app's minimum size. The final screenshot is the authoritative minimum-size evidence.

## 8. Limitations and known gaps

- **Servo is not attached.** No web content is fetched or rendered. This is the documented Phase 2 staging decision, not a hidden substitute. Stage 1 is the Servo embedding spike (winit/egui + Servo, GL vs offscreen compositing, input/IME, AccessKit, build/memory measurements).
- **No network stack.** No requests, telemetry, update checks, or favicon fetching exist.
- **Policy-only settings.** Memory saver, pinned-tab protection, ad/tracker blocking, third-party cookie blocking, HTTPS-first and fingerprinting toggles are stored preferences with no runtime effect until Servo exists.
- **Keyboard traversal and screen readers.** Global shortcuts and omnibox focus work, but most custom-painted rows/buttons are pointer-driven (`ui.interact` click senses, not egui focusable widgets). Full Tab/Shift+Tab traversal with a visible focus ring across every chrome control and a Narrator smoke test are **not implemented or verified**. `accesskit` is enabled in the eframe features but no assistive-technology test was run.
- **Low-contrast quiet text.** Disabled text, section labels and the new-tab honesty footer intentionally use `#484848` (about 2.2:1 on black). Primary and secondary text pass WCAG AA on `bg` and `surface` (unit-tested). The honesty footer is informative and should be raised or tested with assistive users in an accessibility pass. No formal WCAG audit was run.
- **Long settings path.** About's settings-file value and the "Saved to …" line are single-line text without ellipsis. The tested path fits; a much longer Windows user name could overflow horizontally.
- **Motion timing.** 160 ms animation time is configured and Reduce motion was verified behaviourally (toggle state + persistence), but transitions were not measured with a frame profiler.
- **One environment.** Verified only on this Windows x64 machine at 100% scale (comfortable and compact densities, 1040×680 minimum). High-DPI scaling, Windows 10, multi-monitor drag, snap layouts and light/dark OS contrast settings were not tested.
- **Session state.** Tabs, Spaces and sidebar collapsed state are in-memory only; only settings persist. Settings schema changes would require a migration step (none needed now).
- **Accessibility/high contrast.** Windows forced-colors/high-contrast follow-up and UI scale are not implemented.

## 9. Repository, cleanup and shutdown record

- **Knowledge base:** 35 Markdown files under `docs/knowledge-base/` (16 research), citations and evidence labels intact, reconciled with Pure Black where Phase 2 wording overlapped.
- **Documentation reconciled:** `DESIGN_DIRECTION.md`, `DEVELOPMENT_PLAN.md`, `DEVELOPMENT_REPORT.md` (this file), KB docs 01, 04, 05, 09, 10, 11, 13, 14, 15 and the KB README.
- **Process cleanup:** the final prototype UI process was closed with the titlebar Close button; `Get-Process tessera-browser` returned nothing immediately afterwards and again before publication. No test processes remain.
- **Publication:** workspace committed and pushed to the public GitHub repository [`new-sinote/continue`](https://github.com/new-sinote/continue) with a top-level `README.md` project overview. Build artifacts under `target/` are excluded by `.gitignore`; the delivered executable remains at `docs/prototype/bin/tessera-browser.exe`.
- **Shutdown:** Windows was requested to shut down gracefully via PowerShell (`shutdown /s /t 0`) only after documentation, validation, commit, push and process cleanup completed.
