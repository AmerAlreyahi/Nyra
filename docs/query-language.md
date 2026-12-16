# Query language

_Status: specification (PLAN.md §7). Implemented in Phase 3 (`lucidra-library`); `near:` and
parentheses in Phase 4._

The search field takes free text plus tokens. Free text matches file name, path, tags, title,
artist, album and camera (full-text search). Tokens refine the result.

- Tokens combine with **AND**: `type:video year:2024`
- **OR** between terms: `ext:png OR ext:webp`
- **Negation** with `-`: `-is:screenshot`
- Quote values with spaces: `camera:"pixel 8"`
- Lists with commas: `ext:heic,avif`
- Comparisons: `>`, `>=`, `<`, `<=`, ranges with `..`

Filter chips in the UI are exactly these tokens; the field always shows the equivalent text. Any
query can be saved as a **smart album**, which updates live.

## Tokens

| Token | Examples | Meaning |
|---|---|---|
| `type:` | `type:video`, `type:image`, `type:audio`, `type:raw`, `type:gif` | Kind |
| `ext:` | `ext:png`, `ext:heic,avif` | File extension |
| `ratio:` | `ratio:>2.2`, `ratio:16:9`, `ratio:1` | Aspect ratio (width / height after orientation) |
| `res:` | `res:>=4k`, `res:1080p`, `res:8k` | Long-edge class |
| `w:` `h:` | `w:>=3440` | Width / height in pixels |
| `orient:` | `orient:portrait`, `landscape`, `square` | Orientation |
| `is:` | see presets below | Presets |
| `date:` `year:` `month:` | `year:2024`, `date:2024-06..2024-08`, `date:lastweek` | Date taken |
| `camera:` `lens:` | `camera:"pixel 8"` | EXIF camera / lens |
| `iso:` `f:` `focal:` | `iso:>3200`, `f:<=2.8` | EXIF numbers |
| `duration:` | `duration:>10m`, `duration:<30s` | Media length |
| `size:` | `size:>500mb` | File size |
| `color:` | `color:blue`, `color:#1e90ff` | Dominant colour (nearest in Lab space) |
| `in:` | `in:"D:/Wallpapers"` | Folder or library root |
| `album:` `tag:` | `album:trip`, `tag:wallpaper` | Collections |
| `artist:` `genre:` | `artist:fairuz` | Audio tags |
| `near:` | `near:31.95,35.93,5km` | Within a GPS radius (Phase 4) |

### `is:` presets

| Preset | Means |
|---|---|
| `is:ultrawide` | ratio ≥ 2.2 |
| `is:superwide` | ratio ≥ 3.4 |
| `is:panorama` | detected panorama |
| `is:screenshot` | detected screenshot |
| `is:fav` | favourite |
| `is:dupe` | has an exact or near duplicate |
| `is:burst` | part of a burst |
| `is:live` | live / motion photo pair |
| `is:hidden` | hidden |
| `is:trashed` | in Lucidra's trash |
| `is:unwatched` | video not finished |

### Units

- Resolution classes: `720p`, `1080p`, `1440p`, `4k` (long edge ≥ 3840), `5k`, `8k`.
- Durations: `s`, `m`, `h` (`1h30m` allowed).
- Sizes: `kb`, `mb`, `gb` (base 1024).
- Relative dates: `today`, `yesterday`, `lastweek`, `lastmonth`, `lastyear`.

## Examples

```
is:ultrawide tag:wallpaper -is:dupe        ultrawide wallpapers, no duplicates
type:video duration:>10m res:>=4k          long 4K videos
year:2023 orient:portrait camera:pixel     portraits from a Pixel in 2023
size:>500mb type:video in:"E:/Phone"       big videos on the phone backup drive
artist:fairuz type:audio                    songs by Fairuz
```

## Implementation rules

- Parsed by a dedicated parser (hand-written or `winnow`/`chumsky`) into an AST, compiled to
  **parameterised SQL** — user input is never interpolated into SQL.
- Unknown tokens are treated as free text and flagged in the UI, never an error.
- Every token has unit tests; the parser has a fuzz target.
- Autocomplete offers token names and values present in the library (cameras, albums, tags).
