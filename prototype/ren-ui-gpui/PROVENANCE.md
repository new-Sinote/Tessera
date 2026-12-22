# Provenance & license

This crate is a translation of the user interface of **Ren Browser** into
GPUI for a standalone local UI prototype.

- Upstream project: Ren Browser (`Ren-Browser-main` snapshot supplied by the
  project owner at `C:\Users\Me\Downloads\Ren-Browser-main`).
- Upstream license: **Mozilla Public License, Version 2.0** (MPL-2.0). The
  upstream `LICENSE` file is copied verbatim to `LICENSE` in this crate.
- Translated source files keep the MPL-2.0 header:
  - `src/ui/theme.rs` ← `src/ui/theme.rs`
  - `src/ui/icons.rs` ← `src/ui/icons.rs`
  - `src/ui/sidebar.rs` ← `src/ui/sidebar.rs`
  - `src/ui/mod.rs` ← `src/ui/mod.rs` (with `src/ui/paint.rs` as GPUI plumbing)
  - `src/ui/overlays.rs` ← `src/ui/overlays.rs`
  - `src/model.rs` ← `src/tabs.rs`, `src/session.rs`, `src/memory.rs`,
    `src/ui/overlays.rs` search engines, and action handlers in
    `src/browser.rs`
- Action and keyboard semantics were adapted from `src/browser.rs` and
  `src/input.rs`.

What was removed: Servo engine types (`WebView`, `ContextMenu`,
`AuthenticationRequest`, `SelectElement`, `SimpleDialog`, `WebViewId`),
`egui`/`egui_glow`/`glow`/`winit`/`url`/`percent_encoding` dependencies, GL
framebuffer blits, and extension runtime calls. These were replaced with
small in-memory models local to this crate. No Servo or other engine code was
copied into Tessera.

Not included from Ren Browser: the engine, content process, extension system,
session persistence, and installer.

## Tessera design-system additions

The sidebar's visual layer (geometry and dark tokens) borrows Tessera's own
Zen-glass / Tarn Solid design system from `prototype/tessera-gpui/src/theme.rs`
and `src/shell/sidebar.rs` (Apache-2.0 project code, not Ren code). Ren's
MPL-2.0 headers and action/hit-region semantics are preserved in the modified
sidebar file. Third-party font assets: Geist Regular/Medium/SemiBold by Vercel
and basement.studio, licensed under the SIL Open Font License 1.1
`assets/fonts/LICENSE.txt` / `assets/fonts/OFL.txt`.

## Vendored resolution stub

`vendor/gpui-platform-web` is copied from `prototype/tessera-gpui/vendor`
(Apache-2.0, Tessera project) and is a dependency-resolution stub for the
wasm-only `gpui_platform_web` crate; it is never compiled on Windows.
