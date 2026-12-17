# FIX-SEARCH-ANIM — the search window opens like Settings

- Status: spec, owner OK 2026-12-17. Part of [v0.2](v0.2.md), step 3. Overrides AC-SA2-8
  ("no scale") of `search-a2.md` (owner, 2026-12-17).
- Cause (internal study `docs/research/2026-12-17-reported-bugs.md` §3): search and Settings
  share `modal::layered_blurred`, but search uses `motion::CHROME` (180 ms) and throws away the
  shift `fades::look` computes, so its card is opaque in ~60 ms with no movement.
- Tests: `ac_sanim_<n>_…`.

## Acceptance criteria

**AC-SANIM-1 Same motion.** Opening search uses Settings' motion: `motion::DIALOG` timing and
`DIALOG_ENTER` (scale 0.9 → 1, rises 12 px), about the search card's centre. Closing matches
Settings' close.

**AC-SANIM-2 One path.** Search's look is the same call as the dialog look on its own fader (no
second copy of the shift maths); the stale comment at `view/mod.rs:139-140` is corrected.

**AC-SANIM-3 Field stays put.** The title-bar search field does not move or fade; only the card
and backdrop animate (as `search-a2.md` describes).

**AC-SANIM-4 Guard.** A test asserts that halfway through opening, the search card's scale and
offset equal the Settings card's at the same progress; `search-a2.md` AC-SA2-8 is rewritten.

**AC-SANIM-5 Goldens.** At rest unchanged; the mid-open goldens are regenerated (Daylight,
Sapphire, OLED; LTR and RTL) and checked by eye.
