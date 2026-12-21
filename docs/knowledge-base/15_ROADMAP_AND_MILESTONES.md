# 15 - Roadmap and Milestones

> **SUPERSEDED (engine/shell) 2026-12-18.** The Servo/egui framing in this document is historical. Current engine/shell decisions live in `CONTEXT.md` and `docs/prototype/ENGINE_COMPARISON.md`; surviving principles (memory, privacy, data, testing) remain valid where marked otherwise.


**Status:** Preliminary roadmap, 14 stages, no invented deadlines or dates. Sequence is logical, not calendar-based; parallel tracks are expected. Updated 2026-12-17.
**Evidence basis:** all KB docs; stage gates synthesize [Servo strategy](03_SERVO_ENGINE_STRATEGY.md), [Architecture](04_ARCHITECTURE_OVERVIEW.md), [Extension plan](08_EXTENSION_COMPATIBILITY.md), [Functionality scope](09_BROWSER_FUNCTIONALITY_SCOPE.md), [Testing](14_TESTING_AND_QUALITY.md), and [Open Questions](16_OPEN_QUESTIONS.md).

## How to read this roadmap

- Stages are **dependency-ordered workstreams**, not a promise that one finishes before another starts. Design, research, and some components run in parallel.
- Each stage has a **goal**, **dependencies**, **independently developable components** (can proceed without the full engine), **key risks**, and **exit gate** (evidence required before the stage counts as complete).
- No dates or durations are assigned. Estimates require a staffing and funding decision not yet made. **[No invented deadlines]**
- A stage gate is not "code merged"; it is demonstrable behavior with tests/evidence.

## Track overview

```text
Engine track:       [4 Servo embed & composite] -> [5 Multi-tab/navigation] -> [8 Tab lifecycle] -> [13 Hardening] -> [14 Release ops]
Shell/Product track: [1 Research] -> [2 Shell prototype] -> [3 Core state/storage] -> [6 Essential features] -> [12 Customization/Windows] -> ...
Privacy track:      [7 Blocking/privacy] (needs 5) -------------------------------------------> [13 Security validation]
Extension track:    [9 Ext phase 1] (needs 5/7) -> [10 Ext phase 2] ------------------------> [13 audit]
Advanced track:     [11 Media/passwords/passkeys/PDF/DevTools/a11y] (needs 5/6) ------------> ...
Release track:      [14 Packaging/updates/beta] (needs 12 + 13 + declared scope)
```

## The 14 stages

### Stage 1 - Research and architecture validation

- **Goal:** Prove the riskiest assumptions before committing to a full build: Servo embedding + egui on Windows, compositing path, input/IME/accessibility bridge, baseline memory/startup, build/media constraints.
- **Dependencies:** none (this KB is the research artifact).
- **Independently developable:** research updates; embedding spike crate; benchmark harness scripts; media/GStreamer packaging spike; threat model; design tokens/fonts.
- **Scope:** build a `servo` 0.9.0 + winit/egui window showing a real local HTML page in the content area with our chrome; test `WindowRenderingContext` vs `OffscreenRenderingContext`; measure build time, binary size, private working set, commit, idle CPU, input/IME, AccessKit compatibility, Windows DPI/snap/resize. Record exact versions.
- **Risks:** Servo API churn; GL/wgpu context conflicts; IME/accessibility complexity; Windows build toolchain (clang/MSVC); GStreamer.
- **Exit gate:** documented spike result with reproducible build; chosen compositing path (ADR); measured shell+Servo baseline; go/no-go on engine architecture. Knowledge base reviewed.

### Stage 2 - Shell prototype and design system

