# AGENTS.md

## Project purpose and layout

- This repository is the workspace for developing new Rust applications with a project-local OpenCode setup.
- No Cargo package exists at the root yet. Place each new Rust app or library in its own directory with its own `Cargo.toml`.
- `.opencode/` holds project-local OpenCode config and active skills; `.opencode/disabled/` holds inactive components kept for rollback. Do not edit global OpenCode config, its service registration, database, or credentials.
- `docs/agent-resources.md` records installed resources. `docs/research/ANTI_SLOP_WEBSITES.md` is an existing reference list.

## Snapshot license rule (owner, 2026-12-21, permanent)

- For any supplied third-party snapshot (Echo, Orbit, Magnetite, …), the snapshot's **top-level `LICENSE` file is authoritative** for that local snapshot. Conflicting older texts inside the snapshot (README rights wording, Cargo/workspace `license` metadata, ADRs) are outdated and do not govern the import. This does not change Tessera's own Apache-2.0 licensing of its own code.

## Phase 2 commitment

- After the research and knowledge base in `docs/knowledge-base/` are complete — or when the user gives the Phase 2 goal and says `Continue` — execute Phase 2 per `docs/PHASE_2_PROTOTYPE.md`: plan, build, launch-test on Windows, screenshot, document, and save the first Rust browser prototype.
- Do not wait for permission to start Phase 2 once its preconditions are met. Incorporate any additional goal the user provides with `Continue`. Follow the Phase 2 prototype, verification, documentation, and shutdown rules in `docs/PHASE_2_PROTOTYPE.md`.
- **Engine superseded (2026-12-18):** CEF is now the only web engine; Servo was removed entirely at the user's direction. Where `docs/PHASE_2_PROTOTYPE.md` or the mission below says "never substitute CEF for Servo," that engine clause is superseded — the rest of the Phase 2 rules stand. Read `CONTEXT.md` first for current state.

## Skills

Before acting on a request, scan the available skills list (`<available_skills>`). If a skill's description matches the task, load it first with the `skill` tool using its exact ID, without waiting for the user to name it. Load only skills that clearly apply.

- Planning or design: `brainstorming` or `grilling`
- Rust implementation or code review: `ponytail` or `ponytail-review`
- Debugging: `systematic-debugging`
- Tests or verification: `test-driven-development`, `verification-before-completion`
- Finishing a branch: `finishing-a-development-branch`

Never auto-load hidden skills; use them only when the user asks for them (for example `grill-me`, `ultracave`, `megacave`, or `ponytail-task-to-pr`). To request a skill explicitly, `@`-mention it and pick it from the popup (or use the Skills picker).

### Mandatory skill routing (owner rule, 2026-12-20)

Before writing code, editing files, debugging, researching, reviewing, or giving implementation advice: scan skill names and descriptions in `<available_skills>`, load **every clearly matching non-hidden skill first**, then act. Do not proceed on memory alone when a matching skill exists. Re-scan at the start of each new workstream and whenever the task changes domain. If a loaded skill conflicts with this file or a Tessera-specific skill, follow the more specific/project skill and note the conflict.

Routing table (minimum set; add any other clearly matching skill):

