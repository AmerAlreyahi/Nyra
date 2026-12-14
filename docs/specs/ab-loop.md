# Spec AB: A-B loop and loop modes in the video player

PLAN.md Phase 2 video ("A-B loop, loop file/playlist"); video-player spec out of scope 3 ("A-B loop
(`B`)") and difference 10 (the shortcut sheet row for A-B loop is waiting). mpv properties do the work
(`ab-loop-a`, `ab-loop-b`, `loop-file`): no new dependency.

## Acceptance criteria

- **AC-AB-1 Set A, set B, clear.** Key **B**: first press sets A at the current time (refused within
  the last 0.1 s of the file), second sets B (B before A swaps them; B equal to A or shorter than
  0.1 s is ignored), third clears both. The same actions sit in the player's menus as a row "A-B loop"
  (reuse how the speed / subtitle menus are built; no new widget). While only A is set, mpv is not
  armed yet (so EOF does not loop to A); playback loops between A and B once both are set, until
  cleared.
- **AC-AB-2 Shown on the scrubber.** While A (and B) are set, the seek bar marks them: a thin accent mark
  at A, the A-B span tinted (kit tokens only, no new colour), in every theme incl. OLED and RTL (the
  transport stays LTR as the video spec says). A small "A-B" chip in the controls shows the state and
  clears on click.
- **AC-AB-3 Loop the file.** Key **Shift+L** (`L` is Jump +10 s, AC-VIDEO-4; mpv uses `Shift+L` for
  `loop-file` too; owner decision 2026-12-14) toggles "Loop this video" (mpv `loop-file`), a toggle
  row in the same menu and a chip; per session only. With loop on, the end card never shows.
- **AC-AB-4 Clean state.** Opening another file, closing the player, or an error clears A, B and loop.
  Resume is unaffected. The floating player / mini player show the same chip (one source of state).
- **AC-AB-5 Proof.** Tests per AC (real mpv where CI has it, `LUCIDRA_REQUIRE_MPV=1`; pure state tests
  for the key cycle); goldens of the controls with A only, A-B, and loop on (Daylight + Sapphire + OLED,
  LTR + RTL); EN + AR strings; the `?` sheet gets the B and Shift+L rows.

## Out of scope

Saving A-B points per file, exporting the A-B clip, loop playlist / shuffle (the playlist PR).
