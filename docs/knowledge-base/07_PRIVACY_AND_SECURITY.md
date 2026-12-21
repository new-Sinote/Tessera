# 07 - Privacy and Security

**Status:** Architecture and default policy. Nothing here is implemented in the Phase 2 shell beyond settings UI placeholders; claims about protection are targets, not shipped facts.
**Evidence basis:** [PRIVACY_SECURITY_RESEARCH.md](research/PRIVACY_SECURITY_RESEARCH.md) (full evidence table), [SERVO_RESEARCH.md](research/SERVO_RESEARCH.md), [BRAVE_RESEARCH.md](research/BRAVE_RESEARCH.md), [HELIUM_RESEARCH.md](research/HELIUM_RESEARCH.md), [UNGOOGLED_CHROMIUM_RESEARCH.md](research/UNGOOGLED_CHROMIUM_RESEARCH.md), [FIREFOX_RESEARCH.md](research/FIREFOX_RESEARCH.md).

## Privacy promise

- **No telemetry by default**: no analytics, usage pings, experiments, ad IDs, or background requests that are not required for an explicitly requested or clearly disclosed function. **[Policy]**
- **Privacy on by default**: tracker/ad blocking, third-party cookie blocking, HTTPS-first, fingerprinting resistance, default-deny permissions. **[Policy]**
- **No dark patterns, no paid "acceptable ads" exceptions, no account requirement** to use the browser. **[Policy]**
- **Honest security language**: tracker blocking is not security; we will not call the browser "sandboxed" or "unhackable" unless the controls exist. **[Policy, grounded in research]**

## Threat model

| Adversary | What they do | Primary controls |
|---|---|---|
| Trackers / advertisers | Link activity across sites, fingerprint the browser | Content blocking (adblock-rust), third-party cookie/storage partitioning, fingerprint normalization, referrer trimming, parameter stripping (later) |
| Fingerprinters | Identify users via APIs, fonts, canvas, audio, hardware hints | Standard-mode farbling/randomization per session/eTLD+1, API reduction; no "strict mode" that creates a rare fingerprint **[Evidence: Brave research]** |
| Network attackers | Intercept/modify traffic on untrusted networks | HTTPS-first with no silent downgrade, HSTS, certificate errors are fatal, secure service endpoints |
| Malicious web content | Exploit the engine/GPU/OS | Keep Servo current, minimize attack surface, Windows sandbox/hardening (future), crash containment, Safe Browsing strategy |
| Malicious or compromised extensions | Abuse host permissions to read/alter data | Least-privilege manifest, explicit permission prompts, isolated worlds, broker enforcement, review/signing, per-extension disable/removal |
| Local attacker / other users | Read profile, cookies, passwords | OS-backed secret storage, per-user data directory ACLs, optional profile encryption, re-auth for reveal/copy |
| Compromised update channel | Push malicious binary | Signed releases, TLS + signature verification, rollback protection, reproducible builds (goal), separate update signing key |

**[Confirmed adversary categories and controls per Privacy research]**

## Default policy matrix

