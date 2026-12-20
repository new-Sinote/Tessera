# QA — Tessera

**Status labels:** `verified` = tests + live run this build;
`partial` = code + unit tests, live proof incomplete;
`not implemented` = backlog item not built.

## Gate (run before every commit, per backlog)

`cargo fmt --check`, `cargo clippy --offline --all-targets -- -D warnings`,
`cargo test --offline`, `cargo build --offline --release`, plus one
live isolated-profile launch for engine/UI tasks (`partial` when the
screenshot driver hits foreground races — the launch + clean exit is
still recorded).

Current suite: 130 tests (`verified`).

## Coverage map

| Area | State | Evidence |
|---|---|---|
| Settings (F2–F4) | `verified` | preset determinism, migration, seal/tamper, safe-mode flag tests |
| Error pages (F7) | `partial` | DNS/TLS/Offline/crash classification tests; pixel proof pending driver race |
| Omnibox trust (F8) | `partial` | search-template vectors, ranking, denied-host memory tests; dropdown pixels pending |
| Modal owner (F10) | `verified` | counter/kind/focus test (MISTAKES #41 class) |
| Downloads (F11) | `partial` | temp/finalize/zero-byte file tests; live UI download pending driver |
| Storage (F12) | `verified` | corrupt-quarantine, backup-on-migrate, read-only tests |
| Session (F13) | `verified` | restore-policy + debounce tests |
| Library (F14) | `partial` | retention/never-remember/clear tests; folder UI + retention picker pending |
| Permissions (F15) | `partial` | expiry/purge/export/revoke tests; in-use chips pending (no CEF callback) |
| Engine state (F16) | `partial` | behaviour-identical extraction; registry migration deferred (see cef_state docs) |
| i18n (F20) | `verified` | second-language load + fallback tests |
| Private audit (F21) | `verified` | writer enumeration + cross-check test |
| DLL hardening (S1) | `partial` | allowlist test; ProcessImageLoadPolicy pending GPU/sandbox proof |
| Profile ACL + vault lock (S2) | `partial` | lock state-machine tests; live workstation-lock untested (needs human lock) |
| Job object (S3) | `verified` | force-kill reaps all 5 helpers (live, 2026-12-20) |
| Network inventory (S5) | `verified` | inventory-completeness test + endpoint audit |

## Blocked by humans/hardware (not run)

- F5 Narrator/NVDA, F6 IME/scaling/Win10, S4 Hello prompts — need a
  human at the machine. Recorded as blocked, never faked.
- F17 real-site matrix + CDP harness — needs G4 DevTools (pak missing).
- F9 login-on-3-sites — needs live sites + human accounts.
