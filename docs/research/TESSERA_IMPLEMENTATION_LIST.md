# Tessera — Implementation List (all sources merged)

**Date:** 2026-12-20 · **Sources:** `THORIUM_RESEARCH.md`, `ARDIA_RESEARCH.md`,
`CRABROWSER_RESEARCH.md`, `browser_feature_checklist_v2.txt`, review bundle
(`Tessera_Architecture_Review.md`, `Tessera_Master_Plan_Revised.md`,
`Tessera_Coding_Agent_Backlog.md`, `Tessera_Widevine_DRM_Decision_Brief.md`),
repo research (`docs/research/*`: REPOSITORY_AUDIT, BROWSER_PROJECTS,
OPEN_SOURCE_LIBRARIES, LICENSING, BENCHMARKS, IMPLEMENTATION_OPPORTUNITIES,
IMPLEMENTATION_ROADMAP, DECISION_LOG, ARCHITECTURAL_ALTERNATIVES, CEF_*,
SUBSYSTEM_INTEGRATION, OPEN_SOURCE_SOURCE_REVIEW, DEEP_SOURCE_REVIEW_2,
VERIFICATION; `docs/knowledge-base/`: numbered docs 01–17 + `research/*`
(COMPETITIVE_LESSONS, PEER_SOURCE_IMPLEMENTABLES, per-peer notes)).
**Name note:** `ARCHITECTURE.md`/`SECURITY.md`/`PRIVACY.md`/etc. do not exist
under those names; equivalents are `knowledge-base/04_*`–`15_*` + `CEF_*` files.
**Rules applied:** no AI product features, no telemetry, local-first, Pure
Black, security-sensitive opt-ins off-by-default, honest copy. Priority:
P0 foundation → P1 signature → P2 depth. Items marked **[done]** already ship.

## P0 — Foundation & trust (adopt from bundle review)

1. **Feature classes + lifecycle contract** (ADR): core invariants (sandbox,
   cert validation, updater sig checks — never tier toggles) / optional /
   security-sensitive opt-ins. "Off" = no UI, no init, no handlers/timers/
   observers, resources released; data retained unless explicitly deleted. [bundle §4]
2. **Settings-change log** (local-only): every mutation recorded (time, old/new,
   source tier/user/import), visible in Settings, clearable. No silent writes —
   route all toggles through one service. [bundle T4/T5]
3. **Settings search + tier presets** (Simple/Standard/Everything over one
   registry; deterministic tests). Security-sensitive stays off in Everything
   until separately confirmed. [bundle T6]
4. **Repository status matrix refresh** in CONTEXT.md (done 2026-12-20; keep current).
5. **Media compatibility report**: separate rows for codecs (H.264/AAC status in
   our CEF build — verify), EME, Widevine. No copied CDM, ever. Widevine =
   formal inquiry only (bundle brief); "Open in default browser" for blocked
   protected media (user-initiated only). [bundle T9/T10]
6. **Release pipeline rehearsal** (R7): signed artifacts, rollback, severity SLA
   published only after rehearsal. Opt-in crash reporting default-off with
   payload disclosure when built. [bundle T11/T12]

## P1 — Signature interface (Spaces/tabs, from Ardia+Cra parity)

7. **Command bar / quick switcher** (⌘T-equivalent): search open tabs, archive,
   history, bookmarks, actions; learned ranking from picks. [Cra 02]
8. **Pinned tabs reset to home URL** ("Back to Pinned URL" + wandered marker). [Cra]
9. **Today tabs + auto-archive tuning** (12h–30d window choice; archive is
   searchable Library, one-click restore). Core exists — add the window UX. [Cra 03]
10. **Favorites grid per Space** + nested folders (move folders between Spaces,
    archive folder in one go, folder icons). [Cra/Ardia]
11. **Essentials**: pinned tabs shared across all Spaces, kept after restart. [checklist]
12. **Glance/Peek**: ⇧-click link preview pop-over, dismiss without adding a tab;
    keyboard preview (hold Shift/⌥/⌘ shows what a click does). [Cra/Ardia]
13. **Little Windows**: external-app links open mini-window; keep-in-Space action;
    remembers size. [Cra]
14. **Air Traffic Control**: site→Space routing rules (incl. import from Arc). [Cra/Ardia]
15. **Tab search + Ctrl+Tab MRU + cross-Space tab switcher** with previews. [Thorium/Cra]
16. **Drag-and-drop tab reorder**, drag tab onto page → split, drag tab out →
    new window (needs P2 multi-window; sidebar-internal drags now). [Cra]