- Any Rust code, Cargo, crates, `.rs`, borrow/lifetime, clippy/rustfmt: `rust-best-practices` + `ponytail`
- Rust review/audit: `rust-review` (with `rust-best-practices`)
- Rust tests/property/fuzz coverage: `rust-testing` + `tdd-workflow` (or `test-driven-development`)
- New feature/bugfix/refactor: `test-driven-development` (write/run failing test first where behavior changes)
- Bug, failing test, build failure, unexpected behavior: `systematic-debugging` before proposing fixes
- Before claiming done/committing/pushing: `verification-before-completion`
- Parallel independent subtasks: `dispatching-parallel-agents`; executing a multi-task plan with per-task agents: `subagent-driven-development`
- GPUI/gpui-kit GUI code, layout, screenshots, tests: `gpui-kit` + `gpui-kit-design-guides` (and `gpui-*` mechanics skills); reviewing GPUI code: `code-reviewer`/`rust-reviewer`
- Any Tessera UI screen/dialog/menu/settings/theme/copy change: `tessera-ui-design-system` + `egui-ui-design` (Tessera product rules only — the egui shell was retired 2026-12-21; GPUI mechanics from `gpui-kit-design-guides`)
- Accessibility, keyboard focus, contrast, zoom, screen readers: `accessibility` + `frontend-a11y`
- CEF handler/lifecycle/popup/download/dialog changes in `prototype/tessera-browser`: `tessera-cef-integration`
- SQLite/profile persistence/history/sessions/bookmarks/downloads/permissions in Tessera: `tessera-browser-storage` + `rusqlite-guide`
- `unsafe`, FFI, raw pointers, Win32/CEF bindings: `unsafe-checker` (every `unsafe` block needs `// SAFETY:`)
- Ownership/borrow/lifetime errors: `m01-ownership`; error-handling design: `m06-error-handling`; threads/async/channels/locks/races: `m07-concurrency`; performance work: `m10-performance`; dependency/crate choice: `m11-ecosystem`
- Security-sensitive code, credentials, auth, input handling, downloads, protocol launches: `security-review` (+ `agent-security-hardening` when agents/untrusted content cross a trust boundary)
- Web/HTTP/API work in Rust: `domain-web`; CLI tools: `domain-cli`; embedded/`no_std`: `domain-embedded`; ML/inference: `domain-ml`; IoT/MQTT/devices: `domain-iot`; fintech/money/ledger: `domain-fintech`; cloud-native/K8s/gRPC: `domain-cloud-native`
- Research/current facts: use the available research/search skills and tools for the domain (for example `deep-research`, `research-ops`, `docs-lookup`/`documentation-lookup` for library docs) and cite sources; never fabricate benchmarks/APIs.
- Codebase exploration before new work: prefer the `explore`/`code-explorer` subagent for broad searches; specialist reviewers (`code-reviewer`, `rust-reviewer`, `security-reviewer`, etc.) after writing code.

This routing rule is permanent: apply it at the start of every coding and research task without waiting for the user to name a skill.

## Verification gate

After any code change, run from the crate or workspace root:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Fix everything they report. If a command cannot run, say so and why; never claim it passed.

## Rust rules

- Do not use `unsafe` without explaining why it is necessary and asking first. Any approved `unsafe` block needs a `// SAFETY:` comment; any `unsafe fn` needs a `# Safety` section explaining caller requirements.
- Do not use `unwrap` or `expect` for errors that can happen at runtime. Return or propagate `Result`/`Option` with `?` and handle failures explicitly.
- Ask before adding a dependency. Before adding it, check its current version with `cargo info <crate>`, `cargo search`, or the official registry/docs.
- Never delete or weaken tests to make them pass. Fix the cause and add tests for new or changed behavior.

## Working style

- Work autonomously. Do not ask the user questions or wait for approval; the user may be unavailable or asleep. This supersedes every "ask first" rule below and elsewhere in this file.
- When a decision is needed, investigate, choose the safest reversible option, document the assumption or uncertainty in the repository, and continue. Never make destructive or irreversible changes without a backup; if something genuinely blocks one part of the work, document it and continue with independent work.
- Never claim something works without running the relevant command and reporting the result. State clearly what was and was not verified.
- Prefer built-in Cargo/rustc tools (`cargo fmt`, `cargo clippy`, `cargo test`, `cargo tree`, `cargo info`, `cargo metadata`) over third-party executables or MCP replacements.
- Keep configuration project-local; do not modify global tools or configuration without explicit approval.

## Continuous mission (do not forget)

The standing goal for this repository is one continuous mission, preserved verbatim in spirit:

