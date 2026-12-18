# Skills Installation Report — Tessera (2026-12-18)

Autonomous research/install task: discover, evaluate, acquire and install the
best agent skills for the Tessera browser (Rust + egui + CEF 158.1.1, SQLite
planned). Docs/skills only — no product code changed.

## Existing setup before this task

- Project (`.opencode/skills/`, 47 dirs): Rust core suite
  (`rust-best-practices`, `rust-review`, `m01-ownership`, `m06-error-handling`,
  `m07-concurrency`, `m10-performance`, `m11-ecosystem`, `unsafe-checker`),
  workflow (`ponytail` suite, `systematic-debugging`,
  `test-driven-development`, `verification-before-completion`,
  `brainstorming`, `grilling`, `writing-plans`, `executing-plans`,
  subagent/worktree skills), domains (`domain-web/-cli/-embedded/-ml/…`),
  `linux-to-windows-port`, `safe-anything` (security audit), `opencode`,
  `analyzing-video` (installed earlier this session from
  `bsisduck/video-analyzer-skill`).
- Universal (`.agents/skills/`): `find-skills` (vercel-labs, installed via
  `npx skills add` earlier this session; installer flagged Snyk CRITICAL —
  see its page before trusting its install advice).
- No global skills configured. Gaps vs. the brief: CEF/Chromium embedding,
  egui-specific practice, SQLite/rusqlite, browser-feature engineering,
  CI/release, profiling (beyond generic `m10-performance`).

## Discovery method

`npx skills find` per domain (egui, cef chromium, sqlite rusqlite, windows
desktop, github actions ci, rust profiling), skills.sh leaderboard scan, and
GitHub repository search. **Discovery on skills.sh lists installs, not trust** —
every candidate below was cloned/fetched and its `SKILL.md` (and scripts, if
any) inspected before installation. Nothing was executed from candidate repos.

## Installed (7 external)

| Skill | Source | Credibility signals | Install method |
|---|---|---|---|
| `egui` | gregorycarnegie/egui-agent-skills | 117 installs (skills.sh); repo has evals/CI/examples; MIT AND BSD-3-Clause | Manual copy from inspected clone → `.opencode/skills/egui` (+LICENSE) |
| `egui-ui-design` | same suite | 124 installs; MIT AND BSD-3-Clause | Manual copy → `.opencode/skills/egui-ui-design` |
| `egui-review` | same suite | 80 installs; MIT AND BSD-3-Clause | Manual copy → `.opencode/skills/egui-review` |
| `egui-kittest` | same suite | 67 installs; MIT | Manual copy → `.opencode/skills/egui-kittest` |
| `egui-profiler` | same suite | 44 installs; MIT | Manual copy → `.opencode/skills/egui-profiler` |
| `rusqlite-guide` | daiki48/dotfiles (`.claude/skills/rusqlite-guide`) | 30 installs; single-file guide, no scripts | Manual copy of SKILL.md → `.opencode/skills/rusqlite-guide` |
| `github-actions-efficiency` | github/awesome-copilot | 3.6K installs; official GitHub org | `npx skills add github/awesome-copilot@github-actions-efficiency -a opencode` → `.agents/skills/github-actions-efficiency` (SKILL.md + 4 references) |

Notes: the egui suite targets egui 0.36 and *instructs* checking names
against the locked version's source — we are on 0.38.1
(`prototype/tessera-browser/Cargo.toml`), so treat its API tables as
"verify in lockfile source," which the skill itself mandates. The suite's
`eframe-project` skill was **not** installed (Tessera uses raw winit +
egui_glow, not eframe) nor were its eval/example apps. `egui-kittest` needs
the `egui_kittest` dev-dependency (and an AccessKit-compatible setup) when
adopted; `egui-profiler` needs samply/puffin/Tracy at profiling time (later
phase). `github-actions-efficiency` needs `gh`/workflow files when CI is
created (M8); its static-only mode works without them. Repo star counts for
the egui suite are low (0) — installed on inspected content quality, flagged
here so a future reader can re-evaluate.

