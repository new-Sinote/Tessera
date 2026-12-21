> **EXECUTED / SUPERSEDED.** This spike design was executed; the GPUI shell shipped and the prior shell was retired. Retained as the dated design record.

# Tessera GPUI spike design

## Intent

Test whether Tessera can move from its egui shell to a GPUI Kit shell without losing the working CEF 158 engine, windowed child-HWND rendering, focus ownership, IME, or clean shutdown. The spike uses Orbit's sidebar-first browser layout as the visual/interaction reference, adapted to Tessera's existing session/engine APIs (visual identity follows Orbit's glass language per the ruling below, not the Pure Black palette).

## Goals

- Create an isolated `prototype/tessera-gpui` crate.
- Build a GPUI Kit window with:
  - top drag strip and sidebar toggle;
  - sidebar containing Space navigation and vertical tab rows;
  - compact back, forward, reload/stop controls;
  - address pill opening an editable omnibox;
  - a rounded floating page area.
- Reuse Tessera's existing `core` session and CEF engine.
- Keep the egui application untouched and buildable.
- Prove one live CEF page, navigation, resize/DPI behavior, focus transfer, IME input, and clean process shutdown on Windows.

## Non-goals

- No production cutover from egui in this spike.
- No Orbit source, assets, branding, agent features, extensions, sync, telemetry, or WebView2 backend.
- No new browser features beyond those needed to prove the shell seam.
- No changes to CEF handlers or engine behavior unless required to expose the existing engine to a GPUI-owned parent window.

## Constraints

- Tessera remains CEF-only; WebView2 is not an acceptable substitute.
- The existing CEF engine uses a windowed ALLOY child HWND. GPUI windows are native top-level windows, so the spike must prove that the child can be parented, positioned, shown/hidden, focused, and destroyed safely.
- The spike follows Orbit's glass visual language (translucent surfaces, light/dark system appearance, Space-tinted backdrop). Tessera's Pure Black palette is not carried into the GPUI spike; the final cutover may revisit palette policy separately.
- Honest copy, density, UI zoom, and high-contrast behavior remain product constraints.
- Orbit is GPL-3.0-only in the supplied snapshot. Do not copy Orbit code or assets. Reimplement the observed layout pattern independently using GPUI Kit components and Tessera code.
- Dependencies must be checked with Cargo before adding. The intended GPUI stack is `gpui-kit = 1.0.0` with its default component/assets features unless the build proves a narrower feature set is required.

## Approaches considered

1. **Isolated GPUI spike reusing Tessera core/engine (chosen).** Lowest regression risk; validates the hard native-window seam before committing to a rewrite.
2. **Replace the egui shell in the existing crate immediately.** Faster apparent progress, but mixes framework migration, event-loop replacement, focus/IME changes, and UI parity into one risky change.
3. **Copy Orbit's app/profile code.** Rejected: incompatible feature set, different persistence/settings model, and GPL-3.0 code-copying constraints.

## Architecture

### Crate boundary

`prototype/tessera-gpui` is a separate Cargo package. It depends on the existing Tessera library for `core` and `engine` types where practical, but owns its own GPUI application entry point and shell entities.

The existing engine constructor currently accepts a winit `Rc<Window>` and extracts its Win32 HWND. The spike must generalize that seam to accept a parent HWND without changing CEF behavior. The preferred shape is a small engine constructor that takes an already-created `CefState`/waker plus parent HWND, with the existing winit constructor delegating to it.

### GPUI shell

The root view follows GPUI Kit's retained-entity model:

- `BrowserShell` entity owns the `Session`, the engine facade, omnibox `Entity<InputState>`, sidebar visibility, and dialog/modal state needed by the spike.
- Render composition is sidebar-first: left sidebar, then a flexible page column.
- The page column reserves a measured content rect for the CEF child. GPUI must report that rect in physical pixels after layout/prepaint so the engine can position the child HWND.
- The address pill initially displays the active URL. Clicking or pressing Ctrl+L focuses the GPUI input; Enter submits through the existing omnibox parser and session navigation path.
- Back/forward/reload call existing session/engine paths. Reload uses the existing reload behavior; stop uses the existing find/stop path only if already exposed, otherwise it remains reload-only in the spike and is recorded as a parity gap.
- Tab rows are domain-keyed by stable tab ID. Space rows switch the active Space. New-tab and close-tab controls use existing `Session` methods.
- Internal `tessera://` pages remain shell-drawn. The spike's first internal pages are New Tab and a minimal Settings placeholder that honestly states GPUI parity is in progress.

### CEF embedding

- GPUI Kit's `open_window` creates the native top-level window.
- The shell obtains the Win32 HWND through GPUI's platform window handle before creating the engine.
- Existing `CefEngine` creates one windowed ALLOY child per tab and positions it from pane bounds in physical pixels.
- GPUI layout changes must call the existing reconcile path with `PaneSpec` values derived from the laid-out content rect and window scale factor.
- On window close, the GPUI host must run the existing engine shutdown sequence before dropping the parent window. Helper-process preflight must run before GPUI/CEF startup in every process role.

### Focus and IME

- GPUI focus and CEF page focus are mutually exclusive, mirroring `engine::focus::FocusState`.
- Clicking the page hands keyboard ownership to CEF; focusing the omnibox or another GPUI text field surrenders it.
- Ctrl+L focuses/selects the omnibox; Enter submits and returns focus to the page.
- IME is tested in the GPUI omnibox with a CJK IME. The spike does not pass until composition works without dropping the parent/child focus state.

### Theme

- Define a GPUI Kit theme from Orbit's glass palette roles (translucent surfaces, system light/dark, Space-tinted backdrop); Tessera's Pure Black palette is not carried into the GPUI spike (see the theme ruling above).
- Use semantic theme tokens in components; raw colors only inside the theme definition.
- Bundle or register Geist fonts with GPUI so text rendering matches the current identity. If font registration through GPUI Kit assets is not available in the pinned version, document the fallback and keep system-font fallback explicit.
- Lucide icons come from `gpui-kit-assets` where available; custom/local SVG assets are only added if the component API requires them.

## Verification

Automated:

- `cargo fmt --check`
- `cargo clippy --offline --all-targets -- -D warnings` (or the online equivalent if the new crate must download GPUI dependencies for the first build)
- `cargo test --offline` for the existing Tessera library
- spike crate build and any GPUI context tests added for shell state transitions

Live Windows checks in an isolated profile:

1. Launch the spike bundle.
2. Load a real HTTPS page in the CEF child.
3. Navigate by typing an address, use Back/Forward/Reload.
4. Create/close/select tabs and switch Spaces.
5. Resize across the content rect; move across monitors/DPI if available.
6. Click into the page, type, then Ctrl+L and type in the omnibox; test CJK IME composition.
7. Open and dismiss a shell dialog/menu above the page area.
8. Close the window normally and verify no Tessera/CEF helper processes remain.

## Exit criteria

The spike passes only if all live checks above succeed without changing CEF behavior. If the native-child seam fails, stop and keep egui; record the failure and the next smallest alternative (for example, a GPUI shell around a separate native child host reviewed as a dedicated design).

## Builder decisions left open

- Exact GPUI Kit component names and builder signatures must be read from the installed `gpui-kit 1.0.0` / `gpui-component 1.0.0` sources before coding.
- Whether `gpui-kit`'s default assets are sufficient for icons/fonts, or Tessera must register its bundled Geist fonts through GPUI's asset/font APIs.
- Whether the spike uses the existing sandbox bundle layout immediately or a plain `--no-default-features` binary for the first live check, provided the final spike check uses the same CEF mode intended for production.
