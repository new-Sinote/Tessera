# Bundled Prism sidecar (pinned)

- **Version:** 1.4.4 (Windows x64 portable)
- **Source zip:** `Prism-1.4.4-windows-x64-portable.zip` from
  https://github.com/FortoGraphy/prism-download-manager/releases/tag/v1.4.4
- **SHA-256 (zip):**
  `fd1c4c988f1b1ea613b8373083084cc5710427bf12d0d0bceafedc6096c8b9fc`
- **License:** MIT for Prism's own code (see the bundle copy of the
  license in `prism/LICENSE.txt` when present; upstream:
  https://github.com/FortoGraphy/prism-download-manager/blob/main/LICENSE).
  Bundled/downloaded components (yt-dlp, ffmpeg, …) keep their own
  licenses — see upstream `THIRD_PARTY.md`.
- **Bundled files:** `prism.exe` and `prism-native-host.exe` only,
  copied by `scripts/bundle-sandbox.ps1` from a checksum-verified
  portable zip into `prism/` beside `tessera_gpui.exe`.
- **Use:** opt-in only (Settings → Privacy → Prism downloads).
  Eligible public HTTPS GET auto-save downloads are handed to
  `prism-native-host add <url> --json`. Prism must have its own
  MCP/CLI permission enabled (Prism Settings → MCP & CLI); without
  it the helper refuses and Tessera falls back to CEF. No cookies,
  POST bodies, or private-tab downloads are ever handed over.

To update: download the new portable zip, verify SHA-256 against
the release page, replace these two binaries, and edit this file.
