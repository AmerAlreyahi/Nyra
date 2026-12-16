# Flow 2 — Play a video → picture in picture → back

Screens: **Player** (controls shown / hidden / paused), **Player / resume prompt**,
**Mini player**. Components: [floating_toolbar](../components/floating_toolbar.md),
[scrubber](../components/scrubber.md), [mini_player](../components/mini_player.md).

```mermaid
flowchart TD
  A[Open movie.mkv: file manager, Library tile, Ctrl+O] --> B{Saved position > 30 s and < 95 %?}
  B -- yes, setting Ask --> C[Resume card over the first frame: Resume 0:41:07 / Start over]
  B -- yes, setting Auto --> D[Seek to saved position, toast 'Resumed at 0:41:07 · Start over']
  B -- no --> E[Play from start]
  C --> E2[Playing]
  D --> E2
  E --> E2
  E2 --> F[Controls hide after 2 s, cursor hides]
  F --> G[User presses P / clicks PiP]
  G --> H[Full Player window closes · mini window opens at last corner, keeps playing, no gap]
  H --> I[User works in other apps; mini stays on top]
  I --> J[User presses P / Esc or clicks ⤢]
  J --> K[Full Player reopens at its last size, same position, controls shown 2 s]
  E2 -. file cannot play .-> X[Error card: Can't play this video · Open with system player · Retry]
  H -. Wayland: no always-on-top .-> W[Mini opens normally; menu shows 'Keep on top isn't available here']
```

## Steps

| # | Screen | User action | System response |
|---|---|---|---|
| 1 | Library / file manager | Opens `movie.mkv` | Player opens; stage black; the first frame ≤ 400 ms (PLAN §2). Controls card visible. Sleep is inhibited while playing. |
| 2 | Player / resume prompt | — (if a saved position exists and the setting is Ask) | A small floating card centred over the first frame: "Resume from 0:41:07?" **Resume** (Enter, accent) / **Start over** (Quiet). Auto-dismisses as Resume after 8 s (shown as a 2 px countdown line along the card's bottom; reduced motion: static text "Resuming in 8 s"). |
| 3 | Player | — | Playing. After 2 s idle: controls, scrim and cursor fade out. Subtitles drop back to their low position. |
| 4 | Player | Presses **C** | Subtitle menu opens upward from CC (tracks, Off, Load file…, Delay, Size). Controls stay locked visible while it is open. |
| 5 | Player | Presses **P** (or clicks PiP) | The mini player window opens at its last corner (default: bottom end, 16 px inset), the full window closes. Playback continues with no gap (same mpv instance, the render target moves). |
| 6 | Mini player | Hovers | Scrims, back/close, transport and the thin scrubber fade in. |
| 7 | Mini player | Drags to near the top-start corner | It follows the pointer, scale 1.012, accent edge; on release within 48 px, it glides to the corner (240 ms). |
| 8 | Mini player | Presses **P** / **Esc** / clicks ⤢ | The full Player reopens at its saved size and monitor, at the same position. Controls are shown for 2 s. |
| 9 | Player | Presses **Ctrl+W** or the video ends | Position saved (or marked watched if ≥ 95 %). If a playlist/folder continues: next item auto-plays after a 5 s "Up next" card (Cancel / Play now). |

## Edge cases

| Case | Behaviour |
|---|---|
| Unplayable codec / damaged file | Error card in the stage: "Can't play this video", cause ("No decoder for this format"), **Open with system player**, **Retry**. Controls stay. |
| GPU export path fails mid-session | Silent switch to the fallback render path (PLAN §4.3); a one-time toast "Using compatibility video mode". |
| Drive disconnects during playback | Playback stops at the buffered end; the Player shows "'Media-HDD' was disconnected" with **Retry**; position saved. |
| Network stream stalls | Buffered range stops growing; after 2 s a small spinner (logo, 24) in the centre; never a modal. |
| Always-on-top unsupported (Wayland) | Mini player opens normally; the menu item is disabled with the reason. |
| Second video opened while mini player is up | Replaces the mini player's media (setting: or opens the full Player). |
| Audio-only file | Opens in Now playing, not the video Player; P opens the audio mini player. |
| Pausing in mini | The centre play button stays visible (no auto-hide while paused). |

## Keyboard path

`Ctrl+O` → choose file → `Enter` (Resume) → `Space` (pause) → `→ → →` (seek +15 s, scrubber
row shows alone for 1 s) → `C` → `↓` `Enter` (pick subtitle track) → `P` (PiP) → `Alt+Tab` to
another app and back → `P` (back to the full Player) → `F` → `Esc` → `Ctrl+W`. RTL: identical
keys (the timeline is never mirrored).
