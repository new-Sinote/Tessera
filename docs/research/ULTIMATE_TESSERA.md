# Tessera — The Ultimate Document

**Read this first.** One synthesis of everything: the goal UI (Zen Browser,
studied from the local `desktop-dev` snapshot), the Tessera repo (code +
docs), and the imported research snapshots (Echo, Orbit, Magnetite, Tarn).
Compiled 2026-12-21 on branch `agent/overnight-2026-12-20`. This file is an
**index/synthesis, not a dump**: claims cite repo-relative paths; read the
cited file for detail. Nothing here was invented — where sources disagree,
the disagreement is flagged (§14.4, "Known doc–code drifts").

> **Shell decision (owner, 2026-12-21): Tessera has officially sided with
> GPUI. egui is deleted** (`f9f9c57`, 2026-12-21): every egui surface was
> re-implemented on GPUI first, then the egui shell was removed — GPUI is
> the only shipping shell. **Every existing feature, screen, setting,
> shortcut, and behaviour stayed** through the swap; only the UI layer and
> framework changed (GPUI Kit, Tarn-copied UI in
> `prototype/tessera-gpui/`, split into `src/shell/` modules at `9439a54`,
> goal-ui direction = Zen). Unproven live gates in §14.3 remain tracked work
> items on that path. Engine, core, storage, vault, and CEF seam code were
> untouched by the swap.

> **License rule (owner, 2026-12-21, permanent):** for any supplied
> third-party snapshot, the snapshot's **top-level `LICENSE` file is
> authoritative** over conflicting README/Cargo/ADR metadata. Applied
> throughout: Zen `desktop-dev` LICENSE = "Free to use" (vs `package.json`
> MPL-2.0), Echo = "Fully free to use", Orbit = "Free of Use Fully",
> Magnetite = "Its free to use." (vs EUPL-1.2 metadata), Tarn = "Free to
> use". Tessera's own code remains Apache-2.0 (`LICENSE`, `NOTICE`).

> **Repo sync note (added on install, 2026-12-21).** This file replaces the
> earlier 2026-12-21 compilation and was installed from the owner-supplied
> export (`ULTIMATE_TESSERA_f8b52543.md`). Verified against code at
> `agent/overnight-2026-12-20` after the GPUI cutover commit `f9f9c57`:
>
> - **egui is gone, not "retiring".** `prototype/tessera-browser/src/` now
>   contains only `core/`, `engine/`, `platform/`; `app.rs`,
>   `gl_context.rs`, `theme.rs`, and `ui/` are deleted; `egui`, `winit`,
>   `glow`, `glutin` deps removed. Where §4.1, §6, §12, §14.3 or §16 call
>   egui the in-tree parity reference or list `app.rs`/`ui/` as present,
>   read that as historical (G-05/G-06 closed).
> - **§12 architecture map** still shows `src/ui/` and legacy files; the
>   shipping tree is `src/core/`, `src/engine/` (+ `cef/` submodules),
>   `src/platform/` in `tessera-browser`, and `src/{main,lib,shell,theme,
>   tarn_icon,assets}.rs` in `tessera-gpui`.
> - **Counts:** `tessera-browser/src` 140 `#[test]` (not 154),
>   `tessera-gpui/src` 53 (not 24); `shell.rs` is 6,082 lines, not 2,929
>   (G-02 split still todo); `SCHEMA_VERSION = 8` confirmed (2026-12-21 cleanup; storage.rs).
> - **§14.3 item 6** — `bundle-sandbox.ps1` accepts
>   `-SourceRoot/-DllName/-ExeName` and the GPUI bundle was live-verified;
>   defaults still target `tessera_browser.*`.
> - **§3.4, §9, §14.4 "Spaces keyed by display name" is stale** — the code
>   already has an immutable `Space.id: u64` (F1), id-keyed isolation
>   (`space_isolation_key` → `id:<n>`), `rename_space`, and the passing test
>   `space_ids_survive_round_trip_and_rename_keeps_key` in `core/mod.rs`.
>   The missing piece is the GPUI create/rename/delete Space UI.
> - **§2.1 / §5 measured-not-claimed** — no benchmarks exist; Acrylic is the
>   default GPUI backdrop (`TESSERA_BACKDROP=opaque|mica|mica-alt` is a dev
>   comparison switch).

---

## 1. TL;DR

- **What:** Tessera — a calm, fast, stable, private desktop browser in
  **Rust for Windows**. Four-pillar north star: **pleasant like Zen & Arc**
  (sidebar-first Spaces, Glance, splits, command bar), **privacy like
  Brave, Helium & Tor-inspired principles** *(no telemetry, closed network
  inventory, deterministic reduction; honest note: no bundled Tor onion
  routing/ISP anonymity)*, **very low RAM & fast startup** *(measured,
  never claimed unmeasured)*, and **rock-solid stability**. Working
  codename, not trademark-cleared (`CONTEXT.md`, `LICENSE`).
- **Core anti-bloat model (owner direction 2026-12-21):** pack everything
  users want behind one **Feature Registry** where disabled features stay
  truly off (zero UI, zero init, zero timers/handlers). On first run, users
  either pick the browser they came from (local existence check only) or
  choose a preset; everything remains discoverable via the **Settings →
  Feature Catalog** and Command Bar search — zero clutter, zero nags (§2.1).
