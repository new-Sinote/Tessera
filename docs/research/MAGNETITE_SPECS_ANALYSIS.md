# Magnetite specs + subsystems analysis (2026-12-21)

Companion to `MAGNETITE_SNAPSHOT_ANALYSIS.md` (architecture, engine,
license ruling). Covers every file in the snapshot's `docs/spec/`
(30 specs) plus the non-doc subsystems (`crates/engine` modules,
`crates/app` state, `scripts/`, `packaging/`, `tools/`, importer,
React UI). The verbatim source mirror (`docs/research/magnetite/snapshot/`,
513 files) was removed from the repo in the 2026-12-21 Tier-2 cleanup; it
remains recoverable from git history and the local `magnetite-main` snapshot.
Tessera relevance is marked per item: **[adopt-pattern]**,
**[reference]**, or **[conflict — product rule]**.

## Specs, one by one

- **sidebar.md** (863 lines, flagship): layout order title band →
  address row → ≤2 media rows → Favorites grid → space title →
  pinned → divider (Hide pinned / Clear Today) → New Tab row →
  Today → footer (library button + spaces + "+"). Tab kinds table
  (kind × shown where × close behaviour × auto-archive × off-site
  link handling) is the cleanest statement of the Arc model
  anywhere in the three snapshots. Crash recovery: sidebar page
  reloads itself, gives up after a repeat crash within 10 s.
  **GPUI spike relevance: direct** — the Pinned/Today sections just
  ported follow this divided model; middle-click back/forward =
  open-in-new-tab is a pattern Tessera lacks. [adopt-pattern]
- **spaces.md** (445): Space = title, icon (27 glyphs or own
  picture ≤4 KB WebP, metadata-stripped so it can sync safely),
  accent colour + strength 0–30% (default 8%), profile, optional
  shortcut keys, optional own auto-archive period. Private space
  has no settings dialog; isolated tabs get ephemeral profiles.
  Colour-strength-as-percentage is a tidier version of the spike's
  fixed space tint. [adopt-pattern]
- **site-controls.md** (460): address row is host-only (no inline
  editing — click opens command bar); site chip priority order
  (mic/cam/sharing red > cert/http warning > zoom dot > muted);
  copy-link strips trackers (`links.rs` fixed list: fbclid/gclid/
  msclkid/pk_campaign + any `utm_*`/`mtm_*`, order/encoding/fragment
  preserved) with a 3 s notification + "Copy original" escape;
  site panel (connection state in words, permissions, zoom, sound,
  site data, custom CSS/JS per site, capture, find). The clean-link
  copy behaviour is a small, complete pattern Tessera could adopt
  wholesale. [adopt-pattern]
- **settings.md** (300): own page `magnetite://ui/settings`, 5 groups
  / 17 sections, deep-linkable settings (`#archive_after` anchors,
  cross-links focus + flash the target row), "More about this"
  progressive disclosure, search over help text too, narrow-page
  adaptation (<720 pt bar-on-top, <320 pt horizontal scroll).
  Tessera's F4 settings search/presets are the egui-side analogue.
  [reference]
- **sync.md** (385): optional, off by default, no account —
  24-word code = the key, QR pairing for phone apps, zero-knowledge
  server (own or theirs), merged-sidebar conflicts, per-device
  opt-outs, version-chain unknown-field preservation.
  **[conflict]** Tessera has no sync/account by product rule.
- **extensions.md** (388): real Chrome extensions via Chromium's
  own system (the reason Chrome-style Views exist, ADR-0003);
  per-profile installs, sidebar/top-bar/menu-bar surfaces, store
  pages opened as tabs in the chosen profile, private profile runs
  only "Allow in Incognito" extensions. Tessera has no extension
  system; GPUI spike has copy/paste-less DRM-less CEF only.
  [reference]
- **command-bar.md** (209): one input, six ranked result classes
  (address/search → tabs → commands → bookmarks → history ≤8 →
  archive; ≤30 total, newest-200 archive window), keyword site
  search (`gh rust`, Space/Tab to arm, Backspace-at-start disarms),
  Shift+Enter = peek, Cmd+Enter = new tab, selection mirrors into
  the input. The spike's omnibox suggestions port the ranking
  idea at smaller scope. [adopt-pattern]
- **archive.md** (171): close = archive (Today tabs only; pinned/
  favorites unload instead; private/own/extension pages just
  close). Auto-archive tick every minute, per-space override,
  default **12 h**; media/kept-active/on-screen tabs exempt.
  Restore groups (batch-archived tabs return together until quit),
  archive view newest-300 by day + search. Tessera R4a implements
  the same shape (12 h default was converged independently).
  [reference — already adopted]
