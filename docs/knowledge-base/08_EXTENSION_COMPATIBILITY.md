# 08 - Extension Compatibility

> **SUPERSEDED (engine/shell) 2026-12-18.** The Servo/egui framing in this document is historical. Current engine/shell decisions live in `CONTEXT.md` and `docs/prototype/ENGINE_COMPARISON.md`; surviving principles (memory, privacy, data, testing) remain valid where marked otherwise.


**Status:** Architecture and phased plan. **Servo does not support extensions as of 2026-12-17; the Phase 2 prototype ships no extension runtime.** Nothing in this document is a claim of current compatibility.
**Evidence basis:** [EXTENSION_COMPATIBILITY_RESEARCH.md](research/EXTENSION_COMPATIBILITY_RESEARCH.md) (full source table), [GALILEO_RESEARCH.md](research/GALILEO_RESEARCH.md), [SERVO_RESEARCH.md](research/SERVO_RESEARCH.md).

## The honest baseline

- **Servo maintainer reply** on GitHub Discussion #49974 ("Webextension support", created 2026-11-10): "We do not support extensions yet. It is planned for the future." **[Verified]** ([Discussion #49974](https://github.com/servo/servo/discussions/49974), accessed 2026-12-17)
- **Galileo's public extension repository** describes a bounded runtime: reviewed MV3 packages with static `declarativeNetRequest` rules, browser-parsed `content_scripts.css`, and browser-owned toolbar metadata, plus digest-verified executable packages disabled until permission review and explicit enablement. Its catalog labels missing Chrome/Firefox behaviours and does not claim complete compatibility. **This is not proof that Chrome extensions work generally on Servo.** **[Verified]** ([GalileoExtensions README](https://github.com/GalileoBrowser/GalileoExtensions), accessed 2026-12-17)
- **Firefox, Safari/WebKit, and Lilo** all have real native extension runtimes and still document differences from Chrome and between versions (background lifecycle, APIs, storage, `webRequest` blocking, DNR semantics). Even mature platforms need compatibility shims and contract tests. **[Confirmed per extension research]**

**Conclusion:** Chrome extension compatibility is achievable only by building a **browser-owned WebExtension runtime** around Servo: isolated script worlds, a wakeable background runtime, privileged API brokers, per-extension storage, UI surfaces, network hooks, permission enforcement, and a package lifecycle. A `chrome.*` JavaScript polyfill alone cannot supply any of those behaviors. **[Core finding of extension research]**

## What a Chrome extension actually needs

### Execution contexts

| Context | Purpose | Requirements for us |
|---|---|---|
| **Content scripts** | DOM access on matching pages, in an **isolated JS world** sharing DOM but not JS variables with the page or other extensions | Multiple JS realms per page; script registration (declarative `content_scripts` + dynamic `scripting`/`tabs.executeScript`), run-at timing (`document_start`/`end`/`idle`), frames, `ISOLATED`/`MAIN` worlds, CSS injection; limited API access + message passing |
| **Background context** | Event handling, state coordination, network/API work | **MV3 Chrome:** service worker event-driven; terminated after ~30 s idle, global state lost; must use storage/IndexedDB; listeners re-registered each start. **Firefox MV3:** event pages (`background.scripts`/`page`, non-persistent); no `background.service_worker`. **MV2:** persistent or event background page. Decide supported semantics explicitly. |
| **Extension pages** | Popup/action, options, side panel, new tab/override pages, devtools pages | Extension-origin documents with APIs, strict CSP (no remote/inline script by default), browser-owned WebView-like surfaces hosting extension content |
| **Native messaging host** | Optional native program communicating over stdio with the extension | Manifest with `allowed_origins`, extension `nativeMessaging` permission, registered host manifest, process lifecycle/sandboxing, user consent |

**[Confirmed from extension research sections 1-3]**

### API surface (initial target subset)

