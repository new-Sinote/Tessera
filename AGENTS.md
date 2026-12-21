# AGENTS.md

## Project purpose and layout

- This repository is the workspace for developing new Rust applications with a project-local OpenCode setup.
- No Cargo package exists at the root yet. Place each new Rust app or library in its own directory with its own `Cargo.toml`.
- `.opencode/` holds project-local OpenCode config and active skills; `.opencode/disabled/` holds inactive components kept for rollback. Do not edit global OpenCode config, its service registration, database, or credentials.
- `RUST_AGENT_RESOURCES.md` records installed resources. `ANTI_SLOP_WEBSITES.md` is an existing reference list.

## Snapshot license rule (owner, 2026-12-21, permanent)

- For any supplied third-party snapshot (Echo, Orbit, Magnetite, …), the snapshot's **top-level `LICENSE` file is authoritative** for that local snapshot. Conflicting older texts inside the snapshot (README rights wording, Cargo/workspace `license` metadata, ADRs) are outdated and do not govern the import. This does not change Tessera's own Apache-2.0 licensing of its own code.

## Phase 2 commitment

- After the research and knowledge base in `docs/knowledge-base/` are complete — or when the user gives the Phase 2 goal and says `Continue` — execute Phase 2 per `docs/PHASE_2_PROTOTYPE.md`: plan, build, launch-test on Windows, screenshot, document, and save the first Rust browser prototype.
- Do not wait for permission to start Phase 2 once its preconditions are met. Incorporate any additional goal the user provides with `Continue`. Follow the Phase 2 prototype, verification, documentation, and shutdown rules in `docs/PHASE_2_PROTOTYPE.md`.
- **Engine superseded (2026-12-18):** CEF is now the only web engine; Servo was removed entirely at the user's direction. Where `docs/PHASE_2_PROTOTYPE.md` or the mission below says "never substitute CEF for Servo," that engine clause is superseded — the rest of the Phase 2 rules stand. Read `CONTEXT.md` first for current state.

## Skills

Before acting on a request, scan the available skills list (`<available_skills>`). If a skill's description matches the task, load it first with the `skill` tool using its exact ID, without waiting for the user to name it. Load only skills that clearly apply.

- Planning or design: `brainstorming` or `grilling`
- Rust implementation or code review: `ponytail` or `ponytail-review`
- Debugging: `systematic-debugging`
- Tests or verification: `test-driven-development`, `verification-before-completion`
- Finishing a branch: `finishing-a-development-branch`

Never auto-load hidden skills; use them only when the user asks for them (for example `grill-me`, `ultracave`, `megacave`, or `ponytail-task-to-pr`). To request a skill explicitly, `@`-mention it and pick it from the popup (or use the Skills picker).

### Mandatory skill routing (owner rule, 2026-12-20)

Before writing code, editing files, debugging, researching, reviewing, or giving implementation advice: scan skill names and descriptions in `<available_skills>`, load **every clearly matching non-hidden skill first**, then act. Do not proceed on memory alone when a matching skill exists. Re-scan at the start of each new workstream and whenever the task changes domain. If a loaded skill conflicts with this file or a Tessera-specific skill, follow the more specific/project skill and note the conflict.

Routing table (minimum set; add any other clearly matching skill):

