# Preservation branch manifest

Branch: `agent/ecc-and-research-preserve`
Base: `agent/overnight-2026-12-20` at `34c02a6e2130ff9069694f2f75c1ae6921bef365`

Purpose: keep user-owned `.opencode/`, `docs/research/`, and the local ECC checkout off the overnight branch so overnight work cannot modify or accidentally commit them.

## Included

- `.opencode/opencode.json` — local modified version preserved exactly as staged.
- `.opencode/agents/` — 4 untracked agent files.
- `.opencode/backups/` — 1 backup file.
- `docs/research/` — 14 untracked research documents.

## ECC archive

- Nested repository: `https://github.com/affaan-m/ecc.git`
- Commit: `831f8b447c4e58be4561bc9f26e576a9ddd23bd8`
- Archive: `preserved/ecc-main-831f8b44.tar`
- Archive SHA-256: `E02FEAF9DA485A7BB03337448A6AE7607F9BD07B562782ADED09F53C30E01F38`
- Archive size: 73,687,040 bytes
- Local overlay: `preserved/ecc-local-overlay/` — 19 untracked files under `ecc/.opencode/agents/` (119,004 bytes), extracted over the archive when restoring.

The working `ecc/` directory also contains generated dependencies/build output (about 232 MB total on disk). Those generated files are intentionally not committed; restore ECC from the archive above and rerun its install/build steps if needed.
