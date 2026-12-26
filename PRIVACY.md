# Privacy — Tessera

**Status: Verified against the current build (2026-12-20).** Every
claim below is labelled `verified` (enforced in code and tested),
`partial` (enforced with a documented gap), or `not implemented`
(designed, sends nothing today). The machine-readable inventory is
`core::network::NETWORK_ENDPOINTS`, rendered in Settings → Privacy →
Network activity.

## What leaves this machine

| Traffic | State | Notes |
|---|---|---|
| Web pages you visit (CEF/Chromium) | `verified` | Normal browser traffic. Third-party cookies blocked, HTTP upgraded to HTTPS, ads/trackers and cosmetic filtering handled by the bundled uBlock Origin Lite extension (DNR rules + content scripts; settings toggle enforced). |
| Address-bar search | `verified` | DuckDuckGo template; only on submit; sends your query text. |
| Weekly version-only update check | `not implemented` | Designed (backlog D3), not wired. Sends nothing today. |
| Filter-list refreshes | `not implemented` | Bundled uBlock Origin Lite rulesets are local (`assets/extensions/ublock-origin-lite/`). No extension/rule-list refresh fetch exists yet. |
| Safe Browsing | `verified` (none) | Owner decision G5: **none**. Tessera sends no URL-reputation lookups and ships no Safe Browsing list. |
| Crash reports | `verified` (local-only) | Owner decision S8: **local-only, no upload server**. `crash_reporter.cfg` has no ServerURL; dumps stay under `%LOCALAPPDATA%\Tessera\User Data`. Nothing uploads. |
| Telemetry / analytics | `verified` (none) | Tessera ships no telemetry. No analytics SDK, no version ping, no identifier. |

Method (S5): every `https://` literal in `src/` was audited 2026-12-20.
The only network-shaped constants are the DuckDuckGo search template
(user-initiated) and test fixtures. `remote_debugging_port` is `0`
(closed) unless `TESSERA_DEVTOOLS=1`.

## What stays on this machine

- **Profile DB** (`%APPDATA%\Tessera\profile.db`): history, bookmarks,
  downloads, permissions, session, sealed credentials. `verified` —
  SQLite store, main-thread only; corrupt DBs are quarantined, never
  crash-looped (F12).
- **Settings** (`%APPDATA%\Tessera\settings.json`): single file,
  DPAPI-sealed with a `.trusted` copy + HMAC-SHA256 seal (F3).
  The seal stops other users and offline edits; it does not stop
  malware running as you. The docs say so; so does the UI.
- **Private tabs** (`verified`): ephemeral request context; every
  DB writer is gated (F21 audit enumerates them in `ui/mod.rs`).
- **Never-remember hosts** (`verified`, F14): `record_visit` skips
  hosts on the list.
- **Permissions** (`verified`, F15): SQLite is authoritative,
  exportable as JSON; default is ask-first; temporary grants expire;
  revoke is instant (DB row + cache cleared).

## Known gaps (honest list)

- `verified` — Crashpad dumps are local-only by owner decision S8;
  there is intentionally no upload server or upload preview flow.
- `partial` — Fingerprint reduction lowers entropy; it does not make
  you anonymous (S7 keeps reduction without randomisation).
- `not implemented` — Update check and filter-list refresh (above).
