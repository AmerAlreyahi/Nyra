# scrubber

## Purpose

The video and audio seek bar: shows position, buffered range, chapters and A-B loop markers,
and shows a **thumbnail preview with a timecode** while hovered. Click, drag, wheel and keys
seek. It lives in the Player's [floating_toolbar](floating_toolbar.md), in a thin form in the
[mini_player](mini_player.md), and in [now_playing](now_playing.md) (audio: a waveform variant).

## Anatomy

```
                       ╭──────────────╮
                       │  seek thumb   │ 160 × 90 (16:9; height follows the video aspect, width fixed)
                       │   preview     │ radius CARD 12, CARD_EDGE rim, widget-fill frame 2 px
                       ╰──────────────╯
                     Chapter 4 · The Pass   ← chapter title (META_STRONG), only if chapters exist
                          00:41:07           ← TIMECODE, GLASS pill
 00:12:41  ━━━━━━━━━━━━━●━━━━┃┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅|┅┅┅┅┅┅┅┅|┅┅┅┅┅┅┅┅┅────────────── 01:48:02
 elapsed   played (accent)  handle  hover    buffered (text_sub @ 0.35)   chapter ticks   rail (track)
           A ◆━━━━━━━━━━━━━━━━━◆ B   ← A-B loop: accent_soft band on the rail + two 2×10 accent marks
```

- **Rail**: 4 px high, `radius::FULL`, `track` (in Player chrome: Sapphire `track` #071021 with
  `rim` edge, so it reads on the dark card).
- **Played**: `accent`, from the start of the rail (always the **left**) to the position.
- **Buffered**: `text_sub` at 35 % alpha, from the position to the buffered end (network streams
  and slow drives only).
- **Handle**: 14 px circle, `text` fill, 1 px `rim`. Hidden at rest when the pointer is not over
  the card. Grows to 16 px while dragging.
- **Hover line**: 2 px `text` at 60 % at the pointer, the full rail height + 4.
- **Chapter ticks**: 2 px gaps cut into the rail (the rail is split into segments, Netflix/YouTube
  style), not drawn marks. The hovered segment grows to 6 px high.
- **A-B**: band `accent_soft` 10 px high behind the rail between A and B, and 2 × 10 marks in
  `accent` at A and B.
- **Timecodes**: NEW `TIMECODE` role (mono 12.5), `text_sub`. Elapsed at the start, total at the
  end. Clicking the end one toggles total ↔ remaining (`−01:35:21`), which is persisted.
- **Hit area**: 24 px high (compact 20) centred on the rail. The rail stays 4.

## Kit primitives

