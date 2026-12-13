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

## File structure and reuse (owner, 2026-12-13) — binding

Extends the kit's ENG-04 ("small single-purpose files, folders by job"), ENG-02 ("one source of
truth") and ARC-03 ("every control built once"), which Lucidra already follows in spirit.

- **One folder per feature, many small files, each doing one part** (state, update, view, keys,
  navigation, …), joined by imports. A part that could serve another feature later goes where
  both can reach it (the kit, `lucidra-core`, `lucidra-media`), not inside one feature.
- **App code aims for under ~1,000 lines a file** (most 200–500). It is a guide, not a hard limit:
  split when a file does more than one job, whatever its length. **Tests don't count** and may
  stay longer, but live in their own files, not at the bottom of the code file.
- **Do it twice → share it.** The second time the same logic is needed, move it into one shared
  function, widget or module and use it from both places. No copied logic where sharing is
  possible; where it truly isn't, say why in a `ponytail:` comment. Reviewers flag copies.
- New code follows this now. The existing oversized app files (app.rs 5,047 lines, viewer.rs,
  video.rs, player.rs, library.rs, view/settings.rs, …) are split in one pure-move refactor right
  after OLED mode and RAW merge (no behaviour change: every test and golden stays identical); it
  adds a CI check that warns about any app-code file over 1,000 lines and a duplicate-code report.

## Pro SDLC for every worker (owner, 2026-12-06) — binding

Lucidra follows the owner's **SDLC Kit** (`AmerAlreyahi/sdlc-kit`, rule IDs from its `RULES.md`, cited
as e.g. TST-01). Where the kit and this file differ, this file wins for Lucidra (see "Kit adoption" below).

### Per-feature flow (one feature at a time, in this order)

| Step | Who | Output | Skill to load | Kit rules |
|---|---|---|---|---|
| 1. Spec | lead | issue or `docs/specs/<ID>.md` with 3–8 acceptance criteria `AC-<ID>-<n>` (Given/when/then; empty, error, RTL, perf budget as numbers), out-of-scope list | — | ENG-01, PLAT-02 |
| 2. Design | architect | ADR in `docs/decisions/` if it is architectural; design screens + owner OK if visible | `rust-design`; `code-graph` (graphify) to map an unfamiliar subsystem first | ARC-*, COM-08 |
| 3. Build | builder | code + a test per criterion (criterion ID in the test name/comment), test first; goldens; perf numbers | `rust-implement`, `rust-idiomatic`, `rust-errors`; threads/jobs/cancel → `rust-concurrency`; disk/paths/trash → `rust-filesystem`; mpv/extension processes → `rust-processes`; streams/parsers → `rust-io` | TST-01, TST-02, ENG-03, ENG-08 |
| 4. Review | reviewer (**cannot edit**) | table `Severity · file:line · finding · rule · evidence`, then "merge" or "fix first" | `code-review` | VER-01, VER-03, ENG-10 |
| 5. Break | breaker (**cannot edit**) | tries hostile input (0-byte/truncated/huge files, Arabic/mixed RTL names, non-UTF-8 paths), fuzz targets for parsers, offline, 100k items, budgets in PLAN.md §2; "nothing open" or findings | `rust-testing`, `rust-performance`, `rust-memory` | polish-pass "Attacked" |
| 6. Owner | owner | approval of the PR (and of screens / manual test on a real machine) | — | SEC-11, PLAT-04 |
| 7. Ship | lead | small PR, one feature, squash-merge by the owner | `rust-distribution` for packaging | GIT-03 |

Bugs: `rust-debugging` first (reproduce → root cause where every caller passes through, ENG-10), then the
same flow with a test that fails without the fix (TST-01). The `rust-cli-skills` are written for CLIs:
apply their principles (errors, cancellation, bounded buffers, filesystem safety, measurement) to the
GUI app; ignore CLI-only advice (argument parsing, exit codes) unless it is a CLI (`render-screens`).
Orientation in code: `code-graph` / graphify for a subsystem map, Serena-style symbol navigation or
rust-analyzer if available, else `cargo metadata`, `cargo tree -p <crate>` and `rg`.

### Definition of Done (all of it, with evidence — VER-01, COM-05)

- [ ] Every acceptance criterion has a test naming it; the full gate (`sdlc.json` `gate`) is green locally.
- [ ] **CI green on all three OS** (Windows, Ubuntu latest + 22.04, macOS) plus `deny`, `msrv`, `typos`
      and `app-build`. **Never report "done" on red or still-running CI** — say "pushed, CI running" instead.
