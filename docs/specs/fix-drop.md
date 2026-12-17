# FIX-DROP — filter dropdowns switch in one press, with a drop animation

- Status: spec, owner OK 2026-12-17. Part of [v0.2](v0.2.md), step 1.
- Owner report: on Music, with the Folder list open, a press on Artist only closes Folder; a
  second press opens Artist. Wanted: one press closes Folder and opens Artist, and it must work
  the same in every future place that uses these dropdowns; plus "a simple drop animation".
- Cause (internal study `docs/research/2026-12-17-reported-bugs.md` §1): closing changes the
  host's widget-tree root (`stack![page, catch, panel]` → `page`), so iced rebuilds the tree
  between press and release and the chip's button loses its press. The earlier fix (3928e823)
  passed its tests only because `testing::shot::click` sends press and release on one built view.
- Rules: AGENTS.md "Fix once, guard forever", "Performance is the first rule" (no idle timers).
- Tests carry the criterion: `ac_fd_<n>_…`.

## Acceptance criteria

**AC-FD-1 One press switches.** Given the Folder list is open on Music, when the user presses
and releases on the Artist chip (press and release in separate event batches, the view rebuilt
between them as the runtime does), then Folder is closed and Artist is open. Same for every pair
of chips, and in RTL.

**AC-FD-2 One shape, in the kit.** `popover` gets one helper that always returns the same tree
shape for open and closed (`base` always child 0; empty `Space` in the catch/card slots while
closed). `with_panels` (Music filters), `over_with` and `anchored_with` all go through it. A doc
rule in `popover.rs` says a host never returns `base` alone.

**AC-FD-3 Guard: a live click in the test kit.** `testing::shot` gets `click_live`, which applies
the messages and rebuilds the view between press and release. The AC-FD-1 tests (kit and app)
use it and fail on today's code. The old `shot::click` doc warns it hides state changes between
press and release.

**AC-FD-4 Page state survives.** Opening or closing a list no longer resets the Music page's own
widget state (scroll offset, focus): a test scrolls, opens and closes a list, and the offset is
unchanged.

**AC-FD-5 Drop animation.** A list opens with a short drop: fades in and slides down from the
chip by a few px, using the existing motion tokens (`motion::CHROME`-class timing; no new
constants unless the kit lacks one). Closing is immediate or a short fade (match the kit's menu
behaviour). Reduced motion: no slide. No timer runs when nothing animates. Switching chips
(AC-FD-1) plays the drop for the new list only.

**AC-FD-6 Goldens.** Goldens for the open lists are unchanged at rest; new mid-animation goldens
(Daylight + Sapphire, LTR + RTL) show the drop halfway.

## Out of scope

The Settings `dropdown` widget (it keeps its state inside the widget and does not have the bug);
new filter features.
