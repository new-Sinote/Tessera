# 04 - Architecture Overview

> **SUPERSEDED (engine/shell) 2026-12-18.** The Servo/egui framing in this document is historical. Current engine/shell decisions live in `CONTEXT.md` and `docs/prototype/ENGINE_COMPARISON.md`; surviving principles (memory, privacy, data, testing) remain valid where marked otherwise.


**Status:** Target architecture for Stages 1+. Phase 2 prototype implements a module-level slice of it (noted below).
**Evidence basis:** [RUST_STACK_AND_WINDOWS_RESEARCH.md](research/RUST_STACK_AND_WINDOWS_RESEARCH.md), [Servo research](research/SERVO_RESEARCH.md), [Extension research](research/EXTENSION_COMPATIBILITY_RESEARCH.md), [Privacy research](research/PRIVACY_SECURITY_RESEARCH.md), [ADR-0001](decisions/ADR-0001-SERVO-AS-RENDERING-ENGINE.md).

## Architectural goals

1. **Servo-first:** the web engine sits behind a narrow trait so the shell never depends on Servo internals and can never accidentally fall back to another engine.
2. **Main-thread correctness:** winit, egui, and Servo share the main/UI thread. No DB, network, or disk I/O on the paint path.
3. **Crash and fault containment:** UI remains responsive; engine crashes are reported and recoverable; extension scripts cannot block the UI.
4. **Memory discipline:** bounded caches, lazy restored tabs, explicit lifecycle states, measurable overhead per subsystem.
5. **Cross-platform feasibility:** Windows first, but no Windows APIs in core/UI/engine crates; platform services behind traits.
6. **Open extension boundary:** a browser-owned extension host with explicit permissions and a versioned compatibility contract.
7. **Auditable security:** least privilege, explicit threat model, documented limits (no false sandbox claims).

## Crate/component map

Target workspace (names fixed in [Rust stack research](research/RUST_STACK_AND_WINDOWS_RESEARCH.md)):

```text
tessera/
  crates/
    tessera-core/      State + data: tabs, spaces, history, bookmarks, downloads, settings,
                       sessions, lifecycle policy, content-blocking rules. No UI, no OS APIs.
    tessera-engine/    BrowserEngine / EngineView traits + Servo implementation.
                       All Servo types live here. !Send stays on UI thread.
    tessera-platform/  PlatformServices trait + Windows implementation (windows, windows-registry):
                       paths, notifications, default browser registration, single instance,
                       secret storage, memory stats, file dialogs.
    tessera-ui/        egui shell: theme tokens, Lucide icon widgets, merged title/tab bar,
                       sidebar, omnibox, new-tab page, settings, dialogs, engine viewport surface.
    tessera-app/       Binary: event loop (winit/eframe), composition, worker runtime wiring,
                       command-line/protocol handling, crash reporting bootstrap.
```

**Phase 2 prototype note:** the first shell is a single Cargo package (`prototype/tessera-browser`) with the same boundaries expressed as modules (`core`, `engine`, `platform`, `ui`, `app`, `theme`, `settings`). This keeps the first build simple while preserving the seams. Stage 1 splits it into workspace crates as Servo and async dependencies arrive. The `engine` module already defines a backend trait and a `PlaceholderBackend` that honestly reports "Servo integration not yet attached"; there is no hidden Chromium/WebView2 engine. See [Development Plan](../prototype/DEVELOPMENT_PLAN.md).

## Runtime and threading model

```text
+--------------------------- UI thread (main) ----------------------------+
|  winit event loop / eframe::App                                          |
|    - egui chrome: title bar, tabs, sidebar, omnibox, internal pages      |
|    - Servo: Servo::spin_event_loop, WebView::notify_input_event, paint   |
|    - zero blocking I/O; only bounded state transitions and rendering     |
+------------------+-----------------------------------+-------------------+
                   | channels (commands / events)      |
        +----------v-----------+          +------------v-------------+
        | browser-core worker  |          |  Servo content processes |
        | tokio runtime        |          |  (multiprocess mode;     |
        | SQLite, downloads,   |          |   script/JS per process; |
        | updates, sync, lists |          |   Windows sandbox gap)   |
        +----------------------+          +--------------------------+
                   ^
        +----------+-----------+
        | extension host       |  (later): JS runtime + privileged API broker;
        |                      |  separate process desirable (not yet designed)
        +----------------------+
```

Rules:

