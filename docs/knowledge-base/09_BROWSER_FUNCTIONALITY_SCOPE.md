# 09 - Browser Functionality Scope

**Status:** Scope definition for the full browser. The Phase 2 prototype implements only the subset marked **P0 (prototype shell)** and none of the web-engine-dependent features.
**Evidence basis:** [Servo research](research/SERVO_RESEARCH.md), [Rust stack research](research/RUST_STACK_AND_WINDOWS_RESEARCH.md), [Performance research](research/PERFORMANCE_MEMORY_BENCHMARK_RESEARCH.md), [Privacy research](research/PRIVACY_SECURITY_RESEARCH.md), [Extension research](research/EXTENSION_COMPATIBILITY_RESEARCH.md), competitor research.

## Principle

A browser is not a webpage viewer. Users expect every ordinary task to work:

- open and switch many tabs, restore sessions after crash/update, organize with spaces/folders;
- navigate reliably, search from the address bar, manage history/bookmarks/downloads;
- log into sites, save and autofill passwords, use passkeys/2FA prompts, fill forms;
- play audio/video, make video calls, use web apps (docs, spreadsheets, email, maps, shopping);
- install extensions, block ads/trackers, control permissions and privacy per site;
- print, save PDFs, view PDFs, zoom, find in page, read pages;
- inspect pages with devtools, view source, download files safely;
- integrate with Windows: default browser, notifications, file dialogs, taskbar, updates.

Anything less is a prototype. This document defines the end-state inventory and the tiering so the team does not accidentally declare victory after the shell.

## Ownership: Servo provides / Tessera provides / shared

| Capability | Servo engine | Tessera browser |
|---|---|---|
| HTML/CSS/JS rendering, DOM, events, Web APIs | Primary | Compatibility fixes via upstream |
| Media decoding/playback | GStreamer pipeline (feature-gated) | Packaging, codecs, controls, policy, DRM decision |
| Networking (HTTP, cookies, TLS?) | Engine network stack | Proxy/settings UI, HTTPS-First enforcement hooks, per-site data, adblock hooks, download handling; verify what Servo exposes |
| JS engines for pages | SpiderMonkey | Extension JS host (separate) |
| Tabs/windows/spaces/sessions | WebView exists; engine lifecycle hooks | Entire tab model, UI, persistence, lifecycle policy |
| History/bookmarks/downloads/passwords | None | Entire feature |
| Extensions | None | Entire runtime |
| Content blocking | Request hooks (to build/verify) | Rule engine integration, lists, UI |
| DevTools | Inspector/Console/Debugger embedded | Host window/UI, protocol integration |
| Accessibility | AccessKit tree | Shell accessibility, merging, IME |
| PDF/print | Depends on engine capabilities; unverified | Viewer/print pipeline or integration |
| Permissions/prompts | Engine permission requests | UI, persistence, policy |
| Auth (HTTP auth, client certs, WebAuthn/passkeys) | Depends on engine | UI, credential storage, platform integration |
| Updates/installer/OS integration | None | Entire feature |

**[Interpretation; engine specifics per Servo/Rust research]**

## Feature inventory and tiers

Tiers: **P0** = Phase 2 shell prototype; **P1** = first runnable engine integration (Stage 1-4); **P2** = daily-driver core (Stages 5-7); **P3** = extensions, credentials, advanced web features (Stages 8-10); **P4** = later polish/scale (Stages 11-14+).

### Window, tabs, spaces, and organization

