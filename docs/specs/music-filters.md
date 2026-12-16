# Spec MF: Music filters — chips and typed filters (A + D)

Owner decision 2026-12-15 (row "Music filters"); canvas https://claude.ai/artifact/4uTXM7TpvXfutYMAL1oE3w boards FilterA
and FilterD. Works in every Music view (spec MV).

## Acceptance criteria

- **AC-MF-1 Chips.** Under the Music title: Folder · Artist · Album · Genre · Year · Format. A chip opens a checklist
  with a search box and a count per value; several values can be ticked. An active chip is filled and shows its choice
  ("Artist · Alan Walker ✕"); ✕ removes it; "Clear all" resets. Counts reflect the other active filters.
- **AC-MF-2 Typed filters.** In the page's search box: `artist:`, `album:`, `folder:`, `genre:`, `year:`, `format:`.
  Suggestions with counts as you type; Enter makes a token; Backspace removes the last; plain words still search
  names. Typed tokens and chips are the same filter state (a token shows as an active chip and back).
- **AC-MF-3 Same filter everywhere.** The filter state applies to Covers, Songs and Artists and survives switching
  views; it is not remembered across restarts (a fresh start shows everything).
- **AC-MF-4 Performance.** Filtering 10,000 songs ≤ 16 ms (on a worker; the list shows the last result until then).
- **AC-MF-5 Proof.** Tests per AC (incl. Arabic values, a folder with no tags, year ranges); goldens of an open chip
  and of typed tokens (Daylight, Sapphire, OLED; LTR and RTL).

## Out of scope

Saved smart filters (after v0.1.0).

## Built (2026-12-15, branch `claude/music-filters`): differences and limits (the owner approves each)

1. **The search box is the Music page's own**, in the chip row (end side), not the title bar's pill: the title bar's
   search is the library-wide Search page (spec SR) and keeps its meaning. Plain words in the page box filter the list as
   you type (title, artist, album, file name, all words); `artist:` `album:` `folder:` `genre:` `year:` `format:` make
   tokens with Enter (or a click on a suggestion); Backspace in the empty box removes the last token.
2. **Suggestions and checklists hang as panels** under the box or the chip (a card drawn over the page, a press outside
   or Esc closes the checklist). The checklist builds its first 200 rows; its own search reaches the rest.
3. **Only the Songs view exists on this branch.** The filter is `music_filter::apply` (pure, over the catalog) and
   `Library::music_shown()` (the rows a view shows: all, or the last answer); the Covers and Artists views of spec MV call
   `music_shown()` and put `view::music::filters::bar` under the title and wrap the page in `with_panels`.
   "Recently played" is not filtered.
4. **Genre had to be read.** The scanner never wrote the `genre` column; it does now (new and changed files). Files
   scanned before this change have no genre until they are rescanned (a Rescan of the folder in Settings); Genre
   then lists only what has one. A song with no value for a field is in none of that field's rows and fails a pick on it.
5. **Folder** is the folder's path under its library folder (`Artist/Album`); the library folder itself by its own name.
   **Year** takes one year or a range (`1990-1999`, `1990..1999`, `2000-`, `-1979`); a pick that is no year matches nothing.
6. **Values compare ignoring case, whole** (`artist:nour` offers `Nour Khalil` and Enter takes the top suggestion; text that
   is no value is kept as typed and finds nothing). Arabic compares as written.
7. **A click on a filtered row queues the filter's songs** from it (up to 500), not the whole library.
8. The checkboxes of the checklists are the kit's still ones (`found::tick_box`): no pop-in (owner rule: no bouncy motion);
   hover and open are fills only.
