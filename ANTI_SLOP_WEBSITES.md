# Anti-Slop Websites & Repos

Bookmarks saved from **@rammcodes' X feed** (CSV export `XPorter_posts_rammcodes_exported_2026-12-17-at-00-38-36.csv`, posts from Feb–Dec 2026) for avoiding generic "vibe-coded" / AI-looking UI, copy and code.

> All links below were checked with an HTTP request on **2026-12-17**; every one returned `200` unless noted.
> **Nothing in this file was installed.** These are saved links only. (The Rust skills that *were* installed are listed in `RUST_AGENT_RESOURCES.md`.)

---

## 1. Anti-slop design skills (the headline picks)

| Name | Website | Source repo | What it does | Install / use |
|---|---|---|---|---|
| **Taste Skill** (v2.5, `design-taste-frontend`) | <https://tasteskill.dev> | [`Leonxlnx/taste-skill`](https://github.com/Leonxlnx/taste-skill) — MIT, ~130k★ | Gives coding agents an art direction (from 247 curated sites), real licensed photos, palettes/type, and a real-browser check — instead of the default generic page. Works with Claude Code, Codex, Cursor, OpenCode, Gemini CLI, Antigravity. | `npx skills add Leonxlnx/taste-skill` (needs Node 22+ and Chrome/Edge/Chromium) |
| **Hallmark** (v2.0) | <https://usehallmark.com> | [`Nutlope/hallmark`](https://github.com/Nutlope/hallmark) — MIT, ~70.8k★ (by Together AI) | Design skill for Claude Code, Codex, Cursor and OpenCode. Deals one of 50 themes, uses real licensed photos and your real product shots, builds the page around the visitor's goal, then lints it in a real browser (`sloplint`) with a fresh-context review. Also audits/redesigns existing pages and extracts a style from a URL/screenshot. | `npx skills add nutlope/hallmark -g` |
| **Unslop** | <https://github.com/heydamir/unslop> | [`heydamir/unslop`](https://github.com/heydamir/unslop) — CC BY 4.0, ~30.9k★ (Damir Sokolovsky) | Turns vibecoded, AI-looking UI (purple gradients, glows, emoji labels, shouty copy, uneven spacing) into a designed interface: audit → 5-line direction → 9 fix passes (spacing, color, icons, copy, type, layout, details, visuals, motion). Works on React, Vue, Svelte, Tailwind, plain HTML/CSS, even a live URL. | Claude Code: `claude plugin install unslop --marketplace heydamir/unslop` → `/unslop ...`; skill folder: `skills/unslop` |
| **Unslop Anything** | <https://github.com/erkamyaman/unslop-anything> | [`erkamyaman/unslop-anything`](https://github.com/erkamyaman/unslop-anything) — MIT, ~4.1k★ (same creator as Rust Anything) | Detector + skill that finds what makes an app look AI-generated (built from 5M+ app reviews) and fixes it; web apps, mobile apps and websites. Works in Claude Code, Codex, Cursor, **OpenCode**, Gemini CLI, Copilot. | `npx unslop-anything` (interactive), `npx unslop-anything --project` (project-local), or `npx skills add erkamyaman/unslop-anything` (Node 18+) |
| **anti-slop** (`antislop`) | <https://antislop.ai.id> | [`miqdadbadjuber/anti-slop`](https://github.com/miqdadbadjuber/anti-slop) — MIT, ~11.5k★ | Rulebook for AI coding agents: 40 rules in three tiers, a Liveliness Toolkit, a mandatory PASS/FAIL report and 7 skills. A filter, not a style guide — stops generic UI, text and AI-shaped code; pairs with a `DESIGN.md` for direction. | `npx antislop-ai` (Node 20.12+) |
| **Impeccable** | <https://impeccable.style> | [`pbakaus/impeccable`](https://github.com/pbakaus/impeccable) — Apache-2.0, ~127k★ | Design skill with commands like `/impeccable critique`, `audit`, `polish` and a deterministic 63-rule slop detector (no API key). Works with Claude Code, Codex, Cursor, **OpenCode** and many more. | `npx impeccable install`, then `/impeccable init` in your agent |
| **Agentic UI Skills** (`jakubkrehel/skills`) | <https://interfaces.dev> | [`jakubkrehel/skills`](https://github.com/jakubkrehel/skills) — MIT, ~14.2k★ | Collection of UI skills: `better-interface` (ranked review across accessibility, layout, writing, typography, color, polish, motion), `better-ui`, `better-motion` and more. From Jakub Krehel's writing at jakub.kr and his Interfaces magazine. | Listed on skills.sh (`jakubkrehel/skills`); skills live under `skills/<name>/SKILL.md` |
| **100x Engineer** | <https://github.com/DeadInternetStudios/100x-engineer-skill> | [`DeadInternetStudios/100x-engineer-skill`](https://github.com/DeadInternetStudios/100x-engineer-skill) — MIT, ~7.5k★ | Engineering-workflow skill set (by an ex-Cursor engineer): splits work into small blocks, verifies each, gets a second AI model to review, tests UI and returns a report with screenshots. Supports Claude Code, Cursor, Codex, Pi and **OpenCode**. | Needs Node 22+ and the `100x` CLI (pinned release from `docs/install.md`, then `100x install`); skills alone via `npx skills add DeadInternetStudios/100x-engineer-skill --skill '*'` |
| **Senior Frontend** | <https://aitmpl.com/component/skills/development/senior-frontend> | [`davila7/claude-code-templates`](https://github.com/davila7/claude-code-templates/tree/main/cli-tool/components/skills/development/senior-frontend) — MIT | Makes the agent read the existing codebase first, handle loading/empty/error/long-content states, design mobile-first at 375px with accessible semantic HTML, then open the page in a real browser (Playwright checker) before saying "done". | `npx claude-code-templates@latest --skill development/senior-frontend` (writes 6 files to `.claude/skills/senior-frontend/`) |