| Feature | Tier | Notes |
|---|---|---|
| Custom title bar, minimize/maximize(restore)/close, drag, resize, snap | P0 | Undecorated window; verify Windows snap/DPI; resize borders must work |
| Tab bar: create, close, select, reorder (later), tab titles/icons, close buttons, overflow/scroll | P0 | Reorder/tear-off/drag to new window later |
| Vertical sidebar: Spaces, tabs list, library/tools, collapse/expand | P0 | Core spatial model |
| Spaces/Workspaces: named contexts with own tabs, color/icon, switch via click/shortcut | P0 (UI + model) | Engine views bind per tab later; persistence in P2 |
| Pinned/Essentials tabs | P1-P2 | Always-kept tabs with small footprint; not auto-discarded |
| Tab folders / groups / stacks | P2 | Arc/Vivaldi inspiration |
| Split View (2+ panes) | P2-P3 | Needs multiple Servo views; starts with 2 panes |
| Tab search / switcher (MRU, Ctrl+Tab, searchable) | P1-P2 | |
| Tab context menu (duplicate, pin, mute, move to space, close others, copy URL) | P1-P2 | |
| Tab lifecycle indicators (frozen/discarded) and "Keep awake"/"Never sleep site" | P2 | With lifecycle engine |
| Session restore (after clean exit, crash, update) | P2 | Persist session debounced; restore tabs lazy (discarded) |
| Auto-archive inactive tabs | P2-P3 | User-visible archive, recoverable |
| Multiple windows + drag tab between windows | P2-P3 | |
| Fullscreen, focus mode / compact mode, zen mode | P1-P2 | Hide chrome / sidebar collapse |
| Tab previews on hover (Glance-like) | P3 | Requires engine thumbnails/cached snapshots |
| Memory dashboard (per-tab/process usage, action buttons) | P2 | `about:unloads` style, honest metrics |

### Navigation and omnibox

| Feature | Tier | Notes |
|---|---|---|
| Back/forward/reload/home/stop | P0 (UI for internal pages) / P1 engine | Per-tab history stacks |
| Omnibox: URL vs search input, internal `tessera://` pages, autocomplete from history/bookmarks/URL bar | P0 basic parser; P1-P2 autocomplete | Default search engine selectable; no forced provider |
| Search engine management (add/edit/remove, keywords/site search with Tab) | P2 | Zen-inspired site search |
| Security indicators (HTTPS lock, certificate details, HTTP warning) | P1-P2 | Driven by engine connection info |
| Error pages (DNS, TLS, offline, crash) | P1-P2 | Plain language, retry, details |
| Reader mode | P3 | Readability extraction in Rust or engine |
| Find in page | P1-P2 | Engine find API required |
| Zoom (per-tab/per-site) | P1-P2 | Engine zoom API exists |
| View source / save page | P2-P3 | |
| Full-screen HTML5 video | P1-P2 | Engine fullscreen events |
| Print / print preview / Save as PDF | P2-P3 | Windows print dialog integration; engine print support must be verified |
| Downloads: start/progress/pause/resume/cancel, shelf/panel, open file/folder, history, dangerous-file warnings | P1-P2 | Downloads owned by browser-shell network or engine download events (TBD) |
| Drag & drop URLs/files onto window/tab/page | P1-P2 | |
| Custom protocols (`mailto:`, `webcal:`, etc.) external handler prompts | P2 | Never open silently |

### Data: history, bookmarks, reading, passwords, data controls

| Feature | Tier | Notes |
|---|---|---|
| History (visited pages, search, delete individual/range, never-save sites) | P1-P2 | SQLite; store visit timestamps/title/URL; local only |
| Bookmarks (star/unstar, folders, bar, manager, import/export HTML/JSON) | P1-P2 | Star button in omnibox |
| Quickmarks/reading list/notes (optional) | P3 | Vivaldi-style reading list/notes; no cloud requirement |
| Clear browsing data (cache, cookies, history, downloads, forms, passwords) with ranges | P2 | Granular confirmation |
| Profiles (separate data/isolation; profile switcher; per-profile window) | P2-P3 | First release can be single profile with architecture ready |
| Import from Chrome/Edge/Firefox/Brave/Vivaldi/Opera and HTML | P2 | Bookmarks/history/passwords with clear caveats; password import CSV file format |
| Export user data (bookmarks/history JSON/HTML, sessions) | P2 | Portability promise |
| Password manager: save prompt, autofill (same-origin), generator, reveal/copy re-auth, edit/delete, import/export CSV | P3 | OS-protected storage; no custom crypto |
| Passkeys/WebAuthn + Windows Hello / security keys | P3-P4 | Depends on Servo WebAuthn support; platform API |
| Form autofill (addresses, contact) | P3-P4 | Privacy-sensitive; local encrypted |
| Payment methods / autofill | P4 | High security bar; likely defer |
| Optional E2EE sync (bookmarks/passwords/settings/settings/tabs?) | P4 | Self-hostable, no plaintext, audit; not in v1 |
| Breach check for saved passwords | P4 | Opt-in, k-anonymity; disclosed endpoint |