- [ ] UI: goldens updated in the same PR (Daylight + Sapphire, LTR + RTL), before/after images in the PR.
- [ ] Perf: measured numbers against PLAN.md §2 for anything on a hot path, reported before → after, %, ratio (COM-11).
- [ ] PLAN.md §14 holds (keyboard, RTL, both themes, EN + AR strings, no UI-thread blocking, friendly errors).
- [ ] Docs: ADR if architectural, `docs/` updated, `docs/STATUS.md` and `docs/NEXT_SESSION.md` updated.
- [ ] A test build the owner can install is linked in the PR (Actions → run → Artifacts), plus a short
      manual test script when it needs a real GPU/window (COM-06, PLAT-04).

### Branches and PRs

- One branch per task, conventional commits, one logical change per commit (GIT-03). Commit only your
  own paths (`git commit -- <paths>`); never `git add -A` while other workers share the tree (ORC-05).
- **After PR #50 merges: one feature per PR**, small, from a fresh branch off `main`. Nothing lands on
  `main` except through a PR the owner approves. Never force-push a shared branch; never push tags.
- Don't push while CI is checking a fix you need (GIT-05); batch small commits.

### ponytail: mark every deliberate simplification

Every shortcut taken on purpose is marked where it lives (ENG-11):
`// ponytail: <what is simplified>; <when/how to upgrade>` — e.g.
`// ponytail: innermost focus area only; walk the chain when nested areas exist.`
Reviewers treat an unmarked shortcut as a finding; `rg "ponytail:"` is the list of known debts.

### Kit adoption (2026-12-06) — mapping and known conflicts

| Kit expects | Lucidra has (source of truth) |
|---|---|
| `docs/PROJECT_BRIEF.md` (brief) | `PLAN.md` §0–§2; the brief file is a pointer with `Profile: app` |
| `docs/roadmap.json` (roadmap, `sdlc status`) | release-level roadmap generated from PLAN.md §8/§15.2 + `docs/STATUS.md`; `docs/roadmap.md` stays the issue-level board mirror. `draft` until the owner approves it; `sdlc status` then says "design", but work the owner already approved (PLAN.md amendments, STATUS.md "Next") continues |
| handover `docs/internal/NEXT_SESSION.md` | `docs/NEXT_SESSION.md`, **committed** (PLAN.md §15.3: nothing lives only in a session) |
| ADRs `docs/adr/` | `docs/decisions/` |
| gate in `sdlc.json` | same command as CI's gate job |

**Kit problems are reported by the agent itself** (owner, 2026-12-13): when the kit has a
missing, wrong or misfiring rule, check, hook or brief, the lead opens (or comments on) an issue on
`AmerAlreyahi/sdlc-kit` without asking first and gives the owner the link; workers report it to
the lead. Example: issue #64 (ENG-04 file structure and "do it twice, share it").

Conflicts kept open for the owner (not enabled, see `docs/STATUS.md` "Waiting on the owner"):
1. **GIT-01 (no AI attribution) vs this environment.** Commits here are authored by the agent and must
   carry `Co-Authored-By`/`Claude-Session` trailers. The kit's `commit-msg` and `pre-commit` hooks
   (`sdlc hooks install`) and its reusable CI check would reject every commit, so they are **not
   installed**. `sdlc check` reports this as a FAIL until the owner decides.
2. **DOC-03 (internal docs gitignored) vs PLAN.md §15.3.** `docs/internal/` is gitignored for kit
   tooling, but Lucidra's handover and session logs stay committed in `docs/`.
3. **GIT-02 (work on the default branch)** — Lucidra uses branch + PR (rule 2 above), which wins.
4. **`sdlc tracker sync`** would create board cards from `docs/roadmap.json` next to the 51 existing
   issues: don't run it until the owner picks one source for the board.

## Design fidelity (owner, 2026-12-06): "everything exactly like the design"

- The approved designs are the reference (kit rules UI-01, ARC-07): the canvas mockups in
  `design/canvas/` (approved screens and decisions in `docs/decisions/`) and the kit renders in
  `design/screens/`. Copy layout, spacing, sizes, element order, states, copy text and behaviour
  exactly. Do not invent elements or styles.
- Before reporting a UI change done, put the new goldens next to the design renders and compare
  element by element; fix every mismatch. Render a canvas board with
  `node <scratchpad>/shots/shoot.js <canvas project dir> <out dir> <BoardName>` (Playwright).
- Where the design is silent, impossible yet, or conflicts with a rule (performance, a11y), keep
  it minimal and list each difference with its reason in the PR and the feature spec. The owner
  approves differences; an unlisted difference is a bug.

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
