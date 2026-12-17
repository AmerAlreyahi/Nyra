# FIX-RAIL — drag the Timeline year rail

- Status: spec, owner OK 2026-12-17. Part of [v0.2](v0.2.md), step 2.
- Owner report: the year rail's thumb moves with the mouse wheel but cannot be dragged.
- Cause (internal study `docs/research/2026-12-17-reported-bugs.md` §2): drag was never built
  (`library-1.md` out of scope 12 and difference 6). `lucidra-kit/src/scroll.rs` already holds the
  grab-and-drag logic twice; the rail would be a third copy.
- Rules: AGENTS.md "Fix once, guard forever", "do it twice → share it". Tests: `ac_rl_<n>_…`.

## Acceptance criteria

**AC-RL-1 Drag.** Given the Timeline, when the user presses on the rail's thumb or line and drags,
then the grid follows the pointer with no glide (`Msg::Scrub`), continues while the pointer is
outside the rail, and stops on release anywhere. A click on a year still jumps (glides) as today.

**AC-RL-2 One drag part in the kit.** A kit widget (e.g. `drag::vertical`) owns press → move →
release; both `scroll.rs` bars and the rail use it (the two copies in `scroll.rs` are deleted).

**AC-RL-3 One mapping.** `thumb_y(offset)` and its inverse `offset_of(py)` are one pure pair in
`rail.rs`; `offset_of(thumb_y(y)) ≈ y` for the whole range, clamped at both ends.

**AC-RL-4 Cursor and RTL.** Grab cursor over the thumb, grabbing while dragging; correct in RTL.

**AC-RL-5 Budget.** Dragging over 100,000 items stays at display refresh (no frame over 2× the
median in the grid perf test); no work while not dragging.

**AC-RL-6 Docs.** `library-1.md` out of scope 12 and difference 6 removed. Goldens unchanged at rest.
