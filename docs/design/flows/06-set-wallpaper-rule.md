# Flow 6 — Set a wallpaper rule

Screens: **Organise / wallpaper manager** (monitor layout + per-monitor rule card),
**Wallpaper / unsupported desktop**. Also the quick path from the **Viewer** ("Set as wallpaper").
Phase 4 (rendered in review PR 2). Components: [media_grid](../components/media_grid.md)
(preview strip), [filter_bar](../components/filter_bar.md) (query field),
[empty_state](../components/empty_state.md).

```mermaid
flowchart TD
  A[Sidebar › Organise › Wallpaper] --> B{Desktop supported?}
  B -- no --> U[Card: Wallpaper rules aren't available on this desktop yet · which DEs work · Set once instead]
  B -- yes --> C[Monitor layout: real arrangement, each monitor tile shows current wallpaper + its ratio 32:9]
  C --> D[User selects monitor 'DELL U4924 · 5120×1440']
  D --> E[Rule card: Source query/smart album · Aspect match on · Change every 30 min · Shuffle · Fit Fill]
  E --> F[Preview strip shows matching images ranked by aspect fit · count 342]
  F --> G{Enough matches?}
  G -- 0 --> G0[Inline: No images match this monitor's shape · Turn off aspect match / Pick another source]
  G -- yes --> H[Save rule · applies now · toast 'Wallpaper set on DELL U4924']
  H --> I[Rotation timer runs while Lucidra or its tray icon runs · 'Start with system' offer]
```

## Steps

| # | Screen | User action | System response |
|---|---|---|---|
| 1 | Organise / wallpaper | Opens **Wallpaper** | Top: the monitors drawn to scale in their real arrangement (never mirrored, spec §6.2), each tile a mini of its current wallpaper with name, resolution and ratio chip (`32:9`). Primary marked. |
| 2 | Wallpaper | Clicks (or arrows + Enter) a monitor | The monitor tile gets `SELECT_RING`; below, its **rule card** (floating card): Source (smart album dropdown or a query field with autocomplete: default `is:ultrawide` for ratio ≥ 2.2 monitors, `orient:landscape` otherwise), **Match monitor shape** (switch, on: ratio within ±10 %), **Change every** (dropdown: Off, 5 min, 30 min, 1 h, 1 day, at login), **Shuffle** (switch), **Fit** (segmented: Fill · Fit · Stretch · Centre · Span (only when supported)). |
| 3 | Wallpaper | Adjusts source | The preview strip (one row of the [media_grid](../components/media_grid.md), tiles at the monitor's aspect) shows matches ranked by aspect fit; count "342 match". |
| 4 | Wallpaper | **Save rule** (accent) | Rule stored (`wallpaper_rules` + change_log); the first image is applied at once; toast "Wallpaper set on DELL U4924 · Undo" (Undo restores the previous wallpaper file path). |
| 5 | Wallpaper | — (first rule only) | Inline note under the card: "Rotation runs while Lucidra is open. **Keep running in the tray** / **Start with system**" (off by default; PLAN Phase 4). |
| 6 | Viewer (quick path) | `⋯` → **Set as wallpaper** → submenu: This monitor · All monitors · Choose… | Applies once (no rule). If the image's shape differs a lot from the monitor (> 25 %), the submenu shows "Will be cropped" with the fit used. |

## Edge cases

| Case | Behaviour |
|---|---|
| Unsupported desktop (unknown Wayland compositor, no `swww`/`swaybg`) | Card: "Wallpaper rules aren't available on this desktop" + what is supported (list per DE from `docs/platform-status.md`) + **Set once** if a single-image method exists. Never crashes (PLAN Phase 4). |
| GNOME (one image for all monitors) | Per-monitor tiles are merged into one "All monitors" tile with a note "GNOME uses one wallpaper for every screen"; Span offered. |
| Monitor disconnected | Its rule is kept, shown greyed "Not connected", resumes when the same monitor ID returns. |
| Source has 0 matches | Inline `WARN` line in the card + two fixes; Save disabled. |
| Source on an offline drive | Rotation skips unavailable files; if none are available, keeps the current wallpaper and shows a `WARN` dot on the monitor tile with the reason. |
| Image fails to set (OS error) | Toast "Couldn't set the wallpaper on DELL U4924" + **Details**; the rule stays. |
| Many monitors (4+) | The layout scales to fit 1280 × 800 with a 120 px minimum tile width; scrolls horizontally only if needed. |

## Keyboard path

`Tab` into the monitor layout → `←/→` between monitors (visual order, not mirrored) → `Enter` →
`Tab` through Source (`/` focuses the query field; autocomplete as in flow 4) → Match shape
(`Space`) → Change every (`Enter`, `↓`, `Enter`) → Fit (arrows) → `Ctrl+Enter` = Save rule.
