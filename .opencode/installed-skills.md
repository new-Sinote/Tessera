# Installed skills record — 2026-12-17

All additions are project-local under `.opencode/skills/`. No global configuration,
plugins, hooks, MCP servers, CLIs, or proxies were installed or enabled.

## Sources verified

| Requested skill | Upstream | Commit installed | Latest release tag | License | Installed IDs |
|---|---|---|---|---|---|
| Ponytail | <https://github.com/DietrichGebert/ponytail> | `c01848810e995f356b91dfcf5d1d24fa8c5dda67` (2026-12-14) | `v5.4.0` (2026-12-12) | MIT | `ponytail`, `ponytail-audit`, `ponytail-debt`, `ponytail-gain`, `ponytail-help`, `ponytail-review`, `ponytail-task-to-pr` |
| Superpowers | <https://github.com/obra/superpowers> | `522986dabe61efd8bee711a6ffe30df679cf6195` (2026-12-11) | `v7.1.0` | MIT | All 15 skills from `skills/`: `brainstorming`, `diagnosing-superpowers`, `dispatching-parallel-agents`, `executing-plans`, `finishing-a-development-branch`, `receiving-code-review`, `requesting-code-review`, `subagent-driven-development`, `systematic-debugging`, `test-driven-development`, `using-git-worktrees`, `using-superpowers`, `verification-before-completion`, `writing-plans`, `writing-skills` |
| Grill Me | <https://github.com/mattpocock/skills> | `0cf239c83ccd814b53e8d526dd7bef0e9a49aca3` (2026-12-16) | `v1.3.2` (2026-10-29) | MIT | `grill-me`, `grilling` (Grill Me delegates to Grilling) |
| Caveman | <https://github.com/JuliusBrussee/caveman> | `c5fea1e0b4f1a619f1c92f0ca5faa78d746bff97` (2026-12-08) | `v5.1.0` (2026-11-29) | Apache-2.0 | `caveman`, `ultracave`, `megacave` (core voice and its two modes) |

Graphify was not installed. Each upstream's GitHub API metadata confirmed the
repository is active, not archived, and the declared license matches the
repository `LICENSE` file.

## Installed files

Copied byte-for-byte from shallow clones; every copied file's SHA-256 matched
its source. Supporting reference/script files shipped inside the upstream
skill directories were copied with them. No upstream scripts, hooks, or
installers were run.

| Group | Skills | Files | Bytes | Fileset SHA-256 |
|---|---:|---:|---:|---|
| Ponytail | 7 | 7 | 30,465 | `75eff22e74014069dbc30bc1c5fbb226841b08c09c1d8487bf2c8ef03e5005a2` |
| Superpowers | 15 | 81 | 467,368 | `3fb73a650f04ff359efb3ac48c0dde80c615557f2dfb24c593ab2b28ec3abe7f` |
| Grill Me | 2 | 4 | 2,373 | `8f07b67526a589e0178c3dac5f5fa8fcb18ea5fe0360a3e7761fcad09fc8a127` |
| Caveman | 3 | 6 | 14,773 | `18ae334e02f927e76796cb90ccc98401d95880a7932c05d2cd452350227c4938` |

Fileset hashes cover sorted `relative-path:size:sha256` lines for the installed
files in that group. Active skills total 37 (10 pre-existing + 27 new).

## Deliberately not installed

- **Ponytail:** OpenCode plugin, lifecycle hooks, `commands/`, `AGENTS.md` ruleset
  overrides, benchmark/install scripts, and Claude/Codex/Gemini/etc. adapters.
  The seven skills are the upstream skill-only install.
- **Superpowers:** `.opencode/plugins/superpowers.js`, bootstrap injection,
  hooks, agents, commands, and other harness plugins. The raw skill library is
  installed; skills that refer to `superpowers:<name>` map to the bare IDs above.
- **Caveman:** installer, proxy, CLI, MCP shrink, browse/trim engine, hooks,
  `AGENTS.md` rule injection, and `caveman-compress` / `caveman-stats` /
  `cavecrew` extras. Only the three core voice skills were installed.
- **Graphify:** excluded for now as requested.

## Notes

- Four skills originally set `disable-model-invocation: true` and were therefore
  user-invoked only: `grill-me`, `megacave`, `ultracave`,
  `ponytail-task-to-pr`. OpenCode confirmed the other 23 new skills as
  advertised to the model. Six more were later hidden from the model list; see
  Local adjustments below.
- `brainstorming` includes an optional visual companion server script that
  references a brand image at `https://primeradiant.com/...`; it is not run
  automatically. Upstream honors `SUPERPOWERS_DISABLE_TELEMETRY` to disable
  that asset load.
- No existing skill directories or config entries were modified. To undo the
  installation, remove the 27 directories listed above from `.opencode/skills/`.

