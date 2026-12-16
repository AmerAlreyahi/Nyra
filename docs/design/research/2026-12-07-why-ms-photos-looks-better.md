# Why Microsoft Photos looks better than Lucidra, and what to change

- Date: 2026-12-07 · Author: visual designer (agent) · Status: **proposal, waiting on the owner**
- Inputs: owner screenshots (MS Photos, Windows 11 dark; Lucidra Midnight OLED, 2880×1800 at 200 %;
  OpenCircle Settings; Lucidra Settings dialog in Daylight and Sapphire), kit code
  (`crates/lucidra-kit/src/{themes,tokens,sidebar,surface,modal}.rs`, `crates/lucidra-app/src/view/mod.rs`),
  ADR 0003 / 0007 / 0008, `docs/design/README.md`.
- Mockups: `design/canvas/PolishCompare*.dc.html`, `design/canvas/Polish{Timeline,Settings}-*.dc.html`,
  render `design/canvas/polish-compare.png`, MS Photos side by side `design/canvas/polish-vs-ms-photos.png`.

## How it was measured

The Lucidra and MS Photos screenshots were delivered at 2000 px wide for a 2880 px (200 %) screen, so
**logical px = image px × 0.72** (checked: the caption buttons in both are 64 image px apart = 46 logical,
the kit's `CAPTION_BUTTON`). The OpenCircle screenshot is 1280×800 at 100 % (1 image px = 1 logical px;
checked: its sidebar card is 246 px = `tokens::settings::NAV`). Colours are single pixels sampled with PIL
from flat areas; text sizes are from glyph bounding boxes (cap height ÷ 0.7–0.73 for Segoe UI / Inter).
Values are ±1 logical px.

## 1. Measurements

### 1.1 MS Photos (Moments page, empty, dark)

| What | Measured (logical px) |
|---|---|
| Surfaces | **one tone everywhere**: title bar, nav pane and content are all `#0a0a0a`. No card, no outline, no divider anywhere. |
| Page title "Moments" | cap height 34 → **≈ 46–48 px, bold/semibold**, pure white `#ffffff`; left edge x = 249, top y = 76 |
| Nav item | pitch **38**, label **14 px** regular, unselected `#d9d9d9` (85 % white), icon 16 px box (glyph ≈ 14), icon x = 27, label x = 52, icon→label gap 12 |
| Selected item | **no fill**: a 3 × 16 px accent pill (`#5784f9`) at the pane's start edge + label in white, semibold |
| Group headers | **none** (7 items, flat list; secondary actions as 3 icons at the bottom) |
| Nav pane | ≈ 232–240 wide (content title starts at 249); no visual boundary to the content |
| Search | 398 × 35, **filled `#1f1f1f`, no border**, fully rounded, centred in the title bar |
| Empty state | heading ≈ 23 px semibold (492 px wide line), body ≈ 15 px, hero collage 353 × 299 with a soft radial glow (`#1a1c2b` → `#0a0a0a`), accent button 112 × 31 (`#3b5dce`) |
| Density | 7 nav rows; lots of black space; hierarchy from **type size**, not lines |

### 1.2 Lucidra today (Timeline, empty, Midnight OLED, Windows build)

| What | Measured (logical px) | Kit token |
|---|---|---|
| Surfaces | gap/title bar `#020408`, sidebar card `#0a0b12`, content card `#04060a` | content card = `Material::Window` (`bg`), i.e. **the window tone** |
| Card outlines | **1 px `#646569`** round both cards, the search field (`#656567`) and the window | `rim` = white 13 % → designed `#292b31` |
| Divider (storage) | `#494b4d` | `divider` = white 7 % → designed `#1a1c23` |
| Page title "Timeline" | 20 px semibold (77 px wide), x = 304, y = 73 | `Role::PAGE_HEAD` 20 |
| Nav item | pitch **34**, label **12.5 px** medium, unselected `#abafb5`, icon 16, icon x = 30, label x = 57 | `ROW_H` 34, `Role::NAV` 12.5 |
| Selected item | **solid-looking fill `#175773`**, 34 high, full width, accent glyph | `accent_soft` = accent 18 % → designed `#112b3b` |
| Group headers | 4 × UPPERCASE 10.5 px semibold + chevron, colour `#b0b4b9` — **as bright as the items** | `Role::SECTION`, `text_sub` |
| Sidebar | 256 wide card, 12 px gutters, 15 rows + 4 headers + storage footer | `sidebar::WIDTH` 256 |
| Search | 560 × 30, transparent, **bright outline** | `SEARCH_W` 560 |
| Empty state | tile 56 (`#175773`), heading ≈ 16 px, body ≈ 12.5 px, placeholder copy | `empty_state` |

