# empty_state

## Purpose

What a view shows when it has nothing to show. It must always say **why** and offer the **one
next action**. Never a blank grid, never an illustration of a cartoon, never a dead end. Kinds:
first run (no folders), empty view (no albums yet), **zero results** (filters), offline source,
empty trash, nothing playing.

## Anatomy

```
centred in the content card, max width 420, optically a little above centre (40 % from the top)

                         ┌────────┐
                         │  (📁)  │      glyph tile: 56 × 56, radius CARD 12, accent_soft fill,
                         └────────┘      24 px Lucide glyph in accent
                    Add your first folder              CARD_HEADING 14 → PAGE_TITLE 16 Semibold, text
       Lucidra reads the folders you already have.      NOTE 12, text_sub, max 2 lines, centred
            Nothing is copied or uploaded.
                 [ Add folder ]  [ Learn how ]           CTA (accent, 44) + Quiet button
                       Ctrl + O                          keycap hint (KEYCAP), text_sub
```

- One glyph tile (kit `choice_card` tile proportions: `settings::TILE` 40 → 56 for this use,
  NEW), headline, body, **one** primary CTA, at most one secondary (Quiet), the shortcut as a
  keycap.
- The headline states the situation in plain words; the body says why or what happens; the CTA
  is a verb.

## Catalogue

| Where | Glyph | Headline | Body | Primary | Secondary |
|---|---|---|---|---|---|
| Library, no roots (first run skipped) | `folder-plus` | Add your first folder | Lucidra reads the folders you already have. Nothing is copied or uploaded. | Add folder (Ctrl+O) | Learn how |
| Search / filters, 0 results | `search` | No results | Nothing matches `type:video ratio:>3.4`. | Clear filters (Esc) | Search all folders (if scoped by `in:`) |
| Smart album, 0 items | `list-filter` | Nothing here yet | This album shows items that match `is:ultrawide tag:wallpaper`. It updates by itself. | Edit query | — |
| Albums, none | `images` | No albums yet | Select photos in the Timeline and choose Add to album. | Go to Timeline | — |
| Favourites, none | `heart` | No favourites yet | Press Ctrl+D on any photo or video. | Go to Timeline | — |
| Trash, empty | `trash-2` | Trash is empty | Items you delete stay here for 30 days. | — (no CTA) | — |
| Duplicates, none found | `copy` | No duplicates found | Checked 12,408 items. | Scan again | Change similarity |
| Root offline (folder view) | `unplug` | "Photos-SSD" is not connected | Connect the drive to see these 3,201 items. Their details stay searchable. | Retry | Remove folder |
| Indexing, nothing yet | logo spinner 24 (not a glyph) | Reading "Pictures"… | 1,204 files found so far. Photos appear as they're ready. | — | Pause |
| Music, none | `music` | No music found | Add a folder with music, or turn on Music in a folder's settings. | Add folder | — |
| Now playing, empty | `disc-3` | Nothing playing | Open a song or a folder of music. | Open (Ctrl+O) | Go to Music |
| Sources, none (Phase 5 placeholder) | `server` | Connect a server | Immich, Navidrome or Jellyfin. Nothing is sent until you connect. | Connect | — |

Copy is final English; Arabic translations go through the translation module (PLAN §5.3).

## Kit primitives

`button` (Accent CTA 44, Quiet), `icon::icon`, `text` roles, `keycap`. Same build as the kit's
Extensions empty state (`settings::EMPTY_GLYPH` 20, `EMPTY_PAD_Y` 24) scaled up for a full view.

## Sizes and tokens

| Part | Value |
|---|---|
| Max width | 420 |
| Vertical position | the block's centre at 40 % of the card's height |
| Tile → headline | 16 |
| Headline → body | 6 |
| Body → buttons | 18 (`SECTION_GAP`) |
| Buttons gap | `space::GAP` 6 → 8 |
| Small variant (inside a panel, e.g. no tags in the info panel) | no tile; glyph 20 inline, `NOTE` text, a Quiet button |

## States

| State | Look |
|---|---|
| Rest | As anatomy |
| Hover / pressed / focused | The buttons' kit states. The first focus stop on Tab is the primary CTA. |
| Disabled | A CTA that cannot work (e.g. Retry while the drive is still absent) stays enabled and re-checks; it never greys out. |
| Loading | Indexing variant: logo spinner + live count (updates at most 4× a second, `motion::BEAT` 250 ms). |
| Error | An error is not an empty state: errors use the kit `error_card` (danger icon, plain headline, one fix). |

## Keyboard

The primary action's shortcut works anywhere in the view (shown as a keycap). Tab reaches the
CTA, then the secondary. Esc on the zero-results state clears the filters (same as in the
filter bar).

## RTL

The block is centred, so nothing moves; the text centres; buttons' order mirrors (primary at
the right). Query snippets inside the body (`type:video`) are isolated LTR mono.

## Motion

Appears with no animation when a view first loads. Zero results ↔ results while typing: swap
without animation (no flicker: the results' grid keeps the old results until the new query
returns, then switches once). Reduced motion: same.

## Accessibility

The headline is a heading; the body is linked as its description. The glyph tile is
decorative.

## Open questions

1. A one-line "tip" link under the first-run state ("Try `is:ultrawide`")? Proposed: only in the
   zero-results state, as a suggestion built from the user's data.

## Implemented (review PR 1, `crates/lucidra-kit/src/empty_state.rs`)

- The body is broken into lines by the kit (greedy, at the block's width) and each line is
  centred on its own: on stock iced a centred RTL line is placed twice and a mixed Arabic /
  Latin line can be laid out wider than its room (PORTING.md, known gaps).
- The primary CTA is built here (44 high, label + 22 px each side, `themes::on(accent)` text):
  the kit's `compact_accent` hard-codes `ON_ACCENT`, which fails on Iris in Daylight.
- `placed` centres the block at 40 % of the height (2 : 3 space above and below).
- Viewer use: "Open a photo" (`image-plus`), Open file… (Ctrl+O), Go to library.
