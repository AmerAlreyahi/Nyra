> **Brand art delivered (2026-12-15):** the owner's arched window opening on a moonlit night.
> - App icon: `source/icon.jpeg` (2048 px, navy square). `packaging/icons/make-icons.py` makes the
>   `.ico` (rounded square, transparent corners), the `.icns` (Apple grid, 10 % inset), the Linux PNGs
>   and the MSIX assets. At 32 px and under it uses a zoomed crop (the arch and the moon), because the
>   whole scene turns to mush. `icon-sizes.png` shows every size at 1x and 2x on a light and a dark
>   taskbar strip.
> - In-app logo: `crates/lucidra-kit/assets/logo/logo-<32|64|128|256>.png` (the window on a
>   transparent background, optimised from the 2048 px original, which is not committed). Rebuild with
>   `python3 packaging/icons/make-icons.py <path to logo.png>`. Its colours are fixed; it does not
>   follow the theme's accent.
> - The three logo proposals below are history; **Iris stays the working accent.**

# Lucidra brand proposals: accent colour and logo

Status: **proposals for the owner to choose from** (PLAN §16, design quality bar). Until the
owner picks, **accent option A (Iris) and logo option A (Prism play) are the defaults** in every
screen render and golden.

Lucidra must have its own identity and not look like a re-skinned OpenCircle. OpenCircle's accent
is **`#2563eb`** (blue-600) in Daylight and **`#38bdf8`** (sky-400) in Sapphire
(`src/shared/kit/themes.rs`). Options A and B are at least 35° of hue away from both. Option C is 25–27° from the Sapphire sky-blue, which is noted below.
None of them reuses a semantic colour of the kit (`SUCCESS #34d399`, `DANGER #fb7185`, `WARN
#f59e0b`, `REC`, `AMBER`). Where an option comes close to one, it is noted.

## Accent options

Each option has a Daylight value (dark enough to read as text on light surfaces) and a Sapphire
value (light enough to read on deep blue). `accent_soft` follows the kit's pattern: accent at
12 % alpha in Daylight and 18 % in Sapphire. `card_ring` (Daylight only) is accent at 18 %.

Contrast is WCAG 2.x, computed with the kit's `themes::contrast()` formula against each theme's
opaque surfaces (`themes.rs`). Targets: **≥ 4.5:1** for accent used as text or icon (links,
active glyphs, the selected-row label), **≥ 3:1** for UI components (scrubber fill, toggles,
focus ring). Text on an accent fill uses `themes::on()`: the kit's dark `ON_ACCENT #020617`
where it reaches 4.5:1, else white.

### A — Iris (default)

| | Daylight | Sapphire |
|---|---|---|
| `accent` | **`#6a3fe0`** | **`#b197ff`** |
| `accent_soft` | `rgba(106, 63, 224, 0.12)` | `rgba(177, 151, 255, 0.18)` |
| Hue | 256° | 255° |

| Contrast of accent on | bg | sidebar (pane) | widget (card) | track | dropdown | canvas (viewer stage) | elevated |
|---|---|---|---|---|---|---|---|
| Daylight `#6a3fe0` | 5.75 | 5.30 | 6.18 | 4.98 | 6.18 | 5.36 | 6.18 |
| Sapphire `#b197ff` | 7.42 | 7.78 | 6.80 | 7.91 | 6.71 | 7.92 | 4.96 |

Text on the accent fill: Daylight → **white, 6.18:1** (`#020617` would be 3.27). Sapphire →
**`#020617`, 8.40:1**.

**Rationale.** Violet is the colour of light at the edge of the spectrum. It reads as "lucid",
calm and premium, and it avoids the most common media-player colours (VLC orange, Plex amber,
Windows Media blue). It is not unique: mpv's logo is purple and Jellyfin's gradient runs from
purple to blue. Lucidra's distinctiveness comes from the colour plus the mark. It sits well on Sapphire's deep cobalt as a
cooler-to-warmer step rather than a clash. It is far from every semantic colour, so a selected
item never looks like a success or a warning. Risk: it is near OpenCircle's dormant Amethyst
theme accent `#c084fc` (270°), but Lucidra does not ship Amethyst.

### B — Ember (warm amber)

| | Daylight | Sapphire |
|---|---|---|
| `accent` | **`#9e4f00`** | **`#ffc24d`** |
| `accent_soft` | `rgba(158, 79, 0, 0.12)` | `rgba(255, 194, 77, 0.18)` |
| Hue | 30° | 39° |

| Contrast of accent on | bg | sidebar | widget | track | dropdown | canvas | elevated |
|---|---|---|---|---|---|---|---|
| Daylight `#9e4f00` | 5.48 | 5.05 | 5.88 | 4.74 | 5.88 | 5.10 | 5.88 |
| Sapphire `#ffc24d` | 11.10 | 11.64 | 10.17 | 11.83 | 10.04 | 11.84 | 7.42 |

Text on the accent fill: Daylight → **white, 5.88:1**. Sapphire → **`#020617`, 12.56:1**.

