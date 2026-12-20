# Open-Source Libraries and Tools: Discovery Wave 2

**Date:** 2026-12-18 · **Author:** `open-source-researcher` (SubQ team),
consolidated by SubQ · **Method:** GitHub REST API (`/repos/...`,
`/search/repositories`), snapshot 2026-12-18; Chrome official docs fetched
directly. Already-covered projects (cef-rs, Magnetite, TabRipple,
DownloadCraft, chromiumoxide, thirtyfour) are cross-referenced, not re-listed.
Anything not API/docs-confirmed is **UNVERIFIED**.

## Verified repositories

Categories: (1) networking, (2) credentials, (3) extensions, (4) UI/AI shell,
(5) GPU/profiling, (6) suspension, (7) automation/MCP, (8) Windows production.

| Repo | What (cat.) | Lang | License | Archived | Last push | ★ |
|---|---|---|---|---|---|---|
| https://github.com/quinn-rs/quinn | Async QUIC transport (1) | Rust | Apache-2.0 | No | 2026-12-18 | 5,389 |
| https://github.com/hyperium/h3 | HTTP/3 over QUIC (1) | Rust | MIT | No | 2026-12-10 | 911 |
| https://github.com/hickory-dns/hickory-dns | DNS client/server/resolver (1) | Rust | NOASSERTION† | No | 2026-12-18 | 5,537 |
| https://github.com/snapview/tokio-tungstenite | Tokio WebSocket impl (1) | Rust | MIT | No | 2026-10-24 | 2,533 |
| https://github.com/1Password/passkey-rs | WebAuthn authenticator/passkey framework (2) | Rust | Apache-2.0 | No | 2026-12-15 | 314 |
| https://github.com/kanidm/webauthn-rs | WebAuthn components for Rust **servers** (2) | Rust | MPL-2.0 | No | 2026-12-12 | 733 |
| https://github.com/open-source-cooperative/keyring-rs | Cross-platform password/keyring library (2) | Rust | Apache-2.0 | No | 2026-12-10 | 790 |
| https://github.com/open-source-cooperative/windows-native-keyring-store | keyring backend on Windows Credential Manager (2) | Rust | Apache-2.0 | No | 2026-12-16 | 7 |
| https://github.com/web-extensions-rs/web-extensions | Rust wrappers for WebExtensions API (3) | Rust | MIT | No | 2026-02-11 | 41 |
| https://github.com/web-extensions-rs/web-extensions-sys | WebExtension API WASM bindings (3) | Rust | MIT | No | 2025-10-11 | 63 |
| https://github.com/SettDEF/tela-zen | Rust core + QML + Qt WebEngine, "real WebExtensions" per desc (3,4) | Rust | Apache-2.0 | No | 2026-09-27 | 0 |
| https://github.com/Muvon/octoweb | Keyboard-first AI browser, WebKit+Rust, MCP server (4,7) | Rust | Apache-2.0 | No | 2026-12-18 | 139 |
| https://github.com/bnema/iced-cef | Embed CEF OSR in iced, "zero-copy rendering" (5) | Rust | MIT | No | 2026-02-26 | 0 |
| https://github.com/EmbarkStudios/puffin | Rust instrumentation profiler (5) | Rust | Apache-2.0 | No | 2026-12-09 | 1,766 |
| https://github.com/Niithursan/RustBrowser | Windows WebView2 browser, session restore per desc (6) | Rust | MIT | No | 2026-12-18 | 0 |
| https://github.com/vectora-foundry/native-devtools-mcp | MCP server: CDP browser automation/computer-use (7) | Rust | MIT | No | 2026-09-24 | 142 |
| https://github.com/crabnebula-dev/cargo-packager | Rust executable packager/bundler/updater (8) | Rust | Apache-2.0 | No | 2026-12-18 | 525 |
| https://github.com/Choochmeque/msixbundle-rs | Build/sign Windows MSIX packages in Rust (8) | Rust | MIT | No | 2026-12-16 | 26 |
| https://github.com/tauri-apps/tauri-plugin-updater | Updater plugin - **read-only mirror** (canonical: tauri-apps/plugins-workspace) (8) | Rust | Apache-2.0 | No | 2026-12-17 | 19‡ |
| https://github.com/EmbarkStudios/crash-handling | Collection of Rust crash-handling crates (8) | Rust | Apache-2.0 | No | 2026-09-25 | 196 |
| https://github.com/rust-minidump/rust-minidump | Minidump format types/parsing/analysis (8) | Rust | MIT | No | 2026-12-04 | 518 |

