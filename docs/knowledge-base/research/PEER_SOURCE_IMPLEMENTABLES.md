# Peer Source Review - what we can implement ourselves from their code

**Date:** 2026-12-19
**Method:** shallow clones of `magnetite-browser/magnetite`, `Jatwaa/oya-browser`, `ItMeCasey/IMC-Browse`, `RustChrome/RustChrome` in a scratch dir, targeted reads of the modules below. Every item is a *pattern we re-implement in our own code* (no verbatim copying), with the peer file path as evidence of how it is done.
**Companion:** `COMPETITIVE_LESSONS.md` (practical synthesis), per-project `*_RESEARCH.md` for provenance.

Legend: **E** = engine/security code, **S** = storage/session, **R** = release process, **U** = UI behaviour.

---

## From Oya (`Jatwaa/oya-browser`)

| # | What | Their file | How it lands in Tessera |
|---|---|---|---|
| E1 | **Tamper seal for our own files**: on save write the file, a `.trusted` copy and an HMAC-SHA256 `.seal` keyed by a DPAPI-protected key; on load, a mismatching seal keeps the trusted copy in use and surfaces the external edit for approval. | `crates/rc_browser/src/integrity.rs` | R6: seal `settings.json` (bookmarks are already in SQLite, so the DB is the trusted store). Small, testable, directly protects the privacy toggles we will make enforceable. |
| E2 | **DPAPI wrap/unwrap with application entropy** for the vault key (`dpapi_protect`/`dpapi_unprotect`). | `crates/rc_sandbox/src/host_hardening.rs:83-96` | R6 vault: keys bound to the Windows account, useless if copied. |
| E3 | **DLL-load hardening**: `SetDllDirectoryW("")`, `SetDefaultDllDirectories(SYSTEM32 \| APPLICATION_DIR)`, `ProcessImageLoadPolicy` flags `0b111`; scan for unexpected DLLs beside the exe. | `host_hardening.rs:63-82, 22-61` | Any stage: cheap startup hardening of the bootstrap process. |
| E4 | **Job-object containment**: `KILL_ON_JOB_CLOSE \| BREAKAWAY_OK`, handle deliberately never closed. | Oya + `IMC-Browse/src/sandbox.rs` | R7: guarantees no orphaned CEF helpers after exit (our shutdown fallback path would benefit). Evaluate interaction with Chromium's own job usage before adopting. |
| E5 | **ACL checks** on the profile directory (`writable_by_others`, `writers_other_than_me`) and **workstation-locked detection** (`is_workstation_locked`). | `host_hardening.rs:287-459, 165-209` | R6: refuse a world-writable profile; auto-lock the vault when Windows locks. |
| E6 | **Origin keying** for internal IPC: canonical `(scheme, host, port, opaque)` with an explicit scheme allowlist and tests. | `crates/rc_sandbox/src/policy.rs` | Later: if `tessera://` pages ever get IPC, reuse the model. Our `on_before_browse` allowlist already covers navigation. |
| E7 | **Remote-debugging consent + visible indicator** while a debug port is open. | settings/browser flow | R5: dev-only flag + a clearly visible state in the shell. |

## From IMC-Browse (`ItMeCasey/IMC-Browse`)

| # | What | Their file | How it lands in Tessera |
|---|---|---|---|
| E8 | **DLL/system-path helpers** and job containment (see E3/E4). `system_exe()` resolves `explorer.exe` etc. by full path from `%SystemRoot%`, never PATH/current dir. | `src/sandbox.rs:30-50` | Any stage: our Downloads page spawns `explorer` by name - switch to the full system path. |
| R1 | **Signed update manifest**: `update.json` + `update.json.sig` (Ed25519), verify signature with a compiled-in public key, then SHA-256 + size of the asset before install. | `src/updater.rs:4-23, 104-180` | R7 updater: same model, our own key and manifest schema. |
| U1 | **Hibernation policy**: audible tabs never slept, hibernated tabs wake on click. | `src/lib.rs` (per README) | R4 freeze/discard exemption list. |
| S1 | **Ghost tabs**: private tabs never saved/restored/historied. | per README | R4: cross-check our private-tab exclusion list against theirs (we already exclude history, session, downloads, permissions). |
| R2 | **Staged dist** (`tools/stage-cef.ps1`) next to bootstrap+DLL. | `tools/stage-cef.ps1` | R7: cross-check our `bundle-sandbox.ps1` runtime file list. |

