# 17 - Credential Vault Threat Model (R6)

**Status:** Design and threat model for the R6 credential vault. Documentation only at time of writing: no vault code exists yet, and nothing here is a shipped protection. This document narrows and supersedes the draft credential wording in [Data Model and Storage](13_DATA_MODEL_AND_STORAGE.md) (see "Superseded draft wording" under Autofill rules) and expands the credentials section of [Privacy and Security](07_PRIVACY_AND_SECURITY.md).
**Evidence basis:** [Implementation Roadmap](../research/IMPLEMENTATION_ROADMAP.md) R6 exit criteria ("A written threat model exists for the credential store"), [Competitive Lessons](research/COMPETITIVE_LESSONS.md) R6 rows (Hello-gated privacy changes; credential vault with DPAPI binding; exact-origin fill), [Privacy and Security](07_PRIVACY_AND_SECURITY.md), [Data Model and Storage](13_DATA_MODEL_AND_STORAGE.md), and the R6 crate findings cited under "Crate availability".

## Scope

In scope for v1 (R6):

- Saving, revealing, and autofilling username/password credentials bound to an origin.
- Storing references to passkeys (credential metadata only; see Assets).
- The consent gate, at-rest sealing, autofill rules, retention, and deletion.

Out of scope for v1:

- Cloud sync / backup of credentials to any server (see "Sync absence").
- Password breach checking, password generator, CSV import/export. These need separate review before they exist; none is described here as available. **[Policy]**
- Any claim that the vault protects against malware running as the signed-in user. It does not (see Adversaries). **[Honest limit]**

## Assets

| Asset | Where it lives | Notes |
|---|---|---|
| Saved passwords | DPAPI-sealed blobs in `profile.db` (one sealed blob per credential record) | Never stored in plaintext anywhere: not in `profile.db` tables, settings, logs, or session restore data. **[Requirement]** |
| Usernames and the origin each credential is bound to | With the sealed record in `profile.db`; origin may be stored in plaintext as a lookup key (see risk note) | A hostname alone is not a secret, but it is a targeting aid if the profile is copied unread. Accepted in v1; recorded here rather than hidden. **[Open risk]** |
| Passkey references | Credential metadata only: RP ID, credential ID, user handle, display name | The passkey private key stays in the platform authenticator (Windows Hello / security key). Tessera does not hold, export, or back up passkey private material. **[Requirement]** |
| Autofill decisions | In memory at fill time: which credential, for which origin, after which consent event | A fill decision is a security event. It must never be inferred from page-controlled data alone (see Autofill rules). **[Requirement]** |
| The vault master key (target design only) | Wrapped by DPAPI; plaintext exists only in memory while unlocked | Does not exist in v1 sealing (see Design). Included here so the upgrade path has an asset owner. **[Recommendation]** |

## Adversaries

DPAPI's protection depends entirely on which adversary is asking. The table states each case plainly; the paragraphs after it are the honest version and override any shorter marketing summary.

| Adversary | What DPAPI (per-user) does | Verdict |
|---|---|---|
| Local malware running as the signed-in user | **Nothing.** Any process in the user's logon session can call `CryptUnprotectData` and decrypt the blobs, or read plaintext after the vault is unlocked. | **Not protected.** |
| Another local Windows user (separate account on the same machine) | Per-user DPAPI master keys differ per account; another user's session cannot unprotect this user's blobs. NTFS ACLs on the profile directory are a second layer. | **Protected**, assuming ACLs hold. |
| Disk theft / offline copying of the profile | Blobs copied alone are useless to a different user, but DPAPI without a passphrase does not protect against an attacker who obtains the user's credentials, the DPAPI master-key material, or who boots the OS and signs in as the user. | **Not reliably protected.** Do not claim this case. |
| Network / web page adversary | DPAPI is irrelevant at rest; the origin-binding rules below are the control. A page only ever receives a credential if it exactly matches the stored origin and the user consents. | **Protected by autofill rules**, not by DPAPI. |
| Shoulder surfer / someone with brief unlocked-session access | DPAPI is irrelevant once unlocked; the consent gate and masked reveal are the controls (and are imperfect — see Open risks). | **Partially mitigated.** |

