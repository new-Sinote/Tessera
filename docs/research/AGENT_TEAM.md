# Multi-agent research team

Last updated: 2026-12-18. Maintained by SubQ.

This file is the persistent record of the coordinator/specialist setup so the
team survives context compaction. Update it when agents, models or delegation
rules change; do not duplicate completed research here.

## Main agent

- ID: `subq` (`.opencode/agents/subq.md`), mode `primary`, default agent.
- Model: `opencode/subq-savant-1.4-free` (SubQ Savant 1.4 Free, status beta).
- Context limit: 4,194,304 tokens; output limit: 4,194,304 tokens.
  Source: models.dev catalog for provider `opencode`, cross-checked with
  `tools.opencode.models`. This is the largest context the deployment
  advertises and matches the 4,194,304 target, so no override is configured.
- Role: the only agent the user talks to. Owns project context, decides which
  specialists to summon, assigns narrow tasks, runs independent work in
  parallel, reviews and challenges reports, follows up on gaps, and
  consolidates the final answer.

## Specialist subagents

| Agent ID | File | Model | Responsibility |
| --- | --- | --- | --- |
| `repository-researcher` | `.opencode/agents/repository-researcher.md` | `opencode/deepseek-v4.1-flash-free` | This repository: architecture, source, dependencies, git, build/test setup |
| `open-source-researcher` | `.opencode/agents/open-source-researcher.md` | `opencode/muse-ember-1.1-free` | External GitHub projects, browser implementations, technologies, licenses |
| `technical-researcher` | `.opencode/agents/technical-researcher.md` | `opencode/deepseek-v4.1-flash-free` | Deep technical investigation: source, libraries, networking, storage, security, performance |

Model ID correction: the requested `opencode/deepseek-v4.1-flash-1214-free`
does not exist. The current catalog ID is
`opencode/deepseek-v4.1-flash-free`, whose display name is
"DeepSeek V4.1 Flash 1214 Free". The 1214 is part of the display name, not
the ID. `opencode/muse-ember-1.1-free` and
`opencode/subq-savant-1.4-free` were verified as requested.

Context limits of the specialists (models.dev catalog): DeepSeek V4.1 Flash
1214 Free 200,000 in / 32,000 out; Muse Ember 1.1 Free 1,048,576 in /
270,000 out.

## Delegation rules

- Only SubQ summons subagents. Specialist permissions deny `subagent` on `*`,
  and `experimental.subagent_depth` is `1`, so a specialist cannot start its
  own children.
- SubQ's `subagent` permission denies `*` and allows only the three
  specialists above, so the team stays predictable.
- Specialists have `edit` denied; they investigate and report, while SubQ
  writes persistent documentation.
- Each assignment gets only the relevant files, links and questions, never
  the full conversation.
- Independent investigations run in parallel; dependent work is sequenced.
- Two agents must not repeat the same work. Split by ownership: this repo,
  external projects, deep technical analysis.
- Reports must be compact and include exact paths, links, versions and
  evidence. SubQ challenges unsupported claims and asks for follow-ups.

## Context and memory policy

- The large context window is working memory, not permanent memory.
- Working notes live in `docs/research/`; sourced, verified findings are
  promoted into `docs/knowledge-base/` using its citation and
  evidence-labelling conventions.
- Decisions and verified conclusions are written down before context is
  compacted.
- SubQ stays focused on coordination, project understanding and synthesis.

## Configuration

- Project config: `.opencode/opencode.json` (root `model`,
  `default_agent: subq`, `experimental.subagent_depth: 1`, plus the existing
  MCP servers and policies, all preserved).
- Agent definitions: `.opencode/agents/*.md`.
- Backup of the previous config: `.opencode/backups/opencode.json.2026-12-18.bak`.

## Verification

- 2026-12-18: all three specialists summoned in parallel; each returned a
  report to SubQ. The `open-source-researcher` confirmed agent and model
  (`opencode/muse-ember-1.1-free`); the `technical-researcher` confirmed
  model (`opencode/deepseek-v4.1-flash-free`) and repository read access.
  See the session report for the rest.
- Existing `beautiful-rust` MCP tool responded after the change; the
  `opencode` skill loaded normally.