- **Runtime & messaging:** `runtime.sendMessage`, `onMessage`, `connect`/ports, `getURL`, `getManifest`, `id`, `onInstalled`, `onStartup`, `onSuspend`, `lastError`.
- **Storage:** `storage.local`, `storage.session`, `storage.sync` (document sync semantics or make it local-only with clear label), `storage.managed`, change events, quota enforcement. (Chrome Web Storage API is unavailable in extension service workers; storage APIs must be available.)
- **Tabs & windows:** query/create/update/remove/reload, events (`onCreated`, `onUpdated`, `onRemoved`, `onActivated`), URL/title/favicon gated by host permissions, window focus/creation; our tab/space model must map cleanly to Chrome `windowId`/`tabId` (define mapping between Spaces and windows).
- **Scripting:** `scripting.executeScript`/`insertCSS`/`removeCSS`, `registerContentScripts`; `tabs.executeScript` compatibility for MV2 if MV2 is supported.
- **Action / browserAction:** per-tab icon, title, badge text/color, popup, `onClicked`; toolbar rendering in our shell.
- **Permissions:** optional permissions requests at runtime, host permissions, warning text generation, revocation UI.
- **Alarms, contextMenus, notifications, downloads, bookmarks, history, cookies, webNavigation:** implement in priority order based on real extension demand; each needs tests.
- **declarativeNetRequest:** static/dynamic/session rules, `modifyHeaders`, `block`/`allow`/`upgradeScheme`/`redirect`/`allowAllRequests`, rule limits, `onRuleMatchedDebug`; evaluated inside the network pipeline without exposing request contents. **[Confirmed API facts per research]**
- **webRequest:** observation events for MV3; blocking `webRequestBlocking` only for a narrow allowlist/policy tier if we choose to support MV2 blocking at all. Chrome's MV3 restricts blocking `webRequest` to policy-installed extensions. Decide MV2 support explicitly (Chrome disabled MV2 in 2025 and removed MV2 from the Chrome Web Store in 2026 per research; Firefox still supports both).
- **Extension UI:** popup/options pages, action icons, context menus, options opening. Later: side panel, devtools pages, omnibox suggestions, commands/shortcuts, declarativeContent.

