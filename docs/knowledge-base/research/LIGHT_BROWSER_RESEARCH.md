# Light Browser - Competitive Research

**Accessed:** 2026-12-17
**Labels:** **[Verified]** = checked in official sources/metadata. **[Vendor claim]** = measured/reported by the project, not independently reproduced. **[Interpretation]** = our analysis.

## What it is

Light Browser is a minimal Windows browser distributed by `ddatunashvili/light_browser`. Its README describes it as a "minimal, fast Windows browser with a built-in ad blocker, end-to-end-encrypted sync, and one-click import from other browsers," built as a **~2 MB native C++ shell on Microsoft Edge WebView2** (the Chromium engine already present in Windows). **[Vendor claim]** ([README](https://github.com/ddatunashvili/light_browser))

For this project, Light Browser is **not** an architectural template: WebView2 is explicitly rejected as our foundation. It is included because it is a recent, concrete attempt to compete on memory and tab lifecycle, and because its public claims illustrate both the appeal and the pitfalls of minimizing RAM numbers.

## Project and licensing status

GitHub API, 2026-12-17:

- Default branch `master`; **8 stars, 0 forks**; created 2026-09-08; last push 2026-12-15.
- **No license detected** by the API.
- Only two files exist in the public repository: `README.md` and `logo.png`. The README says: "This repository hosts releases. The source is developed in a private repository." **[Verified]**
- Latest release `v1.31.1` (2026-12-15); rapid releases through December (`v1.31.0`, `v1.30.1`, `v1.30.0`, `v1.29.1`). **[Verified GitHub API]**

So the browser is **not open source/auditable**, despite being hosted on GitHub. Claims about internals cannot be checked from source and rely on the author's statements and the shipped binaries. **[Interpretation]**

## Stated features

From the README (all **[Vendor claim]**):

- Ad blocker with network-level host/URL rules and cosmetic filters, plus a live "N blocked" counter.
- Popup blocker, DevTools via `F12`/right-click Inspect, Google search from the address bar.
- **Tab sleeping**: "idle background tabs are suspended for near-zero CPU."
- Import of bookmarks, history, and saved logins from Chrome, Edge, Brave, Opera, Vivaldi, and Firefox.
- Accounts with end-to-end-encrypted sync of bookmarks and passwords (server stores ciphertext only).
- Bookmarks bar, autofill of saved logins.
- Auto-update that checks GitHub releases on startup, downloads the installer over TLS, verifies it against a published SHA-256 checksum, and refuses installation on mismatch.

## Reported performance

The [performance page](https://lightbrowser.net/performance/) reports measurements taken **29-30 November 2026** with Light Browser 1.18.0, Chrome 158, and Edge 158 on the same PC (i7-10700K, 32 GB RAM), fresh profiles, default settings. **Private working set** of the whole browser, median of three runs, ten named sites. **[Vendor claim; not independently reproduced]**

| Metric | Light 1.18.0 | Chrome 158 | Edge 158 |
|---|---:|---:|---:|
| Memory, 1 tab | 154 MB | 166 MB | 180 MB |
| Memory, 5 tabs | 403 MB | 669 MB | 590 MB |
| Memory, 10 tabs | 631 MB | 2,522 MB | 1,501 MB |
| Private bytes, 10 tabs | ~1.66 GB | ~3.07 GB | ~1.83 GB |
| Processes, 10 tabs | 22 | 60 | 27 |
| Idle CPU, 10 tabs | 0.64% | 4.73% | 5.60% |
| Cold start to window | 166 ms | not in the same row | not in the same row |

The same page notes places Light is **not** ahead (e.g., an empty tab at 109 MB vs Chrome's 103 MB) and explains its methodology. Even so, this is a single-machine, author-run benchmark with no published raw traces; it should be treated as marketing-grade evidence, not a neutral third-party result. **[Interpretation]** See [Performance research](PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md) for metric definitions and why these numbers cannot be compared to Servo's Speedometer memory numbers.

The author also documented a September 2026 experiment that used Chromium's `--enable-low-end-device-mode` to cut idle memory, then had to remove it the next day because heavy web apps (the post cites Figma) ran out of memory; renderer count caps were raised and memory cascades throttled. Reported idle memory moved from roughly 390 MB to 320 MB, and to about 75 MB when minimized. **[Vendor/author claim]** ([author post](https://datunashvili.com/blog/light-browser-low-end-mode-figma-oom))

**Lesson:** memory knobs that improve a benchmark can destroy real workloads. Tab lifecycle policy must be judged on task success, not MB alone. **[Interpretation]**

## Strengths

- Extreme distribution efficiency: tiny native shell reusing the OS-provided engine. **[Vendor claim]**
- Clear product focus on the memory pain of mainstream browsers, with public methodology notes. **[Verified page]**
- Tab sleeping implemented at the shell/WebView level and marketed in plain language. **[Vendor claim]**
- End-to-end-encrypted sync, browser import, and checksum-verified self-updates are strong "real browser" table stakes. **[Vendor claim]**
- Honest disclosures of where it loses. **[Verified page]**

## Weaknesses and risks

- **Foundation violates our core decision.** WebView2/Chromium cannot be the engine for a Servo browser. **[Project decision]**
- **Closed source, no detected license, two public files**; security and privacy claims cannot be audited. **[Verified metadata]**
- **WebView2 dependency**: behavior tied to the installed Edge WebView2 runtime and Microsoft's update cadence; limited rendering-engine control. **[Interpretation]**
- **Windows-only.** **[Verified from README positioning]**
- **Privacy tension**: built-in sync/accounts handling passwords, even E2EE, adds key-management and server-trust surface; the ad blocker's exact rule lists are not in the public tree. **[Interpretation]**
- **Tiny project / rapid churn** (multiple releases per week) raises sustainability and regression-risk questions. **[Interpretation]**

## Memory-management approach (as publicly described)

- Suspend idle background WebView2 tabs so they use near-zero CPU ("tab sleeping"). WebView2 exposes APIs such as `TrySuspendAsync` and `MemoryUsageTargetLevel` that a shell can use; Light does not publish which calls or heuristics it uses. **[Vendor claim; API context from Microsoft Learn]**
- Reuses one engine installation instead of bundling a browser, reducing install size and private working-set duplication. **[Interpretation]**
- Experimented with low-end-device mode and reverted it after app breakage. **[Vendor/author claim]**

## What our project can learn

1. **Tab sleeping is a first-class product feature users understand.** Name it, show it in the UI, and make it configurable. **[Recommendation]**
2. **Publish methodology and admit losses.** It builds more trust than a single headline MB number. **[Recommendation]**
3. **Never optimize memory by crippling apps.** Protect audio/video, calls, uploads/downloads, unsaved forms, auth flows, and complex web apps from aggressive suspension. **[Project requirement; supported by the Figma OOM anecdote]**
4. **Import, sync, and signed self-updates are expected table stakes**, not differentiators to defer forever. **[Interpretation]**
5. **Transparency matters.** Our source is open and our claims must be independently reproducible; avoid Light's closed-source posture. **[Recommendation]**

## What not to copy

- Do not use WebView2, Chromium, or any engine other than Servo.
- Do not copy "near-zero CPU" or single-machine numbers as if independently verified.
- Do not adopt low-end memory modes that break complex sites without a per-site escape hatch and heavy testing.
- Do not build an unauditable "privacy" product with closed source and opaque sync.

## Sources

- GitHub repository: https://github.com/ddatunashvili/light_browser (accessed 2026-12-17)
- README (raw): https://raw.githubusercontent.com/ddatunashvili/light_browser/master/README.md
- Performance page: https://lightbrowser.net/performance/ (measured 29-30 Nov 2026, accessed 2026-12-17)
- Author post on low-end mode and Figma OOM: https://datunashvili.com/blog/light-browser-low-end-mode-figma-oom
- GitHub releases API/releases page: https://github.com/ddatunashvili/light_browser/releases
