# mini_player

## Purpose

A small floating window for **picture-in-picture video** and a **compact audio player**. It is
resizable (video), always on top (option, default on), snaps to screen corners, and returns to
the full Player with one action. PLAN §2 Phase 2.

## Anatomy

```
Video PiP (default 400 × 225, 16:9 of the video; radius WINDOW 16; 1 px rim)
╭──────────────────────────────────────────╮
│ ░SCRIM_TOP░                    (⤢)(✕)    │  back to player · close (34 round, on GLASS)
│                                          │
│          video (fills, letterboxed)       │
│              ( ⏮ ) (▶) ( ⏭ )            │  centre transport on GLASS circles, shown on hover
│ ░SCRIM_BOTTOM░                           │
│ ━━━━━━━━━━━━━━●───────────────────────── │  thin scrubber: 3 px rail at the very bottom,
╰──────────────────────────────────────────╯  hover → 6 px + timecode pill

Audio (fixed 360 × 88; radius 16; floating_card look, Sapphire chrome in both themes)
╭────────────────────────────────────────────╮
│ ┌──────┐ Song title (ROW_TITLE)     (⏮)(▶)(⏭) │
│ │ art  │ Artist · Album (META)            (⤢) │
│ │ 64   │ ━━━━━━━━━●──────────── 1:12 / 3:40 │
│ └──────┘                                    │
╰────────────────────────────────────────────╯
```

## Kit primitives

`floating_card` (audio body), `icon_button` (34 round; the centre play is 44 `CONTROL_PRIMARY`
in video), `surface::hint` on `GLASS` for buttons over video, [scrubber](scrubber.md) thin form,
`motion::DOCK` (corner snap), `motion::DRAG_SCALE` (picked up), `Material::Held` (accent edge
while dragged). Window: a separate iced window (undecorated, transparent corners).

## Sizes and tokens

| Part | Value |
|---|---|
| Video default | 400 wide, height by aspect (min 160 × 90, max 50 % of the screen's width) |
| Audio | 360 × 88 fixed |
| Corner inset | 16 from the work area's edges (taskbar excluded) |
| Snap | On release within 48 px of a corner → glide to the corner (`DOCK` 240 ms `Standard`). Elsewhere it stays where dropped. |
| Resize | Edges and corners, 8 px grab zone, keeps the aspect ratio. |
| Chrome | Sapphire colours in both themes (`media::CHROME_DARK`). Auto-hides after 2 s; the scrubber hides with it. |

## States

| State | Look |
|---|---|
| Rest (playing) | Video only (chrome hidden). Audio: always shows its body (no auto-hide; nothing to hide behind). |
| Hover | Scrims + buttons + scrubber (`CHROME_IN`). Cursor normal. |
| Pressed (drag on video) | Window moves; scale `DRAG_SCALE` 1.012; edge `accent` (`Material::Held`). Single click toggles play only if the pointer did not move > 3 px. |
| Focused | The window has keyboard focus: the media keys act on it. Focused buttons: kit shade. |
| Paused | Centre play button stays shown (no auto-hide). |
| Disabled | Next / previous dimmed at the playlist ends. |
| Loading | Between items: the last frame stays; the logo spinner (24) appears at the centre after 400 ms. |
| Error | The video area shows an `alert` glyph + "Can't play this file" (NOTE, white on GLASS). Buttons: Back to player (where the full error card is), Close. |
| Always-on-top off | Same look. The setting is in the `⋯` menu of the full Player and Settings → Player. |

## Keyboard

All Player keys (§10.3) work while the mini player has focus. **P** or **Esc** = back to the full
Player (at the same position; the mini window closes). **Ctrl+W** closes (playback stops,
position saved). **Arrows with Alt**: move the window to the corner in that direction (keyboard
alternative to dragging). Tab walks back-to-player → close → previous → play → next → scrubber.

## RTL

The top buttons mirror (close at the top **left**). Transport and scrubber do not mirror
(spec §6.2). The audio body mirrors: art on the right, text right-aligned, transport cluster at
the left keeping its internal order ⏮ ▶ ⏭.

## Motion

Enter PiP: the full Player window closes and the mini window opens at its last corner with
`OPEN` (opacity + scale 0.93→1, 210 ms). There is no morph between windows (separate OS windows;
a cross-window morph is not reliable on Wayland). Snap: `DOCK`. Chrome: 150 / 200 fades. Reduced
motion: all instant.

## Accessibility

The window title is the media title ("Lucidra — Episode 3"). It stays in the task switcher (so a
keyboard user can reach it with Alt+Tab).

## Platform notes

Always-on-top: Windows OK; X11 OK; **Wayland has no client-side always-on-top** (compositor
decides). Show "Keep on top isn't available on this desktop" in the menu, disabled, there
(PLAN §13 risk). macOS: floating window level.

## Open questions

1. Separate OS window (proposed: necessary to float over other apps) vs an in-window mini
   overlay when Lucidra's main window stays open? Proposed: OS window only.
2. Audio mini player: always-on-top by default too? Proposed: off for audio, on for video.

## Implemented (review PR 1)

`crates/lucidra-kit/src/mini_player.rs`: `video(Video, on)` and `audio(Audio, on)`, both always
dark (`media::chrome_dark`). Gallery: `mini_player`, `mini_player_audio`. Differences:

- Over video the scrims are shorter than the window-size tokens (72 top, 88 bottom; same
  strengths) and follow the window's corners (`media::scrim_edge`).
- Back to the player is `maximize-2` (⤢); its tooltip says "Back to player · P".
- Audio body: title and byline with the transport (previous, a 34 px accent play —
  `media::primary_button_sized`, 44 does not fit two text lines — next) on the first line; the
  thin progress, `1:12 / 3:40` (mono) and a 22 px quiet back-to-player button on the second.
- Frames and art are rounded with `image::border_radius` (drawn by the GPU renderer; the
  headless one ignores it, so the design renders pre-round their mock frames).
