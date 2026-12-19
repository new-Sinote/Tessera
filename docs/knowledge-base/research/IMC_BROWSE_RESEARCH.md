# IMC-Browse - Competitive Research (priority 5: practical CEF implementation)

**Accessed:** 2026-12-19
**Labels:** **[Verified]** = from the project's own README on 2026-12-19. **[Project claim]** = stated by the project. **[Interpretation]** = our analysis.

## What it is

`ItMeCasey/IMC-Browse`: "A fast, private Windows browser built in Rust on embedded Chromium (CEF)." Blocks ads/trackers natively, runs **Chrome and Firefox extensions**, keeps every page in Chromium's sandbox, no account/sync/telemetry. Windows 10/11 x64. Early status; GitHub Actions builds releases. **No licence chosen yet - all rights reserved** (cannot reuse code). **[Verified]** ([README](https://github.com/ItMeCasey/IMC-Browse))

## Practical CEF implementation notes (the reason it is on our list)

- Uses the **`cef` crate at 156.2.0** with `export-cef-dir` to fetch the matching runtime; `CEF_PATH` points at it. **[Verified]**
- **The app is a DLL (`imc-browse.dll`) loaded by a renamed `bootstrap.exe` (`imc-browse.exe`)** - the same bootstrap + client-DLL layout we implemented in R2 for the sandbox. Their README states plainly: "that is what lets the Chromium sandbox run. `cargo run` therefore does nothing useful." **[Verified]** This is strong independent corroboration of our R2 design and of the developer-workflow caveat.
- Staging via `tools/stage-cef.ps1` into `dist/`; test hooks (`IMC_SELFTEST*`) compile only with `--features devhooks`. **[Verified]**
- Data in `%LOCALAPPDATA%\IMC-Browse` (config.json, cef-profile, extensions, lists, history.json). **[Verified]**

## Features (from README)

**Speed/size:** tab hibernation with a "Zzz" badge; tabs playing sound are never slept. Native ad/tracker blocking with **EasyList, EasyPrivacy and friends**; HTTPS-first; no background phoning home; `--update-lists` CLI. **[Project claim]**

**Security:** Chromium sandbox on (pages at Untrusted integrity, GPU at Low); zero ambient permissions; **ghost tabs** (in-memory private tabs never saved/restored/historied); DoH toggle; proxy/VPN kill switch; DPAPI-encrypted passwords/cards with manual, HTTPS-only, exact-site fill; **Ed25519-signed updates** hash-checked before replacement. **[Project claim]**

**Extensions:** Chrome Web Store and Firefox Add-ons install; **MV2 Chrome extensions and Firefox add-ons are converted to the current format** on install ("most, not all"); popup panels; settings management. **[Project claim]** This is the most ambitious extension story in the set - CEF normally has no extension handler path as complete as Firefox's.

**Everyday:** tab drag/reorder/new-window/between windows, vertical tabs, crash restore; history with omnibox suggestions; bookmark import (Chrome/Edge/Brave/Vivaldi/HTML); downloads manager; per-site zoom; mouse gestures; mute; themes; registers as a Windows browser and offers default; optional AI side panel that just opens the AI website with your login and sends a page only on click; CLI control for agents off by default. **[Project claim]**

## Strengths

- A working Windows-only CEF browser with sandbox, hibernation, extensions, signed updates and a real downloads/history/bookmarks stack - a very useful practical map of what a CEF shell must own. **[Interpretation]**
- Correct modern Windows layout (bootstrap + DLL) and honest dev workflow note. **[Verified]**
- Versioned date scheme `YYYY.M.N` and nightly/release channels. **[Verified]**

## Weaknesses and risks

- **No licence** = legally unusable for us even as snippets. **[Verified]**
- Early status; single author; Windows only. **[Verified/Interpretation]**
- Extension conversion is a big maintenance surface; "most, not all" honesty is good but the compatibility promise is shallow. **[Interpretation]**

## What our project can learn

1. Their **staged dist workflow** (`stage-cef.ps1` + DLL + bootstrap) mirrors our `bundle-sandbox.ps1` - cross-check ours against theirs for CEF runtime file completeness.
2. **Hibernation with a visible badge** and "never sleep audible tabs" - a concrete R4 freeze/discard policy starting point.
3. **Ghost tabs** = our private tabs; compare our exclusion list (history, session, downloads, permissions) against theirs.
4. **Signed self-updates** with a compiled-in public key - R7 reference.
5. **Default-browser registration** on Windows - R7.
6. **DoH/VPN kill switch** as future privacy depth (R6).
7. Their extension-conversion approach as long-range context for our #23 evaluation, not a plan.

## What not to copy

- Code (unlicensed). Conversion hacks without tests. Agent CLI surfaces (owner direction).

## Licensing

None chosen; all rights reserved. Read for ideas only.

## Sources

- https://github.com/ItMeCasey/IMC-Browse (README, accessed 2026-12-19)
- https://github.com/ItMeCasey/IMC-Browse/blob/main/docs/ARCHITECTURE.md and SECURITY.md (referenced; not fetched)
