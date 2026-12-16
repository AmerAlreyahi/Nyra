# Spec MV: the Music page's three views (Covers · Songs · Artists)

Owner decisions 2026-12-15 (`docs/design/owner-decisions-2026-12-07.md`, rows "Music page", "Hover (replaces
bounce)"); design canvas https://claude.ai/artifact/4uTXM7TpvXfutYMAL1oE3w board "Proposal — Covers view (B+D)". Filters
(chips + typed) are spec MF, built in parallel; leave a slot for the chip row under the title.

## Acceptance criteria

- **AC-MV-1 Switch.** A pill at the top right: Covers | Songs | Artists (replaces today's Songs / Recently played).
  Ctrl+1 / Ctrl+2 / Ctrl+3. The last view is remembered in settings. Covers is the default for a new install. EN + AR.
- **AC-MV-2 Covers.** Shelves: "Recently played" (the existing recently-played data), "Recently added" (by date added),
  then "All albums" (a grid). Albums are grouped from tags (album + album artist; no album tag → by folder). A tile:
  the album cover (the existing song-cover pipeline), album name, artist. Click opens the album's songs; play on hover.
  A **Size** slider and Ctrl + mouse wheel set the cover size (the Timeline zoom's pattern, same feel), remembered.
- **AC-MV-3 Songs.** Today's list unchanged, plus a header row with clickable columns Title · Artist · Album · Time
  that sort (click again reverses; remembered).
- **AC-MV-4 Artists.** A grid of round pictures made from each artist's first album cover, name and song count. Click
  opens the artist's albums and songs.
- **AC-MV-5 Calm hover.** No movement: tiles keep a still frame; the picture inside zooms ~3 % over 200 ms with no
  overshoot, a soft outline, a play icon fades in (owner rule: no bounce).
- **AC-MV-6 Performance.** Grouping runs off the UI thread once per catalog; 10,000 songs: switching views ≤ 16 ms per
  frame; only visible tiles load covers (visible-first, cancel on scroll). Numbers in perf.md.
- **AC-MV-7 Proof.** Tests per AC; goldens of each view (Daylight, Sapphire, OLED; LTR and RTL); empty library and
  no-cover states.

## Out of scope

Filters (spec MF), smart filters, drag and drop (after v0.1.0).