### 1.3 OpenCircle Settings (the look the owner likes)

| What | Measured (px, 100 %) |
|---|---|
| Surfaces | window `#030407`, both cards `#090b12`, inner section box `#090b12` — these are **exactly the Midnight OLED tokens** (`sidebar` / `widget`) Lucidra has |
| Card outlines | **yes, 1 px `#292b31`** (white 13 % blended correctly); inner section box `#1b1d23` (7 %) |
| Selected item | soft tint `#122b3c` (accent 18 %, blended correctly) 36 × 224 + 3 px accent bar `#38bdf8` |
| Nav | pitch 38 (36 + 2), label 13 px, unselected `#858c96`, section header `#575c65` (muted) — a clear three-step hierarchy |
| Page head | 20 px semibold + 40 px tile + 12.5 px subtitle |
| Search | 560 × 30, window-tone fill, faint rim |

### 1.4 The two sets compared

Same tokens, same sizes (OpenCircle's nav is 36/13 vs Lucidra's 34/12.5) — yet OpenCircle's rims are
`#292b31` and Lucidra's are `#646569`; the same 18 % accent tint is `#122b3c` there and `#175773` here.
Every translucent colour in Lucidra comes out **2.5–3× stronger** than the token says. That is the
single biggest finding (cause 1 below).

## 2. Ranked causes

1. **The wgpu renderer blends alpha in linear light; the design (and the goldens) blend in sRGB.**
   The kit is built without iced's `web-colors` feature (`crates/lucidra-kit/Cargo.toml`; the
   `spikes/images` spike had it on). Every token with alpha — `rim`, `divider`, `hover`,
   `accent_soft`, `text_sub`, `text_muted`, the modal scrim — renders far stronger on dark surfaces.
   Evidence (Midnight, over `#090b12`):

   | Token | Designed (sRGB blend) | Linear blend (computed) | Measured on Windows |
   |---|---|---|---|
   | `rim` white 13 % | `#292b31` | `#666667` | **`#646569`** |
   | `divider` white 7 % | `#1a1c23` | `#4c4c4e` | **`#494b4d`** |
   | `accent_soft` `#38bdf8` 18 % | `#112b3b` | `#185774` | **`#175773`** |
   | `text_sub` 64 % (labels) | `#858c96` | `#a6afb9` | **`#abafb5`** |

   The tiny-skia goldens blend in sRGB, so every golden "matches the design" while the real window
   does not — the gate could not catch it. OpenCircle's screenshot measures as sRGB blending.
   **Fix (Rust, not mine):** turn on iced's `web-colors` feature for the app (one feature flag, no new
   crate, no runtime cost), then re-check the custom wgpu shaders (`view/surface.rs` already has an
   `srgb` switch) and the image/video colour on all three OS. Without this fix no token change below
   will look as designed.
2. **Card background = window background; separation is done only by outlines.** The content card
   is drawn in `bg` (`#04060a` measured) on a `#020408` window: 1.02:1. Only the (too bright) rim
   says where it is. OpenCircle puts *both* cards in the lighter `widget` tone over the darker window,
   and MS Photos has no containers at all. **The owner's hypothesis is right on both counts, with one
   correction:** OpenCircle does have outlines, but they are 13 % (and blended correctly), so they read
   as an edge, not a white line; and its cards are a different, lighter tone than the window.
3. **Hierarchy collapse in the sidebar.** Group headers (`text_sub`) and item labels (`text_sub`) are
   the same colour (both `#ab–b0` measured); with the uppercase, the chevrons and 4 groups, the
   headers compete with the items. MS has no headers; OpenCircle's are muted.
4. **Type too small for the window.** Page title 20 vs ≈ 47 (MS), nav 12.5 vs 14, empty heading 16
   vs ≈ 23, body 12.5 vs ≈ 15. At 1440 logical px wide, the Lucidra window reads like a dense tool
   palette — this is the owner's "some areas are bigger than ours".
5. **Selection is a heavy block.** Because of cause 1 the 18 % tint lands at ≈ 43 %; MS uses no
   fill (bar + weight), OpenCircle a soft tint + bar. In Sapphire today it is a purple block (Iris).
