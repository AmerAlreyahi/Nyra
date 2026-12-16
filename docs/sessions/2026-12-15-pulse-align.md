# 2026-12-15 — Pulsing logo spinner, sidebar icons keep their height

Branch `claude/pulse-align` (from `claude/sleepy-cannon-e4uhiu`). Two small owner requests.

## 1. The loading logo pulses

- `lucidra-kit/src/spinner.rs`: the logo is still; its opacity eases `DIM` (0.45) <-> 1 on a plain cosine (full at
  `turn` 0, dimmest at 0.5; no scale, no overshoot) once per `SPIN` (1.2 s). Same API (`spinner(logo, px, turn, still)`),
  same caller frame clock (no new timers); `still` (reduced motion) = full opacity.
- Test `pulse_keeps_size_and_opacity_in_range`: the widget's size is the fixed `px` square at every phase and the
  opacity stays in [0.45, 1]. Goldens: `crates/lucidra-kit/tests/fixtures/kit/spinner-*`.

## 2. Sidebar icons keep their height when it collapses

- `lucidra-kit/src/sidebar.rs`: one vertical grid for card and rail. Rail constants (`RAIL_SPACE` 2, `RULE_PAD`,
  `RULE_H`, tile height 40) are the source; the card's rows are 40 high and 2 apart (were 36 / 2), a group heading is
  `HEAD_H` = rail gap + hairline block (15, was 26 + 16 above), and the toggle line is the toggle plus that block.
  Positions are computed from those constants, nothing per item. The collapsed look is unchanged.
- Test `icons_keep_their_height_when_the_sidebar_collapses` renders both modes and compares each item's icon y
  (fails on the old layout: first icon 17 px higher in the card). Goldens regenerated (kit `sidebar-*`, app screens).
- Known limit: a closed group hides its rows in the card but the rail still shows them, and a group with a single
  `rail` icon (Smart albums) differs in count, so only the first slot of such a group lines up; Trash / Settings sit
  at the bottom in both and are not part of this.
