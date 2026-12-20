# Research Decision Log

Dated decisions that shape the research program. Append only; supersede with a
new entry rather than rewriting history.

## 2026-12-18

- **Library location:** `docs/research/` (not a new root `research/`), to follow
  the repository's existing documentation layout. The structure requested in the
  super prompt is adapted, not copied blindly.
- **Engine:** CEF is the web engine; the Servo plan in older knowledge-base
  documents is historical. Source of truth: `CONTEXT.md` and
  `docs/prototype/ENGINE_COMPARISON.md`. Research into Chromium/CEF subsystems is
  therefore directly relevant; Servo-specific research is historical.
- **No fabricated progress:** external repositories are cited only after their
  canonical URL is verified (GitHub API or official site). Unverifiable leads
  are reported as unverified or nonexistent.
- **Source-code evidence:** a project is recommended for reuse only after its
  source, tests and license were inspected, not from its README alone.
- **Agent work ownership:** if a specialist agent exhausts usage, its work is not
  taken over. The same agent session is restarted and checked. This was applied
  on 2026-12-18 after three sessions hit the free-usage limit; they failed again
  and the user was notified.
- **Model limits are a real constraint:** specialist models run on free tiers.
  Research is batched so a failed agent is restarted rather than replaced.
- **Context is not memory:** findings are written here before they are relied
  on. SubQ keeps its own context focused on coordination and synthesis.

## 2026-12-18 - research pass decisions

- **Keep CEF + cef-rs + windowed child HWNDs + egui.** Evidence in
  `ARCHITECTURAL_ALTERNATIVES.md`; no alternative was supported by source-level
  evidence. OSR only for thumbnails, if measured worthwhile.
- **Adopt adblock-rust for network blocking**, built without its
  `single-thread` default feature. Cosmetic filtering is our CEF-side work.
- **Add a SQLite profile DB** (rusqlite 0.44, WAL, one writer thread) while
  keeping settings in JSON. Matches `docs/knowledge-base/13_...`.
- **chromiumoxide is dev-only**, behind a feature flag, with
  `remote_debugging_port` enabled only then; never expose raw CDP to MCP.
- **Keep CEF's downloader**; use downloadcraft's journal/segment design for
  our manager; vendor it only for explicit accelerated HTTP(S) GETs.
- **Do not copy Magnetite (EUPL), Woven/Riptide (GPL) or Echo (NOASSERTION)
  code.** Study patterns only; see `LICENSING.md`.
- **Tab suspension must be measured first.** Chrome's discard vs freeze
  semantics and TabRipple's guard/tiling/cover-revive design are the reference.
- **Extension support is not assumed.** Current CEF headers expose no
  extension handler; the old knowledge-base plan needs re-checking before it
  is promised.
- **No performance benchmark was run.** `BENCHMARKS.md` is methodology only;
  the one measured result is the green verification gate (60 tests).