6. **Outlined, unfilled search field.** MS: filled, borderless; ours: a bright ring around nothing.
7. **Placeholder empty state.** 56 px tile + 16/12.5 text + developer copy in a 1148 px card; MS gives
   the empty page a composition (hero, glow, clear action).
8. **Iris accent on Sapphire/Daylight.** Purple `#b197ff` on cobalt `#0c172e` is a two-hue clash the
   OpenCircle originals do not have (`#38bdf8` on cobalt is one hue family).

What MS does *not* do better: the floating cards, rounded corners and the grouped sidebar are fine and
the owner likes them — keep them. MS's 46–48 px title is too big for a media app with a grid under it.

## 3. Proposal

All sizes are logical px at interface scale 1.0 (1440 × 900 logical window). "Interface size: Auto"
(the concurrent work) multiplies every number here, so these are the 1440 × 900 values and the ratios
between them must stay; nothing here assumes a fixed screen size.

### 3.1 Renderer (P0, blocks everything else)

`web-colors` on. Re-measure one screenshot afterwards: Midnight rim must read `#292b31 ± 2`.

### 3.2 Surfaces: borderless, tonal

| Theme kind | Window (gutters + title bar) | Floating cards (sidebar, content, dialogs) | Card edge | Inner section box |
|---|---|---|---|---|
| Dark (Sapphire and the other 8 dark) | `track` (Sapphire `#071021`) | `widget` (Sapphire `#101f3d`) — window→card 1.16:1 | **none** | `widget` + white 3 % (raised), no border |
| Midnight OLED | `track` `#020305` (near black) | `widget` `#090b12` | white **7 %** (`#1a1c23`) — tones alone are 1.05:1, so OLED keeps a faint edge | white 3 %, no border |
| Light (Daylight, Frost, Sandstone) | `sidebar` (Daylight `#eaeef4`) | `widget` `#ffffff` — 1.16:1 | none | `#0f172a` 2.5 % |

- `Material::Window` for the content card becomes `Material::Widget` (cause 2).
- `rim` stays a token for focus-less controls only (inputs keep a hairline at 8 % when unfilled is
  unavoidable); dividers inside cards stay at `divider` (with `web-colors` they read as designed).
- Corners unchanged: cards 16, dialog outer 20, rows 9.

### 3.3 Type and spacing

| Element | Today | Proposed |
|---|---|---|
| Top-level page title (Timeline, Folders…) | 20 / 600 | **28 / 600**, letter-spacing −0.01 em, line 34 |
| Settings page head | 20 / 600 | **24 / 600**; subtitle 12.5 → **14** |
| Content padding (title inside its card) | 24 side / 24 top | **32 / 28**; title → first content 20 |
| Nav row | 34 high, 12.5 / 500, pitch 34 | **36 high, 14 / 400**, pitch **38** (2 gap), active **14 / 600** |
| Nav icon | 16 | **18**, row padding 12, icon→label 12 |
| Nav idle label colour | `text_sub` (5.2–5.9:1) | `text` at **80 %** (9.9–12.0:1; MS uses 85 %); `text_sub` stays for counts, headers and secondary text |
| Group header | UPPERCASE 10.5 / 600, `text_sub`, leading chevron | **Sentence case 12 / 500**, `text_sub`, label aligned with the item icons (x = 12), chevron **12 px trailing**, `text_sub` (`text_muted` is 2.75–3.2:1, under 3:1 in Daylight); 26 high, 16 above |
| Settings row title / description | 13 / 11.5 | **14 / 12.5**, row min 60 |
| Search (title bar) | 560 × 30, outline | **480 × 36, filled** white 7 % (dark) / `#0f172a` 5 % (light), **no border**, radius 10, placeholder 14 |
| Sidebar width | 256 | 256 (unchanged; see owner question 4) |
| Gutters | 12 | 12 |

### 3.4 Selected item (OpenCircle style)

Soft tint `accent` at **16 %** (dark) / **10 %** (light), sRGB-blended, radius 9, plus a **3 × 16 accent
bar** inset 3 px from the card's start edge (mirrors in RTL); glyph in `accent`; label `text` 600.
Sapphire: tint `#16385b` on `#101f3d` (label 11.1:1, glyph 5.6:1). Midnight: `#112737` (14.7:1 / 7.2:1). Daylight: `#e9effd` (16.0:1 / 4.5:1).
Selected choice/theme cards: 2 px `accent` ring + accent 10 % fill + check — blue, not purple.

### 3.5 Empty state

