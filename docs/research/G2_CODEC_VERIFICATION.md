# G2 — Codec verification (pinned CEF 158.1.1 / Chromium 158.0.7)

**Date:** 2026-12-20 · **Task:** G2 (backlog §5) · **Verdict: PARTIAL**

## Method

1. Binary string scan of the bundled `libcef.dll` (302,505,984 bytes).
2. Live per-codec matrix attempted in an isolated profile via a local
   probe page (`tests/fixtures/codec-probe.html`,
   `HTMLMediaElement.canPlayType` + `MediaSource.isTypeSupported` +
   EME presence). **Result channels failed in this build** (see below),
   so the live matrix is recorded as *not measured*, not inferred.

## Binary evidence (Verified — bytes present in libcef.dll)

| Token | Count | Reading |
|---|---|---|
| `av01`/`AV1` | 113 | AV1 support strings present |
| `VP9` | 66 | VP9 support strings present |
| `Opus` | 101 | Opus support strings present |
| `H264`/`h264` | 36 / 46 | H.264 strings present (decoder or demuxer references) |
| `AAC`/`aac` | 51 / 43 | AAC strings present |
| `HEVC` | 17 | HEVC strings present (may be demuxer-only) |
| `Vorbis` | 5 | Vorbis strings present |
| `proprietary_codecs` / `ffmpeg_branding` | 0 / 0 | Build-flag strings absent (inconclusive) |

Byte presence proves the strings exist, **not** that decoding is enabled.
CEF's default builds historically ship without proprietary codecs
(H.264/AAC) unless built with them; this pinned build's strings suggest
at least partial H.264/AAC code paths. Per D2 we do **not** build
Chromium to find out — disclosure below is the contract.

## Live matrix: NOT MEASURED (channel failures, honestly recorded)

Attempts (each in an isolated profile, bundled-release):

1. Title-sync channel: probe sets `document.title`; shell peek saw
   nothing (title sync is gated by pending-navigation logic).
2. URL-fragment channel (`history.replaceState('#CODEC1 …')`):
   fragment-only changes did not fire `on_address_change` observably.
3. CDP `Runtime.evaluate` via in-app observer: registered but no
   method-result delivery observed while the DevTools *window* is closed.
4. Remote CDP (`remote_debugging_port=9222`, `TESSERA_DEVTOOLS=1`):
   `/json/list` returned only a service-worker target — the CEF
   browser target is not exposed as a `type=page` target in this build.

So: **H.264/AAC playback status = UNVERIFIED live.** The strings above
are Reported-level evidence only. Do not claim H.264 support.

## Media compatibility table (separate rows, per backlog)

| Row | Status |
|---|---|
| VP9 / AV1 / Opus (open codecs) | Strings present; live decode unverified (channel failure above) |
| H.264 (AVC) | Strings present; **decode unverified** — treat as unsupported until measured |
| AAC | Strings present; **decode unverified** — treat as unsupported until measured |
| HEVC/H.265 | Strings present (demuxer likely); decode unverified |
| EME (`navigator.requestMediaKeySystemAccess`) | Probe checks presence; unverified live |
| Widevine CDM | **ABSENT** (no `widevinecdm.dll` in bundle; no license) — premium DRM streams will fail |

## Disclosure (shipped)

- README Known limits now states the H.264/AAC unverified status and
  the open-codecs limitation explicitly.
- Settings → Privacy contains a Media codecs note with the same text.

## Follow-up (when someone has a working result channel)

Re-run the probe page matrix (it is committed under
`tests/fixtures/codec-probe.html`) once F17's CDP harness lands, and
replace the "unverified" rows with measured `probably`/`maybe`/empty
values. Sites that fail until then: any H.264/AAC-dependent playback
and all Widevine-protected streaming (Netflix/Disney+/Prime class).
