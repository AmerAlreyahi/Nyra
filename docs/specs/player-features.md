# The Player's picture, sound, subtitles, links and playlists

Design: approved boards of 2026-12-24 (twelve screens, the style of the Player's own menus). Everything lives in the
two menus the bar already has, on pages behind their rows; a page stays open while it is used.

| ID | Criterion |
|---|---|
| AC-PF-1 | Fine speed: 0.05x a press, 0.25x to 4x; the menu stays open. |
| AC-PF-2 | Picture: brightness, contrast, colour, gamma (-100 to 100), seen at once, also in a paused film; Reset. Kept until Nyra closes. "Smooth old video" cleans up interlaced frames (on by default, kept). |
| AC-PF-3 | Video size has a shape: Auto, 16:9, 4:3, 21:9. |
| AC-PF-4 | Sound: its delay in 0.1 s steps, for this film only. |
| AC-PF-5 | Equaliser: ten bands of ±12 dB, six choices; moving a band makes it "Custom". Never a gap in the sound, never louder than the film. Kept. "Play on": the outputs there are, or the computer's own choice. |
| AC-PF-6 | A second subtitle at the picture's other end; size S to XL, four colours, outline or box, bottom or top. A film's own styled subtitles keep their style. |
| AC-PF-7 | A film's volume goes to 200 %; keys and the wheel stop at 100 % on the way up. Music stays at 100 %. |
| AC-PF-8 | Shift+S saves the film's frame, whole and without subtitles, as a PNG in Pictures/Nyra, never over a file that is there. |
| AC-PF-9 | Ctrl+N opens a link (http, https, rtsp, rtmp, mms, rtp). Nyra goes online only for a link the user opened: a file or a playlist never leads there by itself. A link that played is remembered on this computer (docs/specs/links.md) unless that is off or it has a password in it. |
| AC-PF-10 | `.m3u` and `.m3u8` open (menu, drop, Open with) and the Up next list is saved as one. |
| AC-PF-11 | Every page in both themes, left to right and right to left (picture tests). |
| AC-PF-12 | A link dragged from a browser plays; files, folders and playlists as before; anything else is refused while it is held. The window says what it takes. Links: Windows only for now (winit takes files alone; X11 and macOS need it changed, Wayland has no drops). |
| AC-PF-13 | Settings › Player has the subtitles' look with a preview, the equaliser with a sound of the sea to hear it by, the output and "Smooth old video", with no film open. The same settings as the Player's menus. The sound ends with the page. |
| AC-PF-14 | The Videos and Music pages have an Open button (a file, a link, a playlist), also while they are empty. |
| AC-PF-15 | A link typed or pasted in the search is offered as "Play this link" and played on Enter, with an empty library too; it is never searched for and never kept among the recent searches. |
| AC-PF-16 | A YouTube address (a page, not a video's own address) is not opened and nothing goes online: the search, a drop and the dialog say at once that pages can't be played yet. |

Known limits: adjusting the picture is not part of a saved frame; the two subtitles share one style.