17. **Tab groups** (neutral styling — no colour accents), **tab stacks**,
    **tree tabs** (opener indented), **live folders** (GitHub PRs, RSS, GitLab).
18. **Duplicate-tab detection**, **browser-wide mute + per-tab mute**,
    **tab hover cards**, **unread dots on favorites**, **sleeping-tab fade**.
19. **Split view polish**: pin a split as one tab, swap panes, 2×2 grid option,
    expand-pane-to-window, open-link-in-split context action. Core exists. [Cra]
20. **Auto-routing + container tabs**: extra request contexts as lightweight
    identities (Personal/Work/Banking/Shopping presets) inside one profile. [Cra]
21. **Import wizard** (Chrome/Edge/Firefox/Safari/Opera/Brave/Arc/Dia/Zen):
    read-only preview → selective apply; Arc spaces/pinned/nested folders/
    archive/rules first; passwords only via supported flows with consent. [Ardia/Cra]
22. **Spellcheck** in text fields (Chromium native + dictionaries). [bundle P1]

## P1 — Privacy depth

23. **Tracking-parameter stripping** (curated list, per-site exceptions, breakage
    reporting) on navigations + pasted/external links. [checklist §5]
24. **Privacy report widget**: local counters (ads/trackers/cookies blocked,
    upgrades), per-site view. Data exists — surface it. [Cra/Ardia pattern]
25. **Cookie-banner + social-embed blocking** (filter rules + toggles). [checklist]
26. **Fingerprint farbling → keep reduction, test before randomizing**
    (randomization can increase distinguishability; bundle warning). [bundle §3]
27. **Wayback prompt on 404/dead page** (user-initiated lookup). [checklist]
28. **Locked private windows** (Hello re-open; document as convenience lock,
    not OS-compromise protection). Clear-on-close with per-site exceptions. [Cra]
29. **DoH settings** (provider choice, fallback visibility) + **proxy**
    (system/custom, per-Space rules). [Thorium patches as reference]
30. **Custom block lists** (add your own EasyList URL/file on top). [Cra]

## P2 — Productivity & customization

31. **Reader mode** (DomDistiller in CEF) + text controls; **Read Aloud** via
    Windows voices (SAPI) — no AI voices, no cloud TTS. [Thorium/Cra]
32. **PiP / floating video pop-out** (reverse PiP cancellation; auto-pop on
    tab switch, slides home). [Cra]
33. **Screenshots** (window/region capture) + capture-to-Library; **Easels**
    (canvas with shapes/text/links) later. [Cra]
34. **Boosts**: per-site CSS/JS restyling + Zap element remover — security-
    sensitive opt-in class, off until confirmed. [Cra/Ardia]
35. **Force dark mode** for light-only pages. [checklist]
36. **PWA install + side-panel web apps** (feasibility first). [checklist]
37. **Bangs + custom search engines/shortcuts**, per-Space search engine,
    paste-and-go vs paste-and-search. [Cra/Ardia]
38. **Reading list + Collections** (research gathering), permanent highlights/
    annotations, page minimap, link-type indicators. [checklist]
39. **Remappable shortcuts** (reference sheet; page-first-chance keys preserved)
    + **mouse gestures**. [Cra/Thorium]
40. **WebAuthn/passkeys** (platform authenticator via Windows Hello) + in-page
    autofill UI + save-on-submit (vault capture consent flow). [bundle §5.3]
41. **Download depth**: speed display, scheduling, concurrency caps, checksums,
    rules/categories, OS toast on complete. [checklist §10]
