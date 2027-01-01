# Record a live link

Design: the approved board of 2027-01-01 (the button, the red chip while it records, the pill without the controls, the
two notes, the row in a small window's menu). Code: `lucidra_player::mpv::video::record` (the writing),
`lucidra-app/src/video/record.rs` (where it goes, when it begins and ends), `view/video_record.rs` (the faces).

| ID | Criterion |
|---|---|
| AC-RL-1 | A link that has no end (a stream, a camera, a radio) has a Record button, Ctrl+R, and in a small window a row in the player's menu. A file, a film on a server and a web page's video have none. Such a link shows "Live" where a film shows its end. |
| AC-RL-2 | It begins at the picture on screen and takes all that comes from there. Pausing, going back and changing the sound or the subtitles leave no hole in it: what the link sends is written as it is, nothing is encoded anew. |
| AC-RL-3 | The red square or Ctrl+R ends it, and a second one can follow. While it records, the button is a red square and a chip says how long and how big it is. The end is said on the note, with "Show" (the folder). |
| AC-RL-4 | When the link stops by itself, what came is a whole file, and the note says so. |
| AC-RL-5 | Another film, closing the player or quitting Nyra keeps it the same way. Nothing is asked. A crash leaves a file that plays. |
| AC-RL-6 | A folder that can't be written to, or a file nothing came into, is said and leaves nothing behind. |
| AC-RL-7 | Films go to Videos › Nyra (or the folder picked for copies) as MKV; a radio goes to Music › Nyra, as MP3 when it sends MP3, else as MKA. They have the link's name, and never replace a file. |
| AC-RL-8 | The time stays on a small pill while the controls are away, and the computer stays awake. In ten languages, both themes, left to right and right to left, both bars and a small window (picture tests). |

Nothing goes online but the link itself, which is opened once: the recording is made from what is played.

Not built: recording at a set time, recording what is not on screen, cutting one recording into several files by itself.
