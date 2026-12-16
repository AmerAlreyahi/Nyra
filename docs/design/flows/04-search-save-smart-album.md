# Flow 4 — Search → save as smart album

Screens: **Library / search with chips + autocomplete**, **Library / zero results**, **Library /
smart album**, **Smart albums list**. Components: [filter_bar](../components/filter_bar.md),
[media_grid](../components/media_grid.md), [empty_state](../components/empty_state.md).

```mermaid
flowchart TD
  A[User presses / in Library] --> B[Field focused · autocomplete shows tokens]
  B --> C[Types 'is:ul' → completes is:ultrawide · Tab]
  C --> D[Types 'tag:wall' → value suggestions from DB · Enter]
  D --> E{Results?}
  E -- yes --> F[Grid shows 342 results · chips Ultrawide ✕ · wallpaper ✕ · Save as smart album]
  E -- no --> G[Zero-results empty state · Clear filters]
  F --> H[Alt+S / click Save as smart album]
  H --> I[Popover: Name 'Ultrawide wallpapers' prefilled from chips · icon · Pin to sidebar ✓ · Save]
  I --> J{Name valid & unique?}
  J -- no --> I2[Inline: An album with this name exists · Replace / Rename]
  J -- yes --> K[Smart album created · appears in sidebar · view switches to it · toast Undo]
  K --> L[Live: new matching files appear automatically]
  D -. parse error .-> P[Bad span underlined WARN · query runs without it · chip '1 filter ignored']
```

## Steps

| # | Screen | User action | System response |
|---|---|---|---|
| 1 | Library (any view) | Presses **/** | The field gets focus; the chip row reserves its 32 px (no shift later); autocomplete shows the token list (Type, Ratio, Resolution, Is, Date, Camera…). |
| 2 | Library / autocomplete | Types `is:ul` | Value list filters to `ultrawide (ratio ≥ 2.2) · 1,204`. **Tab** accepts → `is:ultrawide ` in the field, a chip "Ultrawide" appears, the grid updates (≤ 50 ms). |
| 3 | Library / autocomplete | Types `tag:wall` | Values from the DB: `wallpaper · 512`. **Enter** accepts and runs. Focus moves to the first result. |
| 4 | Library / search results | — | Header: `PAGE_HEAD` "Search", `PAGE_SUB` "342 results"; chips; **Save as smart album** button. The grid keeps the view's layout. |
| 5 | Library / search results | Removes a chip (click ✕ or focus + Delete) | The token disappears from the field; results update. |
| 6 | Library | **Alt+S** or clicks **Save as smart album** | Popover anchored to the button: Name field (prefilled "Ultrawide · wallpaper", selected), icon picker (8 glyphs), "Pin to sidebar" switch (on), the query shown read-only in mono (`is:ultrawide tag:wallpaper`), **Save** (accent) / Cancel. |
| 7 | Library | Types a name, **Enter** | The smart album is saved (`smart_albums` row + change_log). It appears in the sidebar under Smart albums; the view switches to it (header shows its name and the query as a subtitle with **Edit query**). Toast "Smart album created · Undo" (8 s). |
| 8 | Smart album | Later, a new ultrawide wallpaper is added to a root | It appears in the album by itself (the album is a saved query). |

## Edge cases

| Case | Behaviour |
|---|---|
| Zero results | [empty_state](../components/empty_state.md) "No results" with the query shown; **Clear filters** (Esc). The save button stays enabled (an empty smart album is valid: it fills later). |
| Parse error | The bad span is underlined; a tooltip suggests a fix; the rest runs; chip "1 filter ignored" (`WARN`). Save is disabled until it is fixed (a saved query must parse). |
| Duplicate name | Inline error in the popover: "You already have 'Ultrawide wallpapers'" + **Replace** / keep editing. |
| Free text only (`beach`) | Allowed; the album's subtitle shows `beach`. |
| Query depends on an offline root (`in:"E:/…"`) | Saved; the album shows its offline banner when that root is offline. |
| Query takes > 100 ms (huge library, complex) | The 2 px loading line under the field; old results stay until new ones arrive. |
| Undo after save | Removes the smart album and returns to the search results. |

## Keyboard path

`/` → `is:ul` → `Tab` → `tag:wall` → `Enter` → (results) → `Alt+S` → type name → `Enter` →
`Esc` (toast dismiss is not needed: it fades). Edit later: focus the album in the sidebar →
`F2` (rename) or `Enter` → **Edit query** (`Ctrl+F` focuses the field with the album's query).
