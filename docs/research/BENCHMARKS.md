# Benchmarks

**Date:** 2026-12-18. Status: **methodology only - no performance benchmark has
been run.** The only measured result in this library is the verification gate
(`VERIFICATION.md`: fmt, clippy and 60 tests pass in a few seconds).

Do not cite estimates from this document as results. Fill the tables only with
real runs.

## Rules

- One baseline (current commit) and one variable per experiment.
- Record: date, CPU, RAM, GPU, Windows version, Rust/Cargo version, build
  profile (`release` unless stated), command line, repetitions.
- Report median and spread, not a single lucky run.
- Name the metric precisely: working set, private working set, commit, CPU
  time, wall time, allocations.
- Save raw output under a dated file; link it here.
- A failed or noisy run is a result too - report it.

## Candidate experiments

| # | Question | Metric | Method sketch |
|---|---|---|---|
| 1 | Startup cost | wall time to first painted frame | instrument `main.rs` with `Instant` logs; 10 runs, median |
| 2 | Idle cost | CPU % after 60 s idle | Task Manager / `Get-Process` sampling; event-driven repaint should keep this near zero |
| 3 | RAM per tab | working set, private working set, commit | `Get-Process tessera-browser` plus CEF child processes; 1, 5, 10, 20 tabs, same site |
| 4 | Background-tab CPU | CPU % with N hidden tabs | decide whether freeze/discard is worth it before building it (`CEF_INTEGRATION.md` risk 6) |
| 5 | Freeze/discard savings | bytes reclaimed vs restore latency | prototype vs baseline; measure snapshot size and revive time |
| 6 | SQLite workload | insert/query latency, DB size, WAL growth | synthetic 100k visits; `rusqlite` WAL, one writer; FTS5 prefix queries |
| 7 | Adblock cost | startup parse time, memory, per-request match time | EasyList; adblock-rust benches already exist (`bench_memory`, `bench_serialization`) |
| 8 | Download throughput | MB/s, CPU | CEF downloader vs downloadcraft on a large HTTP GET |
| 9 | Shutdown time | wall time from close to process exit | clean path vs the 5 s fallback frequency |
| 10 | UI frame time | p95 frame time | puffin + `puffin_egui`; scroll, resize, many tabs |

## Minimal harness for RAM (example)

```powershell
# one browser instance, N tabs
Get-Process tessera-browser -ErrorAction SilentlyContinue |
  Measure-Object WorkingSet64,PrivateMemorySize64 -Sum |
  Select-Object Count, @{n='WorkingSetMB';e={[math]::Round($_.Sum/1MB,1)}}
```

For a fair total, include all CEF child processes of the same executable and
report them separately from the shell.

## What must not be claimed yet

- No memory saving from the memory-saver feature (it does not exist).
- No speed or battery advantage over other browsers (nothing measured).
- No adblock performance figure (not integrated).
- No OSR vs windowed performance difference (not measured; only CEF docs
  quoted in `CEF_INTEGRATION.md`).
