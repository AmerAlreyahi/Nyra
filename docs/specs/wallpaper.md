# Spec WP: set as wallpaper (current monitor) from the Viewer

PLAN.md Phase 1 viewer ("set as wallpaper (current monitor)") and §5 wallpaper notes (Windows
`IDesktopWallpaper` per monitor; macOS `NSWorkspace.setDesktopImageURL` per screen; Linux per desktop:
GNOME gsettings, KDE Plasma D-Bus script, XFCE xfconf, Hyprland/Sway swww/swaybg, Cinnamon/MATE gsettings,
else "unsupported"). The full wallpaper manager (rules, rotation) is later; this is the one action.

## Acceptance criteria

- **AC-WP-1 The action.** The photo's context menu (and the ⋯ menu when it exists) has "Set as wallpaper"
  with a submenu: "This screen" (the monitor the Lucidra window is on) and "All screens". EN + AR.
- **AC-WP-2 Never the original file.** Lucidra writes a wallpaper copy into its own data folder
  (`<data>/wallpapers/<id>.jpg`, oriented and converted to sRGB like the Viewer shows it, at most the
  monitor's resolution, JPEG q92) and points the OS at that copy; the user's photo is never modified or
  moved (AGENTS rule 6). Old copies are cleaned when replaced (keep the current one per monitor).
- **AC-WP-3 Per OS.** Windows: `IDesktopWallpaper::SetWallpaper(monitor_id, path)` (COM on a worker thread)
  with the window's monitor; position Fill. macOS: `NSWorkspace.setDesktopImageURL:forScreen:options:` for
  the window's screen. Linux: detect the desktop from `XDG_CURRENT_DESKTOP` (+ available binaries) and use
  its adapter; unknown desktop → a friendly "Your desktop isn't supported yet" note, never a crash. Every OS
  call runs off the UI thread; a failure shows a friendly error note.
- **AC-WP-4 Feedback.** A note "Set as wallpaper" with Undo for 8 s (the existing notes/undo): Undo restores
  the previous wallpaper path when the OS lets us read it (Windows `GetWallpaper`, macOS `desktopImageURL`,
  GNOME gsettings), else Undo is not offered.
- **AC-WP-5 Proof.** Unit tests of the copy (orientation, sRGB, size cap, cleanup) and of desktop detection
  with a fake environment; the per-OS call behind a trait with a fake for tests; a real call only where CI
  can safely do it (none by default: it changes the machine's wallpaper) — manual test script for the owner;
  goldens of the menu (Daylight + Sapphire + OLED, LTR + RTL).

## Out of scope

The wallpaper manager page (rules, rotation, aspect matching), video wallpapers, lock screen.

**Later (owner 2027-01-01):** more categories to pick a wallpaper from, such as space ("the categorisations arent enough
for me picking a wall paper like space or different categorisations"). Not designed yet: today's categories are in
`crates/lucidra-library/src/categories.rs`.
