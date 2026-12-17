# Dia Browser Research

> Research for the Rust + Servo desktop browser knowledge base. Accessed 2026-12-17.
> Labels: **Confirmed** = primary source; **Vendor claim** = maker's own statement; **Independent** = third party; **Recommendation** = our judgement; **Unknown** = not established from reviewed sources.

## Snapshot

| Field | Value |
|---|---|
| What | AI-centred "work" browser by The Browser Company of New York; successor to Arc |
| Engine | Chromium (Confirmed by vendor security page) |
| Languages | Not stated in reviewed sources (**Unknown**); engine internals are C++/Rust/JS as upstream Chromium |
| License | Freeware, proprietary (no official source repository found) |
| Platforms | macOS and Windows; "Dia for Work" variant with SSO/admin tools (Vendor claim) |
| Current version | **1.62.0** (macOS) and Windows build dated 2026-12-16 (Confirmed, official changelog) |

## What it is

Dia is The Browser Company's successor to Arc, positioned as "the browser for better days at work" (Vendor claim, diabrowser.com). It carries over Arc's sidebar/spaces design as **Profiles**, adds a context-aware assistant, Splits that mix web pages with chat and notes, link-routing rules, and agentic features (Autopilot, scheduled routines) (Vendor claim, site and Dia Lately issue 46, 2026-12-15). It is a free download; the privacy policy references a paid "Dia Pro" tier (Confirmed, privacy policy). On 2025-09-04 Atlassian announced an agreement to acquire The Browser Company, naming Dia and Arc as its products (Confirmed, Atlassian blog). Arc's farewell page states the Arc team now builds Dia and directs Arc users to migrate (Confirmed, arc.net).

## Architecture and implementation languages

- **Engine**: Dia's security page states it is "built on Chromium—the same open-source engine behind Chrome and Edge" and inherits upstream security patches on an aggressive cadence (Confirmed, diabrowser.com/security).
- **Chromium integrations disabled** (Confirmed, security page): Google Accounts (GAIA), Chrome profile sync of cookies/passwords/bookmarks, Google metrics (UMA), profile-reset settings upload, Reporting Observers/Reporting API, network logging to file.
- **Native shell language**: not disclosed in reviewed sources (**Unknown**). Arc was written in Swift, and it is plausible Dia shares that stack, but this is unverified.
- **AI backend**: Dia Assistant queries and Sync content are processed on the company's servers (Confirmed, privacy policy effective 2026-04-09: content data includes pages visited and assistant queries; with Sync enabled, User Content is sent off-device to their servers). Which models or providers are used is **Unknown** in reviewed sources.
- **Source access**: no public repository located; treat internals as proprietary.

## Strengths

- **Work-context features**: Morning Brief (calendar, inbox, key links), synthesis across connected tools (Slack, Notion, Teams, others), Live Work integrations (GitHub, Notion), Better Meetings and Decks (Vendor claims).
- **Splits as a workspace**: panes can hold webpages, Chat and Notes; panes reorder or minimise, notes can be read/updated by other panes, and a new "Add" menu creates panes in place (Vendor claim, Dia Lately 46 / changelog 1.62.0).
- **Profile identity**: each Profile has its own colour/theme; profiles switch by swipe or by Space dots in top-bar mode (Vendor claim, site; changelog 1.61.0).
- **Mature tab hygiene**: inactive tabs auto-archive on a two-hour sweep with an optional eight-hour threshold; automatic Link Rules can be undone; tab previews can control YouTube playback (Vendor claim, changelog 1.61.0).
- **Migration from Arc**: Profiles, pinned/favorites, folders, nestable Tab Groups, Link Rules, and sidebar or top-bar layout import from Arc (Confirmed, arc.net).

## Weaknesses and risks

- **Proprietary and cloud-coupled**: no source access; AI and Sync depend on vendor servers (Confirmed for server processing; risk assessment Recommendation).
- **AI-centric surface**: the value proposition rests on connecting work accounts and sending content to the assistant; users who decline AI get a smaller product (Confirmed feature set; Recommendation).
- **Agentic risk**: Autopilot "can fill forms, click through pages, and navigate the web", and routines act with connected apps (Vendor claim). Permissions and guardrails were not documented in reviewed sources (**Unknown**).
- **High-churn releases**: several feature-rich releases per month (1.61.0 on Dec 10, 1.62.0 on Dec 15, 2026) strain stability and documentation (Confirmed cadence; Recommendation on risk).
- **Vendor benchmark claims**: "surpasses Arc benchmarks in stability, speed, and security" appears on arc.net with no published methodology; no independent benchmark reviewed (**Unknown**).
- No Linux build; Windows builds are still receiving platform-specific releases (Confirmed changelog).
- Ownership: roadmap and data-governance decisions sit with Atlassian after the 2025-09-04 agreement (Confirmed agreement; implications Recommendation).