Every API must appear in a public **capability matrix** with status (`supported`, `partial` with notes, `not supported`), version, and test references. Never silently omit a namespace or return fake data. **[Recommendation; Galileo's labelling is a good pattern]**

### Chrome manifest/version reality

- **Manifest V2 vs V3 are semantically different**, not just renamed keys: background pages vs service workers/event pages, `browser_action` vs `action`, blocking `webRequest` vs declarative rules, remotely hosted code prohibition, CSP differences. **[Confirmed per research]**
- **Chrome removed MV2** for users and the Chrome Web Store in 2025-2026 (per extension research with Chrome docs/timeline). **Firefox** still supports MV2 and does not implement `background.service_worker`. **Safari** supports both with differences. **[Confirmed per research]**
- **Decision needed (Stage 8):** target **Chrome MV3 semantics first** (the present/future Chrome Web Store), add a compatibility layer for Firefox-style event pages where feasible, and treat MV2 as a later/optional legacy tier (many privacy extensions such as uBlock Origin legacy are MV2; modern uBO Lite is MV3 DNR-based). Document the target explicitly. **[Recommendation/Open question]**

## What does NOT count as compatibility

- A JavaScript polyfill that aliases `browser.*` to `chrome.*` or promisifies callbacks. Mozilla's `webextension-polyfill` itself says Chrome now exposes `browser` and the polyfill is last-mile ergonomics; it creates no privileged behavior. **[Confirmed]**
- Repackaging/extensions conversion tools (e.g., Safari's packager) that don't implement unsupported APIs. **[Confirmed]**
- A curated catalog of static rules and CSS content scripts presented as "Chrome extension support" (Galileo's bounded runtime). **[Confirmed README; interpretation]**
- Loading unpacked extensions in a devtools-only embedded runtime (Electron's extension support is a non-goal for full compatibility). **[Confirmed per research]**

## Target architecture for Tessera

```text
+-------------------- tessera-app / UI ---------------------+
| action UI, popup/options host surface, extension manager   |
+---------------------------^--------------------------------+
                            | privileged calls / events
+--------------------- tessera-ext-host ---------------------+
| Manifest + Capability layer (MV2/MV3 parse, validation,   |
|   warnings, compatibility matrix)                          |
| Extension registry & lifecycle (install/update/disable)    |
| Permission broker (origin, permissions, storage, UI)       |
| Background runtime (service-worker-like event loop,        |
|   timers/alarms, wake on events, terminate idle)           |
| Storage (per-extension, quotas, session/local/sync)        |
| Messaging router (runtime, tabs, ports, native hosts)      |
| Content-script manager (inject into isolated worlds, CSS)  |
| API handlers: tabs, windows, scripting, action, alarms,    |
|   contextMenus, downloads, notifications, webNavigation... |
+------+------------------------------+----------------------+
       | DOM/CSS injection, isolated | request/response events
       | worlds via Servo hooks      | via Servo network hooks
+------v------------------------------v----------------------+
|                tessera-engine (Servo wrapper)              |
|  WebView per tab, isolated realms, script injection,       |
|  webRequest/DNR hooks, extension-origin views              |
+------------------------------------------------------------+
```

- **Process isolation:** strongly prefer running the extension host/broker in a separate process (or at least isolate extension JS runtimes from the UI thread) once the extension API surface moves beyond trivial handlers, so a buggy or hostile extension cannot freeze or crash the browser UI. This is a design goal; exact process architecture is an [open question](16_OPEN_QUESTIONS.md). **[Recommendation]**
- **JavaScript engine:** reuse SpiderMonkey via the `mozjs` crate (matches Servo's engine family) or another embedded engine; evaluation criteria: security/isolation, binary size/RAM per runtime, build complexity on Windows, performance, API maturity. Do not run extension JS on the UI thread. **[Open question from Rust stack research]**
- **Servo hooks required:** isolated worlds/realm creation with DOM bindings, content-script injection and CSS, `window.postMessage`/custom events between worlds, extension-origin page hosting, request/response interception for DNR and webRequest, navigation events, storage partition per extension, action UI metadata callbacks. Some may require upstream Servo contributions. **[Recommendation/open]**
- **Network rule precedence:** built-in adblock/privacy rules and extension rules must be ordered and audited. Extensions with declared permissions can add rules; permissions can't silently disable built-in protection. Conflicts logged in a debug view. **[Recommendation]**

## Phased delivery plan

| Phase | Scope | Exit criteria | Dependencies / risks |
|---|---|---|---|
| **E0 - Contract & spike** | Define target manifest versions and API subset; write capability matrix skeleton; spike isolated worlds / script injection in Servo; prototype DNR matching against test requests | An upstream or patched Servo spike runs a content script in an isolated world and intercepts a request; matrix skeleton published | Servo hooks; may need upstream work |
| **E1 - Declarative & cosmetic** | Reviewed extension package install (signed, explicit enable/disable), static DNR rules, CSS content scripts, toolbar action metadata, no background JS | A curated blocker-like package blocks test requests/cosmetic elements; tests cover install/permission/disable | Network hooks; package signing; catalog policy |
| **E2 - Content scripts & isolated runtime** | JS content scripts (isolated/main worlds), `runtime` messaging, `storage.local/session`, `tabs` query/messaging, `action` popup/badge/click, options page hosting | A simple MV3 extension that injects a DOM button, stores state, and talks to its popup and background passes contract tests | JS engine embedded, isolated realms, extension pages UI |
| **E3 - Background runtime & broader APIs** | Service-worker-like background lifecycle (idle termination, event wake), alarms, contextMenus, notifications, downloads, webNavigation, windows/tabs beyond basics, scripting API, declarativeNetRequest dynamic/session rules, permission prompts | Top-N real extensions from a chosen target list work; conformance suite passes declared subset; documented gaps | Extension host process, many broker APIs |
| **E4 - Compatibility hardening** | Firefox-style event-page support, optional MV2 legacy tier (explicitly labelled), native messaging, side panel/devtools/omnibox, import/export of extension settings, performance budgets | Public compatibility matrix with measured pass rates; security review; extension update/signing pipeline | Long-term sustained team; legal review of store/format usage |

No dates are promised; stages follow the main [Roadmap](15_ROADMAP_AND_MILESTONES.md) at Stages 8-9 and continue through beta. **[Recommendation]**

## Security requirements for the extension system

1. **Least privilege:** only requested permissions granted; runtime optional permission prompts; host permissions clearly explained and scoped (active tab where possible). **[Confirmed best practice per Chrome docs in research]**
2. **No silent privilege escalation on update:** new permissions require re-approval. **[Recommendation]**
3. **Review + signing:** curated catalog with automated static checks, manual review for high-risk permissions, signature verification, digest-pinned packages (similar to Galileo's approach but with a real runtime). **[Recommendation]**
4. **No remote code:** enforce extension CSP; reject/blocks remotely hosted executable code per MV3. **[Confirmed MV3 rule]**
5. **World isolation & broker mediation:** content scripts never get direct references to privileged browser/engine objects; all privileged calls are validated by the broker. **[Recommendation]**
6. **Quotas & kill switches:** per-extension storage/CPU/memory budgets, disable misbehaving extensions, crash containment. **[Recommendation]**
7. **Opt-in developer mode** for unpacked extensions; clearly marked; disabled/limited in private windows by default. **[Recommendation]**

## Testing and compatibility measurement

- **Contract/conformance suite** per API and lifecycle scenario: install/update/uninstall, service worker termination and wake, message ordering, storage quotas, content-script timing/frames, DNR precedence/rule limits, permissions denial, CSP violations, popup lifecycles. **[Recommendation]**
- **Real-extension corpus** with categories (password manager, content blocker, translator, dark mode, tab manager, note clipper). Publish which versions and tests pass; every failure gets a matrix entry. Start with simple MV3 samples and first-party test extensions. **[Recommendation]**
- **Chrome Web Store:** direct installation requires using Chrome Web Store services and may conflict with our privacy/no-account defaults and legal terms. Strategy (curated compatible catalog, self-hosted store, optional unauthenticated CRX download where permitted) is an [open question](16_OPEN_QUESTIONS.md). Never promise one-click Chrome Web Store install until it exists and is legal. **[Open question]**
- **Performance:** measure per-extension memory/CPU and background wake cost; an extension must not defeat tab lifecycle protections. **[Requirement]**

## Current status (Phase 2 prototype)

- No extension runtime exists; the sidebar "Extensions" entry opens a settings pane that states this and lists planned phases/capabilities. It does not install or run anything. **[Honest status]**
- No code from Galileo, Brave, Firefox, or other browsers is copied. **[Compliance]**