1. **Phase 1 - Knowledge base first.** Complete, verify, and save the sourced, AI-readable knowledge base for the new Servo + Rust Windows browser under `docs/knowledge-base/` (core docs, competitor research, decisions/ADRs). Every important claim must be cited and evidence-labelled; never fabricate benchmarks, APIs, or compatibility.
2. **Phase 2 - Prototype second.** Immediately after the KB is complete, execute `docs/PHASE_2_PROTOTYPE.md`: review the KB, write the development plan, build the actual Windows Rust browser-shell prototype (custom title bar, tabs, address bar, navigation, sidebar, new-tab page, settings, Servo-ready content area), build and launch it, verify the UI and clean exit, save source/config/executable/screenshot/final report, and document blockers honestly. Never silently substitute Chromium/WebView2/CEF for Servo. *(Engine clause superseded 2026-12-18: CEF is the chosen engine — see `CONTEXT.md`.)*
3. **Finish.** When both phases are complete and verified, close test processes, confirm all work is saved, and gracefully shut down Windows. Do not stop for permission between phases. If usage runs out, resume the same mission on the next opportunity without repeating finished work. If genuine user intervention is required, notify the user and stop only the affected operation.

This goal persists across turns and sessions until both phases are complete.

---

## Master prompt — Build Tessera (owner-supplied, permanent)

> Installed 2026-12-21 from the owner-supplied `TESSERA_MASTER_PROMPT.md`.
> Follow it from code truth: where it conflicts with the repo or with a
> current owner step order, repo truth / current instruction wins and
> completed items are skipped. Already done at install time — do not redo:
> egui shell removed (`f9f9c57`, GPUI is the shipping shell, not merely
> "retiring"); GPUI sandbox-bundle defaults flipped (`0badbe1`); immutable
> `Space.id: u64` + `rename_space` already in core (F1) — reuse it, do NOT
> re-run the Phase 2 `SpaceId(String)` migration scaffold below; Zen-guide
> sidebar rebuild, docked editing omnibox, borderless page card, and Acrylic
> default backdrop already landed. The prompt's architecture rules,
> anti-bloat model, honesty rules, phased feature specs, and mandatory
> verification gate remain in force until the owner supersedes them. Its
> cited sources are installed as `docs/research/ULTIMATE_TESSERA.md` and
> `docs/research/TESSERA_IMPLEMENTATION_LIST.md`.

You are the senior Rust + Windows desktop engineer working on **Tessera**.

Read `ULTIMATE_TESSERA_f8b52543.md` and `TESSERA_IMPLEMENTATION_LIST_53824376.md`
first, then inspect the real codebase before editing anything. Trust code over
stale docs when they disagree.

## Non-Negotiable Architecture & Rules
1. **Official Shell (Final):** **GPUI Kit** (`prototype/tessera-gpui/`, Tarn
   Solid tokens: dark/light + 10% Space tint, Zen/Arc IA). **egui is legacy
   and retiring** — keep it only as a behaviour-parity reference until §9.4
   parity lands, then remove it.
2. **Engine (Fixed):** **CEF only** (`cef = "=158.1.1"`). Never substitute
   Servo/WebView2/Gecko/WebKit or add another JS engine.
3. **Platform:** Windows-only desktop (no macOS/Linux/mobile code paths).
4. **Rust Hygiene:**
   - `#![deny(unsafe_code)]` in `main.rs`/`lib.rs`. Any `unsafe` needs an
     explicit `// SAFETY:` comment (and `# Safety` doc on `unsafe fn`).
   - Zero runtime `.unwrap()` / `.expect()` (tests and documented glutin
     closure excepted). Return typed `Result` / fallback safely.
   - Ask before adding any new Cargo dependency. Never weaken existing tests.
5. **Product North Star:**
   - **Pleasant UX (Zen & Arc):** sidebar-first Spaces, Essentials, Glance,
     splits, command bar, optional horizontal tabs for switchers.
   - **Privacy (Brave, Helium, Mullvad/LibreWolf & Tor-inspired local
     principles):** zero telemetry, closed network inventory (`core/network.rs`),
     ad/tracker + 3p-cookie blocking, HTTPS-first, deterministic fingerprint
     reduction, WebRTC leak control, strict Referrer trimming, bounce-tracker
     cleanup, optional letterboxing, granular per-site Shields.
     *Honesty rule:* NEVER claim bundled Tor onion routing, ISP anonymity,
     Safe Browsing (G5 = none), crash-upload servers (S8 = local-only),
     unmeasured RAM/speed numbers, or unbuilt features (MV3, WebAuthn, Widevine).
   - **Low RAM & Fast Startup:** discarded-on-restore tabs, never reload moved
     tabs, lazy per-Space CEF contexts, shell-first paint, serialized adblock
     cache, strict ADR-0003 "off = dead" lifecycle.
   - **Stability:** obey MISTAKES 30–41 (`preflight()` first, UI-thread CEF
     affinity via `UiWaker`, `SW_SHOWNOACTIVATE`/`SW_HIDE` only, navigation
     ownership via `last_session_url`, dedicated per-popup client, single modal
     owner + `focus_shell()`, flush DB/session BEFORE shutdown wait, GPUI
     window/runtime destroy BEFORE `cef::shutdown()`).
