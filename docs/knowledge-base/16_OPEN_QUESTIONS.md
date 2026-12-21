# 16 - Open Questions

**Status:** Living list, updated 2026-12-17. Each item states why it matters and how it should be resolved. None of these blocks Phase 2 shell development; several gate later stages as noted in `Roadmap` (removed 2026-12-21; see git history).

## Engine and platform

| ID | Question | Why it matters | How to resolve | Stage |
|---|---|---|---|---|
| EQ-1 | Which exact Servo revision/tag should be the first integration base (0.9.0 monthly vs 0.6.0 LTS)? | API churn, security fixes, reproducibility | Stage 1 spike: pin 0.9.0, test build; adopt LTS once frozen | 1 |
| EQ-2 | Should we own the winit loop directly or embed Servo through eframe's event loop? How are Servo's waker and frame-ready callbacks integrated? | Core architecture and input/IME routing | Build both minimal spikes; measure and choose | 1 |
| EQ-3 | `WindowRenderingContext` (shared GL) vs `OffscreenRenderingContext` -> wgpu texture for tab compositing? How do rounded corners, transparency, DPI scaling, and multiple tabs work in each? | Rendering correctness, latency, memory, UI polish | Stage 1b prototype + [ADR-0002](decisions/ADR-0002-EMBEDDING-AND-COMPOSITING.md): conditional go for egui chrome + per-tab Servo offscreen GL contexts; wgpu path not yet built (compare in Stage 4 if GL limits appear) | 1/4 |
| EQ-4 | Can Servo render multiple `WebView`s into one window efficiently, and how do visibility/occlusion/suspend/discard work? | Multi-tab, Spaces, Split View, tab lifecycle | Spike + read source + upstream questions; prototype tab manager with mock backend meanwhile | 4/5/8 |
| EQ-5 | How should IME events be routed between egui text fields (omnibox/forms) and Servo page content? | CJK/IME users cannot type correctly otherwise | Stage 1/4 test matrix with Japanese/Chinese/Korean input methods | 1/4 |
| EQ-6 | How do egui's AccessKit tree and Servo's AccessKit tree (version skew 0.24 vs 0.25.x) coexist? | Screen-reader accessibility | Confirmed in Stage 1b: Servo 0.9.0 uses accesskit 0.24.1, egui 0.38.1 uses 0.25.2; no bridge is wired (open blocker in ADR-0002). Spike with Narrator; align versions/contribute bridge | 1/11 |
| EQ-7 | Which Windows sandbox primitive is realistic for Servo content processes (AppContainer, restricted token + job object, low-integrity process, other)? | Security claims and architecture; no sandbox today | Dedicated security research/spike in Stage 13; no marketing claims until proven | 13 |
| EQ-8 | How do we package GStreamer, plugins, and codecs on Windows (H.264/AAC/MP4, hardware decode)? What is the DRM/Widevine policy? | Media playback is expected; licensing and installer size | Stage 1 media spike; legal/licensing review; decide DRM intentionally | 1/11 |
| EQ-9 | Is WebRTC viable in any near-term release given Servo WPT WebRTC 4.8% tests / 15.6% subtests? What is required? | Video calls are a major use case; cannot promise early | Track Servo WebRTC work; upstream contribution plan; be explicit about unsupported calls | ongoing |
| EQ-10 | What Servo networking APIs/hooks exist for request interception, response metadata, cookies, proxy, certificates, HSTS, downloads, and WebAuthn? Which must be built upstream? | Adblock, privacy controls, downloads, HTTPS-first, passkeys | Source audit in Stage 1/5; list required hooks; engage Servo maintainers | 1/5 |
| EQ-11 | What is the actual memory cost of Servo + egui + GStreamer in a real multi-tab session on Windows? | Core differentiator; no benchmark yet | Stage 1/8/13 protocol; publish raw results | 1/8/13 |
| EQ-12 | Which Windows pressure signal(s) should drive freezing/discarding (commit headroom, available physical memory, working-set total, combination)? What thresholds? | Lifecycle reliability and avoiding breakage | Instrument and test on 8/16/32 GB machines under controlled load | 8 |
| EQ-13 | What page state can Servo serialize/restore on discard (scroll, forms, history, media position)? | Discard safety; protection rules depend on it | Engine integration tests; restrict discard until proven | 5/8 |
| EQ-14 | What are the bfcache behavior and budget in Servo, and how does it interact with discard? | Back/forward speed vs memory | Investigate in Stage 5/8 | 5/8 |
| EQ-15 | How does Servo's DevTools support integrate with our shell (Inspector/Console/Debugger; localhost-only default)? What UI host is needed? | Developer functionality | Spike in Stage 11; check current protocol/features | 11 |
| EQ-16 | Print and PDF: what does Servo support, and do we integrate a Rust PDF viewer or rely on Windows/default handler for downloads? | Common browser tasks | Engine capability check; prototype PDF UX | 11 |
| EQ-17 | What is the Windows minimum target (Windows 10 22H2? Windows 11 only)? Does WebGPU/Mica/snap-layout work require newer builds? | User reach and UI features | Define supported OS matrix; test on VMs | 1/14 |

