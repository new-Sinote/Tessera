# Tessera — PLAYBOOK (Step-by-Step Execution)

> **MANDATORY FIRST STEP:** Re-read `RULEBOOK.md` before doing **anything** in this file.
> Read **only** the section for your active slice — do not load unrelated slices.

**Index:** §1 9-Step Loop · §2 Commands · §3 File Manifest · §4 Ordered Slices (A–H) · §5 Code Templates · §6 Traps & Debug · §7 Overnight Launch Prompt · §8 Done Checklist

---

## §1. 9-Step Loop (Repeat For Every Slice)

```text
1. Read/Map -> 2. [Design Gate] -> 3. Red Test -> 4. Minimal Edit -> 5. Fast Test (max 3 fixes)
-> 6. Simplify -> 7. Full Gate + Bundle -> 8. Cross-Model Review (once!) -> 9. Live Proof + Docs + Commit
```

| Step | What To Do | Pass / Stop Condition |
|---|---|---|
| **1. Read & Map** | Open exact target files, confirm `Cargo.toml` `edition` & crate APIs | Zero guessed symbols |
| **2. Design Gate** *(risky slices)* | Lock invariants (`legacy_global` vs area `0`, reload honesty) | Ask user (or safest option if overnight) |
| **3. Red Test** *(core/logic)* | Write smallest failing unit test first | Fails for right reason |
| **4. Minimal Edit** | Smallest diff; reuse existing helpers; use §5 templates | Only §3 files touched |
| **5. Fast Test** | Filtered `cargo test --offline <filter>` | **Max 3 fix attempts** |
| **6. Simplify** *(if diff grew)* | Remove duplication, flatten nesting, delete dead helpers | Behavior unchanged |
| **7. Full Gate** | `fmt --check` · `clippy -D warnings` · `test` · `build --release` (+ bundle) | 0 warnings, 0 failures |
| **8. Review** *(once/slice)* | Cross-model audit per `RULEBOOK.md` §4 | Fix real bugs only; rerun Step 7 if edited |
| **9. Proof & Commit** | Isolated live run, update `CONTEXT.md` with **real** counts, commit | Clean `git status` · fill §8 |

*Session hygiene:* Start a fresh session after each major slice (tell it to read `AGENTS.md`, `RULEBOOK.md`, `CONTEXT.md`, and the next slice in `PLAYBOOK.md`).

---

## §2. Commands (PowerShell)

**1. Load MSVC & clear proxies (every new shell):**
```powershell
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && set' |
  ForEach-Object { if ($_ -match '^([^=]+)=(.*)$') { Set-Item -Path "Env:$($Matches[1])" -Value $Matches[2] } }
$env:HTTP_PROXY=$null; $env:HTTPS_PROXY=$null; $env:ALL_PROXY=$null
$env:http_proxy=$null; $env:https_proxy=$null; $env:all_proxy=$null
```

**2. Fast filtered test:**
```powershell
cargo test --offline --manifest-path prototype\tessera-browser\Cargo.toml <filter>
cargo test --offline --manifest-path prototype\tessera-gpui\Cargo.toml <filter>
```

**3. Full gate (run from each affected crate root):**
```powershell
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo build --offline --release
```

**4. Rebuild sandbox bundle (close running Tessera first; from `prototype\tessera-gpui`):**
```powershell
cargo build --offline --release --features sandbox --lib
powershell -File ..\..\scripts\bundle-sandbox.ps1 -Release
```

**5. Isolated live run (`$env:TESSERA_BACKDROP = "opaque" | "mica" | "mica-alt"`):**
```powershell
$tmp = Join-Path $env:TEMP ("tessera-test-" + [guid]::NewGuid().ToString("N").Substring(0,8))
New-Item -ItemType Directory -Force $tmp | Out-Null
$env:LOCALAPPDATA = $tmp; $env:APPDATA = $tmp
.\prototype\tessera-gpui\target\bundled-release\tessera_gpui.exe
```

