# Tessera Research Library

Permanent, AI-readable research reference for the Tessera browser. Maintained
by the coordinating agent (SubQ) and the specialist research team.

## Repository identity

- GitHub: <https://github.com/new-Sinote/continue> (public, default branch
  `main`, no open issues or pull requests as of 2026-12-18).
- Local workspace: `C:\New folder`.
- Browser crate: `prototype/tessera-browser` (Rust, winit + egui shell, CEF
  web content).

## Evidence labels

Reuse the knowledge-base labels (`docs/knowledge-base/README.md`):

| Label | Meaning |
|---|---|
| **Verified** | Read directly in source, official docs, repository metadata or API on the stated date. |
| **Measured** | Produced by a reproducible command or benchmark; environment and method recorded. |
| **Project claim** | Stated by a project about itself; not independently reproduced. |
| **Inference** | Our reasoning from cited facts; not a fact about the world. |
| **Recommendation** | Proposed action, not implemented reality. |
| **Unverified** | Could not be checked; say exactly what is missing. |

Snapshots (stars, versions, release dates, maintenance status) drift. Every
document states its access date.

## Existing research (do not duplicate)

- `docs/knowledge-base/` - Phase 1 product/engineering knowledge base, ADRs,
  research notes, `MISTAKES.md`. Written mostly in the Servo era; the engine
  choice is superseded by CEF (see `CONTEXT.md`), everything else still stands.
- `docs/prototype/` - development plan, design direction, development report,
  CEF handler probes, engine comparison.
- `docs/GAP_ANALYSIS.md` - scope vs implementation vs CEF handler surface at
  HEAD `72ff4e1`.
- `CONTEXT.md` - current single-file handoff.
- `README.md` - public overview and roadmap.

New research must extend these, not restate them.

## This library (`docs/research/`)

Working documents and the permanent agent reference live here so they survive
context compaction.

| Document | Purpose | Status |
|---|---|---|
| `AGENT_TEAM.md` | Coordinator/specialist setup, models, delegation rules | Current |
| `README.md` | This index and evidence rules | Current |
| `DECISION_LOG.md` | Dated decisions affecting the research program | Current |
| `REPOSITORY_AUDIT.md` | Fresh audit of the actual repository | Done 2026-12-18 |
| `BROWSER_PROJECTS.md` | Verified external browser projects (29 repos, shortlist) | Done 2026-12-18 |
| `CEF_INTEGRATION.md` | CEF/cef-rs deep dive vs our integration | Done 2026-12-18 |
| `OPEN_SOURCE_SOURCE_REVIEW.md` | Source-level review of cef-rs, Magnetite, TabRipple, DownloadCraft, Echo, Oya | Done 2026-12-18 |
| `SUBSYSTEM_INTEGRATION.md` | adblock-rust, chromiumoxide CDP, downloadcraft, rusqlite/SQLite | Done 2026-12-18 |
| `OPEN_SOURCE_LIBRARIES.md` | Verified libraries for networking, credentials, extensions, GPU/profiling, automation, Windows production | Done 2026-12-18 |
| `CEF_PRIVACY_SECURITY.md` | Request contexts, proxy/DNS, certificates, permissions, storage split, download safety, crash reporting | Done 2026-12-18 |
| `VERIFICATION.md` | Actual fmt/clippy/test gate results (60 tests passing) | Done 2026-12-18 |
| `DEEP_SOURCE_REVIEW_2.md` | puffin, passkey-rs/keyring, native-devtools-mcp, cargo-packager/msixbundle; iced-cef found to be a skeleton | Done 2026-12-18 |
| `LICENSING.md` | License map and reuse obligations | Done 2026-12-18 |
| `ARCHITECTURAL_ALTERNATIVES.md` | Evidence-based challenge of each major architecture choice | Done 2026-12-18 |
| `IMPLEMENTATION_OPPORTUNITIES.md` | Prioritized, evidence-linked opportunity list | Done 2026-12-18 |
| `IMPLEMENTATION_ROADMAP.md` | Research-derived R0-R7 roadmap with exit criteria | Done 2026-12-18 |
| `AI_AGENT_MASTER_GUIDE.md` | Permanent instructions for future coding agents | Done 2026-12-18 |
| `BENCHMARKS.md` | Measurement methodology; no performance benchmark run yet | Methodology only |

Additional subsystem documents are added only when they contain real,
sourced findings; empty placeholders are not created.

## Research team

SubQ is the only agent the user talks to. It assigns narrow tasks to
`repository-researcher`, `open-source-researcher` and `technical-researcher`,
runs independent work in parallel, challenges reports, and consolidates them
here. See `AGENT_TEAM.md`.

Operating rules that survive compaction:

- Never take over a subagent's work if it runs out of usage. Restart the same
  agent session and check whether it is working.
- Give each agent only the relevant context, never the whole conversation.
- Verify every external repository URL before citing it; many lead names are
  wrong or the project does not exist.
- Read source code before recommending it. A repository description is not
  evidence of an implementation.
- Record exact upstream paths, versions, licenses and our file references.
- Distinguish inspiration from reusable code; check license obligations.
