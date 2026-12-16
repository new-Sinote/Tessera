# Rust Agent Resources — installed 2026-12-17

Everything below is installed **project-locally** under `C:\New folder\.opencode\`; nothing was installed globally:

- **49 skills from 7 repos** — `.opencode\skills\<skill-name>\SKILL.md`
- **6 MCP servers configured and connected** — including Actionbook, with its Chrome extension online
- **4 CLI/runtime tools** — 3 standalone Windows `.exe` files in `.opencode\bin\` + project-local npm install of `fast-anything` in `.opencode\mcp\fast-anything\`
- **rust-skills instruction file** — `.opencode\instructions\rust-skills.md`, wired via `instructions` in `.opencode\opencode.json`

Global `C:\Users\Me\.config\opencode\opencode.json` is untouched (only `$schema`, 55 bytes), and no global `skills/`, `plugins/`, `agents/`, `commands/` or `instructions/` directories exist.

The project config before MCP edits is backed up at `%LOCALAPPDATA%\Temp\opencode\project-config-backup\opencode.json.before-mcp`.

---

## 1. Skills installed (49)

Every `SKILL.md` frontmatter was parsed and validated: 49/49 valid (`name` = folder name, lowercase-hyphen, description ≤ 1024 chars). Source clones were shallow (`--depth 1`) and kept outside the project in `%LOCALAPPDATA%\Temp\opencode\rust-skills-stage\` (only skill folders were copied; no `.git` dirs).

### Rust Skills — the Dec 14 "32 specialized Rust skills" pack
- **Repo:** <https://github.com/actionbook/rust-skills> · commit `5c40d3ad7851` (2026-08-23) · MIT · ~1.9k★
- **Installed (38 skills):**
  - Core: `rust-router`, `rust-learner`, `rust-daily`, `rust-skill-creator`, `meta-cognition-parallel`, `coding-guidelines`
  - Meta-cognition: `m01-ownership`, `m02-resource`, `m03-mutability`, `m04-zero-cost`, `m05-type-driven`, `m06-error-handling`, `m07-concurrency`, `m09-domain`, `m10-performance`, `m11-ecosystem`, `m12-lifecycle`, `m13-domain-error`, `m14-mental-model`, `m15-anti-pattern`
  - Domain: `domain-cli`, `domain-web`, `domain-cloud-native`, `domain-embedded`, `domain-fintech`, `domain-iot`, `domain-ml`
  - LSP/code tools: `rust-call-graph`, `rust-code-navigator`, `rust-deps-visualizer`, `rust-refactor-helper`, `rust-symbol-analyzer`, `rust-trait-explorer`
  - Safety: `unsafe-checker`
  - Internal support: `core-actionbook`, `core-agent-browser`, `core-dynamic-skills`, `core-fix-skill-docs`
- **OpenCode integration:** its official OpenCode guide (`.opencode/instructions/rust-skills.md`) is active via `instructions`. Without Claude Code hooks, routing is description/trigger-based, not forcibly injected on every prompt; `core-*` helpers stay hidden.
- **Tool caveats:** `core-actionbook` and `rust-learner`/`rust-daily` reference legacy Actionbook MCP tool names (`search_actions`, `get_action_by_id`, …); the current remote Actionbook server exposes one `actionbook` tool instead (see §2). `core-dynamic-skills` references Claude paths (`~/.claude/skills/`).

### BeautifulRust — best-practices skills
- **Repo:** <https://github.com/morganlinton/BeautifulRust> · commit `355776404b0a` (2026-12-10) · MIT · site <https://beautifulrust.dev>
- **Installed (3):** `rust-best-practices`, `rust-review`, `rust-port` (pure markdown; eval fixtures/graders copied as-is).
- **Tooling:** remote MCP `beautiful-rust` connected (3 tools).

### Google `migrate-to-rust`
- **Repo:** <https://github.com/google/skills> → `skills/developers/migrate-to-rust` · commit `f84b864e7f34` (2026-12-16) · Apache-2.0
- **Installed (1):** `migrate-to-rust` with `references/` and bundled Python telemetry script. No MCP/plugin upstream.

### ohmyrust — Rust agent toolkit
- **Repo:** <https://github.com/agnogad/ohmyrust> · commit `4b47119dc23e` (2026-12-14) · MIT
- **Installed (1):** `ohmyrust` skill.
- **Tooling:** `ohmyrust.exe` v0.5.0 installed project-locally and registered as MCP server `ohmyrust` (connected).

### Rust Anything — migration toolkit
- **Repo:** <https://github.com/erkamyaman/rust-anything> · commit `635fbf2d05b0` (2026-12-16) · MIT · site <https://rustanything.ai>
- **Installed (1):** `rust-anything` skill (with `new-app.md`, `whole-app.md`, `languages/`).
- **Tooling:** `rust-anything.exe` v6.1.0 installed project-locally and registered as MCP server `rust-anything` (connected).

### Fast Anything — profiling/optimization toolkit
- **Repo:** <https://github.com/EL4CTEO/fast-anything> · commit `77167b987b3c` (2026-12-13) · MIT OR Apache-2.0 · site <https://fastanything.com>
- **Installed (4):** `fast-anything`, `fast-optimize`, `fast-port`, `fast-verify`.
- **Tooling:** `@el4cteo/fast-anything@3.0.0` (with `@el4cteo/fast-anything-win32-x64@3.0.0`) installed project-locally via npm into `.opencode\mcp\fast-anything\` and registered as MCP server `fast-anything` (connected).

### Safe Anything — security scanner
- **Repo:** <https://github.com/erkamyaman/safe-anything> · commit `325cddc75e86` (2026-12-16) · MIT
- **Installed (1):** `safe-anything` skill.
- **Tooling:** `safe-anything.exe` v1.2.1 installed project-locally and registered as MCP server `safe-anything` (connected).

---

## 2. MCP servers & OpenCode config

`C:\New folder\.opencode\opencode.json` now contains:

- `instructions`: `[".opencode/instructions/rust-skills.md"]`
- `mcp.servers`: the six servers below (absolute project-local paths for local servers; URLs for remote servers)
- `policies`: the original wildcard denies remain first, followed by narrow allows for the six configured MCP server names, and the final `plugin.use` wildcard deny is unchanged (policies are last-match-wins; no plugins are installed or allowed).

### Current status

| Server | Type / target | Server version / protocol | Tools | Status |
|---|---|---|---|---|
| `actionbook` | remote `https://edge.actionbook.app/mcp` | current remote server (OAuth connected) | 1 | **connected** (Chrome extension session online) |
| `beautiful-rust` | remote `https://mcp.beautifulrust.dev/mcp` | `beautiful-rust 0.1.0` / `2025-06-18` | 3 | connected |
| `ohmyrust` | `.opencode\bin\ohmyrust.exe mcp` | `ohmyrust 0.5.0` / `2024-11-05` | 15 | connected |
| `rust-anything` | `.opencode\bin\rust-anything.exe mcp` | `rust-anything 6.1.0` / `2025-06-18` | 38 (+ prompts/resources/extensions) | connected |
| `fast-anything` | `node.exe .opencode\mcp\fast-anything\node_modules\@el4cteo\fast-anything\dist\cli.js mcp` | `fast-anything 3.0.0` / `2025-06-18` | 15 | connected |
| `safe-anything` | `.opencode\bin\safe-anything.exe mcp` | `safe-anything 1.2.1` / `2025-06-18` | 2 | connected |

