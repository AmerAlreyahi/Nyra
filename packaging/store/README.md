# Store assets

## Screenshots (`screenshots/`)

20 screenshots of the real Windows build (`339c77d9`, taken 2026-12-16). Each is a 1920×1080 PNG of
the app window only: above the Microsoft Store's 1366×768 minimum. 13 dark (Sapphire), 4 light
(Daylight) and 3 Arabic (right to left).

| File | Screen |
|---|---|
| 01-timeline-dark | Timeline |
| 02-viewer-dark, 03-viewer-controls-dark | Viewer, without and with its controls |
| 04-music-dark, 15-music-light | Music › Covers |
| 05-song-dark, 06-song-upnext-dark | Song view, without and with Up next |
| 07-videos-dark | Videos |
| 08-player-dark | Video player with Up next |
| 09-search-dark, 10-search-start-dark | Search: results, and the empty panel |
| 11-settings-appearance-dark, 16-settings-appearance-light | Settings › Appearance |
| 12-settings-themes-dark, 13-settings-themes-light | Settings › colour themes |
| 14-timeline-light | Timeline |
| 17-settings-languages-dark | Settings › General, the language list |
| 18-settings-arabic-dark, 19-videos-arabic-dark, 20-timeline-arabic-dark | Arabic |

Suggested Store set (up to 10): 01, 03, 06, 08, 07, 09, 12, 14, 20, 15.

### What is in them: nothing copyrighted

- **Photos:** 21 from Wikimedia Commons, each licensed **CC0** (public-domain dedication).
  `screenshots/photo-sources.tsv` lists each file with its Commons page.
- **Music:** 4 albums, 16 songs, all original: synthesized for these screenshots with no samples.
  The artists are made up (Lowlight Atlas, Sahra Duna, Velvet Orchard, Mira Sol), and the covers
  were drawn by a script.
- **Videos:** 6 clips made from the CC0 photos (a slow pan and zoom), set to the same music.

### How they were taken

The installed app ran on its own demo profile (`LUCIDRA_DATA_DIR`, `LUCIDRA_CONFIG_DIR`,
`LUCIDRA_CACHE_DIR`), so no real library was involved. The window was set to 1920×1080 and captured
with Win32 `PrintWindow`, which captures the window alone, even when something covers it. The demo
library and its two scripts (`start.ps1`, `shot.ps1`) are kept on the owner's PC in
`C:\Users\amerz\NyraDemo`; they are not in the repo (the media would bloat it).