- **history.md** (110): per-profile JSON (`history.json`, not
  SQLite), http/https main-frame only, 1 h same-profile dedupe
  window (reload/fragment/trailing-slash collapse), cap 25,000,
  retention 7/30/90 d (default 90) / 1 y / custom ≤3650 d / none,
  minute tick pruning, never synced, nothing private. Tessera's
  SQLite+FTS5 store is heavier; the dedupe-window rule is the
  borrowable detail. [adopt-pattern]
- **bookmarks.md** (141): per-space folders, one combined view,
  opens in its own space+profile, dedupe per space, export
  HTML/JSON/CSV (multi-space = folder per space), import via file
  (≤16 MiB, ≤32 deep, re-import idempotent). Tessera F14 covers
  folders/groups; export formats match. [reference]
- **downloads.md** (114): sidebar list + notification cards
  (6 s, ≤3, hover-holds), drag-file-out (page receives file
  never path), per-state context menus, "Open" withheld for
  executable types, list capped at 100 in `state.json`, origin
  URL memory-only, private downloads never persisted, nothing
  synced. The spike's sidebar rows + toast are this spec at
  miniature scale. [adopt-pattern]
- **split-view.md** (171): tiling tree, ≤4 pages (fifth refused
  with a notice), 8 px gaps, relative sizes, pinned splits as
  single sidebar rows, drag-to-rearrange/swap, split members
  exempt from unload/auto-archive. Tessera R4b matches (cap 4
  was taken from here in the Dec study). [reference — adopted]
- **peek.md** (128): temporary overlay page (86%×90%, dimmed
  behind, one per tab); pinned/favorite site-lock sends off-site
  clicks to peek except OAuth-shaped sign-ins which stay in-tab;
  Esc drops it unsaved, Cmd+O keeps as tab, split button beside.
  No Tessera equivalent (popup = managed tab instead).
  [reference]
- **mini-window.md** (153): standalone small window for external
  links + global quick-search hotkey (`Ctrl+Alt+Space` Windows /
  `Ctrl+Option+Cmd+Space` macOS, user-changeable, no a11y
  permission needed); "Open in <space>" promotes to a tab keeping
  profile. Windows refuses double-registered hotkeys gracefully.
  [reference]
- **smart-folders.md** (131): self-filling pinned folders from
  GitHub/GitLab/Jira/YouTrack with user tokens, 5–60 min refresh,
  snooze-until times, failed-refresh keeps stale items + warns.
  Network-calling feature with credentials — Tessera's allowlist
  (no credentialed third-party polling) conflicts. [conflict]
- **media.md** (158): per-tab Media Session rows (≤2, playing
  first), 5-second rule distinguishing media from sound effects
  (loops/streams/sequential clips count), mute forgotten on
  unload, PiP pop-out on tab-leave with page-reads-as-visible
  semantics so sites don't pause hidden video. The audibility
  heuristics are more refined than Tessera's `audible` flag.
  [adopt-pattern]
- **protected-video.md** (206): known-services list (Netflix,
  Disney+, Max, Prime Video, Hulu + subdomains, shipped never
  fetched), user lists ≤100 sites each way, automatic move on
  Widevine licence failure (licence-request-answered-but-no-key
  within 4 s detection), private-space moves are memory-only.
  **[conflict]** — Tessera is CEF-only, no Widevine claims (G2);
  WebView2/WebKit system pages are the mechanism (ADR-0015).
- **developer.md** (195): local-page detection (loopback +
  user "Also local" hosts), developer bar (36 pt), console-error
  counting (number only, never content), connection-refused
  retry 2/s for ≤10 min (loopback only), project name via `lsof`,
  no adblocking on local pages, capture sets (light/dark × 3
  sizes), page recording, element-capture-to-words. Tessera's
  DevTools is env-gated F18; the local-page safety rules
  (no blocking, loopback-only retry) are borrowable policy.
  [adopt-pattern]
- **first-start.md** (161): welcome wizard that reads nothing and
  contacts nothing until choices are made; step-gated adblock
  download (Settings text lands on Continue, not on abandonment);
  join-sync path skips import steps. The "consent before network"
  sequencing matches Tessera's S5 inventory claims. [reference]
