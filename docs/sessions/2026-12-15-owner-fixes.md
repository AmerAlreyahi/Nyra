# 2026-12-15 — owner fixes (branch `claude/owner-fixes-1215`)

From `claude/sleepy-cannon-e4uhiu` (11d58e53). One commit per fix.

1. **Song sheet floats.** `view/song.rs` padded the stage by `PANEL_W + EDGE` while the panel was open.
   Removed; the stage keeps the whole window. The video Player's sheet already floats (`panel_layer`,
   with the narrow sheet path). Test `owner_2026_12_15_song_panel_floats_over_the_stage` (every pixel clear of
   the sheet is identical open and closed; Up next and Info; LTR/RTL; 1280 and 720 wide); fails without the fix.
2. **Recently played frozen.** `app/recent.rs`: `recent_view` is a clone of the saved list taken at the first
   update of a Music visit; `recent_shown()` feeds the page, the covers, the click index and the cover asks.
   Thawed by `arrived()` (any page change) and by a new catalog generation. No other "Recently" shelf changes
   while shown (Recently added is the catalog's). Test in `app_tests.rs`.
3. **Search field centred.** `BODY_TOP` (10) is added above the field: 11 px above, 11 below (maximised, any
   theme/direction; before: 6 / 16). `tests/search_bar.rs` measures it on the render.
4. **One-click dropdown switch.** `popover::catch` replaces the three outside-press layers; the Music chips pass
   the other chips' anchors. Own chip only closes. Kit test + `music_filters` test (real view click).
5. **Floating video widget.** See `docs/STATUS.md`. `float_player::card_for` sizes the card from the film's
   aspect (rotation applied via `Frames::display`; 16:9 until known; portrait capped at 1.6 x the 16:9 card or
   55 % of the window, never below the 16:9 card). Drag slop is now 4 px for the pill too (`DRAG_SLOP`).
   Row extra `CARD_EXTRA` = 14 - 5 = 9 px under the card's line (the pill is unchanged).

6. **Songs header (board B)** and **song view M1+M2** (boards cherry-picked from 5788cb21).
   `SongsSort::cycle_words`, `Music::SortWords`; the header aligns by the rows' own constants.
   Song view: `view/song.rs` `wide_layout` (>= `SONG_WIDE` 1000 px) puts `view::current::column` (tabs +
   body, shared with the floating `panel`) beside the cover; `State::sheet_open()` is the floating sheet
   (video, or a narrow song) and `song_wide()` the layout switch. The backdrop is a translucent 160 deg
   gradient of the cover's mean colour (`RowArt::tint`, computed once per track by the cover worker): no
   per-frame work. ponytail: one hue in three tones. Item 1's song float test now covers the narrow sheet;
   the wide test checks the tabs never move the cover.

Left as it was: the music pill, glass, snapshots, crossfade, Settings > About, the Player's menu, Up next order.
