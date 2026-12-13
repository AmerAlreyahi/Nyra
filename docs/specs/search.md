# Spec SR: library search, first slice

PLAN.md §2 ("Search/filter on 100k items ≤ 50 ms to first results"), §6 (`search_fts` FTS5 table),
§7 (query language), Phase 3 exit gate. The title bar already has the search pill (ADR 0009;
library-1 difference 1: "the search field stays in the title bar"). Design: `design/canvas/LibrarySearch.dc.html`
(results page, "Filtered to zero" empty state). Follow it exactly (AGENTS "Design fidelity").

## Acceptance criteria

- **AC-SR-1 Where.** Typing in the title-bar search pill (Ctrl+K / Ctrl+F focus it, as today) shows a
  **Search** results page in the content card: the query, the count, and the results in the same
  grid as the Timeline (justified/square, zoom levels, day sections, thumbnails, open in Viewer /
  Player / music with the results as the order). Esc or clearing the field returns to the page you
  came from, scrolled where it was. RTL mirrors; EN + AR strings.
- **AC-SR-2 Free text.** Words match filename, folder path, title, artist, album, camera (FTS5,
  prefix match on each word, case- and accent-insensitive, Arabic matched as typed). Several words
  AND together.
- **AC-SR-3 Tokens (first slice).** `type:` (image, video, audio, raw, gif), `ext:` (list),
  `year:`, `date:` (YYYY, YYYY-MM, a..b range), `orient:` (portrait, landscape, square), `ratio:`
  (>, <, =, a:b), `is:ultrawide` (≥ 2.2) and `is:superwide` (≥ 3.4), `res:` (720p, 1080p, 4k, 8k,
  >=, <=), `w:` `h:`, `camera:` `lens:` (quoted values), `in:` (folder or root, quoted), `artist:`
  `album:`, `duration:` (s, m, h with > <), `size:` (kb, mb, gb with > <). `-` negates a token or a
  word; `OR` between two terms. Unknown tokens are searched as text, never an error.
- **AC-SR-4 Safe and parsed once.** A hand-written parser (no new crate unless justified) turns the
  query into an AST, then into parameterised SQL. User input is never interpolated into SQL (test
  with quotes, `%`, `_`, `;`, `--`, NUL, 10 KB queries, Arabic, RTL marks, emoji). Each token has
  unit tests; parse errors fall back to plain text search.
- **AC-SR-5 Fast.** On the 100k mock library: first results ≤ 50 ms (p95) for free text and for
  each token family, measured in release; the search runs off the UI thread, stale searches are
  cancelled when the text changes (debounce ~120 ms, generation tokens); the grid shows the first
  page while counting finishes. The FTS index is kept in sync by the indexer (insert, update,
  delete) inside the same transactions; a migration builds it for existing catalogs. Numbers in
  `docs/perf.md`.
- **AC-SR-6 Empty and errors.** No results: the board's "Filtered to zero" empty state with the
  query and a "Clear search" action. Library still indexing: results show what is indexed and say
  so. No library: the field says there is nothing to search yet.
- **AC-SR-7 Proof.** Tests per AC; goldens of the results page, the zero state and a token query
  (Daylight + Sapphire + OLED, LTR + RTL); an integration test that the indexer keeps the FTS in
  sync across rescans and deletions.

## Out of scope (next slices)

Autocomplete, filter chips as token UI, saved searches / smart albums, `color:`, `near:`, `is:fav`
/ `dupe` / `burst` / `live` / `hidden` / `trashed` / `unwatched` (their data doesn't exist yet),
`tag:` / `genre:`, `iso:` / `f:` / `focal:`.
