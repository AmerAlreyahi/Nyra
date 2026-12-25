# Music servers: Navidrome and OpenSubsonic (v0.3)

Connect your own music server: its songs appear in Music among the local ones, marked with the small server sign, and play in the
same player. Built as Immich is (`docs/specs/immich.md`). Checked with Navidrome 0.66; test server: `scripts/servers/navidrome/`.

| Criterion | Given / when / then |
|---|---|
| AC-SUB-1 | The password is only in the system's keyring. It is never sent: a request carries MD5(password + salt), a new salt each time, in its body. Only a song's stream has that in its address, and such an address is never shown, logged or kept. |
| AC-SUB-2 | After a sync the songs are in Music's songs, albums, artists, genres and years. A later sync reads the songs again only when the server scanned since; hearts always. 50,000 songs: Music loads within PLAN's budget. |
| AC-SUB-3 | A song plays, seeks, and stands in a queue with local ones; the next one is ready before the first ends. |
| AC-SUB-4 | Covers come from the server for what is on screen, and are kept on disk. |
| AC-SUB-5 | Settings has a switch "Tell the server what I play", off by default. On: a song that starts is told, and once more when half of it, or 4 minutes, was heard. |
| AC-SUB-6 | The server's playlists are in Music's filter "Playlist" (there when the library has one), read-only. Ticking one opens the Songs view, in the playlist's own order, under its name, and it plays in that order; a column's header sorts it as any list. A sync reads a playlist again only when the server says it changed. |
| AC-SUB-7 | Wrong user or password, no answer, not a music server: each says so, and never stops the player. |
| AC-SUB-8 | The heart is sent to the server and changes here once the server agrees. |
| AC-SUB-9 | Disconnect removes the password, the songs, their covers, and takes them out of the queue; nothing on the server changes. |

Not in it: editing playlists, ratings, downloads for offline, choosing a transcoding.

Built: 1 to 7, 9. 8: hearts come in with a sync and can be sent, but Music has no heart to press yet, for local songs either.

Notes: a song that is in a playlist twice shows (and plays) once. What was heard is time that played, not the place in the
song: a jump ahead adds none. A play the server did not take is not sent again later. Two playlists of the same name are one
row of the filter.
