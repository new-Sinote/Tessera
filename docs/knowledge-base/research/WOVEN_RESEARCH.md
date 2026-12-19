# Woven - Competitive Research (priority 3: agent integration and modern browser UX)

**Accessed:** 2026-12-19
**Labels:** **[Verified]** = from the project's own README/site on 2026-12-19. **[Project claim]** = stated by the project. **[Interpretation]** = our analysis.

## What it is

`tielemans-dev/woven` (formerly "ilo", GPL-3.0-or-later; website `wovenbrowser.com`) is an open-source Arc-style browser: **ungoogled-chromium** underneath, a **GPUI (Rust)** interface on top, "built to be the browser AI agents work in." macOS/Windows/Linux beta. **[Verified]** ([README](https://github.com/tielemans-dev/woven))

## Architecture and approach

- UI hot paths in **compiled Rust with GPUI** (Zed's UI framework), drawn beneath Chromium's native page views. Explicitly: no JavaScript UI runtime, no off-screen page rendering, no background polling. **[Project claim]**
- Ships its own patched Chromium engine (`engine/`); Windows builds produce `Browser.dll` loaded by `chrome.exe` - i.e. the same bootstrap-exe + client-DLL loading model we implemented for the CEF sandbox. **[Verified]** This independently confirms that layout as the modern Windows embedding pattern. **[Interpretation]**
- Performance gate: every hot path tracked against Chrome in `docs/roadmap.md#performance-gate` - claims are gated on measurement. **[Project claim]** Directly aligned with the owner's "no performance claims until feature-complete" rule, but note woven gates *continuously* against a reference; our rule defers measurement. Both are honest; theirs is only possible because their scope is stable. **[Interpretation]**

## Features (official descriptions)

- **Arc-like sidebar/Spaces:** favorites, per-Space pinned tabs, folders, auto-archiving Today tabs; profiles separate from Spaces; command bar; split view; Peek; Little Window; link rules; Space themes. **[Project claim]**
- **Built-in ad blocker on uBlock Origin's lists** from the first page. **[Project claim]**
- **Extensions** from the Chrome Web Store; passwords, autofill, passkeys, imports included. **[Project claim]**
- **Agent integration:** ask from the command bar with a user's own Claude Code CLI / ChatGPT sign-in / API key, or connect any MCP client to woven's local MCP server. Agents work in **isolated tabs of their own**, never stealing focus; permission modes (*Look only*, *Work on pages*, *Full access*); site blocklists; human steps at login/2FA/CAPTCHA; activity log. Agents never read passwords, cookies or autofill data, and stay off until enabled. **[Project claim]**
- **E2E-encrypted sync** with 24 recovery words, self-hostable. **[Project claim]**

## Strengths

- Performance discipline: Rust UI under native page views, no JS runtime, no polling, gate against Chrome.
- A carefully bounded agent model (isolated tabs, permission modes, secret exclusion, audit log) - arguably the best-designed agent UX in the set, even though it is out of scope for us.
- Uses GPUI (a serious Rust UI toolkit) rather than a web-based chrome.
- Cross-platform packaging with signed-ish update flows, Flatpak, installer.

## Weaknesses and risks

- **GPL-3.0-or-later**: strong copyleft; code reuse would force our whole browser GPL. Ideas only.
- Beta quality; maintaining a patched Chromium is a large burden. **[Interpretation]**
- The agent-first framing means many design decisions optimize for AI threads, which Tessera deliberately does not have. **[Interpretation]**

## What our project can learn

1. **Isolated-tab, never-steal-focus model** for anything that opens programmatically (our popups already try this) - a good UX invariant.
2. **Permission modes as a UI concept** (look / act / full) maps onto how we might expose future automation or DevTools power safely (R5) without an AI agent.
3. **Performance gate methodology** - keep recording what a claim would have to beat, even while the owner defers benchmarking.
4. **Rust UI under native page views** - our egui variant of the same architecture; their no-JS-runtime rationale validates our choice. **[Interpretation]**
5. Sync with recovery words + self-hosting as a privacy-respecting model (post-release).

## What not to copy

- Agent/AI surfaces in the product (owner direction: human-first; no MCP).
- GPUI migration - we are committed to egui; switching UI toolkits would discard a working shell.
- GPL code into our tree.

## Licensing

GPL-3.0-or-later (site MIT). Concepts and observed behaviour only; no code.

## Sources

- https://github.com/tielemans-dev/woven (README, accessed 2026-12-19)
- https://wovenbrowser.com and /help, /mcp (accessed 2026-12-19)
