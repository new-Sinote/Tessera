# Tarn UI reference snapshot (NOT compiled)

Verbatim copy of Tarn's GPUI UI source, imported 2026-12-21 at the
owner's direction ("copy the UI one for one … basically code
copy"; top-level `LICENSE` authoritative per the permanent
snapshot rule in `AGENTS.md`).

- **Source snapshot:** `C:\Users\Me\Downloads\tarn-browser-main`
- **Contents:** `crates/ui/src/*.rs` (theme, glass, controls, icon,
  menu, motion, glide, progress, text, text_input — 10 files) +
  its generic `icons/*.svg` set, plus the window-shell files from
  `crates/app/src/` (`browser.rs`, `toolbar.rs`, `sidebar.rs`,
  `tabs.rs`, `spaces.rs`, `content.rs`, `address.rs`, `toast.rs`,
  `shared.rs`, `lib.rs`, `browser/command_bar.rs`) — 22 `.rs`
  files / 125 files total. **Excluded on purpose:** Tarn brand
  marks and service logos (`brand/`, `brands/`), the AI assistant,
  sync, and extensions subsystems (Tessera product rules: no
  logos, no AI/agent/MCP features).
- **Status: reference only — outside `src/`, never compiled.**
  Tarn targets raw GPUI 0.2.2 (vendored, with custom
  `paint_glass` Liquid-Glass backing); the spike runs gpui-kit
  (GPUI 0.3.0), so live ports in `../../src/` copy Tarn's tokens,
  layout, and component shapes onto gpui-kit APIs. The native
  Liquid-Glass backdrop blur has no gpui-kit equivalent; the live
  shell uses Tarn's **Solid** style values.