- **import.md** (152): Arc/Chromium-family/Firefox(+LibreWolf/
  Waterfox)/Zen readers; spaces/tabs/groups/bookmarks only —
  passwords, cookies, history, extensions, settings never read;
  import adds (duplicates get numbered), preview-with-rename on
  welcome page, `--import-arc` CLI flag. The file-access matrix
  per browser is the reference if Tessera import scope grows.
  [reference]
- **arc-sidebar-format.md** (112): `StorableSidebar.json` decoded:
  container/item alternation, pinned/unpinned marker scanning in
  both `containerIDs` and `newContainerIDs`, 2001-epoch timestamps,
  >256 MiB refusal, cycle/duplicate skipping, favorites-first
  claim rule. Complete enough to implement an Arc importer from.
  [reference]
- **passwords-and-autofill.md** (96): deliberately *delegates* to
  Chromium's built-in manager/autofill (per-profile), own Settings
  only hosts switches + links to `chrome://` lists as peeks;
  breach-warning is the sole network contact (opt-in); Google
  autofill-server lookup off. Tessera F9/F23 built the vault-side
  alternative (DPAPI + CSV) — opposite bets, documented both ways.
  [reference]
- **ad-blocking.md** (142): Brave `adblock-rust` (MPL-2.0) +
  uBlock scriptlets shipped as a separate file; recommended lists
  (EasyList/EasyPrivacy/uBO/EasyList-DE for German systems);
  first-start downloads deferred until first real site opens;
  hourly check for lists >4 days old; refuses HTML/wrong-type or
  >16 MB downloads; `$removeparam` supported; blocked by default
  in new installs with welcome-page choice. Tessera R3's filter
  enforcement is policy-only by design (not wired) — Magnetite is
  the fully-wired counterexample including its network disclosure
  ("publisher sees IP + 'Magnetite' UA; pages/blocked never sent").
  [reference]
- **tracking-protection.md** (236): Chromium partitioning always
  on; third-party cookies blocked by default (Partitioned allowed),
  per-site allowlist by registrable domain (public-suffix sites
  cannot be allowed), Storage Access prompts, bounce-tracking
  mitigation inherited, and the "may not work" bar heuristic on
  401/403-after-blocked-cookies. Tessera enforces the toggle (R3/R6)
  without the bar/allowlist UX. [adopt-pattern]
- **site-controls** extras in spec: custom CSS/JS per site
  (user scripts section), mic/cam device ordering, delete-all-site-data.
- **shortcuts.md** (181): everything rebindable except a fixed set
  (quit/copy/paste/undo…); capture-mode page (20 s timeout, steals
  keys from menus/system hotkeys while waiting); conflict prompt
  "Use here" transfers the chord; per-space global keys sync with
  the space; site-can-claim-all mode. Tessera's fixed map is a
  subset with F6 focus cycling Magnetite lacks (its model is
  window-per-page instead). [reference]
- **closing-and-quitting.md** (93): macOS last-window-close keeps
  app running (pages/downloads continue); Cmd+Q double-press with
  1.5 s hint, held keys never quit; window placement persisted
  (0.3 s debounce, off-screen recovery, Wayland place not carried).
  Linux/Windows have no quit key — close = quit. [reference]