## Extensions

| ID | Question | Why it matters | How to resolve | Stage |
|---|---|---|---|---|
| EX-1 | Which extension manifest semantics do we target first: Chrome MV3 service workers, Firefox MV3 event pages, or both? | Determines API/lifecycle architecture | Written contract + ADR after Stage 9 spike | 9 |
| EX-2 | Do we support legacy MV2 extensions (and blocking `webRequest`)? If so, for which curated tier? | Many existing privacy extensions are MV2; security implications | Risk/benefit + demand analysis; likely optional legacy tier | 9/10 |
| EX-3 | Which JS engine/runtime hosts extension background code, and is it a separate process? | Security, isolation, RSS, build complexity | Compare `mozjs` (aligned with Servo), Boa, V8/deno_core, QuickJS; prototype in Stage 10 | 10 |
| EX-4 | How are isolated JS worlds implemented with Servo's SpiderMonkey bindings for content scripts (DOM sharing, no JS sharing, `MAIN`/`ISOLATED`)? | Fundamental to real content scripts and security | Spike/upstream work with Servo; the `mozjs` fork work by Galileo is a clue but source not reusable | 9/10 |
| EX-5 | How is extension distribution handled legally and technically: curated compatible catalog, self-hosted store, or Chrome Web Store access? | No promises possible otherwise; legal risk | Legal review + design in Stage 9/14; never claim Chrome Web Store one-click until real | 9/14 |
| EX-6 | What is the extension review/signing process (automated scans, manual review, key custody, publisher identity)? | Malicious extensions are a top threat | Security design + policy; adopt least-privilege package format | 9 |
| EX-7 | How do built-in adblock/privacy rules and extension DNR rules interact in precedence and UI? | Conflicting blocks/allowlists; user trust | Document precedence model; debug view; tests | 7/9 |
| EX-8 | Which real-extension corpus and pass thresholds define "extension compatible"? | Avoid overclaiming | Select categories/vendors, run contract tests, publish matrix | 10 |
| EX-9 | How do extensions map onto Spaces and multiple windows (Chrome windowId/tabId semantics)? | API correctness and UI | Design mapping layer; tests | 10 |

## Privacy and security

| ID | Question | Why it matters | How to resolve | Stage |
|---|---|---|---|---|
| PS-1 | What is our Safe Browsing / phishing & malware strategy at launch: local-only lists, opt-in remote service, or partner? | User safety vs privacy vs resources; Ungoogled's removal is a warning | Threat model + provider/legal evaluation; ship local-only with clear reduced-protection label if remote unavailable | 7/13 |
| PS-2 | Which default filter lists do we ship, and are their licenses compatible and reputable? | Blocking quality, attribution, legal | License audit; curated defaults with update mechanism | 7 |
| PS-3 | Which fingerprinting surfaces can Servo normalize/farble, and what breakage results? | Privacy claim needs real implementation | Survey Servo API hooks; stage Standard-mode features with tests | 7 |
| PS-4 | Will third-party cookie blocking + partitioning break the target audience's top sites? What Storage Access API prompts are needed? | Login/embedded content breakage | Real-site matrix; implement Storage Access API UX | 6/7 |
| PS-5 | What is the password-manager scope at alpha (full vault, save/autofill only, or none with clear disclosure)? | Credential security and expectations | Security design + UX; never ship half-secure password storage | 11 |
| PS-6 | What passkey/WebAuthn support does Servo provide, and how do we integrate Windows Hello/security keys? | Modern login expectation | Engine capability investigation + platform API planning | 1/11 |
| PS-7 | Who holds update-signing and package-signing keys, and what is the compromise/rotation plan? | Supply-chain security and project sustainability | Governance decision + HSM/offline key procedures | 14 |
| PS-8 | Do we ever offer optional sync? If yes, what data, E2EE design, server hosting, audit, and recovery? | Major trust/liability; Arc/Dia & Light lessons | Defer until core stable; separate design doc + audit before any launch | 14+ |
| PS-9 | What telemetry-free crash reporting (if any) will exist, and how is opt-in payload preview handled? | Debugging quality vs privacy promise | Design opt-in local-first crash pipeline later | 13/14 |
| PS-10 | What is the security disclosure policy, response SLA, and advisories process? | Required for public releases | Publish policy and security contact before alpha | 13/14 |

