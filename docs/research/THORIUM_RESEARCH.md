# Thorium — Research Note

**Date:** 2026-12-20 · **Type:** evidence-labelled research (primary repo docs +
secondary). **For:** Tessera prior-art / borrow-don't-copy list.

## What it is

- Cross-platform **Chromium fork** (not Chrome): overlay model — `get_repo.py`
  fetches a pinned Chromium revision, `setup.py` copies `src/` overlays and
  applies `other/**/*.patch` in `patch_scripts/series/series` order. [P]
- License **BSD-3-Clause** (Thorium repo); bundled Chromium/FFmpeg/Widevine
  carry their own terms. [P]
- Platforms: Linux (main repo), Windows + Windows-on-ARM, macOS x64/ARM64,
  Android, Raspberry Pi, ThoriumOS (ChromiumOS), legacy XP–8.1 builds. No iOS. [P]
- Lineage: first Thorium M96 (2021); targets Chromium Stable, rebased per
  milestone, some skipped; Jan 2026 Alex announced LTS-twice-a-year cadence. [P]
- Maintainer: Alex Frick stepped back mid-2026; collaborator **gz83** publishes
  current betas (M159, 13 Dec 2026). Last official Alex stable M138 (Feb 2026). [P]

## Performance story

- SIMD build matrix (`thorium_x86_profile`: sse2 → avx512_skx; default `avx`,
  "AVX2" build needs AVX2+FMA+F16C). Wrong profile = crash before startup;
  ships `check_simd.py`. [P]
- `-O3` everywhere, ThinLTO at -O3 (`import_instr_limit=30`), PGO phase 2,
  `win_enable_cfg_guards`, symbol_level=0, LLVM LOOP/Polly `-mllvm` flags,
  optimized toolchain patch (RobRich999). [P]
- No allocator swap found in current args (no jemalloc/mimalloc). [P-absence]
- Claims 8–38% over vanilla Chromium [Claim]; independent runs mixed (ZDNET
  Speedometer 3.0 had Thorium below Chrome/Brave). Treat as marketing.

## Privacy / Google services

- Explicitly **not ungoogled**: keeps desktop Google Sync/Search/Safe Browsing
  (release builds ship Google API keys; public repo leaves them blank). [P]
- Removes/reduces: telemetry (`enable_reporting=false`), remote field-trials,
  Privacy Sandbox defaults, AI entrypoints off by default, promos, alternate
  error pages, most startup infobars. GPC + Do-Not-Track on by default. [P]
- DoH patches (Bromite/Cromite-derived): reduced DoH headers, DoH kept on
  managed/parental-control devices unless policy disables it, ECH flag. [P]
- Trade-off present: `disable-download-quarantine` (ungoogled-derived). [P]

## Media / codecs / DRM

- `proprietary_codecs=true`, `ffmpeg_branding="Chrome"`: H.264/AAC/MP3 +
  HEVC/H.265 (StaZhu patches), MPEG-2, AC-3/E-AC-3, HLS, WebRTC H.264/H.265. [P]
- **Widevine bundled on desktop** (`enable_widevine=true`,
  `bundle_widevine_cdm=true`, `enable_cdm_host_verification=false`,
  `ignore_missing_widevine_signing_cert=true`); CDM payloads synced from a
  third-party repo; prebuilt Win/macOS signatures packaged independently of
  genuine host verification. [P]
- **No VMP certification**: FAQ admits Linux = software L3 (resolution limits);
  Windows/macOS services may reject/limit playback even when the CDM loads. [P]
- PATCHES.md flags: "redistribution requires separate Widevine license review."

## Built-in features

- Preinstalled **uBlock Origin** 1.77.4 (new profiles only; uninstall sticks;
  upstream update URL retained). Extension-based blocking, not native. [P]
- **Manifest V2 retained** (`allow_manifest_v2_extensions`), raised DNR limits,
  full Web Store, opt-in off-store CRX install. [P]
- Stock Chromium PDF reader kept. Restored FTP, download shelf, ~50
  `thorium://flags` UI restorations (scroll tabs, hover-activate, close
  confirmation, clear-on-exit, custom NTP...). DomDistiller reader enabled. [P]

## Build / ops weaknesses

- Binaries **unsigned** (maintainer: doesn't want to pay); Linux APT repo
  unsigned (`trusted=yes`). No Windows auto-updater (manual downloads;
  WinGet/Chocolatey third-party). Updates lag Chromium security fixes by
  weeks–months; some milestones skipped. Bus factor = 1 lead + 1 collaborator. [P]
- Recurring AV false positives (unsigned/uncommon). Microsoft cleared one
  detection in Apr 2024. [P/S]
- Dec 2023 repo-content controversy (easter-egg image + advocacy-site mirror);
  no malicious-code finding; apologized, removed. Lasting distrust in privacy
  communities. [P/S]

## Borrow for Tessera

- Patch-series discipline (ordered series + provenance table + validation
  script) as the model for our feature registry entries.
- UI restoration flags as CEF-flag/settings equivalents: GPC header, DoH
  header reduction, clear-on-exit, close confirmation, scroll-tabs,
  hover-activate, tab hover cards.
- Reader mode via Chromium DomDistiller (enable in CEF).
- Preinstalled-blocker *pattern* done right: bundled blocker, uninstall sticks,
  update URL retained (we ship EasyList natively — keep native, note pattern).

## Do not copy

- Widevine CDM bundling without license + disabled host verification.
- Unsigned releases / no updater / lagging security fixes.
- Google API keys baked into release builds.

## Sources

github.com/Alex313031/Thorium (README, docs/FAQ.md, docs/PATCHES.md,
docs/ABOUT_GN_ARGS.md, args.gn) · github.com/gz83/thorium releases ·
thorium.rocks/optimizations · chromiumbuilds.org Thorium page.
