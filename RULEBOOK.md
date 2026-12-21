# Tessera — RULEBOOK (Re-Read Before Doing Anything)

> **MANDATORY:** Re-read this entire file before starting **every** slice or task.
> Steps, commands, templates, and debug guides live in `PLAYBOOK.md`.
> Current state lives in `CONTEXT.md` (branch `agent/overnight-2026-12-20`, last green Rust gate `a1f2eaa`: **188 browser / 87 GPUI**, both crates edition `2021`, `rust-version = "1.95"` in `tessera-browser`).

---

## 1. Canonical Design & Repo Reality
- **Source of truth:** `current code & Git > latest CONTEXT.md > RULEBOOK.md > PLAYBOOK.md > older docs/AGENTS.md` (stale lines in older files never override current reality).
- **Theme:** Follow latest `CONTEXT.md` — **Zen glass tokens** in `prototype/tessera-gpui/src/theme.rs`, **Acrylic `Blurred`** default (`TESSERA_BACKDROP`: `opaque` | `mica` | `mica-alt`). Ignore retired Pure Black / egui / Servo / WebView2 docs.
- **Density contract:** Comfortable row `36.0` / title `13.0`; Compact row `28.0` / title `12.0`; **toolbar height = `0.0`** when sidebar is visible.
- **Honesty:** Never invent blocked counts, speeds, RAM savings, or working toggles. Keep known blockers honest (`H.264/AAC` unverified, `Widevine` absent, `DevTools` lacks `devtools_resources.pak`, `WebAuthn`/MV3 blocked by pinned CEF, permission rows not yet Space-scoped until Slice F3, CEF bootstrap exe may own its icon).

---

## 2. Hard NEVERs (Zero Exceptions)
1. **No new Cargo crates** (`--offline` lockfile). Only `embed-resource = "=3.0.12"` is already in the lockfile.
2. **No `unsafe` in `prototype/tessera-gpui`** (`#![deny(unsafe_code)]`). Outside it, every `unsafe` needs `// SAFETY:`.
3. **No `.unwrap()`, `.expect()`, or `slice[i]`** in runtime code (tests only). Use `?`, `let-else`, `.ok_or(...)`, `.get(i)`.
4. **No weakening or deleting tests**, no broad `#[allow(...)]` lint silencing, no stub/no-op UI controls.
5. **No guessed symbols or line numbers** — read the exact target file and `Cargo.toml` `edition` first.
6. **No third-party favicon APIs** (Google `s2/favicons`, DDG, etc.). Use CEF `on_favicon_urlchange` + `browser_host.download_image` on the tab's own context; keep private-tab favicons **memory-only** (drop on close).
7. **No pushing to `main`**, no force-push/rebase/amending pushed commits, no mixing unrelated slices in one commit.
8. **No touching real profiles** (`%APPDATA%\Tessera`, `%LOCALAPPDATA%\Tessera\cef-cache`), global `~/.config/opencode/`, or binary-patching `libcef.dll` / bootstrap exe.
9. **No retired paths** (egui, Servo, WebView2) and no unnecessary wrapper files/abstractions.

---

## 3. Non-Negotiable Architecture Invariants
- **Window titlebar (Slice A):** Use `appears_transparent: true` + `title: Some("Tessera".into())`. Never plain `titlebar: None` (blanks taskbar label).
- **CEF child HWND occlusion:** Native CEF child HWNDs render **above** GPUI. Dialogs must hide the child; any sidebar-hidden top control strip **must subtract its exact height from CEF content rect top Y**; sidebar menus must stay bounded or hide the child.
- **Clean shutdown & focus:** Custom Close **must** run the existing flush/`do_close` → `cef::shutdown()` path (never `process::exit`). Keep `engine::cef::preflight()` before any CEF call, `SW_SHOWNOACTIVATE` for child windows, and keep hidden CEF browsers alive for internal-page tabs until tab close.
- **Navigation ownership:** Only navigate CEF inside reconcile when `last_session_url` / `should_navigate_to_session` says the session URL changed (otherwise links bounce back).
- **Slice B `legacy_global` Studio rule:** Fresh profiles = `0` named Spaces, built-in default area `0` owns `""`. Existing v3 profiles with `Studio (legacy_global = true)` must **keep `""` (zero lost logins)** AND **no two distinct active non-private areas may share the same CEF isolation key**.
- **Privacy isolation:** Private tabs are unfileable, never enter the `Ctrl+Shift+T` closed stack, keep `source_is_private` on `open_tab_in_space`, keep favicons memory-only, and never leak into persistent Space storage.
- **Reload honesty:** Cross-Space tab moves that change CEF request context recreate the browser and **reload** — return `context_changed: bool` and never claim zero-reload until `#29`.

