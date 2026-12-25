# Bundled extensions

## uBlock Origin Lite (pinned)

- **Version:** 2026.1223.54 (Firefox build)
- **Source:** `uBOLite_2026.1223.54.firefox.signed.xpi`
  from https://github.com/uBlockOrigin/uBOL-home/releases/tag/2026.1223.54
  (upstream home of uBO Lite; published 2026-12-23)
- **SHA-256 (source .xpi):**
  `D4DABBE5765FE2BBA2FB5F168F862CEE93D59482BBE13FFCBA74F9F044700B03`
- **Size:** 9,679,589 bytes
- **License:** GPL-3.0 — see `ublock-origin-lite/LICENSE.txt` (travels with
  the files). Tessera bundles these files unmodified; the extension is
  installed into the user profile on first run and never contacts the
  network (no new endpoint in the closed inventory).
- **Unpacked to:** `ublock-origin-lite/` (this directory). Firefox signing
  metadata (`META-INF/`) is inert payload and is ignored by the installer.

To update: download the new `.xpi`, verify size/SHA-256 against the
release page, replace this directory, and edit this file.
