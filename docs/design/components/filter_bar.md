# filter_bar

## Purpose

The search field in the Library title bar, with **filter chips** under it and **query-language
autocomplete** (PLAN §7). Chips are a UI for tokens. The field always shows the equivalent query
text, so power users can edit it directly. A search can be saved as a smart album.

## Anatomy

```
title bar (48)
 [logo]   ╭──────────────────────────────────────────────────────╮   [⚙]
          │ 🔍  type:video ratio:>2.2  beach_                ⌫  /│   field: 560 max, 36 high,
          ╰──────────────────────────────────────────────────────╯   track fill, radius CARD 12
             ╭──────────────────────────────────────────────────╮
             │ TOKENS                                            │  autocomplete card (search_card look):
             │  ratio:   Aspect ratio   ratio:>2.2 · 16:9 · 1     │  dropdown fill, rim, radius 14,
             │  res:     Resolution     4k · 1080p · 8k           │  rows 34, MENU role,
             │ VALUES — camera:                                  │  hint in MENU_HINT / mono
             │  Pixel 8 Pro                      2,311 items     │
             │  Sony ILCE-7M4                      904 items     │
             │ ─────────────────────────────────────────────── │
             │ ↑↓ choose · Tab complete · Enter search · Esc     │  foot: keycaps
             ╰──────────────────────────────────────────────────╯

content card header, under the view title (chip row, 32 high, appears when a query is active):
  [Videos ✕] [Ultrawide ✕] [2024 ✕] [+ Filter ▾]        124 results   [Save as smart album]
```

- **Field**: kit `field::input` look, `track` fill, `radius::CARD` 12, 36 high, max
  `settings::SEARCH_W` 560, min 280; search glyph at the start, clear `x` (when non-empty) and
  a `/` keycap hint (when empty and unfocused) at the end.
- **Tokens in the field** are coloured as they are typed: the token key in `accent`, the value
  in `text`, free text in `text`. All mono (`MONO`, so `ratio:>2.2` aligns). An invalid token
  gets a 1.5 px `WARN` underline and a tooltip ("Unknown token `rato:` — did you mean
  `ratio:`?").
- **Chips** (`chip::pill` look): `accent_soft` fill, `CONTROL` text, `x` at the end. One chip
  per top-level token. Free text is not a chip.
- **"+ Filter"** opens a menu of common filters (Type, Date, Orientation, Is…, Camera, Album,
  Tag) that insert tokens.
- **Result count**: `PAGE_SUB`, `text_sub`. Updates as typed (debounce 80 ms; ≤ 50 ms query
  budget).
- **Save as smart album**: kit `button` Elevated (compact, 28 high). Opens the inline name popover
  (flow 4).

## Kit primitives

`field::input`, `search_card` (autocomplete look: rows, chosen-row `accent_soft`, hint foot),
`chip`, `keycap`, `dropdown`, `popover`, `button`. **NEW**: token-coloured text in the field
(iced `rich_text` spans inside the input, or a highlighter overlay), the query parser hookup.

## States

| State | Look |
|---|---|
| Rest, empty | Placeholder "Search photos, videos, music" (`text_sub` — not `text_muted`, spec §8.3) + `/` keycap. |
| Hover | `elevated_border`-coloured 1 px edge appears (light) / `rim` (dark). |
| Focused | Field fill → `widget`, 1 px `accent` edge (inputs are the one kit place with an accent edge on focus, `button.rs` precedent "Tab's focus an accent edge"). Autocomplete opens if there is something to suggest. |
| Typing | Results update live. Autocomplete for the token or value under the caret. |
| Disabled | Library empty: field enabled, but autocomplete only shows tokens. Never disabled. |
| Loading | Query running > 100 ms: a 2 px indeterminate line under the field (accent, 1 s sweep; reduced motion: static 30 %). The previous results stay visible (never blank). |
| Error | Parse error: the bad span is underlined in `WARN`. The query still runs without the bad token; the chip row shows a `WARN` chip "1 filter ignored". |
| No results | The grid shows [empty_state](empty_state.md) "No results" with "Clear filters". |

## Keyboard

| Key | Action |
|---|---|
| `/` or Ctrl+F (anywhere in the Library) | Focus the field, select all its text |
| ↑ / ↓ | Move in autocomplete |
| Tab | Accept the highlighted completion (inserts `token:` or the value + space). With no list, Tab leaves the field (kit focus walk). |
| Enter | Run search (also accepts the highlighted value) and move focus to the first result |
| Esc | Close autocomplete → else clear the field → else blur |
| Ctrl + Backspace | Delete the previous token |
| Backspace at an empty caret position after a chip-backed token | Deletes that token (and chip) |
| Alt + S | Save as smart album |
| Chips | Each chip is a focus stop. Enter / Delete / Backspace removes it. |

## RTL

The field and chip row mirror (search glyph on the right, clear `x` on the left). **The query
text itself is LTR** (tokens are Latin syntax): the field's text direction follows the content's
first strong letter. A query starting with Arabic free text (`بحر type:video`) runs RTL with the
token isolated LTR. Chip labels are translated ("فيديو"), the token in the field is not.

## Motion

Autocomplete: `OPEN` 210 / `CLOSE` 150, opacity + 8 px rise. Chip added: appears at once (no
layout animation, so nothing shifts under the cursor; the chip row reserves its 32 px as soon as
the field has focus). Reduced motion: instant.

## Accessibility

Combobox role, with the list announced and the active option named ("ratio: Aspect ratio,
token"). The result count is announced politely after typing stops (500 ms).

## Open questions

1. Should chips live inside the field (like Gmail) or under it (this spec)? Under it keeps the
   field as plain query text, the PLAN's "the field always shows the equivalent query text".
2. Search scope: always the whole library, or the current view (an album)? Proposed: the current
   view, with an `in:` chip pre-filled that can be removed.