- **Main-thread rule:** the winit/eframe loop, egui, Servo, `WebView` and rendering contexts run on the UI thread. Servo's API is `!Send`/`Rc`-based. **[Verified from Rust stack research]**
- **Workers:** tokio tasks do SQLite, network (updates, blocklist fetch, sync, favicon fallback), downloads metadata, file hashing. Results arrive over channels and are applied at defined points in the frame/event loop. **[Recommendation]**
- **Never block paint:** no synchronous network, disk, DB, or lock contention on UI thread; use bounded channels and coalesce events. **[Recommendation]**
- **Servo waker:** `ServoBuilder` takes an `EventLoopWaker` (e.g., a winit proxy) to wake the UI loop when the engine has work. `WebViewDelegate::notify_new_frame_ready` triggers redraw and paint. **[Verified]**
- **Input routing:** route by hit region: chrome regions to egui, page viewport to the active `WebView::notify_input_event` / scroll events. Handle IME carefully: winit delivers IME events; the focused context (chrome text field vs page editable) decides destination. **[Verified constraint; implementation open]**
- **Accessibility:** Servo exposes AccessKit 0.24 trees; egui uses AccessKit. Version alignment/bridging is required. **[Verified per Rust stack research]**

## Core state model

`tessera-core` owns plain Rust data with no UI/Servo types:

- **Window** -> **Spaces** -> **Tab collection** plus pinned/essential tabs and folders.
- **Tab** fields: id, space id, index, url, title, favicon key, loading state, lifecycle state (`Active`, `Warm`, `Frozen`, `Discarded`), `protected` reasons (audio, WebRTC, upload, form dirty, auth flow, DevTools, pinned, backend lock), last active timestamp, history (back/forward stacks), zoom, muted, pinned, created/closed timestamps, error state.
- **Navigation entry**, **Download item**, **Bookmark**, **History visit**, **Space/Workspace**, **Settings**, **Extension record**, **Permission grant**, **Content-blocker policy**.
- Pure functions/state machine for tabs/lifecycle, validated with unit tests. No `unwrap` on runtime fallible operations; return `Result`/`Option`. **[Rust rules]**

State flows one way: events (user, engine, worker) -> reducer/core -> new state -> UI repaint and side effects (commands to engine/worker). Immediate-mode egui can call a controller API; side effects are queued and executed after rendering. **[Recommendation]**

## Engine abstraction

Illustrative seam (not final API):

```rust
pub trait BrowserEngine {
    type View;
    fn create_view(&mut self, tab: TabId, request: ViewRequest) -> Result<Self::View, EngineError>;
    fn close_view(&mut self, tab: TabId);
    fn navigate(&mut self, tab: TabId, url: &Url) -> Result<(), EngineError>;
    fn go_back(&mut self, tab: TabId) -> Result<(), EngineError>;
    fn reload(&mut self, tab: TabId) -> Result<(), EngineError>;
    fn set_lifecycle(&mut self, tab: TabId, state: LifecycleState) -> Result<(), EngineError>;
    fn spin(&mut self);
    fn drain_events(&mut self) -> Vec<EngineEvent>;
}
```

- Engine events: `UrlChanged`, `TitleChanged`, `LoadStateChanged`, `HistoryChanged`, `FrameReady { tab }`, `FaviconChanged`, `Crashed`, `NewWindowRequested`, `PermissionRequested`, `AuthRequired`, `DownloadRequested`, `ConsoleMessage`, `LifecycleStateChanged`.
- `tessera-ui` renders internal pages (`tessera://newtab`, `tessera://settings`, `tessera://engine`, `tessera://spaces`, `tessera://history`, `tessera://downloads`) itself as egui views. Web URLs route to the engine viewport.
- **Placeholder policy:** if no engine backend is attached (Phase 2 prototype), web URLs open a clearly labelled **Engine pending** internal page explaining that this build has no web engine connected and showing the planned Servo integration points. It must never fetch/render via another engine. **[Prototype requirement]**

## Navigation and tab flows

**Omnibox submit:**
1. Parse input: internal `tessera://` / `about:` page, explicit URL, or search query.
2. Internal page -> active tab switches to an internal view (URL shown in omnibox; back stack updated).
3. Web URL -> `BrowserEngine::navigate` if backend available; otherwise `tessera://engine-pending?url=...` placeholder documented above.
4. Update title/URL/history from engine events; persist session lazily (debounced).

**New tab:** creates core tab, activates it, opens `tessera://newtab`; a restored discarded tab only gets an engine view when activated. **[Recommendation]**

**Tab lifecycle flow:** lifecycle engine (core) computes candidates from pressure signals + inactivity + protection flags; emits `Freeze`/`Discard`/`Activate` commands; engine acknowledges and emits `LifecycleStateChanged`; UI shows frozen/discarded indicators. Details in [Memory and Performance](06_MEMORY_AND_PERFORMANCE.md).

**Crash:** engine `notify_crashed` -> tab enters `Crashed` state with reload action; browser process survives; crash report offers opt-in details. **[Recommendation]**

## Extension runtime (future)

Extension support is a browser-owned subsystem, not an engine feature. Target components:

