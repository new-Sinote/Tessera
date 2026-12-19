# Floorp Browser - Competitive Research (priority 7)

**Accessed:** 2026-12-19
**Labels:** **[Verified]** = from the project's own README on 2026-12-19. **[Project claim]** = stated by the project. **[Interpretation]** = our analysis.

## What it is

`Floorp-Projects/Floorp`: a desktop browser "built for keeping the Open, Private and Sustainable Web alive," **based on Mozilla Firefox** (Gecko). License **MPL-2.0**. Windows/macOS/Linux. Developed by Ryosuke Asano / Ablaze. The name and logo are registered/protected marks. **[Verified]** ([README](https://github.com/Floorp-Projects/Floorp))

## Current state (verified facts)

- Firefox-based; tracks upstream Firefox via its own build pipeline (`feles-build`, a Deno task with `before-mach` and `after-mach` phases).
- Distribution: Windows installer + winget (`Ablaze.Floorp`) + Scoop; macOS universal build with Apple notarization since 11.0.0 (auto-update included); Linux PPA/Flatpak/AUR/tarball.
- **Signed Windows installer**: Certum open-source code-signing certificate ("Open Source Developer, Ryosuke Asano"). **[Verified]**
- Sponsorship-backed (1Password, SignPath, is*hosting) - a model for an indie browser's sustainability.
- Component ecosystem: **Noraneko** runtime (Floorp 12 "testhead", by NyanRus), Lepton Firefox UI fixes, userChromeCSS loader, Paxmod (vertical tabs heritage), Fushra Pulse notes.
- Development is Japanese-led and independent: "not affiliated with Mozilla".

## Feature set

The README does not enumerate features; its identity is "Firefox plus customization and privacy" - historically vertical tabs, sidebar, custom CSS support, workspaces, PWA support, gestures, and a tweak-heavy settings surface. **[Project claim/Interpretation - verify specifics on docs.floorp.app before quoting]**

## Strengths

- Long-lived, mature Firefox fork with a real installer, signing, notarization and auto-update - the *packaging* bar a first release should meet. **[Verified]**
- Deep user customization culture (userChromeCSS, mods) without forking the engine per user. **[Interpretation]**
- Sustainable sponsorship model and cross-platform reach. **[Verified]**

## Weaknesses and risks

- Firefox fork maintenance burden grows with every upstream release; the "Noraneko" runtime shift signals churn. **[Interpretation]**
- Customization culture implies performance/accessibility variance across mods. **[Interpretation]**
- Gecko foundation; not adoptable as an engine for us.

## What our project can learn

1. **Release engineering for R7**: signed installer, notarized macOS (not us), auto-update, package-manager presence (winget/scoop equivalents for Tessera: winget, maybe Chocolatey later).
2. **Customization as a product pillar**: our design system already has a settings surface; Floorp shows the value of a declarative customization layer.
3. **Sponsorship/community sustainability**: a browser is a long-term commitment - plan funding channels early.

## What not to copy

- Forking Firefox/Gecko. Unbounded CSS customization in a privileged chrome (we keep mods declarative and validated). Trade-dress imitation.

## Licensing

MPL-2.0 (Firefox inherited + Floorp's own). File-level copyleft: any MPL files we copied would stay MPL. We copy nothing.

## Sources

- https://github.com/Floorp-Projects/Floorp (README, accessed 2026-12-19)
- https://floorp.app and https://docs.floorp.app (referenced, not fetched)
