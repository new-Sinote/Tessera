# 12 - Windows Integration

**Status:** Design and implementation plan. Phase 2 prototype implements a custom undecorated window with working custom window buttons and title-bar drag/maximize; OS registration, installer, updater, single-instance, and notifications are **not** implemented.
**Evidence basis:** [RUST_STACK_AND_WINDOWS_RESEARCH.md](research/RUST_STACK_AND_WINDOWS_RESEARCH.md) (Microsoft Learn and Windows API sources are listed there), [PRIVACY_SECURITY_RESEARCH.md](research/PRIVACY_SECURITY_RESEARCH.md), [Light Browser research](research/LIGHT_BROWSER_RESEARCH.md).

## Windows-first, cross-platform architecture

The first product target is Windows 10/11 x64. Windows-specific code lives in `tessera-platform` behind traits so core/UI/engine remain portable; Linux/macOS are future targets and not verified in this workspace. **[Verified environment: Windows; other platforms unverified]**

## 1. Custom title bar and window chrome

- Create the window undecorated: winit `WindowAttributes::with_decorations(false)` / eframe `ViewportBuilder::with_decorations(false)`, resizable, with a sensible minimum size. **[Verified API direction]**
- Draw our own title bar (brand, Space name, status pill, window controls).
- **Drag:** pointer press + drag on empty title-bar area emits the platform drag command (`ViewportCommand::StartDrag` in egui) which asks Windows to move the window natively. Double-click the empty title-bar area toggles maximize/restore. **[Prototype: implemented; verify behavior]**
- **Window buttons:** custom-painted minimize, maximize/restore, close with 46x38 px hit areas, hover states, tooltips, and keyboard access where feasible. Commands: `ViewportCommand::Minimize`, `Maximize`/`Restore` toggle, `Close`. **[Prototype: implemented]**
- **Resize borders:** undecorated resizable windows rely on winit's Windows style/`WM_NCHITTEST` handling. Test edge/corner resizing on Windows 10 and 11; if hit areas are missing, add a small Windows-specific `WM_NCHITTEST` hook in `tessera-app` (must be documented; no `unsafe` without approval per AGENTS.md). **[Open verification]**
- **Snap layouts / Aero Snap:** native Snap Layouts flyout on the maximize button (Windows 11) requires custom hit-testing (`HTMAXBUTTON`) on the caption button. Defer to Stage 12 polish; basic drag-to-edge Snap should come from Windows' resizable-window handling if the window is a normal top-level window. **[Open]**
- **DPI:** per-monitor v2 awareness, scale all egui coordinates via pixels-per-point, handle `ScaleFactorChanged`. Test 100%, 125%, 150%, 200%. **[Requirement]**
- **Rounded corners / shadow:** Windows 11 applies rounded corners/shadow to normal top-level windows unless custom chrome removes them. Verify visually; optional DWM attribute to request rounded corners later. Do not rely on undocumented hacks for core function. **[Open]**
- **Mica/backdrop:** optional later; off by default for clarity/performance. **[Autonomy]**

## 2. Default browser registration (user choice only)

Microsoft's Default Programs model (per Rust stack research citing Microsoft Learn):

1. Register capabilities under `HKCU\Software\RegisteredApplications` (e.g., `Tessera` -> `Software\Tessera\Capabilities`).
2. `Capabilities` key: `ApplicationName`, `ApplicationDescription`, `ApplicationIcon`, `FileAssociations`, `UrlAssociations` (`http`, `https`), maybe `StartMenuClient`.
3. Register ProgIDs (e.g., `TesseraHTML`) with `URL Protocol` and `shell\open\command` pointing at `tessera.exe -- "%1"`.
4. Call `SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, ...)` so Windows refreshes associations and may notify the user.

