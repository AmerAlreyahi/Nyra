# Porting OpenCircle's kit to `lucidra-kit`

Source: OpenCircle `src/shared/kit` (67 files, ~28k lines), copied 2026-12-06 as an
independent copy (PLAN.md §0, §5.1). Every copied `.rs` starts with the OpenCircle MIT
notice (`LICENSES/MIT-OpenCircle.txt`); Lucidra's changes are GPL-3.0-or-later. Files
written for Lucidra start with an SPDX GPL line. `tests/architecture.rs` checks both.

## What was copied

- `src/shared/kit/*.rs` → `src/*.rs`; the kit's `mod.rs` became `lib.rs`.
- `testing/{golden,shot,gallery,mod}.rs` → `src/testing/` (behind the `testing` feature).
- Assets (`assets/`): Inter, Noto Sans Arabic and JetBrains Mono subsets (OFL 1.1), the
  Lucide icon subset font and its `subset.sh` (ISC). Licences also in the repo's
  `LICENSES/` (`OFL-*.txt`, `ISC-Lucide.txt`).

## What was removed, and why

| Module | Why |
|---|---|
| `recording` | Screen-recording widgets (OpenCircle feature). |
| `loupe`, `area` | Snip's magnifier and area-selection chrome. |
| `markdown`, `code_colors`, `bubble` | The AI chat; pulled `iced_selection` and `syntect`. |
| `shortcut_field` | Shortcut-recording field (the brief listed it; re-add when Settings needs rebinding). |
| `hero`, `thumb` | Settings feature previews and Studio's Steps strip. |
| `tip_hint`, `what_card` | OpenCircle's onboarding tips ("What can I do?"). |

Their gallery sheets went with them.

**Kept, though the brief suggested removing them:** `keycap` and `key_hint`. `segmented`,
`option_list` and `nav_card` use them, and Lucidra needs them for its keyboard-first UX
(`?` shortcut sheet, PLAN.md §5.3).

Everything else is kept: tokens, themes (the 9 left after themes-cleanup, incl. Daylight and Sapphire), looks, motion,
text/fonts, icon, button, icon_button, card, choice_card, chip, colour, colour_picker,
dropdown, option_list, option_bar, field, text_area, floating_card, focus, grip, header,
height_of, divider, dotted, edge_slide, error_card, logo, modal, nav_card, page_head,
panel_frame, popover, progress, scale, scroll, search_card, section, segmented, setting_row,
side_panel, slide_over, slide_pages, slider, spinner, surface, table, theme_preview, toast,
tooltip, wrap, dir (RTL).

## What changed

- **iced:** stock crates.io iced 0.14 with `wgpu` + `tiny-skia` (`iced::Renderer` is the
  fallback renderer, ADR 0001). OpenCircle's vendored patches (`iced_tiny_skia`, `iced_winit`,
  `iced_graphics`, `cosmic-text`, `softbuffer`, `iced_selection`) are **not** used.
- **Headless renders** (`testing::shot`): the renderer is `iced::Renderer::Secondary(
  iced_tiny_skia::Renderer)`, drawn into a tiny-skia pixmap. No GPU or window is touched,
  so tests run in GPU-less containers. Widget code names no renderer
  (`architecture::widgets_are_renderer_agnostic`).
- **Frame damage:** OpenCircle's patched `Layer::frame_damage` became `shot::frame_damage`,
  stock `iced_tiny_skia`'s compositor logic (`damage::diff` + `Layer::damage`).
- **Paths:** `crate::shared::kit::…` → `crate::…`. `crate::shared::picture::write_png` and
  `platform::capture::decode_png` → `testing::{write_png, encode_png, decode_png}` (`png` crate).
  `crate::app::offscreen::paint` → `testing::shot::paint`.
- **Direction:** `dir::rtl()` fell back to OpenCircle's `app_language`; now it falls back to
  `dir::set_default(rtl)`, which the app sets. `testing::arabic()` only scopes RTL.
- **Fonts in tests:** system faces are removed from the font system when the `testing`
  feature is on (was `cfg(test)`), not on Windows. A render then depends only on bundled fonts.
- **Logo:** OpenCircle's accent-tinted tone-ramp mark is replaced by the owner's
  arched-window logo (`assets/logo/logo-<32|64|128|256>.png`, made by
  `packaging/icons/make-icons.py`; fixed colours, it does not follow the accent). `logo::window_icon` was removed (the app owns its window icon).
- **Colours:** the last literal colours in components (card, option_bar, theme_preview)
  moved to `tokens::fixed` (`MINI_PANE_TINT`, `MINI_LINE`, `MIXED_SWATCH`, `GLASS_LINE`).
- **`button::cta_label`** lays out in reading order (it used `row!`).
- **Gallery:** every sheet is drawn at 1x **and** 2x. The Arabic column is built right to
  left as a whole (`dir::scope(true)`; OpenCircle only scoped a few sheets).
- **Environment variables:** `OPENCIRCLE_*` → `LUCIDRA_*`:
  `LUCIDRA_UPDATE_GOLDEN=1` (rewrite goldens), `LUCIDRA_GOLDEN_OUT=<dir>` (write what was
  drawn when a golden differs; CI uploads it), `LUCIDRA_RENDER_SCALES_OUT`, `LUCIDRA_RENDER_DIR`.
- **Golden comparison:** Linux only (`golden::enabled`, ADR 0001). The tolerance is
  OpenCircle's: a pixel counts when a channel is off by more than 24, and a golden fails
  when more than 0.1% of its pixels count.