6. **Zero-Bloat Model (CRITICAL):**
   - Disabled features render NO buttons/menus, initialize NO handlers, run NO
     timers/observers, and retain user data until explicitly deleted.
   - Core Invariants can NEVER be toggled off.
   - Security-Sensitive Opt-Ins (Boosts/per-site JS, DevTools) and
     network-endpoint features (live folders, custom block-list URLs, Wayback)
     stay OFF in ALL presets until individually confirmed.

## Ordered Execution Plan (work one slice at a time, verify after each)

### Phase 1 — Stabilize & Clean Up Before Adding Features
1. **Fix Forward / session-URL sync** in `prototype/tessera-gpui/` and add a
   regression test (`submit → Back → Forward → Back`).
2. **Pre-wait shutdown flush audit:** verify SQLite/session flush runs
   *before* entering the 5 s `process::exit(0)` fallback wait, and verify GPUI
   window/runtime tears down before `cef::shutdown()`.
3. **Split `prototype/tessera-gpui/src/shell.rs`** (2,929 lines / 91 fns) into
   focused modules (`shell/mod.rs`, `sidebar.rs`, `toolbar.rs`, `pages.rs`,
   `dialogs.rs`, `find.rs`, `toasts.rs`, `welcome.rs`) with zero behaviour
   change.
4. **Move `%TEMP%\opencode\tessera-engine-test.ps1`** into `scripts/` (or
   `tests/`) so temp cleanup cannot delete it.
5. **Fix drift:** update `CONTEXT.md`/`README.md` (`SCHEMA_VERSION = 8`, not
   v4), `core/vault.rs` header, `ui/content.rs` stale Engine limits copy, and
   `GPUI_UI_REPLICATION.md` §9 wording.

### Phase 2 — Immutable Space IDs (Prerequisite for Space Features)
Migrate `Space` identity from display name to an immutable `SpaceId`:

```rust
// core/mod.rs — never key CEF contexts or SQLite permissions by display name
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SpaceId(pub String); // e.g., "studio", "research", or UUID v4 for new spaces

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Space {
    pub id: SpaceId,
    pub name: String, // freely renameable without orphaning state
    pub icon: Option<String>,
    pub tint_rgb: Option<[u8; 3]>, // tarn 10% sidebar mix
    pub separate_history: bool,
    pub is_legacy_global: bool, // true ONLY for default "studio" (R4d compatibility)
}

impl Space {
    pub fn context_key(&self) -> Option<&str> {
        if self.is_legacy_global { None } else { Some(&self.id.0) }
    }
}

// Legacy migration helper: keep existing Studio/Research/Personal state intact
pub fn migrate_space_id(legacy_name: &str) -> SpaceId {
    match legacy_name.trim().to_ascii_lowercase().as_str() {
        "studio" => SpaceId("studio".to_string()),
        "research" => SpaceId("research".to_string()),
        "personal" => SpaceId("personal".to_string()),
        other => SpaceId(format!(
            "space-{}",
            other.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>()
        )),
    }
}
```

Write a unit test verifying renaming `space.name` leaves `space.context_key()`
and permission storage keys unchanged.

### Phase 3 — Feature Registry v2 (Anti-Bloat Foundation)
Extend `core/settings.rs` so every feature has metadata for presets,
browser-origin packs, Feature Catalog badges, Command Bar discovery, and
strict off-means-dead gating:

```rust
// core/settings.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureClass {
    CoreInvariant,         // never toggleable (sandbox, certs, protect_activity)
    Optional,              // real off state (zero UI/init/timers/handlers)
    SecuritySensitiveOptIn // ALWAYS off in every preset; explicit confirm required
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostBadge {
    UiOnly,
    LocalOnly,
    UserEndpoint, // never runs without explicit user-configured endpoint + consent
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserOrigin {
    ArcZen,
    ChromeEdge,
    FirefoxFloorp,
    Vivaldi,
    BravePrivacy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeaturePreset {
    Calm,
    Balanced,
    Workspace,
    PrivacyFirst,
    Everything, // STILL keeps SecuritySensitiveOptIn + UserEndpoint OFF
}

pub struct FeatureDef {
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub summary: &'static str,
    pub class: FeatureClass,
    pub cost: CostBadge,
    pub implemented: bool, // FALSE features must NEVER be shown as working toggles
    pub origins: &'static [BrowserOrigin],
    pub presets: &'static [FeaturePreset],
}

pub fn apply_preset(settings: &mut Settings, preset: FeaturePreset, catalog: &[FeatureDef]) {
    for feat in catalog {
        if !feat.implemented || feat.class != FeatureClass::Optional {
            continue;
        }
        if feat.cost == CostBadge::UserEndpoint {
            // Never auto-enable features that contact external endpoints
            set_feature_enabled(settings, feat.id, false);
            continue;
        }
        let enable = feat.presets.contains(&preset);
        set_feature_enabled(settings, feat.id, enable);
    }
}

pub fn apply_origin_pack(settings: &mut Settings, origin: BrowserOrigin, catalog: &[FeatureDef]) {
    for feat in catalog {
        if !feat.implemented || feat.class != FeatureClass::Optional {
            continue;
        }
        if feat.cost == CostBadge::UserEndpoint {
            set_feature_enabled(settings, feat.id, false);
            continue;
        }
        set_feature_enabled(settings, feat.id, feat.origins.contains(&origin));
    }
}
```

Add deterministic unit tests proving:
- Every `FeatureClass::CoreInvariant` stays enabled under every preset/origin.
- Every `FeatureClass::SecuritySensitiveOptIn` and `CostBadge::UserEndpoint`
  stays **false** under every preset/origin (including `Everything`).
- Unimplemented features (`implemented: false`) are never activated or
  promised on Welcome cards.
- Every toggle change flows through the single settings writer and logs to the
  local change log.

### Phase 4 — Local-Only Installed Browser Detector (Zero Profile Reads)
Detect installed browsers by **path existence only** — never read bookmarks,
cookies, passwords, or history during welcome detection, and never touch the
network:

```rust
// platform/browser_detect.rs
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedBrowser {
    pub origin: BrowserOrigin,
    pub display_name: &'static str,
    pub exe_found: bool,
    pub profile_dir: Option<PathBuf>, // existence-checked ONLY; never read here
}

fn first_existing(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.exists()).cloned()
}

pub fn detect_installed_browsers(local_app_data: &Path, app_data: &Path, program_files: &Path) -> Vec<DetectedBrowser> {
    let specs: &[(&'static str, BrowserOrigin, PathBuf, PathBuf)] = &[
        (
            "Zen Browser",
            BrowserOrigin::ArcZen,
            program_files.join("Zen Browser/zen.exe"),
            app_data.join("zen"),
        ),
        (
            "Google Chrome",
            BrowserOrigin::ChromeEdge,
            program_files.join("Google/Chrome/Application/chrome.exe"),
            local_app_data.join("Google/Chrome/User Data"),
        ),
        (
            "Microsoft Edge",
            BrowserOrigin::ChromeEdge,
            program_files.join("Microsoft/Edge/Application/msedge.exe"),
            local_app_data.join("Microsoft/Edge/User Data"),
        ),
        (
            "Brave",
            BrowserOrigin::BravePrivacy,
            program_files.join("BraveSoftware/Brave-Browser/Application/brave.exe"),
            local_app_data.join("BraveSoftware/Brave-Browser/User Data"),
        ),
        (
            "Firefox",
            BrowserOrigin::FirefoxFloorp,
            program_files.join("Mozilla Firefox/firefox.exe"),
            app_data.join("Mozilla/Firefox"),
        ),
        (
            "Vivaldi",
            BrowserOrigin::Vivaldi,
            local_app_data.join("Vivaldi/Application/vivaldi.exe"),
            local_app_data.join("Vivaldi/User Data"),
        ),
    ];

    specs
        .iter()
        .filter_map(|(name, origin, exe, profile)| {
            let exe_found = exe.exists();
            let profile_dir = first_existing(std::slice::from_ref(profile));
            if exe_found || profile_dir.is_some() {
                Some(DetectedBrowser {
                    origin: *origin,
                    display_name: name,
                    exe_found,
                    profile_dir,
                })
            } else {
                None
            }
        })
        .collect()
}
```