**Critical:** since Windows 8/10, applications **cannot programmatically set themselves as the default browser**. The user must choose in Settings -> Apps -> Default apps. A "Set as default" button in Tessera should:
- perform registration if needed and open `ms-settings:defaultapps` (optionally with a deep link to Tessera where supported);
- never write association overrides or force defaults;
- clearly explain the step.

Windows 11 groups defaults by browser and may require the user to set both HTTP/HTTPS and file types; document it. **[Verified per Rust stack research; requirements]**

MSIX packaging may virtualize registry writes and interfere with this flow; plan a classic signed installer (WiX MSI or custom bootstrapper) for the browser role unless an MSIX spike proves otherwise. **[Open from Rust stack research]**

## 3. Protocol and file handling

- Register `http`, `https` (via default-browser flow), optional `mailto`/`webcal` only if we implement sensible handlers; external protocol prompts show the exact URL and target app, never silent launch. **[Recommendation]**
- Command line: `tessera.exe [--new-window] [--private-window] [--profile <name>] [url...]`. Handle quoting/escaping carefully; never pass untrusted raw strings to shells. **[Requirement]**
- Single instance: forward URLs/flags to the running instance and focus its window; avoid opening duplicate browser processes per launch. Use a named mutex/pipe or `interprocess` (single-instance crate 0.3.3 is stale per research). New windows can still be requested via command-line flag/secondary launches. **[Recommendation]**
- Open downloaded files only via explicit user click using `ShellExecute`/default handler; warn for executable/tricky file types. **[Requirement]**

## 4. Notifications

- Web notifications and browser notifications use Windows toast notifications via WinRT/Win32; reliable delivery requires an **AppUserModelID (AUMID)** registered by the installer and a Start Menu shortcut with matching AUMID. **[Verified per Rust stack research]**
- Libraries: `tauri-winrt-notification` 0.8.1 or `notify-rust` 4.19.0; evaluate in Stage 2/5. **[Verified versions]**
- Permission is default-deny per origin; aggregate notifications into a "quiet" state in fullscreen/focus mode; clicking activates the originating tab; respect Windows Focus Assist/Do Not Disturb. **[Requirement]**
- No notifications from the browser itself except explicit user-configured download completion or update-ready prompts (can use in-app UI instead). **[Policy]**

## 5. Installer and packaging

| Aspect | Plan |
|---|---|
| Installer type | Classic signed Windows installer (WiX Toolset MSI or a custom bootstrapper) for per-user install without admin; MSIX evaluated later (registry virtualization/default-browser risk) |
| Install location | `%LOCALAPPDATA%\Programs\Tessera` (per-user) or Program Files with admin; user data separate in `%APPDATA%`/`%LOCALAPPDATA%`; uninstall preserves or removes user data only with explicit choice |
| Registry | HKCU only for capabilities/ProgIDs; no admin, no machine-wide forced changes |
| Shortcuts | Start Menu shortcut with AUMID; optional desktop/quick-launch checkbox |
| Components | Main exe, resources (icons, fonts, WebView-independent), updater helper if needed, GStreamer runtime/plugins when media is integrated, license/third-party notices |
| Code signing | Authenticode-sign exe, helper(s), installer (EV or reputable OV cert); timestamp; SmartScreen reputation builds over time |
| Uninstall | Removes app + registry entries/shortcuts; asks about user data; leaves user-created downloads/exported files intact |
| Portable mode | Optional later (data directory next to exe via flag); must not break update/registration flows |
| Silent/enterprise | Deferred; document unsupported flags rather than pretending |

**[Recommendation based on Rust stack research]**

## 6. Automatic updates

