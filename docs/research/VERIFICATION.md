# Verification Gate Results

**Date:** 2026-12-18 · **Author:** `repository-researcher` (SubQ team),
consolidated by SubQ · **Working tree:** as-is (no stash, no edits).

All three commands ran from `prototype/tessera-browser` with the MSVC
`vcvars64.bat` environment loaded per `CONTEXT.md` and upper/lower-case proxy
variables cleared.

| Command | Result | Evidence |
|---|---|---|
| `cargo fmt --check` | **Pass** (`0`, 0.26 s) | No output |
| `cargo clippy --offline --all-targets -- -D warnings` | **Pass** (`0`, 1.94 s) | `Finished dev profile [unoptimized] target(s) in 1.81s`; no diagnostics |
| `cargo test --offline` | **Pass** (`0`, 3.52 s) | `running 60 tests` -> `test result: ok. 60 passed; 0 failed; 0 ignored` |

PowerShell printed `NativeCommandError` for Clippy because Cargo writes progress
to stderr under `2>&1`; Clippy itself exited 0 with no warnings.

## Test count correction

The test run reports **60** tests, not the 52 cited in `CONTEXT.md` (line 113)
or 46 in `README.md:83` / `docs/prototype/DEVELOPMENT_REPORT.md:26`. An earlier
grep-based count in the repository audit reported 57 because its path glob
missed 3 tests in `src/theme.rs`. The authoritative count is the test binary
output: **60 passing**.

Documentation should be regenerated from the actual run rather than hand
maintained; this is recorded as a doc-hygiene issue in `REPOSITORY_AUDIT.md`.