Plain statements, because they are the ones most often softened:

- **Same-user malware:** DPAPI does NOT stop a process running as you. Malware in your session can unprotect the blobs itself, trigger or wait out the consent prompt, or read the password from memory or from the web page after a legitimate fill. The Hello gate raises the cost (a system consent prompt is harder to forge than an in-app one) but it is a speed bump against this adversary, not a wall. **[Confirmed property of per-user DPAPI; recommendation to state it in UI copy]**
- **Disk theft offline:** DPAPI without a passphrase does NOT protect if the attacker boots the OS as the same user or copies the DPAPI master-key material together with your account credentials. Protection against a stolen disk comes from disk encryption (e.g. BitLocker), which is an OS feature outside this vault — Tessera must not imply the vault provides it. **[Confirmed property; honest limit]**
- **Other local users:** DPAPI per-user sealing DOES protect here. This is the case DPAPI is actually for, and it is worth having: a second account on a shared family/work machine cannot open this profile's vault. **[Confirmed property]**

## Design: sealing and consent

### Decision summary

1. The vault is **locked at every app start**. The first operation that needs plaintext — filling a saved password, revealing/copying one in the credential manager, or exporting — requires a successful **Windows Hello consent** (`UserConsentVerifier`) to unlock. **[Decision]**
2. After unlock, the vault stays unlocked for the rest of the app session, subject to the lock triggers below. Consent is per-unlock, not per-fill — with one exception: reveal/copy/export in the credential manager requires a **fresh consent each time**, matching the "re-check the user before reveal/copy" requirement in [Privacy and Security](07_PRIVACY_AND_SECURITY.md). **[Decision]**
3. At rest, credentials are sealed with **DPAPI, per-user scope** (`CryptProtectData` via `windows-sys` `Win32_Security_Cryptography`). This is the v1 sealer. **[Decision]**
4. **Target (documented, not implemented):** an app-layer encryption keyed by a random vault master key, with the master key itself sealed by DPAPI. This makes master-key rotation possible (re-wrap and, on rotation, re-encrypt records under a new key) without depending on DPAPI blob formats, and gives a place to add an independent passphrase later. v1 does not have this layer and must not be described as having it. **[Recommendation; upgrade path only]**

### Consent gate details

- Mechanism: WinRT `Windows.Security.Credentials.UI.UserConsentVerifier` ("verify the user's presence" / device credential), reached through the `windows` crate's `Security_Credentials_UI` feature. The prompt is rendered by Windows, not by Tessera. **[R6 crate finding]**
- If no Hello/PIN/device credential is enrolled, there is no consent to give and the vault **fails closed**: no unlock, no fill, no reveal. Tessera does not silently fall back to "no check". The settings UI must say why, in plain language. **[Decision]**
- A failed or cancelled consent leaves the vault locked and is not retried automatically. Repeated failures behave like any other credential prompt: back off, do not nag-loop. **[Policy]**
- Consent is bound to the act, not the data: a successful unlock authorizes fills during that session; it is not a per-credential approval and must not be presented as one. **[Honest limit]**

### Lock triggers

The vault re-locks (plaintext and any in-memory key material discarded) on:

- App exit (always; there is no persistent unlocked state across launches). **[Decision]**
- Windows workstation lock / unlock transition, if detectable. **[Recommendation]**
- An idle timeout while unlocked. Value is a product decision, not set here; "never lock while running" is explicitly not the default. **[Open question]**

### What unlock does not do

Unlocking decrypts for this process only. It does not change the at-rest blobs, does not help another user, and — per the adversary table — does not create protection against same-user malware already running during the unlocked session. **[Confirmed property]**

## Autofill rules

All rules are denials by default; a credential fills only when every applicable rule passes. **[Requirement]**