- **dns.md** (67): "Use system DNS" off by default (Chromium async
  + automatic Secure DNS); on = system resolver, ECH off, cache
  forgotten on switch; clear-cache needs their CEF patch
  (fallback: mode-flip trick, honesty-labelled when it can't work).
  A rare honest account of CEF DNS-control limits. [reference]
- **global-privacy-control.md** (43): opt-in (off default),
  `Sec-GPC: 1` header + `navigator.globalPrivacyControl` via
  pre-page script, own/extension/Chromium pages excluded, DNT
  never sent; cross-process-frame property is a known gap.
  Small complete spec; Tessera has no GPC surface. [reference]
- **text-and-languages.md** (80): UI in en/de (system-first-match,
  regional variant = language), machine-translation never;
  Accept-Language list ≤10 codes all-or-nothing save; spellcheck
  via OS (mac) / Chromium dicts (elsewhere, picker not built).
  Tessera F20 (en + de table) is the same minimal shape.
  [reference]
- **sharing.md** (68): folder-to-link with **zero upload** —
  `magnetite://ui/shared#v1.` + base64url(deflate(JSON)), caps
  500 tabs / 512 KB / depth 32, titles ≤200 chars, strict refusal
  of non-http(s) entries, openable only from command bar (websites
  cannot navigate there). Threat model written down (link is the
  secret; titles may leak account names). [adopt-pattern]
- **archive/history/downloads "Data" tables**: every spec ends with
  where bytes live, retention, sync status, and code pointers —
  the house style Tessera's F21 writer-enumeration test enforces
  mechanically. [adopt-pattern]

## Subsystems beyond the specs

- **Engine modules** (`crates/engine/src/`, 98 files): besides the
  core (bootstrap/frame/content/client/router/scheme/keymap),
  notable named pieces: `blocker` (adblock), `fingerprint`
  (protected profiles), `dns`, `find`, `pip`, `mini`, `peek`-backdrop
  via `overlay`/`floatbar`/`floattop`, `capture` (page tiles/
  frozen frames), `devdock`/`devpipe` (in-process DevTools +
  pre-CEF pipe), `extensions`, `autofill`, `site_lock`/`sitedata`
  (per-site controls/data), `cookie_sites` (PSL-based site keying),
  `trash` (move-to-trash), `tabshare`/`tab_order`, `scriptlets`,
  `system` (system-engine page management), `web_search`,
  `json_viewer`, `fullscreen`, `direct` (external-link routing),
  `placement` (window geometry persistence). Windows-only:
  `win/webview2.rs` (system pages), CBT-hook lifecycle (`win/mod.rs`),
  DWM rounding, hotkey, default-browser via registry. macOS-only:
  WebKit system pages, `pressure.rs` (memory pressure → unload),
  menubar, traffic-light handling.
- **App state** (`crates/app/src/state/`, 20 files): tabs, folders,
  profiles, splits, settings, persist (whole-`state.json` with
  unknown-field tolerance + compat deserializers like
  `splits_compat`), adopt (sync merge-in), import, isolation,
  private, panels, windows/placement, search, share, space_keys,
  phone_edits (avoid fighting phone-app edits), testing hooks.
  Feature-per-file with tests beside the code — the same layout
  discipline as Tessera's F16 `cef/` split.
- **Core crate** (10 files): `model` (Profile/Space/Tab/Folder +
  colors), `sidebar` (snapshot ops), `split` (tiling tree),
  `merge` (three-way sidebar merge for sync), `archive` (synced
  archive records + chain caps), `smart`, `search` (query→search
  URL), `links` (tracker-strip list), `unread` (title-count
  parsing), `lib` (crate contract: never CEF, never UI toolkit).
- **Importer** (23 files): `arc/` (raw/convert/mod per the format
  spec), `chromium/` (+ session reader), `firefox/` (bookmarks,
  plain + mozlz4 sessions, Zen variant), generic bookmarks-file
  reader (HTML/JSON/CSV sniffing), exporters, `magnetite-import` CLI.
- **React UI** (`crates/ui/web`, 70 tsx / 14,491 lines): sidebar,
  command bar, settings sections per feature (e.g.
  `AutofillSection.tsx`), shared listbox/dropdown primitives
  (their "choice is our own listbox, not the system's" rule).
  Bundled via Vite→`dist`→`Resources/ui`; dev uses hot reload.
- **Scripts/release** (12): preflight check printing `version=`,
  Ed25519 keygen, manifest make/sign/verify (verify uses only the
  public key, exactly as the app does), package signing (rpm/deb
  repo key), macOS cert import + notarize+staple, Homebrew cask
  rendering, Linux repo/site builders, release-notes writer.
  Workflow is GitHub-Actions-driven with a bot-app token for the
  hourly CEF-pin PRs. This is the operational template Tessera's
  R3/R5 rehearsals lack (owner-held keys, unsigned today).
- **Packaging**: Inno Setup `.iss` + branded exe (Windows),
  `.app` bundles with per-helper entitlements (macOS), AppImage/
  rpm/deb/Homebrew (Linux), SVG→ico/png icon pipeline.
- **Tools**: CDP-based smoke harness (`smoke.mjs`: drives real
  tabs/split/peek via sidebar commands on a throwaway `--data-dir`
  with `--mock-keychain --no-import`, waits a minute-tick,
  reports breakage — the closest peer analogue to Tessera's
  external PowerShell E2E), fingerprint probe page+server,
  screenshot/pixel/launch-measure Swift utils, third-party-notices
  generator (keeps the 126 KB notices file honest in CI).

## What changed vs the Dec-19 study

CEF pin 156 → **160.1.0-2** (Chromium 160.0.8195.80); system-engine
pages went from "checked services" note to ADR-0015 shipped
feature (WebView2 1,899-line module); agent bridge built in 0.0.7
then **withdrawn** (ADR-0014) — the Dec study recorded it as a
direction, the snapshot records its removal; smart folders,
mini-windows, web panels, and sharing are now specified features
with code pointers rather than roadmap items.
