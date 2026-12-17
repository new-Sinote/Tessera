# Privacy and Security Research

**Status:** Research complete for the knowledge-base phase
**Last updated:** 2026-12-17
**Scope:** Privacy-by-default techniques worth borrowing, security boundaries a Windows browser must provide, and the limits of tracker blocking.

## Evidence standard

**Confirmed** = official documentation, source, license, or public artifact. **Vendor claim** = self-reported, not audited here. **Recommendation** = proposed design choice. **Open question** = unresolved.

---

## 1. Threat model

Different adversaries need different controls:

- **Trackers/advertisers** linking activity across sites, and **fingerprinters** identifying a browser from API and hardware signals.
- **Network attackers** on untrusted Wi-Fi or upstream paths.
- **Malicious sites** exploiting the engine, and **malicious extensions** with broad host permissions.
- **Local attackers** reading profile data, and **a compromised update channel** shipping malicious code.

Tracker blocking does nothing against a renderer escape; a sandbox does nothing against cross-site cookies. Each feature should name the adversary it addresses.

---

## 2. Ungoogled Chromium: removing service dependencies

Ungoogled Chromium's objectives, in priority order: Chromium without Google web-service dependency; stay close to default Chromium; add mostly opt-in privacy/control/transparency tweaks. **Confirmed** ([README](https://github.com/ungoogled-software/ungoogled-chromium)).

Reusable techniques:

- remove background requests to web services at build and run time;
- remove Google-service-specific code;
- replace pre-made binaries with user-provided alternatives;
- disable Google-domain functionality (Host Detector, URL Tracker, Cloud Messaging, Hotwording);
- **domain substitution**: replace Google domains in source with non-existent `qjz9zk` domains, then block requests to them as a fail-safe;
- **binary pruning**: strip binaries from the source tree;
- disable URL auto-formatting, intranet redirect detection, and similar convenience features that leak requests or obscure URLs.

