# Performance — Tessera

**No published numbers.** Per the honesty rules (no fabricated
benchmarks), this file records *what is measured and how*, not
claims. Benchmarks themselves are owner-gated (backlog R6/R7).

## What exists (`partial` — instrumentation present, numbers unproven)

- Startup: no built-in filter-list parse; the extension host initializes
  lazily and the bundled uBlock Origin Lite extension owns DNR rulesets
  and content scripts. No startup number is claimed until measured.
- Tab lifecycle: discard/archive policy (R4a) frees renderer memory
  for idle tabs; audible/pinned/split tabs are exempt.
- Storage: WAL + `wal_checkpoint(PASSIVE)` + `PRAGMA optimize` at
  open (F12); session saves debounced ~500 ms (F13).
- GPU: hardware attempted by default; `--disable-gpu` only via
  `TESSERA_DISABLE_GPU=1` or `--safe-mode` (F4).

## What would be needed for claims (`not implemented`)

- Repeatable startup/629-tab/memory measurements on named hardware
  with the harness recorded in QA; until then, no performance claim
  ships in the README beyond "designed for low memory".