Tile **72**, radius 20, glyph 32 (tile = accent 16 % / 10 %); heading **22 / 600**; body **14**
`text_sub`, max width 440, line 1.5; gaps 20 (tile→heading), 8 (heading→body), 20 (body→button);
primary button 36 high, 18 side padding, radius 10. A static radial glow of the accent at 8–11 %,
560 × 420, behind the group (drawn once; no animation). Copy is a real call to action ("Your photos
will show up here" / "Add a folder"), not the shell placeholder.

### 3.6 Accents: back to OpenCircle

| Theme | Accent (restore) | Text on accent | Accent vs card | Notes |
|---|---|---|---|---|
| Sapphire | **`#38bdf8`**, soft 18 % (selection uses 16 %) | `ON_ACCENT` `#020617` **9.4:1** | vs `#101f3d` **7.6:1** | OpenCircle original (`git show a3d5f6f^:crates/lucidra-kit/src/themes.rs`) |
| Daylight | **`#2563eb`**, soft 12 %, card ring 18 % | white **5.2:1** (`themes::on` already picks white) | vs `#ffffff` **5.2:1** | OpenCircle original |

`themes::accent::{LIGHT, DARK}` go back to `(0x25,0x63,0xeb)` / `(0x38,0xbd,0xf8)`; the swatches follow.
Iris is then unused by any theme. Recommendation: **keep Iris as an optional accent override**
(Appearance › Accent: Theme default / Iris), not as the default — it is the brand's logo colour and
was the owner's pick on 2026-12-06 (owner question 2).

### 3.7 App-level blur

Two different things, with very different costs:

| | OS backdrop material | In-app Liquid Glass (ADR 0008) |
|---|---|---|
| What blurs | the desktop/wallpaper behind the window | Lucidra's own media behind a widget |
| Who draws it | the OS compositor | our wgpu pass |
| Cost to us | **≈ 0 per frame**: one API call at window creation; the window clears transparent | a blur pass every frame the content behind changes |
| Windows 11 22H2+ | `DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE (38), …)`: **Mica** `DWMSBT_MAINWINDOW` (2), **Mica Alt** `DWMSBT_TABBEDWINDOW` (4), **Acrylic** `DWMSBT_TRANSIENTWINDOW` (3); plus `DWMWA_USE_IMMERSIVE_DARK_MODE` (20) for dark themes | — |
| macOS | `NSVisualEffectView` behind the content, material `.sidebar` / `.underWindowBackground`, `blendingMode = .behindWindow`, state follows window activity | — |
| Linux | KDE Plasma: `org_kde_kwin_blur` (Wayland) / `_KDE_NET_WM_BLUR_BEHIND_REGION` (X11); Hyprland/Wayfire by user rule; GNOME and others: **solid fallback** | — |
| Fallback | Windows 10 / 11 21H2, OS "Transparency effects" off, battery saver, high contrast, remote desktop: solid window colour | flat `GLASS` tint (already in ADR 0008) |

**Recommendation — which surface gets what:**

1. **Window background (gutters + title bar) → OS backdrop, Mica Alt on Windows** (Mica Alt is the
   one Windows itself uses for tabbed/app-shell windows; it tints more strongly toward the theme than
   Mica, so the 12 themes keep their character). The window colour of each theme is laid over the
   backdrop at **72 % (dark) / 66 % (light)** so the theme still reads and text contrast never depends on
   the wallpaper. Acrylic only as an owner option: it re-blurs live and DWM drops it when the window is
   inactive, which makes the window "flicker" between looks.
2. **Floating cards (sidebar, content) → opaque `widget`.** Photos and video must be judged on a
   neutral, stable background; a card that changes with the wallpaper would tint the photos. (Owner
   question 1 offers the sidebar card at 88 % as an option — free, it only shows the OS blur through.)
3. **In-app Liquid Glass only where our own content scrolls or plays behind a widget**: the Viewer and
   Player chrome (ADR 0008, as approved), the mini player, and — new — the **sticky page header over the
   scrolling grid** and the **dialog backdrop** (3.8). No continuous redraw: glass re-renders only when
   the pixels behind it change (scroll, video frame), never on a timer.
4. **Midnight OLED: no backdrop.** Pure black is the point of the theme (OLED pixels off, max contrast);
   any material would turn the window grey. OLED stays opaque `#020305` and ignores the setting.
5. **Setting:** Appearance › "Window transparency" (On by default where the OS supports it; greyed with
   the reason where it does not). Goldens keep the solid fallback (the CPU renderer cannot show the OS).

How it combines with "Interface size: Auto": independent — the backdrop has no size; glass radii and
blur radius scale with the interface factor like every other length.

### 3.8 Modal backdrop (owner: "light themes hide the app behind, dark themes show it")

**Where it comes from.** The Settings dialog uses `over_dimmed` in `crates/lucidra-app/src/view/mod.rs`:
the scrim is the theme's `sidebar` colour × 0.89 at **94 %** alpha on light themes, × 0.50 at **93 %**
on dark ones. (The kit's own `modal::over` uses `fixed::MODAL_DIM` = black 50 %, so the two dialogs
already disagree.) Measured: Daylight dim `#d3d7dc`, Sapphire dim `#060b17`.

**Why they differ.** Two causes stack:
1. A *light* scrim lifts the app toward white, which erases dark text on light surfaces; a *dark* scrim
   pushes a dark app toward black, where its light text still stands out.
2. Linear blending (cause 1 above) lets light content through a dark scrim far more than through a
   light one. Residual contrast of the app's body text behind the scrim — Daylight **1.08:1** (gone),
   Sapphire **2.2:1** (clearly visible); with correct sRGB blending both would be ≈ 1.1–1.15:1.

**One rule for all 12 themes:** scrim **black at 55 %** (sRGB blend), the same token as `MODAL_DIM`
(change 0.50 → 0.55) and `over_dimmed` uses it too. Black scales every colour by the same factor, so the
app keeps the same *relative* presence in every theme: app text behind it stays at **3.9–4.2:1** in
Daylight (3.96), Sapphire (3.92), Midnight (4.17), Sandstone (3.74) — recognisable, clearly in the
background. The dialog card then separates by tone: light themes 5.0:1 (white on the dimmed app), dark
themes by their `widget` tone plus a **10 % white edge** on the dialog's outer card (the only place a
dark theme keeps a rim, because a dimmed dark app and a dark card are 1.2:1 apart).