- **Exact-origin only.** A credential saved for an origin fills only on that exact origin: scheme + host + port after normalization, with default ports (80 for http, 443 for https) treated as omitted. `https://example.com`, `https://sub.example.com`, and `https://example.com:8443` are three different origins and never share a fill. **[Decision]**
- **No cross-origin fill. Ever.** Not into cross-origin iframes, not into a form whose action leaves the origin, not on a redirect chain that ends elsewhere. (This tightens the "recognizably same site" instinct in older drafts; see supersession note below.) **[Requirement]**
- **HTTPS only, with one explicit exception.** Tessera never saves-to or fills-from an `http://` origin unless the user explicitly saved a credential for that exact `http://` origin earlier. There is no general HTTP autofill. **[Decision]**
- **Private tabs never fill from the vault, and never save to it.** A private window has no vault access in either direction. **[Requirement]**
- **The page must look like a login.** Fill targets password fields in a form the user can see; no filling into hidden fields, and no fill on page load without the user's gesture choosing the credential (picker click). Whether the picker appears automatically is a UX decision, but a fill without a user-selected credential is not allowed. **[Requirement]**
- **Save prompts only on successful login**, and a save prompt never displays the password or can be triggered by page script alone. **[Requirement, from 07]**
- **Multiple credentials for one origin** are offered as an explicit choice; Tessera never guesses which password proceeds. **[Policy]**

**Superseded draft wording:** [Data Model and Storage](13_DATA_MODEL_AND_STORAGE.md) drafts records as bound to "origin (scheme + registrable domain)". This document replaces that with exact-origin (scheme + host + port). Registrable-domain binding would fill on sibling subdomains and is rejected here. The older doc should be updated to match when it is next revised; until then, this document wins on credential binding. **[Decision; known inconsistency to fix]**

## Retention, deletion, and wipe

- **Per-site delete:** deleting a credential removes its sealed blob from `profile.db` and any picker entry for it, immediately and without a confirmation maze. Deleting the last credential for an origin removes the origin's entry entirely. **[Requirement]**
- **Clear-on-exit option:** an opt-in setting that, on clean exit, deletes saved credentials (all of them, or per-user choice of scope) rather than retaining them. Default is off — credentials are only useful if they persist — but the option must exist and be findable from the credential manager, not buried. **[Recommendation]**
- **Vault wipe:** a single action that removes every credential blob, resets the vault to first-run empty state, and requires the same Hello consent as a reveal. After a wipe there is nothing to "undelete" in the UI; database free-page remnants are an OS/storage caveat, not a promise this doc makes (see Open risks). **[Requirement]**
- **Profile deletion** removes the profile directory including `profile.db`; it inherits this section — deleting the profile is a wipe, and is labelled as such. **[Requirement, from 13]**
- **No silent expiry surprises:** credentials do not expire, rotate, or vanish on a timer. If an idle-lock or clear-on-exit setting removes access, the UI says so at the time it happens. **[Policy]**

## Sync absence

There is **no cloud sync of credentials in v1**. Credentials stay on this device, in this profile, sealed to this Windows user. They are not uploaded, backed up to a Tessera server, or visible to any account system (Tessera has none). Any future sync requires its own threat model and audit before it is described as safe, per [Privacy and Security](07_PRIVACY_AND_SECURITY.md); this document must not be cited as covering it. **[Policy]**

Consequence, stated honestly: losing the Windows account, the DPAPI master keys, or the disk loses the vault. There is no recovery path, and the first-run/save UX must not imply there is one. **[Honest limit]**

## Open risks

| Risk | Exposure | Mitigation / status |
|---|---|---|
| Same-user malware reads memory or calls DPAPI directly | Full vault contents while unlocked; blobs while locked | None available in v1. Stated plainly in Adversaries. Do not soften in UI copy. **[Accepted risk]** |
| Shoulder-surfing / toast and picker leakage | A save prompt, autofill picker, or toast can reveal site + username to a bystander, and a revealed password on screen can be read or photographed | Passwords are masked by default; reveal needs fresh consent; prompts/toasts show origin and username only, never the password. A bystander can still see lock-screen-adjacent UI — accepted. **[Partial]** |
| Clipboard | Copying a password from the credential manager puts plaintext on the clipboard, readable by any app and persistent in clipboard history | Copy requires fresh consent and an explicit warning. Clipboard-history exposure is not solved in v1. **[Open risk]** |
| Crash dumps | A dump taken while the vault is unlocked can contain plaintext passwords or decrypted records in process memory | Dumps are local and opt-in per [Privacy and Security](07_PRIVACY_AND_SECURITY.md); credentials are never logged. Residual risk accepted and disclosed. **[Open risk]** |
| `profile.db` free pages after delete/wipe | SQLite deletion frees pages; old sealed blobs may remain readable in slack space until overwritten | Blobs are sealed, so slack remnants are not plaintext — but they are ciphertext copied off-disk (see disk-theft row). Secure-overwrite is not promised. **[Open risk]** |
| Plaintext origin lookup keys | Anyone with the profile can list which origins have saved credentials | Accepted; see Assets. **[Accepted risk]** |
| Consent fatigue / prompt spoofing habits | If unlock prompts appear often, users approve reflexively, including a prompt triggered by malware | Per-session unlock (not per-fill) limits prompt frequency by design. No further mitigation in v1. **[Open risk]** |
| No sync = no recovery | Device/account loss is permanent credential loss | Disclosed at save time. Export, if ever built, needs its own review; CSV export is not in v1 scope here. **[Accepted limit]** |