## Product, UX, and design

| ID | Question | Why it matters | How to resolve | Stage |
|---|---|---|---|---|
| UX-1 | Is "Tessera" legally usable as a product name and domain? | Branding before public launch; avoid wasted work | Trademark/domain search by qualified counsel | before public alpha |
| UX-2 | Which license should original Tessera code use (MPL-2.0 like Servo, or dual MIT/Apache)? Dependencies/licenses compatibility? | Community, contribution, legal | License review; default MPL-2.0 is natural with Servo; decide via ADR | before public code |
| UX-3 | How closely should the shell follow Arc/Dia/Zen patterns before it becomes derivative? | Originality/trademark/trade dress | Brand/design review; our own tokens/layout; avoid copying assets/copy | ongoing |
| UX-4 | Should the command bar exist in the first alpha? What commands and default keybindings? | Power-user value vs scope | Implement command registry from Stage 3; ship command bar when coverage is good | 12 |
| UX-5 | How should Spaces map to windows, sessions, and pinned/essential tabs? | Core information architecture | UX design + tests in Stage 3/5 | 3/5 |
| UX-6 | What new-tab content is on by default without network requests (no weather/news feeds)? | Privacy/defaults vs usefulness | Default to local-only (shortcuts, spaces, status); optional user-configured feeds later | 2/12 |
| UX-7 | Should custom CSS mods exist, and what is the safe subset/API? | Customization differentiator vs safety | Stage 12 design + parser tests; default off | 12 |
| UX-8 | Which accessibility conformance target (WCAG 2.2 AA?) and assistive tech matrix (Narrator, NVDA, high contrast)? | Real usability for disabled users | Define target; include in acceptance tests | 11/13 |
| UX-9 | What is the minimum supported window size and default layout for small screens? | Laptop usability | Test 1366x768/1280x720 and 200% scaling | 2/12 |

## Process, sustainability, and business

| ID | Question | Why it matters | How to resolve | Stage |
|---|---|---|---|---|
| ORG-1 | Who owns the project, how are decisions made, and what is the contribution/governance model? | Long-term trust and contributor growth | Publish governance early (after license/name decisions) | before public alpha |
| ORG-2 | How is development funded (donations, grants, sponsorship, services) without ad/telemetry compromises? | Browsers are expensive to maintain securely | Transparent funding plan; no acceptable-ads/telemetry fallback | ongoing |
| ORG-3 | What are the staffing needs for engine integration, extension runtime, security, and release engineering? | Roadmap has no dates because staffing is unknown | Capacity plan before scheduling any public dates | before Stage 14 |
| ORG-4 | Which target-site list and pass thresholds define alpha/beta? | "Usable" must be measurable | Product/engineering agreement in Stage 1, review each milestone | 1/13 |
| ORG-5 | What is the release cadence and engine-upgrade policy on stable vs preview? | Security updates and user stability | Define after first working engine integration | 14 |

## Resolved during research (for the record)

- **Engine:** Servo (ADR-0001).
- **UI toolkit for the shell:** eframe/egui 0.38.1, winit + glow for Phase 2, behind a toolkit-encapsulated UI layer; validated as the servoshell-proven stack (see `Rust stack` (removed 2026-12-21; see git history)).
- **WebView2/Chromium foundation:** rejected.
- **Galileo as proof of Chrome extension compatibility:** rejected; bounded catalog only.
- **Light Browser benchmarks as independent evidence:** rejected; vendor claims only.
- **Windows sandbox availability with Servo today:** no; do not claim.
- **qutebrowser research purpose:** memory behaviour / very low RAM usage; not UI/keyboard inspiration (corrected 2026-12-17).

Add new questions as they arise; close them here with a link to the ADR or evidence when resolved.
