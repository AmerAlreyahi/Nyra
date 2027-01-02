# Cast to a TV

Design: the approved board of 2027-01-01 (the stage with "Playing on", the lit button, the row and the page in the
player's menu, the two notes). Code: `lucidra_sources::cast` (finding a TV, speaking to it, handing it the film),
`lucidra_player::mpv::convert` (the film made for it), `lucidra-app/src/cast/` (the show: what is sent, when it is made
again, how it ends), `video/cast.rs` (the Player), `view/video_cast.rs` (the faces).

| ID | Criterion |
|---|---|
| AC-CAST-1 | "Cast to a TV" stands in the player's menu for a file of this computer. A link, a film on a server and a disc don't have it. While a film is on a TV, a lit button in the bar opens the same page. |
| AC-CAST-2 | The network is asked only while the page is open, and anew each time. TVs come and go as they answer, by name and model. Speakers without a picture are left out. With none, the page says what to check. Nothing anyone on the network sends breaks it. |
| AC-CAST-3 | The film goes on on the TV from where it was here, and stands still and silent here. Play, pause, seek, speed (0.5 to 2), the A-B loop and the loop work the TV. What is done with the TV's own remote is followed. |
| AC-CAST-4 | The TV fetches the film from this computer, whole or in parts. Nothing else is given, no other device gets it, and nothing once casting is over. |
| AC-CAST-5 | A film goes as it is when its maker says that the TV plays it: H.264 up to 1080p for all, 4K, HEVC and VP9 for the models known to take them. A subtitle file beside it goes as text. Another sound, subtitle or delay is the film sent again from the same place, once for several choices. |
| AC-CAST-6 | Any other film is made for the TV while it plays, in H.264 and stereo AAC, at most 1080p and about 30 pictures a second, the chosen subtitle drawn in. It stays a little ahead of the TV, and what was played is deleted. A note says once that this is work. |
| AC-CAST-7 | A film that the TV refuses is made for it. One that it refuses then too, or that can't be read or made, ends the cast, and the note says why. |
| AC-CAST-8 | "Stop casting", closing the player or quitting Nyra stops the TV. The film waits here, still, at the same place. So it does when the TV goes away, is taken by someone else, or can't reach this computer, and the note offers "Play here". |
| AC-CAST-9 | The volume is the TV's, at most full. This computer's own stays as it was. A TV that leaves its volume to its remote has no slider here. |
| AC-CAST-10 | At its end the next film of the list carries on on the same TV. |
| AC-CAST-11 | In ten languages, both themes, left to right and right to left, both bars and a small window (picture tests). The stage is the film's own picture, out of focus. |
| AC-CAST-12 | Settings › Network & privacy names it: what is asked, whom, and when. |

What only this computer can do isn't offered meanwhile: the picture's settings, its size, a second subtitle, the
equalizer, saving a picture, cutting.

Not built: TVs without Chromecast (AirPlay, DLNA), links and films of a server, photos and music on a TV, HDR kept in a
film that has to be made.

Tried against a stand-in that speaks the protocol (`lucidra_sources::cast::fake`), not yet on a real Chromecast.
