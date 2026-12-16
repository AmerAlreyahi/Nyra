# Flow 1 — Open a file → view → next

Goal: a photo opened from the file manager is visible within 150 ms (PLAN §2), and the next
one appears with no visible load (≤ 16 ms, neighbours preloaded).

Screens: **Viewer** (chrome shown → hidden), **Viewer / error**, **Viewer / unsupported**.
Components: [floating_toolbar](../components/floating_toolbar.md),
[info_panel](../components/info_panel.md), [empty_state](../components/empty_state.md).

```mermaid
flowchart TD
  A[User double-clicks IMG_2041.HEIC in Explorer/Files] --> B{Lucidra running?}
  B -- yes --> C[Path forwarded to running instance over local socket]
  B -- no --> D[Cold start: window painted ≤ 300 ms]
  C --> E[Viewer window focused / opened]
  D --> E
  E --> F[Stage shows embedded preview or placeholder at final aspect]
  F --> G[Full-res decoded off the UI thread → replaces preview, no shift]
  G --> H[Chrome visible; idle 2 s → chrome + cursor fade out]
  H --> I[User presses → / clicks ›]
  I --> J{Neighbour decoded?}
  J -- yes --> K[Swap instantly, ±2 preload window moves]
  J -- no, fast flicking --> L[Show its preview/thumbnail at once; full-res when ready; stale jobs cancelled]
  K --> I
  L --> I
  F -. decode fails .-> X[Error card in stage: Can't open this image]
  E -. unsupported type .-> Y[Unsupported card: Open with… / Show in folder]
```

## Steps

| # | Screen | User action | System response |
|---|---|---|---|
| 1 | (OS file manager) | Opens `IMG_2041.HEIC` with Lucidra (double-click, Open with, drag onto the window, `lucidra path` CLI) | Single-instance check. If running: the path is forwarded and the existing Viewer window is raised (or a new one opens, per setting). |
| 2 | Viewer (loading) | — | The window paints with the stage colour and a **placeholder at the image's aspect** (read from the header in the first ms). The toolbar is visible, with the zoom readout `—`. Title pill: file name + `3 / 128` (sibling position, natural sort, current folder). |
| 3 | Viewer | — | The embedded preview or a fast downscaled decode appears (≤ 150 ms target), then full-res replaces it in place. Neighbours ±2 start decoding at low priority. |
| 4 | Viewer (chrome hidden) | Does nothing for 2 s | Toolbar, top bar and cursor fade out (200 ms). The image fills the window. |
| 5 | Viewer | Moves the mouse | Chrome fades in (150 ms). |
| 6 | Viewer | Presses **→** (RTL: **←**) or clicks the `›` edge button, or swipes | The next image appears at once (already decoded). Title pill `4 / 128`. The zoom mode (fit) is kept; a custom zoom resets to fit (setting: "Keep zoom between images", off by default). |
| 7 | Viewer | Holds → (auto-repeat) | Each step shows the best available level at once (thumbnail → preview); full-res only for the image it stops on. Cancelled jobs never block. |
| 8 | Viewer | Presses **End** at 128 / 128 then → | Wraps to 1 / 128 with a toast "Back to the first photo" (setting: wrap on/off; off = → disabled at the end). |
| 9 | Viewer | Presses **I** | The info panel slides in (see component). |
| 10 | Viewer | Presses **Esc** | Closes the panel; a second Esc leaves fullscreen; a third does nothing (the Viewer never closes on Esc, to avoid accidental loss; Ctrl+W closes). |

## Edge cases

| Case | Behaviour |
|---|---|
| Decode error (corrupt file) | Stage shows the kit `error_card`: `alert` icon, "Can't open this image", cause in `text_sub` ("The file is damaged or incomplete"), buttons **Show in folder**, **Open with…**. → / ← still work; the toolbar stays visible. |
| Unsupported format | Same card, headline "Lucidra can't show .xyz files yet". |
| Huge image (100 MP+) | Tiles stream in at the needed zoom level; the preview shows at once. No spinner. |
| The file is deleted or moved while shown | The image stays in memory; a `WARN` toast "This file was moved or deleted"; → skips it. |
| Folder on an offline drive / network share drops | The current image stays; neighbours not yet loaded show the `unplug` placeholder with "'NAS' is not reachable"; Retry. |
| Opening a video | Routes to the Player (flow 2) in the same window. |
| Opening a folder | Opens the first image in natural order. |
| Permission denied | Error card "Lucidra doesn't have permission to read this file" + Show in folder. |
| Empty folder siblings (single file) | Prev/next buttons hidden; counter hidden. |

## Keyboard path

`Enter` in the file manager → Lucidra opens → `→ → →` (browse) → `I` (info) → `Tab` (into the
panel) → `Esc` → `F` (fullscreen) → `Esc` → `Ctrl+W`. No mouse needed. RTL: `← ← ←` browses
forward.
