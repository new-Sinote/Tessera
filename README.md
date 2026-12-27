<p align="center">
  <img src="assets/logo.png" alt="Tessera logo" width="220">
</p>

<h1 align="center">Tessera</h1>

<p align="center">
  A private, sidebar-first browser for Windows, written in Rust.
</p>

<p align="center">
  <a href="https://github.com/new-Sinote/Tessera/releases/tag/v0.1.0"><img src="https://img.shields.io/badge/release-v0.1.0-1ed760?style=flat-square" alt="Release v0.1.0"></a>
  <a href="#requirements"><img src="https://img.shields.io/badge/platform-Windows%2011-0078D6?style=flat-square" alt="Platform: Windows 11"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue?style=flat-square" alt="License: Apache 2.0"></a>
</p>

Tessera has a Zen-style layout (Spaces, Essentials, split view and a command bar) drawn with GPUI, with web pages rendered by CEF 158. It has no telemetry, accounts or cloud service.

This is version 0.1. It works as a browser, but I wouldn't make it your daily driver yet.

<p align="center">
  <img src="docs/prototype/screenshots/release/01-web.png" alt="A web page open in Tessera with the sidebar" width="800">
</p>
<p align="center">
  <img src="docs/prototype/screenshots/release/02-settings.png" alt="Tessera settings page" width="800">
</p>

## Download

[Tessera 0.1.0 installer for Windows](https://github.com/new-Sinote/Tessera/releases/download/v0.1.0/Tessera-0.1.0-setup.exe)

The installer doesn't need admin rights. It installs to `%LOCALAPPDATA%\Programs\Tessera`, and uninstalling keeps your profile in `%APPDATA%\Tessera`.

The build isn't code-signed, so Windows SmartScreen will warn you. You can check the download against this SHA-256:

```text
C91ED112FDD4CD8D72EAE4882589D21032C3E7D2F0FE586BF6AF1859F4C42683
```

## What it does

**Tabs and layout**
- Spaces keep cookies and storage separate. You can rename or reorder them without losing anything.
- Split view holds up to four panes and is restored next time.
- Tabs can be pinned or private (private tabs write nothing to disk). Idle tabs are discarded or archived to save memory, with exemptions.
- Sessions are restored, including after a crash.
- The sidebar has Essentials and a Library for bookmarks, history and downloads.

**Privacy**
- Ads and trackers are blocked by a bundled copy of uBlock Origin Lite.
- Third-party cookie blocking, HTTPS-first, tracking-parameter stripping and reduced fingerprinting.
- Shields settings can be overridden per site, and sites have to ask for permissions.

**Everything else**
- Downloads can be paused, resumed and cancelled. Risky file types need confirmation. An optional helper, Prism (off by default), speeds up some public HTTPS downloads.
- Passwords are stored in a local vault, encrypted with DPAPI and unlocked with Windows Hello. You can import CSVs from Chrome, Edge, Firefox, Bitwarden and 1Password.
- Local WebExtension packages can be installed from Settings. The Chrome and Firefox web stores aren't supported.
- First-run setup asks which browser you're coming from and offers presets. It only checks which browsers exist, and doesn't read their profiles.

## What it doesn't do

- No form autofill. The vault covers HTTP auth and stored logins only.
- No passkeys (WebAuthn) and no Widevine DRM. Assume live H.264/AAC won't play; it hasn't been tested.
- No Safe Browsing and no Tor.
- DevTools is only available if you set `TESSERA_DEVTOOLS=1`.
- Screen readers can't read page content.
- IME input and 150% display scaling haven't been checked.

I've only tested it on one Windows 11 machine at 100% scaling. I also haven't measured it against other browsers, so I don't claim it's faster or lighter.

The browser shell makes no background network requests and never uploads crash reports. [PRIVACY.md](PRIVACY.md) has the details, and `tessera://engine` lists network activity inside the browser.

## Requirements

- Windows 11 x64 (Windows 10 is untested)
- Direct3D 11

The CEF runtime ships with the app.

## Building from source

You need Rust 1.95 or newer and the MSVC toolchain (run `vcvars64.bat` or use a Developer PowerShell). Offline builds work once dependencies are cached.

The sandboxed bundle is the recommended build. Clear any proxy variables first.

```powershell
cd prototype\tessera-gpui
cargo build --offline --release --features sandbox --lib
powershell -File ..\..\scripts\bundle-sandbox.ps1 -Release
.\target\bundled-release\tessera_gpui.exe
```

There's also an unsandboxed build, meant only as a fallback:

```powershell
cd prototype\tessera-gpui
cargo build --offline --release
.\target\release\tessera-gpui-spike.exe
```

To build the installer, you need NSIS 3 (`winget install NSIS.NSIS`, or point `TESSERA_MAKENSIS` at it):

```powershell
powershell -File scripts\build-installer.ps1   # output: dist\Tessera-0.1.0-setup.exe
python scripts\build_icon.py                    # only after changing assets\logo.png
```

### Tests

Run these in both crates:

```powershell
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
```

As of 2026-12-27, all tests pass: 22 extension runtime, 320 browser and 149 GPUI. When launching a test build, set `$env:LOCALAPPDATA` to a temp folder so your real profile isn't touched.

## How it's put together

```text
assets/                  logo, icon, uBlock Origin Lite, Prism provenance
docs/                    research, decision records, screenshots
packaging/               NSIS installer script
prototype/
  tessera-gpui/          the UI
  tessera-browser/       core library: tabs, Spaces, storage, CEF backend, vault
scripts/                 bundling, installer and icon scripts
.github/workflows/       CI: fmt, clippy, tests, bundle, license, audit, SBOM
```

GPUI draws the window and internal pages. Each web tab is a CEF native child window placed over the content area, which split view divides up. Privacy rules are applied in CEF's request, resource and permission handlers.

Earlier versions tried Servo and WebView2. Both were removed, and [the engine comparison](docs/prototype/ENGINE_COMPARISON.md) explains why.

More reading: [security policy](SECURITY.md) and the [knowledge base](docs/knowledge-base/README.md).

## License

Tessera's code and docs are under [Apache 2.0](LICENSE) (see also [NOTICE](NOTICE)). The name "Tessera" is provisional until a trademark review.

Bundled third-party software keeps its own license:

- CEF: BSD-3-Clause (Chromium has its own notices)
- uBlock Origin Lite: GPL-3.0, unmodified and shipped separately ([details](assets/extensions/README.md))
- Geist fonts: SIL OFL 1.1
- Lucide icons: ISC
- Prism: MIT for its own code; its components vary ([details](assets/prism/README.md))
