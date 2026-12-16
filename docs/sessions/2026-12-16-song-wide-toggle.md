# 2026-12-16 song view: wide group centred, Up next toggles the column

Owner: on a ~2000 px window the cover sat at the far left and the Up next list stretched to the right edge; pressing Up next again should show the cover alone.

## Done
- `view/song.rs`: wide + column open = one group (cover block `side + 100`, then the column, `COLUMN_W` 520 enforced as the group's `max_width`), centred in the window. At 1280 x 800 this is 120..1160, the same as before (LTR goldens byte-identical to the approved ones).
- Wide + column closed (`settings.player.panel == false`): the cover, title and byline alone, centred, at the wide cover size.
- `app/current_item.rs` `ShowTab`: one rule for wide and narrow (same tab closes, closed opens on it, other tab switches); `shown_tab` follows the panel flag. No animation added: an instant switch.
- RTL fix found on the way: the art column was shrink-width, so in RTL the art sat at the block's outer side with no gap to the column; it is now full width and aligned to the start (mirrors LTR).

## Tests
`ac_swt_1_...`, `ac_swt_2_...`, `ac_swt_3_...`, `ac_swt_4_goldens_...` in `crates/lucidra-app/tests/shell.rs`. Goldens: `shell-fp-song-wide-{open,closed}-*` at 1920 x 1080.

## Differences from the boards (1280 x 800)
- LTR open: none (pixel-identical to the previous approved goldens). RTL open: the art moves to the column's side of its block (mirror of LTR), as the LTR board mirrored.
- The remembered flag is off by default, so a first-ever wide song view starts cover-only (before: the column always showed). Decision for the owner: default it to open?
- Existing board goldens (`fp-song`, `fp-song-info`) now set the panel open explicitly. `fp-song-no-art` and `now-playing-missing` are closed/failed views: the Up next button no longer lights.

## Follow-up (owner: "the cover is not at the same level in both pictures")
- The cover block (cover, title, byline) is now centred on the window's height in the wide view, open or closed (open: its room is padded off-centre, the difference is given back), so the cover has the same y in both states; only x changes. The column keeps its placement and height. Test: `ac_swt_5_cover_is_at_the_same_height_open_and_closed` (1920x1080 and 1280x800, LTR and RTL).
- Difference from `SongView-Approved-M12-UpNext` at 1280 x 800: the cover's top is now y=159 (board: 150), 9 px lower, because it is centred (the block is 482 px tall in 800) instead of pinned at 140 + 10. The column and x positions are unchanged. Owner approves or asks to pin it back.