- **Security updates are mandatory for a browser.** Ship a signed, secure update pipeline before public alpha. **[Requirement]**
- **Model:** update manifest (HTTPS) lists latest version, channels, assets, SHA-256 hashes, and detached signatures; client checks on a disclosed schedule, downloads to a staging dir, verifies signature/hash, stages installation for next restart, prompts "Relaunch to update" (never kills tabs mid-work), and keeps previous version for rollback. **[Recommendation]**
- **Crates:** `self_update` 1.4.0 (verify signature support/custom signer) or a custom updater using `reqwest` + `ed25519-dalek`/minisign-style signatures; `cargo-packager` 0.11.8 is less active per research. Decide in Stage 12. **[Verified versions]**
- **Channels:** `stable` (LTS-based engine once available), `preview` (monthly Servo releases), `nightly` for developers. Users opt into preview channels; no silent feature-channel changes. **[Recommendation]**
- **Engine updates ride browser updates:** Servo/security fixes included in product release notes. Filter lists update independently (HTTPS + checksum/signature). **[Requirement]**
- **Key management:** offline/HSM-held release signing key, separate update-manifest key, documented rotation/revocation and compromise response. **[Recommendation/Open question: who holds keys]**
- **Rollback protection:** version monotonic counter so an attacker cannot replay an older signed installer. **[Recommendation]**

## 7. Credentials, passkeys, and Windows Hello

- Store cookies/password encryption keys in OS-protected storage: DPAPI (`CryptProtectData` via `windows`) or Windows Credential Manager (`keyring` 4.2.0 crate) with per-user scope. **[Verified crates; recommendation]**
- Passwords: app-level encrypted vault tied to DPAPI; require Windows Hello or account credential re-auth before reveal/copy/export if feasible. **[Recommendation]**
- Passkeys/WebAuthn: use Windows WebAuthn APIs/platform authenticator so passkeys sync/roam per platform capabilities; must integrate at the engine network/WebAuthn level. Feasibility with Servo is an open question. **[Open]**
- Never log secrets; clear process memory where practical (`zeroize` 1.9.2 for sensitive buffers). **[Recommendation]**

## 8. Crash handling and recovery

- Engine crashes handled via `WebViewDelegate::notify_crashed`; UI remains alive and shows "Page crashed - Reload". **[Verified callback existence]**
- Browser-process panics: install panic hook that records a sanitized crash marker, exits cleanly, and on next launch offers session restore. Avoid panic across FFI/engine boundaries where possible. **[Recommendation]**
- Optional Windows Error Reporting / crash dumps: local-first; upload only with explicit opt-in and a payload preview. **[Policy]**
- Session restore stored incrementally and validated; a corrupted session file falls back to last good/blank window without crash loops. **[Requirement]**
- Safe mode (`--safe-mode`): disables extensions and custom CSS/styles, opens with software rendering if GPU init failed. **[Recommendation]**

## 9. Other Windows features (later)

- Taskbar: progress on taskbar button for downloads, overlay icon for updates (optional).
- Jump lists: recent spaces/tabs, new tab/new window/private window tasks (needs AUMID + COM registration).
- Thumbnail toolbar buttons (mute tab) optional.
- System theme/high-contrast follow.
- File association for `.html`/`.pdf` optional, only via the default-apps flow.
- Windows share charm/drag-out later.
- Game Bar/overlay compatibility and fullscreen exclusive optimizations: test later.

## 10. Privacy of OS integration

- All registry writes under HKCU, documented in an "OS integration" settings page; no background tasks or services unless required for updates (prefer in-app/startup check, not a Windows service). **[Policy]**
- No startup auto-launch by default; optional "start with Windows" is explicit.
- Update checks and filter-list updates are the only default periodic network contacts and are disclosed. **[Policy]**

## 11. Prototype status (Phase 2)

Implemented and verified in the report:

- Undecorated window with custom title bar drawn by egui.
- Custom minimize, maximize/restore, close buttons using eframe viewport commands.
- Title-bar drag and double-click maximize/restore.
- Resizable window with minimum size and centered initial placement (verify edge resize on the test machine; if it fails, document as a known prototype limitation and fix if feasible).

Not implemented in Phase 2: default-browser registration, protocol handling, single-instance forwarding, installer, code signing, auto-update, notifications, jump lists, Explorer integration, crash reporting, DPAPI storage.
