# AGENTS.md — rules for every agent working on Lucidra

Start of every session: read `AGENTS.md`, `PLAN.md` and `docs/NEXT_SESSION.md`.
End of every session: update `docs/NEXT_SESSION.md` (done, in progress, next, blockers), write
`docs/sessions/YYYY-MM-DD-<topic>.md`, commit and push.

## Working rules (PLAN.md §12)

1. **Read `AGENTS.md`, `PLAN.md`, and `docs/NEXT_SESSION.md` at the start of every session.** Update `docs/NEXT_SESSION.md` at the end with: done, in progress, next, blockers.
2. Work on a branch per task; small PRs; conventional commit messages. Never push to `main` directly. Never force-push shared branches.
3. **Never publish a release** without the owner's explicit OK for that release. Release workflows create drafts.
4. **No telemetry, no analytics, no network calls** except the ones the user triggers or explicitly enables. Every network feature has a Settings switch and is off by default unless the owner says otherwise.
5. Secrets only in the OS keyring. Never log, commit or print a secret, token or API key.
6. Never modify or delete user media without an explicit user action; deletions go to Trash (OS trash or Lucidra's 30-day trash); originals are never overwritten by edits/AI.
7. Spikes go in `spikes/` and are never imported by crates. Delete or archive them when the ADR is written.
8. Every architectural decision gets an ADR in `docs/decisions/`.
9. Every new dependency: justify in the PR (purpose, size impact, license). GPL-compatible licenses only. Prefer `default-features = false`.
10. Keep the gate green: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` on all three OS runners.
11. UI changes update golden snapshots in the same PR, with before/after images in the PR description.
12. Perf-sensitive changes include measured numbers in the PR.
13. If something in this plan is wrong or blocked, stop and write the problem + options to the owner instead of silently changing direction.
14. Ask before anything irreversible (deleting branches, rewriting history, changing the license, renaming crates, publishing).

## Performance is the first rule (owner, 2026-12-06)

Lucidra is written in Rust to be fast. Every feature must be as fast and light as it can be;
nothing that adds delay or weight without a measured reason gets merged.

- **Budgets are gates, not goals.** PLAN.md §2 numbers (cold start ≤ 300 ms, next image ≤ 16 ms,
  first video frame ≤ 400 ms, search ≤ 50 ms, idle CPU ~0 %, idle RAM ≤ 80 MB) block a merge when a
  change makes them worse. Perf-sensitive PRs show before/after numbers (`scripts/perf/`, criterion).
- **Nothing on the UI thread** but layout and drawing: no disk, decode, hash, SQLite or network.
- **Show something immediately, refine later:** embedded preview → screen-sized decode → full;
  cached thumbnails first. Never a spinner where a lower-quality frame can be shown.
- **Do no work nobody asked for:** no polling, no timers when idle, no eager loading of things
  off screen, cancel stale jobs (generation tokens), lazy-init heavy subsystems (mpv, GPU
  pipelines, decoders) on first use.
- **No dependency without a reason:** each one justified with size and speed impact;
  `default-features = false`; prefer what is already in the tree; no async runtime in the core.
- **Allocate deliberately:** reuse buffers on hot paths (decode, thumbnails, grid), no per-frame
  allocations in widgets, zero-copy where the platform allows (video frames, textures).
- **Measure, don't guess:** a claimed speed-up comes with a number; a regression found later is
  fixed before new features.

## Where artifacts live (PLAN.md §15.3) — nothing lives only in a chat or a session

| Artifact | Where |
|---|---|
| Plan, roadmap mirror | `PLAN.md`, `docs/roadmap.md` |
| Live status (done / in progress / waiting / next) | `docs/STATUS.md` (updated after every step) |
| Session handover | `docs/NEXT_SESSION.md` (updated at the end of every session) |
| Session log | `docs/sessions/YYYY-MM-DD-<topic>.md` |
| Decisions | `docs/decisions/NNNN-title.md` (ADRs) |
| Design spec, tokens, components | `docs/design/` |
| Screen designs (rendered PNGs from the real kit) | `design/screens/<screen>/<theme>-<dir>@<scale>.png` |
| Interaction specs, flows | `docs/design/flows/` |
| Research notes | `docs/research/` |
| Spike code + results | `spikes/<name>/` + `spikes/<name>/RESULTS.md` |
| Perf numbers | `docs/perf.md` |
| Test media generator (not the media) | `scripts/fixtures.sh` |

Commit small and often; push at the end of every working block.

## Cloud sessions (PLAN.md §15.4)

- No display and no GPU in the cloud container: verify UI with the kit's offscreen golden renderer
  (PNG without a window).
- GPU, mpv and real-window checks run in CI on Windows, Ubuntu and macOS, and on the owner's
  machines (Windows 11, Ubuntu). For those, produce CI artifacts plus a short manual test script in
  the PR and ask the owner to run it.
- Network may be limited to package registries and GitHub; do blocked downloads in CI.

## Repo facts

- Gate: see `sdlc.json` (same as rule 10).
- Golden PNGs: `LUCIDRA_UPDATE_GOLDEN=1 cargo test -p lucidra-kit` rewrites them; look at every one.
- Kit files copied from OpenCircle keep their MIT notice (`LICENSES/MIT-OpenCircle.txt`).
