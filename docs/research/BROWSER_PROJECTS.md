# Browser Projects and Related Repositories

**Date:** 2026-12-18 · **Author:** `open-source-researcher` (SubQ team),
consolidated by SubQ · **Method:** GitHub REST API `GET /repos/OWNER/REPO`
and `/search/repositories`. Fields below are API-returned unless marked
otherwise. Stars and `pushed_at` are snapshots and will drift.

**Evidence rule:** a recent push date is not proof that a project builds, works
on Windows, or is production-ready. No external build was run for this
document. "UNVERIFIED" means exactly that.

## Verified repositories

| Repo | What it is | Lang | License (API) | Archived | Last push | ★ |
|---|---|---|---|---|---|---|
| https://github.com/magnetite-browser/magnetite | Rust CEF browser: sidebar, spaces, split view, E2E sync | Rust | EUPL-1.2 | No | 2026-12-17 | 86 |
| https://github.com/ItMeCasey/IMC-Browse | "Privacy-first Windows browser on CEF, Rust" | Rust | none | **Yes** | 2026-10-29 | 0 |
| https://github.com/tielemans-dev/woven | Ungoogled-Chromium + GPUI browser for AI agents | Rust | GPL-3.0 | No | 2026-12-18 | 80 |
| https://github.com/oya-browser/oya-browser | "Oya Browser" (engine not stated in API description) | TypeScript | NOASSERTION | No | 2026-12-18 | 2 |
| https://github.com/Jatwaa/oya-browser | Windows Rust shell over WebView2; topics include egui, password-manager | Rust | Apache-2.0 | No | 2026-11-16 | 1 |
| https://github.com/cmdralph/Ferrite | "Desktop browser in Rust, own engine, GPUI" (API primary lang HTML) | HTML* | none | No | 2026-12-17 | 1 |
| https://github.com/doktorigi/ferrite | Tiny Rust WebView2 browser: tabs, bookmarks, history, downloads | Rust | MIT | No | 2026-10-19 | 1 |
| https://github.com/GR0SST/Echo | Arc-like Rust + GPUI + CEF; spaces, split, vertical tabs | Rust | NOASSERTION | No | 2026-11-09 | 5 |
| https://github.com/joshzcold/riptide | Vim-like Rust CEF browser | Rust | GPL-3.0 | No | 2026-12-17 | 8 |
| https://github.com/Novaturiente/nova-browser | Minimal keyboard-driven Chromium browser (CEF **UNVERIFIED**) | Rust | GPL-3.0 | No | 2026-12-12 | 3 |
| https://github.com/p5ihomode-dotcom/NovaBrowser | Windows Rust + Servo + egui browser; background-tab memory aims | — | none | No | 2026-12-17 | 7 |
| https://github.com/RustChrome/RustChrome | Privacy Rust browser: WebKitGTK/Linux, WebView2/Windows | Rust | MIT | No | 2026-12-12 | 44 |
| https://github.com/PolySuite/PolyBrowser | 2014 "Panoramic" browser - name match only, not Rust/CEF | JavaScript | Other | No | 2016-11-25 | 80 |
| https://github.com/saeedvaziry/polybrowser | Embeddable Rust browser lib: WebKit/WebView2/Chromium, profiles, history, import | Rust | none | No | 2026-10-14 | 4 |
| https://github.com/chromiumembedded/cef | Chromium Embedded Framework upstream | C++ | Other/NOASSERTION† | No | 2026-12-16 | 4,952 |
| https://github.com/tauri-apps/cef-rs | Rust CEF bindings (Tauri) | Rust | Apache-2.0 | No | 2026-12-12 | 504 |
| https://github.com/brave/adblock-rust | Brave Rust adblock engine | Rust | MPL-2.0 | No | 2026-12-18 | 3,023 |
| https://github.com/stevepryde/thirtyfour | Selenium/WebDriver client for Rust testing | Rust | Other/NOASSERTION† | No | 2026-11-26 | 1,457 |
| https://github.com/rust-headless-chrome/rust-headless-chrome | Headless Chrome/Chromium over CDP ("Rust Puppeteer") | Rust | MIT | No | 2026-06-11 | 2,968 |
| https://github.com/bamidev/browser-window | Electron-like browser-window framework for Rust (CEF topic) | Rust | MIT | No | 2025-11-17 | 46 |
| https://github.com/amenophis/arbalete | Discontinued macOS Arc-like CEF browser, vertical sidebar | Rust | MPL-2.0 | **Yes** | 2026-12-18 | 25 |
| https://github.com/PBJ-2/tabripple-desktop | "100% Rust above Chromium (CEF 156)" macOS; freezes idle tabs to HTML/image snapshots | Rust | Apache-2.0 | No | 2026-12-16 | 6 |
| https://github.com/ronaldxdale09/dive-browser | Developer browser: Chromium, per-project workspaces, agent toolkit | Rust | MIT | No | 2026-12-13 | 10 |
| https://github.com/mattsse/chromiumoxide | Rust Chrome DevTools Protocol API | Rust | Apache-2.0 | No | 2026-04-03 | 1,460 |
| https://github.com/dashn9/rustenium | Rust automation over WebDriver BiDi + CDP | Rust | MIT | No | 2026-12-06 | 29 |
| https://github.com/hungry-detective/downloadcraft | egui Rust download manager: segmented downloads, scheduler, browser integration | Rust | MIT | No | 2026-12-14 | 211 |
| https://github.com/DeliciousBuding/codex-browser-bridge | Rust MCP server/CLI reusing a local Chromium session (CDP) | Rust | MIT | No | 2026-12-12 | 38 |
| https://github.com/razvandimescu/numa | Rust DNS resolver: DoH/DoT/ODoH, ad-blocking, DNSSEC (search-API fields) | Rust | MIT | No | 2026-12-14 | 2,059 |