## Created custom Tessera skills (3)

Written from this repo's actual code/docs, not invented conventions:

| Skill | Basis |
|---|---|
| `tessera-cef-integration` | `src/engine/cef.rs` patterns + MISTAKES 30-39 traps (API pin, child-HWND rules, navigation ownership, shutdown sequence, wired/unwired handlers) |
| `tessera-browser-storage` | Settings JSON pattern (`core/settings.rs`) + planned SQLite design (roadmap M2: rusqlite bundled, WAL, schema v1 tables, session blob, recording point). Explicitly states rusqlite is **planned, not yet a dependency** |
| `tessera-ui-design-system` | Pure Black tokens/rules from `docs/prototype/DESIGN_DIRECTION.md` + `DEVELOPMENT_REPORT.md` §5 (`theme.rs`): palette, Geist, Lucide, density, motion, copy voice, honesty constraints |

## Rejected candidates (inspected, not installed)

| Candidate | Reason |
|---|---|
| `minimalist-ui` (leonxlnx/taste-skill = `design-taste-frontend`) | Web-frontend skill (landing pages), plus node hook scripts that auto-run — wrong domain for native egui, unwanted execution surface |
| `agent-desktop-windows` (vercel-labs/agent-desktop) | Computer-use automation CLI, not Win32 development; needs an external binary + permissions model we don't want |
| `tenzir-cef` | "CEF" = Common Event Format (log ingestion), not Chromium Embedded Framework |
| `pingpongplus/opengod@chromium-integration` | 1 install, unvetted single-purpose repo; CEF gap is better covered by the custom `tessera-cef-integration` skill |
| `giorberr/egui-skill` | Good content and 0.38-specific notes, but duplicates the gregorycarnegie `egui` skill (chosen for depth + companion suite); keep as alternate |
| `rust-profiling` (mohitmishra786) / actionbook `m10-performance` | Duplicates installed `m10-performance` (+ new `egui-profiler`) |
| `supabase-postgres-best-practices` | PostgreSQL, wrong database (Tessera chose SQLite) |
| `frontend-design` (anthropic) et al. | Web/CSS-oriented; our UI is native egui with its own design system |

## Conflicts & precedence

- `tessera-ui-design-system` **overrides** `egui-ui-design` on visual
  language (Pure Black tokens/copy rules); generic egui ergonomics from
  `egui`/`egui-ui-design` still apply underneath.
- `egui-review` (egui-specific, read-only) complements — does not replace —
  `ponytail-review`/`rust-review` for general/Rust review; use egui-review
  for UI-stream changes.
- `tessera-browser-storage` (project schema/rules) takes precedence over
  generic `rusqlite-guide` API patterns where they differ (bundled feature,
  main-thread-only connection, recording point).
- Two install locations coexist and both are discovered by OpenCode (proved
  live this session): project `.opencode/skills/` and universal
  `.agents/skills/`. `skills-lock.json` tracks the npx-installed skills.

## Dependencies still needing manual configuration (when features land)

- `rusqlite` crate (bundled) — planned M2; `rusqlite-guide` is reference only until then.
- `egui_kittest` dev-dependency — only if/when kittest adoption happens.
- Profiler tooling (samply / puffin / Tracy) — later optimization phase.
- `gh` CLI + first workflow files — M8 CI baseline (`github-actions-efficiency` static mode works without).

## Verification

- All 10 new skills (7 external + 3 custom): `SKILL.md` present, frontmatter
  `name:` matches directory (scripted check, all OK).
- OpenCode discovery: each new skill appeared in the available-skills list
  immediately after installation in this session.
- No product code changed; `cargo` gate unaffected (run before/after on the
  orphan-fix commit series — latest: fmt/clippy clean, 52/52 tests).
- Suspicious-content scan of installed skill files: no curl/wget/eval/
  credential patterns in the egui suite or rusqlite guide; the one skill
  with auto-run hook scripts (`design-taste-frontend`) was rejected above.
