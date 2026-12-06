# Next session

_Read with `AGENTS.md` and `PLAN.md`. Last session: `docs/sessions/2026-12-06-kickoff.md`._

## Status
Live status: `docs/STATUS.md` (read it first).
Phase D (design) and Phase 0 spikes in progress on branch `claude/sleepy-cannon-e4uhiu`.
Design review PR 1 (kit port, spec, brand options, Viewer + Player screens) opened for the owner.
No feature code until the owner approves the designs.

## Next
1. Apply the owner's picks (accent, logo, sidebar) to the kit, the canvas mockups and renders.
2. Iterate PR 1 on feedback; then PR 2: render Library, Organise, Settings, Sources screens with the
   kit (`cargo render-screens --group <g>`), matching the canvas mockups in `design/canvas/`.
3. Spikes: pin `MPV_WIN_SHA256` from the first green Windows run; mirror the shinchiro libmpv 7z;
   confirm macOS packaging; collect the owner's manual GPU results into each `RESULTS.md`.
4. Write the images ADR once the owner answers the decoder questions; MSIX ADR once the channel is chosen.

## Blockers / owner actions
- Create the "Lucidra Roadmap" Project board (steps in `docs/roadmap.md`); pin issue #32.
- Apply repo settings (`docs/repo-settings.md`).
- Run the spikes' `MANUAL_TEST.md` on Windows 11 and Ubuntu.