**6. Process check / test cleanup:**
```powershell
Get-Process | Where-Object { $_.ProcessName -match 'tessera' } | Select-Object Id, ProcessName, Path
# Emergency cleanup for YOUR spawned test process only:
# Get-Process | Where-Object { $_.ProcessName -match 'tessera' } | Stop-Process -Force
```

**7. Safe 3-strike revert, rate-limit wait & pre-shutdown push check:**
```powershell
# Safe partial revert (NEVER git reset --hard or git clean -fd):
git status --short
git restore --staged --worktree -- <only_task_files> # delete only untracked files created by that task

# Rate-limit wait (repeat up to 5 checks / 5 full minutes before taking over):
Start-Sleep -Seconds 60

# Pre-shutdown push check (must be clean and NOT [ahead N]):
git status -sb
```

---

## §3. File Manifest

| Action | Path | Slices |
|---|---|---|
| **Create** | `prototype/tessera-gpui/build.rs` | A3 (canonical repo-root `assets/app.ico`, Template T7) |
| **Create** *(if needed)* | `prototype/tessera-gpui/assets/app.rc` | A3 (`1 ICON "../../../assets/app.ico"` from the `.rc` location; verify against `rc.exe` cwd during A3) |
| **Create** *(move)* | `scripts/tessera-engine-test.ps1` *(or `tests/`)* | E / `G-07` (from `%TEMP%\opencode\tessera-engine-test.ps1` or `DEVELOPMENT_REPORT.md` §7) |
| **Create** *(owner-gated)* | `BENCHMARKS.md` | Only after real measurements |
| **Modify** | `AGENTS.md` | Append `RULEBOOK.md` §7 pointer block |
| **Modify** | `prototype/tessera-gpui/Cargo.toml` | A3 `[build-dependencies]` `embed-resource = "=3.0.12"` |
| **Modify** | `prototype/tessera-gpui/src/lib.rs` | A1 `appears_transparent: true` + `title: Some("Tessera".into())` |
| **Modify** | `prototype/tessera-gpui/src/shell/{mod,sidebar,toolbar}.rs` | A2 controls + CEF top-Y offset · B4 filing/drag · C1–C3 tab UX · D1–D3 favicons/loading/mute · F1 `Ctrl+Shift+C` |
| **Modify** | `prototype/tessera-gpui/src/shell/{pages,welcome}.rs` | B5 read-only default area · F3–F4 `"Forget this site"` / Shields · G `#54` |
| **Modify** | `prototype/tessera-browser/src/core/{mod,storage}.rs` | B1–B3 (`AreaIndex`, `starter()`, v3/v4 guard, filing) · C1–C2 closed stack / dup / close-others · F3 permission scoping |
| **Modify** | `prototype/tessera-browser/src/engine/cef.rs` & `engine/cef/` | D1–D3 (`on_favicon_urlchange`, `download_image`, `on_loading_state_change`, `set_audio_muted`) · F1 `CopyLink` · F3 `ClearSiteDataTask` · F4 Shields |
| **Modify** | `prototype/tessera-browser/src/engine/geometry.rs` | F2 connect existing letterbox helper |
| **Modify** | `CONTEXT.md` | Real test counts & status after each green slice |

---

## §4. Ordered Slices (A → H, Then Owner-Gated)

Work **strictly in order**; each slice batches related files so you never reopen the same module unnecessarily.

### Slice A — Borderless Window + Custom Controls + `app.ico` *(Native)*
*Agents:* `code-explorer`/`docs-lookup` (`MiMo-V2.6-Flash Free`) → `build` (`Muse Ember 1.1 Free`) → `rust-reviewer`+`code-reviewer` (`SubQ Savant 1.4 Free`) → `e2e-runner` (`Super VL`/`Lightning`) → `doc-updater` (`MiMo-V2.6-Flash Free`).
*Read first:* `docs/superpowers/specs/2026-12-21-borderless-window-design.md`, `docs/superpowers/plans/2026-12-21-borderless-window.md`, `prototype/tessera-gpui/Cargo.toml`, `src/lib.rs`, `src/shell/{mod,sidebar,toolbar}.rs`, `src/theme.rs`.