- **Goal:** A polished, launch-tested Windows browser shell that defines the product's identity and interaction patterns (Phase 2 deliverable).
- **Dependencies:** KB complete (this stage's Phase 2 slice may start before Stage 1 finishes because it has no engine dependency).
- **Independently developable:** egui design system/tokens; merged title/tab bar and window controls; sidebar with Spaces; omnibox and navigation parser; internal pages (new tab, settings, engine pending, placeholders); settings persistence; tests.
- **Risks:** egui styling limits; undecorated window resize/snap quirks; DPI/accessibility.
- **Exit gate:** Phase 2 acceptance criteria in [Testing](14_TESTING_AND_QUALITY.md) and [Development Report](../prototype/DEVELOPMENT_REPORT.md): build, launch, screenshot, clean exit. **Status: delivered by this mission's Phase 2 prototype (documented in report).**

### Stage 3 - Core state, storage, and profile foundation

- **Goal:** Production foundation for tabs/spaces/history/bookmarks/downloads/settings/sessions and clean crate boundaries.
- **Dependencies:** Stage 2 (UI shell) for interactive surfaces; can start right after Stage 1 decisions.
- **Independently developable:** `tessera-core` reducers and command registry; SQLite schema/migrations (`rusqlite` vs `redb` spike); settings TOML schema/validation; storage worker + tokio; profile directories; import/export fixtures; crash-safe session snapshots.
- **Risks:** schema churn; migration correctness; main-thread violations; settings validation.
- **Exit gate:** core/storage tests and migration tests pass; shell uses real core state and persists a full session across restart (internal pages); no blocking I/O on UI thread; crate split done.

### Stage 4 - Servo engine embedding and rendering

- **Goal:** Real Servo-rendered web content inside the Tessera content area with robust lifecycle and navigation plumbing.
- **Dependencies:** Stage 1 (compositing decision, Servo spike); Stage 2 (content viewport, chrome); Stage 3 (tab model).
- **Independently developable:** `tessera-engine` trait and mock backend; Servo `WebView` wrapper; delegate/event translation; input hit-region routing; IME experiment; crash handler; engine status/diagnostics page.
- **Risks:** rendering flicker/context sharing; input/IME; API churn; memory overhead of embedding; security posture.
- **Exit gate:** typing a URL loads the page via Servo in the active tab inside Tessera chrome; back/forward/reload; crash recovery; internal pages still work; baseline memory/startup measured; no fallback engine path.

### Stage 5 - Multi-tab WebViews, Spaces, and navigation

- **Goal:** Multiple concurrent tabs across Spaces with correct navigation, history, tab switching, new-window requests, and session/restore hooks.
- **Dependencies:** Stage 4; Stage 3.
- **Independently developable:** tab manager against mock engine; per-tab history stacks; tab switcher UI/search; new-window handling mapping; zoom/find hooks; favicon/title/loading UI; restore-as-discarded policy.
- **Risks:** per-tab memory; view visibility/compositing; lifecycle event ordering; new-window/popup mapping; GPU resource cleanup.
- **Exit gate:** 10+ tabs in multiple Spaces; switch/close/reopen with correct content; history and titles update; crash in one tab doesn't kill UI; session restore brings tabs back lazily.

### Stage 6 - Essential browser functionality

- **Goal:** Daily-use table stakes around the engine: history, bookmarks, downloads, search engines, omnibox autocomplete, error pages, private windows, clear data, import/export, full settings.
- **Dependencies:** Stage 3, Stage 5; UI components may be built in parallel against core.
- **Independently developable:** history/bookmark managers and queries; downloads manager (with test local server); search engine management and omnibox ranking; error page designs; private-window ephemeral profile; import/export parsers; clear-data service; permission storage.
- **Risks:** downloads integration with Servo (who owns transfer?); import formats/privacy; corrupt data recovery; scope creep.
- **Exit gate:** listed features work end-to-end with tests and are usable for a real browsing session; data survives restart/crash; import/export verified; private window leaves no session data.

### Stage 7 - Privacy, content blocking, and security controls

- **Goal:** Privacy-by-default controls that actually function: adblock-rust, per-site shields, cookie/state partitioning, HTTPS-first, permission prompts, fingerprinting standard mode.
- **Dependencies:** Stage 5 (network/request hooks); Stage 6 (permission/settings storage). The filter engine integration and UI can be developed earlier in isolation.
- **Independently developable:** adblock-rust wrapper + list updater with signature verification; shields panel UI; rule/request test harness; permission decision core; HTTPS-first state machine; fingerprinting feature flags; endpoint disclosure UI.
- **Risks:** Servo networking hooks missing (upstream work); cosmetic filtering breakage; cookie partitioning breakage; fingerprinting API coverage; HTTPS-first fallback UX; Safe Browsing strategy.
- **Exit gate:** default lists block a measured share of test ad/tracker requests; per-site exceptions work; HTTPS-first tested against a local HTTP/HTTPS server; permissions default-deny; no unverified "blocked" UI; security limitations published.

### Stage 8 - Memory and tab lifecycle system

- **Goal:** Deliver the flagship memory-management behavior without breaking user work: active/warm/frozen/discarded states, safeguards, pressure policy, dashboard, benchmark suite.
- **Dependencies:** Stage 5 (multi-tab engine hooks); Stage 7 optional for per-site exceptions. Policy/state-machine code and dashboard can be built earlier against a mock engine.
- **Independently developable:** lifecycle selector with protection predicates; suspend/resume/discard command plumbing and UI indicators; memory metrics via `windows`/`sysinfo`; dashboard; benchmark harness; restoration tests; never-sleep site list.
- **Risks:** Servo freeze/discard/restore hooks may not exist or may lose state; pressure heuristics; false protection gaps; bfcache handling.
- **Exit gate:** 20-50 tab stress tests show measurable memory reduction versus baseline under the published protocol; audio/video/calls/uploads/forms/auth/pinned/DevTools tabs are never suspended in automated tests; discarded tabs restore acceptably or are gated; dashboard shows real metrics; benchmark report published with methodology.

### Stage 9 - Extension runtime, phase 1: foundation and declarative extensions

- **Goal:** Stand up the extension architecture safely: manifest/capability layer, reviewed package install/enable/disable, static DNR rules, CSS content scripts, toolbar metadata, permissions, secure catalog; deliver E0-E1 from [Extension doc](08_EXTENSION_COMPATIBILITY.md).
- **Dependencies:** Stage 5 (engine hooks); Stage 7 (network rules pipeline); package signing/upstream hooks.
- **Independently developable:** manifest parser/validator and capability matrix; package format/signature verification; extension manager UI; DNR rule model and matching tests; catalog build tooling; content CSS injection.
- **Risks:** Servo network/DOM hooks; security of executable resources; catalog/review effort; scope confusion with full compatibility.
- **Exit gate:** a reviewed extension package installs with explicit permissions, blocks test requests via static DNR and applies cosmetic CSS, can be disabled/removed cleanly, and cannot exceed declared permissions. Capability matrix published; no claims of general Chrome compatibility.

### Stage 10 - Extension runtime, phase 2: compatibility runtime

- **Goal:** Real WebExtension execution: isolated-world JS content scripts, extension pages/popups/options, background service-worker-like lifecycle, storage/messaging, tabs/windows/scripting/action APIs, dynamic/session DNR, alarms/contextMenus/notifications, permissions; deliver E2-E3 and begin E4.
- **Dependencies:** Stage 9; extension JS runtime/process decision; significant Servo hooks or upstream work.
- **Independently developable:** API broker and each API namespace with contract tests; JS runtime embedding evaluation; background scheduler lifecycle; extension pages host; real-extension corpus harness; compatibility shim layer.
- **Risks:** largest scope item; security isolation; JS engine/process choice; API surface breadth; real-site/extensions compatibility; Chrome Web Store distribution/legal.
- **Exit gate:** declared MV3 subset passes the conformance suite; a corpus of real extensions (simple content-script extensions, a popup/options extension, a DNR-based blocker, a storage/messaging extension) passes documented tests; per-extension memory/CPU is bounded; security review complete; compatibility matrix public and honest.

### Stage 11 - Credentials, passkeys, media, PDF/printing, DevTools, accessibility

- **Goal:** Round out high-value web platform/product features on top of the engine.
- **Dependencies:** Stage 5/6; media/GStreamer packaging decisions from Stage 1; engine capabilities for WebAuthn/print/PDF/devtools.
- **Independently developable (parallel sub-tracks):**
  - Password manager vault (OS-protected), generator, autofill UI, import/export, re-auth.
  - Passkeys/WebAuthn integration research + implementation plan.
  - GStreamer bundling/codec/media controls/autoplay/mute.
  - PDF viewer/print pipeline.
  - DevTools host UI (Servo Inspector/Console/Debugger).
  - Accessibility bridge, IME refinement, Narrator testing, high contrast.
  - Notifications (toast with AUMID), spellcheck.
- **Risks:** WebAuthn support in Servo may be absent; media codec licensing/packaging; DRM; PDF/print engine hooks; GStreamer size/updates; DevTools protocol glue; accessibility tree merging.
- **Exit gate:** password manager works with OS storage and tests; common audio/video plays (documented codec matrix); PDF/printing workflow defined and working for common cases; DevTools usable; accessibility smoke tests pass with Narrator; unsupported items (WebRTC, DRM) explicitly listed in release notes.

### Stage 12 - Customization, UX polish, and Windows integration

- **Goal:** Make Tessera feel like a complete, personal, native Windows browser shell.
- **Dependencies:** Stage 2/3/5/6; can proceed in parallel with later engine/extension work.
- **Independently developable:** optional customization beyond the Pure Black baseline: additional presets/accents only if they preserve the default, light/dark/system options, compact/auto-hide chrome, command bar and remappable shortcuts; tab folders/groups; Split View UI; Peek/Glance-style previews; new-tab customization; theme/mod system (validated CSS) + gallery later; onboarding; single-instance forwarding; protocol args; Windows notifications, jump lists, taskbar progress; settings for OS integration.
- **Risks:** Split View/multi-view compositing; CSS mod safety; UI polish endless scope; Windows shell quirks (snap layouts, AUMID).
- **Exit gate:** design system tokens fully driven by settings; theme import/export works; command bar covers all actions with keyboard navigation; single-instance and protocol open work; Windows integration tests pass; UX review against [UI design doc](10_UI_UX_DESIGN_SYSTEM.md) checklist.

### Stage 13 - Hardening, conformance, performance validation, and security review

- **Goal:** Prove the browser is trustworthy and usable, not just featureful.
- **Dependencies:** all feature stages in the declared release scope (at minimum 4-8, 12; extension/credentials stages as scoped).
- **Independently developable:** real-site test matrix execution; WPT tracking; fuzzing/harnesses; performance benchmark runs (1/5/10/20/50 tabs, 1/4/8-hour sessions, lifecycle protections); crash/leak fixes; Windows sandbox research and prototype (AppContainer/restricted token/job); security audit planning; accessibility audit; dependency/license audit; documentation/limitations page.
- **Risks:** compatibility long tail; security defects; sandbox being infeasible early; performance regressions; audit findings requiring redesign.
- **Exit gate:** agreed real-site threshold met for declared scope; no open S0/S1 defects; benchmark report published with protocol and comparisons; threat model controls verified; external security review completed for claimed boundaries; accessibility core flows verified; limitations documented publicly.

### Stage 14 - Packaging, updates, beta, and release operations

- **Goal:** Ship and safely operate the browser on Windows.
- **Dependencies:** Stage 12 (Windows integration), Stage 13 (quality gates); declared feature scope from Stages 4-11.
- **Independently developable:** WiX/MSI or custom installer; registry/default-browser flow; AUMID/shortcuts/uninstall; code-signing setup; signed update client/server and rollback; staged rollouts/channels; crash-recovery and safe-mode; release notes/website/docs; issue tracker/support; security disclosure process; privacy policy/endpoint list; telemetry-free crash opt-in; key custody/rotation; beta feedback loop; release cadence.
- **Risks:** code-signing cost/reputation; SmartScreen; MSIX/default-browser pitfalls; update server compromise; installer regressions; support load; funding/sustainability.
- **Exit gate:** signed installer and automatic update work on clean Windows 10/11 VMs including upgrade, rollback, offline/failed update, and uninstall; default-browser user flow verified; beta release checklist complete; security/privacy docs published; incident response and signing-key ownership documented; final release go/no-go recorded.

## Parallel workstreams and independently developable components

Even while Servo integration is unproven, these can progress independently and reduce critical-path risk:

- **Design system + UI shell + internal pages** (Stage 2; already prototyped).
- **Core state machine, command registry, storage schema/migrations, import/export** against mock engine (Stages 2-3, 6).
- **Benchmark harness, memory metrics, tab-lifecycle policy state machine and protection tests** (Stages 1, 8).
- **adblock-rust wrapper, list updater, request-matching test harness, shields UI** (Stage 7).
- **Extension manifest parser, capability matrix, DNR rule engine tests, package signing/catalog tooling, extension manager UI** (Stage 9) - runtime pieces needing engine hooks wait for Stage 5.
- **Theme/token system, command bar, settings, onboarding, docs/website** (Stages 2, 12).
- **Installer/updater research and skeleton, Windows registration module, single-instance/pipe forwarding** (Stages 12/14) can be exercised with the shell before web rendering exists.
- **Threat model, security policy, privacy docs, capability/limitations pages** (continuous).

## Critical path and top risks

**Critical path:** Stage 1 (embedding/compositing proof) -> Stage 4 (engine in product) -> Stage 5 (multi-tab) -> Stages 7/8/9-10 -> Stage 13 -> Stage 14.

**Top program risks:**

1. **Servo compatibility and security gaps** (WPT 67.6%/93.8%; WebRTC 4.8%; no Windows sandbox). Mitigation: staged scope, upstream contributions, honest limits, sandbox workstream, real-site matrix.
2. **Extension runtime scope** (multi-year effort if fully general). Mitigation: versioned capability contract, phase E0-E4, dedicated owner, no overclaiming.
3. **Memory policy breaking user work.** Mitigation: strict safeguard list, freeze-before-discard, restore tests, no heap-halving tricks.
4. **Embedding/IME/accessibility/compositing surprises.** Mitigation: Stage 1 spike is a hard gate; ADR before commit.
5. **Sustainability/funding.** A browser is a long-term security commitment. Mitigation: open governance, scoped roadmap, transparent funding, avoid single-maintainer dependency, build community early.
6. **Overpromising.** Mitigation: evidence labels, public capability matrices, no dates until staffing is known.

## What is explicitly not scheduled yet

Mobile versions, enterprise management, AI assistant features, built-in mail/calendar/feed clients, DRM playback, WebRTC parity, full Chrome Web Store integration, sync service, and non-Windows platforms. These require separate investigation and are not implied by the 14 stages.
