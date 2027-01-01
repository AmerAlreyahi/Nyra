# Bookmarks in a video

Design: the approved board of 2027-01-01 (a flag on the seek bar, a page behind the player's menu). A bookmark is a
moment the user kept: a time in the film, and a name if they gave one. Code: `lucidra_core::bookmarks` (the file),
`lucidra-app/src/video/marks.rs` (the player's side), `view/video_marks.rs` (the page and the notes).

| ID | Criterion |
|---|---|
| AC-BM-1 | The list is in the film's order. A moment within half a second of one that is kept is that one, not a second. At most 500 for a film. |
| AC-BM-2 | They are kept in `bookmarks.toml` beside `settings.toml`, readable by this user only, and nowhere else: the film's file is not changed and nothing goes online. Written on a thread of its own, whole or not at all, the newest list last; a file that can't be read is put aside as `.corrupt`. With `--no-settings` nothing is read or written. |
| AC-BM-3 | A film that was moved or is in a folder that was renamed keeps its bookmarks: it is known by its name and size, and only when the old file is gone. |
| AC-BM-4 | Shift+B keeps this moment, in any layout. A note says so with the time and "Name it", and goes after a moment. |
| AC-BM-5 | "Bookmarks" in the player's menu (with how many there are) opens their page: keep this moment, go to one, rename, remove. A name is typed in the row: Enter or another control keeps it, Esc puts the old one back. A removed one can be put back from its note. Each row has the moment's picture when there is one (docs/specs/seek-previews.md: the page's pictures are made only while it is open, and after the pointer's). |
| AC-BM-6 | Each is a small flag over the seek bar. Pointing within a few pixels of one, or a press there, goes to its moment exactly, and the preview has its name; a drag is not caught by it. |
| AC-BM-7 | Files on a disk or a media server have them; a link has not, and Shift+B says so. |
| AC-BM-8 | In ten languages, both themes, left to right and right to left (the seek bar itself is never mirrored), with the keyboard alone (picture tests). |
