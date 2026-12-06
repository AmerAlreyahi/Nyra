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
OpenCircle-style pop-over under the field. The owner chose the **in-card results** on 2026-12-06
("search should show only in the left side, not overlapping the right card"; the pop-over built
first was not approved): while the field holds a query, a "Results" head, the hits (icon tile, title
with the match in the accent — two lines at most, then "…" —, page below), a hairline and "Enter
opens · Esc clears" + the count replace the page list inside the same 240 px card, scrolling there
if they overflow; About stays at the foot; nothing is drawn over the right card. Clearing the query
(✕ or Esc) brings the page list back. Source: `design/canvas/SettingsIdea2-Search-InCard.dc.html`.
