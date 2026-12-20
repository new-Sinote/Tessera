# ADR-0003: Feature classes and lifecycle contract

- **Status:** Accepted (backlog F2, 2026-12-20)
- **Deciders:** owner direction via `TESSERA_AGENT_BACKLOG.md` §2/§3 (D1–D6)
- **Related:** ADR-0002 (embedding, CEF era superseded in part by G1),
  `SECURITY.md`, vault threat model (doc 17), `docs/research/G1_OVERLAY_SPIKE.md`

## Context

Settings had grown organically: some toggles enforce, one is locked-on,
none declare what "off" means resource-wise. The backlog requires three
classes and an observable lifecycle contract before the settings registry
(F4) can be built safely.

## Decision

Every user-facing capability is exactly one of:

1. **Core invariant** — never a toggle. Sandbox (bundled layout),
   certificate validation (hard-block), update signature verification
   (when R4 ships), `protect_activity` (forced true by `Settings::sanitize`).
   No preset ("Everything", "all off") may change these.
2. **Optional feature** — has a real on/off effect in the engine or shell,
   defaults on (privacy/performance) or off (cosmetic) per the registry.
   When OFF: no UI registration beyond the disabled row, no handlers,
   timers, observers or background work, engine atomics at their off
   values, persisted data kept. When ON again: fully re-registered.
3. **Security-sensitive opt-in** — OFF by default, explicit confirmation,
   visible while active: DevTools/CDP port (env-gated today), per-site
   JS/CSS execution (Boosts, future), custom CAs (future), credential
   capture/export (future), broad extension access (future, G4-blocked).

Lifecycle contract (applies to classes 2–3):

- `init`/`dispose` are real: disabling releases feature-owned resources
  (registrations, timers, subscriptions, engine-side state).
- Persisted data survives disable; only an explicit delete/clear removes it.
- Dependency changes are confirmed as one transaction and logged (F3/F4);
  no silent cascades.
- Honest copy: a toggle that does nothing is a bug, not a placeholder.

## Registry (code: `core::settings::FeatureClass` + `FEATURES` table)

| Feature | Class | Off means |
|---|---|---|
| Sandbox (bundled) | Core | n/a — invariant |
| Certificate validation | Core | n/a — invariant |
| Update signatures (future R4) | Core | n/a — invariant |
| Protect active tabs | Core | n/a — forced true in `sanitize` |
| Block ads/trackers | Optional | resource handler not installed; clear-URL rules inert |
| Block third-party cookies | Optional | no `CookieAccessFilter`; CEF defaults |
| HTTPS-first | Optional | no upgrade in `on_before_browse` |
| Block fingerprinting | Optional | reduction script not injected |
| Memory saver mode | Optional | lifecycle pass no-ops (no discard/archive) |
| Never sleep pinned | Optional | pinned tabs may discard/archive |
| Reduce motion | Optional | animations run (0.16 s) |
| Density | Optional | Comfortable metrics |
| DevTools / CDP port | Security-sensitive | port closed (0), tasks refuse |
| Per-site JS/CSS (Boosts) | Security-sensitive | not built yet; reserved class |
| Credential capture/export | Security-sensitive | vault reads only (HTTP auth); no capture UI yet |

## Verification

- `feature_class_of` maps every `Settings` field; a unit test asserts
  every privacy/performance toggle resolves to a class and core
  invariants never resolve to Optional.
- `Settings::sanitize` forces `protect_activity = true` regardless of
  file contents (existing behavior, now classified).
- Engine-side OFF checks are covered by existing devtools-gate and
  atomics tests; full resource-release proofs ride with F3/F4.

## Consequences

- F3 (settings service + seal + change log) and F4 (registry/presets)
  build on this table; new toggles must add a row before shipping UI.
- "Everything" preset never enables class 3 without per-feature consent.
