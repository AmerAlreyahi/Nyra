# Feature spec: right-click menus, first PR (CTX)

Source of behaviour: flow 7 rev 2 (`docs/design/flows/context-menus.md`), the component
(`docs/design/components/context-menu.md`), the board `design/canvas/ContextMenus.dc.html` /
`context-menus.png`, motion (`docs/design/motion.md`) and the owner's decisions of 2026-12-07
(`docs/design/owner-decisions-2026-12-07.md`): rows for features not built yet are **hidden**, not
dimmed; "Open with…" is **one row** (the OS default app); glass follows the theme; no tooltips on
familiar controls; motion retuned to `motion.md`.

Code: kit `crates/lucidra-kit/src/context_menu.rs` (areas, layer, rows, card, placement);
app `crates/lucidra-app/src/context.rs` (places, the vocabulary, rows, keys) and
`crates/lucidra-app/src/view/context.rs` (the layer); actions in `app.rs` (`ctx_msg`, `ctx_act`,
`ctx_text`).

## Places and rows shipped

Every row has the shared vocabulary's label, key and icon (flow §1.2). Groups in the fixed order
(§1.1), a hairline between groups.

| Place | Rows today | Face |
|---|---|---|
| Video stage (expanded Player) | Pause / Play · ─ · Speed ▸ · Audio ▸ (only with audio tracks) · Subtitles ▸ · Full screen ✓ · ─ · Open file… | Player chrome glass (dark in both themes) |
| Viewer photo | Actual size (dimmed at 100 %, fitted or set) · Fit to window (dimmed when fitted) · Full screen ✓ · ─ · Show in folder · Open with… · ─ · Info ✓ | chrome glass, theme face |
| Viewer error card | Show in folder (none for a missing file) | chrome glass |
| Grid tile (Timeline, folder grid) | Open (video / audio: Play) · ─ · Show in folder · Open with… (both dimmed on an offline root) | flat card |
| Folder row (Folders tree) | Open · ─ · Show in folder | flat card |
| Root (its heading or its own row) | Open · ─ · Rescan · ─ · Show in folder · ─ · Remove folder from library… (asks first, naming the folder's path; Rescan and Show in folder dimmed when offline) | flat card |
| Queue row | Play · Play next · ─ · Remove from queue | flat card |
| Floating player | Pause / Play · Previous · Next (song) · ─ · Go to Now playing | flat card |
| Sidebar entry | Timeline, Folders: Add folder… · ─ · Collapse sidebar; others: Collapse sidebar; Settings: none | flat card |
| Text fields (title-bar search, Settings search) | Cut · Copy (dimmed with no selection) · Paste · ─ · Select all | flat card |

Speed ▸ / Audio ▸ / Subtitles ▸ open the Player's own choices (the same rows as its speed /
audio / subtitle menus, the current one marked; Subtitles has Off and Load file…).

## Acceptance criteria

Budgets: PLAN.md §2 (next frame ≤ 16 ms, idle CPU ~0 %), no UI-thread blocking.

- **AC-CTX-1 Places.** Given a place in the table above, when it is right-clicked (Windows: on
  release; macOS / Linux: on press; macOS: Ctrl+click too), or gets Shift+F10 / the Menu key while
  it has the keyboard focus, then its menu opens with exactly the rows above in the group order,
  dimmed rows inert. Given a place has no row today (an empty queue), then no menu opens.
- **AC-CTX-2 One vocabulary.** Given any menu, then an action's label (EN and AR), key hint and
  icon are the flow's §1.2 ones and the same in every place; labels are fixed strings (no file
  names); hints stay Latin in Arabic.
