# Audio CDs

Design: the approved board of 2027-01-01 (the card on the Music page, a disc's page, the question before its names are
looked up, the cards for a disc that does not play). Code: `lucidra_core::cd` (a disc's table, its song paths, the names
found), `lucidra_platform::cd` (the drives, and a song as the WAV file it would be), `lucidra_sources::cd_names`
(MusicBrainz), `lucidra-app/src/cds.rs` (a song for the player and its words), `app/cd.rs` and `view/cd.rs` (the page).

| ID | Criterion |
|---|---|
| AC-CD-1 | "In the drive" stands at the top of the Music page only while an audio CD is in, with its name, artist, number of songs and length. The songs and their lengths come from the disc's table; the files of an enhanced CD are left out. Nyra looks at the drives only while that page shows. |
| AC-CD-2 | The card opens the disc's page: cover, Play, Eject and its songs, the one that plays marked. Without names it is "Audio CD" with Track 1, Track 2 and so on. |
| AC-CD-3 | Play plays the disc; a song plays from there to the disc's end. The drive is open only while a song is read. |
| AC-CD-4 | The songs play one after another in the music player, and can be wound. A scratch is a moment of silence, four seconds of it at most. |
| AC-CD-5 | The names printed on a disc (CD-Text) are used. |
| AC-CD-6 | "Find song names" asks first, says what is sent and where, then asks MusicBrainz. Another pressing's names are used only when its songs are as long (5 s). Nothing is sent before Find is pressed. It says so when MusicBrainz does not know the disc or can't be reached. |
| AC-CD-7 | Names found are kept in a file of their own beside the settings and are there the next time the disc is. |
| AC-CD-8 | A disc that is out of the drive, or that can't be read (two songs in a row), says so on a card over the page, with Try again. One unreadable song is passed over. Other songs in the queue play on. |
| AC-CD-9 | A CD's songs are not kept in Recently played nor in the queue for the next start: they are not there without their disc. |
| AC-CD-10 | Eject stops the disc's songs, takes them off the queue and opens the drive; a drive that stays busy is said in Activity. |

In ten languages, the themes, left to right and right to left (picture tests).

Not built: copying a CD to files, pictures of the covers from the internet.

Tests make their own discs out of memory: no sound from a real one is in the repository.
