<p align="center">
  <img src="assets/logo.png" alt="Tessera logo" width="220">
</p>

<h1 align="center">Tessera</h1>

<p align="center">
  <strong>Calm. Fast. Yours.</strong><br>
  A private desktop browser for Windows, built in Rust — sidebar-first Zen-style chrome (Spaces, Essentials, splits, command bar) over the CEF 158 engine. Zero telemetry.
</p>

<p align="center">
  <a href="https://github.com/new-Sinote/Tessera/releases/tag/v0.1.0"><img src="https://img.shields.io/badge/release-v0.1.0-1ed760?style=flat-square" alt="Release v0.1.0"></a>
  <a href="#requirements"><img src="https://img.shields.io/badge/platform-Windows%2011-0078D6?style=flat-square" alt="Platform: Windows 11"></a>
  <a href="#building-from-source"><img src="https://img.shields.io/badge/Rust-1.95%2B-orange?style=flat-square" alt="Rust 1.95+"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue?style=flat-square" alt="License: Apache 2.0"></a>
  <a href="PRIVACY.md"><img src="https://img.shields.io/badge/telemetry-none-1ed760?style=flat-square" alt="Telemetry: none"></a>
</p>

## Download

**[⬇ Tessera 0.1.0 — Windows installer (NSIS, per-user)](https://github.com/new-Sinote/Tessera/releases/download/v0.1.0/Tessera-0.1.0-setup.exe)**

- Per-user install to `%LOCALAPPDATA%\Programs\Tessera` — no admin rights. Start-menu + desktop shortcuts, uninstaller in Settings → Apps. Your profile (`%APPDATA%\Tessera`) is kept on uninstall.
- **Unsigned build:** no code-signing certificate yet, so Windows SmartScreen will warn. SHA-256: `C91ED112FDD4CD8D72EAE4882589D21032C3E7D2F0FE586BF6AF1859F4C42683`

<p align="center">
  <img src="docs/prototype/screenshots/release/01-web.png" alt="Tessera — sidebar-first chrome rendering a web page" width="800">
</p>
<p align="center">
  <img src="docs/prototype/screenshots/release/02-settings.png" alt="Tessera — Settings" width="800">
</p>

## Features

| Area | What you get |
| --- | --- |
| **Chrome** | Borderless GPUI window, Acrylic glass backdrop, sidebar Spaces with live tab counts, Essentials, Library (bookmarks/history/downloads), split view (up to 4 panes, persists), command bar with feature discovery |
| **Tabs** | Pin/close/switch, per-tab history, private tabs (write nothing), memory saver (idle discard + auto-archive with exemptions), session restore with crash recovery |
| **Privacy** | Bundled uBlock Origin Lite (DNR + cosmetic filtering, shield popup) as the blocker, third-party cookie blocking, HTTPS-first, tracking-parameter stripping, fingerprinting reduction, per-site Shields overrides, permission prompts |
| **Extensions** | Local WebExtension host — install/enable/disable/remove local packages from Settings → Extensions. Chrome/Firefox web stores are **not** supported |
| **Spaces** | Named workspaces with isolated CEF contexts (cookies/storage separation); rename/reorder without losing state; legacy profiles keep existing logins |
| **Downloads** | Progress, pause/resume/cancel, risky-type confirmation, Mark-of-the-Web preserved. Opt-in Prism sidecar (off by default) accelerates eligible public HTTPS downloads |
| **Credentials** | DPAPI-sealed local vault gated by Windows Hello, exact-origin matching, CSV import (Chrome/Edge/Firefox/Bitwarden/1Password) |
| **Onboarding** | First-run browser-origin picker + presets (detection is existence-only — no profile reads, no network), re-runnable from Settings → Features |

## Privacy, honestly

- **Zero telemetry, no accounts, no cloud.** The shell makes no background network requests and has no crash upload.
- **Every visible toggle does something** — ad blocking, cookies, HTTPS-first, fingerprinting, parameter stripping, and memory saver are enforced in the engine, not cosmetic switches.
- **No fake numbers.** Counters shown in the UI are real (blocks this session, archive counts). No invented speeds or savings.
- **Never claimed:** bundled Tor onion routing, Safe Browsing (none), Widevine DRM, WebAuthn/passkeys, or measured RAM/speed wins. See [PRIVACY.md](PRIVACY.md) and the live network inventory at `tessera://engine`.

## Known limits (0.1)

- Early release — working browser, not yet a daily-driver replacement.
- No form autofill UI (vault covers HTTP auth + stored logins), no WebAuthn, no Widevine (H.264/AAC live decode unverified — treat as unsupported).
- DevTools is env-gated (`TESSERA_DEVTOOLS=1`); no screen-reader page tree; IME composition and 150% scaling unverified.
- Sandbox ON in the bundled layout; plain builds run unsandboxed as an escape hatch — prefer the installer/bundle.
- Verified on one Windows 11 machine at 100% scaling.

## Requirements

| | |
| --- | --- |
| **OS** | Windows 11 (x64, tested). Windows 10 untested. |
| **Runtime** | Direct3D 11 display stack (GPUI) + bundled CEF runtime beside the exe. Network only for web pages. |
| **Build** | Rust 1.95+, Cargo, MSVC toolchain (load `vcvars64.bat`). Offline builds work once dependencies are cached. |

## Building from source

Sandboxed bundle (recommended) — from a Developer PowerShell with proxy variables cleared:

```powershell
cd prototype\tessera-gpui
cargo build --offline --release --features sandbox --lib
powershell -File ..\..\scripts\bundle-sandbox.ps1 -Release
.\target\bundled-release\tessera_gpui.exe
```

Plain (unsandboxed escape hatch):

```powershell
cd prototype\tessera-gpui
cargo build --offline --release
.\target\release\tessera-gpui-spike.exe
```

Installer (NSIS 3.x required — `winget install NSIS.NSIS` or set `TESSERA_MAKENSIS`):

```powershell
powershell -File scripts\build-installer.ps1   # -> dist\Tessera-0.1.0-setup.exe
python scripts\build_icon.py                    # only when assets\logo.png changes
```

Verification gate (both crates):

```powershell
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
```

Last full gate (2026-12-27): **22 extension-runtime + 320 browser + 149 GPUI tests pass**. Isolate live test launches with `$env:LOCALAPPDATA=<temp dir>` so the real profile is never disturbed.

## Repository structure

```text
Tessera/
├── assets/                    # logo + app.ico (built by scripts/build_icon.py), bundled uBlock Origin Lite, Prism provenance
├── docs/                      # knowledge base, research, engine decision record, release screenshots
├── packaging/                 # tessera.nsi (NSIS installer)
├── prototype/
│   ├── tessera-gpui/          # GPUI shell — production UI
│   └── tessera-browser/       # core/engine library (tabs, Spaces, storage, CEF backend, vault)
├── scripts/                   # bundle-sandbox.ps1, build-installer.ps1, build_icon.py
├── .github/workflows/         # CI: fmt / clippy / test / bundle / license / audit / SBOM
├── PRIVACY.md · SECURITY.md · LICENSE · NOTICE
└── README.md
```

## How it works

Two Cargo packages: the GPUI shell paints chrome and internal pages; CEF renders each web tab in its own native child window over the content rect (split view subdivides it). Navigation ownership keeps omnibox submissions and Back/Forward in sync without duplicate history; per-frame reconcile keeps tab→Space isolation keys matched so moving tabs never reloads them. Privacy is enforced at the request/resource/permission handlers — see [docs/prototype/ENGINE_COMPARISON.md](docs/prototype/ENGINE_COMPARISON.md) for why CEF (Servo/WebView2 were removed; `--engine=servo|webview2` fails explicitly).

## Documentation

- [PRIVACY.md](PRIVACY.md) — verified privacy claims and network inventory
- [SECURITY.md](SECURITY.md) — reporting policy
- [Knowledge-base index](docs/knowledge-base/README.md) — sourced research, ADRs, mistakes log
- [Engine decision record](docs/prototype/ENGINE_COMPARISON.md) — CEF pivot and limits

## Licensing

Tessera's own code and documentation are licensed under the **Apache License 2.0** ([LICENSE](LICENSE), [NOTICE](NOTICE)). The name "Tessera" is provisional pending trademark review.

Third-party material keeps its own terms: CEF/Chromium (BSD-3-Clause for CEF itself), uBlock Origin Lite (GPL-3.0, bundled unmodified as a separate payload — see `assets/extensions/README.md`), Geist fonts (SIL OFL 1.1), Lucide icons (ISC), Prism sidecar (MIT for Prism's code; bundled components keep their own licences — see `assets/prism/README.md`).
