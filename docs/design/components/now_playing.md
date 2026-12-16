# now_playing

## Purpose

The audio view of the Player: cover art, title, artist and album, transport, progress and the
**queue**. It shows when the current item is audio (or audio-only video). It is a screen, not
an overlay. Music is not "content you look at", so chrome does not auto-hide here.

## Anatomy

```
1280 × 800 (pane + two floating cards, gutter 12)
┌────────────────────────────────────────────────────────────────────────────────────┐
│ title bar 48: [←] Now playing                                        [–][□][×]      │
│ ┌──────────────────────────────────────────────┐ ┌──────────────────────────────┐ │
│ │                                              │ │ Up next          (⇄)(⟳)(⋯)   │ │
│ │          ┌──────────────────────┐            │ │──────────────────────────────│ │
│ │          │                      │            │ │ ▶ 3  Song title     3:40     │ │ current row:
│ │          │   cover art 360 × 360│            │ │      Artist                  │ │ accent_soft +
│ │          │   radius CARD 12     │            │ │   4  Next song      4:02  ⋮⋮ │ │ 3 px accent bar
│ │          └──────────────────────┘            │ │   5  …                       │ │
│ │       Song title (PREVIEW_MAX_TITLE 21)      │ │                              │ │ rows 52 high
│ │       Artist · Album (ROW_TITLE, text_sub)   │ │                              │ │ (40 art + 2 lines)
│ │  1:12 ━━━━━━━━━●━━━━━━━━━━━━━━━━━━━━━  3:40  │ │                              │ │
│ │     (⇄)   (⏮)   ( ▶ )   (⏭)   (⟳)           │ │                              │ │
│ │                         (🔊━━━━)  (♡)        │ │ 24 songs · 1 h 32 min        │ │
│ └──────────────────────────────────────────────┘ └──────────────────────────────┘ │
└────────────────────────────────────────────────────────────────────────────────────┘
  stage card: 1280 − 36 − 380 = 864                  queue card: 380 (slide_over width)
```

- **Art**: from embedded tags or the folder (`cover.jpg`, `folder.jpg`). Size = min(360, stage
  card height − 300); on 1920 × 1080 it is 480. Missing art: `track` square with a `disc-3`
  glyph at 48 in `text_muted`, and the asset's dominant colour if any.
- **Progress**: [scrubber](scrubber.md) (no thumbnails; a waveform variant is an open
  question). 480 wide max.
- **Transport**: shuffle, previous, play (44 primary), next, repeat (off / all / one with
  `repeat-1`). Volume + favourite in a row under it.
- **Queue card**: kit `side_panel` list rows (40 px art + `ROW_TITLE` + `META`, duration in
  mono `META`, drag handle `grip-vertical` on hover). Current row: `accent_soft` +
  `widget_e::CURRENT_BAR` 3 × 16 `accent` bar at the start edge.
- Below 1100 px window width, the queue card becomes a toggle (`list-music` button) that opens
  it as a slide-over.

## Kit primitives

`floating_card` ×2 on `pane`, `side_panel` rows, `icon_button`, `slider` (volume), `chip`, `grip`,
`scroll`, `focus`. Uses theme colours (not forced dark: this is a library-like screen).

## States

| State | Look |
|---|---|
| Rest | As anatomy. |
| Hover | Queue rows: `hover` wash, `⋯` row menu + drag handle. |
| Pressed | Kit inset edge on buttons. |
| Focused | Kit shade. A queue row has a focus shade over the whole row. |
| Disabled | Previous at the queue start with repeat off: dimmed. |
| Loading | Next track loading: the art cross-fades (`CROSSFADE` 160 ms) when the new art is ready; text updates at once. Gapless: no loading state between tracks. |
| Error | Unplayable track: the row gets a `WARN` `alert` glyph and is skipped automatically (toast "Skipped 1 track that couldn't be played"). |
| Empty queue | [empty_state](empty_state.md): "Nothing playing", "Open music" (Ctrl+O) + "Go to Music". |
| Dragging a row | Row lifted: `Material::Held` edge, `DRAG_SCALE`. An insertion line 2 px `accent` shows between rows. |

## Keyboard

Player keys (§10.3): Space, ←/→ seek 5 s, J/K/L, M, ↑/↓ volume, `[ ]` speed. Plus: **N / Shift+N**
(or Ctrl+→ / Ctrl+←) next / previous track, **Alt+S** shuffle, **Alt+R** repeat cycle, **Ctrl+D**
favourite, **Q** focus the queue. (Plain S, R and F stay screenshot, rotate and fullscreen, so a
key never changes meaning between video and audio.) In the queue: ↑/↓ move, Enter plays, **Alt+↑/↓** moves the row, Del
removes it from the queue (not from disk).

## RTL

Cards mirror: queue on the **left**. Text right-aligned. Scrubber and transport glyphs do not
mirror; transport order stays shuffle ⏮ ▶ ⏭ repeat (the tape-direction cluster). The drag
handle is on the end (left) side.

## Motion

Art change: `CROSSFADE` 160 ms. Queue reorder: rows move with `GLIDE` 200 ms. Reduced motion:
instant.

## Accessibility

The title and artist are announced on track change (polite). The queue is a list with position
"3 of 24".

## Open questions

1. A waveform progress (`cache/waveforms/`) instead of the plain rail? Proposed: Phase 2 later;
   PR 1 renders the plain rail.
2. A blurred art backdrop behind the stage (very common)? It conflicts with "no glass". Proposed:
   no; use the art's dominant colour at 12 % over `widget` as the stage card's fill instead.

## Implemented (review PR 1)

`crates/lucidra-kit/src/now_playing.rs`: `stage`, `stage_card` (open question 2 as proposed: the
art's colour at `ART_TINT` 12 % over the card), `queue`, `queue_toggle`, `cards`. Gallery:
`now_playing`, `now_playing_stage`. Differences:

- The queue header has only `⋯`: shuffle and repeat live in the stage's transport, not twice.
- A row leads with its number (mono `META`); the playing row shows an `accent` `audio-lines`
  glyph and its title in `accent`, on `accent_soft` with the start bar.
- In an Arabic UI an English title is shaped left to right but lines up with the row's start
  (right), next to its art: aligned to its own start it floated away from the art.
- Under the transport: favourite at the start, volume (+ 96 px slider) at the end, 480 wide.
- Narrow (< 1100): the `list-music` toggle sits at the stage card's top end.

## Docked bar (audio player PR)

`now_playing::dock(Dock, on)`: the canvas `LibraryMusic.dc.html` bar (76 high, 12 px from the
content card's sides and bottom, radius 16): art 48 (corner 6), title (`CARD_HEADING`) over
`artist · album` (`NOTE`, 200 wide), the transport (34 px round actions, the 44 px play) over the
progress (the scrubber's thin form between `META` timecodes, at most 440 wide), then the volume
glyph, an 80 px slider, the queue (`list-music`) and "Open now playing" (`maximize-2`). The
canvas' Lyrics button is left out (no lyrics feature). A queue row that could not be played
shows the `alert` glyph in `WARN` in place of its number. Gallery: `now_playing_dock`.
