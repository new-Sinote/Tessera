# Release — Tessera

**Status: unsigned prototypes only.** Signed releases are backlog
R4/R5 (owner-held keys) and are `not implemented`.

## What exists (`verified` for what it is)

- Bundled sandbox layout: `tessera_gpui.exe` (CEF `bootstrap.exe`) +
  `tessera_gpui.dll` + CEF binaries via `scripts/bundle-sandbox.ps1 -Release`.
  Sandbox is ON in this layout (child command lines verified free
  of `--no-sandbox`).
- Plain-binary escape hatch: `--no-default-features` builds run
  with `no_sandbox = 1`, labelled as such in the UI.
- Internal update policy (SECURITY.md): critical ≤7 days, high
  ≤14 days from a fixed CEF build; no public SLA until R5 is
  rehearsed twice.

## Deliberately not done

- No signing, no public artifacts, no auto-update channel (R4).
- No release rehearsal/rollback drill (R5) — owner-gated.
- "Tessera" name/trademark uncleared; Apache-2.0 licence covers
  code only (G3/G7).
