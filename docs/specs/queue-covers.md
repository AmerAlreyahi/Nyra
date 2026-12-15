# Up next covers and queue order

Owner report (2026-12-15): in the music Up next / queue list some rows show the empty disc
instead of their cover; it appears only after that song becomes the current one (rows 12 and 13
had none until 12 played).

Root cause: the player decodes covers into one small cache (`ART_CACHE`, 32, shared with
Recently played), but `ask_art` asks for the current song's neighbourhood and every row in a
1200 px scroll window (more than 32), and Recently played asks on every update. A cover that
arrived was dropped for a newer one, nothing asked for it again (the asks run only on tags,
scroll and a song starting), and a song becoming current asked again. Two lists asking more than
the cache holds also evicted each other without end. An edit that moved rows into the window
(a removal, a move) did not ask at all.

- AC-QC-1: Given a queue and Recently played that ask for more covers than the cache holds, when
  the answers are in, then every asked row (queue window and Recently played) has its cover; the
  asking settles (no endless re-asking).
- AC-QC-2: Given rows that scroll into view, or move into the window by a removal, then their
  covers are asked at once, without the song playing.
- AC-QC-3: Given no shuffle, the list order is the play order after picks, adds, removals, moves
  and "play next": `next` visits exactly the rows below the current one; repeat all wraps to the
  first row.
- AC-QC-4: Given shuffle, the play order stays a permutation of the list through picks, adds and
  removals; `next` visits every song still to come once.

Out of scope (owner decision, see the report): with shuffle on, the Up next list still shows the
list order, not the shuffled order; showing the shuffled order needs a row-to-song mapping in
every list action.