---

## 4. Agents & Your 10 OpenCode Free Models
Use **only** installed agents from `~/.config/opencode/` and **only** models enabled in **OpenCode Free** *(use `ai.opencode.desktop\opencode-cli.exe` v2.6.4 — the `opencode` PATH shim is broken)*:

| Role | Installed Agent(s) | Exact Free Model Slug |
|---|---|---|
| Primary orchestrator & edits | `build` | `opencode/muse-ember-1.1-free` *(1M ctx)* |
| Focused heavy subagents | `architect`, `code-architect`, `planner`, `tdd-guide`, `rust-build-resolver`, `cpp-build-resolver` | `opencode/deepseek-v4.1-flash-free` *(200K ctx)* |
| Independent cross-model review *(once/slice — never review `build` with Muse Ember)* | `rust-reviewer`, `code-reviewer`, `cpp-reviewer`, `silent-failure-hunter`, `pr-test-analyzer`, `type-design-analyzer` | `opencode/subq-savant-1.4-free` |
| Security, privacy, vault & DB *(ZDR)* | `security-reviewer`, `database-reviewer` | `opencode/hy4-flash-free` *(1M ctx, ZDR)* |
| Fast lookup, crate docs, comments, docs sync | `code-explorer`, `docs-lookup`, `doc-updater`, `comment-analyzer` | `opencode/mimo-v2.6-flash-free` |
| Shrink diffs & delete dead helpers | `code-simplifier`, `refactor-cleaner` | `opencode/muse-ember-1.1-free` |
| Live proof & scripts | `e2e-runner` (`Super VL` visual / `Lightning` scripts), `build-error-resolver` | `opencode/nemotron-3.5-super-vl-free` / `opencode/nemotron-3.5-lightning-free` |
| Fallback only | `build` *(no local `general` / `explore` agent configured; backups: `iceman-free`, `flint-v1.1-free`, `big-pickle`)* | `opencode/flint-v1.1-free` *(never send vault secrets to `big-pickle`)* |

**SKIP completely:** `go-*`, `java-*`, `kotlin-*`, `php-*`, `python-*`, `ruby-*`, `dart-*`, `flutter-*`, `fastapi-*`, `react-*`, `vue-*`, `typescript-*`, `marketing-agent`, `gan-*`, `conversation-analyzer`, `harness-optimizer`, `loop-operator`.

---

## 5. Shortest-Code & Rust Rules (Avoid These 12 AI Mistakes)
Prefer: `let-else` · `.ok_or(_)?` · `std::mem::take`/`replace` · `.as_deref()` · `.is_some_and()` / `.is_none_or()` (1.82+) · `.take_if()` (1.80+) · `std::sync::LazyLock` (1.80+) · `.entry()` or check `insert().is_some()` · `.retain()` · `.iter().position()` / `.filter_map()` · `&str` / `&[T]` · `#[serde(default)]` · drop `MutexGuard` inside `{ ... }` **before** waking UI or calling CEF.

Never do:
1. `.clone()` spam to silence borrow checker
2. `.unwrap()` / `.expect()` / `slice[i]` in runtime code
3. Giant nested `match` pyramids instead of `let-else` / combinators
4. `&String` / `&Vec<T>` params
5. Double `HashMap` lookup (`contains_key` + `insert`)
6. Holding `MutexGuard` across wakes, I/O, or CEF FFI
7. Removing from `Vec` inside `for i in 0..len`
8. `#[serde(deny_unknown_fields)]` on persisted session/settings blobs
9. Swallowing errors with `let _ = save(...);`
10. Edition 2024 `let` chains (`if let ... && ...`) in an Edition 2021 crate
11. Unneeded crates (`once_cell`, `reqwest`, `image`, `anyhow`)
12. Manual `let mut out = vec![]; for ... { out.push(...); }` loops

