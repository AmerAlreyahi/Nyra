# Spec SO: sorting photos and videos

Owner, 2027-01-01: sort pictures and videos "like how windows sort": by size, dimensions, quality
and the other ways. The menu was drawn with the app's own renderer, and the owner chose that
drawing ("Build this menu"). Music has its own filters (`music-filters.md`), and the Films page its
own order; neither changes here.

## Acceptance criteria

- **AC-SO-1 The button and its menu.** The Timeline, the Videos page and a folder have a button at
  the end of their head that says how they are sorted: "Size · Largest first". It opens the app's
  menu: what to sort by, a hairline, then the two ways in that key's own words (Newest / Oldest
  first, Largest / Smallest first, Best / Lowest first, Longest / Shortest first, A to Z / Z to A).
  The chosen key and way are ticked. A new key starts the way most people want it: words from A, all
  else from the newest, the largest or the best. Arrows, Enter and Esc work as in every menu.
- **AC-SO-2 Name** is as Windows orders names: `IMG_2` before `IMG_10`, capitals and accents
  ignored, signs first, then figures, then letters. Headings: `#`, `0–9`, then each letter.
- **AC-SO-3 Size, dimensions and length** have headings by band: over 1 GB, 100 MB, 16 MB, 1 MB and
  under; over 24, 8 and 2 megapixels and under; over 1 hour, 20, 5 and 1 minutes and under.
- **AC-SO-4 Quality** is worked out from what the library already knows. No file is opened for it.
  - *A photo:* the pixels it really holds. That is its dimensions, less what compression took: a
    JPEG with fewer than 0.2 bytes a pixel (WebP, HEIC, AVIF and JPEG XL: 0.1) counts for that much
    less; a format that loses nothing counts whole. Very high from 12 megapixels, High from 5,
    Medium from 2, Low under that.
  - *A video:* its lines as people call them (1920 × 800 and a phone's 1080 × 1920 are both 1080p),
    then its bytes a second. 4K and up is Very high, 1080p and 1440p High, 720p Medium, less Low.
    The Videos page's headings are the lines.
  - It does not see blur, noise or a picture scaled up: those need the pixels.
- **AC-SO-5 The rest.** Date taken and Date modified keep the day headings and the year rail. Type
  puts a format's endings together (JPG and JPEG). Folder goes by the folder's name. Under any key,
  items with the same value stay newest first, and items whose value is not known come last, both
  ways.
- **AC-SO-6 Remembered.** Each of the three pages keeps its own sort in `settings.toml`
  (`library.timeline_sort`, `videos_sort`, `folders_sort`), through filters, rescans and restarts.
- **AC-SO-7 The viewer follows.** A photo or video opened from a sorted page steps through it in that
  order.
- **AC-SO-8 Every language.** The keys, ways and headings are in all ten, LTR and RTL.
- **AC-SO-9 Every window.** Where the head is short of room, the button drops its way, then its
  words. In the smallest window with the sidebar open the page's title gives its place up. The menu
  stays under its button and inside the window.
- **AC-SO-10 Fast.** 100,000 items sort within 20 ms, by name within 120 ms the first time
  (`docs/perf.md`).

## The glass

The menu is style E in Liquid Glass, with a lighter frost than the other menus
(`glass::frosted_clear`, `Style::clear_material`): the picture behind stays a picture. Its words keep
4.5:1 over a white photo in the dark theme and over a black one in the light theme (measured with
both, a ticked row included).

## Tests

`library/sort_tests.rs` (`ac_so_1` to `ac_so_9`), `lucidra-core` `sorting_tests.rs`, goldens
`sort-menu-*` and `sort-folder-*` (`tests/sorting.rs`), and `tests/library_perf.rs`
`ac_so_10_sorting_100k_items`.

## Out of scope

Sorting Favorites, search results, people and categories; grouping apart from sorting; a sort of its
own for each folder.