### Privacy, security, content blocking

| Feature | Tier | Notes |
|---|---|---|
| Ad/tracker blocker engine (adblock-rust) + default lists + per-site toggle + shields panel | P2 | Requires Servo request/cosmetic hooks; earlier if hooks available |
| Third-party cookie blocking + state partitioning | P2-P3 | Engine/network hooks; Storage Access API prompts |
| HTTPS-First + HSTS + mixed content blocking + cert error interstitial | P1-P2 | Depends on engine networking controls |
| Fingerprinting resistance (Standard mode, farbling/normalization) | P3 | Engine API hooks required |
| Permissions UI + default-deny + indicators + per-site settings | P2 | Camera/mic/location/notifications/etc. |
| Private/incognito windows | P2 | Ephemeral profile; extension policy |
| Safe Browsing / phishing & malware protection strategy | P3-P4 | Local-only first; explicit remote opt-in later |
| Clear data on exit / forget-on-close site rules | P3 | |
| DNS-over-HTTPS / secure DNS controls | P3 | OS or engine; careful about no-silent-upstream |
| Telemetry-free defaults + endpoint disclosure page | P0 (static UI) / P2 functional | |
| Security hardening/sandbox on Windows | P4 | Dedicated workstream; no false claims |

### Extensions and developer features

| Feature | Tier | Notes |
|---|---|---|
| Extension management page (installed, permissions, enable/disable/remove) | P3 | Real runtime in Stages 8-9; Phase 2 shows honest placeholder |
| WebExtension runtime (see doc 08) | P3-P4 | MV3 first; phased E0-E4 |
| DevTools host (Inspector/Console/Debugger) | P1-P2 | Servo exposes devtools support; build host UI/protocol integration |
| View source, console, page info, `tessera://` internal pages | P2 | |
| Built-in screenshot tool (visible area/full page) | P3 | |
| Task manager (per-tab/process memory & CPU; kill) | P2-P4 | Ties to memory dashboard |
| Userscripts? / reader extensions? | P4 | Only with safe design |

### Media and rich web platform

| Feature | Tier | Notes |
|---|---|---|
| Image/CSS/JS/HTML, forms, fetch, WebSocket, IndexedDB, Storage, Canvas, WebGL | P1+ via Servo | Track real-site compatibility; WPT snapshot |
| Audio/video playback (HTML5 media) | P2 | GStreamer feature, codecs, Windows packaging; H.264/AAC licensing |
| Media controls (per-tab mute, media session, autoplay policy) | P2 | |
| WebRTC / video calls (getUserMedia, peer connections) | P4 | Servo WPT WebRTC 4.8% tests / 15.6% subtests at 2026-12-16; not viable soon; requires major upstream work |
| DRM (Widevine etc.) | P4 / open | Requires proprietary components and licensing; decide intentionally; no promise |
| WebGPU / advanced graphics | P3-P4 | Track Servo progress |
| PDF viewer | P3 | Native Rust PDF viewer (e.g. pdf.js-like in egui or external component) or download/print path |
| Spellcheck | P2-P3 | Local dictionary; no cloud unless opt-in |
| Notifications (web push / Notification API) | P2-P3 | Windows toast via installer AppUserModelID; permissions default-deny |
| Geolocation | P3 | OS location API; default-deny |
| USB/Bluetooth/Serial/HID/File System Access | P4 | High-risk permissions; defer until sandbox/permission model mature |
| PWA install / site apps | P4 | Not needed before core is stable |
| Feed reader / mail / calendar panels | P4 | Vivaldi-style optional extras, never core bloat |

### Customization and UI