If `web-colors` is not turned on, the same perceived strength needs black **≈ 83 %** in linear
blending; the rule (black, one alpha, all themes) still holds.

**Later, with Liquid Glass:** blur the app behind the dialog (16 px, captured once when the dialog
opens — the app does not change underneath — so it costs one pass, not one per frame) and lower the
black to 40 %. Today ADR 0008 limits glass to the media pass, so this waits for the glass module to
sample iced's frame; the 55 % scrim is the fallback forever.

### 3.9 What stays

Floating cards with gutters, 16 px corners, the grouped sidebar (ADR 0003), the Settings dialog layout
(ADR 0007), Liquid Glass over media (ADR 0008), the 12 themes' surface colours (only the two accents
and the use of `bg` vs `widget` change).

## 4. Owner questions

1. **Window material:** Mica Alt (recommended: steady, theme-tinted), Mica (lighter tint), or Acrylic
   (most blur, changes when the window is inactive)? And should the sidebar card show the blur through
   (88 %) or stay opaque like the content?
2. **Iris:** drop it, or keep it as an optional accent ("Accent: Theme default / Iris")?
3. **Page title size:** 28 (proposed) or bigger, toward MS's ≈ 47 (e.g. 34)?
4. **Sidebar width:** keep 256 with the bigger 14 px rows, or go to 248 like MS's pane, or 272 for
   long Arabic labels?
5. **Group headers:** sentence case and quiet (proposed), or keep the UPPERCASE look?

## 5. Hand-off notes for the builders (not done here: no Rust edited)

- `web-colors` feature + colour re-check (P0).
- `themes::accent` back to OpenCircle values; swatches; goldens regenerate (accent parts only).
- Content card `Material::Widget`; dark `rim` usage on cards → none (OLED 7 %).
- `tokens`: `PAGE_TITLE` 28, `PAGE_HEAD` 24, `PAGE_SUB` 14, `NAV` 14, `ROW_TITLE` 14, `ROW_DESC` 12.5,
  `SECTION` → sentence-case 12/500 role; `sidebar::{ROW_H 36, ICON 18, ROW_PAD_X 12, ROW_GAP 12}`.
- `MODAL_DIM` black 55 %, used by `over_dimmed` too.
- OS backdrop: a `lucidra-platform` call per OS behind the setting; window clear colour transparent
  only while the backdrop is active.
- Every change above is a visible UI change: goldens + before/after in the PR (AGENTS.md rule 11).
