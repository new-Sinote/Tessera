# 05 - Rust Tech Stack

> **SUPERSEDED (engine/shell) 2026-12-18.** The Servo/egui framing in this document is historical. Current engine/shell decisions live in `CONTEXT.md` and `docs/prototype/ENGINE_COMPARISON.md`; surviving principles (memory, privacy, data, testing) remain valid where marked otherwise.


**Status:** Target stack chosen; Phase 2 subset in use. Versions verified on 2026-12-17 via crates.io/`cargo info` unless noted.
**Evidence basis:** [RUST_STACK_AND_WINDOWS_RESEARCH.md](research/RUST_STACK_AND_WINDOWS_RESEARCH.md) (full evaluation and sources).

## Toolchain at research time

- `rustc 1.100.1 (20ddd0173 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, stable `x86_64-pc-windows-msvc`.
- Servo 0.9.0 workspace MSRV is 1.88.0; eframe 0.38.1's `rust-version` is 1.95. Our toolchain satisfies both. **[Verified via `cargo info`/research]**
- Pin toolchain with `rust-toolchain.toml` when the workspace is created; document MSRV policy (max of dependencies; currently eframe 1.95). **[Recommendation]**

## UI toolkit decision: `eframe` / `egui` 0.38.1 with `glow` for the prototype

**Chosen:** `eframe`/`egui` **0.38.1** (MIT OR Apache-2.0, published on crates.io, verified 2026-12-17). **Verified** (`cargo info eframe`, `cargo info egui`).

Why:

1. **Proven with Servo.** Servoshell - Servo's own demo browser - uses winit + egui. That is the only UI stack with upstream evidence of hosting Servo on the same event loop. **[Verified per Servo Book / Rust stack research]**
2. **Fast iteration and full control.** Immediate-mode UI makes custom, non-native chrome (tab strip, sidebar, omnibox, command palette, themed widgets) straightforward. We draw our own design system rather than fighting native controls. **[Interpretation]**
3. **Rust-native, cross-platform, permissive license.** MIT/Apache-2.0; Windows today, Linux/macOS feasible.
4. **GPU rendering via `glow` (OpenGL) or `wgpu`.** The prototype uses `glow` to minimize compile time and avoid a large wgpu dependency; the Servo compositing spike will evaluate GL sharing vs offscreen-to-wgpu. Feature flags are swappable. **[Recommendation]**
5. **Accessibility and IME path exists** through winit/AccessKit, though integration with Servo's AccessKit trees remains unproven work. **[Open question]**

### Alternatives evaluated and rejected (for now)

| Option | Version at research | Why not chosen |
|---|---|---|
| **iced** 0.14.0 | MIT, wgpu + tiny-skia | Good toolkit, but README calls it experimental; no Servo precedent; custom multi-pane compositing with engine surface still our work |
| **gpui** 0.3.0 | Apache-2.0, GPU-native | Fast-growing but pre-1.0 and tied to Zed's needs; no Servo integration; API churn |
| **Slint** 1.19.1 | GPLv3 / royalty-free / commercial | Declarative DSL; native GPU view embedding complex; license review needed |
| **Dioxus desktop** 0.7.10 | MIT/Apache, uses webview by default | Webview-based desktop is against project constraints; Blitz renderer immature |
| **Freya** 0.5.4 / **Xilem** 0.5.0 | MIT / Apache, Skia / Vello | Small communities, experimental, heavy dependencies, no Servo path |
| **winit + wgpu + vello** | MIT/Apache | Maximum control but we would build all widgets, IME, accessibility - too slow for a first browser |
| **WinUI 3 / WPF / Direct2D** | Windows-only | Breaks Rust-native/cross-platform; COM/HWND hosting complexity; wrong fit |
| **Tauri / Electron** | WebView2 / Chromium | Explicitly rejected; not Servo |

**[Verified versions/licenses from Rust stack research]**

### Prototype dependencies (Phase 2)

| Crate / asset | Version | Licence | Purpose |
|---|---|---|---|
| `eframe` | 0.38.1 (`default-features = false`, features `glow`, `default_fonts`, `accesskit`) | MIT OR Apache-2.0 | Window, OpenGL rendering, egui integration |
| `egui` | via `eframe::egui` 0.38.1 | MIT OR Apache-2.0 | Immediate-mode UI (re-exported) |
| `egui_extras` | 0.38.1 (`default-features = false`, feature `svg`) | MIT OR Apache-2.0 | SVG image loader used to rasterise Lucide icons |
| `egui-lucide` | 0.2.10 | MIT AND ISC | Monochrome Lucide icon glyphs as inline SVG (Feather-derived icons MIT) |
| `serde` | 1.0.230 (`derive`) | MIT OR Apache-2.0 | Settings serialization |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | Human-readable settings file (small, no TOML parser weight) |
| `directories` | 6.0.0 | MIT OR Apache-2.0 | Per-user Windows app-data directory |
| `time` | 0.3.55 (`local-offset`) | MIT OR Apache-2.0 | Local date eyebrow on the new-tab page |
| Geist fonts | bundled `Geist-Regular.ttf`, `Geist-Medium.ttf`, `Geist-SemiBold.ttf`, `GeistMono-Regular.ttf` from `vercel/geist-font` | SIL OFL 1.1 (`OFL.txt`, `LICENSE.txt` in `assets/fonts/`) | Product typography, compiled in; no Windows system fonts loaded |

No async runtime, database, or networking crates are in the Phase 2 shell: they are not needed yet and adding them would inflate the prototype. Each addition must follow the dependency policy below. **[Recommendation]**

## Target stack for the full browser (Stage 1+)

| Concern | Crate(s) and verified version | Notes |
|---|---|---|
| Engine | `servo` 0.9.0 (MPL-2.0) pinned | All usage in `tessera-engine`; `!Send` on UI thread |
| Window/event loop | `winit` (0.30.13 stable noted in research) via eframe/winit integration | Needed directly if owning Servo waker/event loop outside eframe |
| GPU/compositing | `wgpu` (31.0.1 per research) if offscreen route chosen | Evaluate vs `glow` in Stage 4 |
| Async runtime | `tokio` 1.54.2 | Worker threads only; channels to UI |
| HTTP/TLS | `reqwest` 0.13.5, `rustls` 0.23.49, `hyper` 1.13.1 | Browser-owned traffic: updates, blocklists, sync; page networking stays in Servo |
| WebSocket | `tokio-tungstenite` 0.30.0 | Optional sync/devtools/extension transport |
| Storage | `rusqlite` 0.44.0 + `rusqlite_migration` 2.9.0 (or `redb` 5.0.1) | SQLite WAL on worker thread; choose in Stage 2 spike |
| Config | `serde` 1.0.230, `toml` 1.2.3, `directories` 6.0.0 | TOML settings for full app; JSON acceptable for prototype |
| Logging | `tracing` 0.1.45, `tracing-subscriber` 0.3.24, `tracing-appender` 0.2.6 | Rolling logs; no URLs/credentials by default |
| Memory stats | `sysinfo` 0.40.5; `windows` 0.101.0 | `GetProcessMemoryInfo` for precise metrics |
| Ad blocking | `adblock` 0.13.7 (adblock-rust, MPL-2.0) | Network + cosmetic filtering, uBO syntax; needs Servo request hooks; can be built without `single-thread` if `Send+Sync` needed across threads |
| Extension JS | `mozjs` 0.29.1 (preferred candidate), alternatives `boa_engine` 0.22.0, `v8` 158.1.0/`deno_core` 0.414.0, `rquickjs` 0.15.0 | No crate gives WebExtension APIs; evaluation required with extension host |
| Notifications | `notify-rust` 4.19.0 or `tauri-winrt-notification` 0.8.1 | Requires AppUserModelID from installer for reliable toasts |
| File dialogs | `rfd` 0.18.0 | Native Windows dialogs |
| Single instance | `interprocess` 2.4.11 or `windows` named mutex + pipe | `single-instance` 0.3.3 is stale (2021) |
| Windows APIs | `windows` 0.101.0, `windows-registry` 0.101.0 | Shell integration, registry, WinRT |
| Menus/tray | `muda` 0.22.2, `tray-icon` 0.28.0 | Optional |
| Accessibility | `accesskit` 0.25.2, `accesskit_windows` 0.35.3 | Align with Servo's 0.24 AccessKit |
| Packaging/update | `self_update` 1.4.0; installer WiX/MSI or custom bootstrapper | Signed updates; AppUserModelID; default-browser registration |
| Secrets | `keyring` 4.2.0, `zeroize` 1.9.2; WebAuthn via platform/Windows APIs (research pending) | OS-backed credential storage; no custom password crypto |
| Media | GStreamer via Servo `media-gstreamer` feature | Windows packaging/licensing open |

**[Verified versions from RUST_STACK_AND_WINDOWS_RESEARCH.md; access date 2026-12-17]**

## Dependency policy

1. **No dependency without a current-version check** (`cargo info <crate>` or `cargo search`) and a recorded rationale. **[Rust rule]**
2. **Prefer crates that are maintained, permissively licensed (MIT/Apache-2.0/MPL-2.0/BSD), and Rust-native.** GPL/LGPL only with explicit legal review; SSPL/Commons Clause are not acceptable.
3. **Minimize `unsafe`.** No `unsafe` in our crates without explanation and approval; no `unsafe` blocks currently exist in the prototype. Dependencies may use `unsafe` internally, so run `cargo deny`/`cargo audit` and review major additions. **[Rust rule]**
4. **No `unwrap`/`expect` on runtime-fallible paths.** Use `Result`/`Option` with `?`; panics only for programmer-invariant violations in tests or `const`-like code, and even then prefer explicit handling. **[Rust rule]**
5. **Feature-flag heavy or optional subsystems** (DB, tokio, adblock, engine) so the shell builds quickly and memory footprint stays controlled.
6. **Lockfile committed**; dependencies updated deliberately with `cargo update` and changelog review.
7. **License audit** (`cargo deny check licenses`) and advisory scanning (`cargo audit`) in CI before public release. **[Recommendation]**

## Build and verification commands

From the crate/workspace root:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Release build for distribution:

```sh
cargo build --release
```

The Phase 2 prototype's executable, rebuild notes, and verification evidence are recorded in [docs/prototype/DEVELOPMENT_REPORT.md](../prototype/DEVELOPMENT_REPORT.md).

## Why not another language/runtime?

- **Rust everywhere** keeps ownership and thread-safety checks across core, engine glue, and extension host; matches Servo; avoids FFI boundaries for the hot paths. **[Interpretation]**
- C++/Swift/C# shells (Arc, Firefox, Vivaldi, Light) would add cross-language complexity and (for closed ones) don't provide reusable open code. **[Interpretation]**
- Web-tech UI (Electron/Tauri) would put a browser UI inside a browser engine - wasteful for a memory-first browser and against the WebView2 rejection. **[Interpretation]**

## Open stack questions

- Direct winit ownership vs eframe's event loop integration when embedding Servo.
- GL (`glow`) vs `wgpu` compositing for Servo views and custom title-bar transparency.
- SQLite vs `redb`; migration tooling.
- Extension host JS engine and process model.
- Passkey/WebAuthn Rust integration path on Windows.
- Installer technology (WiX/MSI, custom bootstrapper, MSIX limitations for default-browser registration).

Tracked in [Open Questions](16_OPEN_QUESTIONS.md).