| Area | Default | User control | Evidence / caution |
|---|---|---|---|
| Tracker/ad blocking | On ("Balanced/Standard") using curated lists + adblock-rust | Per-site on/off, list selection, custom rules | adblock-rust is a filter engine, not a security boundary **[Confirmed]** |
| Third-party cookies | Blocked | Per-site storage access, Storage Access API prompts | Firefox State Partitioning model; test top-site breakage **[Confirmed per research]** |
| Total/state partitioning | On: storage keyed by top-level site (+ frame origin), network partitioning | Diagnostics page | Chrome/Firefox ship partitioning; cross-site login buttons need Storage Access API **[Confirmed]** |
| HTTPS-first | On: try HTTPS, fall back only on explicit user action/known-local exception, never silently downgrade | Per-site exception | Chrome moved HTTPS-First default in recent versions; follow HTTPS-first design **[Confirmed per research]** |
| Permissions (camera, mic, location, notifications, geolocation, clipboard, MIDI, USB/Bluetooth/serial) | Default-deny; ask on first use; clear origin display; temporary allow option | Per-site allow/block, auto-reset | Default-deny permission model **[Recommendation]** |
| Fingerprinting resistance | Standard mode: normalize/block high-entropy APIs and randomize (`farbling`) with per-session, per-eTLD+1 seed | On/off per site; no narrow "strict" cohort by default | Brave sunset separate Strict mode due to breakage and tiny cohort **[Confirmed]** |
| Referrer / URL params | Trim cross-origin referrers to origin by default; optional query-param stripping list | Per-site | Privacy research recommendation; test breakage |
| Safe Browsing | Local-only at first; remote lookup only if user opts in and data sent is disclosed | Off / Standard / Enhanced-style options | Ungoogled removes it (risk); Chrome offers Enhanced/Standard/None (data tradeoff) **[Confirmed]** |
| Telemetry / crash reports | Off; crash reports opt-in with payload preview | Explicit opt-in | Helium/Ungoogled principles **[Vendor claims/confirmed]** |
| Do Not Track | Not relied upon; do not send as a privacy promise | n/a | DNT is widely ignored; we protect at the browser level instead **[Interpretation]** |
| Search | User-chosen on first run; no forced Google dependency | Configurable engines + custom | Ungoogled/Helium patterns |
| Extensions | None installed; only user-installed after explicit permission review | Per-extension permissions, disable/remove | Extension research; least privilege |
| Updates | Automatic security updates for the browser and filter lists (disclosed endpoints), never silent feature changes | Channel, timing, manual check | Signed updates required **[Recommendation]** |
| Telemetry-free defaults | Enforced | n/a | Policy |

## Content blocking (adblock-rust)

