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
- **AC-SO-4 Quality** is worked out from what the library already knows, and for a photo also from its
  pixels, once they were looked at (AC-SO-11).
  - *A photo:* the pixels it really holds. Until it was looked at, that is its dimensions, less what
    compression took: a JPEG with fewer than 0.2 bytes a pixel (WebP, HEIC, AVIF and JPEG XL: 0.1) counts for that much
    less; a format that loses nothing counts whole. Very high from 12 megapixels, High from 5,
    Medium from 2, Low under that.
  - *A video:* its lines as people call them (1920 × 800 and a phone's 1080 × 1920 are both 1080p),
    then its bytes a second. 4K and up is Very high, 1080p and 1440p High, 720p Medium, less Low.
    The Videos page's headings are the lines.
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
- **AC-SO-11 Quality looks at the picture.** A 4K file of half a megabyte can look worse than a good
  720p one: it was enlarged, or saved too hard, or both. Its dimensions and bytes don't say so, so
  Nyra measures how much of its width is really there.
  - *What is measured:* the fine detail left in the light, at full and at half size; the 8 × 8 grid
    a hard compression leaves, in the light and in the color; and the bytes a pixel took. What they
    are worth was learned from photos saved well and badly in known ways
    (`scripts/train-quality.py`). A 4K photo enlarged from 960 × 540 then counts for about what it
    was made from.
  - *What is no fault:* a blurred background, fog, grain, a plain sky. The sharpest part of a
    picture speaks for it, and in doubt the picture is believed. One with nearly nothing in it to
    tell by keeps the answer of AC-SO-4, and so do drawings (SVG), GIFs, RAW files and the
    pictures of a server.
  - *When:* only once the Timeline or a folder is sorted by Quality. From then on a thread of the
    lowest priority measures one photo at a time, those with the fewest bytes for their pixels
    first, and waits whenever the app or a film needs the computer. The order settles while it
    runs: after 5 seconds, then less and less often, and at the end.
  - *Kept:* in `quality.db` beside the library, by the file's content, so a moved or renamed photo
    is not measured again. The library's own format does not change, an older Nyra opens it as
    before, and the file can be deleted at any time.
  - *What it cannot tell:* taste. It does not know if the colors are beautiful, only if compression
    crushed them. A photo that is out of focus everywhere looks the same as an enlarged one, and
    grain added on purpose looks like detail.

## The glass

The menu is style E in Liquid Glass, with a lighter frost than the other menus
(`glass::frosted_clear`, `Style::clear_material`): the picture behind stays a picture. Its words keep
4.5:1 over a white photo in the dark theme and over a black one in the light theme (measured with
both, a ticked row included).

## Tests

`library/sort_tests.rs` (`ac_so_1` to `ac_so_9`), `lucidra-core` `sorting_tests.rs`, goldens
`sort-menu-*` and `sort-folder-*` (`tests/sorting.rs`), and `tests/library_perf.rs`
`ac_so_10_sorting_100k_items`. AC-SO-11: `lucidra-media` `image/quality/tests.rs` (the measure),
`lucidra-library` `quality_tests.rs` (when, and what is kept), `library/sort_tests.rs` (the order).
`cargo run --release -p lucidra-media --example picture_quality -- PHOTO...` says what it sees in
your own.

## Out of scope

Sorting Favorites, search results, people and categories; grouping apart from sorting; a sort of its
own for each folder.