## Crate availability (R6 findings)

These are the findings this design is based on; re-verify before implementation, as crate caches change. **[R6 crate findings, 2026-12-20]**

- **`windows` 0.61.3, feature `Security_Credentials_UI` — cached locally.** Provides the WinRT `UserConsentVerifier` used for the Hello consent gate. This is the consent mechanism; `windows-sys` alone is not the ergonomic path to WinRT consent APIs. **[Confirmed per R6 findings]**
- **`windows-sys` (0.61 line already used by the prototype), feature `Win32_Security_Cryptography` — DPAPI present.** `CryptProtectData` / `CryptUnprotectData` are the v1 sealer. Enabling the feature on the already-cached crate is expected to need no new download; confirm offline before relying on it. **[Confirmed presence per R6 findings; feature enable to verify]**
- **`aes-gcm` and `argon2` — not cached.** No app-layer AEAD and no passphrase KDF are available offline. Therefore v1 seals records directly with DPAPI and the master-key/AEAD design above is a documented upgrade path, not implemented code. When a vetted AEAD crate is available and reviewed, the upgrade is: generate a random master key, encrypt records with it (unique nonce per record), DPAPI-wrap the master key, and gain rotation. Do not hand-roll AEAD or a KDF in the meantime. **[Confirmed absence per R6 findings; decision]**

Note on crate-version hygiene: the R6 findings above are a cache snapshot. Versions drift; the implementation step must re-check `cargo info` / the lockfile rather than quoting this page. **[Policy, from KB maintenance rules]**

## Open questions / decisions deferred

| # | Question | Why it matters | Needed by |
|---|---|---|---|
| CV-1 | Idle-lock timeout value, and lock-on-workstation-lock detection reliability | Determines the unlocked-session exposure window | Credential manager UX (R6 implementation) |
| CV-2 | Fallback when Hello is unavailable: disable vault entirely, or a documented weaker path? | Current decision is fail-closed; usability impact unmeasured | R6 implementation; revisit with user testing |
| CV-3 | Clipboard auto-clear behaviour after copy | Clipboard is the weakest link after reveal | Reveal/copy UX |
| CV-4 | Passkey creation/upgrade path: which authenticators, and what CEF/WebAuthn plumbing | Passkeys are references in this design; creation flow is separate work | R6 passkey scope |
| CV-5 | Master-key rotation trigger and re-encryption cost, once the AEAD layer exists | Rotation is the stated reason for the app-layer key | AEAD upgrade, post-v1 |
| CV-6 | Import of existing browser passwords (Chrome/Edge/Firefox) into the vault | Import reads other browsers' protected stores; separate threat review required | Post-v1; not promised |

## Related documents

- [Privacy and Security](07_PRIVACY_AND_SECURITY.md) — parent policy; credentials section this doc expands.
- [Data Model and Storage](13_DATA_MODEL_AND_STORAGE.md) — `profile.db` home of the sealed blobs; binding wording superseded here as noted.
- [Windows Integration](12_WINDOWS_INTEGRATION.md) — DPAPI/Credential Manager storage direction.
- `Roadmap and Milestones` (removed 2026-12-21; see git history) and [Implementation Roadmap](../research/IMPLEMENTATION_ROADMAP.md) R6 — where this vault sits in sequencing.
