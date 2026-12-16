# 2026-12-15 — Set as wallpaper from the Viewer (WP)

Branch `claude/wallpaper` (from `claude/sleepy-cannon-e4uhiu`). Spec `docs/specs/wallpaper.md` (AC-WP-1..5).

## Built

- `lucidra-platform/src/wallpaper/` (ADR 0019, one part per file): `mod` (the `Desktop` trait: resolve a scope to a
  target and the screen's size, read what screens show, set, list what is in use; `Unavailable`, `system()`),
  `windows` (`IDesktopWallpaper`, COM on the worker thread, Fill), `macos` (`NSWorkspace.setDesktopImageURL`
  per `NSScreen`, fill), `linux` + `detect` (a pure function of the environment picks GNOME / Cinnamon / MATE
  (gsettings), KDE (`plasma-apply-wallpaperimage`, else a Plasma script through qdbus), XFCE (xfconf), Sway
  (`swaymsg output * bg`), Hyprland (`swww`, else hyprpaper through `hyprctl`); commands are data, run with no
  shell; an unknown desktop or a missing tool is `Failure::Unsupported`), `store` (the copies' names and the
  clean-up), `fake` (the stand-in tests use; feature `testing`).
- `lucidra-media/src/image/wallpaper.rs`: the copy, through the Viewer's own decode path (upright, ICC -> sRGB),
  cut to what Fill can show 1:1 on the screen, opaque (transparency on black), q92 JPEG, written beside and
  renamed (never half a file). `thumb::jpeg` takes the quality now (no second encoder).
- `lucidra-app`: `Action::SetWallpaper` (a submenu in the Organise group, beside Rename) with "This screen" /
  "All screens" (`Sub::Wallpaper`, `Choice::Wallpaper`); `viewer/files/wallpaper.rs` + `jobs::wallpaper` (the
  worker: resolve, read the previous pictures and the ones in use, write the copy, set, clean up) and the Undo
  entry on the existing toast (`Line::Wallpaper { undo }`); EN + AR strings; the window's centre comes from
  `window::position` (an event, not a poll).
- CI never touches a real wallpaper: the Viewer holds `Unavailable` (every call says "unsupported") until
  `State::start` installs `system()`; tests and goldens use `State::new`, and the job tests use the `Fake`.

## Decisions / differences (the owner approves each)

1. **"At most the monitor's resolution" is read as the photo scaled until it covers the screen** (the size
   Fill shows 1:1), never enlarged. Fitting inside the screen would turn a portrait photo into a thin strip that
   the OS then stretches to the screen's width.
2. **Clean-up keeps what the OS shows, the previous pictures (so Undo works) and the new copy**; everything else of
   ours in `<data>/wallpapers/` goes at the next set. A file that is not `<16 hex>.jpg` is never touched.
3. **Linux has one wallpaper for "This screen" and "All screens"** (`ponytail:` in `linux.rs`): per-output targets
   (KDE `desktops()[i]`, xfconf monitor names, `swaymsg output NAME`) when an owner test asks. GNOME's Undo
   restores the light picture to both keys (the dark one is not read back).
4. **Undo is not offered** when the OS does not say what it showed (KDE, XFCE, Sway, Hyprland on Linux; a slideshow or
   a solid colour on Windows/macOS): the note says "Set as wallpaper" without the button.
5. The design is silent on the row: it sits in the Organise group (beside Rename), icon Monitor, no shortcut. The
   `⋯` menu still does not exist (AC-UXF-7), so only the right-click menu has it.
6. macOS reads `NSScreen` from the worker thread through `MainThreadMarker::new_unchecked` (`ponytail:`, unverified
   on a Mac): hop to the main thread if an owner test shows a problem.
7. New dependencies: none new in the tree. `windows` 0.62.2 (Win32_UI_Shell, Win32_System_Com) is already there
   through `trash`/the kit; objc2 0.6 / objc2-foundation 0.3 / objc2-app-kit 0.3 are already there through `trash` and
   iced; only feature flags were added (`Cargo.lock` gains edges, no crate).

## Review fixes (coordinator review, 2026-12-15)

| # | Sev | Finding | Fix | Test |
|---|---|---|---|---|
| 1 | HIGH | macOS `MainThreadMarker::new_unchecked` on a worker is UB | every Mac method runs in `dispatch2::run_on_main` (0.3.1, already in the tree; `std`, `block2`, `objc2` features); the UI thread never waits on the files job | compiles for `aarch64-apple-darwin` (the `Send` bounds hold); unverified on a Mac |
| 2 | MED | stacked Undo entries could restore a pruned copy | a new wallpaper entry replaces any older one (`Undo::forget_wallpapers`); the false test comment is rewritten | `review_wp_2_...` (fails without the fix) |
| 3 | MED | prune trusted an incomplete `in_use` | `in_use` is `Option` (`None`: skip the prune); the newest 8 copies are always kept; Windows lists every device path and any COM error is `None`; macOS (current Space only) and Linux desktops that cannot be asked are marked `ponytail:` | `review_wp_3_...` (platform and app) |
| 4 | MED | swaymsg re-parses its joined arguments | the path goes in double quotes with `\` and `"` escaped (`sway_quote`); hyprctl takes the rest of the line after the first comma, so only control characters (a line break) are refused, on every desktop | `review_wp_4_...` (round-trips a hostile path) |
| 5 | MED | Lanczos3: 245 MB scratch, 277 MB peak, 400 ms | the library's `halve_to` (halve, then a streaming area step); numbers in `docs/perf.md` | `review_wp_5_...` + the ignored `perf_wp_24mp_copy` |
| 6 | MED | the screen-picking rule written three times | one `pick(&[Screen], Spot, Scope)` in `mod.rs`; Windows, macOS and the fake only list their screens; `cocoa_top` does the y-flip | `review_wp_6_...` (negative origin, mixed sizes, off-screen point, the flip) |
| 7 | LOW | `Command::output()` without a timeout | a 5 s deadline: the child is killed and an error returned (output read on a thread) | `review_wp_7_...` |
| 8 | LOW | GNOME before 42 has no `picture-uri-dark` | `Cmd::optional`: the dark key's failure is ignored | `review_wp_8_...` |
| 9 | LOW | hyprpaper | `hyprctl hyprpaper unload unused` after setting (optional); hyprctl's answer must be `ok` | `review_wp_9_...` |
| 10 | LOW | the failure test; leftovers | a copy made for a refused set is deleted (`store::discard`); the test asserts the folder has no new copy; prune removes our `<16 hex>.tmp` | `review_wp_10_...`, the failure test |
| 11 | LOW | AC-TR-4 scan | `wallpaper/store.rs` is scanned; exactly three `remove_file` calls are allowed (two in `prune`, `discard`), a fourth fails the test | `ac_tr_4_nothing_in_this_feature_removes_a_file` |
| 12 | LOW | toast goldens | `viewer-wallpaper-toast[-no-undo]-{daylight,sapphire}-{ltr,rtl}` (8, looked at) | `ac_wp_5_wallpaper_toast_*` |
| 13 | LOW | Undo restores the picture, not its position | not done: `ponytail:` in `wallpaper/mod.rs`. **Difference:** Undo puts the old picture back in Fill, whatever the position was (Center, Tile) | - |
| 14 | LOW | RAW wallpapers | `ponytail:` in `write_copy`. **Difference:** a RAW photo's wallpaper is cut from its embedded preview (>= 640 px) as the Viewer shows it first, not from a full develop | - |

Still listed for the owner: on Linux "This screen" and "All screens" do the same thing (point 3 above).

## Verified

Local gate on Linux (WSL): `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets -- -D warnings` clean
(only the existing unused-dependency warnings); `cargo test --workspace`: 1,451 passed, 0 failed, 34 ignored. New tests:
platform 7 (`wallpaper/tests.rs`), media 5 (`image/wallpaper_tests.rs`), app 13 (`viewer/files_wallpaper_tests.rs`) + 3 viewer
integration tests (menu rows, the submenu in EN and AR, goldens). `cargo check`/`clippy -p lucidra-platform --target
x86_64-pc-windows-msvc` and `aarch64-apple-darwin` clean. `cargo deny check licenses bans sources` ok. Mutation check: with
the cut turned off (`want = header size`) the copy test fails. Goldens: `viewer-ctx-wallpaper-{daylight,sapphire,oled}-{ltr,rtl}`
(new, looked at: Sapphire LTR and Daylight RTL, the submenu opens to the left in RTL) and `viewer-ctx-photo-*` (4, regenerated:
one more row). AC-TR-4's scan caught my first test file (it scans `viewer/files/`): the tests live beside `files_tests.rs` now.
Our one deletion (`store::prune`) removes only `<16 hex>.jpg` copies in Lucidra's own `wallpapers/` folder (tested).

## Manual test script (owner, Windows 11, a real machine)

Needs two monitors for steps 3-4 (one is enough for the rest). Note your current wallpaper first.

1. Open a photo in Lucidra (a JPEG with an EXIF turn is best: a phone portrait photo). Right-click it:
   "Set as wallpaper" is between Rename and Copy image, with an arrow.
2. Move the pointer onto it: a small menu "This screen" / "All screens" opens. Pick **This screen**.
   Expected: the screen the Lucidra window is on shows the photo, upright (not turned), filling the screen;
   the other monitor is unchanged. A note "Set as wallpaper  Undo" shows for 8 s.
3. Drag the Lucidra window to the other monitor, open another photo, pick **This screen** again.
   Expected: only that monitor changes.
4. Pick **All screens** on a third photo. Expected: every monitor shows it (the same copy).
5. Right after one of the above, press **Undo** (or Ctrl+Z) within 8 s. Expected: the wallpaper(s) go back to what
   they were (for All screens, each monitor gets its own previous picture back).
6. Set one, wait 10 s: no Undo button; Ctrl+Z does nothing to the wallpaper.
7. Check `%LOCALAPPDATA%\lucidra\wallpapers\`: `<16 hex>.jpg` files only, one per picture still shown or just
   replaced; set two more photos and the older ones disappear. Your original photo is untouched (same size and date).
8. Right-click a photo that has not loaded yet (or a broken file): "Set as wallpaper" is dimmed / absent.
9. Switch the language to Arabic: the row reads "تعيين كخلفية", the submenu "هذه الشاشة" / "كل الشاشات", and the
   submenu opens to the left.
10. Set ten different photos in a row (This screen, one after another). Then count the files in
    `%LOCALAPPDATA%\lucidra\wallpapers\`: at most 8 plus the copies the screens still show (with one monitor, at most 9; a
    few seconds after each set the older ones are gone, and no `.tmp` file is left).
11. If the wallpaper is a slideshow or a solid colour before step 2: Undo is not offered (the note has no button).

## Unverified per OS

- **Windows:** compiles (`cargo check --target x86_64-pc-windows-msvc` and clippy clean) and CI builds it; the COM
  calls have never run here. First real run = steps 1-7 above.
- **macOS:** compiles for `aarch64-apple-darwin` here and in CI; the `NSScreen` coordinate conversion for
  "This screen" and the off-main-thread call have never run on a Mac.
- **Linux:** the desktop detection and the exact commands are unit-tested with fake environments (every
  desktop above); the tools themselves (`gsettings`, `plasma-apply-wallpaperimage`, ...) were not run, because that would change
  the machine's wallpaper.

## Follow-up (branch `claude/wallpaper-2`)

| # | Change |
|---|---|
| 1 | The cut ends in a streaming Lanczos-3 (`lucidra-media/src/image/resample.rs`), halving with the library's area average only while the result stays at least twice the target. Zone plate PSNR 19.90 dB (= the first Lanczos3; area average was 17.09), 4K cut 214 ms / 131 MB (Lanczos3 `imageops` 521 ms / 304 MB), whole copy of a 24 MP photo 131 ms / 102 MB; numbers and the Triangle / CatmullRom attempts in `docs/perf.md`. `review_wp_5` checks quality (fails with the area average). Transparency is laid on black before filtering. |
| 2 | A failed `set` keeps the copy when `in_use` lists it or is unknown. |
| 3 | A failed `get` of `picture-uri-dark` is optional in `in_use` (`detect::in_use_of`). |
| 4 | Sway refuses paths with `'`, `$` or a backtick (`Failure::UnsafePath`, a friendly line in EN and AR, `ponytail:`). |
| 5 | `run_within` kills and reaps the child on a `try_wait` error and detaches the reader instead of joining it; `ponytail:` on the 10 ms poll. |
| 6 | SAFETY comment on `GetMonitorDevicePathCount` in `windows.rs` `in_use`. |
| 7 | Step 10 of the owner's script counts the files after ten sets. |
