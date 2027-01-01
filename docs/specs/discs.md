# DVD and Blu-ray discs

Design: the approved board of 2027-01-01 (the card on the Videos page, the disc's page in the player's menu, the disc
button, the cards for a disc that does not play). Code: `lucidra_player::disc` (what is on a disc),
`lucidra_player::mpv::video` (playing it), `lucidra_platform::drive` (which discs the system shows),
`lucidra-app/src/app/drive.rs` and `view/drive.rs` (the card), `video/disc.rs` and `view/video_menus.rs` (the player).

| ID | Criterion |
|---|---|
| AC-DI-1 | A DVD is known by what is on it, in a drive or as a folder copied from one. Its titles and their lengths are read from the disc's own tables, without mpv; titles under a second are left out. |
| AC-DI-2 | So is the image of a DVD (`.iso`). Its label in plain words is its name ("THE_COAST_ROAD" is "The Coast Road"); a label that says nothing is "DVD" or "Blu-ray". |
| AC-DI-3 | So is a Blu-ray, its repeated playlists left out. |
| AC-DI-4 | A protected disc that can't be unlocked is known as that, not played as noise. Anything that is no disc is left alone, and a broken table is no crash. |
| AC-DI-5 | The film (the longest title) of a Blu-ray plays at once, and any other title when picked, with its sound tracks, subtitles and chapters. |
| AC-DI-6 | So do a DVD's. The disc's menu opens, when mpv can show it (0.42 and later), and its choices lead where they say. |
| AC-DI-7 | A disc that can't be played is refused with its reason. |
| AC-DI-8 | The player shows the disc's name. The film goes on where it was left; extras and the menu start at the beginning. |
| AC-DI-9 | More › Disc lists the titles with their lengths, the film marked. A title the disc's menu starts is the one marked. |
| AC-DI-10 | The discs in the drives are found on Windows, macOS and Linux (there: once the system has mounted them). |
| AC-DI-11 | The disc button and G open the disc's menu, and lead back out of it. Without a menu there is no button. |
| AC-DI-12 | In the disc's menu the arrows, Enter and Backspace go through it, the mouse points and presses, and Esc closes it. |
| AC-DI-13 | A disc that does not play says why: protected, or this mpv can't read discs (what to do is said where there is something to do). |
| AC-DI-14 | An `.iso` and a disc's folder open in the player: from the Open menu, dropped on the window, or given at the start. Any other folder is added to the library as before. |
| AC-DI-15 | "In the drive" stands at the top of the Videos page only while there is a disc, with its name, kind, length and titles. Nyra looks at the drives only while that page shows. |

In ten languages, both themes, left to right and right to left, both bars and a small window (picture tests).

Nothing goes online, and nothing on a disc is changed.

Not built: copying a disc, unlocking one (Nyra brings no library for it and uses one only if the system has it), 3D, the
Java menus of a Blu-ray (its simple menus work), previews over the seek bar, cutting and bookmarks on a disc.

Tests make their own discs (`lucidra-player/tests/discs.rs`): nothing from a real one is in the repository.
