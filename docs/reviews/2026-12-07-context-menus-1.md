# Right-click menus, first PR: review and breaker findings (2026-12-07)

Change under review: `6cc5e87..1c71ccf` (branch `claude/context-menus-1`). Verdict: **fix first**
(6 should-fix, 5 nits). Before the fixes the branch merged `claude/sleepy-cannon-e4uhiu` @ 99fa2b2
(floating player review fixes); the only conflict was two blocks of tests appended to
`tests/library.rs`, and both were kept. Every fix has a test that fails without it (TST-01), named
after its finding. Where a finding is about widgets, the test runs real events through the
widgets (`kit::testing::shot::events`).

## Should-fix

| Finding | Fix | Test |
|---|---|---|
| **A second right-click did not replace the menu on Linux / macOS** (the outside layer took the press, so the place under it never saw it; AC-CTX-3) | `kit::context_menu::layer` has no outside mouse area any more. A hook classifies each event outside the cards: a right press (Windows: release) closes the menu **and goes on** to the page, whose area opens its menu at the pointer; a left press closes and is taken; the wheel is taken | widget-level `kit::context_menu::tests::ac_ctx_3_a_right_click_outside_the_menu_replaces_it` (right-click outside → `[Dismiss, Open(pointer)]`; left → `[Dismiss]`; on the card → neither) |
| **A launcher's completion closed whatever menu was open later** (`xdg-open` can block until the app exits) | The result maps to `Msg::Launched(open, result)`: `Ok` is a no-op, an error sets the failure line. The menu already closed at the pick. An empty clipboard on Paste maps to `Msg::Nothing`, no longer `Close` | `tests/library.rs::review_ctx_a_launch_result_leaves_a_later_menu_and_says_a_failure` |
| **Open with / Show in folder failed silently** (`eprintln!`, exit status dropped) | `reveal::{open_default, show_in_folder}` return `Result<(), Failure>`: `NoLauncher` (opener missing, or xdg-open exit 3), `NoApp` (xdg-open 4, macOS `open` 1, Windows `SE_ERR_NOASSOC` / `ASSOCINCOMPLETE`), `Failed`. The app shows the words at the window's bottom with Dismiss, in EN and AR, and no timer runs. The Viewer's photo menu now goes through the same path | `lucidra-platform::reveal::tests::exit_codes_become_failures`; the library test above (every failure has words in every language) |
| **Windows: Explorer's command line splits a name at commas** (`a,b.png`: may open or run something else) | Windows no longer runs any command. Open with: `ShellExecuteW(NULL, "open", path)`. Show in folder: `SHParseDisplayName` + `SHOpenFolderAndSelectItems` (+ `ILFree`) with COM initialised on the worker thread. Both take the path as data, so nothing can parse it, and both return a real error. windows-sys features added: `Win32_UI_Shell`, `Win32_System_Com`. The three shell32 functions are declared in `reveal.rs` because windows-sys 0.52 gates them behind a `Win32_UI_Shell_Common` feature it does not define. No new crate. macOS / Linux: one argument, no shell, and a relative name gets `./` so it can never start with `-` | `reveal::tests::open_default_passes_one_argument_that_is_never_an_option` (`--help.png`, `-x.png`, `$(…)`, commas, a newline). Windows code checked with `cargo clippy --target x86_64-pc-windows-msvc -p lucidra-platform --all-targets -D warnings`, macOS with `--target aarch64-apple-darwin`. Owner manual test: a file named `a,b.png` (manual test step 1) |
| **A Folders menu kept a list position** (a reload shifts later folders: Open / Show in folder / Rescan hit another folder) | `Place::Folder { dir, path }`. The path is the identity (roots never nest, so a path names one folder); `dir` is only where the folder was last seen. `Place::found` looks the folder up again after every update. The path is built only when the menu opens | `tests/library.rs::review_ctx_menus_find_their_item_and_folder_again_after_a_reload` (a wrong `dir` with the right path is corrected and Open shows that folder; an unknown path closes the menu) |
| **Rows were a snapshot** (still "Pause" after the film ended; Fit dimmed after the wheel zoomed) | `Menu::refresh` runs after every update: the place is found again, the rows rebuilt, and the keyboard's row and the submenu kept where they still fit. The wheel no longer reaches the page under a menu (layer hook) | `tests/video.rs::review_ctx_video_rows_follow_playback`, `tests/viewer.rs::review_ctx_viewer_rows_follow_the_zoom`, `kit::context_menu::tests::ac_ctx_3_the_wheel_stays_off_the_page_while_a_menu_is_open` |

## Nits

| Finding | Fix | Test |
|---|---|---|
| The confirm did not name the folder | The dialog shows the root's path above the "files stay on disk" line, at the reading start in RTL | golden `library-ctx-remove-confirm-*` (it also draws the failure line) |
| Actual size enabled on a small photo fitted at 100 % | Dimmed whenever the shown zoom is 100 %, fitted or set | `tests/viewer.rs::review_ctx_actual_size_dims_when_the_fitted_photo_is_at_100` |
| Tile doc vs `alive()`: a reload closed the tile's menu | `Place::found` looks the item up again by its id | `review_ctx_menus_find_their_item_and_folder_again_after_a_reload` (a wrong index with the right id is corrected, and Open opens that photo) |
| No argument test for `open_default` | Added | `reveal::tests::open_default_passes_one_argument_that_is_never_an_option` |
| `breaks()` / `labels()` / text width measured on every view build while a menu is open | Kept: it runs once per update, not per frame, and costs microseconds (release: update + whole view 0.06 ms median, `ac_ctx_6`) | — (measured) |

## Not in this PR

- The grid stays blank after shrinking the window to 300×200 and growing it again. It also happens on the base commit 6e63eaf with no menus, so it needs its own issue.
- Pasting huge clipboard text could not be tried here (no clipboard tool). Paste has no length cap, the same as Ctrl+V in the field.
