# Image viewer review and breaker findings (2026-12-06)

Change under review: the eight commits up to `5482b5f` (branch `claude/image-viewer`). Reviewer verdict: **changes
requested** (2 blockers, 11 should-fix, nits). Breaker: 2 crashes, 4 memory / time failures, 1
wrong-state bug, minor items; repro media from the breaker's generators (scratch, not committed).
Fixed on the same branch after merging `claude/sleepy-cannon-e4uhiu` (audio review fixes). Each
fix has a test named after its finding (`b1_…`, `s4_…`, `breaker8_…`, `nit_…`); numbers in
`docs/perf.md` "Image viewer — review fixes".

## Blockers

| # | Finding | Fix | Test |
|---|---|---|---|
| B1 | Whole-file read, no cap; FIFO / `/dev/zero` hang or exhaust memory | `decode::read`: stat (regular files only) → open → handle checked again → ≤ 512 MB → one allocation, `take(cap+1)` | `b1_fifo_is_refused_without_blocking`, `b1_a_device_is_refused_unread`, `b1_a_file_over_the_cap_is_refused_before_it_is_read` |
| B2 | gzip SVG inflated without limit (2 MB → 2 GB) | bytes starting `1f 8b` refused as `.svgz` | `b2_a_gzip_svg_is_refused_not_inflated` |

## Should-fix

| # | Finding | Fix | Test |
|---|---|---|---|
| 1 | No total memory cap across concurrent decodes | `image::budget`: 1.5 GiB shared; each job reserves the file + its decode (from the header) before it allocates, waits otherwise; no hold-and-wait | `s1_*` (budget.rs) |
| 2 | JXL check ignores f32 planes | refused above the budget at 32 B/px (≈ 50 MP) | `s2_a_jpeg_xl_bomb_is_refused_by_its_header` |
| 3 | No libjpeg-turbo scan limit | `set_scan_limit(500)` | — (no progressive-bomb fixture; one line) |
| 4 | Failed screen decode after a preview: silent, retried forever | `Done::Failed` names its stage; an open failure shows the card over a preview, zoom dimmed, not retried while shown | `s4_a_failed_open_after_the_preview_shows_the_card_and_is_not_retried`, `s4_a_failed_full_level_keeps_the_screen_level` |
| 5 | Relative CLI path blanks the image, decodes it twice | `std::path::absolute` in `main.rs` | `s5_a_relative_path_is_made_absolute` |
| 6 | Full levels never dropped | the screen level is kept as `spare`; a slot that stops being current goes back to it, its full job cancelled | `s6_the_full_level_gives_way_to_the_screen_level_when_not_current` |
| 7 | 0-byte entries pile up in the LRU | slots with no level leave with the window | `s7_entries_with_no_pixels_leave_with_the_window` |
| 8 | libjpeg-turbo notices not shipped | `LICENSES/libjpeg-turbo.txt` (LICENSE.md + README.ijg LEGAL ISSUES), IJG sentence in README | — |
| 9 | Branch behind `main` | merged `claude/sleepy-cannon-e4uhiu` (merge commit, audio behaviour kept) | full gate |
| 10 | Inno lacks `ChangesAssociations=yes` | added | CI installer smoke |
| 11 | CI supply chain | `ilammy/setup-nasm` pinned by SHA (v1.5.2, nasm 2.16.01); Pillow 12.1.1 | CI |

## Breaker

| # | Finding | Fix | Test |
|---|---|---|---|
| 1 | Deep SVG (4,000 `<g>`) overflows a decode thread's stack: the app aborts | markup scan before roxmltree: depth > 256 refused, entities holding markup refused; pool threads 8 MiB (margin) | `breaker1_a_deep_svg_is_an_error_not_a_stack_overflow` (2 MiB thread), `breaker1_the_scan_sees_through_comments_cdata_and_quotes` |
| 2 | SVG `<image href>` reads any local path (`/dev/zero`) | resolver: `data:` rasters only, ≤ 64 MB decoded; nested SVG images not drawn (ponytail) | `b2_an_svg_image_reads_no_file_from_the_disk` |
| 3 | JXL bomb 12000² (31 s, 4.3 GB) | as should-fix 2 | as should-fix 2 |
| 4 | Large PNGs: copies, halving overshoot (20000 → 5000), wasted full decode, levels past MAX_SIDE | RGBA copy past 1 GiB refused from the header; halving stops at the first step below 2 × MAX_SIDE, the last step is an area average to MAX_SIDE; sides of 1 halve; `full_long_side` skips a full decode that equals the screen level | `breaker4_halving_never_goes_below_max_side`, `breaker4_an_image_whose_rgba_copy_passes_the_limit_is_refused`, `breaker4_the_full_level_size_is_known_from_the_header`, `breaker4_no_full_decode_that_gives_the_screen_level_again` |
| 5 | Any turbo error → unscaled zune decode (+ a `to_vec` copy) | libjpeg warnings (truncated) keep turbo's scaled pixels; the fallback reserves its decode; no copy | `breaker5_a_truncated_jpeg_is_decoded_dct_scaled` |
| 6 | EXIF thumbnail claiming 18000 × 12000 decoded (864 MB) | thumbnail size and aspect read from its header first, ≤ 1024 px, decoded size must match | `breaker6_an_exif_thumbnail_claiming_a_huge_size_is_not_decoded` |
| 7 | 1 GB file named `.jpg` read whole | as B1 | as B1 |
| 8 | An error is permanent for the session | leaving the window cancels the slot and forgets the error; it is evicted (no pixels) | `breaker8_an_error_is_tried_again_on_a_later_visit` |
| 9 | Card + live 100 %; `Error::Empty` text; absurd SVG size; levels > MAX_SIDE; CLI `--` / several paths; in-flight results after cancel | zoom `None` over the card; own EN + AR text; size clamped to 65535; halving fix; `--` supported, first path opens (ponytail); `live_slot` drops results of a cancelled slot | `s4_…`, `breaker9_an_absurd_svg_size_is_clamped`, `breaker9_a_result_in_flight_at_the_cancel_is_dropped` |
| 10 | Upload burst on wgpu + lavapipe (blank ~1.2 s, RSS 1.2 GB) | not reproducible without a GPU: manual test step 7b | owner |

## Nits

| Nit | Status |
|---|---|
| HiDPI: first screen decode at scale 1 before the scale factor arrives | kept, listed in the spec: the 1× level shows first (no blank) and the 2× one refines it; deferring the first decode until the scale arrives would delay every open on a 1× display |
| Truncated JPEG slow path | fixed (breaker 5) |
| `mirror()` duplicate | `orient::mirror` (in place; EXIF 2 no longer copies) |
| Dead `Viewer.details` / `Msg::Details` | removed |
| `<svg:text` | seen by the scan (`nit_svg_text_with_a_namespace_prefix_is_seen`) |
| SVG reads local images | breaker 2 |
| Pool size | at most 6 threads |
| Several CLI paths, no `--` | breaker 9 |
| Show in folder lossy on Windows | unchanged (no injection possible; noted) |
| Stale AVIF comment | fixed |
| RTL / LTR edge button 12 px off the design beside the floating panel | fixed (goldens `viewer-info-*`) |
| Path row `…عقبة.jpg` vs design `…041.HEIC`; `.HEIC` / `.NEF` fixture names | listed in the spec's differences |