### Phase 5 — GPUI Welcome Picker + Settings Feature Catalog + Command Bar Discovery
Build three calm GPUI surfaces (no nags, no banners, no telemetry):
1. **`shell/welcome.rs`:**
   - First-run only (`welcome_completed == false`). Re-runnable from Settings.
   - Left/top choice: **"Coming from a browser"** (chips from
     `detect_installed_browsers` + manual fallback list). Selecting Chrome/Edge
     enables the optional **Horizontal Tab Bar** layout by default so muscle
     memory isn't shocked.
   - Right/alt choice: **"Pick a preset"** (`Calm`, `Balanced`, `Workspace`,
     `Privacy-First`, `Everything`).
   - Show an expandable summary of exactly which *implemented* features will
     turn ON. Closing/Esc writes **nothing** except skipping safely to defaults.
   - Offer a **separate** button for read-only Import Preview (never automatic).
2. **Settings → Feature Catalog:** searchable grid/list grouped by category,
   with `On/Off` switch, `CostBadge` label, honest `Not implemented` /
   `Blocked` badge for unavailable items (MV3, WebAuthn, Widevine), and
   `Switch Preset / Re-run Welcome`.
3. **Command Bar discovery:** when a user searches a keyword matching a
   disabled feature (`"reader"`, `"glance"`, `"split"`, `"letterbox"`,
   `"horizontal"`), include an action row: `Enable <feature.title>`.

### Phase 6 — High-Impact Community Features (Pure, Tested Core First)
Implement core logic + unit tests before wiring GPUI controls:

#### A. Tracking-Parameter Stripper (`core/links.rs`)
```rust
const TRACKING_PARAMS: &[&str] = &[
    "fbclid", "gclid", "gclsrc", "dclid", "msclkid", "twclid", "yclid",
    "mc_cid", "mc_eid", "pk_campaign", "pk_kwd", "igsh", "si",
];

pub fn is_tracking_param(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k.starts_with("utm_") || k.starts_with("mtm_") || TRACKING_PARAMS.contains(&k.as_str())
}

pub fn strip_tracking_params(raw: &str, host_exempt: bool) -> String {
    if host_exempt {
        return raw.to_string();
    }
    let (base, fragment) = match raw.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (raw, None),
    };
    let Some((path, query)) = base.split_once('?') else {
        return raw.to_string();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let key = pair.split_once('=').map_or(*pair, |(k, _)| k);
            !key.is_empty() && !is_tracking_param(key)
        })
        .collect();
    let mut out = String::with_capacity(raw.len());
    out.push_str(path);
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    out
}
```
*Rule:* Add unit tests for `a&b=c#d`, UTF-8 (`Straße`), mixed-case `UTM_SOURCE`,
fragment preservation, and host exemption. Wire to copy-clean-link and main-frame
navigation (respecting per-site Shields overrides).