## Goldens

- `tests/fixtures/kit/<component>-<theme>@<scale>x.png`: Daylight and Sapphire, 1x and 2x.
  Each sheet has three columns: the state name, Latin LTR, and Arabic RTL.
- `tests/fixtures/screens/`: OpenCircle's toast goldens (1x).
- Rewrite them with `LUCIDRA_UPDATE_GOLDEN=1 cargo test -p lucidra-kit`, then look at every
  changed PNG.

## Public rendering API (feature `testing`)

```rust
pub fn render_png<'a, Message: 'a>(
    view: impl FnOnce() -> iced::Element<'a, Message>,
    logical_size: iced::Size,
    scale: f32,
    theme: lucidra_kit::testing::ThemeId,       // Daylight | Sapphire
    direction: lucidra_kit::testing::Direction, // Ltr | Rtl
    path: &std::path::Path,
) -> std::io::Result<()>;

pub fn render_rgba<'a, Message: 'a>(view, logical_size, scale, theme, direction)
    -> (u32, u32, Vec<u8>);
```

`view` is a closure because kit parts read the theme and direction while they are built.
Both are set on the calling thread only for the render, then restored. The output is
`logical_size * scale` physical pixels over the theme's window colour.

Use it from another crate:

```toml
[dev-dependencies]
lucidra-kit = { path = "../lucidra-kit", features = ["testing"] }
```

```rust
use lucidra_kit::testing::{Direction, ThemeId, render_png};
for theme in ThemeId::ALL {
    for dir in Direction::ALL {
        for scale in [1.0, 2.0] {
            let path = format!("design/screens/viewer/{}-{}@{scale}x.png", theme.id(), dir.id());
            render_png(|| viewer_view(&mock), iced::Size::new(1280.0, 800.0), scale, theme, dir,
                std::path::Path::new(&path)).unwrap();
        }
    }
}
```

Also in `testing`: `golden::check` / `golden::compare` (compare with a committed PNG), and
`shot::render_with_at` (render after hover/press/click events).

## Gallery window

Run the gallery in a window:

```sh
cargo run -p lucidra-kit --example gallery --features testing
```

It has theme and direction toggles. With no display, render the same view headlessly with
`-- --png <dir>`.

## Lucidra additions

- **Icons:** the subset font now holds 174 Lucide 0.469.0 glyphs (media transport, viewer,
  library, sources; `subset.sh`, rebuilt from `npm pack lucide-static@0.469.0` with
  `LUCIDE_TTF=<path> sh subset.sh`; the 107 earlier glyphs are byte-identical). `Icon` has 155
  variants (`Icon::ALL` is public); `directed()` also swaps `ChevronLeft`/`ChevronRight`.
  Lucide 0.469.0 has no `funnel`: `Icon::Filter` is the older `filter`. The icon sheet is now a
  grid, 12 icons a row.
- **`media`** (spec §3.4, §9): `stage` (Theme / Black / Grey / Checker / Video), `checker`,
  `scrim_top` / `scrim_bottom` / `scrims` (linear gradients, no shadow), `card` and `card_edge`
  (floating card over media), `select_ring`, `glass_pill`, `primary_button` (44 px, 20 px
  glyph), `cover` / `contain` / `clip`, and `themed` / `chrome_dark` (a subtree built, laid out
  and drawn in another theme, overlays included: the Player's always-dark chrome). Tokens:
  `tokens::media`.
- **`testing::mock`**: generated placeholder photos (`Scene`: Sunset, Mountains, CityNight,
  Portrait, Dunes, Beach, Abstract) as RGBA or a cached `image::Handle`, deterministic by seed.
- **`testing::render_rgba_in`**: `render_rgba` in any `&'static Theme` (design renders with a
  proposed accent).

## Known gaps

- **No group fade.** iced 0.14 has no subtree opacity, so spec §4.7's `fade::scoped(alpha, ..)`
  is not built: it needs every kit style closure to read a fade factor. Static design renders
  show chrome either fully shown or hidden.
- **Image clipping on tiny-skia.** `container::clip(true)` only narrows the viewport, which the
  image widget ignores: a `ContentFit::Cover` image spills over its neighbours. Use
  `media::cover` / `media::clip` (a layer of the widget's bounds).

- **Stock text stack, RTL:** OpenCircle patched cosmic-text (a wrapped line broke only inside
  a one-direction run) and iced_graphics (a one-line RTL text with an alignment was placed
  twice). On stock crates:
  - Mixed Arabic/Latin lines can wrap where OpenCircle cut them with "…" (see the `card`
    sheet's Arabic chat title).
  - Two `text_area` RTL editor tests are `#[ignore]`d: the placeholder at the right edge,
    and the caret following the typed text's direction.
  
  Fix upstream or port the patches; no vendored crates were added.
- **Damage-based perf helpers** (`shot::redrawn`, `frame_times`, `frames_of`, `damage`) use
  stock damage. They are kept for later perf tests; their numbers are not comparable to
  OpenCircle's.
- Some sample texts in the gallery sheets are still OpenCircle's (Snip, Translate, Labs).
  They are test data only. Replace them when Lucidra's own screens exist.
- `card::card` (the info card) does not align its content to the end in RTL.
- Glass/blur materials stay unported (as in OpenCircle). Elevation is rims only
  (`no_drawn_shadows`).
- 2x goldens make `tests/fixtures/kit` about 11 MB (234 PNGs).
