# Fingerprinting test method (S7)

**Policy:** reduction only, no randomisation. Randomising signals
per-page makes users *more*identifiable (inconsistent fingerprints
stand out) and breaks sites; we do not do it. This file is the
written test method required by S7 before any future change.

## What is reduced (verified in code)

Injected on main-frame load end when `block_fingerprinting` is on
(`FINGERPRINT_REDUCTION_SCRIPT`, `engine/cef.rs`):

- `navigator.webdriver` → `undefined`
- `navigator.languages` → `['en-US','en']`
- `navigator.hardwareConcurrency` → `4`
- `navigator.deviceMemory` → `8`
- Canvas `toDataURL` → re-rendered copy (content preserved, the
  readback path is normalised)

Everything is try/catch wrapped: a frozen page or a missing API
never breaks navigation.

## Test method

1. **Determinism (unit):** `fingerprint_reduction_script_is_deterministic`
   asserts the script is byte-identical across calls and contains
   each reduction exactly once. Same input → same output, always.
2. **Live probe (manual, recorded):** load a fingerprint-inspection
   page (e.g. `about:blank` + `eval`, or AmIUnique/browserleaks)
   with the toggle on, then off. Expected ON values: webdriver
   `undefined`, languages `en-US,en`, concurrency `4`, memory `8`.
   Toggle OFF must show the machine's real values. Record both runs.
3. **No-randomisation guard:** any future PR changing the script
   must (a) update this file, (b) re-run step 2, (c) keep the
   determinism test green. Random per-load values are forbidden
   without a new ADR.

## Honest limits

Reduction ≠ anonymity. User-Agent, screen size, timezone, fonts,
WebGL renderer string, and IP address still identify the machine
class. The Settings copy says "Reduction, not invisibility" and
that stays accurate.