## Local adjustments — 2026-12-17 (auto-invocation fixes)

Research into OpenCode 2.5.1 not auto-invoking skills produced three local
changes. The table above records the upstream-copied state; the post-patch
hashes are below.

1. **`AGENTS.md`** gained a `## Skills` section instructing the model to scan the
   available-skills list and load matching skills first, with short routing
   hints and a reminder that hidden skills are user-invoked only.
2. **Superpowers ID references:** 57 `superpowers:<id>` references across 24
   files in 15 Superpowers skill directories were changed to bare `<id>` to
   match the installed OpenCode skill IDs. `grill-me/SKILL.md` now names the
   `skill` tool and the `grilling` ID explicitly.
3. **Curated model-visible list:** `using-superpowers`, `diagnosing-superpowers`,
   `writing-skills`, `ponytail-help`, `ponytail-gain`, and `ponytail-debt` now
   carry `metadata.opencode/autoinvoke: false`. They stay installed and
   loadable by explicit `@mention`/ID, but are no longer advertised to the
   model. Advertised skills: 27 (was 33); hidden/user-invoked: 10 (was 4).
   Adding `linux-to-windows-port` below brings the totals to 38 active,
   28 advertised, and 10 hidden. Restoring seven skills from the disabled
   archive below brings the current total to 45 active: 35 advertised and
   10 hidden.

Post-patch integrity (same fileset hashing method as above):

| Group | Skills | Files | Bytes | Fileset SHA-256 |
|---|---:|---:|---:|---|
| Ponytail | 7 | 7 | 30,588 | `a16ae1bfc649b68ff1fe8fd99487bad8dbc23e7dca246fec01337ed599230881` |
| Superpowers | 15 | 81 | 466,801 | `039127ab33d76b34fc6e1883d81fcb4ae71a4be04c6e66d3a584aca407d3d1f5` |
| Grill Me | 2 | 4 | 2,421 | `0965f4c90d45c24afb6458087cba913da191f6f5b3cf10369aceb31006580e8f` |
| Caveman | 3 | 6 | 14,773 | `18ae334e02f927e76796cb90ccc98401d95880a7932c05d2cd452350227c4938` |

Pre-patch copies of `AGENTS.md`, `installed-skills.md`, and all 27 installed
skill directories are in
`C:\Users\Me\AppData\Local\Temp\opencode\auto-invoke-fix-backup-20261217-015002\`.

## Local custom skills

- `linux-to-windows-port` (added 2026-12-17) — project-local skill derived from
  the user's porting notes. Covers native Windows API mapping, incremental
  `#[cfg(windows)]` porting, and Lightforge-specific TACT/CASC, game-management,
  compatibility, architecture, performance, and parity rules. Licensing is an
  explicit project decision: GPL is not automatically rejected, and Lightforge's
  GPL-3.0 obligations apply when porting its code.

## Restored from disabled archive — 2026-12-17

Reviewed `.opencode/disabled/skills/` (39 archived skills) and restored the seven
selectively useful ones to `.opencode/skills/`:

- `rust-review` — Rust idiom/API review skill; pairs with active
  `rust-best-practices`.
- `m01-ownership`, `m06-error-handling`, `m07-concurrency`, `m10-performance`,
  `m11-ecosystem` — Rust deep-dives relevant to the Lightforge Windows port.
- `safe-anything` — security audit workflow; `.opencode/bin/safe-anything.exe`
  is already on disk and reports version 1.2.1.

`m11-ecosystem/SKILL.md` was made OpenCode-compatible: its Claude Code
dynamic-context command (`` !`grep ...` ``) was replaced with a plain
instruction to read `Cargo.toml` or run `cargo metadata --no-deps --format-version 1`.

Still archived: the LSP-dependent navigator skills, `rust-router`,
`coding-guidelines`, `core-*` support skills, `fast-*` skills (depend on the
disabled Fast Anything V3 MCP), `ohmyrust` / `rust-anything` / `rust-port`
(overlap or too heavy), and the remaining `m*` modules. Note that restored and
active skills still cross-reference some archived `m*` IDs (`m02-resource`,
`m03-mutability`, `m04-zero-cost`, `m05-type-driven`, `m09-domain`,
`m12-lifecycle`, `m13-domain-error`, `m14-mental-model`, `m15-anti-pattern`).

Pre-restore copies of `installed-skills.md` and the seven restored directories
are in
`C:\Users\Me\AppData\Local\Temp\opencode\archive-restore-backup-20261217-020143\`.

Remaining known limits: no OpenCode 2.5.1 setting forces skill invocation;
`@skill-id` mentions must be picked from the popup because of upstream issue
#71327; `/caveman`, `/ponytail`, and hook references inside upstream skill
text are not registered commands or hooks in this project.