**Desktop app bonus:** Taste Skill also has **TasteCode** — <https://tastecode.dev> (free, open source desktop workspace with a built-in design agent; source `Leonxlnx/tastecode`).

---

## 2. DESIGN.md libraries & extractors (stop the agent guessing a design system)

| Name | Website | Source repo | What it does | How to use |
|---|---|---|---|---|
| **GradientDeck UI** | <https://ui.gradientdeck.com> | — | 1,270+ `DESIGN.md` files measured from real websites (colors with roles, fonts/sizes/tracking, spacing, radius, shadows, components, do's/don'ts). Free, no signup. | Pick a site; `curl -o DESIGN.md https://ui.gradientdeck.com/styles/<site>/design.md` |
| **getdesign.md** | <https://getdesign.md> | [`VoltAgent/awesome-design-md`](https://github.com/VoltAgent/awesome-design-md) — MIT, ~141k★ | Browse/copy/install `DESIGN.md` files describing design systems of top brands for Google Stitch, Claude, Cursor and other AI coding tools. | Pick a style → copy or install its `DESIGN.md` |
| **designmd.directory** | <https://designmd.directory> | — | Collection of different UI styles and design systems you can install as `DESIGN.md` in one command. | Browse → install `DESIGN.md` |
| **designmd.me** | <https://designmd.me> | — | Paste a URL → generate a `DESIGN.md` capturing colors, typography, spacing, layout and visual patterns. | Paste URL, download the file |
| **Dembrandt** | <https://www.dembrandt.com> | [`dembrandt/dembrandt`](https://github.com/dembrandt/dembrandt) — MIT, ~4.3k★ | Open-source CLI/npm package that extracts a live site's rendered design system: colors, typography, spacing, borders, shadows, components, breakpoints, motion tokens, and generates `DESIGN.md`. | `npm i -g dembrandt` (Node 20+) → `dembrandt <url>` |
| **TypeUI DESIGN.md + Chrome extractor** | <https://typeui.sh/design-md> *(returned 429 rate-limit on check; linked from the extension README)* | [`bergside/design-md-chrome`](https://github.com/bergside/design-md-chrome) — MIT | Chrome extension that extracts a website's colors, typography, spacing and layout into a `DESIGN.md` or `SKILL.md` file for Claude Code, Codex, Cursor, Google Stitch, etc. | Load the extension from the repo; open it on any site |
| **Astryx (Meta)** | <https://astryx.atmeta.com> | [`meta/astryx`](https://github.com/meta/astryx) — MIT, ~36.5k★ | Meta's open-source, agent-ready React 19 + StyleX design system (8 years internal, 13,000+ apps): 150–190+ accessible components, 7 themes, ready-made templates, CLI + MCP. | `npm install @astryxdesign/core @astryxdesign/theme-neutral` + `@astryxdesign/cli`; docs at astryx.atmeta.com |

---

## 3. UI prompt libraries & inspiration

| Name | Website | What it is | How to use |
|---|---|---|---|
| **sceneai.art** | <https://sceneai.art> | Free UI prompt collection covering hero sections, pricing pages, auth screens, bento grids, dashboards and more. | Copy a prompt → give it to your AI coding agent |

*(Other UI-inspiration posts in the feed — UI blocks galleries, 3D/Three.js component collections, glass-effect generators, etc. — are not listed here because they are not anti-slop resources and have no stable named URL in the export.)*

---

## Quick cheat sheet

| Goal | Use |
|---|---|
| Stop new pages from looking generic | **Taste Skill**, **Hallmark**, **Unslop Anything** |
| Fix an app/site that already looks AI-generated | **Unslop Anything** (OpenCode-friendly), **Unslop**, **Impeccable**, **anti-slop** |
| Give the agent a concrete, human-designed look | **GradientDeck UI**, **getdesign.md**, **Dembrandt**, **designmd.directory** |
| A trustworthy component/design system with agent tooling | **Astryx** |
| Better UI copy, polish, motion, a11y skills | **jakubkrehel/skills** (interfaces.dev) |
| Engineering discipline (tests, review, verification), not just looks | **100x Engineer**, **Senior Frontend** |
| Copy-paste prompts for specific page sections | **sceneai.art** |

---

## How @rammcodes surfaced these (dates in the 2026 CSV export)

- **Taste Skill** — Jun 20, Aug 2, Sep 19, Oct 27
- **Hallmark** — Jul 19, Aug 23, Oct 22 (v2.0)
- **Unslop** — Nov 4
- **Unslop Anything** — Nov 30
- **anti-slop** — Sep 29
- **Impeccable** — Apr 21
- **jakubkrehel/skills** (Agentic UI skills) — Jul 3, Jul 29
- **100x Engineer** — Nov 27
- **Senior Frontend** — Nov 11
- **GradientDeck UI** (1,270+ `DESIGN.md` files) — Nov 4
- **getdesign.md** — Apr 11
- **designmd.directory** — Apr 29, Aug 19
- **designmd.me** — May 4
- **Dembrandt** — Feb 20, Feb 26, Jul 28
- **TypeUI / design-md Chrome extension** — Apr 19, Jul 26
- **Astryx** — Jul 1, Aug 21, Nov 12, Nov 20
- **sceneai.art** (UI prompts) — Aug 17, Aug 28, Sep 21, Oct 23