42. **PDF tools** (split/merge): evaluate crate vs system tool — dependency
    decision required. [bundle decision #3]

## P2 — Windows, platform, ops

43. **Multi-window refactor** (one `Rc<Window>` → tracked windows; single-
    instance guard becomes multi-instance-aware). Unlocks: move tabs between
    windows, always-on-top, PiP windows, window-specific profiles. Big — do last.
44. **Folder-based encrypted sync as an opt-in decision** (user-chosen folder,
    recovery phrase, per-profile opt-in — Ardia model; spec before building;
    includes conflict/locking rules). No server, no account. [Ardia]
45. **CDP E2E harness** (dev-only; drive real browser, assert page state) +
    **locked regression tests per fix** (Cra "promises" pattern). [Cra]
46. **Default-browser**: detect + OS-supported prompt only (never silently
    re-assert). Protocol handlers with consent UX. [bundle P0]
47. **Media keys / SMTC** global play-pause + browser-wide mute. [checklist]
48. **Performance**: startup-to-paint and idle-wakeup budgets (Ardia/Cra publish
    methodology + losing rows — copy the honesty); memory-budget discarding
    (LRU past threshold) once measurement exists. Performance validation stays
    owner-gated before R7 claims. [Ardia/Cra benchmarks]
49. **macOS/Linux builds**: later, separate packaging/signing reviews. Windows
    first (Hello, DPAPI assumptions). [bundle §6.1]

## P0 additions — security hardening, release ops, licensing & process (from repo research)

50. **Tamper seal for settings.json** (Oya E1): write file + `.trusted` copy +
    HMAC-SHA256 `.seal` keyed by DPAPI-protected key; mismatch keeps trusted
    copy, surfaces external edit for approval. Protects enforceable toggles.
    *(Also item 2's log should record seal events.)*
51. **Startup DLL hardening** (Oya E3 / IMC E8): `SetDllDirectoryW("")`,
    `SetDefaultDllDirectories(SYSTEM32 | APPLICATION_DIR)`,
    `ProcessImageLoadPolicy`, scan for unexpected DLLs beside exe; Downloads
    "open folder" via `%SystemRoot%\explorer.exe` full path, never PATH.
52. **Profile-dir ACL checks + vault auto-lock** (Oya E5): refuse world-writable
    profile dir; auto-lock vault when Windows workstation locks / idle timeout
    (Zen space-locking pattern). [Competitive Lessons §2/§6]
53. **Job-object containment** (Oya/IMC E4): `KILL_ON_JOB_CLOSE | BREAKAWAY_OK`
    so no orphaned CEF helpers survive exit. Evaluate vs Chromium's own jobs.
54. **Signed self-update manifest** (IMC R1): Ed25519 `update.json` + `.sig`,
    compiled-in public key, SHA-256 + size verify before install; key
    rotation/revocation + monotonic rollback counter (KB doc 12). [R7]
55. **Hello-consented privacy-changing settings** (Oya/Zen): search engine,
    startup page, download folder, privacy toggles behind Windows Hello/PIN
    with per-change confirmation; space locking behind Hello with auto-relock.
56. **Claim-by-claim PRIVACY doc + endpoint disclosure** (RustChrome P1):
    verified/partial/not-implemented labels per claim; Settings → Privacy →
    Network activity lists every endpoint (updates, filter lists). Docs set:
    PRIVACY / QA / SECURITY-REVIEW / PERFORMANCE / RELEASE / WINDOWS. [Ferrite]
57. **Licensing discipline**: permissive-only deps (Apache-2.0/MIT; adblock-rust
    MPL-2.0 link-unmodified); `THIRD_PARTY_NOTICES` shipped with runtime;
    per-citation record (URL/commit/license/reused snippet); `cargo deny`
    licenses + `cargo audit` in CI; SBOM. No-license/EUPL/GPL = study only. [LICENSING.md]
58. **Ed25519 manifest + staged `dist/`** cross-check vs `bundle-sandbox.ps1`
    file list (IMC R1/R2); winget package (Floorp) at release.
59. **Fuzz harnesses** for omnibox parser + download-name sanitizer (Ferrite). [Later]
60. **Benchmark protocol** (BENCHMARKS.md): startup-to-first-paint, idle CPU,
    RAM/tab at 1/5/10/20, freeze/discard savings vs revive latency, SQLite
    latencies, adblock parse/match cost, `puffin` frame profiling; one variable
    per run, median+spread, raw output saved. Owner-gated before claims.

## P1 additions — engine/platform correctness (from CEF research + KB)

61. **Honest certificate-error surface**: use `ssl_info` (subject/issuer/expiry);
    own no-Proceed page or reword to match Chromium interstitial (no overstated
    "blocked"). Remember denied hosts, cancel in `OnBeforeBrowse`. [CEF_PRIVACY]
62. **Storage ownership split**: CEF owns cookies/localStorage/IndexedDB/cache/
    cert exceptions/HSTS (clearable as unit via `DeleteCookies`/`ClearHttpCache`/
    `ClearCertificateExceptions`/`ClearHttpAuthCredentials`/`CloseAllConnections`);
    Tessera owns history/bookmarks/downloads/permissions/settings in profile.db.
63. **Permissions source of truth in SQLite** (exportable, survives CEF upgrades);
    write-through to CEF content settings only where Chromium needs it;
    enum-generated label table. Permission kinds: camera/mic/location/
    notifications/clipboard/screen-capture/MIDI/USB/Bluetooth/serial/HID/
    filesystem/motion/autoplay-with-sound — default-deny/ask-first, temporary
    grants with expiry, in-use indicator chips, instant revoke, global dashboard. [KB 07]
64. **Crash reporting (opt-in)**: `crash_reporter.cfg` + Crashpad keys +
    `OnBeforeChildProcessLaunch`; payload preview/redaction, no URLs/credentials
    by default; local dumps first. [CEF_PRIVACY]
65. **Single shell-modal owner** (counter + one suspension/focus path) replacing
    parallel registries (MISTAKES 41 class). [CEF_INTEGRATION]
66. **Download-reservation fix**: temp `.crdownload` name, delete 0-byte on
    cancel/interrupt, rename on completion; preserve/verify Mark-of-the-Web
    (`Zone.Identifier`) after re-pathing. [CEF_INTEGRATION]
67. **GPU path**: try GPU first, `--disable-gpu` only on logged failure/env;
    measure before claims. [CEF_INTEGRATION] *(done by default; keep fallback)*
68. **Shutdown**: always reach `cef::shutdown()` (cache/cookie flush); logged
    deadline before any `process::exit(0)` fallback. [CEF_INTEGRATION]
69. **`log_severity: WARNING` in debug** (DISABLE hides CEF warnings). [CEF_INTEGRATION]
70. **Engine-owned state**: replace global `OnceLock<Mutex<…>>` registries with
    engine-owned state; split `cef.rs` into focused modules. [REPOSITORY_AUDIT]
71. **Storage worker discipline**: one writer thread + read-only connection;
    never DB on CEF IO thread; `wal_checkpoint(PASSIVE)` + `PRAGMA optimize`;
    `user_version` migrations, one tx each, backup-before-migrate,
    `quick_check` with rotating backups, corrupt→fallback (never crash-loop). [SUBSYSTEM]
72. **Settings target**: versioned `settings.toml` (typed, validated/clamped,
    per-section reset, export/import with preview, keyed migrations);
    secrets excluded; policy-override layer read-only later. Safe mode
    (`--safe-mode`: extensions/CSS off, software render fallback). [KB 11/13]
73. **Cosmetic filtering**: inject adblock `hide_selectors`/scriptlets via
    `frame.execute_java_script` at document-created, per-frame bookkeeping
    (CEF has no CSS-injection API). Serialize adblock engine (flatbuffers cache). [SUBSYSTEM]
74. **Accelerated downloads (optional)**: keep CEF downloader default; only for
    large plain GETs, copy downloadcraft journal/segment design (crash-safe
    `.dcjournal`, etag/If-Range, 206 validation); checksum verify is ours. [DECISION_LOG]
75. **OSR thumbnails only if measured worthwhile** (`accelerated_osr` first);
    stay windowed-child-HWND otherwise. Tab-preview pipeline reference:
    cef-rs OSR example + TabRipple cover-screenshot revive. [CEF_INTEGRATION]
76. **Message-router discipline**: one-shot `execute_java_script` by default;
    `wrapper::message_router` only for async calls; allowlist origins, treat
    results untrusted, never expose privileged functions to pages. [CEF_INTEGRATION]
77. **FrameHandler** subframe lifecycle precision; **OnProtocolExecution**
    allowlist for `mailto:`/`tel:` (gate OS execution by scheme/host). [CEF_INTEGRATION]
78. **Search-template encoding test vectors** (`a&b=c#d`, `Straße`) vs S4 model;
    **importer module split** (per-browser modules + `ImportError` denial
    classification + snapshot intermediate) for item 21. [Magnetite S3/S4]
79. **Session restore policy**: all tabs discarded (URL+title), load active only,
    optional restore-all-now; scroll/form restore engine-dependent (unpromised
    until proven). Debounced ~500 ms persistence. [KB 13]
80. **Engine events/UI indicators**: tab crash state + reload, lifecycle
    indicators (Active/Warm/Frozen/Discarded), favicon/title/loading UI,
    error pages (DNS/TLS/offline/crash, plain language + retry + details),
    omnibox autocomplete (history/bookmarks), security indicators (lock,
    cert details, HTTP warning). [KB 04/09]

## P2 additions — checklist-v2 leftovers not yet listed

81. **Compact mode extras**: auto-hide sidebar, hide-individual-elements,
    custom tab sizing (have the metrics — expose), window corners/borders
    (Win11 DWM attribute, optional), transparency/Mica **only if** Pure Black
    default preserved + Win10 degrade. [KB 11]
82. **Per-workspace visual identity within Pure Black**: icon/emoji per Space,
    Space color = grayscale token only (no accent hues). Custom app icon. [Cra]
83. **Web app shortcuts + side-panel web apps** (item 36) and **protocol-handler
    registration with consent UX** (item 46) — `mailto:`/`webcal:` prompts show
    exact URL+app, never silent launch. [KB 12]
84. **Per-site zoom memory** (exists per-tab — make per-site option). [checklist §13]
85. **Task manager** (per-tab/process memory+CPU, kill tab) — needs process
    sampling (item 48); `sysinfo`/`GetProcessMemoryInfo`. [KB 09/05]
86. **Memory dashboard** (`about:unloads`-style: priority, last access, per-tab
    memory) + **Never-sleep-this-site / Keep-awake** controls. [KB 06]
87. **History retention policy** (7/30/90d/none) + never-remember-site list +
    per-site clear incl. FTS rebuild. [Magnetite/Cra pattern]
88. **Ghost/private exclusions audit** (IMC S1): verify private tabs never reach
    history/session/downloads/permissions/analytics (cross-check list). [IMC]
89. **Download folder policy**: Known-Folder/redirect-safe destination choice,
    per-site folders (item 41), open-file only on explicit click via
    `ShellExecute` with type warnings. [REPOSITORY_AUDIT/KB 12]
90. **Extension stance spike** (CEF has no extension handler in pinned headers —
    verify before promising): MV3-only if feasible; capability matrix public;
    per-extension quotas + kill switch; real-extension corpus tests. [KB 08]
91. **Passkey store choice**: `passkey-rs` + CEF WebAuthn override → private keys
    in Windows Credential Manager (keyring crate), never SQLite; password
    generator + CSV import/export with warnings for item 40. [KB 07, DEEP_SOURCE_REVIEW_2]
92. **Packaging choices**: `cargo-packager` (NSIS/WiX first; no MSIX) vs
    `msixbundle-rs` only when Store distribution required; installer per-user
    no-admin, HKCU-only, Authenticode + timestamp, uninstall preserves user
    files option. [KB 12, DEEP_SOURCE_REVIEW_2]
93. **Diagnostics surface**: `tessera://engine` status rows (backend, CEF/
    Chromium version, switch state), network-activity endpoint list,
    connection troubleshooting, cache-size control. [CEF/KB]
94. **Real-site task matrix + WPT subset** as release gates (login, search, video,
    calls, banking/2FA, upload/download, print) with published pass/fail. [KB 14]
95. **Accessibility pass**: Tab traversal + visible focus rings, Narrator/NVDA
    smoke, high-contrast/forced-colors following, UI zoom, WCAG audit;
    AccessKit tree only if version skew resolves. [KB 10/14]

## Already covered (no new item needed)

Engine sandbox/bundle ✅, GPU-by-default ✅, scheme allowlist ✅, find/zoom/
print/drag ✅, adblock network blocking ✅, downloads UI partial ✅,
freeze/discard + audible/pinned/split exemptions ✅, archive-on-close ✅,
split view core ✅, session restore + rolling backups ✅, crash marker ✅,
per-Space contexts ✅, scoped permissions ✅, 3p-cookie/HTTPS-first/
fingerprinting ✅, vault DPAPI/Hello ✅, credential store ✅, clear-by-site ✅,
DevTools gate ✅ (env-only; `devtools_resources.pak` unverified — item 45),
profile DB v4 ✅.

## Explicitly NOT building

- Widevine bundling/claims without written Google authorization (inquiry only).
- Built-in AI assistant/agents in product (dev-only CDP harness allowed);
  telemetry of any kind (daily pings included — we send nothing).
- Firefox/Safari extensions; Chrome extensions beyond a future MV3 spike.
- Mobile apps; accounts/cloud sync servers; Tor/VPN; hard CPU/bandwidth limiters.
- Accent-colour/wallpaper/marketplace theming (Pure Black stands; light/system
  mode = bundle decision #11, default black-only v1).
