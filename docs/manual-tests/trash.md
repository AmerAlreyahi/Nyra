# Manual test: Nyra's Trash (docs/specs/trash.md)

Use a copy of a folder of photos on a real window. Windows 11, Ubuntu, and macOS (see 9).

1. Select three photos, Trash, confirm. The sidebar's Trash row counts 3 and the Trash page lists them
   with "Deleted today · 30 days left".
2. Select one tile on the page (a plain click selects), press Restore in the glass pill: the photo is
   back in the Timeline with its favourite heart, "1 restored" shows, the count is 2.
3. Restore all: the page empties ("Trash is empty").
4. Trash two, then in the OS empty the Recycle Bin / Trash. Restart Nyra: the page is empty and the
   count is 0 (reconcile at the first idle).
5. Trash one, restore it with the OS (Explorer / file manager). Open the Trash page: the row is gone and
   the next scan shows the photo.
6. Empty Trash…: the card says "Deletes N items (size) for good", has no "Don't ask again". Cancel does
   nothing; Empty Trash deletes them from the OS trash too and says "N deleted for good".
7. Expiry: set the PC clock 31 days ahead, restart: the rows are gone from the OS trash too. Nothing
   else in the OS trash is touched.
8. Put a library on a USB drive, trash a file there, unplug the drive: the tile is dimmed
   "Disconnected" and is not purged; plug it back: it acts as usual.
9. macOS: record the result. If moving out of ~/.Trash is refused, Restore is unavailable for now.