`fast-anything` uses `C:\Program Files\nodejs\node.exe` (Node 22.23.5 on this machine). The package declares `engines.node >= 24.14.0`; it is working here under Node 22 in initialize/tools/list/`fast_doctor`, but that is outside its declared engine range.

### Tool inventory (from live MCP `tools/list` probes)

- **beautiful-rust (3):** `search_guidance`, `explain_lint`, `get_crate_versions`
- **ohmyrust (15):** `ohmyrust_doctor`, `ohmyrust_init`, `ohmyrust_audit`, `ohmyrust_investigate`, `ohmyrust_prescribe`, `ohmyrust_improve`, `ohmyrust_waive`, `ohmyrust_fix`, `ohmyrust_gate`, `ohmyrust_deps`, `ohmyrust_timings`, `ohmyrust_port`, `ohmyrust_clean`, `ohmyrust_new`, `ohmyrust_inspect`
- **rust-anything (38):** `analyze`, `bridge`, `refresh`, `record`, `explore`, `build`, `diff`, `profile`, `go`, `enable`, `disable`, `report`, `bench`, `fuzz`, `shadow`, `map`, `log`, `coverage`, `confidence`, `next`, `mutate`, `cases`, `rules`, `package`, `gate`, `selftest`, `app_record`, `app_replay`, `app_front_door`, `app_wire`, `result`, `obligations`, `obligations_check`, `obligations_fallbacks`, `app_lift`, `app_drift`, `new`, `spec_check` (plus MCP prompts `port_unit`, `port_whole_app` and skill resource `skill://rust-anything/SKILL.md`)
- **fast-anything (15):** `fast_doctor`, `fast_languages`, `fast_inspect`, `fast_history`, `fast_scan`, `fast_context`, `fast_plan`, `fast_prepare`, `fast_verify`, `fast_go`, `fast_status`, `fast_diff`, `fast_report`, `fast_apply`, `fast_undo`
- **safe-anything (2):** `scan`, `list_rules`
- **actionbook (1):** `actionbook` (current server tool; legacy local package tools `search_actions`, `get_action_by_area_id`, `get_action_by_id`, `list_sources`, `search_sources` do not apply)

