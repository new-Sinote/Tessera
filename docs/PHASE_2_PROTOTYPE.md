# Phase 2 — Create and Test the First Browser Prototype

> Saved from the user's Phase 2 brief on 2026-12-17. Execute this phase only after the research and knowledge base in `docs/knowledge-base/` are complete. Do not ask the user for permission; follow `AGENTS.md` autonomous-operation rules.

## 1. Create the development plan

Before writing implementation code:

- Review the entire knowledge base.
- Review the research findings.
- Establish the initial application architecture.
- Identify the necessary dependencies.
- Decide how Servo will be integrated.
- Choose the appropriate Rust UI technology.
- Establish the initial project structure.
- Create a practical implementation plan and save it in the repository.
- Do not spend excessive time planning; begin building.

## 2. Build the first prototype

Build an actual Windows application that can eventually be opened and used. It does **not** need to be a fully functional browser yet. It should include:

- A proper, polished browser interface.
- A window that launches correctly.
- A custom title bar.
- An address bar.
- A tab bar.
- Navigation controls.
- A sidebar.
- A basic new-tab page.
- An initial settings interface.
- A content area prepared for Servo integration.
- An initial application structure that can be expanded later.

The design should reflect the inspirations from Dia, Arc and Zen. Do not create a generic placeholder interface; make a genuine first impression of the eventual browser.

Use the technologies and architecture established in the knowledge base.

## 3. Make sure it actually works

Build and launch the application on Windows. Do not stop at source code or a successful compile. Verify:

- The application opens.
- The window renders correctly.
- The interface is visible.
- There are no immediate crashes.
- The main controls are displayed.
- The application can close normally.
- There are no critical startup errors.

Integrate Servo if the research and architecture show it is feasible for this initial prototype. If full Servo integration is not yet practical, implement the browser shell with a clearly documented temporary content area. Do not silently substitute Chromium or WebView2.

Fix build and startup errors encountered.

## 4. Save and document everything

- Save all source code.
- Save all configuration files.
- Save the development plan.
- Save the prototype executable and required runtime files.
- Document what works, what is incomplete, and any technical blockers.
- Make sure the prototype can be rebuilt.
- Do not leave important work unsaved.

## 5. Final verification and PC shutdown

After everything is saved and tested:

1. Perform a final successful build.
2. Launch the application one last time.
3. Verify that it opens and displays the interface.
4. Save a screenshot of the running prototype.
5. Save a final development report in the repository.
6. Close the prototype and any processes started specifically for testing.
7. Confirm that all work and reports have been saved.
8. Once all steps are successfully completed, gracefully shut down the Windows PC.

Do not force shutdown while files are being written or builds are running. Do not shut down if work has encountered an unresolved critical failure, if important work remains unsaved, or if user intervention is required.

The objective is to leave behind a working, launch-tested first prototype, a complete knowledge base, and a documented development foundation.
