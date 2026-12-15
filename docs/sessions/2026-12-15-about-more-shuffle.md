# 2026-12-15 — About board, ⋯ on the wide Player bar, Up next in shuffle order

Branch `claude/about-more-shuffle` (from `claude/sleepy-cannon-e4uhiu`), three commits, one per item.
Spec: `docs/specs/about-more-shuffle.md`.

## About (AC-ABOUT-1..6)
- Read `design/canvas/SettingsAbout-Approved-B1-2.dc.html` and built its sizes: logo 120 in a 200 box
  (glow peak 18 %, radius 92 px = 65 % of the box's half diagonal, name 8 px up into the box),
  name 36 / 700, tagline 15, pills 12 px 4 x 12, links 14 with 16 px stroke icons, creator chip.
- `lucidra_kit::glow` (new): neither renderer has a radial gradient, so 24 stacked discs whose alphas
  are solved so the pile-up equals the gradient (test: within 1e-5). 24 quads, nothing per frame.
- Avatar: `ffmpeg` scaled the owner's 400 px JPEG to 96 / 192 px and masked it round (anti-aliased
  alpha): 20 KB / 55-69 KB. Picked by device scale (36 px x scale > 96 -> the 192). Ring: `chip::avatar_ring`
  (2 px gap in the card colour, 2 px accent), rewritten from its unused variant A.
- Icons `code`, `file-text` added to the lucide subset (`subset.sh` re-run with lucide-static 0.469.0;
  the font file and the kit's icon-sheet goldens changed).
- Licence and Credits are closed on opening; a search hit on either opens it (`open_hit`).
- Not exact: the board's -0.02em on the name (iced has no tracking); GPL-3.0 pill is Cargo's id less
  "-or-later". The handle is bidi-isolated so Arabic keeps `@` first.
- Old strings removed (about_privacy, about_made, about_profile, view/hide_licence); EN + AR added.

## ⋯ on the wide bar (AC-MORE-1..2)
- `end_cluster` builds one `more` button used by both bars; wide order: ... Up next, ⌄, ⋯, ×.
  `menu_layer` hangs More and Video size from it; `title_room` counts the extra button.
- Test clicks the bar's end for `Menu::More` (fails with the button removed: checked).

## Up next in play order (AC-SHUF-1..3)
- `lucidra_player::Queue`: `rows`, `item_at_row`, `row_of`, `current_row`, `row_items`, `move_row`.
  Shuffle on: row 0 = the playing song, rows = the play order from it. Off: identity.
- `player/keys.rs` (row, Enter, Del, play next, move, Down/Up, shuffle toggle), `player/play.rs`
  (the focus follows its song when Next moves the rows), `player/art.rs`, `view/player.rs`, the
  right-click menu (`Place::QueueRow` now holds the song) all go row -> song through the queue.
- Tests: 20 seeds for "second row = what Next plays", remove / play / play next / move / Enter,
  the drawn order of the panel.

## Open
- Repeat all: the wrap-around after the last shuffled row is not shown (ponytail).
- Played songs are hidden from the shuffled list (history); a played song cannot be clicked there.
- The shared `lucide-subset.ttf` changed: branches that also add icons will conflict on the binary;
  re-run `subset.sh` on the merged list.