### Actionbook sign-in — completed

Actionbook's official current MCP endpoint is remote-only (`https://edge.actionbook.app/mcp`). OAuth sign-in was completed on 2026-12-17; OAuth uses Clerk (`https://clerk.actionbook.app`), scopes `profile email offline_access`. The first desktop attempt was cancelled before the browser returned to its callback port, so that old callback URL was unusable; a fresh `opencode-cli.exe mcp auth actionbook` flow completed successfully after the browser redirect.

Chrome extension is installed and linked: `actionbook browser list-sessions` reports **1 session online** (`s1`, Chrome 159 / Windows 10, extension `1.4.36`, 9 tabs). If the token ever expires, re-run `/mcps` in OpenCode or `opencode mcp auth actionbook`, and keep the attempt open until the browser lands on the local callback page.

---

## 3. Downloads, CLIs and checksums

Release assets were fetched to `%LOCALAPPDATA%\Temp\opencode\mcp-downloads\`, verified against the upstream-published SHA-256 checksums before extraction, and installed under `C:\New folder\.opencode\`.

| Tool | Downloaded upstream asset | Size | Downloaded file SHA-256 | Installed binary SHA-256 |
|---|---|---|---:|---|---|
| ohmyrust 0.5.0 | `ohmyrust-x86_64-pc-windows-msvc.exe` | 1,472,512 B | `8e04f9f90e1dd5869037ad2278786e1d9fc4cd2842a6cb9def37127de0f27ac7` | same (`.opencode\bin\ohmyrust.exe`) |
| rust-anything 6.1.0 | `rust-anything-v6.1.0-x86_64-pc-windows-msvc.zip` | 11,868,393 B | `853d7f429adadeb2c99f6bd46a2e439c069f9f7f7ae97125f79bd1843be9c9d9` | `cb3b4d7dedb53607e9047a59544a351bc62aa92b2838570ffaba36aa0e286b29` (`.opencode\bin\rust-anything.exe`, 51,362,816 B) |
| safe-anything 1.2.1 | `safe-anything-v1.2.1-x86_64-pc-windows-msvc.zip` | 2,356,488 B | `1c3b70f17e58f3a0dcc472957c892a8e138651010abd924f499092cb3118d7c4` | `8279bbbf67fc2d47e24c7eb6bf0787ee00edfc70dc17d6cbd00ea73da055afb1` (`.opencode\bin\safe-anything.exe`, 5,652,992 B) |
| fast-anything 3.0.0 | `fast-anything-x86_64-pc-windows-msvc.zip` | 4,939,993 B | `29b04bf96205983c23ec61e8fe46998dfb85c0c48093676b6412caab5843e623` | members: `fa-worker.exe` `9c158ad7d68e388dc9674c6e25d7df09675c7ed5d5c4f4d3e11316606d8a3d8d` (11,878,400 B), `fa-profiler.exe` `ce958e9d7e7548ae3cd63d27e374d59708436fb273db522d698a81a88fead5c4` (6,676,992 B) |

**fast-anything runtime actually installed:** npm package `@el4cteo/fast-anything@3.0.0` + platform package `@el4cteo/fast-anything-win32-x64@3.0.0`, installed without `-g` into `C:\New folder\.opencode\mcp\fast-anything\` (`package.json` + `package-lock.json` created there; 126 packages, 4,335 files, 40.87 MiB; lockfile pins npm registry tarballs/integrity hashes). The release zip's `fa-worker.exe`/`fa-profiler.exe` were byte-identical to the copies already inside the npm platform package, so the duplicate copies placed in `.opencode\bin\` during evaluation were removed. The cached archive and `fast-anything-npm.tgz` remain in the temp downloads folder.

**Current footprint:** `.opencode\` = 4,629 files / 97.65 MiB total — `.opencode\bin\` 3 files / 55.78 MiB, `.opencode\mcp\fast-anything\` 4,335 files / 40.87 MiB, `.opencode\skills\` 289 files / 1.00 MiB, plus `opencode.json` and one instruction file.

### Removed during cleanup

- Legacy local npm package `@actionbookdev/mcp@0.2.0` (98 packages, 15.66 MiB) was installed during evaluation into `.opencode\mcp\actionbook`, then **removed**. Its `search_actions` call failed because its upstream backend `https://api.actionbook.dev` returns an HTML 404; the package is deprecated and is not configured. Only the official remote `actionbook` endpoint remains.
- Duplicate `fa-worker.exe` / `fa-profiler.exe` copies in `.opencode\bin\` were removed (the npm platform package retains its own copies).
- No global installs were made (no `npm -g`, `cargo install`, `ohmyrust install`, `rust-anything setup`, etc.).

### Plugins, commands, agents, hooks — not installed (upstream incompatibility)

- **No OpenCode-native plugin exists** in any of the seven upstream repos (their `.claude-plugin/` and `.codex-plugin/` manifests are Claude Code / Codex manifests, not OpenCode plugins), and the targeted npm/GitHub searches found none. So no `plugins` entries were added and `opencode-cli plugin list` reports `No plugins found`; the `plugin.use` wildcard deny remains.
- **rust-skills Claude components were evaluated but not copied:** `hooks/hooks.json` + `.claude/hooks/rust-skill-eval-hook.sh` are Claude Code `UserPromptSubmit` shell hooks using `${CLAUDE_PLUGIN_ROOT}`; the 21 `commands/*.md` use Claude-specific frontmatter (`argument-hint`, `arguments`) and some rely on hook/agent/browser machinery; the 12 `agents/*.md` use Claude agent conventions. They are not OpenCode native and remain in the temp stage clone. Only the upstream-supported `.opencode/instructions/rust-skills.md` OpenCode integration was activated.

---

## 4. Verification snapshot (2026-12-17)

From `C:\New folder`, using the installed desktop OpenCode 2.5.1 CLI at `C:\Users\Me\AppData\Roaming\ai.opencode.desktop\cli\2.5.1-x64\opencode-cli.exe`:

```text
$ opencode-cli.exe mcp list
✓ actionbook      connected
✓ beautiful-rust  connected
✓ fast-anything   connected
✓ ohmyrust        connected
✓ rust-anything   connected
✓ safe-anything   connected

$ opencode-cli.exe plugin list
No plugins found
```

Live MCP probes: all six servers completed initialize + `tools/list`; successful tool calls were made for `ohmyrust_doctor` (rc ok), `fast_doctor` (rc ok), `safe-anything` `list_rules` (rc ok), `rust-anything` `rules` (rc ok; `rules` requires `{"root":"C:\\New folder"}`), remote `beautiful-rust` `search_guidance` (returned real guidance), and Actionbook's `actionbook` tool (`--help`, `browser --help`, `browser list-sessions` → 1 Chrome extension session online). `.opencode/opencode.json` parses as UTF-8 JSON (BOM stripped) and all referenced paths exist.

---

## 5. Status at a glance

| Repo | Skills | Commit | License | MCP / CLI status |
|---|---|---|---|---|
| `actionbook/rust-skills` | 38 | `5c40d3ad7851` | MIT | Instructions active; remote Actionbook MCP connected + Chrome extension online (1 tool) |
| `morganlinton/BeautifulRust` | 3 | `355776404b0a` | MIT | Remote `beautiful-rust` MCP connected (3 tools) |
| `google/skills` (`migrate-to-rust`) | 1 | `f84b864e7f34` | Apache-2.0 | Pure skill + Python script (no MCP) |
| `agnogad/ohmyrust` | 1 | `4b47119dc23e` | MIT | Local `ohmyrust` v0.5.0 MCP connected (15 tools) |
| `erkamyaman/rust-anything` | 1 | `635fbf2d05b0` | MIT | Local `rust-anything` v6.1.0 MCP connected (38 tools) |
| `EL4CTEO/fast-anything` | 4 | `77167b987b3c` | MIT OR Apache-2.0 | Local npm `fast-anything` v3.0.0 MCP connected (15 tools; Node engine caveat) |
| `erkamyaman/safe-anything` | 1 | `325cddc75e86` | MIT | Local `safe-anything` v1.2.1 MCP connected (2 tools) |
| **Total** | **49** | | | **6 MCP servers connected; 0 awaiting sign-in; 0 plugins** |

---

## 6. Other Rust picks from the same feed (not agent skills)

- **Build your own Paint** — Rust drawing-app tutorial (~800 lines, `minifb`): <https://github.com/theZackD/build-your-own-paint>. Not installed.
- **Anthropic official Rust SDK** (public beta, Dec 16): <https://claude.com/changelog/rust-sdk-for-claude-api>, docs <https://platform.claude.com/docs/en/cli-sdks-libraries/sdks/rust>, crate <https://crates.io/crates/anthropic>. Library only; not installed.

---

## 7. Refreshing later

Source clones and verified downloads remain outside the project in `%LOCALAPPDATA%\Temp\opencode\` (`rust-skills-stage\` and `mcp-downloads\`). To update: re-clone the repo, verify new release checksums, replace matching skill folders in `.opencode\skills\` and binaries/package in `.opencode\bin\` or `.opencode\mcp\fast-anything\`, then re-run `opencode-cli mcp list` and the probes.