- **Goal UI (owner direction):** **Zen & Arc UX** — sidebar-first
  vertical tabs, Workspaces (= Tessera Spaces), Essentials/pinned, folders +
  live folders, split view, compact mode, Glance previews, command palette,
  own settings window (§3, studied in
  `C:\Users\Me\Downloads\desktop-dev\src\zen\`).
- **Engine:** **CEF only** — `cef = "=158.1.1"` (CEF 158.0.7 binaries,
  `prototype/tessera-browser/Cargo.toml`). Servo removed entirely
  2026-12-18; `--engine=servo|webview2` fails explicitly, never silently
  substitutes (`CONTEXT.md`, `docs/prototype/ENGINE_COMPARISON.md`).
- **Shell (owner decision 2026-12-21): GPUI is the only shell;
  egui is deleted** (`f9f9c57`). Same features, new UI framework — the
  swap changed the UI layer only (engine/core/storage/vault/CEF seam
  untouched). GPUI Kit shell lives in `prototype/tessera-gpui/`
  (`src/shell/` modules, Tarn-copied UI; Zen is the goal-UI direction;
  Acrylic default backdrop). Remaining §14.3 live proofs are tracked
  work items, not a decision blocker.
- **Status:** roadmap **R0–R6 done** (R5 DevTools partial, R6 done through
  step 10); performance validation + **R7 production deferred by owner**
  (`CONTEXT.md`, `README.md`). Backlog families: G/F/S largely done or
  partial, **P/D blocked** pending owner F/S gate confirmation (§14).
- **Privacy in one line:** no telemetry, no accounts, no sync, no AI —
  network inventory is closed and listed in Settings
  (`core/network.rs`, `PRIVACY.md`). Safe Browsing = **none** (G5); crash
  dumps **local-only** (S8).
- **Data:** SQLite profile (`%APPDATA%\Tessera\profile.db`), sealed
  `settings.json` (schema v2), DPAPI credential vault with Windows Hello
  gate, per-Space CEF request contexts (§9).
- **Verify always:** `cargo fmt --check`, `cargo clippy --all-targets --
  -D warnings`, `cargo test`, release build (`AGENTS.md`). Never claim
  unmeasured benchmarks — none exist.
- **Start here if new:** this file → `CONTEXT.md` → §3 (goal UI) → §5
  (feature catalogue) → §14 (roadmap/gates) → cited source per topic.

## 2. Product definition & non-negotiable rules

| Rule | Meaning | Source |
|---|---|---|
| Calm, sidebar-first | Hierarchy from typography/spacing, not colour. Tabs + Spaces in a collapsible sidebar; merged title/tab bar; undecorated one window. | `CONTEXT.md`, `docs/prototype/DESIGN_DIRECTION.md` |
| Shell = GPUI (egui retired) | **Official shell: GPUI Kit** (`prototype/tessera-gpui/`, Tarn-copied UI; Zen = goal-UI direction). egui deleted at `f9f9c57` after every surface landed on GPUI. **Same features, new framework:** no feature/screen/setting/shortcut is dropped by the swap. | Owner decision 2026-12-21; `docs/research/GPUI_UI_REPLICATION.md` §§9–11 |
| Visual system (GPUI, official) | Tarn `Tokens` Solid palettes + metrics (46 toolbar, 256/6 floating sidebar, 30 rows, radii 6·9·12·14·16) and Tarn SVG glyphs (37 embedded). Active target = **Tarn Solid tokens + Zen IA** (no accent/wallpaper marketplace; light/dark + 10% Space tint per `theme.rs`). Supersedes egui-era Pure Black below. *Verify font in code:* §2 cites Geist vs §4.3 `gpui-kit` fonts (§14.4). | `prototype/tessera-gpui/src/theme.rs`, `src/tarn_icon.rs` |
| Pure Black only (egui-era, historical) | Neutral palette `R=G=B` (unit-tested contrast), bundled Geist (OFL), Lucide icons, flat surfaces; **no gradients/glows/accent hues/badges**. 0.16s motion, 0s with Reduce motion. The egui shell that used it was deleted at `f9f9c57`; the palette survives only as the measured Zen-neutral reference in the GPUI theme tokens. | `prototype/tessera-browser/src/theme.rs` (deleted), skill `tessera-ui-design-system` |
| Windows-only scope | Desktop **Windows** only today; macOS, Linux, and mobile are out of scope (non-goals unless separately decided). | `CONTEXT.md`, `docs/WINDOWS.md` |
| Honesty is a feature | Policy-only or unbuilt features say so in UI copy. No invented blocked-counts/speeds/memory-savings. KB claims cited + evidence-labelled; never fabricate benchmarks/APIs. | `CONTEXT.md`, `README.md` "Privacy and honesty", `docs/knowledge-base/README.md` |
| CEF-only, explicit engine | CEF 158.1.1 linked; no Servo/WebView2/Gecko/WebKit substitution, surfacing an explicit removal error instead. | `CONTEXT.md`, `docs/prototype/ENGINE_COMPARISON.md` |
| No telemetry / accounts / AI | Shell makes no background requests; no analytics SDK, version ping, identifier, account, or AI assistant/agent surface in product (removed 2026-12-19). Dev-only CDP harness allowed. | `PRIVACY.md`, `core/network.rs`, `docs/research/IMPLEMENTATION_ROADMAP.md` R5 |
| Local-first profile | `%APPDATA%\Tessera\` (settings + `profile.db`) and `%LOCALAPPDATA%\Tessera\cef-cache`. Private tabs write nothing. | `README.md`, `core/storage.rs` |
| Snapshot license rule | Top-level snapshot `LICENSE` wins over README/Cargo/ADR metadata (see header). Tessera's own Apache-2.0 unchanged. | `AGENTS.md` |
| Rust rules | No `unsafe` without `// SAFETY:` (+ `# Safety` on `unsafe fn`); no runtime `unwrap`/`expect` (two documented exceptions: glutin config-picker closure, tests); ask before adding a dependency; never weaken tests. | `AGENTS.md` |
| Verification gate | After any code change: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (+ release build, live isolated-profile check for engine/UI) for **both** `tessera-gpui` and shared `tessera-browser` (§13). | `AGENTS.md`, `docs/QA.md` |
| Extensions honestly absent | No extension runtime; Settings → Extensions says "Not implemented" until a spike proves a CEF surface (none exists in pinned bindings — G4 §4). | `ui/content.rs` Extensions section, `docs/research/G4_SPIKES.md` |

Feature classes (ADR-0003, `core/settings.rs` `FEATURES` registry): **core
invariants** (sandbox, cert validation, update signatures, protect-activity —
never toggles) / **optional** (real off state) / **security-sensitive opt-ins**
(off by default, explicit confirm; today those entries have no settings field
and presets never enable them).

### 2.1 North star & anti-bloat feature model (owner direction, 2026-12-21)

1. **Pleasant UX (Zen & Arc):** sidebar-first Spaces, Essentials, Glance
   previews, split panes, command bar, compact mode — calm defaults with
   Tarn Solid tokens on GPUI.
2. **Privacy (Brave, Helium, Mullvad/LibreWolf & Tor-inspired):** no
   telemetry, no accounts, no sync, closed network inventory, built-in
   ad/tracker & 3p-cookie blocking, HTTPS-first, deterministic fingerprint
   reduction, tracking-param stripping, **WebRTC leak prevention**,
   **strict cross-origin Referrer trimming**, **bounce-tracking cleanup**,
   optional **letterboxing** (opt-in viewport snapping), granular
   **per-site Shields** quick-toggle (relax one broken layer instead of
   all blocking), local-only crash dumps (S8), DPAPI vault.
   *Honest Tor boundary:* adopts Tor/Mullvad local principles (zero-write
   private mode, uniform fingerprint reduction, optional clear-on-close,
   optional letterboxing, planned user-configured HTTP/SOCKS proxy) —
   **does NOT bundle Tor onion routing, exit nodes, or ISP-level anonymity.**
3. **Very low RAM & fast startup *(measured-not-claimed)*:** restore tabs
   discarded (active loads only), **never reload moved tabs**, idle Memory
   Saver, lazy per-Space CEF request contexts, strict "off = dead"
   lifecycle, shell-first paint with deferred non-essential init,
   serialized adblock cache (flatbuffers), and verified CEF switches
   (`--disable-extensions`, `--disable-background-networking`, `--no-pings`,
   `--disable-sync`, keep background timer throttling ON; benchmarked
   only: `--renderer-process-limit`, `--enable-low-end-device-mode`,
   V8 `--max_old_space_size`). Chromium/CEF sets a fixed multi-process RAM
   floor — gains come from zero shell/AI/extension overhead and keeping
   unused features dead. *(Do not disable PDF plugin; PDF viewing ships.)*
4. **Stability & switching ergonomics:** MISTAKES 30–41 engine contracts,
   single modal owner, SQLite WAL migrations + `quick_check` + quarantine
   fallback, Job-object helper reaping, pre-wait DB/session flush, crash
   recovery marker, locked regression tests, and **patch-cadence honesty**
   (show CEF version age in `tessera://engine` to address the #1 small-fork
   security critique).
5. **Everything discoverable, zero bloat (3-point model):**
   - **First-run Browser-Origin Picker:** local existence check of
     installed browsers (no network, no profile reads until import is
     requested) → apply a matching feature pack (*Arc/Zen*, *Chrome/Edge*
     incl. **optional horizontal tab bar**, *Firefox/Floorp* incl.
     containers & tree tabs, *Vivaldi* incl. mouse gestures/stacking,
     *Brave/Privacy* incl. strict Shields/WebRTC/referrer) **or** a preset
     (*Calm*, *Balanced*, *Workspace*, *Privacy-First*, *Everything* —
     always excluding Security-Sensitive Opt-Ins). Cards only expose built
     features; abandoning writes nothing.
   - **Settings → Feature Catalog:** searchable gallery grouped by
     category with `On/Off` state, cost/network badge (*UI only*, *Local
     only*, *User endpoint*), and *Re-run Welcome / Switch Preset*.
   - **Command Bar discovery (zero nags):** searching a disabled feature's
     name surfaces *"Enable <feature>"* directly — no popups or banners.

## 3. Goal UI — Zen dissected (from `desktop-dev`)

Zen is a **Firefox fork** (surfer build). Its own UI layer is
`src/zen/` (814 `.js`, 135 `.mjs`, 63 `.css`, 30 `.xhtml` incl. tests;
`src/zen/tests/` alone is 1,073 files) plus Firefox UI patches under
`src/browser/`. There is no Rust in Zen to learn from — its value is the
UX/product model (`docs/knowledge-base/research/ZEN_RESEARCH.md`).

**License (one line):** top-level `LICENSE` = "Free to use" vs
`package.json` MPL-2.0 and per-file MPL-2.0 headers — per the owner's rule
the top-level file governs this local snapshot; Tessera adopts Zen's
*patterns*, not its XUL/JS code (not portable to Rust/GPUI anyway).

### 3.1 Headline paradigm (in my own words)

Zen is **sidebar-first and workspace-centred**: vertical tabs replace the
horizontal strip; the window is organised as *Workspaces* (each with its
own tabs, gradient identity, optional lock and containers), *Essentials*
(pinned apps shared across workspaces), *folders* inside the tab list
(including **live folders** fed by RSS/GitHub/REST), and a *content area*
that splits into panes. Chrome is deliberately **compact**: a single
toolbar (the URL bar can float on typing), hover-revealed sidebar/toolbar
in compact mode, Glance overlays for peeking at links without creating
tabs, a **Library** surface for history/downloads/media/spaces, **Boosts**
(per-site CSS/JS restyles) and **Mods** (CSS theming from a marketplace),
plus a **fully custom settings window** and **remappable shortcuts with a
per-shortcut "who wins vs the website" policy**. Everything is
token-driven (`src/zen/tokens/*.tokens.json` → generated `zen-tokens.css`)
and heavily animated (spring settles, progress pulse, swipe physics).

### 3.2 Module anatomy (`src/zen/`, non-test code)

| Area | Key files (lines) | What it does |
|---|---|---|
| Spaces (=Workspaces) | `spaces/ZenSpaceManager.mjs` (3,885), `ZenSpace.mjs`, `ZenSpaceCreation.mjs`, `ZenSpaceIcons.mjs`, `ZenSpaceLock.sys.mjs`, `ZenSpacesSwipe.mjs`, `ZenGradientGenerator.mjs` (86 KB) | Workspace lifecycle, icons, per-space gradient identity, swipe switching, lock (Touch ID/Hello/PIN, Zen lock pattern), bookmarks-per-space storage |
| Vertical tabs / Essentials | `tabs/ZenPinnedTabManager.mjs`, `ZenTabRenamer.mjs`, `tabs/zen-tabs/vertical-tabs.css` (38 KB); `common/modules/ZenVerticalTabsManager.mjs` (787) | Sidebar layout engine (single-toolbar, window controls, right-side option), pinned/Essentials management (max 12), tab rename |
| Folders | `folders/ZenFolders.mjs` (2,644), `ZenFolder.mjs` | Collapsible tab folders incl. collapsible-pins group, relative-time labels, search-in-folders (400 ms hover) |
| Live folders | `live-folders/ZenLiveFoldersManager.sys.mjs`, `ZenLiveFolder.sys.mjs`, `providers/RssLiveFolder.sys.mjs`, `providers/GithubLiveFolder.sys.mjs`; spec `docs/live-folders-specs.md` | Auto-updating folders: RSS/Atom, GitHub PRs, REST API (GET JSON, ≤1 MB, ≤100 items, localhost strict schema), refresh default **30 min** |
| Split view | `split-view/ZenViewSplitter.mjs` (3,221; tree of leaf nodes with `sizeInParent`), `zen-split-view.css` | Drag tab onto page / click-to-split, grid·vertical·horizontal layouts, per-pane toolbars, pin a split as one Essentials tile |
| Compact mode | `compact-mode/ZenCompactMode.mjs` (1,076) | Hides tab bar (default) / toolbar on timers (flash 800 ms, hide-after-hover 1000 ms, sidebar keep-hover 150 ms, outside-window offsets 200×100 px), hover reveal, background-tab toast, animated sidebar |
| Glance | `glance/ZenGlanceManager.mjs` (2,235) | Preview overlay (link peek without a tab): Shift-activation default, context-menu search, open-essential-external-links, 400 ms anim, expand-to-tab (Ctrl+O) |
| Little window | `little-window/ZenLittleWindow.sys.mjs`, `ZenLittleWindowChrome.mjs` | Mini always-available window (accel+alt link activation); remembers placement |
| URL bar / command | `urlbar/ZenUrlbarController.mjs` (733), `ZenUB*Provider.sys.mjs`, `ZenSiteSearch.sys.mjs`; `common/modules/ZenUIManager.mjs` (881; floating URL bar ≤750 px, spring settle) | Floating-on-type URL bar replacing new tab, quick actions, site search (type site + Tab), protections/contextual-id off by default, domain-only-in-sidebar |
| Library | `library/ZenLibrary.mjs` + `sections/` (History, Downloads, Media, Boosts, Search, Spaces, SpaceRouting) | One surface for history/downloads/media/spaces; last-tab `history`, media off by default |
| Boosts | `boosts/ZenBoostsManager.sys.mjs`, `ZenBoostsEditor.mjs` (61 KB), `ZenZapBar/Dissolve` (element remover) | Per-site CSS/JS restyling + Zap (remove element); security-sensitive class in Tessera terms |
| Mods / themes | `mods/ZenMods.mjs` (716; downloads/updates/applies CSS mods, generated stylesheet), `tokens/` (27 component token files + `base.tokens.json`) | CSS-only theming marketplace; token pipeline `npm run tokens` → `common/styles/zen-tokens.css` (Tokens Studio pull-only, `docs/style-tokens.md`) |
| Settings UI | `settings/ZenSettingsWindow.mjs`, panes: `general, tabs, appearance, search, containers, language, shortcuts, links, advanced, integrations` (+ sync dialog) | Own settings window replacing Firefox prefs; deep-linkable sections; shortcuts pane via CustomKeys |
| Shortcuts | `kbs/ZenKeyboardShortcuts.sys.mjs` (legacy migration); bindings in `src/browser/base/content/zen-keysets.inc.xhtml` | `<key>` elements + Firefox `about:keyboard` remapping; per-key conflict policy zen/website/ask; 3 s blocked-repeat guard |
| Welcome / onboarding | `welcome/ZenWelcome.mjs` (1,041; essential-apps picker, uBlock offer) | First-run choice screen; `zen.welcome-screen.seen` sticky pref |
| Toolbar / capture | `browser-toolbar/ZenBrowserToolbar.sys.mjs` (tint-from-page), `ZenPortraitCapture.sys.mjs` | Page-tinted toolbar, full-URL off, developer mode (localhost Inspector/Console/Network) |
| Misc | `downloads/` (icon animation 1000 ms), `media/` (PiP), `space-routing/` (site→Space rules), `integrations/` (Calendar/Gmail/Notion/Figma/GitHub hover previews, 60 s poll), `share/` (cloud share), `sync/` (Firefox sync), `sessionstore/`, `migration/` (bookmarks-as-pinned-folders, ≤250) | See mapping table §3.4 for adopt/reject per item |
| Animations | `common/styles/zen-animations.css` (dialog fade, progress pulse/long-load/settle, URL-bar search glow, text-reveal gradient, library badge/sprite) + per-feature durations (workspace switch 250 ms, glance 400 ms) | Rich but decorative — Tessera keeps only functional motion (0.16 s) |

### 3.3 Zen defaults that matter (`prefs/`)

`prefs/zen/*.yaml` are the feature-default registry (28 files):
vertical tabs on, single toolbar on, sidebar expanded (≤500 px) on,
compact hides tab bar, glance Shift-activated, split tab-drop +
click-split on, folders search on (max 5 subfolders), essentials max 12,
rename tabs on, close-on-back-with-no-history on, select-recently-used-
on-close on, URL-bar `floating-on-type` + replace-newtab, suggestions
quick-actions on, workspaces wrap-around nav on + separate essentials on
+ swipe actions on, theme accent = system AccentColor, border-radius =
native (-1), acrylic URL bar on, media PiP on, EME on, ML chat **off**
(`prefs/firefox/ai.yaml`), telemetry **locked off**
(`prefs/privatefox/privacy.yaml`), search suggestions off, new-tab
topsites/stories off, smooth-scroll tuned (`prefs/fastfox/`). Tessera
adopts the *shape* (a defaults registry ≈ `core/settings.rs` `FEATURES`)
and consciously rejects Zen's sync/share/integrations/EME defaults (§15).

### 3.4 Mapping: Zen concept → Tessera equivalent → gap

| Zen concept | Tessera today | Gap / decision |
|---|---|---|
| Workspaces | **Spaces** (Studio/Research/Personal; per-Space CEF contexts since R4d) — `core/mod.rs` `Space` | Core `Space.id: u64` exists (F1, id-keyed isolation) with `rename_space`; GPUI create/rename/delete Space UI still missing. Lock: planned (Hello gate, §14 S2 partial) |
| Vertical tabs | GPUI sidebar tab list (Pinned/Today rows) | Drag reorder, hover cards, unread dots, stacks/tree tabs: planned (#15–18) |
| Essentials (shared pinned, ≤12) | Pinned tabs per Space (`toggle_pinned`); GPUI "Pinned" section | Cross-Space Essentials + reset-to-pinned-URL marker: planned (#8, #11) |
| Folders incl. nested | Bookmark folders (CRUD, F14 partial); no tab folders | Tab folders + live folders: planned (#10, #17); live-folder **polling conflicts** with closed network inventory — needs explicit user endpoints + consent (§15) |
| Split view (tree, pin-as-one) | Split view done (R4b): ≤4 panes, divider drag, persists; GPUI spike minimal | Pin-split-as-one, 2×2 grid option, per-pane toolbars: planned (#19) |
| Compact mode (hover chrome) | Density Compact + collapsible sidebar; **no** hover-reveal compact, **no** fullscreen-content mode | Planned extras (#81); G1 native-popup spike proves overlay path (§14) |
| Glance / peek | None (context menu exists; no peek) | Planned (#12); needs G1-style native popup over child HWND |
| Little window | None | Planned (#13); needs multi-window refactor (#43) |
| Command palette / site search | Omnibox + suggestions (history/bookmarks/open tabs; GPUI port) | Full command bar (⌘T-style, actions, archive, site-search Tab): planned (#7, #37) |
| Library (history/media/downloads/spaces) | `tessera://history|bookmarks|downloads` pages + Settings permissions/sign-ins | Unified Library surface, media section: planned; folder UI/retention picker partial (F14) |
| Boosts (per-site CSS/JS + Zap) | Registry marks `per_site_js_css` SecuritySensitiveOptIn; **no runtime** | Backlog #34; off until confirmed; needs injection pipeline (#73 cosmetic filtering is the adblock-side analogue) |
| Mods marketplace + themes | GPUI uses Tarn Solid tokens (dark/light + 10% Space tint); density/zoom/high-contrast from legacy egui Pure Black parity | **Rejected as designed**: user CSS marketplace/wallpaper theming NOT building (impl. list). Semantic token *discipline* adopted (no raw literals) |
| Own settings window | GPUI Settings page (6 sections, §9.4 port done) | Settings search/presets done (F4); Hello-gated privacy changes planned (#55) |
| Remappable shortcuts + conflict policy | Fixed map (§7); F6 chrome↔page cycling (Tessera-only, keep) | Remapping + page-first/app-first per key: planned (#39; Magnetite model §7) |
| Space lock (Hello/PIN) | Vault lock state machine exists (S2); no Space lock UI | Planned (#52, #55) |
| Site→Space routing | None | Planned (#14) |
| Integrations hover previews (60 s poll) | None | **Rejected**: background polling + accounts vs closed inventory |
| Share / sync (cloud) | None | **Rejected** (Magnetite zero-upload share link is the adoptable alternative, §15) |
| Welcome wizard | None (first run = new tab) | **Core P0/P1 goal (§2.1):** GPUI Browser-Origin First-Run Picker (local browser existence check, preset picker, zero profile reads/network until confirmed, Feature Catalog re-entry) |
| Animations (springs/glows) | 0.16 s functional motion only; Reduce-motion → 0 | Deliberate functional restraint; Zen keyframes are reference only |

**Fit to Tessera constraints:** Zen's *information architecture* (spaces/
essentials/folders/split/compact/glance/library) maps 1:1 onto the
GPUI shell over CEF child HWNDs — with two hard limits: (1) anything
that must paint **over** a web page (glance, command palette, hover
chrome) needs the G1 native-popup mechanism, since a native child HWND
covers GPUI paint; (2) anything that **polls the network** in the
background (live folders, integrations) breaks the closed inventory and
needs explicit per-source user configuration. GPUI changes the chrome
toolkit only; the CEF seam, focus, and shutdown contracts are frozen
(`GPUI_UI_REPLICATION.md` §4).

## 4. Current UI today — same features, new framework (GPUI)

**Approach (owner, 2026-12-21):** Tessera officially uses **GPUI**
(`prototype/tessera-gpui/`, Tarn-copied UI, Zen goal direction).
**egui is deleted** (`f9f9c57`). Nothing about the product changed: every
feature, screen, setting, shortcut, dialog, and behaviour below is
**kept as the parity contract** and re-implemented on GPUI (§6 goal
spec, §14.3 closure list). Only the UI layer/framework swaps; engine,
core, storage, settings service, vault, and the CEF seam are shared
unchanged. The egui tables in §4.1 are therefore retained only as the
historical **parity record** (what "same features" meant, surface by
surface); the GPUI shell is the shipping shell.

### 4.1 Historical parity record: egui shell (`prototype/tessera-browser/src/ui/`, deleted at `f9f9c57`)

Frame order (`ui/mod.rs` `ui()`): spin → reconcile → sync → shortcuts/
omnibox → panels → reconcile → sync → title. Content rect is **not** a
`CentralPanel` over the page — page clicks must reach CEF (`ui/content.rs`
root-rect scope pattern). One native child HWND per visible pane.

| Screen / surface | File | Behaviour today |
|---|---|---|
| Title/tab bar | `ui/titlebar.rs` | Undecorated window; drag region, dbl-click maximize, min/max/close; tab strip with close/new-tab; pinned/private/newtab icon logic |
| Toolbar | `ui/toolbar.rs` | Sidebar toggle, back/forward/reload, omnibox (select-all replace, paste-and-go, Esc restore), **trust indicator** (lock/HTTP), autocomplete dropdown (history/bookmarks), bookmark star |
| Sidebar | `ui/sidebar.rs` | Collapsible (`Ctrl+B`); Spaces with live counts; Library links (bookmarks/history/downloads); engine row; Local profile footer |
| Content / panes | `ui/content.rs` (`split_rects`, `split_interactions`) | CEF child per pane; split dividers draggable; shell error page (kind-classified, retry) when typed load fails — never sent to engine |
| New tab | `content.rs` `newtab_page` | shell-drawn (egui-era); omnibox-style search field, Space links, honest engine footer |
| Settings | `content.rs` `settings_page` (+ `settings_section_body`) | Sections: Appearance (density, UI zoom 0.8–2.0 steps, reduce motion, language), Performance (memory saver, never-sleep-pinned), Privacy (all enforced toggles, network inventory table, history retention, saved sign-ins + CSV import/export, site-permissions dashboard w/ instant revoke + JSON export, change-history log, default-browser status, codec disclosure), Extensions (honest not-implemented), Engine, About. Preset search (F4), per-section reset, import/export preview, auto-save |
| History | `content.rs` `history_page` | Search (FTS5), retention pruning, per-site clear; folder UI + retention picker still pending (F14 partial) |
| Bookmarks | `content.rs` `bookmarks_page` | Grouped list, folders CRUD, move-to (partial — see F14) |
| Downloads | `content.rs` `downloads_page` | Rows with progress, pause/resume/cancel, open-folder (full `%SystemRoot%` path), remove/clear-finished; risky-type confirmation (R0) |
| Engine page | `content.rs` `engine_page`, `pending_page` | Backend/version/switch state; `tessera://engine-pending` only for legacy links |
| Modals (single owner, F10) | `ui/mod.rs` paint fns | JS dialogs (alert/confirm/prompt/beforeunload — child hidden + explicit focus hand-back), permission prompts (allow-once/temp/always/block), external-protocol consent (exact URL + target app, Block primary), custom context menu (nav/pin/split/link/image/edit + sign-in fill/generate/save), toasts (bottom-right, no fake counts) |
| Find / zoom / print | `ui/mod.rs` | Ctrl+F find bar with counts; per-tab zoom steps; CEF print flow |

### 4.2 Official shell: GPUI Tarn-copy shell (`prototype/tessera-gpui/`)

`src/shell/` modules (split at `9439a54`: `mod.rs` 3,971 lines state/actions/helpers/tests + `sidebar.rs` 685, `pages.rs` 1,155, `dialogs.rs` 156, `find.rs` 90, `toasts.rs` 63, `toolbar.rs` 57) + `src/theme.rs` (Tarn Solid tokens:
dark `#0f141b` backdrop etc., metrics toolbar 46 / sidebar 256+6 margin /
row 30 / radii 6·9·12·14·16) + `src/tarn_icon.rs` (Tarn icon macro) +
`src/assets.rs`. Reference-only snapshots (never compiled): `reference/
tarn-ui/` (126 files: Tarn `crates/ui` + window-shell files; brand/AI/sync/
extensions excluded). The former `reference/orbit-ui/ (removed 2026-12-21)` snapshot (11 files) was removed in the 2026-12-21 Tier-2 cleanup; recoverable from git history.

Live layout: floating sidebar card (toggle/title/new-tab, Pinned/Today
30 px rows with initial avatars, footer downloads toggle + Space dots +
profile avatar), classic toolbar (nav left, centred origin chip ≤560 px
with shield/host/star, actions right), page card on the `page` token,
Space tint = sidebar ground mixed 10% toward the Space colour. All
§8–10 behaviour preserved underneath (engine bridge, focus/bounds,
prompt queue, find, toasts, downloads, suggestions).

**Proven live:** window + CEF child load of https pages, submit/back/
reload, resize tracking (exact delta), Space switch, clean WM_CLOSE
shutdown with zero orphans, single-instance parity.
**Still to prove live (tracked work items, §14.3 — the GPUI decision
stands regardless):** Forward enablement (session-URL sync gap), tab
create/close live, CJK IME, page-click→typing focus handoff, live
dialogs over the child, sandbox bundle mode, 150% DPI. Full table +
§9.3 closure steps: §14 / `GPUI_UI_REPLICATION.md` §8–9. Deviations from
literal Tarn: Solid instead of Liquid Glass (gpui-kit lacks
`paint_glass`), gpui-kit `Input` instead of Tarn's copied text input,
initial avatars instead of favicons (Session carries none).

**Split done (`9439a54`):** the former 6,082-line `src/shell.rs` is now
`src/shell/` (see above) — a byte-audited zero-behaviour move; the §9.4
parity slices (Settings, Library, Downloads, Split, New Tab) already
landed on GPUI before it.

### 4.3 Design systems side by side

| Aspect | egui (deleted `f9f9c57`) | GPUI (only shell, Tarn) | Zen (goal reference) |
|---|---|---|---|
| Palette | Pure Black neutrals only (`theme.rs` `pure_black()`) | Tarn Solid DARK/LIGHT `Tokens`, accent `#336ccdff`/`#2563c4ff`, Space tints | Accent-from-page/system, gradients allowed |
| Type | Geist Regular/Medium/SemiBold + Mono (bundled OFL) | `gpui-kit` fonts (Tarn type scale 17/13/12/11 — verify Geist inclusion, §14.4) | Firefox/system + Zen fonts |
| Icons | Lucide (`egui-lucide`) | Tarn SVG glyphs (37 embedded) | Firefox/Zen icon set |
| Motion | 0.16 s / 0 s reduce | Tarn `motion.rs`/`glide.rs` (reference) | Springs, 250–400 ms feature anims |
| Density | Comfortable 46/42/236 vs Compact 38/36/212 | Fixed Tarn metrics | Compact mode (hover chrome) |

## 5. Complete feature catalogue

Status key: **done** = ships + tested · **partial** = ships with documented
gap · **planned** = designed, not built · **blocked** = needs upstream/
owner/hardware · **NOT** = explicitly not building. Sources abbreviated;
full paths in §16.

### 5.1 Tabs, Spaces, lifecycle

| Feature | What | Status | Source |
|---|---|---|---|
| Spaces (Studio/Research/Personal) | Sidebar containers, live counts, switch by click/keys | done | `core/mod.rs`, `README.md` |
| Per-Space isolation | Non-legacy Spaces get own CEF request contexts + Space-scoped permission keys; Studio = legacy global | done (R4d) | `CONTEXT.md`, `engine/cef/contexts.rs` |
| Tabs create/switch/close/reopen | `+`, X, Ctrl+T/W, Ctrl+Tab cycle; per-tab history stacks | done | `core/mod.rs` |
| Pinned tabs | Pin/unpin, indicators | done | `core/mod.rs` `toggle_pinned` |
| Essentials (shared pinned ≤12) | Zen model (shared across Spaces, persists) | planned | impl. list #11 |
| Pinned reset-to-home + wandered marker | "Back to Pinned URL" | planned | #8 |
| Today tabs + auto-archive window | 12 h–30 d choice; searchable archive, 1-click restore | partial (archive/discard core done; window UX pending) | #9, R4a |
| Archive on close + Recently-closed | Closed Today tabs → searchable rows; groups restore together | done | R4a, `core/storage.rs` archive table |
| Freeze/discard (memory saver) | Idle tabs discarded (browser closed, tab kept); audible/pinned/split/private exempt; activity protected (always-on invariant) | done (R4a) | `core/mod.rs` `TabLifecycle`, Performance modes |
| Split view | ≤4 panes, divider drag, persists across restarts (id remapping); clears on Space switch / close-to-one | done (R4b) | `core/mod.rs` `SplitTree` |
| Split polish (pin-as-one, swap, 2×2, expand, open-in-split) | Zen/Magnetite parity | planned | #19 |
| Tab folders (nested, icons) | Group tabs in sidebar folders | planned | #10 |
| Live folders (RSS/GitHub/REST) | Auto-updating folders, user-configured sources only | planned | #17, Zen spec `docs/live-folders-specs.md` |
| Command bar / quick switcher | Search tabs/archive/history/bookmarks/actions, learned ranking | planned (omnibox suggestions are the seed) | #7 |
| Glance/Peek | Shift-click preview pop-over; keyboard preview | planned (needs G1 popups) | #12 |
| Little windows | Mini-window for external links, remembers size | planned (needs #43) | #13 |
| Site→Space routing (Air Traffic Control) | Domain rules → Space/profile | planned | #14 |
| Tab search + MRU Ctrl+Tab + cross-Space switcher | With previews | planned | #15 |
| Drag reorder / drag-to-split / drag-out | Sidebar-internal drags now; window moves need #43 | partial/planned | #16 |
| Duplicate detection, mute (per-tab/global), hover cards, unread dots, sleeping fade | — | planned | #18 |
| Multi-window | Tracked windows; unlocks tab moves, PiP windows, on-top | planned (big, last) | #43 |
| New private tab/window | Ephemeral context; writes nothing (F21 writer audit) | done (tabs); locked private windows planned (#28) | R1, `PRIVACY.md` |

### 5.2 Navigation, omnibox, pages

| Feature | What | Status | Source |
|---|---|---|---|
| Omnibox parse + submit | URL/search/bare-domain/internal `tessera://`; select-all replace, paste-and-go, Esc restore | done | `core/mod.rs` `parse_omnibox` |
| Omnibox suggestions | History/bookmarks caches (read-only open) + open-tab matches; private tabs get none | done | #F8 partial (dropdown pixels pending), GPUI port |
| Trust UI | Lock indicator, HTTP warning, cert details (Denied-host memory, `OnBeforeBrowse` cancel) | partial | F8, #61 |
| Search engines | Single fixed DuckDuckGo template (`settings.rs` `search_template`) | done (minimal) | `README.md` |
| Bangs + custom engines, per-Space engine, paste-and-search | — | planned | #37 |
| Tracking-param stripping (+copy-link clean) | Curated list (`fbclid/gclid/msclkid/pk_campaign/utm_*/mtm_*`), exceptions, breakage report | planned | #23; Magnetite `links.rs` pattern |
| Find in page | Ctrl+F bar, live counts, Enter=next, Esc/close stops | done | R2, `engine/cef/handlers.rs` |
| Zoom | Per-tab steps (Ctrl ±/0), toast; per-site memory option planned | done / planned opt. | #84 |
| Scheme allowlist | `http/https/file/data/blob/about` navigations; others gated | done | R2 |
| HTTPS-first | `http://` main-frame upgrade before load (enforced) | done (R6) | `engine/cef/request.rs` |
| Back/forward/reload/stop | Per-tab stacks; reload scroll reset (CEF preserve-scroll trap) | done | MISTAKES 33, 38 |
| Error pages | DNS/TLS/Offline/crash classified, plain language + retry (shell-owned, never CEF) | partial (pixels pending) | F7 |
| Cert errors | Hard-block, no Proceed path shipped; honest copy | done | R0, #61 |
| Popups | Managed tabs (dedicated client per popup, opener preserved, gesture policy); never on opener's client | done (M1) | `engine/cef/popup.rs`, MISTAKES 40 |
| PDF | CEF built-in viewer | done | `README.md` |
| Reader mode | Own JS DOM extraction → shell-drawn (GPUI) page (DomDistiller absent — G4 §2) | planned | #31 |
| View-source / save-page / fullscreen | CEF defaults mostly | partial/untested | `docs/GAP_ANALYSIS.md` (dated) |

### 5.3 Library: history, bookmarks, downloads

| Feature | What | Status | Source |
|---|---|---|---|
| History (SQLite + FTS5) | Visits at sync-commit point; dedupe; retention 7/30/90 d/keep-all; never-remember hosts; per-site clear + FTS rebuild | done core; retention picker UI partial | F14, `core/storage.rs` |
| Bookmarks | CRUD, folders table, grouped list, move-to; export HTML/JSON planned | partial | F14 |
| Downloads | Progress, pause/resume/cancel, open-folder, remove/clear; `.crdownload` temp → rename, 0-byte cleanup, MOTW preserved (same-volume rename); risky-type Keep confirmation | done core; live-UI pixel proof pending driver | F11, #66 |
| Download depth (speed, scheduling, caps, checksums, OS toast) | — | planned | #41 |
| Accelerated downloads (segmented) | downloadcraft journal design for large plain GETs only | planned (optional) | #74 |
| Library unified surface | Zen/Magnetite Library page (history/media/downloads/spaces) | planned | §3.4 |

### 5.4 Settings, permissions, privacy UI

| Feature | What | Status | Source |
|---|---|---|---|
| Settings service + sealing | Single writer path; change log (200 cap, local-only); `.trusted` copy + HMAC-SHA256 `.seal` under DPAPI key; external edit → trusted wins + notice (F3) | done | `core/settings.rs` |
| Presets + search | Simple/Standard/Everything over `FEATURES` registry; security-sensitive stays off in all presets; deterministic tests (F4) | done | `core/settings.rs` |
| Per-section reset, export/import preview, safe-mode flag | `--safe-mode` (software render; extensions/CSS N/A today) | done | F4 |
| Permissions dashboard | SQLite source of truth (exportable JSON); ask-first default; temporary grants w/ expiry; instant revoke; Space-scoped keys; kinds: camera/mic/location/notifications/clipboard/screen/MIDI/USB/BT/serial/HID/fs/motion/autoplay (enum, never page text) | partial (in-use chips: no CEF callback) | F15, #63 |
| Permission prompts | Allow once / temporary / always / block; Enter/Esc deny without storing | done | M1, `engine/cef/permission.rs` |
| Saved sign-ins (vault UI) | List/remove/clear-all; Hello-gated CSV export to clipboard (plaintext warning); import seals per exact origin, skips bad rows; formats: Tessera/Chrome/Edge/Firefox/Bitwarden/1Password | done (UI) | F9/F23, `core/csv.rs` |
| Network inventory | `NETWORK_ENDPOINTS` table rendered in Privacy settings; every `https://` literal audited (S5) | done | `core/network.rs`, `PRIVACY.md` |
| Default-browser status | Detection-only (UserChoice ProgID read); never registers silently | done | S6, `core/protocol.rs` |
| Privacy report widget | Local counters (blocked/upgrades), per-site view | planned (data exists) | #24 |
| Cookie-banner/social blocking, custom lists | Filter rules + toggles; user list URL/file | planned | #25, #30 |
| Wayback prompt on 404 | User-initiated lookup only | planned | #27 |
| DoH + proxy settings | Provider choice, fallback visibility; system/custom + per-Space proxy | planned | #29 |
| Hello-gated privacy changes | Search engine/startup/download folder/toggles behind Hello/PIN confirm | planned (vault Hello gate done; settings gate not) | #55, S4 blocked-human |

### 5.5 Credentials, identity

| Feature | What | Status | Source |
|---|---|---|---|
| Vault sealing | DPAPI per-user seal (`TSVAULT1` blob), exact-origin match, HTTP-auth fill | done (R6) | `core/vault.rs`, KB doc 17 |
| Hello consent gate | Export/read paths require Windows Hello; denied → toast, nothing exported | done | `ui/content.rs`, `vault::platform` |
| Vault auto-lock | Locked by default; workstation-lock + idle-timeout state machine (S2) | partial (live lock untested — needs human) | `core/vault.rs` `VaultLock` |
| Capture-on-submit + autofill UI | Save-prompt harvest exists in shell (`harvest_sign_in_for_save`); in-page fill UI incomplete | partial | `CONTEXT.md` known partials |
| Password generator | Context-menu generate+fill | done | F9 |
| WebAuthn / passkeys | Platform authenticator via Hello; keys in Windows Credential Manager (never SQLite) | **blocked** — no CEF hook in pinned bindings (G4 §1) | #40, #91 |
| Password manager extensions | Bitwarden/1Password etc. | **NOT possible** (no runtime) — CSV import instead | F23 |

### 5.6 Platform, accessibility, media, release

| Feature | What | Status | Source |
|---|---|---|---|
| Spellcheck | Host APIs exist (`replace_misspelling`); no enable switch/dictionary path in bindings | partial/blocked | G4 §6, #22 |
| i18n (shell strings) | Key→text tables; en + de built-in; unknown → en → key (F20 groundwork; most shell strings not yet migrated) | partial | `core/i18n.rs` |
| Accessibility | Named controls, focus rings, UI zoom, high-contrast following, reduce motion; **no page AccessKit tree** (version skew); Narrator/NVDA unrun | partial/blocked-human | F5, #95 |
| IME / 150% scaling / Win10 / multi-monitor | Unverified (needs hardware+human) | blocked | F6, `docs/WINDOWS.md` |
| Media | Open codecs only (VP9/AV1/Opus/WebM as CEF provides); H.264/AAC strings present, **live decode unverified** (G2) | partial | `docs/research/G2_CODEC_VERIFICATION.md` |
| Widevine/DRM | No CDM bundled, no license; inquiry only; "open in default browser" (user-initiated) for blocked media | **NOT building** | #5, G2 |
| PiP / media keys (SMTC) | Pop-out video; global play-pause + browser mute | planned | #32, #47 |
| Reader/Read-aloud (SAPI) | Local voices only, no cloud TTS/AI | planned | #31 |
| Print | CEF print flow (Ctrl+P) | done | R2 |
| DevTools | `show_dev_tools` + CDP 9222 **only** under `TESSERA_DEVTOOLS=1`; window unproven (**no `devtools_resources.pak`** in distribution — confirm whether absent from pinned CEF archive or omitted by packaging) | partial/blocked | F18, G4 §5 |
| CDP E2E harness | chromiumoxide `connect()` (dev-only dep) planned; no client yet | planned | #45, `SUBSYSTEM_INTEGRATION.md` §2 |
| OSR thumbnails | Classic OSR present; windowed stays default; thumbnails only if measured | planned (measured-first) | #75, G4 §7 |
| Installer / signing / updater | NSIS/WiX config exists (`Packager.toml`, no MSIX v1); **unsigned**; Ed25519 manifest + SHA-256/size verify designed | blocked (R7, owner-held keys) | #54, #92, `docs/RELEASE.md` |
| Crash reporting | Local-only dumps, `crash_reporter.cfg` no ServerURL; redaction helpers; `can_upload` permanently false (S8) | done | `core/crash.rs`, `PRIVACY.md` |
| Sync / accounts | — | **NOT building** (folder-encrypted opt-in is a *decision* item #44, spec-first) | impl. list |
| Extensions (Chrome/MV3, Firefox) | Spike-first; pinned CEF exposes **no** loading API (G4 §4) | **blocked/NOT promised** | #90 |
| AI features / agent bridge | — | **NOT building** (Magnetite ADR-0014 agent bridge withdrawn upstream too) | §15 |
| System-engine pages (WebView2/WebKit) | Magnetite ADR-0015 pattern | **NOT building** (CEF-only + Widevine conflict) | §15 |

## 6. Screen-by-screen UI spec for the goal

Derived from Zen (§3) + Tarn GPUI shell (§4.2) + Magnetite specs (`docs/research/magnetite/spec/` (removed 2026-12-21; recoverable from git history)). **Same features, GPUI framework** (owner decision): every row below is implemented on GPUI; egui wording marks the deleted reference implementation where it survives in prose. "Goal" = Zen-paradigm layout on Tessera's CEF child-HWND seam. States shorthand: D=default, H=hover, F=focused, Dis=disabled.

| Screen | Purpose / layout | Controls & states | Keyboard |
|---|---|---|---|
| Window frame | One undecorated window; Tarn floating sidebar card + 46 px toolbar (GPUI); the deleted egui merged title/tab bar was the parity reference | Drag region, dbl-click maximize, min/max/close; sidebar toggle in header. D/H/Focus-ring visible; Dis n/a | F6 cycles chrome→page→chrome |
| Sidebar — Spaces | Left rail on the floating card: footer space dots (current = 16×6 pill in Space colour — GPUI/Tarn era; the deleted egui shell was grayscale Pure Black), counts in header title | Click dot switches; per-Space tint = sidebar ground mixed 10% toward Space colour. Add-space planned | Planned: space keys (Magnetite model) |
| Sidebar — tabs | Pinned section, Today section, folders (goal), archive entry | 30 px rows (Tarn GPUI; the deleted egui shell used 34·28 px rows); active=elevated+Medium, close X always-visible on active, hover on inactive; shrink 40 px min + `+N` overflow; private/pinned/audible badges by icon+text, never colour alone | Ctrl+Tab/⇧ cycle; (goal) Ctrl+1..9 tab-by-place |
| Sidebar — collapsible/compact | Collapsible (`Ctrl+B`, both shells); goal compact = hover-reveal chrome (Zen) over native popup layer | Collapsed rail vs expanded 256 px card (GPUI/Tarn); legacy 236/212 px reference; compact timers Zen defaults (§3) | `Ctrl+B`; Zen: `Ctrl+S` compact, `Ctrl+Alt+S` show sidebar |
| Toolbar / omnibox | Nav left, centred origin chip ≤560 px with shield/host/star (Tarn GPUI; the deleted egui flat omnibox was the behaviour reference), actions right | Back/Fwd/Reload (Dis when no history), trust lock/HTTP icon+word, host-only display (Magnetite site-controls), star bookmark, find/zoom/menu entries. Editing: select-all, paste replaces, Esc restores tab URL; suggestions panel (history/bookmarks/tabs; none for private) | Ctrl+L focus; Enter submit; Esc restore/close find |
| Content / split | CEF child HWND per visible pane over content rect (`page` token, GPUI) — seam unchanged by the swap | Single pane D; split ≤4 panes w/ draggable dividers, focus ring on focused pane; internal `tessera://` pages shell-drawn (GPUI; the deleted egui shell was the reference), never CEF | F6 pane cycle; (goal) Zen split keys §7 |
| New tab | Shell-drawn page (GPUI): search field, Space links, honest engine footer (no fake topsites/ads — Zen newtab ads OFF as precedent) | Empty-quiet state; search submit → DDG template (fixed today) | Type-to-search (planned); Ctrl+L |
| Settings | Own window/page (Zen model; GPUI parity slice §9.4 — same sections/behaviour as the deleted egui page): Appearance, Performance, Privacy, Extensions(honest), Engine, About + search/presets | Toggle rows = real off states or labelled policy-only; Dis + reason text; destructive = confirm/modal or undo; narrow-window stacking (Magnetite <720 pt rule) | Ctrl+, open; Settings search focus |
| History / Bookmarks / Downloads (Library) | Goal: one Library surface (Zen/Magnetite); today separate `tessera://` pages | Search field, retention picker, per-site clear (history); folders CRUD + move-to (bookmarks); progress rows w/ pause/resume/cancel/open-folder/remove (downloads). Empty states name next action | Ctrl+D bookmark toggle |
| Permissions + sign-ins (in Settings→Privacy) | Dashboard of stored decisions; vault list | Revoke instant (DB+cache); temporary-grant expiry shown; export JSON; sign-in Remove/Clear-all; CSV export Hello-gated + plaintext warning, import preview/seal | — (buttons; Esc closes dialogs) |
| Engine / About | Status rows: backend, CEF/Chromium version, sandbox/GPU state, switch state, path/platform | Read-only; limits copy must match attached engine (update all surfaces together) | — |
| Find bar | Floating bar (GPUI strip under toolbar; the deleted egui shell put it beside the toolbar) | Input + match count + prev/next/close; live search on typing | Ctrl+F open, Enter next, Esc close+stop |
| JS dialogs / permission / protocol prompts | **Single modal owner** (F10 counter); child hidden + explicit focus hand-back (MISTAKES 41); spike: non-modal strip (M6 deferral) | Alert/Confirm/Prompt(+text)/BeforeUnload; permission: once/temp/always/block; protocol: exact URL+app, Block primary, only `mailto/tel/webcal` offerable | Enter/Esc per kind; prompt text entry (spike gap M5) |
| Context menu | Custom shell menu (page HWND can't be covered — menu lives in chrome or child hidden) | Back/Fwd/Reload, Pin, Split, Copy link/address, View-source/Inspect policy, media, edit, sign-in fill/generate/save rows | Menu keys; Esc dismiss (Dismiss = cancel, never cmd 0) |
| Toasts | Capped strip under toolbar (GPUI/Tarn pattern; the deleted egui shell anchored it bottom-right) | Info/Warning/Error by icon+border+text; download-complete earns toast; manual dismiss; auto-expire | — |
| Glance / command overlay (GOAL, not built) | Zen Glance preview + command palette **must** use G1 native popup (`overlay_spike.rs` pattern: layered `WS_POPUP`, own thread) — no shell framework can paint over the child HWND | Preview w/o tab creation; expand-to-tab; palette ranked classes (Magnetite command-bar ≤30) | Zen: Shift-click glance, Ctrl+O expand; Magnetite: Shift+Enter peek, Cmd+Enter new tab |
| Welcome / first start (GOAL, §2.1) | Reads zero profiles & contacts zero endpoints until choices made; local existence check for installed browsers only | Two paths: *Coming from <browser>* feature pack (optional separate read-only import preview) or direct preset (*Calm / Balanced / Workspace / Privacy-First / Everything* — security-sensitive always off). Only built features offered; abandonment writes nothing; re-runnable from Settings → Feature Catalog | Keyboard nav + Esc skips to Calm/Balanced defaults |

## 7. Keyboard shortcut map

### 7.1 Tessera shortcut contract (verified in `ui/mod.rs` `handle_shortcuts` + engine-forwarded `ShellShortcut`s — parity reference for the GPUI shell; same keys kept)

| Key | Action | Key | Action |
|---|---|---|---|
| Ctrl+T | New tab | Ctrl+W | Close tab |
| Ctrl+L | Focus omnibox (select-all) | Ctrl+B | Toggle sidebar |
| Ctrl+, | Settings | Ctrl+R / F5 | Reload (scroll reset) |
| Ctrl+Tab / Ctrl+Shift+Tab | Next/prev tab | Alt+Left / Alt+Right | Back / forward |
| Ctrl+D | Bookmark toggle (private: refused+toast) | Ctrl+F / Esc | Find open / close find |
| Ctrl+=/+/−/0 | Zoom in/out/reset (per-tab) | Ctrl+P | Print |
| Ctrl+Shift+N | New private tab | F6 / Shift+F6 | Cycle chrome→page→chrome |
| Esc | Omnibox restore / dismiss modal per owner | Page-focused keys | Forwarded as `ShellShortcut` — never swallowed in page |

### 7.2 Zen goal map (`src/browser/base/content/zen-keysets.inc.xhtml`; `accel`=Ctrl on Windows)

| Key | Action | Key | Action |
|---|---|---|---|
| Ctrl+S / Ctrl+Alt+S | Compact toggle / show sidebar | Alt+1..9,0 (Win) | Workspace 1–10 switch |
| Ctrl+Alt+←/→ | Workspace back/forward | Ctrl+Shift+K | Close all unpinned tabs |
| Ctrl+Alt+G/V/H/U | Split grid/vertical/horizontal/unsplit | Ctrl+Shift+* | New empty split |
| Alt+Shift+L | Library toggle | Ctrl+O | Glance expand |
| Ctrl+Shift+D | Toggle pin tab | Ctrl+Shift+N (Zen) | New unsynced window (Tessera: private tab — **conflict, keep Tessera**) |
| Ctrl+Shift+C / Ctrl+Alt+Shift+C | Copy URL / copy as Markdown | Alt+L (Win) / Ctrl+Alt+N (Mac) | Little window (global) |
| (unbound <key> slots) | Workspace create, sidebar toggle, pinned reset, duplicate tab, rename tab | CustomKeys | `about:keyboard` remapping; conflict policy zen/website/ask per key; repeats blocked 3 s |

### 7.3 Magnetite model (adopt-pattern, `docs/research/magnetite/spec/shortcuts.md` (removed 2026-12-21; recoverable from git history))

Everything rebindable except fixed set (quit/copy/paste/undo, reload/back/fwd/zoom, `Cmd+1..9` tab-by-place, `Ctrl+1..9` space-by-place, F12, peek-internal keys); capture-mode rebinding (20 s timeout, steals keys while waiting); conflict prompt "Use here" transfers chord; **who-gets-first** per shortcut ("App first" vs "Page first", deviation shown in accent — Tessera: neutral marker) + per-site "Site's shortcuts first" override; per-space global keys; global quick-search `Ctrl+Alt+Space` (Win). Tarn reference code (`reference/tarn-ui/src/app/*`, `ui/controls.rs`) contains key handling but **no canonical shortcut table was extracted — unverified gap**; do not invent Tarn chords.

**Tessera rule carried over:** page-first-chance keys preserved (remapping backlog #39); F6 focus cycling is Tessera-only (Magnetite lacks it — window-per-page model) and must survive any GPUI port.

## 8. Settings catalogue

Store: `settings.json` schema v2 + seal trio + change log (§9). Defaults from `core/settings.rs` `Default` impls; every user toggle must appear in `FEATURES` registry (unit-tested).

| Setting (id) | Default | Class / notes |
|---|---|---|
| `density` (appearance) | Comfortable (46/42/236) | Optional; Compact = 38/36/212 |
| `reduce_motion` | off (0.16 s) | Optional; on → 0.0 s |
| `language` | `"en"` | Optional; en/de tables today (F20 partial) |
| `ui_zoom` | 1.0, snapped to [0.8,0.9,1.0,1.1,1.25,1.5,2.0] | Optional (shell zoom ≠ page zoom) |
| `memory_saver` (performance) | Balanced (Relaxed/Balanced/Aggressive) | Optional, **enforced** (discard/archive policy) |
| `protect_activity` | always `true` (sanitize forces) | CoreInvariant — never toggleable |
| `never_sleep_pinned` | on | Optional, enforced |
| `block_ads_trackers` | on | Optional, **enforced** (bundled EasyList, observable counter) |
| `block_third_party_cookies` | on | Optional, enforced (save+send) |
| `https_first` | on | Optional, enforced (`OnBeforeBrowse` upgrade) |
| `block_fingerprinting` | on | Optional, enforced (reduction only, §10) |
| `crash_reporting` | off | Compat field; S8 local-only — no upload exists |
| `history_retention` | Days30 (7/30/90/KeepAll) | Optional, enforced pruning |
| `sandbox`, `cert_validation`, `update_signatures` | — | CoreInvariant registry rows (no settings field; budget/layout facts) |
| `devtools` | env-only `TESSERA_DEVTOOLS=1` | SecuritySensitiveOptIn (registry only) |
| `per_site_js_css` (Boosts) | off, no runtime | SecuritySensitiveOptIn (registry only) |
| `credential_capture` | Hello-gated flows | SecuritySensitiveOptIn (registry only) |
| Presets Simple/Standard/Everything | Standard = defaults | Simple: Compact+Relaxed; Everything: Aggressive saver. Security-sensitive stays off in **all** presets |

Zen-preference analogues worth mirroring as Tessera settings when built: essentials max (12), folder search, glance activation modifier/durations, split min-resize, compact timers, workspace switch animation (250 ms). Zen prefs that stay **rejected**: sync*, share.*, integrations.*, `media.eme.enabled`, watermark, syncable prefs (see §15).

## 9. Data & storage model

| Store | Path / shape | Rules |
|---|---|---|
| Settings | `%APPDATA%\Tessera\settings.json` (v2) + `settings.json.trusted` + `settings.json.seal` + `settings.sealkey` (DPAPI-sealed 32-byte key) + change-log JSON (cap 200) | Tolerant load (missing→defaults, corrupt→defaults+notice, never panic); atomic temp+rename save; seal verified **before** trust — mismatch keeps trusted copy + notice; all writes via one service (F3) |
| Profile DB | `%APPDATA%\Tessera\profile.db` SQLite WAL, `PRAGMA foreign_keys=ON`, `PRAGMA user_version` migrations (backup-before-migrate, `quick_check`, corrupt→quarantine fallback, never crash-loop — F12) | Main/winit thread only; CEF callbacks never touch DB (post via `SharedState`/waker); `wal_checkpoint(PASSIVE)` + `PRAGMA optimize` at open. **Code truth: `SCHEMA_VERSION = 7` in `core/storage.rs`; CONTEXT/README say v4 — drift flagged (§14.4)** |
| Tables (v7) | `visits` (+FTS5), `bookmarks` + `bookmark_folders`, `downloads`, `permissions(host,kind,granted_mask,denied_mask,expires…)`, `session` blob + `session_backups` rotated, `archive`, `meta` (incl. `clean_exit` crash marker), `credentials` (sealed blobs) | Visits recorded at sync-commit point only (not `on_address_change`); reload/redirect collapse; never-remember hosts skipped; private tabs excluded from **every** writer (F21 enumeration test) |
| Session blob | Whole-session JSON (Spaces, tabs incl. per-tab history+index, split tree, active) | Debounced ~500 ms after mutation + flush on clean shutdown; restore = all tabs **discarded**, active loads only (F13 policy); crash (`clean_exit=0`) → restore + "recovered" notice; split ids remapped |
| Vault | Sealed blobs in `credentials` table; format `TSVAULT1` v1 (header+nonce placeholder+ciphertext) | DPAPI per-user (other local users only — **not** same-user malware/offline theft); exact-origin fill; Hello gate on export/read; auto-lock (§5.5). Note: `vault.rs` header comment still describes pre-wiring state — drift (§14.4) |
| CSV credentials | `core/csv.rs` RFC-4180 hand-rolled (no new dep) | Export = `name,origin,username,password` CRLF to clipboard (plaintext warning); import auto-detects Chrome/Edge/Firefox/Bitwarden/1Password headers, skips non-login rows |
| CEF-owned state | Cookies/localStorage/IndexedDB/cache/certs/HSTS under `%LOCALAPPDATA%\Tessera\cef-cache` | Clearable as unit (`DeleteCookies/ClearHttpCache/ClearCertificateExceptions/ClearHttpAuthCredentials/CloseAllConnections` — #62); per-Space request contexts (R4d) + space-scoped permission keys; ephemeral context for private |
| Retention | History 7/30/90/keep-all; session backups rotated; archive searchable | No silent expiry invented — explicit user clear actions with ranges |

**Immutable Space IDs — done in core (F1):** `Space.id: u64` is persisted
and stable; CEF contexts and SQLite permission keys are id-keyed
(`id:<n>`), so `rename_space` is free. Remaining before Space rename UI,
Space lock, or site→Space routing: the GPUI create/rename/delete +
icon UI (step 5), not a data-model change.

## 10. Privacy / security rules

**Network allowlist (closed inventory — `core/network.rs`, `PRIVACY.md`):**

| Traffic | State |
|---|---|
| Web pages via CEF | Live (user browsing only) |
| Address-bar search | Live on submit only (DuckDuckGo template; query text) |
| Weekly version-only update check | **Not implemented** — sends nothing today |
| Filter-list refresh | **Not implemented** — bundled EasyList snapshot local only |
| Safe Browsing | **None** (owner G5: no lookups, no shipped list) |
| Crash reports | **Local-only** (owner S8: no server; dumps stay local; redaction helpers only) |
| Telemetry/analytics | None — verified (no SDK/ping/identifier) |

Method (S5): every `https://` literal in `src/` audited; only DDG template + fixtures. `remote_debugging_port=0` unless `TESSERA_DEVTOOLS=1`.

| Control | Rule |
|---|---|
| Ad/tracker blocking | `adblock-rust` 0.13.7 (`default-features=false` + embedded-domain-resolver + full-regex; **not** single-thread) in resource handler; real session counter; cosmetic/scriptlet injection is Tessera-side JS (CEF has no CSS API — #73) |
| Third-party cookies | Blocked save+send (enforced); per-site allowlist/bar UX planned (#63/Magnetite pattern) |
| HTTPS-first | Enforced upgrade; cert errors hard-block (no Proceed shipped — honest interstitial planned #61) |
| Fingerprinting | **Reduction, no randomisation** (S7): `webdriver=undefined` *(verify vs stock Chromium's `false` in `FINGERPRINT_TEST_METHOD.md`)*, languages `en-US,en` *(intentional anonymity-set constant vs UI `language` setting — confirm & document)*, concurrency 4, deviceMemory 8, canvas readback normalised — deterministic, try/catch-wrapped (`docs/FINGERPRINT_TEST_METHOD.md`). Planned opt-in: **letterboxing** (viewport snapping inside neutral margins) |
| WebRTC, Referrer & bounce tracking | Planned privacy controls (Mullvad/LibreWolf parity): WebRTC IP-leak policy (`disable_non_proxied_udp`), strict cross-origin Referrer trimming (origin-only or strip), and bounce-tracker redirect cookie/storage purging |
| Per-site Shields (anti-breakage) | Planned quick-toggle per origin: relax one individual layer (3p cookies, cosmetic filters, referrer, WebRTC) without disabling global blocking — solves the "broken site loop" switching churn |
| Space isolation exception | Non-legacy Spaces get isolated CEF request contexts (`R4d`), but **`Studio` uses the legacy global context** — account for this in cache clearing, migration, and privacy audits |
| Permissions | SQLite authoritative, ask-first default, temp grants expire, instant revoke; kinds enum-generated (never page free-text) |
| Protocol consent (S6) | Only `mailto/tel/webcal` offerable; CEF callback denies by default; prompt shows exact URL + registry target app; `Block` primary; approved launch re-validated (scheme, ≤4096, no control chars), `ShellExecuteW` verbatim |
| DLL hardening (S1) | `SetDllDirectoryW("")`, `SetDefaultDllDirectories(SYSTEM32\|APPLICATION_DIR)`, `ProcessImageLoadPolicy` (pending GPU/sandbox proof), unexpected-DLL scan+allowlist; `explorer.exe` by full `%SystemRoot%` path only |
| Job object (S3) | `KILL_ON_JOB_CLOSE\|BREAKAWAY_OK` — force-kill reaps all CEF helpers (live-verified) |
| Profile ACL + vault lock (S2) | Refuse world-writable profile dir; workstation-lock/idle auto-lock (live lock untested — human needed) |
| Single instance | Guarded (shared CEF cache corruption otherwise); GPUI carries same parity |
| Downloads safety (R0) | Risky types need explicit Keep; MOTW (`Zone.Identifier`) preserved on same-volume temp→rename; 0-byte cleanup |

## 11. Engine rules (distilled: MISTAKES 30–41 + `tessera-cef-integration`)

1. **API pin first, every process:** `api_hash(CEF_API_VERSION_LAST,0)` via `preflight()` before *any* CEF API incl. `--type=` helpers (`main.rs` first statement).
2. **UI-thread affinity:** `multi_threaded_message_loop=1`; CEF UI thread owns `Browser`/`Host`. Shell never calls CEF directly — `post_task(ThreadId::UI,…)` or mutexed `SharedState` + `UiWaker`. Callbacks: update state, wake, never block/IO/UI toolkit (GPUI).
3. **Child HWNDs:** one ALLOY windowed child per web tab, parented to GPUI (or legacy winit) HWND, physical-px rect. Show `SW_SHOWNOACTIVATE` only; hide `SW_HIDE` only (`was_hidden` no-op windowed — never call). Downloads-handler `was_hidden` gate exception noted in code.
4. **Navigation ownership (bounce bug #38):** navigate only when **session** URL changed (`last_session_url` + `should_navigate_to_session`); page navigations pulled in by sync. Frame order reconcile→sync→panels→reconcile→sync — keep.
5. **Focus:** parent-is-foreground = focused (GPUI/winit loses to child); page keys iff window focused + owner Page + no shell widget focused; in-page shell chords forwarded via `CefKeyboardHandler` as `ShellShortcut`. GPUI host seam: `Engine::host_focus_changed` (§14).
6. **Reload scroll:** `reset_scroll_on_load` + JS `scrollTo(0,0)` on main-frame `on_load_end` (Chromium preserves scroll).
7. **Tab switch ≠ close:** internal-page switch keeps browser hidden-alive (dropping wedged harness #35); mid-run close: hide `CloseTabTask` → destroy HWND in `do_close`; shutdown destroy of child inside `do_close` **deadlocks** — parent destruction owns it.
8. **Shutdown sequence (never improvise):** flush DB/session **before** wait → `do_close→1` + count → post closes → wait per-tab `do_close` → `DestroyWindow(parent)` → wait `OPEN_BROWSERS==0` → `cef::shutdown()` (main thread). 5 s fallback: log + `process::exit(0)` (skips destructors and WAL checkpoints — pre-existing; confirm flush precedes wait). **GPUI window/runtime destroy before engine shutdown**.
9. **Popups (#40):** never on opener's client; dedicated per-popup client+`SharedState`, mutate `WindowInfo` to ALLOY child, preserve `window.opener`, cancel non-gesture/bad dispositions; named-window reuse bypasses callback — verify, don't assume.
10. **Modal focus (#41):** hiding child for shell dialogs requires explicit `focus_shell()` hand-back; `apply_page_focus` excludes dialog-suspended tabs. Single modal owner (F10).
11. **Known compromises (probe before "fixing"):** plain-binary `no_sandbox=1` escape hatch (bundle = sandbox ON); `--disable-gpu` only via `TESSERA_DISABLE_GPU=1`/`--safe-mode` (GPU helper crashed in test env historically); overlays cannot paint over child (G1 native popup = path); no AccessKit page tree (version skew); IME/150% untested.
12. **Change-unsafe discipline:** new callbacks via `wrap_*_handler!` macros in `engine/cef/`; `unsafe` only in `cef.rs`/`gl_context.rs` (`#![allow(unsafe_code)]`) with `// SAFETY:`; `main.rs`/`lib.rs` `#![deny(unsafe_code)]`; update `MISTAKES.md` same session.

Handler wiring today (code): display, life-span, load, keyboard, focus, jsdialog, dialog, request, permission, download, context-menu (+popup lifespan override) — i.e. post-R0–R6 the 9 unwired handlers of `docs/GAP_ANALYSIS.md` (2026-12-18, now dated) are wired. `CEF_INTEGRATION.md` §1 ranking is likewise historical.

## 12. Architecture map

```
prototype/tessera-browser/ (shared core/engine) prototype/tessera-gpui/ (only shell)
├─ src/main.rs · lib.rs (#![deny(unsafe)]) ├─ src/main.rs (gpui-kit init, Root/window, hardening parity)
├─ (egui app.rs/gl_context.rs deleted)     ├─ src/shell/ — Tarn shell (split at 9439a54):
│                                             │   mod.rs state/actions/helpers/tests · sidebar.rs · toolbar.rs
├─ (egui theme.rs deleted at f9f9c57)       │   pages.rs · dialogs.rs · find.rs · toasts.rs
│                                           ├─ src/theme.rs — Tarn Solid DARK/LIGHT + metrics + space tint
├─ src/core/ (shared)                       ├─ src/tarn_icon.rs · assets.rs (37 glyph SVGs)
│   ├─ mod.rs Session/Space/Tab/SplitTree   ├─ reference/tarn-ui/ (126 files, NON-compiling) · reference/orbit-ui/ (removed 2026-12-21)
│   ├─ settings.rs (sealed service, F3/F4)  └─ Cargo: gpui-kit 1.0.0 + gpui 0.3.0 + tessera-browser (no-default-features)
│   ├─ storage.rs (SQLite v7, F12/F13)          vendor/gpui-platform-web stub (resolution fix)
│   ├─ vault.rs (DPAPI/Hello, S2) · csv.rs (F9/F23)
│   ├─ network.rs (S5) · protocol.rs (S6) · crash.rs (S8) · i18n.rs (F20)
├─ src/engine/ (shared)
│   ├─ mod.rs Engine facade, UiWaker (WakeSender seam), ShellShortcut events
│   ├─ cef.rs (100 KB FFI) + cef/{handlers,tasks,request,downloads,dialogs,
│   │   permission,context_menu,lifespan,creation,init,contexts,popup,network}.rs
│   ├─ cef_state.rs · focus.rs · geometry.rs · repaint.rs
├─ src/platform/ (shared: paths, single_instance, job_object, dll_hardening,
│   profile_acl, session_watch, accessibility probe)
└─ (egui ui/ deleted at f9f9c57; overlay_spike.rs G1 native popup moved with legacy shell deletion — see git history)
```

**Data flow:** CEF callbacks (UI thread) → mutexed `SharedState` → `UiWaker` → async-channel→GPUI foreground task → shell handlers (answer-by-id) → posted CEF tasks. DB/settings/vault on shell thread only. **Frozen seam:** GPUI must deliver identical events/semantics; seam changes recorded as deviations, never silent (`GPUI_UI_REPLICATION.md` §4).

**Crate-split / egui retirement — done (`f9f9c57`):** `tessera-browser` is
`core/`+`engine/`+`platform/` only (no shared-crate split); `winit`/
`glutin`/`glow`/`egui` dropped. Still open: document repo hygiene for
`reference/tarn-ui/` (126 files), and
`vendor/gpui-platform-web` (why the stub is required and which `gpui-kit`
upgrade removes it).

## 13. Build / verify / release

```powershell
# MSVC env first; clear proxy vars (see CONTEXT.md exact vcvars line)
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && set' | ForEach-Object { if ($_ -match '^([^=]+)=(.*)$') { Set-Item -Path "Env:$($Matches[1])" -Value $Matches[2] } }
$env:HTTP_PROXY=$null; $env:HTTPS_PROXY=$null; $env:ALL_PROXY=$null  # + lowercase
# 1. Official GPUI shell (first-class verification gate)
cd prototype\tessera-gpui
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline            # 53 lib tests; rerun before citing
cargo build --offline --release
# Sandbox bundle defaults to GPUI (tessera_gpui.exe); legacy names via overrides

# 2. Shared core/engine (egui shell deleted; GPUI is the only shell)
cd ..\tessera-browser
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline            # 140 #[test] in src; rerun before citing
cargo build --offline --release
powershell -File ..\scripts\bundle-sandbox.ps1 -Release
.\target\bundled-release\tessera_browser.exe   # bootstrap + client DLL (sandbox ON)
# Escape hatch (unsandboxed): cargo build --offline --no-default-features
# Isolated live check: $env:LOCALAPPDATA=<temp> before launch (never disturb user instance)
```

- Toolchain: `rust-version="1.95"` (verified 1.100.1). Sandbox bundle now defaults to GPUI (`bundle-sandbox.ps1` → `prototype/tessera-gpui/target/bundled-release/`, `tessera_gpui.exe`; legacy names via `-DllName/-ExeName` overrides). E2E harness (21 checks) lives **outside repo** at `%TEMP%\opencode\tessera-engine-test.ps1` — **risk: Windows temp cleanup can wipe it; move under `scripts/` or `tests/`** (recreate from `DEVELOPMENT_REPORT.md` §7 if lost); screenshots `docs/prototype/screenshots/01-14*.png`.
- **Release state: unsigned prototypes only** (`docs/RELEASE.md`). NSIS/WiX packaging config exists; per-user, no-admin, HKCU-only planned; MSIX deferred (#92). No signing, no public artifacts, no auto-update channel (R4/R5, owner-held keys). Update policy (internal, `SECURITY.md`): critical ≤7 d / high ≤14 d **from fixed CEF build availability**; no public SLA until pipeline rehearsed twice; missed target → published advisory. Signed-manifest design (Ed25519 + SHA-256/size, monotonic rollback — #54) unbuilt. Trademark uncleared (G3/G7).

## 14. Roadmap & gates

### 14.1 Stages (`IMPLEMENTATION_ROADMAP.md`, `README.md` roadmap table)

| Stage | Scope | Status |
|---|---|---|
| R0 Baseline honesty/safety | Certs, download policy, shutdown, single-instance, wedge fix | **Done** |
| R1 Data foundation | `profile.db`, request contexts, private mode, permissions | **Done** |
| R2 Engine hardening | Sandbox bundle, GPU-by-default, find/zoom/print, scheme allowlist | **Done** |
| R3 Core daily-driver | Adblock enforcement, downloads UI, print/drag policies | **Done** |
| R4 Tabs/memory/sessions | Discard/archive, split, session hardening, per-Space isolation | **Done** |
| R5 DevTools/testing | Env-gated DevTools + CDP groundwork | **Partial** (pak missing, no CDP client — G4 §5/F18) |
| R6 Identity/privacy depth | Vault/Hello, cookie/HTTPS/fingerprint enforcement, per-site controls | **Done thru step 10** (WebAuthn blocked G4 §1; autofill UI partial) |
| — Performance validation | 1-vs-10-tab baseline | **Deferred by owner** (before R7; no claims until measured) |
| R7 Production | Installer/MSIX, signing, updater, CI | Not started |

### 14.2 Backlog families (QA.md coverage map + G-docs)

**ID legend:** `R0–R7` roadmap stages (§14.1) · `G1–G7` gating spikes/decisions · `F*` functional QA items (`docs/QA.md`) · `S*` security/hardening items (`SECURITY.md`, `docs/QA.md`) · `P*/D*` post-gate product/decision backlog items · `M1–M6` modal/dialog/GPUI parity milestones · `#1–#95` merged backlog items (`docs/research/TESSERA_IMPLEMENTATION_LIST.md`).

| Family | State (from files) |
|---|---|
| G1 overlay spike | **PASS w/ limits** — native `WS_POPUP` over live page works; GDI/ASCII-only, click-dismiss coarse; D1 stands (`G1_OVERLAY_SPIKE.md`) |
| G2 codecs | **PARTIAL** — binary strings present; live matrix NOT MEASURED (all result channels failed); H.264/AAC = treat unsupported (`G2_CODEC_VERIFICATION.md`) |
| G3 · G5 · G6 · G7 | Referenced elsewhere (G3/G7 trademark clearance, §13; G5 no Safe Browsing, §10; G6 CEF patch cadence, §15) — no standalone status row in source snapshot |
| G4 capabilities (7 spikes) | WebAuthn FAIL/no hook · DomDistiller FAIL/absent · PWA FAIL-PARTIAL · MV3 FAIL/no API · DevTools present/pak missing (verify archive vs packaging) · spellcheck PARTIAL/no switch · accelerated-OSR FAIL-as-named (classic OSR present) |
| F2–F4 settings | **Verified** (presets, migration, seal/tamper, safe-mode) |
| F7 errors · F8 omnibox trust · F11 downloads · F14 library · F15 permissions · F16 engine state | **Partial** (tests green; pixel/live proofs pending driver/human) |
| F10 modal owner · F12 storage · F13 session · F20 i18n · F21 private audit | **Verified** |
| F5 a11y · F6 IME/Win10/scaling · F9 live-site logins · S4 Hello prompts | **Blocked-human/hardware** (recorded, never faked — `docs/QA.md`, `docs/WINDOWS.md`) |
| F17 CDP/real-site matrix | Blocked on G4 DevTools pak |
| S1 DLL · S2 ACL/vault-lock | **Partial** (unit+allowlist; live proofs pending) |
| S3 job · S5 inventory | **Verified** (force-kill live; endpoint audit) |
| P/D items | **Blocked pending owner F/S gate confirmation** (brief); file evidence: D-passkeys/D-reader/D-PWA/D-extensions per G4 summary table |

Verified 2026-12-21: grep of `#[test]` in `tessera-browser/src` finds 140, `tessera-gpui/src` 53. Always rerun (§13).

### 14.3 GPUI parity closure list (`GPUI_UI_REPLICATION.md` §9.3 — owner decision 2026-12-21: GPUI is the final official shell; these are tracked work items, not a go/no-go gate)

**Suggested next 5 actions (highest leverage first):**
1. Fix **Forward/session-URL sync** (#1 below) and add a regression test.
2. Build the GPUI create/rename/delete Space UI on the existing immutable `Space.id: u64` (§9; core done, UI is step 5).
3. ~~Prove **GPUI sandbox bundling**~~ — done: `RunWinMain` + `bundle-sandbox.ps1` defaults flipped (`0badbe1`), bundle assembles/launches.
4. ~~Split `shell.rs`~~ — done at `9439a54` (`src/shell/` modules; §4.2).
5. Commit `%TEMP%\opencode\tessera-engine-test.ps1` into `scripts/` or `tests/` (§13) and fix stale doc/copy drifts (§14.4).

0. Host-focus seam wired ✓; remaining: live page-click typing proof (gate item 3 stays PARTIAL). M6: background-tab prompts must not steal focus; strip must become modal.
1. Forward/session-URL sync: diagnose, per-frame sync parity, regression test, live submit→Back→Forward→Back.
2. Tab create/switch/close live (child count/bounds, no orphans).
3. CJK IME live (real TIP; driver typing cannot prove).
4. Page-click focus with OS-level input (driver cannot click native child).
5. Live dialogs end-to-end (alert→permission; `prompt()` text entry M5 gap).
6. ~~Sandbox bundle decision~~ — done (`0badbe1`); one live bundle-mode launch recorded.
7. Driver-quit graceful shutdown (or accepted WM_CLOSE-only limitation named) + 150% DPI re-check.

Plus the §9.4 parity slices (settings/downloads/bookmarks/history/newtab/dialogs/split/find/zoom/a11y) — **done on GPUI** before egui removal (`f9f9c57`); there is no egui left in-tree.

### 14.4 Known doc–code drifts (trust code when they conflict)

- DB schema: code truth `core/storage.rs` `SCHEMA_VERSION = 8` (corrected 2026-12-21; CONTEXT/README agree).
- `core/vault.rs` header still says "not yet wired / no DPAPI FFI"; seal/unseal + Hello flows are wired (`ui/content.rs` F9 paths) — header is stale.
- Engine-page copy (`shell/pages.rs` `render_engine_page`, ex-`ui/content.rs`): verify the "Current limits" wording matches the attached GPUI/CEF engine (sandbox ON in bundle, memory saver + blocking implemented) — fix when next touching shell copy.
- `docs/GAP_ANALYSIS.md` + `CEF_INTEGRATION.md` handler tables are 2026-12-18 snapshots (pre-R0 wiring) — historical.
- KB docs 01–17 & ADR-0001/0002 are Servo-era history; CEF supersession lives in `CONTEXT.md` + `ENGINE_COMPARISON.md` (KB index banner needed per GAP §5).
- Shell-era drift (2026-12-21): `docs/research/GPUI_UI_REPLICATION.md` §9 still records the pre-decision "CONDITIONAL NO-GO / egui stays production" verdict. **Superseded by the owner decision in this file's header**: GPUI is the only shell, egui deleted, same-features framework swap. Update §9/§11 wording when next editing that file.
- Minor open code-checks: confirm whether `tessera-gpui` bundles Geist vs relies on `gpui-kit` fonts (§2 vs §4.3); confirm `navigator.webdriver=undefined` vs Chromium's `false` and `languages: en-US,en` vs UI `language` setting in `FINGERPRINT_TEST_METHOD.md` (§10).
- Test counts & bundle hashes age immediately — rerun gates, don't cite stale numbers.

## 15. Conflicts & rejected patterns

| Pattern | Proposed by | Tessera decision & why |
|---|---|---|
| Cloud/self-hosted sync + accounts (Brave-sync chain, QR pairing) | Magnetite ADR-0005/0008/0009/0016, spec `sync.md`; Zen Firefox Sync (`prefs/zen/sync.yaml`) | **Rejected:** no accounts/sync by product rule. Nearest adoptable: folder-encrypted opt-in (decision #44, spec-first, no server) |
| System-engine pages (WebView2/PlayReady, WebKit/FairPlay) for Widevine-blocked sites | Magnetite ADR-0015 (`win/webview2.rs` 1,899 lines) | **Rejected:** CEF-only + no Widevine bundling/claims (G2). Reference for problem shape only |
| Agent bridge / MCP product surface | Magnetite ADR-0014 (built 0.0.7, **withdrawn** upstream); Orbit `agents.md` | **Rejected:** removed 2026-12-19; no AI/agent in product (dev-only CDP allowed) |
| Chrome extension store/runtime | Magnetite (Chrome-style Views, ADR-0003), Echo `EXTENSIONS_UI.md` | **Blocked/NOT:** pinned CEF has no extension API (G4 §4); spike-first, no promise |
| Background polling: smart folders, integrations (60 s), list auto-refresh, update pings | Zen integrations/live-folders; Magnetite smart folders | **Rejected as defaults:** closed inventory; any source must be user-configured named endpoint (live folders #17 conditional) |
| Zero-upload share link (`magnetite://…#v1.` base64) | Magnetite spec `sharing.md` | **Adopt-pattern candidate:** caps 500 tabs/512 KB, strict http(s), command-bar-only open — no server |
| CEF Views shell + React sidebar (+120 MB renderer) | Magnetite ADR-0002/0004 | **Reference only:** Tessera seam is winit/GPUI parent + child HWND; CEF Views needs Chrome style (extensions/PDF) — different trade |
| Own CEF fork + custom bindings (codecs, pin 160.1.0-2) | Magnetite ADR-0001, `scripts/cef.sh` | **Rejected for now (D2):** we do not build Chromium; hourly pin-PR automation is the borrowable *process* for G6 patch speed |
| Liquid Glass native painting (`paint_glass`) | Tarn (vendored GPUI) | **Unavailable** in gpui-kit → Solid tokens used; noted deviation (§4.2) |
| Mods marketplace CSS + accent/gradient theming | Zen Mods (`mods/`), Tarn glass | **Rejected:** GPUI uses Tarn Solid tokens as its fixed visual system; semantic token discipline adopted, CSS marketplace/wallpaper theming not (#81 conditions only) |
| Delegating passwords to Chromium manager | Magnetite `passwords-and-autofill.md` | **Opposite bet kept:** DPAPI vault + CSV (F9) — documented both ways |
| Fingerprint randomisation / per-session canvas salt | RustChrome E9 (peer), Zen defaults off | **Rejected:** reduction-only determinism (S7) — randomising increases distinguishability |
| `browser.ml.*` AI prefs, telemetry prefs | Zen `prefs/firefox/ai.yaml`, `privatefox/` (Zen *disables* these — precedent) | Tessera enables nothing of the kind; Zen's locked-off prefs cited as supporting precedent |

## 16. Source index

**Start here:** `CONTEXT.md` (handoff, read first) · `AGENTS.md` (rules/skills/gates) · `README.md` (public status) · `PRIVACY.md`/`SECURITY.md`/`docs/QA.md`/`docs/RELEASE.md`/`docs/PERFORMANCE.md`/`docs/WINDOWS.md`/`docs/FINGERPRINT_TEST_METHOD.md` (labelled claim docs).

**Goal UI (external snapshot, read-only):** `C:\Users\Me\Downloads\desktop-dev\` — `src/zen/` modules per §3.2, `src/browser/base/content/zen-keysets.inc.xhtml` (§7.2), `docs/style-tokens.md` (token pipeline), `docs/live-folders-specs.md` (live-folder contract), `prefs/zen|firefox|privatefox|fastfox/*.yaml` (defaults registry), `configs/*/mozconfig` (build only). Top-level `LICENSE` governs (see header).

**Knowledge base (`docs/knowledge-base/`):** `README.md` (index/labels) · `01` vision · `02` market (13+ browsers) · `03` Servo strategy (superseded) · `04` architecture · `05` Rust stack · `06` memory/perf · `07` privacy/security · `08` extensions · `09` functionality tiers (ownership table Servo-shaped — see GAP §5) · `10` UI/UX system · `11` theming · `12` Windows integration · `13` data/storage · `14` testing · `15` roadmap (14 stages) · `16` open questions · `17` vault threat model (R6) · `MISTAKES.md` (entries 30–41 load-bearing, §11) · `decisions/ADR-0001` Servo (superseded), `ADR-0002` embedding (historical), `ADR-0003` feature classes · `research/` (24 notes: ARC, BRAVE, COMPETITIVE_LESSONS, DIA, EXTENSION_COMPATIBILITY, FERRITE_RUSTCHROME, FIREFOX, FLOORP, GALILEO, HELIUM, IMC_BROWSE, LIGHT_BROWSER, MAGNETITE, OYA, PEER_SOURCE_IMPLEMENTABLES, PERFORMANCE_MEMORY_BENCHMARK, PRIVACY_SECURITY, QUTEBROWSER, RUST_STACK_AND_WINDOWS, SERVO, UNGOOGLED_CHROMIUM, VIVALDI, WOVEN, ZEN).

**Research (`docs/research/`):** `GPUI_UI_REPLICATION.md` (§§1–11; §9 pre-decision verdict superseded by owner GPUI decision — see header/§14.4, §9.3 closure list, §11 Tarn) · `TESSERA_IMPLEMENTATION_LIST.md` (GPUI-final 1–75 + G-01..G-08 merged backlog) · `IMPLEMENTATION_ROADMAP.md` (R0–R7) · `IMPLEMENTATION_OPPORTUNITIES.md` (#1–24 origins) · `CEF_INTEGRATION.md` (upstream comparison, dated §1) · `SUBSYSTEM_INTEGRATION.md` (adblock/CDP/downloadcraft/rusqlite) · `MAGNETITE_SNAPSHOT_ANALYSIS.md` + `MAGNETITE_SPECS_ANALYSIS.md` (30-spec triage) · `G1_OVERLAY_SPIKE.md` · `G2_CODEC_VERIFICATION.md` · `G4_SPIKES.md` · `GUI_FRAMEWORK_COMPARISON.md` + `PAINT_PATH_COMPARISON.md` (untracked pre-decision research — egui verdict superseded by owner GPUI decision) · `ARDIA_RESEARCH.md`, `CRABROWSER_RESEARCH.md`, `THORIUM_RESEARCH.md` (peer notes) · `echo/`, `orbit/`, and `magnetite/` snapshot trees (removed 2026-12-21 Tier-2 cleanup; analyses retained above, trees recoverable from git history) · `docs/GAP_ANALYSIS.md` (2026-12-18 scope-vs-code, dated) · `docs/prototype/` (`DEVELOPMENT_REPORT/PLAN`, `ENGINE_COMPARISON`, `DESIGN_DIRECTION`, `CEF_HANDLER_PROBES`, `scripts/bundle-sandbox.ps1`, `screenshots/`).

**Code truth:** `prototype/tessera-browser/src/` (`core/` mod/settings/storage/vault/csv/network/protocol/crash/i18n; `engine/` cef.rs+cef/ submodules, focus/geometry/repaint/cef_state; `platform/` hardening/job/ACL/single-instance — egui `ui/`+`app.rs`+`gl_context.rs` deleted at `f9f9c57`) · `prototype/tessera-gpui/src/` (`shell/` mod+sidebar+toolbar+pages+dialogs+find+toasts, `theme.rs`, `tarn_icon.rs`, `assets.rs`, `lib.rs`, `main.rs`) + `reference/tarn-ui/` (non-compiling) · Cargo manifests/locks in both crates (§13 pins).

**Skills (load per AGENTS routing):** `gpui-kit`+`gpui-kit-design-guides` (official shell), `tessera-cef-integration`, `tessera-browser-storage`, `rust-best-practices`, `ponytail`, `systematic-debugging`, `verification-before-completion`; `tessera-ui-design-system` for product copy rules (the egui shell it described is deleted; `egui`/`egui-ui-design` skills are historical only). Tessera-specific skill wins over generic on conflict.

---

*End of ultimate document. Maintainers: update §14.4 drifts in the same change that fixes them; refresh test counts by rerunning §13 gates.*


