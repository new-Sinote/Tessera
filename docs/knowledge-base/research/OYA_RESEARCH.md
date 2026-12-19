# Oya - Competitive Research (priority 2: egui, security, lightweight design)

**Accessed:** 2026-12-19
**Labels:** **[Verified]** = from the project's own README/repo on 2026-12-19. **[Project claim]** = stated by the project. **[Interpretation]** = our analysis.

## Name ambiguity (important)

Two unrelated projects share "Oya":

1. **`Jatwaa/oya-browser`** - Windows Rust browser, **egui** UI over WebView2, dual **MIT/Apache-2.0**. This is the Oya relevant to us as the egui sibling. **[Verified]** ([README](https://github.com/Jatwaa/oya-browser))
2. **`oya-browser/oya-browser` / `OyadotAI/oya-browser`** - an AI-agent browser product (desktop AI browser + cloud agentic browsers, HIPAA-oriented, record/replay of agent tasks, MCP endpoint, CDP). TypeScript SDK MIT; other components Sustainable Use License. Primary language TypeScript. **[Verified]** It is an agent product, not a human-first browser; recorded here only so the two are not confused. **[Interpretation]**

## Oya 1 (`Jatwaa/oya-browser`): what it is

"A free, open-source web browser for Windows with a security-first shell written in Rust." Its motto: *fast, safe and light at the same time*. Native **egui** interface, websites rendered by **Microsoft Edge WebView2** (Chromium). Eleven-crate Rust workspace. **[Verified]**

## Architecture

| Crate | Purpose (as documented) |
|---|---|
| `rc_browser` | egui window, tabs, panes, settings, WebView2 integration |
| `rc_vault` | Password/passkey vault (Argon2id, AES-256-GCM, XChaCha20-Poly1305, P-256) |
| `rc_sandbox` | Windows hardening: Job Objects, mitigation policies, DPAPI, ACL checks |
| `rc_cdp` | Token-protected CDP server for automation |
| `rc_net` | Rust networking (ureq + rustls) for built-in pages |
| `rc_dom`, `rc_layout`, `rc_js` | HTML parse, layout, JS for `oya://` pages (html5ever, Taffy, Boa) |
| `rc_renderer`, `rc_ipc` | Isolated renderer process + IPC |
| `rc_log` | Diagnostics (no browsing history) |

Most crates use `#![forbid(unsafe_code)]`; Windows API calls are confined to `rc_sandbox` and the WebView2 integration. **[Verified]** This unsafe-confinement discipline matches Tessera's `#![deny(unsafe_code)]` + per-module `allow` pattern. **[Interpretation]**

## Features and design

- **Secure by default:** WebView2 multi-process sandbox; HTTPS-First; tracker + third-party cookie blocking; SmartScreen; Global Privacy Control; only web addresses can open (`file:`, `javascript:`, `data:` blocked); popups open as normal tabs. **[Project claim]**
- **Consent for sensitive changes:** changing search engine, home/startup page, download folder or any privacy protection requires **Windows Hello or vault PIN**. **[Project claim]** Directly relevant to our R6 identity depth.
- **Tamper-evident settings:** settings and bookmarks are sealed (DPAPI-keyed HMAC); external edits while Oya is closed are shown to the user and rejected. **[Project claim]**
- **Vault:** Argon2id + dual AEAD, DPAPI-bound keys, Hello/PIN/passkey confirmation, exact-origin autofill, auto-lock on idle/lock/sleep. Passkeys are stored but **not yet offered to websites** (honest limit). **[Project claim]**
- **Malware defenses:** risky downloads wait for an explicit **Keep**; injection hooks blocked; System32-only DLL loads; planted-DLL detection; page cannot call internal functions. **[Project claim]**
- **Remote debugging is consent-gated:** `--remote-debugging-port` asks first and shows a red "Remote control is on" bar while active. **[Project claim]** Relevant to our R5 CDP-for-testing plan.
- **Lightweight:** Memory Saver (background tabs low-memory; long-hidden tabs unloaded); **Panes** (up to 4); media studio (EQ/video enhancement); Chrome-style tab strip; floating menu above the page; searchable settings tab. **[Project claim]**
- Releases are **unsigned** (SmartScreen warning) but publish **SHA256SUMS.txt**; CI builds from tagged commits on a clean Windows runner. **[Verified]**

## Strengths

- The best egui-based reference for a **security-hardened Windows shell**: consent gates, sealed settings, DPAPI-bound vault, mitigation policies.
- Honest "limits" section and a layering table for its security model.
- Lightweight design choices (Memory Saver, panes) align with our goals.

## Weaknesses and risks

- WebView2 (Chromium via Edge) rather than bundled CEF: different embedding model from ours (no browser sandbox bootstrap of our own; relies on Microsoft's runtime). **[Interpretation]**
- Small project (1 star per our earlier metadata), unsigned releases. **[Verified via earlier BROWSER_PROJECTS.md]**
- Passkeys stored but not exposed to sites; some features are shell-crafted where CEF/WebView2 defaults would do. **[Project claim/Interpretation]**

## What our project can learn

1. **Consent gate for privacy-changing settings** (Windows Hello) - a strong R6 pattern.
2. **Settings/bookmarks seal** against out-of-band edits - honest and cheap to explain.
3. **Explicit Keep gate for risky downloads** - we route to Save-As; a Keep/cancel model with type names is complementary.
4. **Red "remote control is on" indicator** whenever a debugging port is open - adopt in R5.
5. **`#![forbid/deny(unsafe_code)]` at crate root with confinement to named modules** - already our pattern; keep.
6. Its **honest-limits** sections: copy the habit.

## What not to copy

- Its AI-adjacent framing (none in Oya 1 itself) or the AI-agent product model of Oya 2 - Tessera is human-first by the owner's direction.
- Windows-specific sandboxing code directly; ours is CEF sandbox + Windows hardening of our own.

## Licensing

Oya 1: dual MIT OR Apache-2.0 **[Verified]** - permissive, code may be adapted with notice. Oya 2: Sustainable Use License for non-SDK parts; do not copy.

## Sources

- https://github.com/Jatwaa/oya-browser (README, accessed 2026-12-19)
- https://github.com/oya-browser/oya-browser (README, accessed 2026-12-19)
- https://oyabrowser.com/docs (accessed 2026-12-19)