- **A1:** Set `titlebar: Some(TitlebarOptions { title: Some("Tessera".into()), appears_transparent: true, traffic_light_position: None })` in `src/lib.rs` (verify exact pinned `gpui` struct fields first).
- **A2 (Template T6):** One shared control helper: `WindowControlArea::Drag`, `Min` (`minimize_window()`), `Max` (`zoom_window()`), `Close` (existing clean flush/shutdown). Sidebar open → controls in sidebar header (`toolbar height = 0.0`). Sidebar hidden → thin top strip (e.g. `32px`) and **subtract exact height from CEF content rect top Y**. Verify contrast across all backdrops (`theme.rs`) and `SW_SHOWNOACTIVATE` focus.
- **A3 (Template T7):** Add `embed-resource = "=3.0.12"` to `[build-dependencies]`, create `build.rs` (+ `assets/app.rc` if needed). Verify exact `[[bin]]` name. Check bundle exe icon honestly (document if CEF bootstrap owns it).
- **A4:** Live-test both plain (`tessera-gpui-spike.exe`) and bundled (`tessera_gpui.exe`): bar gone · taskbar reads `"Tessera"` · drag/double-click/Win11 snap · Min/Max/Close sidebar open & hidden · exit `0` + 0 orphans · full gate · update `CONTEXT.md` · commit.

### Slice B — Zero-Workspace Model + Tab/Link Filing *(Hard per-task gate)*
*Agents:* `architect` (`DeepSeek V4.1 Flash 1214 Free`) → `type-design-analyzer` (`SubQ Savant 1.4 Free`) → `tdd-guide` (`DeepSeek V4.1 Flash 1214 Free`) + `build` (`Muse Ember 1.1 Free`) → `database-reviewer`+`security-reviewer` (`Hy4 flash Free` ZDR) + `silent-failure-hunter`+`pr-test-analyzer`+`rust-reviewer`+`code-reviewer` (`SubQ Savant 1.4 Free`) → `refactor-cleaner` (`Muse Ember 1.1 Free`) → `doc-updater` (`MiMo-V2.6-Flash Free`).
*Read first:* `docs/superpowers/plans/2026-12-21-zero-workspace-model.md`, `core/{mod,storage}.rs`, `engine/mod.rs`, `engine/cef/`, `shell/{mod,sidebar,pages,welcome}.rs`.

- **GATE before B2:** Lock `legacy_global` Studio non-collision rule (`RULEBOOK.md` §3). Unit-test real v3 Studio/Research/Personal blob: zero lost logins, Studio stays `""`, `Research`/`Personal` keep `id:<n>`, zero duplicate keys across distinct active non-private areas.
- **B1 (Template T1):** `starter()` → `0` named Spaces, active = `AreaIndex::DEFAULT` (`0`), initial tab in default area. Unit-test round-trip `0` and `1..`.
- **B2 (Template T3):** Prefer `#[serde(default)]` if v3-compatible; else v4 keeping v3 restore untouched. Unit-test fresh round-trip · v3 Studio blob intact (tabs, `legacy_global`, `id:<n>`, splits) · corrupt/empty blob safe fallback.
- **B3 (Template T2):** Implement `move_tab_to_area` & `open_tab_in_space(url, target, source_is_private)`. Unit-test all 6 rules: (1) private unfileable · (2) last tab in named Space refused · (3) split leaf pruned cleanly · (4) same-area no-op · (5) `open_tab_in_space` preserves `source_is_private` · (6) return `context_changed: bool`.
- **B4:** Tab context menu `"Move to Workspace"` (disabled for private/last tab) · Link context menu: fix no-op `"Open link in new tab"` + `"Open link in Workspace"` keeping privacy · Keep menus inside sidebar or hide CEF child · Drag tab row → workspace dot (tab ID payload only; `theme.rs` highlight; block private/sole tab) · Verify `sync_space_keys` runs before reconcile next frame.
- **B5:** No startup workspace prompt, no welcome auto-creation, `+` creates optional named Spaces, `Settings -> Spaces` default area read-only (match Slice B plan on Create button). Full gate (**both** crates) · update `CONTEXT.md` · commit.