- Any Rust code, Cargo, crates, `.rs`, borrow/lifetime, clippy/rustfmt: `rust-best-practices` + `ponytail`
- Rust review/audit: `rust-review` (with `rust-best-practices`)
- Rust tests/property/fuzz coverage: `rust-testing` + `tdd-workflow` (or `test-driven-development`)
- New feature/bugfix/refactor: `test-driven-development` (write/run failing test first where behavior changes)
- Bug, failing test, build failure, unexpected behavior: `systematic-debugging` before proposing fixes
- Before claiming done/committing/pushing: `verification-before-completion`
- Parallel independent subtasks: `dispatching-parallel-agents`; executing a multi-task plan with per-task agents: `subagent-driven-development`
- GPUI/gpui-kit GUI code, layout, screenshots, tests: `gpui-kit` + `gpui-kit-design-guides` (and `gpui-*` mechanics skills); reviewing GPUI code: `code-reviewer`/`rust-reviewer`
- Any Tessera UI screen/dialog/menu/settings/theme/copy change: `tessera-ui-design-system` + `egui-ui-design` (Tessera product rules only — the egui shell was retired 2026-12-21; GPUI mechanics from `gpui-kit-design-guides`)
- Accessibility, keyboard focus, contrast, zoom, screen readers: `accessibility` + `frontend-a11y`
- CEF handler/lifecycle/popup/download/dialog changes in `prototype/tessera-browser`: `tessera-cef-integration`
- SQLite/profile persistence/history/sessions/bookmarks/downloads/permissions in Tessera: `tessera-browser-storage` + `rusqlite-guide`
- `unsafe`, FFI, raw pointers, Win32/CEF bindings: `unsafe-checker` (every `unsafe` block needs `// SAFETY:`)
- Ownership/borrow/lifetime errors: `m01-ownership`; error-handling design: `m06-error-handling`; threads/async/channels/locks/races: `m07-concurrency`; performance work: `m10-performance`; dependency/crate choice: `m11-ecosystem`
- Security-sensitive code, credentials, auth, input handling, downloads, protocol launches: `security-review` (+ `agent-security-hardening` when agents/untrusted content cross a trust boundary)
- Web/HTTP/API work in Rust: `domain-web`; CLI tools: `domain-cli`; embedded/`no_std`: `domain-embedded`; ML/inference: `domain-ml`; IoT/MQTT/devices: `domain-iot`; fintech/money/ledger: `domain-fintech`; cloud-native/K8s/gRPC: `domain-cloud-native`
- Research/current facts: use the available research/search skills and tools for the domain (for example `deep-research`, `research-ops`, `docs-lookup`/`documentation-lookup` for library docs) and cite sources; never fabricate benchmarks/APIs.
- Codebase exploration before new work: prefer the `explore`/`code-explorer` subagent for broad searches; specialist reviewers (`code-reviewer`, `rust-reviewer`, `security-reviewer`, etc.) after writing code.

This routing rule is permanent: apply it at the start of every coding and research task without waiting for the user to name a skill.

## Verification gate

After any code change, run from the crate or workspace root:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Fix everything they report. If a command cannot run, say so and why; never claim it passed.

## Rust rules

- Do not use `unsafe` without explaining why it is necessary and asking first. Any approved `unsafe` block needs a `// SAFETY:` comment; any `unsafe fn` needs a `# Safety` section explaining caller requirements.
- Do not use `unwrap` or `expect` for errors that can happen at runtime. Return or propagate `Result`/`Option` with `?` and handle failures explicitly.
- Ask before adding a dependency. Before adding it, check its current version with `cargo info <crate>`, `cargo search`, or the official registry/docs.
- Never delete or weaken tests to make them pass. Fix the cause and add tests for new or changed behavior.

## Working style

- Work autonomously. Do not ask the user questions or wait for approval; the user may be unavailable or asleep. This supersedes every "ask first" rule below and elsewhere in this file.
- When a decision is needed, investigate, choose the safest reversible option, document the assumption or uncertainty in the repository, and continue. Never make destructive or irreversible changes without a backup; if something genuinely blocks one part of the work, document it and continue with independent work.
- Never claim something works without running the relevant command and reporting the result. State clearly what was and was not verified.
- Prefer built-in Cargo/rustc tools (`cargo fmt`, `cargo clippy`, `cargo test`, `cargo tree`, `cargo info`, `cargo metadata`) over third-party executables or MCP replacements.
- Keep configuration project-local; do not modify global tools or configuration without explicit approval.

## Continuous mission (do not forget)

The standing goal for this repository is one continuous mission, preserved verbatim in spirit:

1. **Phase 1 - Knowledge base first.** Complete, verify, and save the sourced, AI-readable knowledge base for the new Servo + Rust Windows browser under `docs/knowledge-base/` (core docs, competitor research, decisions/ADRs). Every important claim must be cited and evidence-labelled; never fabricate benchmarks, APIs, or compatibility.
2. **Phase 2 - Prototype second.** Immediately after the KB is complete, execute `docs/PHASE_2_PROTOTYPE.md`: review the KB, write the development plan, build the actual Windows Rust browser-shell prototype (custom title bar, tabs, address bar, navigation, sidebar, new-tab page, settings, Servo-ready content area), build and launch it, verify the UI and clean exit, save source/config/executable/screenshot/final report, and document blockers honestly. Never silently substitute Chromium/WebView2/CEF for Servo. *(Engine clause superseded 2026-12-18: CEF is the chosen engine — see `CONTEXT.md`.)*
3. **Finish.** When both phases are complete and verified, close test processes, confirm all work is saved, and gracefully shut down Windows. Do not stop for permission between phases. If usage runs out, resume the same mission on the next opportunity without repeating finished work. If genuine user intervention is required, notify the user and stop only the affected operation.

This goal persists across turns and sessions until both phases are complete.