† Hickory API reports `NOASSERTION`; exact terms **UNVERIFIED** - read its
LICENSE/Cargo metadata first. Its DoH/DoT feature enablement is also
**UNVERIFIED** this pass (description says only "DNS client, server, and
resolver").

‡ Mirror repo - its star count is not meaningful for the canonical monorepo
(**UNVERIFIED** there).

## Official design reference: Chrome tab discard vs freeze

Verified by fetching
https://developer.chrome.com/docs/extensions/reference/api/tabs:

- `Tab.discarded`: content unloaded, tab-strip entry remains, reloads on
  activation; `tabs.discard()` discards the least-important tab if no ID is
  given.
- `Tab.frozen` (Chrome 132+): content stays in memory but cannot run tasks or
  timers; unfrozen on activation.
- `autoDiscardable`: the browser may discard under memory pressure.

The discard-vs-freeze distinction maps directly onto our CEF tab-suspension
design (TabRipple's freeze is analogous to the stronger "frozen copy" end).

## Canonical-name corrections (Verified 404s)

- `webauthn-rs/webauthn-rs` -> **404**; canonical is `kanidm/webauthn-rs`
  (server-side - wrong side for a browser authenticator; use
  `1Password/passkey-rs` for that).
- `cargo-packager/cargo-packager` and `CrabNebulaDev/cargo-packager` ->
  **404**; canonical is `crabnebula-dev/cargo-packager`.
- `mozilla/rust-minidump` -> **404**; canonical is
  `rust-minidump/rust-minidump`.

## Not found / unverified

- **Rust proxy-handling crate for browsers: none verified.** Searches surfaced
  resolvers/clients, not a browser-grade proxy layer. CEF/Chromium handles
  proxying natively, so this may be a non-need (**Inference**).
- **Rust Chromium-extension host outside CEF: none verified.**
  `web-extensions-rs` provides API bindings/wrappers, not a runtime host;
  tela-zen claims WebExtensions over Qt WebEngine (0★, engine claim
  **UNVERIFIED** beyond the description). Echo's in-engine extension service
  (previous assignment) remains the only concrete CEF-side example found.
- **puffin <-> egui integration specifics: UNVERIFIED.**
- **iced-cef quality: UNVERIFIED** - single search hit, 0★; treat as an idea
  source, not a dependency, until its texture-sharing code is read.

## Ranked shortlist for deep investigation

1. **bnema/iced-cef** - the only newly found Rust CEF-OSR zero-copy texture
   experiment besides cef-rs's own OSR example; directly informs egui/wgpu
   texture import.
2. **EmbarkStudios/puffin** - frame-accurate profiling for our egui loop plus
   the CEF pump; pairing with Chromium tracing is the performance story.
3. **1Password/passkey-rs** - authenticator-side WebAuthn framework; the shape
   of CEF WebAuthn override + Windows Hello plumbing.
4. **windows-native-keyring-store (+ keyring-rs)** - the only verified Windows
   Credential Manager backend; vault storage without inventing a secret store.
5. **hickory-dns/hickory-dns** - if we expose custom DNS/DoH settings or
   DNS-level blocking beyond CEF's resolver.
6. **quinn-rs/quinn + hyperium/h3** - only worth it for custom Rust-side
   fetching (e.g. a DownloadCraft-style engine); CEF already speaks HTTP/3.
7. **vectora-foundry/native-devtools-mcp** - a concrete Rust MCP-over-CDP
   server to mirror for testing/AI access to our shell.
8. **Muvon/octoweb** - a real Rust browser with a built-in MCP server
   (WebKit/macOS limits transfer; the architecture pattern does).
9. **EmbarkStudios/crash-handling + rust-minidump** - crash capture on Windows
   Rust and the minidump parsing pipeline for our own reports.
10. **crabnebula-dev/cargo-packager + msixbundle-rs** - packaging/bundling and
    MSIX build+sign for production Windows distribution.

**Risks:** several high-star entries are library-grade but browser-irrelevant
without adaptation (QUIC, WebSocket); the two most on-target finds (iced-cef,
tela-zen) are 0★ - verify by building before trusting. Hickory's license needs
a source check.
