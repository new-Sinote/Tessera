# ADR-0001: Servo as the Rendering Engine

> **SUPERSEDED 2026-12-18.** On owner direction the project removed Servo
> entirely and adopted CEF as the sole web engine. See
> [`ENGINE_COMPARISON.md`](../../prototype/ENGINE_COMPARISON.md).
> Retained as a historical record only; do not implement from this ADR.

- **Status:** Superseded by the 2026-12-18 CEF decision (see `ENGINE_COMPARISON.md`)
- **Date:** 2026-12-17
- **Deciders:** Project founder/direction (user requirement); documented by the research phase.
- **Related:** `Servo Engine Strategy` (removed 2026-12-21; see git history), [Servo research](../research/SERVO_RESEARCH.md), `Architecture overview` (removed 2026-12-21; see git history), [Rust stack research](../research/RUST_STACK_AND_WINDOWS_RESEARCH.md), [Market landscape](../02_MARKET_AND_COMPETITOR_LANDSCAPE.md).

## Context

We are building a new Windows desktop browser whose priorities are memory/RAM efficiency, privacy, full browser functionality, a beautiful UI, and deep customization. The engine choice is the most consequential architectural decision:

- The market is dominated by **Chromium** (Chrome, Edge, Brave, Vivaldi, Arc, Dia, Helium, ungoogled-chromium, qutebrowser via QtWebEngine, Light Browser via WebView2) and **Gecko** (Firefox, Zen). Choosing either would make the product a skin/variant of an existing engine ecosystem rather than an independent browser. **[Verified across competitor research]**
- **Servo** is an actively developed, open-source (MPL-2.0) browser engine written primarily in Rust, now publishing monthly releases (v0.9.0 on 2026-12-11) with an embeddable API and LTS line. It reports major Servo-vs-Servo Speedometer and memory improvements and shows a rising WPT pass rate (latest stored 2026-12-16 run: 67.6% tests / 93.8% subtests overall). **[Verified from Servo research and wpt.servo.org/scores.json]**
- Servo is **pre-1.0**: API churn, sparse embedding docs, no extension support (maintainer: "We do not support extensions yet. It is planned for the future.", 2026-11), no Windows sandbox, weak WebRTC (4.8% tests / 15.6% subtests), and unresolved media packaging. **[Verified per Servo and Rust stack research]**
- User requirements are explicit:
  - Servo is the chosen rendering engine.
  - Never silently substitute Chromium, WebView2, CEF, Gecko, or WebKit.
  - Chrome extension compatibility is a goal via a proper runtime architecture around Servo.
  - Rust-first; memory/performance are the highest priorities.
  - Light Browser is a tab-lifecycle/performance reference, not an engine foundation.
  - Galileo is a precedent, not proof of full Chrome extension compatibility.
- Galileo Browser is attempting a Servo-derived desktop browser, showing the path is being pursued while also illustrating how early it is (no public engine/browser source or release found; bounded extension catalog). **[Verified per Galileo research]**

## Decision

1. **Adopt Servo as the sole web rendering engine** for Tessera. All web content rendering, DOM/CSS/JS execution, and page compositing come from Servo via its `servo` crate embedding API (or an upstream-accepted fork if unavoidable), integrated behind our own `BrowserEngine` abstraction.
2. **Rust-first implementation**: shell, core, engine glue, extension host, privacy plumbing, and platform layer are Rust. UI shell uses eframe/egui (winit-based) with the final compositing path decided by a Stage 1 spike.
3. **No silent or fallback engine substitution.** The product must never ship, embed, or silently switch to Chromium, WebView2, CEF, Gecko, or WebKit to "make sites work." If a capability is missing:
   - document the gap honestly in the capability matrix and UI;
   - implement or contribute the missing functionality upstream/in our runtime;
   - restrict unsupported use cases in messaging until fixed.
4. **Placeholder content in early builds is allowed only if clearly labelled as not being a web engine.** The Phase 2 prototype's content area shows internal pages and a labelled "Servo integration pending" page; it never renders web content via another engine.
5. **Build the missing browser around Servo**: browser chrome, tab lifecycle/memory management, privacy/content blocking (adblock-rust), extension runtime (isolated worlds, background runtime, API broker, DNR, UI), credentials, media packaging, Windows integration, installer/updater, and security hardening are Tessera's responsibility.
6. **Pin and wrap Servo**, contribute fixes upstream, track releases/LTS, and re-evaluate architecture only with evidence (a superseding ADR would be required to change the engine).