- **Manifest/capability layer:** validate manifests (MV2/MV3, declared permissions), normalize known differences, keep a machine-readable compatibility matrix; refuse unsupported executable surfaces loudly.
- **Extension host / broker:** per-extension identity, isolated worlds for content scripts (`ISOLATED` vs `MAIN`), extension-origin pages, background runtime (MV3 service-worker lifecycle vs Firefox-style event pages - decide and document), storage (`local`/`session`/`sync`/`managed` with quotas), messaging (`runtime`, `tabs`, ports, native messaging).
- **API broker:** privileged handling of `tabs`, `windows`, `scripting`, `action`, `alarms`, `contextMenus`, `webRequest` (observation/blocking policy), declarativeNetRequest rule evaluation integrated with our network/request pipeline, `permissions` requests.
- **UI integration:** toolbar action icons/badges/popups, options pages, extension management page, install prompts with clear permission warnings.
- **Network hooks:** request lifecycle intercepts in Servo's networking integration; co-exist with adblock-rust and privacy protections with a defined precedence order (permission-based extension rules vs built-in blocking).
- **JS execution:** likely reuse SpiderMonkey via Servo's `mozjs` ecosystem or an embedded runtime; must be evaluated for security/isolation. A separate process boundary is strongly preferred. **[Open question]**

Servo's progress on extension hooks should be tracked; we can contribute hooks upstream. See [Extension Compatibility](08_EXTENSION_COMPATIBILITY.md).

## Data and storage

- One SQLite database per profile in WAL mode for history, bookmarks, downloads, permissions, spaces/sessions, extension metadata; migrations versioned. Alternative `redb` if pure Rust/simplicity wins the spike. **[Recommendation from Rust stack research]**
- Settings in TOML (`%APPDATA%\Tessera\...`), validated and versioned; secrets via Windows credential protection (DPAPI/Credential Manager) and passkeys via platform WebAuthn - no custom crypto. **[Recommendation]**
- Details in [Data Model and Storage](13_DATA_MODEL_AND_STORAGE.md).

## Security boundaries and threats

| Boundary | Current reality | Target |
|---|---|---|
| Web content vs browser process | Servo multiprocess optional; Windows sandbox not provided today. Do **not** claim sandboxing. **[Verified]** | Dedicated Windows sandbox workstream (AppContainer/restricted token/job object) researched and hardened in late stages |
| Extension vs browser | No extension runtime yet | Least-privilege broker; separate process preferred; permission prompts; CSP; reviewed signing |
| Browser vs network | All browser-owned traffic must be disclosed | HTTPS-only for services, signed updates, endpoint list, no telemetry by default |
| Profile data at rest | Plain app data if unencrypted | OS-protected secrets, optional profile encryption, clear local-data docs |

Threat model and controls: [Privacy and Security](07_PRIVACY_AND_SECURITY.md).

## Platform abstraction

`tessera-platform` exposes traits for: app data/config paths, memory/system pressure stats, single-instance activation/protocol args, notifications, file dialogs, default-browser registration + open Settings, secret storage, autostart, and (later) Windows Hello/WebAuthn integration. Windows implementation uses the `windows`/`windows-registry` crates; other platforms implement the same traits later. All `#[cfg(windows)]` code stays in this layer. **[Recommendation]**

## Prototype slice (Phase 2)

The Phase 2 shell demonstrates the architecture in miniature:

- `core`: tab/space/session model, history stack, URL/internal-page parsing, settings, lifecycle-state stub, pure unit-tested logic.
- `engine`: `EngineBackend` trait + `ServoNotAttached` placeholder; capability report shown in `tessera://engine`.
- `platform`: Windows app-data path resolution and basic platform info.
- `ui` + `theme`: monotone Pure Black palette and Geist typography; merged title + tab bar (drag, minimize/maximize/close, compact tabs, new-tab button, overflow count), collapsible sidebar with Spaces/Library/quiet engine row/Local profile footer, minimal toolbar (sidebar toggle, Back/Forward/Reload, omnibox), centred date-led new-tab page, minimal two-pane settings page (Appearance, Performance, Privacy & security, Extensions, Engine, About), labelled engine-pending page, engine status and library placeholders. Icons are monochrome Lucide only; there are no accent hues, gradients or decorative cards.
- `main.rs`: eframe/glow entry point, viewport defaults, SVG loader registration and `TesseraApp` startup; shortcuts, settings persistence and toast live in `ui::mod`.

No web content is rendered in Phase 2. The engine viewport is a reserved, clearly annotated integration surface. **[Phase 2 requirement]**

## Architectural decisions deferred

- GL vs offscreen/wgpu compositing for Servo views (Stage 1/4 spike).
- Whether the extension background runtime is its own process and which JS engine/isolation model.
- SQLite (`rusqlite`) vs `redb` after a small spike.
- Hibernation/sleep architecture once Servo lifecycle hooks exist.
- Windows sandbox primitive and process model.
- Whether internal pages use egui views (Phase 2 choice) or a shared Rust UI layer long-term.

See [Open Questions](16_OPEN_QUESTIONS.md) for tracking.
