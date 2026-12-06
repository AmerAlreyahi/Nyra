# 0007 — Settings layout: Twin cards in one frame, search in the left card

- Status: accepted by the owner, 2026-12-06 (concept 2 of five; canvas page "Settings")
- Source: `design/canvas/SettingsIdea2-TwinCards*.dc.html`, search states `SettingsIdea2-Search-*.dc.html`

## Decision

Settings is a floating dialog centred over the app (Ctrl+,, Esc closes, focus trapped and restored):
one rounded outer frame (radius 24, pane fill, 1 px rim, 12 px padding) holding two cards 12 px apart,
mirroring the main window:

- **Left card (240 px):** "Settings" title, the **search field directly under it**, the grouped page
  list (App: General, Appearance · Library: Library, Sources · Playback: Viewer, Player ·
  System: Shortcuts, Network & privacy), About + version at the bottom.
- **Right card:** the selected page only (title, one-line lead, sections separated by spacing and one
  hairline — no boxed section cards), close ✕ in its corner.
- Background: the app behind darkened to ~93 %, no readable media.
- One selection language: accent outline + small check.
- Appearance follows OpenCircle's logic (mode + one colour theme per mode, 12 themes).

Search results (OpenCircle behaviour: match highlighted, page shown, Enter opens, ↑↓ move, Esc
clears): two drawn options — results in the left card replacing the page list, or an
OpenCircle-style pop-over under the field. The owner approved the design on 2026-12-06; the **pop-over** (identical to OpenCircle) is
implemented. The in-card variant stays on the canvas as the alternative.