## From Magnetite (`magnetite-browser/magnetite`)

| # | What | Their file | How it lands in Tessera |
|---|---|---|---|
| S2 | **Archive model**: `ArchivedTab` with a stable key, versioned container (`VERSION: u32`), bounded merge (`SYNCED_MOST = 2000`), newest-N selection and a chain-merge for persistence. | `crates/core/src/archive.rs:18-131` | R4: add an `archive` table + restore/merge logic; our session table already has a versioned blob pattern. |
| S3 | **Importer**: per-browser modules (`arc`, `chromium`, `firefox`, `zen`, `bookmarks_file`, `export`), installation detection, an `ImportError` with a `is_denied` classification, and a `SidebarSnapshot` intermediate model. | `crates/importer/src/{lib,arc,chromium,firefox,zen,bookmarks_file,export}.rs` | Post-R3 import wizard: their module split is exactly the shape we would need (Arc JSON, Chromium Bookmarks JSON, Firefox places, Zen workspace JSON, HTML bookmarks). |
| S4 | **URL encoding for search templates**: `template.replace("%s", urlencode(query))`, unreserved chars kept, space as `+`, everything else percent-encoded. | `crates/core/src/search.rs:7-29` | Any stage: verify our `build_search_url` encodes the same way (test with `a&b=c#d`, `Straße`). |
| S5 | **Split-tree model** for split view state. | `crates/core/src/split.rs` | R4 split view data model. |

## From RustChrome (`RustChrome/RustChrome`)

| # | What | Their file | How it lands in Tessera |
|---|---|---|---|
| E9 | **Anti-fingerprinting JS template**: per-session seed; canvas noise as a pure function of (byte index, seed) patched into `getImageData`/`toDataURL`; Date/Intl normalization; generic machine constants. | `crates/rc-core/src/privacy.rs:13-130` | R6: this is how we make the "Block fingerprinting" toggle real. Inject on document start via CEF (our `on_before_browse`/frame JS plumbing). |
| P1 | **Claim-by-claim PRIVACY doc** with verified/partial/not-implemented labels. | `docs/PRIVACY.md` | Release 1 docs set. |
| P2 | **Clear-on-exit session mode** as an option. | `crates/rc-core/src/store.rs` | R1 leftover: clear-browsing-data action. |

---

## Proposed plan from now on (peer-informed, stage by stage)

**Immediate quick wins (small, low-risk, any time):**
1. `system_exe` full-path for Explorer in the Downloads page (E8).
2. DLL-load hardening at startup (E3) - 10 lines, measurable safety.
3. Verify `build_search_url` encoding against S4's test vectors.

**R4 - Tabs, memory and sessions (next stage):**
- Freeze/discard with exemption policy (U1 + Zen's split/visible guards).
- Archive-on-close table + restore/search UI (S2).
- Split view on a split-tree model (S5).
- Rolling session backups + crash restore; private-tab exclusions re-checked against S1.
- (Design-only items are in the future design doc.)

**R5 - DevTools and testing:**
- `devtools_resources.pak` for dev builds; CDP-driven E2E; debug-port consent indicator (E7).

**R6 - Identity and privacy depth:**
- Windows Hello consent gate for privacy settings; sealed settings (E1); DPAPI-bound vault (E2, E5); enforced toggles with the anti-fingerprinting template (E9); per-site data controls; clear-data (P2).

**R7 - Production:**
- Ed25519-signed update manifest (R1), job-object containment (E4), winget package + default-browser registration, installer signing, docs set with per-claim verification (P1).

**Post-R3:** import wizard built on S3's module split.