| Feature | Tier | Notes |
|---|---|---|
| Design system: Pure Black single neutral palette, Geist type, Lucide icons, density | P0 (implemented) / P1 full | `Doc 10-11` (removed 2026-12-21; see git history). Theme switching, accent colours and light/dark modes were dropped from Phase 2 by the Pure Black brief and are future customization work, not current features. |
| Sidebar layout options (left/right/hidden), compact mode, tab style variants | P1-P2 | |
| Command bar / command palette (`Ctrl+K`) with all actions searchable | P0 basic navigation? P1 full command registry | Arc/Dia-style command bar on our own command registry |
| Keyboard shortcuts + remapping, vim-like key hints (optional) | P1-P2 | Progressive, off by default |
| Start/new-tab page customization (backgrounds, shortcuts, layout, search) | P1-P2 | |
| Custom CSS themes / Zen Mod-like store; validated and sandboxed | P3 | Never privileged JS |
| Toolbars/status bar toggles, tab bar position | P2 | |
| Profiles/Spaces tab sets and names | P0 (implemented); profile colour tags/icons are later | Current shell uses restrained Space tints/dots |
| Theme export/import | P2-P3 | |

### Windows platform and release engineering

| Feature | Tier | Notes |
|---|---|---|
| Installer (per-user, no admin), uninstall, shortcuts | P12 (Stage 12) | WiX/MSI or signed bootstrapper |
| Signed automatic updates with rollback protection | P12 | `self_update`/custom; never silent restart |
| Default browser registration + "Set as default" opens Windows Settings | P12 | Cannot force since Win8/10; user choice required |
| `http`/`https`/`mailto`/protocol handling, file associations | P12 | HKCU registration + `SHChangeNotify` |
| Single instance: second launch opens URL/tab in running browser | P12 | Named mutex/pipe, `interprocess` |
| Notifications with AppUserModelID | P2-P3 | Installer must register AUMID |
| Jump lists, taskbar progress, thumbnail toolbars | P4 | Optional polish |
| Crash reporting (opt-in) and recovery | P2-P3 | Local crash dump handling; no automatic upload |
| Accessibility: keyboard navigation, screen reader, high contrast, IME | P1-P3 | Servo AccessKit + egui; test with Narrator/NVDA; DPI per-monitor |
| Command-line flags / URL arg | P0-P1 | Prototype accepts no external protocol registration |
| Safe mode / reset / profile repair | P3 | |

## Minimum viable daily-driver definition (not the prototype)

A release may be called a public alpha only when:

1. Real websites render through Servo in tabs with back/forward/reload and crash recovery.
2. History, bookmarks, downloads, settings, and session restore persist reliably.
3. Password saving/autofill or an explicit, honest "no password manager yet" limitation is surfaced; users are not silently led to lose credentials.
4. Ad/tracker blocking and permission prompts work with a visible per-site panel.
5. Media plays for common formats (or the unsupported formats are documented before install).
6. Updates are signed and automatic; installer registers the browser and default-browser flow.
7. At least a basic extension path exists or the product is clearly labelled as not yet extension-compatible.
8. No unverified performance or security claims are made.

**[Recommendation]** This list is intentionally demanding: shipping a browser without these creates user harm and trust loss.

## Phase 2 prototype deliverable (exact subset)

Implemented in the Phase 2 shell (historical): custom title bar with compact tabs, collapsible sidebar with Spaces and Library links and honest engine/profile rows, minimal toolbar (sidebar toggle, back/forward/reload, omnibox with internal-page/URL/search parsing and select-all replacement), date-led minimal new-tab page, settings interface (Appearance, Performance, Privacy & security, Extensions, Engine, About) with working density, Reduce motion, memory-saver policy and stored toggles saved locally, engine-status page, engine-pending page, and placeholder library pages. Settings use `%APPDATA%\Tessera\settings.json` schema 2. No network fetching, no web rendering, no real blocking, no passwords, no extensions, no AI features. Full keyboard focus traversal and screen-reader labeling are open gaps. See the [Development Report](../prototype/DEVELOPMENT_REPORT.md) for verified details and limitations.