**Confirmed** ([README](https://github.com/ungoogled-software/ungoogled-chromium), [design docs](https://github.com/ungoogled-software/ungoogled-chromium/blob/master/docs/design.md)).

Two tradeoffs: it disables **Safe Browsing**, removing phishing/malware warnings, and contributor binaries are **not necessarily reproducible**. **Confirmed**. A new browser should not copy the second property; signed reproducible builds are table stakes. License: BSD-3-Clause. **Confirmed**.

---

## 3. Brave Shields and adblock-rust

`adblock-rust` powers Brave's adblocker and is a standalone library. Capabilities:

- network blocking and cosmetic filtering;
- resource replacements;
- hosts-file syntax and uBlock Origin syntax extensions;
- Apple content-blocking conversion;
- native or WebAssembly compilation;
- Rust, JavaScript, and community Python bindings.

**Confirmed** ([README](https://github.com/brave/adblock-rust), [docs.rs](https://docs.rs/adblock/latest/adblock/)).

The crate is **MPL-2.0**. Features: `css-validation` rejects invalid cosmetic CSS; `content-blocking` converts ABP rules to Apple format; `embedded-domain-resolver` can be disabled to use the browser's resolver; `resource-assembler` parses uBlock Origin resources; `single-thread` improves speed/memory but removes `Send + Sync`. **Confirmed**. "High performance" is the project's own claim; no independent benchmark was reviewed.

Brave's Shields add fingerprinting protection via blocking/modifying APIs so instances look similar, and **randomizing** values ("farbling") so they look different per session and site. Farbled values derive from a per-session, per-eTLD+1 seed; third-party frames share the top-level seed. Protections apply in both contexts. **Confirmed** ([Brave wiki](https://github.com/brave/brave-browser/wiki/Fingerprinting-Protections/), [defenses 2.0](https://brave.com/privacy-updates/4-fingerprinting-defenses-2.0/)).

Brave sunset its separate "Strict" fingerprinting mode in 2024, citing site breakage, usage under 0.5%, and the risk that a small cohort stands out. It kept Standard mode. **Confirmed** ([Brave update](https://brave.com/privacy-updates/28-sunsetting-strict-fingerprinting-mode/)).

**Recommendation:** use `adblock-rust` as a filter engine, not a security boundary. Lists need curation and updates, cosmetic rules break sites, and ad blocking does not stop exploitation, phishing, or malicious downloads.

---

## 4. Helium: privacy-by-default packaging

Helium is Chromium-based and originally branched from Ungoogled Chromium. Its repository says its stack is open source; builds exist for macOS, Linux, and Windows; automatic updates work on macOS and Windows; it is in beta. **Confirmed** ([README](https://github.com/imputnet/helium)).

Helium claims it blocks ads, trackers, cookie banners, and third-party cookies by default; "tampers with fingerprinting"; collects no data; and makes **no background requests without consent**. **Vendor claim** ([helium.computer](https://helium.computer/)). These are marketing statements, not an audit. Verified architecture: Chromium-based, a Helium-specific uBlock Origin fork with CNAME uncloaking, self-hostable services for extension proxying, bangs, filter lists, updates, and crash reports, and GPL-3.0 for Helium-specific code. **Confirmed** (README).

**Recommendation:** borrow Helium's defaults (third-party cookie blocking, no telemetry, consent before background requests) and self-hostable services. It is not an engine-security reference; it inherits Chromium's sandbox.

---

## 5. Fingerprinting resistance

Three strategies: **uniformity** (block/spoof APIs so users look alike — strong against naive fingerprinters but breaks sites); **randomization** (different per site/session, as in Brave's farbling — effective against large-scale trackers); and **isolation** (reduce API surface and partition state). **Confirmed** by Brave's documentation.

Brave says its default protections target web-scale trackers, not targeted attacks, and that users needing the latter may be better served by Tor Browser. **Confirmed** ([defenses 2.0](https://brave.com/privacy-updates/4-fingerprinting-defenses-2.0/)).

**Recommendation:** ship a documented, testable policy with off/standard/strict levels, default to standard, and publish the exact APIs modified. Never claim "undetectable." Test public suites and record breakage.

---

## 6. Third-party cookies and storage partitioning

Two related controls: **block third-party cookies** (deny cookie access in third-party contexts) and **partition storage** (allow third-party storage but key it by top-level site, giving each embed a separate bucket per site).

Chrome documents storage partitioning as part of Privacy Sandbox. **Confirmed** ([Chrome storage partitioning](https://developer.chrome.com/docs/privacy-sandbox/storage-partitioning)).

Firefox's State Partitioning is the best-documented implementation. Network partitioning has been default since Firefox 85; dynamic state partitioning since Firefox 103. Partitioned APIs include localStorage, sessionStorage, Cache, IndexedDB, BroadcastChannel, Shared Workers, and Service Workers. Network caches, DNS, connection pooling, HSTS, TLS session state, and bfcache are permanently partitioned. The Storage Access API allows embedded sites to request unpartitioned access, with heuristics for federated login and user interaction. **Confirmed** ([MDN](https://developer.mozilla.org/en-US/docs/Web/Privacy/Guides/State_Partitioning)).

**Recommendation:** implement both. Block third-party cookies by default where compatibility allows, and partition client-side state by top-level site. Provide a Storage Access API path for legitimate embeds. Expect breakage in embedded checkout, SSO, and comment widgets; build per-site exceptions and telemetry-free breakage reporting.

---

## 7. HTTPS-first

Chrome's "Always use secure connections" upgrades navigations to HTTPS and warns before loading a site that does not support it. Modes: warn on insecure public sites only, or warn on any insecure site. **Confirmed** ([Chrome Help](https://support.google.com/chrome/answer/10468685)).

Google says the public-sites variant becomes default with Chrome 154 in October 2026, after Enhanced Safe Browsing users in Chrome 147 (April 2026). It also describes preventing HTTPS-to-HTTP downgrades on sites usually accessed over HTTPS since Chrome 133. **Confirmed** ([Google Security Blog](https://blog.google/security/https-by-defau/)).

**Recommendation:** default to HTTPS-first for public sites, keep a local-network exception for private hostnames, use HSTS where available, and never silently downgrade. Show a clear interstitial with a per-site bypass.

---

## 8. Private browsing isolation

Private browsing must be a separate storage and lifetime boundary, not just "don't write history":

- separate cookie jar, cache, localStorage, IndexedDB, and service workers;
- no history, form, or download persistence;
- extensions off by default; no session restore of private windows;
- clearing on last private window close, including in-memory state where feasible.

**Recommendation** (standard model). A private window does **not** hide the user's IP from sites or the network and does not defeat fingerprinting. Say so in the UI. Any Tor-like mode must be separate, clearly labeled, and leak-tested.

---

## 9. Permissions

Permissions should be per-origin, per-capability, and revocable. High-risk: camera, microphone, geolocation, notifications, clipboard read, screen capture, USB/Bluetooth/serial, MIDI, and persistent storage. Chrome exposes these as site settings and prompts. **Confirmed** ([Chrome Help](https://support.google.com/chrome/answer/114662)).

**Recommendation:** default-deny, prompt on first use, require a user gesture, show the requesting origin, and make revocation easy. Do not persist grants for capabilities unused recently. Treat notifications as high-risk: they are a common spam and phishing vector.

---

## 10. Site isolation and sandboxing on Windows

Chromium's Windows sandbox uses a restricted token, a job object, an alternate desktop, and integrity levels. Renderers typically run at **Untrusted** integrity, with ACG (arbitrary code guard), LPAC (Less Privileged AppContainer), and a policy blocking unsupported Win32k calls. It is a security boundary, not a performance feature. **Confirmed** ([Chromium sandbox design](https://chromium.googlesource.com/chromium/src/+/main/docs/design/sandbox.md)).

Servo's reality must not be overstated. The Servo Book describes an intended trusted embedder plus less-trusted content processes using OS sandboxing. **Confirmed** ([Servo architecture](https://book.servo.org/design-documentation/architecture.html)). But Servo's 2024 post says multiprocess and sandboxing are implemented only to some extent, only on Linux and macOS, and are **not enabled by default**; it asks for help extending the sandbox to Windows via Named Pipes and AppContainer. **Confirmed** ([Servo blog](https://servo.org/blog/2024/09/11/building-browser/)).

The source is unambiguous: `content_process_sandbox_profile()` exits on Windows with "Sandboxed multiprocess is not supported on this platform"; `create_sandbox()` panics with "Sandboxing is not supported on Windows, iOS, ARM, RISC-V targets and android." **Confirmed** ([sandboxing.rs](https://doc.servo.org/src/servo_constellation/sandboxing.rs.html), [servo.rs](https://doc.servo.org/src/servo/servo.rs.html)).

**Recommendation:** a Windows Servo browser cannot claim Chromium-grade isolation today. Treat the engine as a single trust domain, minimize privileged APIs exposed to content, and document the gap. Do not market it as "sandboxed."

---

## 11. Safe Browsing: a real tradeoff

Chrome offers three levels:

- **Enhanced** — sends the URL, a page-content sample, extension activity, and system information to Google Safe Browsing, including in-depth scans of suspicious downloads.
- **Standard** (default) — checks obfuscated URL portions through privacy servers; sends full URLs and page content only when a site behaves suspiciously.
- **No protection** — no warnings.

**Confirmed** ([Chrome Help](https://support.google.com/chrome/answer/9890866)).

Ungoogled Chromium disables Safe Browsing entirely to remove Google service dependency. **Confirmed**. That is coherent for that project, but leaves users without phishing/malware warnings unless something replaces it.

**Recommendation:** choose explicitly among (a) a vendor API with disclosure, (b) a local/offline list with updates, or (c) no protection with an honest warning. Do not silently ship (c) while implying safety. If remote lookup is used, minimize data and disclose it.

---

## 12. Secure updates

Chrome auto-updates in the background and applies the update on relaunch; it saves open tabs and windows, while Incognito windows do not reopen. **Confirmed** ([Chrome Help](https://support.google.com/chrome/answer/95414)).

A credible system needs TLS-authenticated metadata, signed binaries (Authenticode on Windows), a monotonic version/rollback check, staged rollout with a kill switch, a security-response process and CVE tracking, reproducible builds where possible, and an end-of-life policy. **Recommendation.**

An unsigned or unupdatable browser is not a credible security product, regardless of privacy features. Update checks are a legitimate network request and must be disclosed as an exception to "no background requests."

---

## 13. Extensions

Chrome's model is permission-based. Manifest keys include `permissions`, `optional_permissions`, `host_permissions`, `optional_host_permissions`, and `content_scripts.matches`; host-permission changes can trigger warnings, and some permissions disable an extension until accepted. **Confirmed** ([Declare permissions](https://developer.chrome.com/docs/extensions/develop/concepts/declare-permissions)).

Chrome's guidance applies directly: request minimal permissions; prefer `activeTab`; use optional permissions; keep content scripts minimal because they run in the page renderer; keep sensitive work in the service worker; validate message senders; set an explicit CSP; minimize `web_accessible_resources` and `externally_connectable`. **Confirmed** ([Stay secure](https://developer.chrome.com/docs/extensions/develop/security-privacy/stay-secure), [Protect privacy](https://developer.chrome.com/docs/extensions/develop/security-privacy/user-privacy)).

**Recommendation:** if extensions are supported, use install-time and runtime consent, per-site host grants, and a signing/review policy. Sideloading is developer mode; permission-adding updates must re-prompt. An extension with `<all_urls>` is inside the trust boundary for page data.

---

## 14. Passwords and passkeys

Chrome's password manager saves to a Google Account or locally, offers on-device encryption, can use Windows Hello for biometric autofill, and checks saved passwords against breach data. **Confirmed** ([Chrome Help](https://support.google.com/chrome/answer/95606)).

**Recommendation:** do not invent password cryptography. Store secrets with OS protection (DPAPI or a Windows credential vault), encrypt at rest with a login-protected key, require re-authentication for reveal/copy, and integrate passkeys through platform WebAuthn authenticators. Breach checking must be opt-in and must not upload plaintext; use k-anonymity-style prefix queries if remote.

---

## 15. Tracker blocking is not security

Ad/tracker blocking reduces data collection and page weight. It does not patch engine vulnerabilities, stop malicious downloads, prevent phishing, block a compromised first-party site, replace site isolation, or protect credentials from a malicious extension. **Confirmed** by the scope of `adblock-rust` and Safe Browsing's separate role.

**Recommendation:** present blocking and security as separate features with separate settings. A green shield must not imply the browser is secure.

---

## 16. Telemetry-free defaults

"Telemetry-free" should mean no analytics, crash upload, usage ping, experiment enrollment, or background request not required for an explicitly requested function, by default. Helium claims this; Ungoogled Chromium removes service dependencies. **Vendor claim / confirmed.**

**Recommendation:** default to no telemetry; make crash reports opt-in with a payload preview; disclose update and filter-list fetches as the only default background requests; list every contactable endpoint in one settings page.

---

## 17. Recommendations

1. **Write the threat model into the product.** Each feature names its adversary.
2. **Partition state and block third-party cookies by default**, with a Storage Access API escape hatch.
3. **Default to HTTPS-first** with a local-network exception and no silent downgrade.
4. **Use default-deny permissions with per-site grants.** Treat notifications, camera, microphone, and screen capture as high-risk.
5. **Do not claim sandboxing on Windows for Servo until it exists.** Document the single-trust-domain reality.
6. **Choose a Safe Browsing strategy explicitly** and disclose what leaves the machine.
7. **Ship signed, auto-updating builds with rollback protection** before calling the browser secure.
8. **Use `adblock-rust` as a filter engine, not a security boundary.** Curate lists and measure breakage.
9. **Use OS credential storage and platform WebAuthn.** Do not roll custom crypto.
10. **Make telemetry opt-in, publish the endpoint list, and publish a security-response policy** with a disclosure address and update cadence.

---

## 18. Open questions

- Which Windows sandbox primitive is realistic first for Servo: AppContainer, restricted token + job object, or a separate low-integrity process?
- How much breakage does default third-party cookie blocking cause in the target audience's top sites?
- Should Safe Browsing be local-only at launch, or is a disclosed remote lookup acceptable?
- How will extension signing and review work if the browser is open source and self-hostable?
- What is the minimum viable update infrastructure for a small team, and who holds the signing keys?

---

## Sources

All URLs accessed 2026-12-17.

| Source | URL | Date | Supports |
|---|---|---|---|
| Ungoogled Chromium README | https://github.com/ungoogled-software/ungoogled-chromium | n.d. | Objectives; domain substitution; binary pruning; Safe Browsing disabled; BSD-3-Clause |
| Ungoogled design docs | https://github.com/ungoogled-software/ungoogled-chromium/blob/master/docs/design.md | n.d. | Patch/configuration approach |
| adblock-rust README | https://github.com/brave/adblock-rust | n.d. | Filter features; bindings; MPL-2.0; feature flags |
| Brave fingerprinting wiki | https://github.com/brave/brave-browser/wiki/Fingerprinting-Protections/ | 2026-01-07 | Blocking/randomization; per-session seed |
| Brave defenses 2.0 | https://brave.com/privacy-updates/4-fingerprinting-defenses-2.0/ | 2020-05-18 | Farbling levels; targeted-attacker limits |
| Brave strict-mode sunset | https://brave.com/privacy-updates/28-sunsetting-strict-fingerprinting-mode/ | 2024-01-18 | Strict mode removal; breakage rationale |
| Helium site | https://helium.computer/ | n.d. | Privacy-by-default claims; no background requests without consent |
| Helium README | https://github.com/imputnet/helium | n.d. | Chromium base; ungoogled origin; GPL-3.0; services; beta |
| Chrome storage partitioning | https://developer.chrome.com/docs/privacy-sandbox/storage-partitioning | n.d. | Partitioned storage |
| MDN — State Partitioning | https://developer.mozilla.org/en-US/docs/Web/Privacy/Guides/State_Partitioning | 2026-06-15 | Firefox partitioning since 85/103; APIs; Storage Access API |
| Chrome Help — safety | https://support.google.com/chrome/answer/10468685 | n.d. | HTTPS-First modes |
| Google Security Blog — HTTPS | https://blog.google/security/https-by-defau/ | 2025-10-28 | Chrome 154 default; Chrome 147 rollout |
| Chrome Help — site settings | https://support.google.com/chrome/answer/114662 | n.d. | Per-site permissions |
| Chromium sandbox design | https://chromium.googlesource.com/chromium/src/+/main/docs/design/sandbox.md | n.d. | Token; job; desktop; integrity; ACG/LPAC |
| Servo architecture | https://book.servo.org/design-documentation/architecture.html | n.d. | Intended multiprocess/sandbox |
| Servo blog — building a browser | https://servo.org/blog/2024/09/11/building-browser/ | 2024-09-11 | Linux/macOS only; not default; Windows gap |
| Servo sandboxing source | https://doc.servo.org/src/servo_constellation/sandboxing.rs.html | n.d. | Windows unsupported |
| Servo entry-point source | https://doc.servo.org/src/servo/servo.rs.html | n.d. | `create_sandbox()` panics on Windows |
| Chrome Help — Safe Browsing | https://support.google.com/chrome/answer/9890866 | n.d. | Enhanced/Standard/None; data sent |
| Chrome Help — update | https://support.google.com/chrome/answer/95414 | n.d. | Auto-update; relaunch; tab restore |
| Chrome — declare permissions | https://developer.chrome.com/docs/extensions/develop/concepts/declare-permissions | 2024-02-05 | Permission keys; warnings |
| Chrome — stay secure | https://developer.chrome.com/docs/extensions/develop/security-privacy/stay-secure | 2018-03-06 | Minimal permissions; content-script risk; CSP |
| Chrome — protect privacy | https://developer.chrome.com/docs/extensions/develop/security-privacy/user-privacy | 2018-03-18 | activeTab; optional permissions; minimization |
| Chrome Help — passwords | https://support.google.com/chrome/answer/95606 | n.d. | Storage; encryption; Windows Hello; breach check |