### Slice C — Daily-Driver Tab Ergonomics *(Pure Core + GPUI)*
*Agents:* `code-explorer` (`MiMo-V2.6-Flash Free`) → `tdd-guide` (`DeepSeek V4.1 Flash 1214 Free`) + `build` (`Muse Ember 1.1 Free`) → `security-reviewer` (`Hy4 flash Free` ZDR) + `rust-reviewer` (`SubQ Savant 1.4 Free`) → `doc-updater` (`MiMo-V2.6-Flash Free`).

- **C1 — Reopen closed tab (`Ctrl+Shift+T`):** Bounded `VecDeque<ClosedTab>` (cap `20`, memory-only, **never** push private tabs or empty newtab dupes). Store `(url, title, target_area: AreaIndex, was_pinned)`; deleted named Space falls back to `AreaIndex::DEFAULT`. Unit-test eviction, private exclusion, fallback.
- **C2 — Middle-click close + Duplicate + Close Others:** `MouseButton::Middle` on tab row → close action. Context menu `"Duplicate Tab"` (same `AreaIndex`, keeps `is_private`) and `"Close Other Tabs"` (only **unpinned**, non-split-protected tabs in **current** `AreaIndex`). Reuse Slice B helpers.
- **C3 — Sleeping/discarded tab row cue:** Dim discarded rows slightly with existing `theme.rs` muted tokens (zero fake RAM numbers).
- **Verify:** Unit tests + isolated live checks (`Ctrl+W` → `Ctrl+Shift+T`, private excluded, middle-click, Duplicate, dimmed discarded row) · full gate · commit.

### Slice D — Live Tab Feedback & Favicons *(One CEF Handler Pass)*
*Agents:* `docs-lookup` (`MiMo-V2.6-Flash Free`, look up ALL 3 `cef 158.1.1` APIs at once) → `build` (`Muse Ember 1.1 Free`) + `cpp-build-resolver` (`DeepSeek V4.1 Flash 1214 Free`, only on FFI error) → `cpp-reviewer`+`rust-reviewer` (`SubQ Savant 1.4 Free`) + `security-reviewer` (`Hy4 flash Free` ZDR) → `e2e-runner` (`Nemotron 3.5 Super VL Free`) → `doc-updater` (`MiMo-V2.6-Flash Free`).