\* `cmdralph/Ferrite` API reports `language: HTML` despite a Rust/GPUI description.
Actual composition is **UNVERIFIED** until source is read.

† The API reports SPDX `NOASSERTION` for `cef` and `thirtyfour`; the precise
LICENSE-file terms are **UNVERIFIED** here. Read the license before reuse.

## Misnamed or not found

- **`oyabrowser/oya` does not exist** (API 404). Candidates:
  `oya-browser/oya-browser` and the unrelated `Jatwaa/oya-browser`.
- **`Vrtgs/thirtyfour` is not canonical.** The API resolves it to
  `stevepryde/thirtyfour` (same repository ID); cite `stevepryde`.
- **"Ferrite" is ambiguous, no single canonical project.** Two unrelated Rust
  browser claims: `cmdralph/Ferrite` (GPUI, own engine) and
  `doktorigi/ferrite` (WebView2). Any singular claim is **UNVERIFIED**.
- **"Nova" Rust+CEF browser: UNVERIFIED / not found.** Search returned 0.
  Nearest hits are `Novaturiente/nova-browser` (Chromium, CEF unconfirmed) and
  `p5ihomode-dotcom/NovaBrowser` (Servo + egui, no license). Do not cite either
  as "the Nova CEF browser".
- **"WEW" Rust CEF: UNVERIFIED / not found.** Three searches returned 0.
- **"polybrowser" is ambiguous.** The famous name match (`PolySuite`) is a dead
  2016 JavaScript project; the Rust candidate is `saeedvaziry/polybrowser`
  (4★, no license).

## Ranked shortlist for deep source investigation

1. **tauri-apps/cef-rs** - the binding layer we would actually build on:
   off-screen rendering, custom schemes, lifecycle.
2. **magnetite-browser/magnetite** - closest active full Rust+CEF browser
   shell (EUPL-1.2: read for patterns; reuse needs a legal check).
3. **chromiumembedded/cef** - upstream source of truth for every CEF decision.
4. **brave/adblock-rust** - production adblock engine; realistic dependency for
   request/resource blocking.
5. **PBJ-2/tabripple-desktop** - idle-tab freezing/suspension on CEF 156
   (macOS UI; the CEF logic is transferable).
6. **Jatwaa/oya-browser** - egui Windows shell UX/session patterns
   (WebView2 engine differs; UI only).
7. **GR0SST/Echo** - GPUI + CEF Arc-style spaces/vertical tabs; layout ideas
   transfer to egui (license NOASSERTION: study only).
8. **bamidev/browser-window** - minimal CEF hosting abstraction; compare with
   raw cef-rs.
9. **tielemans-dev/woven** - large, very active GPUI browser codebase
   (GPL-3.0: patterns only).
10. **RustChrome/RustChrome** - MIT Windows Rust shell; useful shell/history
    patterns despite WebView2.
11. **mattsse/chromiumoxide** - CDP client for DevTools host, testing and MCP
    bridging.
12. **hungry-detective/downloadcraft** - MIT egui segmented-download engine/UI
    to adapt for our download manager.

Runners-up: `amenophis/arbalete` (archived: archaeology only),
`joshzcold/riptide` (GPL, vim niche), `dashn9/rustenium` (BiDi + CDP testing),
`DeliciousBuding/codex-browser-bridge` (MCP over CDP).

## Risks and open questions

- **License traps:** Magnetite (EUPL-1.2), Woven/Riptide (GPL-3.0),
  Echo/Oya-org (NOASSERTION), IMC-Browse and the Ferrite/Nova projects without
  a clear license. Investigation only until LICENSE files are read. `cef` and
  `thirtyfour` SPDX terms are **UNVERIFIED**.
- **Youth/fragility:** most discovered browsers were created Oct-Dec 2026 with
  0-46★. A recent `pushed_at` does not mean buildable or Windows-verified.
- **Open:** What is "WEW"? What engine does `oya-browser/oya-browser` use? Is
  `Novaturiente/nova-browser` really CEF-based? Each needs a source-tree read
  before any knowledge-base claim.
