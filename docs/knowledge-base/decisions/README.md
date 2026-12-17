# Architecture Decision Records (ADRs)

This directory records significant decisions for Tessera, the Servo + Rust Windows browser. Each ADR states the context, the decision, consequences, alternatives considered, and status. ADRs are immutable once accepted except for status changes (e.g., Superseded by ADR-XXXX) and links.

## Index

| ADR | Title | Status | Date |
|---|---|---|---|
| [ADR-0001](ADR-0001-SERVO-AS-RENDERING-ENGINE.md) | Servo as the rendering engine | Accepted | 2026-12-17 |
| [ADR-0002](ADR-0002-EMBEDDING-AND-COMPOSITING.md) | Embedding and compositing architecture (egui chrome + Servo offscreen GL contexts) | Accepted — conditional go | 2026-12-17 |

Planned/needed ADRs (not yet written; track in [Open Questions](../16_OPEN_QUESTIONS.md)):

- ADR-0003: Product license and governance - before public code/alpha.
- ADR-0004: Storage engine (SQLite/rusqlite vs redb) - Stage 3.
- ADR-0005: Extension manifest/lifecycle target and JS runtime/process model - Stage 9.
- ADR-0006: Installer/update/signing architecture - Stage 14.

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
2. Engine decision is fixed (Servo); other decisions stay reversible where possible.
3. Record assumptions and uncertainties explicitly; revisit when evidence changes.
4. Do not silently substitute another web engine (Chromium/WebView2/CEF/Gecko/WebKit).
5. Prefer project-local, reversible, privacy-preserving options.