#### B. Granular Per-Site Shields Override (`core/shields.rs`)
```rust
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SiteShieldsOverride {
    pub allow_ads_trackers: bool,
    pub allow_third_party_cookies: bool,
    pub allow_cosmetic_filters: bool,
    pub allow_full_referrer: bool,
    pub allow_webrtc: bool,
    pub disable_param_stripping: bool,
}

impl SiteShieldsOverride {
    pub fn is_default(&self) -> bool {
        !self.allow_ads_trackers
            && !self.allow_third_party_cookies
            && !self.allow_cosmetic_filters
            && !self.allow_full_referrer
            && !self.allow_webrtc
            && !self.disable_param_stripping
    }
}
```
*UX rule:* One click from the toolbar shield icon toggles a single layer for
the active origin (solves the broken-site loop without dropping all shields).
**Never** persist overrides for private tabs (F21 writer audit!).

#### C. Letterboxing Viewport Helper (`engine/geometry.rs`)
```rust
/// Tor/Mullvad-style opt-in viewport snapping into uniform buckets.
/// Returns (offset_x, offset_y, inner_w, inner_h) in physical pixels.
pub fn letterbox_rect(avail_w: u32, avail_h: u32, step_w: u32, step_h: u32) -> (u32, u32, u32, u32) {
    let step_w = step_w.max(1);
    let step_h = step_h.max(1);
    let inner_w = if avail_w >= step_w { (avail_w / step_w) * step_w } else { avail_w };
    let inner_h = if avail_h >= step_h { (avail_h / step_h) * step_h } else { avail_h };
    let ox = (avail_w.saturating_sub(inner_w)) / 2;
    let oy = (avail_h.saturating_sub(inner_h)) / 2;
    (ox, oy, inner_w, inner_h)
}
```
Keep OFF by default; enable in `PrivacyFirst` preset only.

#### D. Low-RAM & Fast-Startup CEF Switches (`engine/cef/init.rs`)
Keep only safe, verified flags ON by default (do **not** disable PDF viewer):
- `--disable-extensions`
- `--disable-background-networking`
- `--no-pings`
- `--disable-sync`
- Leave background timer throttling ON (never pass disable flags).
- Gate `--renderer-process-limit`, `--enable-low-end-device-mode`, and V8
  `--max_old_space_size` behind explicit benchmark experiments (`BENCHMARKS.md`),
  never claim unmeasured savings.

#### E. Lazy Per-Space Contexts + Zero-Reload Tab Move
- Only create a non-legacy Space's CEF request context when a tab in that Space
  actually loads (never pre-allocate all Spaces at startup).
- Keep `last_session_url` matched on tab reorder/move so moving a tab between
  sections/folders/Spaces **never** triggers a reload.
- Allow Auto-Archive window setting: `Off | 12h | 24h | 7d | 30d`.

### Phase 7 — GPUI Sandbox Bundling, §9.4 Parity & egui Retirement
1. Add `RunWinMain` / `bundle-sandbox.ps1` parity for `prototype/tessera-gpui/`
   and verify one live sandbox-ON launch.
2. Port remaining §9.4 surfaces (Settings, Downloads, Bookmarks, History, New
   Tab, Dialogs, Split, Find, Zoom, A11y).
3. Remove `app.rs`, `gl_context.rs`, `theme.rs`, and `ui/` from
   `tessera-browser` (or split `core`/`engine`/`platform` into shared crates)
   and drop `winit`/`glutin`/`glow`/`egui`.

### Phase 8 — Diagnostics & Patch-Cadence Honesty (`tessera://engine`)
Display:
- CEF / Chromium version + **build date / days since pinned release**
- Sandbox ON/OFF, GPU mode, active preset & enabled feature count
- Closed network endpoints list (`NETWORK_ENDPOINTS`)
- Honest note: `Safe Browsing: None (G5)`, `Crash dumps: Local only (S8)`,
  `Tor onion routing: Not included`

## Mandatory Verification Gate (After Every Code Change)
Run in MSVC Developer PowerShell with proxy vars cleared:
```powershell
cd prototype\tessera-gpui
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo build --offline --release

cd ..\tessera-browser
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo build --offline --release
```
For engine/UI changes, also perform an isolated live check (`$env:LOCALAPPDATA=<temp>`)
and never disturb the user's running profile. Report exact test counts and any
unverified human/hardware gates (`IME`, `150% DPI`, `Hello`, `Narrator/NVDA`,
`devtools_resources.pak`). Never fabricate results.
