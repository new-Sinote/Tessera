# Tessera — Implementation List (from Thorium / Ardia / Cra research)

**Date:** 2026-12-20 · **Sources:** `THORIUM_RESEARCH.md`,
`ARDIA_RESEARCH.md`, `CRABROWSER_RESEARCH.md`, `browser_feature_checklist_v2.txt`,
review bundle (`Tessera_Architecture_Review.md`). **Rules applied:** no AI
product features, no telemetry, local-first, Pure Black, security-sensitive
opt-ins off-by-default, honest copy. Priority: P0 foundation → P1 signature →
P2 depth. Items marked **[done]** already ship.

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

## Explicitly NOT building

- Widevine bundling/claims without written Google authorization (inquiry only).
- Built-in AI assistant/agents in product (dev-only CDP harness allowed);
  telemetry of any kind (daily pings included — we send nothing).
- Firefox/Safari extensions; Chrome extensions beyond a future MV3 spike.
- Mobile apps; accounts/cloud sync servers; Tor/VPN; hard CPU/bandwidth limiters.
- Accent-colour/wallpaper/marketplace theming (Pure Black stands; light/system
  mode = bundle decision #11, default black-only v1).