**Rationale.** Warm light: a projector lamp, golden hour, the glow of a screen in a dark room.
It gives the strongest contrast on Sapphire (the default theme), so it is the most legible
option on dark chrome over video, and it complements the blue theme (opposite hue). Risks: it is
close to the kit's `WARN #f59e0b` and `AMBER` (paused) semantics, so warnings must always carry
the `alert` glyph and words, never colour alone. Amber is also associated with Plex and VLC.
(An earlier draft value, `#a35200`, measured 4.496:1 on Daylight `track` and was darkened to
`#9e4f00` to pass.)

### C — Lagoon (teal)

| | Daylight | Sapphire |
|---|---|---|
| `accent` | **`#0a7266`** | **`#3fdcc4`** |
| `accent_soft` | `rgba(10, 114, 102, 0.12)` | `rgba(63, 220, 196, 0.18)` |
| Hue | 173° | 171° |

| Contrast of accent on | bg | sidebar | widget | track | dropdown | canvas | elevated |
|---|---|---|---|---|---|---|---|
| Daylight `#0a7266` | 5.42 | 4.99 | 5.81 | 4.69 | 5.81 | 5.05 | 5.81 |
| Sapphire `#3fdcc4` | 10.40 | 10.90 | 9.53 | 11.08 | 9.40 | 11.09 | 6.95 |

Text on the accent fill: Daylight → **white, 5.81:1**. Sapphire → **`#020617`, 11.76:1**.

**Rationale.** Clear water: "lucid" taken literally, fresh and calm, and very legible on deep
blue. Risks: it is 13–15° from `SUCCESS #34d399`, so "selected" and "done" could be confused.
Success states must use the `check` glyph and words. Teal on Sapphire also stays in OpenCircle's
cool family (25–27° from its sky-blue), which makes the identity less distinct than A or B.

### For comparison — OpenCircle's accent on the same surfaces

| | bg | sidebar | widget | track |
|---|---|---|---|---|
| Daylight `#2563eb` | 4.82 | **4.44** | 5.17 | **4.16** |
| Sapphire `#38bdf8` | 8.32 | 8.72 | 7.63 | 8.87 |

OpenCircle's Daylight blue is under 4.5:1 on the pane (`sidebar`) and on `track`. All three
Lucidra options pass 4.5:1 on every Daylight and Sapphire surface.

### Recommendation

**A (Iris)**: the most distinctive identity, no semantic collisions, and AA everywhere. If the
owner prefers maximum legibility on dark video chrome, choose **B**.

## Logo options

Hand-written SVGs, 512 × 512 viewBox, an app tile with radius 116 (≈ 22.7 %, close to the
platform icon shapes), drawn only with geometric primitives (rect, circle, polygon) so they stay
crisp from 16 px to 512 px. All use the **Daylight accent of the chosen option** as the tile
(shown in A's `#6a3fe0`), white, and one tint (`#d8ccff`, accent mixed toward white). To switch
accent, replace `#6a3fe0` and the tint.

| Option | File | Idea | At 16 px |
|---|---|---|---|
| **A — Prism play** (default) | [`logo-a.svg`](logo-a.svg) | The play triangle as a **prism**: a beam of light enters from the start side and the triangle splits into a white and a lavender facet. Media + light + clarity in one mark; it says "player" at a glance. | Reads as a play button; the beam becomes a hairline. Ship a 16/24 px variant without the beam (delete the first polygon). |
| **B — Lucid lens** | [`logo-b.svg`](logo-b.svg) | A lens ring with a tinted pupil and a bright glint: an eye, a camera aperture, a lit screen. It covers photos as much as video. | Reads as a ring with a dot. Strong silhouette, but generic (camera apps). |
| **C — Frame of light** | [`logo-c.svg`](logo-c.svg) | An **L** (Lucidra) that is also the corner of a photo frame, holding a disc of light. It is the most "library / studio" of the three. | Reads as "L·". The most distinctive at small sizes. |

Spinner (spec §5.4): A and B turn (as the kit's spinner does with OpenCircle's logo). C pulses
its disc instead, because a turning L reads as broken.

Checks still to do on the chosen mark: Windows taskbar at 16/24/32 px on light and dark
taskbars, GNOME and KDE panels, macOS Dock (the tile already matches the squircle area), and a
monochrome variant for the tray icon (white glyph only, no tile).

### Renders

`rsvg-convert`, `inkscape` and Python `cairosvg` are **not available** in this environment. The
ImageMagick install has no SVG delegate, and installing a renderer was not permitted. So **no
PNGs are committed**. To check the marks visually, a 60-line Pillow script rasterised exactly
this SVG subset (rect with rx, circle with fill and stroke, polygon, fill-opacity) at 512, 128,
64, 32 and 16 px on light and Sapphire backgrounds. All three read correctly at every size; A's
beam is a hairline at 16 px, as noted above. Commit real PNG exports
(`design/brand/logo-<x>@<size>.png`) once the owner chooses, using `resvg` in CI or on a
workstation.
