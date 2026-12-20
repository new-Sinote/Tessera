# Security policy — Tessera (internal until rehearsed twice, per D3)

**Status label: Planned/internal.** This document records the intended
policy. It is **not** a public SLA until the release pipeline (backlog R5)
has been rehearsed at least twice end-to-end (signed build → staged
rollout → rollback drill).

## Reporting

- Preferred path will be GitHub Security Advisories (private reporting)
  on the project repository once releases are published: use
  **Report a vulnerability** on the Security tab. Until then, report
  privately to the maintainer (contact in README).
- Include: affected version/commit, platform, reproduction steps, and
  impact. Do **not** open a public issue for security reports.
- Please do not include real credentials, browsing URLs, or personal
  data in reports. Local test fixtures are enough.

## Response targets (internal)

The clock starts when a **fixed CEF build becomes available** (not when
we learn of the issue), and we say so wherever this is published.

| Severity | Target | Meaning |
|---|---|---|
| Critical | Patched release within **7 days** of the fixed CEF build | RCE, sandbox escape, credential/profile compromise reachable without user-error |
| High | Within **14 days** | Privilege/auth bypass, serious privacy leak, certificate-validation failure |
| Medium/Low | Next scheduled release | Defense-in-depth, hardening, minor info disclosure |

- If we miss a target, publish an **advisory** saying we are behind and
  why (backlog D3). Silence is the failure mode we are avoiding.
- Security fixes ship ahead of features on the same release train.

## Scope / invariants

Non-toggleable core invariants (never exposed as settings):

- Chromium sandbox in the bundled layout (`bootstrap.exe` + client DLL;
  plain-binary builds are an explicit escape hatch, labelled as such).
- Certificate validation: hard-block on errors (no Proceed path shipped).
- Update signature verification (once R4 lands): unsigned artifacts are
  refused; SHA-256 + size verified before install.
- No telemetry. Safe Browsing is **none** by owner decision G5: no
  URL-reputation lookups are sent and no Safe Browsing list is shipped.
- Crash reports are **local-only** by owner decision S8: Crashpad
  dumps stay on this machine, there is no upload server, and nothing
  is uploaded. Redaction helpers exist for local inspection only.

Known limitations are documented in README → Known limits and in the
credential-vault threat model (`docs/knowledge-base/17_*.md`). In
particular: DPAPI stops other local users, not same-user malware or
offline disk theft.

## Supported versions

Until R7 (signed installer/updater) ships, only the latest main-branch
builds are effectively supported; there is no backport promise. Once
releases exist: latest stable + previous stable receive security fixes;
preview/nightly channels may lag and are labelled as such.

## Disclosure

Coordinated disclosure: we aim to acknowledge reports within 3 business
days, agree a fix/disclosure timeline with the reporter, and publish an
advisory with CVE (when issued) at release. Credit reporters unless
they prefer anonymity. No bug bounty is offered at this time.
