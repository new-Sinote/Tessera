# Architecture Decision Records (ADRs)

This directory records significant decisions for Tessera, a Rust + GPUI + CEF Windows browser. Each ADR states the context, the decision, consequences, alternatives considered, and status. ADRs are immutable once accepted except for status changes (e.g., Superseded by ADR-XXXX) and links.

The current engine decision (CEF, adopted 2026-12-18) is recorded in
[`ENGINE_COMPARISON.md`](../../prototype/ENGINE_COMPARISON.md), which
supersedes ADR-0001 and ADR-0002.

## Index

| ADR | Title | Status | Date |
|---|---|---|---|
| [ADR-0001](ADR-0001-SERVO-AS-RENDERING-ENGINE.md) | Servo as the rendering engine | Superseded (CEF decision, 2026-12-18) | 2026-12-17 |
| [ADR-0002](ADR-0002-EMBEDDING-AND-COMPOSITING.md) | Embedding and compositing architecture (egui chrome + Servo offscreen GL contexts) | Superseded (CEF + GPUI migration) | 2026-12-17 |
| [ADR-0003](ADR-0003-FEATURE-CLASSES.md) | Feature classes and lifecycle contract (anti-bloat) | Accepted | 2026-12-20 |

Planned/needed ADRs (not yet written; track in [Open Questions](../16_OPEN_QUESTIONS.md)):

- Product license and governance - before public release.
- Storage engine (SQLite/rusqlite vs redb).
- Extension manifest/lifecycle target and JS runtime/process model.
- Installer/update/signing architecture.

## Creating a new ADR

Copy the template below to `ADR-NNNN-SHORT-TITLE.md`, use the next number, and link it from the index above.

```markdown
# ADR-NNNN: Title

- **Status:** Proposed | Accepted | Superseded by ADR-XXXX | Deprecated
- **Date:** YYYY-MM-DD
- **Deciders:** ...
- **Related:** links to KB docs/research

## Context
What problem/forces/evidence led here? Cite sources.

## Decision
What we decided, in imperative terms.

## Consequences
Positive, negative, follow-up work, risks.

## Alternatives considered
Options and why rejected.

## Evidence / compliance
How we verify the decision is honored and revisited.
```

## Principles for decisions

1. Evidence before assertion: cite official docs, source, or measurements; label vendor claims.
2. Engine decision is fixed (CEF, per the 2026-12-18 owner direction); other decisions stay reversible where possible.
3. Record assumptions and uncertainties explicitly; revisit when evidence changes.
4. Do not silently substitute another web engine. CEF is the only linked engine; other engines require an explicit owner decision.
5. Prefer project-local, reversible, privacy-preserving options.
