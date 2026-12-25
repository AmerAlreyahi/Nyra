# Spec FM: films and series

Films and a series' episodes have a page of their own, by their posters. Design: `design/canvas/source-filter` ("Films and
series"), approved by the owner 2026-12-25. Code: `lucidra-library` `films.rs`, `crates/lucidra-app/src/library/films_page.rs`,
`view/films.rs`. A Jellyfin server's films come to the same page later.

- **AC-FM-1** A video of this computer is a film by strong signs only, all read here: the user's word; a folder marked
  "Films and series folder"; its name (`S01E04`, `1x04`; a year with a release's marks, `2024.1080p`; `Title (2024)` when it
  is 40 minutes or longer); a `.nfo` beside it. A camera's or a phone's name never is one. Not sure: it stays a video.
- **AC-FM-2** Right-click: This is a film, Not a film, Mark as watched. The user's word wins over every sign and is kept
  through a rename, a move or an edit.
- **AC-FM-3** Films are not in the Timeline or in Videos, nor are the posters and backdrops beside them. They stay in
  Folders, Search and Favorites.
- **AC-FM-4** The page is in the sidebar when the library has a film. A series is there once. Chips for films and series
  when there are both.
- **AC-FM-5** "Go on watching": what was left half way, with how much is left. A series' page has its seasons, its
  episodes with a tick on the watched ones, and "Go on with", the first one not watched.
- **AC-FM-6** 100,000 names are read in 0.4 s or less while the library loads; the page builds only the rows near the screen.
- **AC-FM-7** Nothing is asked of the internet. Without a poster a film shows a frame of itself.

Differences from the drawing: no "Everywhere" button yet (every film is of this computer until Jellyfin comes).
