# Spec TR: move to Trash with Undo, and rename (F2), in the Viewer

PLAN.md §5 Phase 1 ("rename (F2), move to trash (`trash` crate), with Undo toast"), §4 ("Undo for
destructive actions … via toast 'Undo' for 8 s"), AGENTS rule 6 ("never modify or delete user media
without an explicit user action; deletions go to Trash … originals are never overwritten").
Design: `design/screens/viewer-trash-undo/` (the Viewer after a trash, with the Undo toast). Copy it
exactly (AGENTS "Design fidelity"). The toolbar slot for Trash exists (hidden until built).

## Acceptance criteria

- **AC-TR-1 Trash.** In the Viewer: **Del**, the toolbar's Trash button and the photo's context menu
  "Move to Trash" move the shown file to the **OS trash** (Recycle Bin / Trash / freedesktop trash,
  the `trash` crate, justified per AGENTS rule 9) — never a permanent delete. No confirm dialog (the
  Undo is the safety). The Viewer steps to the next photo (the previous at the end; the empty state
  when none is left); the grid behind and the catalog drop the item at once.
- **AC-TR-2 Undo.** A toast "Moved to Trash · Undo" (EN + AR) shows for 8 s, as the design draws it.
  **Undo** (button or Ctrl+Z while it shows) restores the file to its exact path from the OS trash and
  the Viewer returns to it. Several trashes in a row: Undo restores the last; the toast counts
  ("3 moved to Trash · Undo" restores all three). After 8 s, or when the Viewer closes, Undo is gone
  (the file stays in the OS trash, restorable there).
- **AC-TR-3 Rename.** **F2**, or "Rename" in the photo's context menu, turns the title pill's file name
  into an edit field with the name selected without the extension. Enter renames on disk in the same
  folder; Esc cancels. Refused with a friendly inline message (EN + AR), file untouched: empty name,
  a name that exists, characters the OS forbids (`\ / : * ? " < > |` on Windows, `/` and NUL
  everywhere, trailing dot or space on Windows, reserved names CON/PRN/AUX/NUL/COM1…), names over
  255 bytes, a read-only folder. The catalog follows the rename (same asset, new path); Undo of a
  rename (the same toast, "Renamed · Undo") renames back.
- **AC-TR-4 Off the UI thread, safe.** Trash, restore and rename run off the UI thread; the UI shows
  the result when done (never blocks). A failure (file in use on Windows, no trash on the drive,
  permission) shows a friendly error note and changes nothing in the catalog. Never `remove_file`
  on a user file anywhere in this feature (a test greps for it).
- **AC-TR-6 A film in the Player.** (2027-01-01, owner: "why I can't remove video?") **Move to Trash** is the last row of
  the picture's right-click menu, with "Show in folder" above it, and **Del** in the Player, for a film that is a file on
  this computer (a link or a server's film has neither). It asks as the library does, then closes the film and moves the
  file; Undo brings it back. A film in the small player that is removed from the library closes the same way. On Windows a
  file is let go a moment after it is closed, so the move is tried again for up to three seconds, off the UI thread.
- **AC-TR-5 Proof.** Tests per AC on real temp files (trash + restore round trip where the OS trash is
  available in CI; skip visibly otherwise, `LUCIDRA_REQUIRE_TRASH=1` to force), hostile names
  (Arabic, emoji, RTL marks, non-UTF-8 on Linux), goldens of the Undo toast and the rename field
  (Daylight + Sapphire + OLED, LTR + RTL); the `?` sheet lists Del, F2, Ctrl+Z.

## Out of scope

Lucidra's own 30-day trash page and purge, multi-select trash from the grid, batch rename patterns,
trash of songs from the Player, and rename from the Player (next slice, same functions); "Move to Trash" in the small player's own
menu (the tile in the library has it).

## Review fixes (2026-12-14)

- **macOS Undo is manual.** The `trash` crate cannot list or restore there and does not return the
  trashed item's URL, so the app never guesses a file in `~/.Trash`: Undo says "Open the Trash to put
  it back". macOS trashes through `NSFileManager.trashItemAtURL` (no Automation permission, no Finder
  sound). Test by hand on a Mac: Del a photo, check it is in the Trash, drag it back. CI sets
  `LUCIDRA_REQUIRE_TRASH=1` on Linux and Windows only. Upgrade: call NSFileManager through
  objc2-foundation and keep the resulting URL with the Undo entry.
- **Rename never replaces:** `renameat2(RENAME_NOREPLACE)` (Linux), `renamex_np(RENAME_EXCL)` (macOS),
  `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING` (Windows); a case-only change goes through a temp
  name. "Same file" means the same directory entry (device + inode / volume + file index), never the
  same link target. The Windows and macOS code was compiled for Windows (`cargo check`) but run only on
  Linux; macOS is not compiled here.
- **Filesystems with neither the no-replace flag nor hard links** (some FUSE and MTP mounts): the rename fails with a clear message (`Failure::Failed`), never lossy; nothing is moved.
- **Windows restore race (ponytail):** the crate restores through a shell move that may replace a file another program creates after our "is the place free" check; see the note in `trash.rs`.
