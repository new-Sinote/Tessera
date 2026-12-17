# Arc - Competitive Research

**Accessed:** 2026-12-17
**Labels:** **[Verified]** = checked against official sources on 2026-12-17. **[Reported]** = credible secondary reporting, not independently tested here. **[Interpretation]** = our analysis.

## What it is

Arc is a desktop browser from The Browser Company (BCNY) known for rethinking browser UI: a vertical sidebar instead of horizontal tabs, Spaces, pinned tabs, Split View, and a command bar. It was widely reported to be built on Chromium with a proprietary UI layer; Arc's engine internals are not open source. **[Reported; not source-audited]**

Arc matters to this project for two reasons:

1. It is a primary **UX inspiration** (along with Dia and Zen): sidebar-first navigation, Spaces, command-driven control, and a distinctive visual identity.
2. It is a **cautionary tale about sunset risk and closed platforms**: Arc is being shut down in December 2026 and users are being migrated to Dia. **[Verified]**

## Sunset status (critical context)

The official [A farewell to Arc](https://arc.net/farewell) page states:

- "We've decided to sunset Arc on **December 22, 2026**." **[Verified]**
- The stated reason is security: keeping a browser secure "takes constant, dedicated work that is only increasing in the age of AI," and engineering/security focus is moving to Dia. **[Project claim]**
- Arc data migration to Dia includes passwords, bookmarks, extensions, history, Spaces, Folders, and Tab Groups; the page says "Dia now surpasses Arc benchmarks in stability, speed, and security" and that Arc's browser features are free in Dia with AI optional. **[Project claim]**

Earlier 2026 milestones reported by press and Arc's help center: new accounts stopped on 22 October 2026, mobile AI/sync wind-down in November, most desktop AI features disabled on 3 December, and a final Chromium security update (Arc 1.177.0 on Chromium 159) on 10 December 2026. These specific dates come from secondary coverage and help-center articles; verify against the official farewell page and help center before quoting externally. **[Reported]**

**Implication:** a closed-source browser can be withdrawn on a company's schedule, leaving users to migrate. Our project should be open source, community-governed, and export-friendly (bookmarks, history, passwords, tabs/sessions) from day one. **[Interpretation / Recommendation]**

## Architecture

- **Engine:** Chromium (Blink/V8). Arc is not built on a novel engine; its differentiation is the product/UI layer. **[Reported]**
- **Proprietary layer:** Arc was reported to use an internal "Arc Development Kit" shared with Dia. CEO statements reported in October 2026 said open-sourcing Arc would give away Dia's IP. **[Reported]** (TechCrunch, 2026-10-22)
- **Dia:** BCNY's successor browser, described on its site as Chromium-based with aggressive Chromium security updates and independent audits. Dia is a work-oriented, AI-native browser with Profiles, Spaces, Splits, Decks, Peek, tab auto-archiving, and optional AI. **[Project claim from diabrowser.com; version details from changelog]**
- **Not reusable for us:** no public engine or UI source; the engine is Chromium, which we reject. **[Interpretation]**

## UX ideas worth studying

The following product ideas are associated with Arc and documented in its product/help materials and press coverage. Use them as interaction design inspiration; verify exact current behavior against archived docs if precise fidelity matters. **[Reported/observed product features]**

| Idea | What makes it good | How we would adapt it |
|---|---|---|
| **Vertical sidebar tabs** | Uses horizontal space efficiently; tab titles are readable; scales to many tabs | Primary sidebar with tab list, pinned section, drag reorder, collapse |
| **Spaces** | Groups tabs into named, switchable contexts (work, personal, project) with their own sidebar state | First-class Spaces/Workspaces with color/icon and keyboard switching |
| **Pinned tabs / top bar** | Frequently used apps stay as icons, behaving like lightweight apps | Pinned grid/list with notifications badges where supported |
| **Folders in sidebar** | Organizes many tabs without closing them | Native folders with search and bulk actions |
| **Split View** | Two tabs side by side in one window | Split panes, later; engine must support multiple WebViews |
| **Peek** | Quick preview of a link/tab without switching context | Preview popover/overlay for links and tabs |
| **Command bar** | Keyboard-first action discovery ("create", "share", etc.) | `Ctrl+K`/`Ctrl+L` command bar for navigation and browser actions |
| **Themes / visual polish** | Makes the browser feel personal and crafted | Theme engine with light/dark, accent colors, spacing/radius, custom CSS for advanced users |
| **Auto-archive** | Moves inactive tabs out of the way and keeps the active set light | Archive/suspend model linked to our tab lifecycle; never discard without user-visible state |
| **Tab Switcher** | Fast keyboard switching across spaces | MRU switcher (`Ctrl+Tab`) plus searchable switcher |

**[Interpretation]** Arc's key lesson is that browser UI can be radically reorganized around the sidebar and keyboard without changing the engine. A Servo browser can compete on shell/UX long before its engine matches Chromium compatibility.

## Strengths

- Best-in-class interaction design and brand identity; made the sidebar-first browser mainstream. **[Interpretation]**
- Strong spatial model (Spaces, pinned apps, folders, splits) that supports many tabs without visual clutter. **[Reported]**
- Tight integration of command bar and keyboard shortcuts. **[Reported]**
- Showed that a small team can ship a polished browser product quickly on a mature engine. **[Interpretation]**

## Weaknesses and risks

- **Closed source, proprietary UI**, tied to a single company; now being sunset. **[Verified]**
- **Chromium engine**, so no independent engine or rendering-memory advantage. **[Reported]**
- **Feature churn and AI repositioning** confused some users; heavy company-driven direction. **[Reported/interpretation]**
- **Vendor lock-in risk** for workflows built on Spaces/Peek; migration exists but is one-way toward Dia. **[Verified from farewell page]**

## What our project can learn

1. **Adopt the sidebar-first, keyboard-first spatial model** (Spaces, pinned area, folders, command bar, split view, preview) as our UX north star. **[Recommendation]**
2. **Make data portable:** export/import bookmarks, history, passwords, sessions, tab sets, themes. Never trap users. **[Recommendation]**
3. **Be open source and governed transparently** so the browser cannot be sunset out from under its users. **[Recommendation]**
4. **Keep AI optional and separate** from the core browser; Arc's pivot to AI-first Dia is a caution about identity drift. **[Interpretation]**
5. **Invest in a theme/design system** so the shell feels crafted, not like a generic widget demo. **[Recommendation]**

## What not to copy

- Do not use Chromium or bundle a closed engine. Servo is the engine.
- Do not build a closed-source shell dependent on one company's roadmap.
- Do not force AI or cloud services into core browsing.
- Do not imitate Arc's visual design so closely that we infringe trademarks/copyright; be *inspired*, with our own original identity.

## Sources

- A farewell to Arc (official sunset announcement): https://arc.net/farewell (accessed 2026-12-17)
- Dia official site: https://diabrowser.com/ (accessed 2026-12-17)
- TechCrunch coverage of Arc sunset and BCNY statements, 2026-10-22 (secondary reporting; verify specific claims before reuse)
- arXiv/industry commentary on Arc's UX and browser innovation (general context; not relied on for specific factual claims)
- Arc feature descriptions are derived from Arc's public product materials as observed at access time; individual help-center URLs were unreachable via the research proxy on 2026-12-17 and should be re-checked before external citation.