## Consequences

### Positive

- Genuine technical differentiation: an independent Rust engine at the core of a memory-focused, privacy-first browser. **[Interpretation]**
- Rust safety/ownership across engine and shell; shared SpiderMonkey family for page JS and potentially extension JS. **[Verified/interpretation]**
- Full control over the browser UI, tab lifecycle, and extension runtime; no licensing/vendor dependency on Chromium or WebView2. **[Interpretation]**
- Aligns with open-source values and upstream contribution; possibility to benefit from and contribute to Servo's momentum. **[Interpretation]**
- Avoids Arc-like closed-platform risk and Light-style WebView2 dependency. **[Verified/interpretation]**

### Negative / risks

- **Compatibility:** 67.6% of enabled WPT tests overall, 4.8% WebRTC, CSS grid 48.2% at snapshot; many sites will break early. Requires a long compatibility effort. **[Verified numbers]**
- **No extension support in Servo**; building a WebExtension runtime is a major multi-stage project. **[Verified]**
- **No Windows sandbox** today; security posture must be communicated honestly, and sandboxing is dedicated work. **[Verified]**
- **Pre-1.0 API churn and sparse docs**; upgrade and maintenance burden. **[Verified]**
- **Media/GStreamer packaging, codecs, DRM, WebRTC** are unresolved and may constrain early releases. **[Verified/open]**
- **Longer time to first usable browser** than embedding Chromium would take. **[Interpretation]**
- **Sustainability:** Servo and Tessera both need funding/maintainers for security-critical long-term work. **[Interpretation]**
- **UI shell must bridge IME/accessibility/input** with web content; unproven integration details. **[Open]**

### Mitigations (see roadmap)

- Stage 1 embedding/compositing spike as a hard gate; no large build-out before it proves out.
- Pin exact Servo revision/tag; wrap all engine types; budget migration per release; use LTS once suitable.
- Contribute upstream hooks needed for adblock, extension worlds, downloads, WebAuthn, sandboxing, media.
- Publish honest capability matrices; no unverified security/performance/compatibility claims.
- Build shell, core, design system, adblock wrapper, extension manifest/DNR tooling, benchmarks, and installer pieces independently of engine readiness.
- Do not promise dates before staffing is known.

## Alternatives considered

| Alternative | Why not chosen |
|---|---|
| **Chromium / Blink** (directly or via Electron-like embedding) | Mature and compatible, but makes Tessera another Chromium reskin; violates the independent-engine goal and would not provide a genuine memory/architecture differentiator. Explicitly rejected by project requirements. |
| **WebView2** (Light Browser, Tauri default, Edge) | Runtime dependency on Microsoft Edge; no engine control; violates "WebView2 not the foundation" requirement; closed runtime roadmap; cannot implement independent tab lifecycle/extension architecture at engine level. |
| **CEF (Chromium Embedded Framework)** | Bundles Chromium; huge binary and memory; same differentiation problem; C/C++ integration. |
| **Gecko** (Firefox/Zen) | Independent and compatible, but a huge legacy C++ codebase; Rust is not the primary UI/glue language; Servo is the chosen Rust engine and already shares SpiderMonkey. |
| **WebKit / WebKitGTK / WPE** | Platform mismatch on Windows (no first-class WebKit port with our requirements); different extension model; not Rust. |
| **Galileo Engine** | No public engine/browser source or release found as of 2026-12-17; not a usable dependency; we can learn from its public staging/catalog practices. |
| **Build an engine from scratch** | Infeasible for this project; Servo already represents over a decade of work. |
| **Tauri/Verso runtime (`tauri-runtime-verso`)** | Git-only prebuilt sidecar; documented origin-handling caveats; immature; not a browser foundation today. |

## Evidence / compliance

- Every build and report must clearly state Servo integration status; the Phase 2 report documents that no web engine is attached yet and that no Chromium/WebView2 content is used.
- Code review must flag any dependency or code path that embeds another web engine or webview for pages. Platform webviews for nothing page-related (if ever) require explicit ADR approval.
- Capability claims (extensions, security, compatibility) require cited evidence/tests before external publication.
- This ADR can only be superseded by a new accepted ADR with explicit rationale and user-visible consequences; the default is to keep Servo.
