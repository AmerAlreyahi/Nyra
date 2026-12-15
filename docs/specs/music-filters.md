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