- Use **`adblock` 0.13.7** (Brave's `adblock-rust`, MPL-2.0) as the native Rust filter engine. Verified capabilities: network blocking, cosmetic filtering, resource replacements, hosts syntax, uBO syntax extensions, optional WebAssembly/native builds, content-blocking conversion. **[Confirmed]** ([adblock-rust](https://github.com/brave/adblock-rust); `cargo info adblock`, 2026-12-17)
- Because our core is Rust, we integrate it directly rather than through FFI like Brave. Feature flags: `css-validation` for cosmetic CSS safety; `embedded-domain-resolver` can be disabled to use our resolver; `single-thread` trades `Send + Sync` for speed - decide based on our worker model. **[Confirmed features; recommendation]**
- **Request hooks:** Servo's network layer must expose request/response metadata (URL, origin, frame URL, type, third-party) early enough to block before send. Whether and how Servo exposes this is unverified and a Stage 6 spike. If missing, contribute a hook upstream. **[Open question]**
- **Cosmetic filtering:** inject/remove elements via Servo's style/DOM mechanisms, with `css-validation`; never execute arbitrary untrusted JS from filter lists. **[Recommendation]**
- **Filter lists:** ship with a curated default set (e.g., EasyList/EasyPrivacy/uBO-compatible lists) with licenses/attribution; delta updates over HTTPS with signature/checksum verification; allow user lists and custom rules. Exact default list set requires legal/license review. **[Recommendation/Open question]**
- **Per-site Shields-style panel:** blocked counts by category, toggle for the site, script blocking (later), cookie controls, fingerprinting status, easy exception. **[Recommendation from Brave research]**
- **No acceptable-ads program / partner exceptions** and no default weak "Light" mode (Vivaldi criticism). **[Recommendation]**
- **Not security:** present tracker blocking and malware/phishing protection as separate features; a green shield does not mean safe. **[Confirmed principle]**

## Fingerprinting resistance

Brave's approach: block/modify APIs to make instances similar, plus **randomize ("farbling")** values so instances look different, seeded per session and per eTLD+1, with third-party frames sharing the top-level seed for consistency. **[Confirmed]** ([Brave fingerprinting wiki](https://github.com/brave/brave-browser/wiki/Fingerprinting-Protections/), [Defenses 2.0](https://brave.com/privacy-updates/4-fingerprinting-defenses-2.0/), accessed 2026-12-17)

- We adopt a **single Standard mode by default** with per-session/per-eTLD+1 randomization and optional per-site toggles. Do not ship a separate "strict" mode that shrinks the anonymity set; Brave sunset its strict mode in 2024 for breakage and <0.5% usage reasons. **[Confirmed]** ([Brave strict sunset](https://brave.com/privacy-updates/28-sunsetting-strict-fingerprinting-mode/))
- Start with the highest-signal surfaces: canvas readback, audio context, WebGL parameters/vendor strings, `navigator.hardwareConcurrency`/`deviceMemory`, screen metrics, timezone/locale handling (don't lie about locale), fonts. This requires engine hooks in Servo; phase with tests that sites still work. **[Recommendation/open]**
- **Never lie about security indicators** (TLS, origin, permissions) during normalization. **[Principle]**

## Cookies, storage partitioning, and private windows

- **Third-party cookie blocking by default**, with Storage Access API prompts for legitimate embedded login/comment widgets. Firefox's State Partitioning documents the model (network partitioning since Firefox 85, state partitioning since 103, Storage Access API). **[Confirmed per research]** ([MDN State Partitioning](https://developer.mozilla.org/en-US/docs/Web/Privacy/Guides/State_Partitioning))
- **Partition storage/cache by top-level site** so embedded frames cannot join data across first parties.
- **Private/Incognito windows:** separate ephemeral profile, no persistence after close, no extension access by default (opt-in per extension), isolated cache/cookies, clear download list on close (files remain), warn about download/handoff. **[Recommendation]**
- Clear browsing data UI with granular categories and time ranges. **[Requirement]**

## HTTPS-first

- Attempt HTTPS for all navigations; fall back to HTTP only with an explicit user decision for that site (or known local/intranet exception); never silently downgrade after an HTTPS failure if the user is on a hostile network. Show clear security state in the omnibox. **[Recommendation; Chrome HTTPS-First context in Privacy research]**
- Certificate errors: full-page interstitial, no bypass without explicit action, no "proceed" for HSTS sites. **[Requirement]**
- HSTS preload list, mixed-content blocking, secure upgrade of passive content. **[Requirement; engine support to verify]**
- Browser-owned services (updates, blocklists, optional sync) are HTTPS-only with certificate and signature validation. **[Requirement]**

## Permissions

- Default-deny for camera, microphone, geolocation, notifications, clipboard read, screen capture, MIDI/SysEx, USB, Bluetooth, serial, HID, file-system access, motion sensors, and auto-play with sound (allow after gesture or per-site). **[Recommendation]**
- Prompts must include clear origin, requested resource, and a "Remember" option; indicator chips in the omnibox/sidebar when in use; instant revoke; global permission dashboard. **[Requirement]**
- Permission decisions stored per origin/profile, revoked when the site's origin changes; temporary grants auto-expire. **[Recommendation]**
- Extension permissions are separate from website permissions and shown during install/update. **[Requirement]**

## Sandbox and site isolation: tell the truth

- **Servo as of 2026-12-17 does not provide a working sandbox on Windows.** Research found that Servo's sandboxing support is optional and Linux/macOS-oriented, and source paths panic/are unsupported on Windows. Multiprocess mode is not a sandbox by itself. **[Confirmed per PRIVACY_SECURITY_RESEARCH.md]** ([Servo architecture docs](https://book.servo.org/design-documentation/architecture.html); [Servo sandboxing source](https://doc.servo.org/src/servo_constellation/sandboxing.rs.html))
- Therefore:
  - Do **not** market Tessera as "sandboxed" or compare its security architecture to Chrome's until a real Windows sandbox exists.
  - Run Servo in multiprocess mode when feasible for crash isolation, and treat all web content as potentially hostile. **[Recommendation]**
  - Add a dedicated **Windows sandbox workstream** in late stages: evaluate AppContainer / restricted token + job object / low-integrity process for content processes, plus GPU/utility process hardening, code integrity mitigations, and fuzzing. Which primitive is realistic is an [open question](16_OPEN_QUESTIONS.md). **[Recommendation]**
  - Publish a security whitepaper describing exactly what is and is not isolated. **[Requirement]**

## Safe Browsing / phishing and malware

- Ungoogled Chromium disables Safe Browsing, removing phishing/malware warnings. **[Confirmed]** We should not copy that mistake silently.
- Chrome's Enhanced/Standard/None modes trade privacy (URLs/download metadata sent to Google) against protection; disclose what leaves the machine. **[Confirmed per Privacy research]**
- **Plan:** ship local-only protections first (download extension/executable warnings, obfuscated URL display, password breach warnings via opt-in k-anonymity if implemented, blocklists of known-bad hosts if a reputable signed list is available), clearly labelled "reduced protection". Offer an opt-in remote reputation service (with exact payload preview) or a partner integration when resources allow. Never call local-only mode "full Safe Browsing". **[Recommendation/Open question]**

## Secure updates and supply chain

- **Signed releases:** Authenticode-sign executables/installers; sign update manifests/packages with a separate key; verify signature and hash before install; rollback/downgrade protection; never auto-update silently across a running session without prompt/restart. **[Recommendation from Rust stack / Privacy research]**
- **Reproducible builds goal** and public CI provenance (avoid ungoogled contributor-binary problem; no unsigned community binaries on our update channel). **[Recommendation]**
- **Dependency hygiene:** lockfile, `cargo audit`/`cargo deny`, SBOM, review high-risk crates (media codecs, parsers, networking). **[Recommendation]**
- **Coordinated disclosure:** security@ address, published policy, advisories, CVE handling. **[Requirement before public alpha]**

## Passwords, passkeys, and credentials

- Do not invent password cryptography. Use OS protection (Windows DPAPI/Credential Manager via `keyring`, optional profile encryption), re-check the user before reveal/copy/export, and encrypt backups. **[Recommendation from Privacy research]**
- Passwords manager UX: save prompts only on successful login, origin-bound autofill, no autofill into cross-origin iframes without user gesture, password generator, import/export CSV with warning. **[Requirement]**
- Passkeys/WebAuthn: integrate with platform authenticators (Windows Hello) and support roaming security keys; verify what Servo supports; this may require engine/WebAuthn work. **[Open question]**
- Breach checking must be opt-in, use k-anonymity prefix queries, never upload plaintext passwords. **[Recommendation]**
- No forced cloud sync; optional E2EE sync later, self-hostable, with published threat model and independent audit before claims. **[Recommendation]**

## Extensions and privacy

Extension permissions are a major attack surface. Security requirements are detailed in `Extension Compatibility` (removed 2026-12-21; see git history): least-privilege manifests, explicit permission review, no silent updates that widen permissions, isolated worlds, broker enforcement, strict CSP (no remote code), reviewed/signed catalog, and easy disable/remove. **[Recommendation]**

## Telemetry, diagnostics, and endpoint disclosure

- **Telemetry-free by default**: no analytics/usage pings/experiments. **Crash reports are opt-in** with a preview of the payload. **[Policy]**
- Default background network activity limited to: software update checks/downloads, filter-list updates, and (only if enabled) optional sync. Each must be user-visible, HTTPS-only, and listed in **Settings -> Privacy -> Network activity** with endpoints and purposes. **[Policy]**
- Logging: local rolling logs without full URLs or credentials by default; user can enable debug logging explicitly. **[Recommendation]**

## Phase 2 prototype status

The Phase 2 shell includes a **Privacy & security settings pane** with designed defaults (block trackers, HTTPS-first, block third-party cookies, telemetry off) and honest notes that protections are not implemented without Servo integration. It does not block any real request, store passwords, or connect to any service. Its only persistence is a local settings JSON file. **[Honest status]**
