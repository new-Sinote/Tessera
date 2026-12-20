# Echo research import (local snapshot)

Verbatim copy of the Echo snapshot's documentation, imported
2026-12-21 at the owner's direction ("import Echo docs/research …
into the Tessera repo").

- **Source snapshot:** `C:\Users\Me\Downloads\Echo-main`
  (read-only source; this directory is the import)
- **Contents:** the snapshot's `docs/` tree (72 files) plus its
  root `DOWNLOADS_INTEGRATION.md` — 73 files, ~1.0 MB. File names
  and contents are unchanged from the snapshot.
- **License ruling (owner, 2026-12-21):** the snapshot's top-level
  `LICENSE` ("Fully free to use") is authoritative for this local
  snapshot; conflicting older texts in the snapshot (README rights
  wording, Cargo metadata) are outdated and do not govern this
  import. This does not change Tessera's own Apache-2.0 licensing of
  its own code.
- **Use:** research reference for the GPUI spike and future parity
  work (Arc-style sidebar/Spaces/command-bar behaviour, CEF
  shutdown/startup notes, downloads). Echo's Rust code is *not*
  copied here; UI patterns adopted into `prototype/tessera-gpui`
  are adapted to Tessera's Session/CEF APIs and credited in the
  relevant `docs/research/GPUI_UI_REPLICATION.md` §10 record.

Key files: `ARC_PARITY.md`, `FUNCTIONAL_GAPS.md`,
`CEF_SHUTDOWN.md`, `CEF_BUILD.md`, `SIDEBAR_STATES_HANDOFF.md`,
`COMMAND_BAR_SIDEBAR_REVIEW.md`, `TOAST_REFERENCE.md`,
`TRANSLUCENCY_FOUNDATION.md`.