- **AC-CTX-3 Targeting, no mode change, safety.** Given a right-click on an item, then the menu
  acts on that one item (a tile wears the board's 2 px accent ring while its menu is open), no
  page, Viewer, zoom, playback or mode changes by opening; a second right-click elsewhere closes
  the menu and opens the new place's menu at the pointer (two never stack); the wheel does not
  reach the page under an open menu. The rows follow the state while the menu is open (Pause
  turns Play when the film ends, Fit to window turns on after a zoom), and a catalog reload
  keeps the menu on its item (by its id) or folder (by its path). "Remove folder from library…" asks first and removes no file; no row deletes
  or rewrites a file; no row makes a network call.
- **AC-CTX-4 Look.** Given the four goldens (Daylight + Sapphire × LTR + RTL), then each menu
  matches the board: rows 34 px, icon 16, label 13, hint 10.5 at the end, chevron for submenus,
  hairlines between groups, plain ink everywhere (no red), width 244–320 (Arabic ≥ 264),
  top-start corner at the pointer (top-right in RTL), flipped at the window's edges with an 8 px
  margin, submenus on the end side with their first row level with the parent row.
- **AC-CTX-5 Keyboard.** Given an open menu, then ↑ / ↓ move with wrapping, Home / End jump,
  letters type-to-select (the prefix resets after 600 ms, checked on the next key), → / ← open and
  close a submenu (mirrored in RTL), Enter / Space activate, Esc closes the submenu, then the menu,
  and nothing else; the page under it gets no keys. A menu opened by a key starts on its first
  row; Shift+F10 / the Menu key with nothing focused opens the shown media's menu at the window's
  middle.
- **AC-CTX-6 Cost.** Given a menu opens, then it is built from state in memory (no disk, SQLite,
  `stat` or clipboard read; Paste reads the clipboard only when picked) and the update plus the
  window's view build stay far under a frame; nothing ticks while it is open.
- **AC-CTX-7 Launches (review).** Given Open with or Show in folder, then the file is handed to the
  OS without a command line Explorer could split (Windows: `ShellExecuteW`,
  `SHOpenFolderAndSelectItems`) or as one argument never read as an option (macOS / Linux, no
  shell), on a worker thread; a failure (no opener, no app for the type, other) is said in words
  at the window's bottom with Dismiss (EN + AR), and the result never touches a menu opened since.

## AC → tests

| AC | Tests |
|---|---|
| AC-CTX-1 | `app::context::tests::ac_ctx_1_rows_keep_the_group_order`, `…ac_ctx_1_the_edit_menu_cuts_and_pastes_on_char_boundaries`; `tests/library.rs`: `ac_ctx_1_tile_menu` (golden), `ac_ctx_1_root_menu` (golden), `ac_ctx_1_search_field_menu` (golden), `ac_ctx_1_library_places_show_their_rows_in_the_group_order`, `ac_ctx_1_an_offline_tile_dims_show_in_folder_and_open_with`, `ac_ctx_1_queue_row_and_floating_player_menus`; `tests/video.rs`: `ac_ctx_1_video_stage_menu` (golden), `ac_ctx_1_video_stage_speed_submenu` (golden), `ac_ctx_1_video_stage_rows`; `tests/viewer.rs`: `ac_ctx_1_viewer_photo_menu` (golden), `ac_ctx_1_viewer_rows` |
| AC-CTX-2 | `app::context::tests::ac_ctx_2_the_vocabulary_is_the_flows_table` |
| AC-CTX-3 | `tests/library.rs`: `ac_ctx_3_a_right_click_targets_the_item_and_changes_no_mode`, `ac_ctx_3_remove_folder_from_library_asks_first`; `tests/viewer.rs`: `ac_ctx_3_viewer_menu_changes_no_mode` |
| AC-CTX-4 | the goldens above, `kit::testing::gallery::context_menu_sheet`; `kit::context_menu::tests::ac_ctx_5_*` (placement) |
| AC-CTX-5 | `kit::context_menu::tests::ac_ctx_5_a_menu_opens_from_the_pointer_toward_the_inside`, `…at_the_edges_it_flips_and_never_squashes`, `…a_submenu_opens_on_the_end_side_and_flips`, `…menu_keys_mirror_in_rtl_and_esc_is_the_hosts`; `app::context::tests::ac_ctx_5_type_to_select_resets_after_600_ms`; `tests/library.rs`: `ac_ctx_5_keys_move_select_and_close`; `tests/video.rs`: `ac_ctx_5_video_stage_keys` |
| AC-CTX-6 | `tests/library.rs`: `ac_ctx_6_opening_reads_nothing_and_fits_a_frame` |
| AC-CTX-3 (review) | `kit::context_menu::tests::ac_ctx_3_a_right_click_outside_the_menu_replaces_it`, `…ac_ctx_3_the_wheel_stays_off_the_page_while_a_menu_is_open` (widget level); `tests/library.rs::review_ctx_menus_find_their_item_and_folder_again_after_a_reload`; `tests/video.rs::review_ctx_video_rows_follow_playback`; `tests/viewer.rs::review_ctx_viewer_rows_follow_the_zoom`, `review_ctx_actual_size_dims_when_the_fitted_photo_is_at_100`; golden `library-ctx-remove-confirm` |
| AC-CTX-7 | `lucidra-platform::reveal::tests::open_default_passes_one_argument_that_is_never_an_option`, `…exit_codes_become_failures`; `tests/library.rs::review_ctx_a_launch_result_leaves_a_later_menu_and_says_a_failure`; Windows checked by `clippy --target x86_64-pc-windows-msvc` and the manual test (`a,b.png`) |

## Numbers (2026-12-07, this container, CPU only)

`ac_ctx_6`: the open message's update plus the whole window's `view` build, 50 runs over the
Timeline with the mock library: **release median 0.060 ms, worst 0.203 ms** (debug median 0.58 ms,
worst 3.8 ms) against the 16 ms frame. The GPU frame (glass over media) cannot be measured here:
it is the toolbars' per-pixel glass cost over the menu's area only (ADR 0008).

## Out of scope (rows hidden until their feature lands, owner 2026-12-07)

1. Selection mode and the selection's menu, "Move N items to Trash" (`SEL`).
2. Move to Trash, Restore, Delete permanently…, Empty Trash… (`TRASH`): no OS-trash path with a
   safe Undo on every OS yet (the `trash` crate restores on Windows and Linux only; the flow asks
   an 8 s Undo toast); owner question 2.
3. Copy (file) and Copy image (`CLIP`): iced's clipboard is text only; files and pictures need a
   new dependency (owner question 1).
4. Add tags…, Rate ▸, Rename…, Add to playlist ▸, Go to artist, Info on library items
   (`TAG`, `RATE`, `RENAME`, `PLAYLIST`, `MUSICLIB`, `INFO-LIB`).
5. Chapters ▸, Video ▸, Screenshot, Previous / Next for films (`CHAPTERS`, `VTRANSFORM`, `SHOT`,
   `PLAYLIST`).
6. The library background's View ▸ / Sort by ▸ / Add folder… menu, the queue background's Shuffle /
   Clear queue, the title bar's OS window menu: later in this feature (next PR).
7. Undo / Redo in the text menu (iced's text input has none), Delete in the text menu.
8. Long-press (touch), the scrubber's nearest-chapter right-click.

## Differences from the design (each needs the owner's OK)

1. **Flat card over the app's own surfaces** (library, sidebar, settings, the floating player,
   the queue). The board draws glass there; that needs the one-time snapshot of iced's frame (flow
   owner question 3, not decided). Over the Viewer and the Player the menu is on the real chrome
   glass. Marked `ponytail:` in `kit::context_menu::Face::Flat`.