Looks from `slider.rs` (4 px rail, 14 px round handle, `accent` up to the value) and
`progress::bar_on` (fill on a caller's track). Preview frame: `floating_card` styling with radius
12. Timecode pill: `surface::hint` on `fixed::GLASS`. **It is a NEW widget**, not `kit::slider`:
the slider mirrors in RTL and has a value column. The scrubber is always LTR and needs ranges
and ticks.

## Sizes and tokens

| Part | Value |
|---|---|
| Row height in the Player card | 32 (timecodes 12.5 mono, rail centred) |
| Preview | 160 wide; height by aspect, clamped 68–120; 8 px above the rail; clamped inside the window with `widget_e`-style 6 px edge |
| Preview source | `cache/seek-thumbs/{asset}/` (mpv frame grabs, every 10 s for < 1 h, every 20 s beyond, 160 px). While not cached: the nearest cached thumb, else no image, just the timecode pill. |
| Seek steps | key ←/→ 5 s; Shift 1 s; J/L 10 s; wheel over the rail: 5 s per notch; Ctrl+wheel 1 s |
| Snap | While dragging, the handle snaps to a chapter start within 6 px (Alt disables snapping) |

## States

| State | Look |
|---|---|
| Rest | Rail, played, buffered. No handle. Timecodes. |
| Hover | Handle appears, hover line, preview + timecode pill + chapter title above the pointer. The hovered chapter segment grows to 6 px. |
| Pressed / dragging | Handle 16 px. The preview follows. Video seeks live with mpv `keyframes` seeks while dragging and does one exact seek on release. Chrome cannot hide. |
| Focused | Rail area gets `accent_soft` shade (rounded rect, the hit area) + handle visible + handle in `accent`. |
| Disabled | Live streams without seek: rail without handle, `LIVE` chip (`chip::status`, `REC` dot is not used, `accent` dot) instead of the total. |
| Loading | Before duration is known: the rail only, timecodes `--:--`. No preview. |
| Error | Seek failed (stream): toast "Couldn't seek this stream". Handle returns to the real position (`GLIDE` 200 ms). |
| Ended | Played fills 100 %. The play button becomes "Replay" (`rotate-ccw`). |

## Keyboard

The scrubber is one focus stop (`focus::Stop` with `steps`). When focused: **← / →** −/+5 s,
**Shift+← / →** 1 s, **Page Up / Down** previous / next chapter, **Home / End** start / end,
**0–9** jump to 0 %–90 % (mpv convention). With focus on the media, the same keys work globally
(spec §10.3). Seeking by keyboard while chrome is hidden shows the **scrubber row alone** (not
the whole card) for 1 s, with the timecode pill at the handle. **B** sets A, B, then clears.

## RTL

**Never mirrored** (spec §6.2): the played range grows from the left, ← seeks back, the preview
follows the pointer. The timecodes keep their places (elapsed left, total right) and are
isolated LTR. The component builds inside `dir::scope(false)`. Only its surroundings in the
card mirror.

## Motion

None at rest. Handle size: 120 ms `Out`. Chapter segment growth: 120 ms. The preview has no
easing (it tracks the pointer). After a keyboard seek, the handle jumps (instant pillar).
Reduced motion: no change except the growth, which becomes instant.

## Accessibility

- Role slider, name "Seek", value text "12 minutes 41 seconds of 1 hour 48 minutes" (localised).
- The colour of the played range is not the only cue: the handle and the timecodes give
  position too.
- `accent` on Sapphire `track`: option A 7.91:1, which exceeds the 3:1 required for a
  component.

## Open questions

1. Seek-thumb generation cost on long films: lazy (on first hover, 1 frame per hovered slot) or
   background after playback starts? Proposed: lazy plus prefetch of ±5 slots around the hover.
2. Show chapter titles as a list in a menu as well (`bookmark` icon)? Proposed: yes, in the `⋯`
   menu → Chapters.

## Implemented (review PR 1)

`crates/lucidra-kit/src/scrubber.rs` (`Scrubber::new(duration, position)` + builder, `.full()` for
the Player row, `.thin()` for the mini player; `timecode`). Gallery: `scrubber`,
`scrubber_preview`. Differences from the anatomy above:

- **Preview = one card.** The thumbnail sits in a card (`widget`, `card_edge`, radius 12, 3 px
  frame) with the chapter title (`META_STRONG`, `text_sub`) and the timecode (`TIMECODE`) under
  it on the card's own opaque fill, instead of a separate `GLASS` pill: one object, and text never
  sits on media. Without a cached thumbnail the card holds the two lines only.
- The preview is drawn by the scrubber in a layer of its own above its bounds (not an iced
  overlay), clamped to the rail's span. A host whose rail sits inside a card passes `.lift(px)`
  so the preview clears the card's top edge (the Player: the rail's distance to the edge + 10).
- The look of each state is data (`hover`, `handle`, `dragging`, `focused`, `remaining`); the
  pointer sends `on_hover` / `on_seek`, the wheel and the arrows seek 5 s. Snapping to chapters,
  Ctrl+wheel and the Page/Home/0–9 keys are the Player's global keys, not yet on the stop.
- Each chapter segment has the `rim` edge on its `track` (it reads on the dark card).
- Unknown duration (loading, error): the whole rail without chapters, `--:--`.
- Thin form: rail 3 (6 hovered) centred in a 14 px hit area; the mini player insets it 12 px from
  the sides and 8 from the bottom (its 16 px window corners would cut a rail at the very edge).

## Implemented (seek previews, spec SP)

The picture is supplied by the Player (`lucidra-app::video::seek`): slots every 10 s (20 s from one hour), each shown by the
frame at its middle, made lazily from the first hover through the shared grab helper (ADR 0018), cached in
`cache/seek-thumbs/{film id}/{slot}.jpg`, the nearest made slot standing in meanwhile. The card itself is unchanged.
Difference from the anatomy: no chapter title yet (the Player does not read chapters). See `docs/specs/seek-previews.md`.
