# Cut or convert a video

Design: the approved board of 2027-01-01 (the cutting bar in place of the controls, "Save a copy" over it, the chip while
it saves, the note when it is done). Code: `lucidra-kit/src/trim.rs` (the two ends), `lucidra-app/src/video/cut.rs` (what
is cut), `view/video_cut.rs` (the bar and the page), `lucidra_player::mpv::convert` (the copy).

| ID | Criterion |
|---|---|
| AC-CV-1 | X, or "Cut or convert…" in the player's menu, swaps the controls for the cutting bar; X, Esc, its ✕ or opening another menu brings them back. The film plays on and the bar does not hide. It starts with the A-B loop's part when one is set, else with 30 s from here. Files on a disk only: a link or a server's film says so. |
| AC-CV-2 | The part is chosen by dragging the two ends over the film's pictures, by typing the times, or with I and O where the film is. An end that is moved shows its exact frame, and the film stands still at it. The ends never pass each other (half a second at least); I or O past the other end keeps the part's length. The pictures show about three times the part; the thin line under them is the whole film, and a press on it goes there. "Whole video" keeps all of it. |
| AC-CV-3 | "Same quality" copies picture, sound and subtitles as they are into an MKV: nothing is encoded anew. It starts at the picture before the part that stands alone, which can be a few seconds early, and the page says so. |
| AC-CV-4 | "Smaller" and "Smallest" are MP4 (H.264, AAC) at up to 1080 and 720 or 480 lines, start at the exact frame, and are never larger than the film's own picture. A film in HDR is brought to normal light. Each row says about how big the copy gets, from the file's size or the rate. |
| AC-CV-5 | The sound that is heard alone: MP3 or M4A. A film without sound has no such page. |
| AC-CV-6 | A GIF of up to 30 s, 480 or 320 wide, without sound. A longer part can't be saved as one, and the page says to shorten it. |
| AC-CV-7 | A picture drawn anew has the turn the film is shown in (R) and, if asked for, the subtitles in it, with their timing and size. |
| AC-CV-8 | The copy is made by a helper process at low priority while the film plays on, one at a time, also while another film or the library shows. The chip says how far it is, and a press on it stops it. The end is said on the saved picture's note ("Show" opens its folder), or on a toast when the Player does not fill the window. A copy that is stopped, fails, or meets a full disk leaves no file behind, and the reason is said. Closing Nyra stops it. |
| AC-CV-9 | Copies go to Videos › Nyra, or the folder picked with "Change", which is kept. Their names have the film's name and the part's times, and never replace a file. The film's own file is only read, and nothing goes online. |
| AC-CV-10 | The two ends, the place on screen and the line under them are never mirrored. In ten languages, both themes, left to right and right to left, narrow windows, with the keyboard alone (picture tests). |
