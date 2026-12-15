# Feature spec: floating players, real glass and a scrubbable line (FG)

Owner, 2026-12-15: "music and video widgets lack controls: first no real liquid glass, then I can't
scrub the timeline". Their look is otherwise unchanged. Related: `floating-player.md` (FP),
`seek-previews.md` (SP), ADR 0008 (glass), `docs/design/components/{mini_player,scrubber}.md`.

## Acceptance criteria

- **AC-FG-1 Real glass.** The pill and the film card use the shared glass path (`chrome::surface`
  over a backdrop): the app layer is a `glass::live` snapshot of the window, frosted by the same
  Liquid Glass as the Viewer toolbar. Daylight, Sapphire and OLED. CPU renderer, software adapter,
  Reduce transparency: the existing flat translucent face.
- **AC-FG-2 Scrubbable line.** The 3 px line is `Scrubber::thin()`: hover grows it, click seeks, drag
  seeks live (film: `video::Msg::Seek` keyframes, exact `SeekDone` on release; song:
  `player::Msg::Seek`), the timecode shows while hovered or dragged, no picture. A press on it never
  starts the card's drag.
- **AC-FG-3 No regressions.** The list under the card gets nothing from the pointer over it (line
  included); no bouncy motion.
- **AC-FG-4 Proof.** Tests for click, drag, the card not moving; goldens of both cards at rest and
  hovered (Daylight, Sapphire, OLED, LTR, RTL; the line is never mirrored).

## As built

- `glass::live(window, stamp, content)` (`glass/snapshot.rs`): `snapshot` for a layer smaller than the
  window that stays open over a moving page. Captures the whole window, retakes when the caller's
  `stamp` changes (route, search, catalog generation, thumbnail count, scroll offsets, window, theme,
  the frame clock while anything animates), at most every `RETAKE_GAP` (120 ms) and once more when
  the changes stop (one redraw request, only while a retake is owed). Still page: no capture, no timer.
- The scrubber keeps its hover while a drag runs (timecode while dragged) and ends it on release.
- A hover on the film card sets only the timecode; no seek-preview grabs are made for it.
- The preview sits above the pill's row (above the pill; over the picture on the card).
- The line sits in the pill's bottom 14 px band (hit area); the rail has the scrubber's rim.

## Tests

| AC | Tests |
|---|---|
| AC-FG-1 | `tests/float_glass_gpu.rs` (lavapipe as hardware; renders in `docs/design/glass/float-*`) |
| AC-FG-2 | kit `float_scrub_tests.rs`; `tests/float_glass.rs` (`ac_fg_2_*`); `video::seek::tests::ac_fg_2_*` |
| AC-FG-3 | `tests/float_glass.rs::ac_fg_3_*`; `levitate_tests` (AC-FP-HT-1) |
| AC-FG-4 | `tests/float_glass.rs::ac_fg_4_goldens` (`fg-*`), kit `float_player-*` sheet |

## Out of scope / ponytail

The stamp is a fingerprint, not a pixel diff: a tile's hover wash under the glass shows from the next
change. Real-GPU numbers (capture time per retake): owner pending; lavapipe is treated as software, so
CI draws flat in the app and the GPU test forces hardware.

## Perf (lavapipe, `LUCIDRA_GLASS_MEASURE=12 cargo test -p lucidra-app --test float_glass_gpu measure -- --nocapture`)

A retake = offscreen capture of the window (<= 1024 px long side) + read-back + upload + blur of the
band the card can lie in (bottom `CARD_H + INSET + 48` px, full width: both corners). One retake frame
vs the same page without one (noisy: another build was running): 1280x800 +10.5 ms (capture alone
3-5 ms); 2560x1440 (physical) +10.7 ms (capture 3-4 ms). Before the band crop: +8.3 / +11.4 ms
(quieter machine). Fires at most every 120 ms while the page moves (<= 8/s, ~80 ms/s on a software
rasteriser) and not at all when the page is still. Real-GPU numbers: owner pending.
