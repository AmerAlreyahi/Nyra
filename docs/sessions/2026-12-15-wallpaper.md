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
10. If the wallpaper is a slideshow or a solid colour before step 2: Undo is not offered (the note has no button).

## Unverified per OS

- **Windows:** compiles (`cargo check --target x86_64-pc-windows-msvc` and clippy clean) and CI builds it; the COM
  calls have never run here. First real run = steps 1-7 above.
- **macOS:** compiles for `aarch64-apple-darwin` here and in CI; the `NSScreen` coordinate conversion for
  "This screen" and the off-main-thread call have never run on a Mac.
- **Linux:** the desktop detection and the exact commands are unit-tested with fake environments (every
  desktop above); the tools themselves (`gsettings`, `plasma-apply-wallpaperimage`, ...) were not run, because that would change
  the machine's wallpaper.