2. **No open / close motion yet.** `motion.md` asks a 140 ms fade + 0.98 scale in and a 100 ms fade
   out; iced 0.14 has no group opacity and the kit's `fade::scoped` is still planned, so the menu
   appears and goes at once (as reduced motion). No timer runs either way. Marked `ponytail:`.
3. **Submenus open on hover without the 200 ms intent** (a deadline checked on pointer moves is
   the planned way). Marked `ponytail:` in `app.rs`.
4. **Mac / Linux press-drag-release** (press, drag onto a row, release picks it) is not wired:
   the row is picked by a click. Windows' open-on-release is.
5. **Focus after Esc**: the opener keeps the keyboard focus it had (a menu opened by Shift+F10
   returns to it); a right-click clears the kit's keyboard focus as every mouse press does.
6. **A text field's keyboard-opened menu** opens 12 px in from the field's start, not at the caret
   (iced does not expose the caret's position).
7. **Group slots for rows the flow's §1.1 does not list:** Add folder… is Primary (it is a library
   entry's first row, as the §3.11 sidebar order shows), Rescan and Collapse sidebar are Playback /
   View, Go to Now playing is Locate, and the text menu's Select all takes the Locate slot so it
   sits after a hairline as on every OS.
8. **Paste puts the caret** where iced leaves it after the value changes (the end), not after the
   pasted text.
9. **Info on the photo** opens the existing info panel (a toggle, checked when open); Info is
   hidden on library items until `INFO-LIB`.
10. **The Player's own buttons** (subtitles, audio, speed) do not yet open their menu on a
    right-click (flow §3.2); next PR.
11. **Remove folder from library…** confirms in a small dialog. The Settings › Library "Remove"
    button **asks first too** (owner 2026-12-12): the same confirm, naming the folder, over the
    Settings dialog; Cancel / Esc / × go back to Settings › Library, Remove removes and goes back
    there (`view::settings::tests::owner_2026_12_12_settings_library_remove_asks_first`, golden
    `library-settings-remove-confirm-*`).

## Dependencies

None added. "Open with…" and "Show in folder" use the OS itself
(`lucidra-platform::reveal`): Windows `ShellExecuteW` and `SHOpenFolderAndSelectItems` through
the `windows-sys` 0.52 already in the tree (features `Win32_UI_Shell` and `Win32_System_Com`
added; three shell32 functions declared in `reveal.rs` because 0.52 gates them behind a feature
it does not define), macOS `open`, Linux `xdg-open`. Four Lucide
glyphs were added to the icon subset (list-start, file, folder-minus, text-select; ISC; +1.9 KB).