---

## 6. Overnight / Unattended Mode Rules *(Only When Explicitly Invoked)*
Trigger phrases: **"run overnight" / "don't ask questions" / "work unattended"**.
1. **Zero questions inside the allowed queue (`A → G` in `PLAYBOOK.md`).** Stop before H / owner-gated unless requested. On minor ambiguities, pick the smallest, safest, backward-compatible option, log 1 line in `OVERNIGHT_LOG.md`, and keep going.
2. **Hard stops:** Stay on `agent/overnight-2026-12-20` (never `main`); no R7 release/signing/installer; no experimental RAM flags or fake `BENCHMARKS.md`; no real profile access; on Firewall/UAC/Hello popups, log `BLOCKED` and move on.
3. **3-strike revert-and-skip:** After 3 consecutive failures on a task, save the error summary in `OVERNIGHT_LOG.md`, revert **only** that task's uncommitted edits back to the last green commit (never `reset --hard` over unrelated files), mark `SKIPPED (needs human)`, and jump to the next **independent** unblocked task.
4. **Rate-limit wait rule (DO NOT steal an agent's work early):** If an agent fails due to rate limits, wait **60 seconds** and check whether it resumed. Keep checking every **60 seconds** — do **not** duplicate, overwrite, or take over its work until **5 full minutes** have passed with no success; then log the timeout in `OVERNIGHT_LOG.md` and proceed.
5. **Per-task hygiene:** Commit after each green gate · kill only **your** spawned test processes · delete temp profile dirs · confirm clean `git status` · append 3–5 lines to `OVERNIGHT_LOG.md`.
6. **Final Audit & Safe Auto-Shutdown *(OVERNIGHT RUN ONLY — never in normal sessions)*:**
   - After the allowed queue finishes, run `rust-reviewer` + `code-reviewer` (`SubQ Savant 1.4 Free`) + `security-reviewer` (`Hy4 flash Free` ZDR) + optional `code-simplifier` (`Muse Ember 1.1 Free`) across the branch for correctness, optimization, and safety. Fix real issues, update `CONTEXT.md` + `OVERNIGHT_LOG.md`, and run the full final gate + sandbox bundle rebuild.
   - Owner-gated items **do NOT count** against 100% (benchmarks, human/hardware QA, R7 release, Firewall/UAC/Hello popups, known CEF blockers like WebAuthn/DevTools/Widevine). Any non-owner-gated item marked `SKIPPED (needs human)` must be **clearly documented at the top of `OVERNIGHT_LOG.md`** (with exact error/cause and next step) — it does **not** prevent auto-shutdown.
   - **If and only if** the final build/tests on all completed work are 100% green, saved, committed, pushed to `agent/overnight-2026-12-20` (`git status -sb` shows no tracked changes and **not** `[ahead N]`), and any skipped items are clearly documented, run:
     ```powershell
     shutdown /s /t 60 /c "Tessera overnight run complete and verified"
     ```
   - Otherwise (broken build, failing tests, uncommitted work, or unpushed commits), **do NOT shut down** — record the exact blocker at the top of `OVERNIGHT_LOG.md`.

---

## 7. Snippet to Append to `AGENTS.md` (Paste Once)
```markdown
## Tessera Mandatory Rules Pointer (2026-12-21)
- **MANDATORY:** Re-read the entire `RULEBOOK.md` before starting every slice or task.
- Steps, commands, templates, and debug guides live in `PLAYBOOK.md` (follow strictly in order: `A -> B -> C -> D -> E -> F -> G`, stop before H / owner-gated unless requested).
- Current state lives in `CONTEXT.md` (branch `agent/overnight-2026-12-20`, last green Rust gate `a1f2eaa`: **188 browser / 87 GPUI**, both crates edition `2021`, `rust-version = "1.95"` in `tessera-browser`; `theme.rs` Zen glass + Acrylic `Blurred`).
```