- **D1 — Real site favicons *(fixes `Y` badge on YouTube)*:**
  - `DisplayHandler::on_favicon_urlchange` → first `http`/`https`/`data:` URL; skip unchanged (prevents SPA churn).
  - `browser_host.download_image(&url, 1, 64, 0, callback)` (uses tab's own CEF context).
  - Callback: `http_status_code == 200` + matching `tab_generation`/origin + extract PNG/bitmap (cap `64px`) → store in `SharedState`, drop lock (T4), wake via `UiWaker`.
  - `sidebar.rs` (and Essentials): render `16x16` from bounded memory cache (T5); keep `theme.rs` letter fallback unchanged when loading/internal/missing. Private tabs: memory-only on open tab, dropped on close.
- **D2 — Tab-row loading indicator:** Wire `LoadHandler::on_loading_state_change` (`is_loading`). Swap `16x16` favicon slot for subtle loading glyph while loading (`toolbar height = 0.0` preserved; skip flicker on instant `tessera://` pages).
- **D3 — Per-tab audio indicator & click-to-mute:** Reuse memory-saver's audible flag. Show speaker/muted icon button **only when audible or muted** (click stops row-select propagation, calls `browser_host.set_audio_muted(...)`).
- **Verify:** YouTube in isolated profile → loading cue → real icon → play video → speaker icon mutes/unmutes; private tab writes zero favicon files · full gate · commit.

### Slice E — GPUI Closure & Repo Hygiene
*Agents:* `e2e-runner` (`Lightning` scripts / `Super VL` 150% DPI) + `refactor-cleaner` (`Muse Ember 1.1 Free`) + `doc-updater` (`MiMo-V2.6-Flash Free`).
- `G-04` live proof (tab CRUD, focus, dialogs, prompts, shutdown, 150% DPI) · `G-07` move E2E harness into repo · `G-08` fix `CONTEXT.md` drift/counts · `G-06` clean up/document `reference/` & `vendor/`.

### Slice F — Privacy Wiring & Per-Site Controls
*Agents:* `code-explorer` (`MiMo-V2.6-Flash Free`) → `tdd-guide` (`DeepSeek V4.1 Flash 1214 Free`) + `build` (`Muse Ember 1.1 Free`) → `database-reviewer`+`security-reviewer` (`Hy4 flash Free` ZDR) + `cpp-reviewer` (`SubQ Savant 1.4 Free`, if touching `cef.rs`) → `doc-updater` (`MiMo-V2.6-Flash Free`).
- **F1:** Clean copy-link (`core/links.rs` → CEF `CopyLink`) + **`Ctrl+Shift+C`** copy clean active-tab URL (toast via `shell/toasts.rs`; keep private/non-`http(s)` unrewritten). *Shortcut note:* verify `Ctrl+Shift+T` / `Ctrl+Shift+C` don't collide with existing Tessera shortcuts (Chromium normally binds `Ctrl+Shift+C` to DevTools, currently blocked by missing `devtools_resources.pak`).
- **F2:** Wire existing `engine/geometry.rs` letterbox helper + Privacy-First preset.
- **F3:** Wire `permission_db_host` once against `AreaIndex` keys + clean hardcoded names in `ClearSiteDataTask` + one-click **`"Forget this site"`** (clears cookies/storage/permissions **only for active origin + current Space**).
- **F4:** Shields UI (`theme.rs`, schema v8 `core/shields.rs`) + enforce layers (ads/trackers, 3P cookies, cosmetic filtering, referrer trimming, WebRTC; keep param-stripping exemption) + Privacy report (**real local counters only**).

### Slice G — Diagnostics & Library Correctness
*Agents:* `build` (`Muse Ember 1.1 Free`) → `database-reviewer` (`Hy4 flash Free` ZDR) + `silent-failure-hunter` (`SubQ Savant 1.4 Free`) → `doc-updater` (`MiMo-V2.6-Flash Free`).
- `tessera://engine` (`#54`: CEF/Chromium version & age, sandbox, GPU, preset/feature count, `core/network.rs` closed endpoints, exact `"Safe Browsing: none; crash dumps: local-only; Tor: not included"`) · `57` error pages/omnibox trust · `55` history/bookmarks CRUD/export/retention · `56` downloads · `58` saved sign-ins/permissions UI.

### Slice H — Daily-Driver Identity
*Agents:* `planner` (`DeepSeek V4.1 Flash 1214 Free`) → `build` (`Muse Ember 1.1 Free`) → `security-reviewer` (`Hy4 flash Free` ZDR) + `rust-reviewer` (`SubQ Savant 1.4 Free`).
- In-page autofill UI + save-on-submit (`core/vault.rs`). Keep WebAuthn, DevTools (`devtools_resources.pak` missing), Spellcheck, Widevine honestly blocked.

### Owner-Gated (Do NOT Start Overnight)
- Benchmarks (`BENCHMARKS.md`, `48–51`, no experimental RAM flags first) · Human/hardware QA & fresh GPUI screenshots · R7 bundle/installer/signing/CI/update rehearsal.

---

## §5. Code Templates (Match Real Names First!)

**T1 — `AreaIndex` (B1):**
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AreaIndex(pub usize);
impl AreaIndex {
    pub const DEFAULT: Self = Self(0);
    pub const fn is_default(self) -> bool { self.0 == 0 }
    pub const fn named_index(self) -> Option<usize> { self.0.checked_sub(1) }
    pub const fn from_named(i: usize) -> Self { Self(i + 1) }
}
```

**T2 — Flat `move_tab_to_area` guard (B3):**
```rust
pub struct MoveTabResult { pub moved: bool, pub context_changed: bool }
pub fn move_tab_to_area(&mut self, tab_id: TabId, from: AreaIndex, to: AreaIndex) -> Result<MoveTabResult, MoveTabError> {
    if from == to { return Ok(MoveTabResult { moved: false, context_changed: false }); }
    if self.is_private_tab(tab_id) { return Err(MoveTabError::PrivateTab); }
    if let Some(i) = from.named_index() {
        let space = self.spaces.get(i).ok_or(MoveTabError::MissingArea)?;
        if space.tabs.len() <= 1 { return Err(MoveTabError::LastTabInNamedSpace); }
    }
    let (fk, tk) = (self.area_isolation_key(from)?, self.area_isolation_key(to)?);
    let tab = self.remove_tab_from_area(from, tab_id)?; // prunes split leaf
    self.insert_tab_in_area(to, tab)?;
    Ok(MoveTabResult { moved: true, context_changed: fk != tk })
}
```

**T3 — Backward-compatible session struct (B2):**
```rust
#[derive(Serialize, Deserialize, Default)] // NEVER add deny_unknown_fields!
struct PersistedSession {
    #[serde(default)] default_area: PersistedArea,
    #[serde(default)] spaces: Vec<PersistedSpace>,
    #[serde(default)] active_area: usize,
}
```

**T4 — Anti-deadlock mutex drop:**
```rust
let changed = {
    let Ok(mut state) = self.shared.lock() else { return; };
    state.update(val)
}; // guard dropped BEFORE wake / CEF FFI
if changed { self.waker.wake(); }
```

**T5 — Bounded memory-only favicon cache (single lookup):**
```rust
use std::collections::{HashMap, VecDeque};
pub struct FaviconCache<T> { cap: usize, order: VecDeque<String>, items: HashMap<String, T> }
impl<T> FaviconCache<T> {
    pub fn new(cap: usize) -> Self { Self { cap, order: VecDeque::new(), items: HashMap::new() } }
    pub fn get(&self, url: &str) -> Option<&T> { self.items.get(url) }
    pub fn insert(&mut self, url: String, value: T) {
        if self.cap == 0 || self.items.insert(url.clone(), value).is_some() { return; }
        while self.order.len() >= self.cap {
            if let Some(old) = self.order.pop_front() { self.items.remove(&old); }
        }
        self.order.push_back(url);
    }
}
```

**T6 — Shared window-controls helper (A2):**
```rust
fn render_window_controls(is_maximized: bool, cx: &mut Context<Self>) -> impl IntoElement {
    div().flex().items_center()
        .child(control_btn(WindowControlArea::Min, /* icon */, cx.listener(|_, _, w, _| w.minimize_window())))
        .child(control_btn(WindowControlArea::Max, /* max/restore */, cx.listener(|_, _, w, _| w.zoom_window())))
        .child(control_btn(WindowControlArea::Close, /* close */, cx.listener(|this, _, w, cx| this.request_clean_close(w, cx))))
}
```

**T7 — `build.rs` + `assets/app.rc` (A3 — verify `embed-resource` 3.0.12 API first!):**
```rust
fn main() {
    // build.rs runs with cwd = crate root (prototype/tessera-gpui);
    // the canonical icon lives at the repo root: ../../assets/app.ico
    println!("cargo:rerun-if-changed=../../assets/app.ico");
    #[cfg(target_os = "windows")]
    if std::path::Path::new("assets/app.rc").exists() {
        println!("cargo:rerun-if-changed=assets/app.rc");
        embed_resource::compile_for("assets/app.rc", ["tessera-gpui-spike"]);
    }
}
// prototype/tessera-gpui/assets/app.rc:   1 ICON "../../../assets/app.ico"
// Verify against rc.exe cwd during A3 (paths in .rc resolve from the rc compile cwd).
// Targets only the implicit package bin `tessera-gpui-spike` (not --features sandbox --lib cdylib `tessera_gpui.dll`).
```

---

## §6. Traps & Quick Debug Table

| Symptom | Cause | Fix |
|---|---|---|
| Blank taskbar title | `titlebar: None` | Use `appears_transparent: true` + `title: Some("Tessera".into())` |
| Controls unclickable when sidebar hidden | CEF child HWND starts at `y = 0` | Log `(x, y, w, h)`; subtract strip height from `y` / `h` |
| Placeholder icon (plain vs bundle) | Wrong target name / bootstrap owns PE icon | Check plain bin name; document bundle honestly |
| `cl.exe` / `cmake` / linker error | MSVC env not loaded | Re-run §2 step 1 in same shell |
| Cargo hangs / hits network `--offline` | Proxy vars or unapproved crate | Clear proxy vars; check `Cargo.lock` |
| `os error 5` exe locked | Tessera still running | Close all Tessera instances first |
| Orphan helpers / dirty close | Custom Close skipped shutdown | Route through `do_close` → `cef::shutdown()` |
| Lost Studio logins / shared cookies | Two active areas return `""` | Print `(area_idx, name, legacy_global, key)` in unit test |
| Focus lost / can't type | Child HWND used `SW_SHOW` | Keep `SW_SHOWNOACTIVATE` + check `engine/focus.rs` |
| Every link click bounces back | Reconcile navigated on page URL | Check `last_session_url` / `should_navigate_to_session` |
| Crash in `--type=` helper | CEF called before `preflight()` | Keep `engine::cef::preflight()` first |
| E2E hang on internal-page tab | Dropped hidden CEF browser | Keep hidden; destroy only on tab close |
| Wrong/leaked favicon | Third-party API / stale callback / disk write | Use CEF `download_image`, check generation, private memory-only |
| Windows Firewall popup | New exe path (secure desktop) | Human-only; log `BLOCKED` and continue overnight |

---

## §7. Copy-Paste Overnight Launch Prompt

```text
Read AGENTS.md, RULEBOOK.md, CONTEXT.md, and PLAYBOOK.md.
Run in RULEBOOK.md §6 Overnight Unattended Mode on branch agent/overnight-2026-12-20.
Follow the exact queue A -> B -> C -> D -> E -> F -> G (stop before H / owner-gated).
Zero questions, 3-strike revert-and-skip, 60s rate-limit checks (wait 5 full minutes before taking over), isolated profiles only, never push to main, log everything in OVERNIGHT_LOG.md.
At the end run the final audit/optimization/security review + full gate + bundle; ONLY if every non-owner-gated item is 100% green, saved, committed, and pushed (clean git status), run `shutdown /s /t 60 /c "Tessera overnight run complete and verified"`.
```

**`OVERNIGHT_LOG.md` starter template (update after each slice):**
```markdown
- **Status:** IN PROGRESS | DONE | BLOCKED (`<exact reason>`)
- **Commits:** `<hash>` — `<slice summary>`
- **Tests (browser / GPUI):** `<n>` / `<n>`
- **Builds (plain / bundle):** pass/fail · pass/fail
- **Decisions made:** `<1-line safe default picked>`
- **Skipped / Blocked / Next command:** `<none | item + exact reason>`
```

---

## §8. Done Checklist (Verified Facts Only)

- [ ] Commit hash(es) on `agent/overnight-2026-12-20`
- [ ] `cargo fmt --check` result
- [ ] `cargo clippy --offline --all-targets -- -D warnings` result
- [ ] Real `cargo test --offline` counts (browser + GPUI)
- [ ] Plain release + sandbox bundle build results
- [ ] Live checks run (temp profile deleted, 0 orphan test processes)
- [ ] Honest limits observed (bootstrap icon, reload on cross-Space move, untested 150% DPI/IME, Firewall popup)