## Memory-management approach

No Dia-specific memory architecture or benchmarks were found. As a Chromium embedder, the default multi-process model (browser, renderer, GPU, network/utility processes) applies (Confirmed Chromium base). Whether Dia unloads background tabs or tunes process limits is **Unknown**. Auto-archive closes inactive tabs after a threshold, which indirectly bounds some memory use (Recommendation based on confirmed changelog). Do not describe Dia as lightweight.

## Privacy approach

Dia's strongest privacy evidence is its published list of disabled Chromium Google features and its HackerOne bug bounty (Confirmed, security page). The site lists toggles: block trackers, block ads, personalise new chats, Memory, share content data; it claims data is "never sold or used to build ad profiles" and that Sync is end-to-end encrypted (Vendor claim). The privacy policy confirms content queries and Sync data are processed server-side, with account and payment data collected (Confirmed). No independent privacy audit was reviewed (**Unknown**); "outside security assessments" are claimed but no report was examined (Vendor claim).

## UX ideas worth studying

1. **Profiles instead of Spaces**: one concept covers work/personal separation, colour identity and fast switching (swipe or dots) (Vendor claim).
2. **Heterogeneous Splits**: not only web tabs — Chat and Notes as panes alongside pages, with context flowing between panes (Vendor claim). A Servo-based browser could later host native panes next to webviews (Recommendation).
3. **Auto-archive with thresholds** and archive recovery (Vendor claim; changelog 1.61.0).
4. **Link Rules** that route links to a profile, with automatic rule suggestions and undo (Vendor claim).
5. **Peek**: hold and click a link to preview it over the page; expand to tab or Split (Vendor claim, arc.net migration page).
6. **Onboarding via import**: Dia makes Arc migration a few-click flow (Confirmed). For us, import from Chrome/Edge/Firefox bookmarks and history is the analogous first-run experience (Recommendation).
7. **AI off by default**: the Arc migration page says the Arc features users relied on are free in Dia and "the AI is optional" (Confirmed). Optional AI, an explicit Memory toggle, and visible data-sharing controls are the pattern to copy (Recommendation).

## What our Rust + Servo browser should learn

- Adopt **profile identity, sidebar/top-bar flexibility, splits with native panes, auto-archive with recovery, previews, and link-routing rules** as a phased roadmap; these are interaction patterns, independent of AI (Recommendation).
- Keep **AI and cloud features opt-in and separable**, with a local-first core, so the browser is complete without an account (Recommendation).
- Design **onboarding around import and quick wins** (default profiles, pinned tabs, colour theme) rather than account creation (Recommendation).

## What not to copy

- Mandatory cloud/AI dependence or proprietary engines (Recommendation).
- Agentic page/form automation before a permission model and audit logging exist (Recommendation).
- Weekly feature churn that sacrifices stability (Recommendation).
- Relying on Chromium's footprint: our lightweight claim must come from Rust + Servo architecture and be measured (Recommendation).

## Status and maintenance

Active and fast-moving. Changelog dates: 1.61.0 on 2026-12-10, 1.62.0 on 2026-12-15, Windows build 2026-12-16; Dia Lately issue 46 dated 2026-12-15 (Confirmed). Ownership transitioned via Atlassian's announced acquisition (announced 2025-09-04; closing date not verified here). It replaces Arc, which shuts down 2026-12-22.

## Sources

Accessed 2026-12-17 for all.
| Name | URL | Date | Supports |
|---|---|---|---|
| Dia home | https://www.diabrowser.com/ | live | Positioning, features, free download, privacy toggles |
| Dia Security | https://www.diabrowser.com/security | live | Chromium base, disabled Google features, audits/bounty claims |
| Dia Privacy Policy | https://www.diabrowser.com/privacy | effective 2026-04-09 | Data categories, server processing, Sync, Dia Pro |
| Dia Changelog | https://www.diabrowser.com/changelog | entries 2026-12-10, 2026-12-15, 2026-12-16 | Versions 1.61.0/1.62.0, auto-archive, Windows build |
| Dia Release Notes ("Dia Lately") | https://www.diabrowser.com/release-notes | issue 46, 2026-12-15 | Splits upgrade, Notes, Autopilot, routines |
| Dia for Windows | https://www.diabrowser.com/windows | live | Windows availability |
| Atlassian acquisition announcement | https://www.atlassian.com/blog/announcements/atlassian-acquires-the-browser-company | 2025-09-04 | Ownership agreement, "Arc and Dia" |
| A farewell to Arc | https://arc.net/ | live | Arc→Dia mapping, migration, AI optional |
