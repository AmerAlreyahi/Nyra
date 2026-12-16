# Lucidra design specification

Status: **draft for owner review (Phase D, review PR 1)**. Milestone v0.0 — Design.
Scope: PLAN.md §16 deliverables 2, 3 and 5, plus the brand proposals.

| Part | Where |
|---|---|
| This spec: principles, tokens, icons, RTL, density, focus, contrast, media surfaces, layout grid | `docs/design/README.md` |
| Component specs (§5.2) | [`components/`](components/README.md) |
| Flows (§16.5) | [`flows/`](flows/) |
| Screen inventory (§16.4) | [`screens.md`](screens.md) |
| Accent and logo options | [`design/brand/`](../../design/brand/README.md) |

**Where the numbers come from.** Every value marked *kit* is the real value in OpenCircle's
`src/shared/kit` at commit `8f49e7c` (2026-12-04), the source `crates/lucidra-kit` is ported from:
`tokens.rs`, `themes.rs`, `motion.rs`, `text.rs`, `icon.rs`, `dir.rs`, `floating_card.rs`,
`scale.rs`, `focus.rs`, `slider.rs`, `progress.rs`, `slide_over.rs`. Values marked **NEW** do not
exist in the kit; they are proposed here for Lucidra and become kit tokens only after owner
approval. Names in `code` are the kit's Rust names (`tokens::radius::CARD`, `c().rim`).

---

## 1. Principles

### 1.1 Pillars (PLAN §1, in priority order)

1. **Instant.** Nothing waits for decoding. Placeholders hold the exact final size, so content
   arrives without anything moving.
2. **Light.** No timers while idle. Chrome hides with a single one-shot timer, not a polling loop.
   Animations run on the kit frame clock only while something is moving (`motion::frames`).
3. **Beautiful.** OpenCircle's floating-widget language: a calm pane, floating cards, 1 px rims,
   no drawn shadows, generous radii, two themes (Daylight, Sapphire), full RTL.
4. **Smart without AI.** Filters and queries are visible and editable, never magic.
5. **Extensible.** Extension actions only appear when an extension provides them. The core UI
   never shows placeholders for AI features.

### 1.2 Content first

- **Media fills the window. Chrome floats over it and hides.** In the Viewer and the Player the
  photo or video takes the whole window (letterboxed, never cropped unless the user zooms). Every
  control sits on a floating card over the media and auto-hides (§9).
- **Library screens** use the calm pane (`c().sidebar`) with floating cards, as in OpenCircle's
  Settings round 2: a navigation card and a content card. The grid inside the content card goes
  edge to edge, with no card per tile.
- **One design per object.** Every toolbar, panel, menu or toast is built once (kit) and reused.
  No screen-specific restyles.

### 1.3 UX rules (PLAN §5.3, non-negotiable)

| Rule | What it means in this spec |
|---|---|
| Keyboard-first | Every action has a shortcut and appears in the `?` sheet. Default bindings are in §10.2. |
| Never block the UI | No modal spinners. Loading is shown as progressive content (placeholder → thumbnail → preview → full). The kit has one loading mark (the logo spinner), used only inline, and only after 400 ms. |
| Never move content under the cursor | Tiles reserve their size from the metadata aspect ratio. Panels slide **over** content, never push it, except the info panel in "docked" mode (`info_panel.md`). Banners overlay; they never insert. |
| Remember everything | Each component lists what it persists (zoom mode, panel open, volume, rail position …). |
| Mouse + touch + pen | Every gesture has a key and a click equivalent. |
| RTL and i18n | §6. Every component spec has an RTL section. |
| Accessibility | §8 focus, §9 contrast, reduced motion in §4.7. |
| Motion | Short, ease-out, only opacity and transform. Values in [`motion.md`](motion.md) (soft, elegant; supersedes §4.7 where they differ). |

### 1.4 Restraint (owner, 2026-12-07)

Don't over-do it. Every element, label, hint and animation must earn its place.

- **No tooltips on universally familiar controls:** window buttons (minimise, maximise, close),
  the close ×, Back, play / pause, previous / next, and zoom ±. Tooltips stay only where a glyph
  is not self-explanatory (for example A-B loop, compare, frame step). There they name the action
  and its key, after the kit's hover delay.
- **Menus stay short:** only rows that most comparable open-source apps offer
  (`flows/context-menus.md` §2–§3).
- **Motion stays soft:** see [`motion.md`](motion.md).

---

## 2. Themes in scope

Lucidra offers **8 colour themes** (from OpenCircle's, owner 2026-12-06; Obsidian, Mica Slate and Arctic Frost removed 2026-12-12, `docs/specs/themes-cleanup.md`; Midnight OLED left the list 2026-12-13): a **Mode**
(Light / Dark / OLED / Auto, `themes::Mode`, resolved by `themes::resolve`) plus **one colour theme per
light / dark** — light: Daylight (default), Sandstone; dark: Sapphire (default), Titanium, Amethyst,
Emerald, Rose Quartz, Graphite. **OLED is a mode with its own look** (§3.4), not a colour theme: it
ignores the picks (`docs/specs/oled-mode.md`). Reference:
`ref-opencircle-settings-appearance.png` (still shows the 12). Goldens and screens are rendered in the two defaults, Daylight and Sapphire.

**Accent: NEW.** Lucidra replaces OpenCircle's accent (Daylight `#2563eb`, Sapphire `#38bdf8`)
with its own. The three options are in `design/brand/README.md`. **Option A (Iris) is the
default** in screen renders until the owner chooses. Below, rows whose value depends on the
accent show option A, with the OpenCircle value in brackets.

---

## 3. Colour tokens

Alpha colours are written `rgba(r, g, b, a)` exactly as in `themes.rs`. The "≈ on bg" column is
the colour composited over that theme's `bg`, for reference only. Code always uses the token.

### 3.1 Daylight (`themes::DAYLIGHT`, light)

| Token | Value | ≈ on bg | Role |
|---|---|---|---|
| `bg` | `#f5f7fa` | — | Window body behind library content. The Viewer's stage is `canvas`, not this. |
| `sidebar` | `#eaeef4` | — | The calm **pane** that floating cards sit on (`floating_card::pane`). |
| `widget` | `#ffffff` | — | **Floating card** fill (`floating_card`), toolbars, panels. |
| `dropdown` | `#ffffff` | — | Menus, popovers, autocomplete list. |
| `track` | `#e2e7f0` | — | Recessed tray (segmented track, widget-E tray, slider rail after value, scrubber rail). |
| `track_glass` | `rgba(15, 23, 42, 0.07)` | `#e5e7eb` | Recessed panel over a window (progress panels). |
| `canvas_dark` | `#16181e` | — | Dark stage (same in every theme). |
| canvas (`themes::canvas()`) | `#eceff5` | — | **Viewer stage** behind an image in Daylight. |
| `elevated` | `#ffffff` | — | Raised control: button, chosen segment, active icon button. |
| `elevated_hover` | `#f8fafc` | — | Raised control under the cursor. |
| `elevated_hi` | `rgba(255, 255, 255, 1.0)` | `#ffffff` | 1 px top highlight line of a raised control. |
| `elevated_border` | `rgba(15, 23, 42, 0.08)` | `#e3e5e9` | Raised control's 1 px edge (light themes only). |
| `card_idle` | `rgba(15, 23, 42, 0.035)` | `#edeff3` | Unselected choice card. |
| `card_selected` | `#ffffff` | — | Selected choice card. |
| `card_ring` | accent @ 0.18 → A: `rgba(106, 63, 224, 0.18)` (OC `rgba(37, 99, 235, 0.18)`) | `#dcd6f5` | 1 px ring around a selected card (light themes). |
| `rim` | `rgba(15, 23, 42, 0.11)` | `#dcdee3` | **1 px rim**: pane edge, menus, cards over media (§9.3). |
| `divider` | `rgba(15, 23, 42, 0.075)` | `#e4e6ea` | Hairlines. Also the floating card's edge on a light theme (`floating_card`). |
| `hover` | `rgba(15, 23, 42, 0.045)` | `#ebedf1` | Hover wash on rows and quiet buttons. |
| `keycap` / `keycap_border` | `#ffffff` / `rgba(15, 23, 42, 0.14)` | — | Shortcut keycaps (`?` sheet, tooltips). |
| `text` | `#0f141e` | — | Primary text and glyphs. 17.2:1 on bg. |
| `text_sub` | `rgba(15, 20, 30, 0.62)` | `#666a72` | Secondary text, idle icon glyphs. 5.0:1 on bg. |
| `text_muted` | `rgba(15, 20, 30, 0.42)` | `#94989e` | Disabled and decorative text only. 2.7:1, which **fails AA for text** (§8). |
| `accent` | A: `#6a3fe0` (OC `#2563eb`) | — | Selection, the scrubber's played range, primary CTA, links, the current-row bar. |
| `accent_soft` | A: `rgba(106, 63, 224, 0.12)` (OC `rgba(37, 99, 235, 0.12)`) | `#e4e1f7` | Keyboard focus shade, selected row, chips. |

### 3.2 Sapphire (`themes::SAPPHIRE`, dark, the kit's default)

| Token | Value | ≈ on bg | Role |
|---|---|---|---|
| `bg` | `#0c172e` | — | Window body behind library content. |
| `sidebar` | `#091224` | — | Calm pane. |
| `widget` | `#101f3d` | — | Floating card fill. |
| `dropdown` | `#102040` | — | Menus, popovers. |
| `track` | `#071021` | — | Recessed tray, rails. |
| `track_glass` | `rgba(4, 10, 24, 0.46)` | `#081124` | Recessed panel over a window. |
| `canvas_dark` | `#16181e` | — | Dark stage. |
| canvas (`themes::canvas()`) | `#08101f` | — | **Viewer stage** in Sapphire. |
| `elevated` | `#1c3664` | — | Raised control. |
| `elevated_hover` | `#23427a` | — | Raised control, hover. |
| `elevated_hi` | `rgba(155, 205, 255, 0.13)` | — | Raised control's top line. |
| `elevated_border` | transparent | — | (dark themes have no edge on raised controls) |
| `card_idle` | `rgba(5, 12, 28, 0.40)` | `#091327` | Unselected choice card. |
| `card_selected` | `#1c3664` | — | Selected choice card. |
| `card_ring` | none | — | |
| `rim` | `rgba(155, 205, 255, 0.17)` | `#243652` | **1 px rim**. Also the floating card's edge on a dark theme. |
| `divider` | `rgba(155, 205, 255, 0.085)` | `#182640` | Hairlines. |
| `hover` | `rgba(155, 205, 255, 0.065)` | `#15233c` | Hover wash. |
| `keycap` / `keycap_border` | `#15294d` / `rgba(155, 205, 255, 0.18)` | — | Keycaps. |
| `text` | `#f0f7ff` | — | Primary text. 16.5:1 on bg. |
| `text_sub` | `rgba(198, 222, 255, 0.66)` | `#879ab8` | Secondary text. 6.3:1 on bg, 4.7:1 on `elevated`. |
| `text_muted` | `rgba(198, 222, 255, 0.42)` | `#5a6b86` | Disabled and decorative only. 3.3:1. |
| `accent` | A: `#b197ff` (OC `#38bdf8`) | — | As in Daylight. |
| `accent_soft` | A: `rgba(177, 151, 255, 0.18)` (OC `rgba(56, 189, 248, 0.18)`) | `#2a2e54` | As in Daylight. |

**Text on an accent fill** uses `themes::on(fill)`: dark `ON_ACCENT #020617` where it reads at
4.5:1 or better, otherwise white. Option A gives: Daylight accent → **white** (6.2:1), Sapphire
accent → **`#020617`** (8.4:1).

### 3.2a OLED (`themes::OLED`, the OLED mode: pure black, white accent, no outline)

Not in `THEMES`; `resolve(Mode::Oled, ..)` returns it. Every surface is `#000000`; nothing has an
outline; the only tones are a control's grey and the selected / hover fills. A **surface** reads
`track`; a **control** (input, slider rail, segmented bar, chip, a toggle's off state) reads
`themes::control()`. Never the other way round.

| Token | Value | Role |
|---|---|---|
| `bg`, `sidebar`, `widget`, `dropdown` | `#000000` | Window, sidebar, floating card, menu / dialog / tooltip |
| `track` | `#000000` | A surface: the tray, a table header, an art placeholder, the Studio canvas |
| `themes::control()` | `#141414` | A control's fill (white 8 % on black); the Off toggle, an input, a rail |
| `track_glass`, `elevated_hi`, `card_idle` | transparent | No raised or recessed panel |
| `elevated` / `elevated_hover` | `#1a1a1a` / `#262626` | A raised button (white 10 % / 15 %) |
| `card_selected`, `accent_soft`, `themes::selected()` | white 10 % (`#1a1a1a`) | The one selected fill: row, card, chip; no ring |
| `hover` | white 5 % | Hover wash |
| `divider` | white 7 % | A rule between rows only (menu separators); never an outline |
| `rim`, `elevated_border`, `keycap_border`, `card_ring` | none | No outline of any kind |
| `keycap` | `#1a1a1a` | Shortcut keycaps (no border) |
| `text` / `text_sub` / `text_muted` | white / 72 % / 56 % | 21 / 10.5 / 6.5 : 1 on black |
| `accent` | `#ffffff` | Selected text / indicator, primary button fill, toggle track, slider, progress; ink on it is black (`themes::on_accent()`) |
| scrollbar thumb | white 22 % | `themes::scroller()` (the `rim` hairline elsewhere) |
| glass over media | black 72 % (Smoked, rimless) | Chrome over a photo or film; a menu is plain `#000000`, never glass |

Allowed hues besides white / grey: error red and destructive confirms, the success green and
warning amber status marks (Online / Offline pills, "up to date" dot: meaning, not decoration),
histogram channels and the media itself.

### 3.3 Fixed colours (same in every theme, `tokens::fixed`, kit)

| Token | Value | Lucidra use |
|---|---|---|
| `SUCCESS` | `#34d399` | Indexing finished, duplicate resolved, source connected. |
| `DANGER` | `#fb7185` | Error icon tint (error card: only the icon is coloured), destructive button edge. |
| `WARN` | `#f59e0b` | Offline drive, unsupported format, partial result. |
| `AMBER` (light, dark) | `#b45309`, `#fbbf24` | Paused state (kit). **Not used in Lucidra**: a paused video shows a pause glyph instead. |
| `REC` (light, dark) | `#dc2626`, `#f87171` | Not used (Lucidra does not record). The A-B loop uses the accent instead. |
| `GLASS` | `rgba(8, 12, 24, 0.72)` | **Badges on thumbnails**: duration chip, source badge, "RAW", stack count. White text reads ≥ 8:1 on it even over a white photo. |
| `GLASS_LINE` | `rgba(255, 255, 255, 0.25)` | Thumbnail video progress rest line (continue watching). |
| `ON_ACCENT` | `#020617` | Text on an accent fill (see `themes::on`). |
| `MODAL_DIM` | `rgba(0, 0, 0, 0.5)` | Dim behind a modal dialog. |
| `CHECKER` | `#f4f4f5` / `#d4d4d8` | Transparency checkerboard (Viewer "checker" background). |
| `BACKDROP` | `#000000` | Fullscreen black. |
| `CLOSE_HOVER` | `#c42b1c` | Window close button under the cursor (custom title bar). |

### 3.4 NEW media tokens (proposed: `tokens::media`)

These cover what OpenCircle never needed: chrome over arbitrary photos and video.

| Token | Value | Role |
|---|---|---|
| `media::STAGE_VIDEO` | `#000000` | Player letterbox, in both themes (video is mastered for black surround). |
| `media::STAGE_IMAGE` | `themes::canvas()` (Daylight `#eceff5`, Sapphire `#08101f`) | Viewer letterbox. User options: Theme (default), Black `#000000`, Grey `#808080`, Checker (`fixed::CHECKER`, 16 px squares). |
| `media::SCRIM_TOP` | linear gradient, `rgba(0, 0, 0, 0.40)` at the top edge → `rgba(0, 0, 0, 0)` at 112 px | Under the top bar's title text when chrome is shown over media. |
| `media::SCRIM_BOTTOM` | linear gradient, `rgba(0, 0, 0, 0)` → `rgba(0, 0, 0, 0.45)` at the bottom edge, 176 px tall | Behind the floating toolbar or controls. It quiets the media so the card's edge reads. It is **not** a shadow: a fixed full-width gradient band, not a blur around a shape. |
| `media::CARD_EDGE` | (no longer drawn) | Was the edge of a floating card over media; cards now part by tone. Still the compare view's divider and the mini player's held state. |
| `media::SELECT_RING` | 2 px `accent` + 2 px inner `widget` gap | Selected or focused tile in the grid (§8.2). |
| `media::SUBTITLE` | text `#ffffff`, outline 2 px `rgba(0, 0, 0, 0.85)`, no box by default | Subtitle defaults handed to mpv (`sub-color`, `sub-border-color`, `sub-border-size=2`). Theme-independent. |
| `media::CHROME_DARK` | the Sapphire colour set | Player chrome in **both** themes (§9.4). |

The scrim gradient uses iced's `Background::Gradient` (a linear gradient, renderer-agnostic). It
must not use `Shadow`. The kit's architecture test `no_drawn_shadows` stays as it is.

---

## 4. Type, spacing, radii, sizes, elevation, motion

### 4.1 Fonts (`text.rs`, kit)

| Use | Face |
|---|---|
| UI, LTR | Segoe UI Variable Text → Segoe UI (Windows) → bundled **Inter** (variable 400–700) |
| UI, RTL | Always bundled **Inter**, with Arabic from bundled **Noto Sans Arabic**. Identical on every OS and in the goldens. |
| Mono | Bundled **JetBrains Mono** (Latin subset, 400–600): timecodes, file names, sizes, paths, EXIF numbers, query text |
| Icons | Lucide subset font (§5) |

Arabic is drawn **+1 px** (`dir::size`). Wrapped line height is raised in Arabic: 1.5 → 1.7,
1.6 → 1.75 (`dir::line`).

### 4.2 Type roles (`tokens::Role`, kit, px at 100 %)

| Role | Size / weight | Lucidra use |
|---|---|---|
| `APP_NAME` | 18 / Semibold | Onboarding title, About |
| `PREVIEW_MAX_TITLE` | 21 / Semibold | Now-playing track title, empty-state headline (large) |
| `PAGE_HEAD` | 20 / Semibold | Library view title ("Timeline", "Albums"), Settings page header |
| `PAGE_TITLE` | 16 / Semibold | Panel titles (info panel, playlist), dialog title |
| `CARD_HEADING` | 14 / Semibold | Card title, album name under its cover, empty-state headline (small) |
| `CHOICE_TITLE` | 13.5 / Semibold | Choice cards (theme, onboarding) |
| `ROW_TITLE` | 13 / Medium | List rows, info panel values, settings rows |
| `MENU` | 13 / Normal | Menu rows, autocomplete rows |
| `CTA` | 13 / Semibold | Primary buttons |
| `NAV` | 12.5 / Medium | Sidebar navigation items |
| `PAGE_SUB` | 12.5 / Normal | Page subtitle ("12,408 items · 3 folders") |
| `CONTROL` | 12 / Medium | Button labels, chips, segmented labels |
| `NOTE` | 12 / Normal | Toasts, helper lines |
| `FIGURE` | 12 / Semibold mono | Counts and percentages (indexing 63 %) |
| `ROW_DESC`, `LABEL` | 11.5 | Row descriptions, labels over controls |
| `META`, `META_STRONG` | 11 / Normal, Semibold | Info panel keys, thumbnail captions |
| `KEYCAP` | 11 / Medium mono | Shortcut keycaps |
| `CARD_DESC`, `MENU_HINT` | 10.5 | Shortcut hints in menus |
| `SECTION` | 10.5 / Semibold, upper case, `text_muted`→ see §8.3 | Info panel section captions |
| `BADGE` | 10 / Semibold | Thumbnail badges (duration, RAW) |

**NEW roles** (proposed):

| Role | Size / weight | Use |
|---|---|---|
| `TIMECODE` | 12.5 / Medium, mono, tabular | Player elapsed / remaining (`01:02:03`). Fixed width, so the bar never jitters. |
| `GRID_SECTION` | 15 / Semibold | Date section headers in the grid ("Saturday, 14 June 2025") |
| `GRID_SUB` | 12 / Normal | Section sub line (place, count) |
| `RAIL_LABEL` | 11 / Semibold | Timeline rail year labels |

Rule: density modes never change type sizes (§7).

### 4.3 Spacing (`tokens::space` and friends, kit)

The kit has no 4/8 scale. Its values are design-measured. Use these names; do not invent
in-between values.

| Token | px | Use |
|---|---|---|
| `space::TRACK_GAP` | 2 | Between segments in a track |
| `space::TRACK_PAD` | 3 | Inside a segmented track |
| `space::GAP` | 6 | Default gap between controls in a row |
| `space::BAR_PAD` | 6 | Inside a floating bar |
| `widget_e::TRAY_PAD_X/Y` | 6 / 6 | Widget-E tray padding (rim included) |
| `widget_e::SEGMENT_PAD_X/Y` | 5 / 4 | Raised segment padding |
| `widget_e::WIDGET_GAP` | 8 | Between two floating widgets that belong together |
| `space::CARD` | [9, 10] | Small card padding [y, x] |
| `space::ROW_Y` | 10 | Row vertical padding |
| `space::PANEL` / `focus::MARGIN` | 12 | Panel padding; scroll-into-view margin for focus |
| `settings::GUTTER` | 12 | Around and between floating cards on the pane |
| `space::PAGE` | [16, 20] | Page padding [y, x] |
| `settings::SECTION_GAP` | 18 | Between page sections |
| `settings::CONTENT_PAD` | [28, 36] | Settings page padding [top, side] |

**NEW** (proposed `tokens::media` and `tokens::grid`):

| Token | Comfortable | Compact | Use |
|---|---|---|---|
| `media::EDGE` | 16 | 12 | Floating card inset from the window edge over media |
| `grid::GUTTER` | 4 | 2 | Gap between tiles |
| `grid::PAD_X` | 16 | 12 | Grid inset inside the content card |
| `grid::ROW_H` (justified target) | 200 | 140 | Justified layout target row height |
| `grid::TILE` (square target) | 180 | 128 | Square layout target edge |
| `grid::SECTION_H` | 48 | 36 | Date section header height |
| `rail::W` | 44 | 36 | Timeline rail width |

### 4.4 Radii (`tokens::radius`, kit)

| Token | px | Use |
|---|---|---|
| `KEYCAP`, `MENU_ITEM` | 6 | Keycaps, menu rows, **thumbnails in the grid** (NEW use) |
| `PILL` | 7.5 | Small pills |
| `MENU` | 8 | Small menus |
| `CONTROL` | 9 | Buttons, square icon buttons, nav items |
| `TRACK` | 10 | Segmented track, input field, widget-E square icon buttons |
| `CARD` | 12 | Cards, toasts, chips, the search field, CTA |
| `settings::SECTION_RADIUS` | 14 | Settings sections |
| `DROPDOWN` | 14 | Dropdown lists, autocomplete card, live-pin corner |
| `WINDOW` | 16 | Window corners, **mini player** |
| `settings::CARD_RADIUS` | **18** | **Floating card** (`floating_card`): library cards, viewer toolbar, player controls, info panel |
| `DRAWER` | 18 | Drawers |
| `FULL` | 999 | Round: icon buttons (34 px), scrubber handle, dots |

#### Corners: no sharp edges

Owner rule (2026-12-06): every visible element has rounded corners. Nothing square, anywhere.

- **Media:** the main photo or video in the viewer and player 16, inset from the window by the
  12 px gutter so its corner and the window's 16 px corner never meet (the stage shows as a calm
  frame around it); zen mode too. Tiles and thumbnails 8–10; small thumbnails (≤ 48 px) 6.
- **Bars and tracks** (scrubber, progress, storage bar, sliders) are pills (`FULL`); segments
  inside a stacked bar keep a small radius of their own.
- **Bands become floating cards:** no full-width strip touches a window edge. The viewer/player
  title band, bottom bars and now-playing bars float as cards (14–18) inset by the 12 px gutter;
  banners 12; list rows with a fill 8.
- Menus, popovers, tooltips, toasts, inputs, chips and buttons keep 8–12, or `FULL` for pills.
  No rims and no shadows (§4.6).

### 4.5 Sizes (kit)

| Token | Value | Use |
|---|---|---|
| `size::ICON_BUTTON` | 34 | Round icon button (toolbar, player) |
| `size::ICON` / `ICON_SMALL` | 16 / 14 | Glyph sizes |
| `size::HEADER` / `HEADER_COMPACT` | 40 / 36 | Panel header |
| `settings::HEADER` | 48 | **Main window title bar** (library) |
| `settings::NAV` / `NAV_THIN` | 246 / 60 | Library navigation card, expanded / icons only |
| `settings::SEARCH_W` | 560 | Filter bar search field, widest |
| `size::NAV_ITEM` | 36 | Navigation row |
| `size::CTA_H` | 44 | Primary call to action |
| `widget_e::PILL_H` | 36 | Action pill in a toolbar |
| `widget_e::MENU_W` / `MENU_ITEM_H` | 244 / 34 | Menus (subtitle, audio track, speed) |
| `slide_over::WIDTH` | 380 | Info panel, playlist panel |
| `size::CAPTION_BUTTON` | 46 | Window caption buttons |
| `button::TOGGLE` | 32 × 18 | Switch |
| slider rail / handle | 4 / 14 (`HANDLE` radius 7) | Volume slider. The scrubber has its own sizes. |
| progress bar | 6 high, round | Indexing progress |

**NEW**: `media::CONTROL_PRIMARY` = 44 (round play/pause button in the player). The kit's
`ICON_BUTTON` 34 is too small as the main media target. A 20 px glyph inside.

### 4.6 Elevation: tone, never outlines or drawn shadows (AC-UXF-10, owner 2026-12-12)

Surfaces have **no outer border** in any theme (Light, Dark, OLED) or glass style
(Tinted, Liquid, Smoked). They part from what lies under them
by tone alone (the kit draws no `Shadow`: `arch_tests::no_drawn_shadows`, which stays green). Kept: the 1 px
keyboard focus ring, dividers between list rows, the accent edge of a held (dragged) surface, the
window's own 1 px rim, image edges (cover art), and the borders of *controls* (inputs, buttons,
chips, segmented), which are not surfaces.

| Level | Fill | Edge | Parted from below by | Radius | Example |
|---|---|---|---|---|---|
| 0 Stage | `media::STAGE_*` | none | — | 0 | Photo or video area |
| 1 Pane | `sidebar` | none | tone (window `track` / `sidebar`) | `WINDOW` 16 | Library window body |
| 2 Floating card | `widget` | none | tone | 18 | Nav card, content card, toolbar, info panel |
| 2a Tray (widget E) | `track` | none | tone | `TRACK` 10 / `CARD` 12 | Grouped toolbar tray |
| 3 Raised control | `elevated` (+ `elevated_hi` 1 px top line) | `elevated_border` (a control) | tone | `CONTROL` 9 | Active segment, button |
| 4 Menu / popover / tooltip | `dropdown` | none | tone | `DROPDOWN` 14 / `MENU` 8 | Subtitle menu, autocomplete, hint pill |
| 5 Modal | solid `widget` over `MODAL_DIM` | none | tone + the dim | 18 | Confirm dialog, shortcut sheet, Settings frame |
| Held (dragging) | same as its level | `accent` | — | — | Dragged mini player, dragged tile group |
| Glass (floating chrome, menus, Frosted cards) | glass | none (`Material::rimless`) | the glass's tone | — | Toolbar, title pill, menus |

OLED (the mode, §3.2a): every surface is `#000000` and nothing parts them: a card, a menu or a dialog
over a black page has no visible edge (owner's accepted trade-off, 2026-12-13); they part by spacing
and their rows. In every colour theme `dropdown` is a step off
`widget` (>= 1.12:1; on Daylight and Sandstone a step *darker*, since a white menu over a white card
vanished without its rim); a test holds it (`ac_uxf_10_a_menu_parts_from_its_card_by_tone`).

### 4.7 Motion (`motion.rs`, kit)

| Token | Duration | Curve | Use in Lucidra |
|---|---|---|---|
| `OPEN` | 210 ms | `Out` (0.16, 1, 0.3, 1) | Menu, popover, dialog open. Opacity 0→1, scale 0.93→1 (`OPEN_SCALE`), rise 8 px (`RISE`) |
| `CLOSE` | 150 ms | `In` (0.4, 0, 1, 1) | Same, closing |
| `MORPH` | 190 ms | `Out` | Toolbar swaps body (viewer toolbar ↔ selection action bar) |
| `GLIDE` | 200 ms | `Standard` (0.22, 1, 0.36, 1) | Segment thumb, rail bubble moving to a new year, scroll-to-date |
| `DOCK` | 240 ms | `Standard` | Mini player snapping to a corner after drag |
| `TOAST` | 200 ms, rise 8 px | `Ease` (0.4, 0, 0.2, 1) | Toast, undo toast |
| `PANEL_OPEN` / `PANEL_CLOSE` | 220 / 180 ms | `Out` / `In` | Info panel, playlist panel slide |
| `DRAG_SCALE` | 1.012 | — | Picked-up mini player |
| spinner `TURN` | 1200 ms, linear | — | Logo spinner (Lucidra logo, §5.4) |
| `FRAME` | 16 ms | — | Frame clock: runs only while something moves |

**NEW** (proposed, `motion::media`):

| Token | Value | Use |
|---|---|---|
| `CHROME_IN` | 150 ms, `Out`, opacity only | Floating chrome appears on mouse move, key press or tap |
| `CHROME_OUT` | 200 ms, `In`, opacity only | Chrome hides after idle |
| `CHROME_IDLE` | **2000 ms** | Idle time before chrome and cursor hide (PLAN §5.2) |
| `ZOOM` | 160 ms, `Out`, transform | Animated zoom step (wheel, +/−, double-click) |
| `CROSSFADE` | 160 ms, `Ease`, opacity | Slideshow "fade" transition. Next/previous **never** animates: it is instant (Instant pillar). |
| `SCRUB_PREVIEW` | 0 ms | The hover preview follows the pointer with no easing |

**Deviation to review:** PLAN §5.3 says 120–200 ms. Five kit tokens are longer: `OPEN` 210,
`DOCK` 240, `PANEL_OPEN` 220, and the spinner and frame clock, which are not transitions. They
are OpenCircle's owner-approved values. This spec **keeps them as they are** for ported widgets
and keeps all NEW motion inside 120–200 ms. Owner: confirm, or ask to clamp them to 200.

**GPU note.** OpenCircle avoided group fades because its CPU renderer could not draw them
(`motion.rs` header). Lucidra uses wgpu. iced 0.14 has no subtree opacity either, so chrome fades
need a **NEW kit primitive `fade::scoped(alpha, ..)`**. It works like `scale::scoped`: every kit
style closure multiplies its colours' alpha by the scope's factor. This is a gap in the kit (§12).

**Reduced motion.** `motion::reduced()` (OS "show animations" off on Windows. **Gap:** on
Linux and macOS the kit always returns "animations on". Lucidra adds a Settings switch
"Reduce motion": System / On / Off, and reads GNOME `org.gnome.desktop.interface
enable-animations` and macOS `accessibilityDisplayShouldReduceMotion`). When reduced: every
duration is 0 (`motion::done` returns 1). Chrome still hides after 2 s but disappears without a
fade. Zoom jumps. Slideshow "fade" becomes "none". The logo spinner rests. The scrubber preview
is unchanged.

---

## 5. Iconography

### 5.1 The set

**One set: Lucide** (ISC licence), version **0.469.0**, shipped as a **subset font**
(`assets/lucide/lucide-subset.ttf`, rebuilt by `assets/lucide/subset.sh`) and drawn as text
(`icon::icon(Icon, px)`). Lucide icons are drawn on a 24 × 24 grid with a **2 px stroke**, round
caps and round joins. Because they are a font, the stroke scales with the size: at 16 px the
stroke is ≈ 1.33 px, at 20 px ≈ 1.67 px. Rules:

- Sizes: **16** (`size::ICON`, default), **14** (`ICON_SMALL`, inside chips and menus), **20**
  (NEW `media::ICON_PRIMARY`, play/pause in the 44 px button and the viewer's next/previous).
  No other sizes. The 2 px-at-24 stroke weight stays consistent because only these three are
  used.
- Colour: `text_sub` at rest, `text` on hover and when active, `accent` only for "on" toggles
  (subtitles on, loop on, favourite on). Filled variants are not used, except the **heart** (and
  star rating), which is drawn filled in `accent` when on (see gap 3).
- No other icon set and no emoji. The app logo is not an icon-font glyph.

### 5.2 What the kit has (in `Icon` today)

Close (x), Download, Check, Minimise, Maximise, Restore, Send, Stop, Text, Translate, Enter,
Star, Screen, Pin, Unpin, **Back** (arrow-left), Grip, **Picture** (image), More (ellipsis),
**Search**, **ChevronDown/Up**, **Forward** (arrow-right), Restart (rotate-ccw), Shield, External,
Alert, Glossary, **Eye**, Flag, PanelLeft, Square, Circle, Refresh, Zap, Target, **Settings**,
Palette, CircleArrowOut, Chat, Scissors, Aperture, **Maximize2**, AudioLines, Sparkles, **Music**,
**Keyboard**, Puzzle, **Info**, Flask, **Pause**, **Play**, **Trash**, Mic, MicOff, **Video**,
Waveform, **Volume2**, **VolumeX**, **Plus**, Camera, Focus, **Globe** (bold = Lucidra uses it).

The subset font also contains these, but they have **no `Icon` variant yet**: they only need an
enum entry: `copy`, `zoom-in`, `crop`, `undo-2`, `redo-2`, `pencil`, `tag`, `layout-grid`,
`image-plus`, `rows-2`, `columns-2`, `list`, `share`, `picture-in-picture-2`, `folder-open`,
`panel-right`, `sun`, `moon`, `monitor`, `cpu`, `arrow-up-right`, `eraser`, `ruler`.

### 5.3 Media coverage: what Lucidra must add

Coverage of media transport is **partial**: play, pause, volume-2 and volume-x exist. The rest
must be added to `subset.sh` (look up the code point in 0.469.0's `info.json`, add it to the
script, rebuild, commit the font). Names are Lucide names. Verify each one exists in 0.469.0 when
subsetting. Where Lucide renamed an icon, the newer alias is listed.

| Need | Lucide glyph | Status |
|---|---|---|
| Previous / next item | `skip-back`, `skip-forward` | **missing** |
| Seek back / forward (±5 s, ±10 s) | `rotate-ccw` (kit), `rotate-cw` + a numeral label, or `rewind` / `fast-forward` | `rotate-cw`, `rewind`, `fast-forward` **missing** |
| Frame step | `step-back`, `step-forward` | **missing** |
| Subtitles | `captions`, `captions-off` | **missing** |
| Audio track | `audio-lines` (kit `AudioLines`) | have |
| Picture in picture | `picture-in-picture-2` | in subset, needs `Icon` entry |
| Fullscreen / exit | `maximize`, `minimize` (or `fullscreen`, if present in 0.469.0) | **missing** (`maximize-2` is in the kit but means "show bigger") |
| Volume low / mid | `volume`, `volume-1` | **missing** |
| Speed | `gauge` | **missing** |
| Loop / repeat one | `repeat`, `repeat-1` (A-B loop is a text chip "A–B", no glyph) | **missing** |
| Shuffle | `shuffle` | **missing** |
| Queue / playlist | `list-music`, `list-video` | **missing** |
| Chapters | `bookmark` | **missing** |
| Screenshot | `camera` (kit) | have |
| Zoom in / out / fit / 100 % | `zoom-in` (subset), `zoom-out`, `scan` (fit), `scan-line`? | `zoom-out`, `scan` **missing** |
| Rotate / flip | `rotate-cw`, `rotate-ccw` (kit), `flip-horizontal-2`, `flip-vertical-2` | **missing** except rotate-ccw |
| Info panel | `info` (kit), `panel-right` (subset) | have |
| Favourite | `heart` | **missing** |
| Rating | `star` (kit) | have |
| Compare | `columns-2` (subset), `grid-2x2`, `link` (sync) | `grid-2x2`, `link` **missing** |
| Slideshow | `presentation` or `gallery-horizontal` | **missing** |
| Wallpaper | `wallpaper` | **missing** |
| Library views | `images`, `folder`, `folder-open` (subset), `folder-plus`, `album` / `book-image`, `calendar`, `clock` / `history`, `film`, `disc-3`, `library` | **missing** except folder-open |
| Filters | `sliders-horizontal`, `funnel` (`filter` before the rename) | **missing** |
| Smart album | `list-filter` (not `sparkles`: that reads as AI, and the core has no AI) | **missing** |
| Duplicates | `copy` (subset) | needs `Icon` entry |
| Map / location | `map-pin`, `map` | **missing** |
| Selection | `circle-check` (selected), `circle` (kit) | `circle-check` **missing** |
| Offline drive | `hard-drive`, `unplug` | **missing** |
| Sources | `server`, `cloud-off` | **missing** |
| Hidden | `eye-off` | **missing** |
| Navigation chevrons | `chevron-left`, `chevron-right` | **missing** (the kit has only up/down) |
| Sort | `arrow-up-down` | **missing** |
| Storage | `pie-chart` / `chart-pie` | **missing** |

About 45 glyphs to add. Each costs ≈ 0.3–0.6 KB in the subset font, so ≈ 20 KB in total.

### 5.4 Logo and spinner

The kit's only loading mark is the OpenCircle logo turning (`spinner.rs`, 1200 ms per turn).
Lucidra replaces it with the chosen Lucidra logo mark (`design/brand/`). It turns the same way,
except for logo C, which pulses its sun dot instead, because an L shape does not read well while
turning. Kit file `logo.rs` must be replaced. Do not ship the OpenCircle mark.

---

## 6. Right-to-left (Arabic)

The kit's model (`dir.rs`): screens write children in **reading order**. `dir::row` lays them out
LTR and then mirrors their positions. Text aligns to `dir::start()`. Padding written for LTR
goes through `dir::pad`. Focus walks the tree in reading order, so Tab goes right to left by
itself.

### 6.1 What mirrors

| Mirrors in RTL | Why |
|---|---|
| Window layout: nav card on the **right**, content on the left; info and playlist panels slide in from the **left** (the end edge) | Reading direction |
| Toolbars: item order (first item at the right) | `dir::row` |
| Back / forward (navigation stack), chevrons in lists and breadcrumbs | `Icon::directed()` swaps Back ↔ Forward. Add the chevron-left/right pair to `directed()`. |
| **Viewer previous / next** buttons and **← / →** keys: in RTL the *next* photo is on the **left**, and ← goes to the next photo | A photo sequence reads like a book. Keys follow the on-screen buttons, as the kit's arrows already do (`focus::key`: "left / right as seen"). |
| Swipe direction for next / previous (touch, trackpad) | Same as above |
| Grid order: first tile at the top **right**, rows fill right to left | Reading order |
| **Timeline rail**: sits on the **left** edge (the end edge) | It is a scrollbar. Scrollbars sit at the end edge in RTL. |
| Progress bars that mean "amount done" (indexing, duplicate scan) | `progress::bar` already fills from the right |
| Slider for a non-time value (volume, size), switches, segmented order | Kit behaviour |
| Info panel key / value columns, toast dot position | Kit behaviour |

### 6.2 What does not mirror

| Never mirrors | Why |
|---|---|
| **Video scrubber and every media timeline** (played range grows left → right, ← seeks back, → seeks forward, chapter ticks, A-B markers, waveform, mini player progress, thumbnail progress line) | Media time is drawn left to right by convention, as tape direction, in essentially every player and platform guideline (Material's bidirectionality guidance says not to mirror media playback controls or the media progress indicator; YouTube, VLC, mpv, iOS and Android players in Arabic all keep it LTR). Arabic-reading users expect it. Mirroring it would also flip the J/K/L and ←/→ seek meaning against the picture. **Decision: do not mirror.** The scrubber is wrapped in an explicit LTR scope, like the kit's preview stages. |
| Transport glyphs: play ▶, skip-back, skip-forward, rewind, fast-forward, frame step | They depict tape direction (same guidance). **And** the transport cluster's order stays `skip-back · play · skip-forward` in RTL. |
| Media itself (photos, video, album art), the Viewer image, compare panes' content | Content is never mirrored |
| Numbers, timecodes, file sizes, resolutions (`3840 × 2160`), paths, URLs, query text tokens (`type:video`), keycaps | `dir.rs` header. Mono text is isolated LTR (bidi isolate FSI…PDI around it inside Arabic sentences). |
| The logo, checkerboard, colour swatches | Kit rule |
| Clock-like icons (rotate-cw is clockwise in every language), "undo" / "redo" | Rotation direction is physical |
| Multi-monitor layout in the wallpaper manager | It shows the real physical arrangement of the screens |

**Edge case, compare view:** pane order (A | B) mirrors (A on the right in RTL), but the content
and the synced pan direction do not.

### 6.3 Numerals and dates

- **Digits: Western Arabic digits 0–9 in both languages.** Timecodes, EXIF, sizes, counts and file
  names are mixed with Latin text and mono figures. Eastern Arabic-Indic digits (٠–٩) would need
  a second mono figure set and would break query tokens (`year:2024`). The kit already treats
  numbers as never mirrored. Common in Levant and Gulf software. Open question for the owner:
  offer "Arabic-Indic digits" as a later option for prose numbers only.
- Dates: Gregorian calendar, localised month and day names (`١٤ يونيو ٢٠٢٥` is **not** used;
  `14 يونيو 2025` is).
- Units: `MB`, `GB`, `px`, `fps` stay Latin, isolated.
- Text direction of user content (file names, titles, tags) follows its **first strong letter**
  (`dir::first_strong_rtl`), not the UI language. An English file name in an Arabic UI aligns to
  its own start.

---

## 7. Density modes

Two modes, Settings → Appearance → Density: **Comfortable** (default) and **Compact**. Compact
changes spacing and control sizes. It **never** changes type sizes or icon glyph sizes, which
keeps legibility and hit-testing honest. Not a global zoom (that is the OS scale factor).

| Token | Comfortable | Compact | Δ |
|---|---|---|---|
| `size::ICON_BUTTON` | 34 | 30 | −4 |
| `media::CONTROL_PRIMARY` | 44 | 38 | −6 |
| `widget_e::PILL_H` | 36 | 32 | −4 |
| `widget_e::TRAY_PAD_X/Y` | 6 | 4 | −2 |
| `size::NAV_ITEM` | 36 | 30 | −6 |
| `widget_e::MENU_ITEM_H` | 34 | 28 | −6 |
| `settings::ROW_PAD_Y` | 12 | 8 | −4 |
| `settings::GUTTER` | 12 | 8 | −4 |
| `settings::HEADER` (title bar) | 48 | 40 | −8 |
| `media::EDGE` | 16 | 12 | −4 |
| `grid::GUTTER` | 4 | 2 | −2 |
| `grid::PAD_X` | 16 | 12 | −4 |
| `grid::ROW_H` (justified) | 200 | 140 | −60 |
| `grid::TILE` (square) | 180 | 128 | −52 |
| `grid::SECTION_H` | 48 | 36 | −12 |
| `rail::W` | 44 | 36 | −8 |
| scrubber hit height | 24 | 20 | −4 (the rail stays 4 px) |
| Radii | unchanged | unchanged | 0 |
| Type roles | unchanged | unchanged | 0 |

Implementation: a `Density` read by the kit like `dir::rtl()` (thread-local scope). It is **not**
`scale::scoped`, which scales text too. Minimum hit target in Compact is still 28 × 28.

---

## 8. Focus, selection and contrast

### 8.1 Focus indicator on chrome (kit rule)

OpenCircle's owner rule (`focus.rs`): a focused control shows a **soft `accent_soft` fill in its
own shape, never a ring or a border**. It only shows while the keyboard leads. Tab or a key turns
it on, and any mouse press turns it off. On an accent-filled control the shade is `text` at
`accent_soft`'s alpha. Lucidra keeps this for all chrome (toolbars, menus, panels, settings).
Every control in a floating card sits on an opaque `widget` fill, so the shade always has a
known background.

**Conflict to review.** PLAN §5.3 says "visible focus rings". The kit says "never a ring". This
spec follows the kit for chrome (owner-approved in OpenCircle) and uses a ring only where a
shade cannot be seen (§8.2). Owner: confirm.

Measured visibility of the shade (WCAG 1.4.11 asks ≥ 3:1 for a focus indicator against
adjacent colours): `accent_soft` over `widget` is only **1.20:1** (Daylight) and **1.39:1**
(Sapphire). It is subtle by design. The kit compensates with focus moving a known, small set of
controls. **Proposed (NEW), for AA:** the focused control also shows its glyph or label in
`accent` (option A: 5.16:1 Daylight, 4.90:1 Sapphire on the shaded fill), so the change of state is carried by a
3:1+ colour change, not by the shade alone.

### 8.2 Focus and selection on media tiles (NEW)

A shade over a photo is invisible. Grid tiles, compare panes, the filmstrip and the mini player
use **`media::SELECT_RING`**: a 2 px `accent` ring outside a 2 px `widget`-coloured gap, with the
tile's 6 px radius plus 4. This follows the kit's precedent `thumb.rs` (a 1 px `accent` ring on a
hovered or focused thumbnail), at 2 px for grid scale. Because there are two colours, one of the
two always differs from the photo by ≥ 3:1.

| State | Tile look |
|---|---|
| Hover | `hover` wash over the tile (dark: white 6.5 %, light: navy 4.5 %), checkbox circle appears at the top start corner |
| Keyboard focus | `SELECT_RING` |
| Selected | Tile inset 8 % (scale 0.92 inside its cell, `GLIDE` 200 ms), `accent` filled check circle at the top start corner, cell background `accent_soft` |
| Selected + focus | Both |

### 8.3 Contrast targets (WCAG 2.2 AA)

| What | Target | Daylight (A) | Sapphire (A) |
|---|---|---|---|
| Body text `text` on bg / widget | ≥ 4.5 | 17.2 / 18.4 | 16.5 / 15.1 |
| `text_sub` on bg / widget / track | ≥ 4.5 | 5.0 / 5.2 / 4.8 | 6.3 / 5.9 / 6.5 (4.7 on `elevated`) |
| `text_muted` | 4.5 if it is text people must read | **2.7 ✗** | **3.3 ✗** |
| Accent as text or icon on bg / widget / track | ≥ 4.5 | 5.75 / 6.18 / 4.98 | 7.42 / 6.80 / 7.91 (4.96 on `elevated`) |
| Text on accent fill | ≥ 4.5 | white 6.18 | `#020617` 8.40 |
| Icons, rims of controls, focus indicator | ≥ 3 (1.4.11) | see §8.1 | see §8.1 |
| Badge / title text (white) on `GLASS` over any photo | ≥ 4.5 | 8.05 (worst case: white photo) | same |
| White text on a scrim alone (40 % black, white photo) | ≥ 4.5 | 2.85 ✗, so never put text on a scrim alone | same |

**Rule from the table:** `text_muted` (both themes) is **not AA** for text. It may be used only
for disabled text (exempt), placeholder **examples** that are repeated in a visible label, and
decorative separators. `SECTION` captions that the kit draws in `text_muted` must use `text_sub`
in Lucidra. This is a kit gap (§12).

Every pair above was computed with the kit's own `themes::contrast()` formula (WCAG relative
luminance). Alpha tokens were composited over the surface first.

---

## 9. Media surfaces

### 9.1 Layers over media (bottom to top)

1. Stage: `STAGE_IMAGE` or `STAGE_VIDEO`.
2. Media (image tiles or the video texture), fitted. Never under any UI that reserves space: the
   media always uses the full window, and chrome overlaps it.
3. Scrims (`SCRIM_TOP`, `SCRIM_BOTTOM`), only while chrome is visible. They fade with the chrome.
4. Floating cards (`widget` fill, `CARD_EDGE`, radius 18).
5. Menus and popovers from those cards.
6. Toasts (bottom centre, above the toolbar by 8 px, `widget_e::WIDGET_GAP`).

Subtitles are rendered by mpv into the video texture. When the controls are visible, the
subtitle position is lifted so it never sits under the controls card (mpv `sub-margin-y` raised
by the card height + 16). It drops back 200 ms after the chrome hides.

### 9.2 Auto-hide

| Rule | Value |
|---|---|
| Idle before hiding | `CHROME_IDLE` **2 s** without pointer movement over the window |
| Fade | Out 200 ms `In`. In 150 ms `Out`. Opacity only, so nothing moves under the cursor. |
| Never hides while | the pointer is over any floating card; any control is keyboard-focused; a menu, popover or panel is open; a drag or scrub is in progress; the video is **paused** or has ended; an error card is shown; a modal is open |
| Shows again on | pointer movement > 3 px, any key that is not a pure media key (Space, ←/→, J/K/L, M, [ ], `,` `.` act **without** showing chrome, except that seeking shows the scrubber alone for 1 s — see `scrubber.md`), a touch tap (a tap on media toggles the chrome), window focus gained |
| Cursor | Hidden together with the chrome in the Viewer, the Player and fullscreen. Shown on movement. |
| Zen mode (Viewer, `Z`) | Chrome stays hidden. It does not show on movement. Only `Z`, `Esc` or a move into the bottom 80 px edge zone brings the toolbar back. |
| Timer | One one-shot timer per window, re-armed on input. No polling (Light pillar). |
| Screen readers | If an accessibility client is attached (when iced exposes it), chrome does not auto-hide. |

### 9.3 Floating controls over arbitrary images

- Cards are **opaque** (`widget`). No glass, no blur: the kit is solid, and glass is out of scope.
- Over media the card edge is `media::CARD_EDGE`, in both light and dark themes. A white
  Daylight card over a white photo would otherwise lose its edge.
- The bottom scrim always sits behind the bottom card, so the card's edge has a darkened
  surrounding over bright media.
- Text never sits directly on media or on a scrim alone. A scrim at 40 % black over a white photo
  gives white text only 2.85:1, which fails AA. So the top bar's file name and counter sit on a
  `GLASS` pill (radius `CARD` 12, padding [6, 10]), as thumbnail badges do. White on `GLASS`
  is ≥ 8.0:1 over any photo. The scrims only quiet the media; they never carry text.

### 9.4 Player chrome is always dark (decision to review)

The Player's floating controls, menus and mini player use **Sapphire colours in both themes**
(`media::CHROME_DARK`). Video is watched in dim rooms, and a white control card over a film is
glaring. This is also what every mainstream player does. The Viewer follows the theme (photo
apps do: a photo in a light UI looks as it will in a light document). Owner: approve, or have
the Player follow the theme.

---

## 10. Window layout grid

All sizes are in logical px. Renders: 1280 × 800 (review size) and 1920 × 1080. The minimum
window is 720 × 480. The mini player is separate (`components/mini_player.md`).

### 10.1 Library shell (Timeline, Folders, Albums …)

```
1280 × 800, comfortable, LTR
┌──────────────────────────────────────────────────────────────────────────────┐ pane (sidebar)
│ title bar 48: [logo] Lucidra   [ filter_bar search 560 max, centred ]  [⚙][–][□][×] │
│ ┌────────────┐ ┌───────────────────────────────────────────────────────────┐ │
│ │ nav card    │ │ content card (floating_card, r18)                     ┃rail│ │
│ │ 246         │ │ view header 64 (PAGE_HEAD + PAGE_SUB + view controls) ┃ 44 │ │
│ │             │ │ grid: PAD_X 16 … tiles … GUTTER 4                      ┃    │ │
│ │             │ │                                                        ┃    │ │
│ └────────────┘ └───────────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────────────────────────┘
 gutter 12 around and between cards
```

| | 1280 × 800 | 1920 × 1080 |
|---|---|---|
| Title bar | 48 | 48 |
| Body height | 800 − 48 − 12 (bottom gutter) = 740 | 1080 − 48 − 12 = 1020 |
| Nav card | 246 (auto-thin to 60 below 1100 px window width) | 246 |
| Content card | 1280 − 12 × 3 − 246 = **998** | 1920 − 36 − 246 = **1638** |
| Grid width (content − 2 × 16 − rail 44) | **922** | **1562** |
| Square tiles (target 180, gutter 4) | 5 columns × **181** px | 8 columns × **192** px |
| Justified rows (target 200) | ≈ 4–6 photos per row | ≈ 7–10 per row |
| Visible rows (square) | 3.6 (below the 64 px header) | 4.9 |
| Filter bar search field | 560 | 560 |

Columns = `floor((grid_w + gutter) / (target + gutter))`. Tile = `(grid_w − (cols − 1) ×
gutter) / cols`. Section headers (48) sit between rows and are sticky at the top of the content
card.

### 10.2 Viewer and Player (media windows)

```
1280 × 800, Viewer, chrome shown, LTR
┌──────────────────────────────────────────────────────────────────────────────┐ stage (canvas)
│ ░ SCRIM_TOP 112 ░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░ │
│ [←] (IMG_2041.HEIC 3/128)                                  [i][⋯]   [–][□][×] │ top bar, 48
│                                                                              │
│ (‹)                     image, fitted, full window                       (›) │ nav 44 round,
│                                                                              │ 16 from edge
│                                                                              │
│ ░ SCRIM_BOTTOM 176 ░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░ │
│              ╭─ floating_toolbar ~ 520 × 56, centred ─╮                       │
│              ╰────────────────────────────────────────╯   EDGE 16 from bottom │
└──────────────────────────────────────────────────────────────────────────────┘
```

| | 1280 × 800 | 1920 × 1080 |
|---|---|---|
| Top bar | 48, no card: icon buttons on `SCRIM_TOP` | same |
| Viewer toolbar | content width (≈ 520), centred, 16 from bottom | same |
| Player controls card | width = window − 2 × 24, max **1200** → **1232** at 1280 (max applied beyond) | **1200**, centred |
| Player controls height | 96 (scrubber row 32 + transport row 56 + pad 8) | 96 |
| Info panel (slide-over) | 380 at the end edge, full height minus 12 gutters, floating card | 380 |
| Image area while info is docked | 1280 − 380 − 12 = 888 | 1528 |

### 10.3 Keyboard bindings referenced by the components

PLAN §5.3 defaults, extended. Single source; components refer to this table.

| Key | Viewer | Player | Library |
|---|---|---|---|
| Space | Play/pause slideshow (animated: play/pause) | Play / pause | Quick look (open Viewer over grid) |
| ← / → | Previous / next (mirrored in RTL, §6.1) | Seek −5 / +5 s (never mirrored) | Move focus |
| Shift + ← / → | — | Seek −1 / +1 s | Extend selection |
| ↑ / ↓ | — | Volume +5 / −5 % | Move focus by row |
| J / K / L | — | −10 s / pause / +10 s (L again: 2× …) | — |
| `,` / `.` | — | Frame back / forward (pauses) | — |
| `[` / `]` | — | Speed −0.25 / +0.25 (0.25–4×) | — |
| `\` | — | Speed 1× | — |
| M | — | Mute | — |
| C / V | — | Subtitles menu / cycle subtitle track | — |
| A | — | Audio track menu | — |
| B | — | A-B loop: set A, set B, clear | — |
| P | — | Picture in picture (mini player) | — |
| F / Esc | Fullscreen / leave fullscreen (Esc also closes panels first) | same | — |
| Z | Zen mode | — | — |
| I | Info panel | Info panel | Info panel for focus |
| + / − / 0 / 1 | Zoom in / out / fit / 100 % | Video zoom | Grid tile size |
| R / Shift+R | Rotate 90° cw / ccw | Rotate video | — |
| Home / End | First / last in folder | Start / end | First / last item |
| Page Up / Down | — | Previous / next chapter | Scroll by a page |
| Enter | — | — | Open focused |
| Ctrl + A | — | — | Select all |
| Ctrl + F or `/` | — | — | Focus filter bar |
| Ctrl + O | Open file | Open file | Add folder |
| F2 | Rename | — | Rename |
| Del / Shift+Del | Move to trash (Undo toast 8 s) / delete permanently (confirm) | same | same |
| 0–5 | Rating | — | Rating (selection) |
| Ctrl + D | Favourite | Favourite | Favourite (selection) |
| T | Add tag | — | Add tag (selection) |
| G | — | — | Toggle justified / square layout |
| N / Shift + N | — | Next / previous item in playlist (also Ctrl + → / ←) | — |
| Alt + S / Alt + R | Slideshow shuffle / — | Shuffle / repeat cycle | — |
| Q | — | Focus queue (audio) | — |
| Ctrl + C | Copy image | Copy screenshot of frame | Copy files |
| S | — | Screenshot | — |
| Alt + ← / → | Back / forward (navigation stack; mirrored) | same | same |
| ? | Shortcut sheet | same | same |

---

## 11. Persistence (UX "remember everything")

| What | Scope |
|---|---|
| Window size, position, maximised, monitor | per window kind (main, viewer, mini player) |
| Theme, language, density, reduce motion | global |
| Viewer zoom mode (fit / fill / 100 %), background, info panel open, docked or floating | global |
| Player volume, mute, speed reset rule, subtitle size | global |
| Playback position, audio track, subtitle track, subtitle delay | per file (`playback_state`), per series for tracks |
| Grid layout (square / justified), tile size, sort, group-by | per view |
| Scroll position, selection, filters | per navigation-stack entry |
| Mini player corner and size | global |

---

## 12. Kit gaps for Lucidra (summary)

1. **Icons:** ~45 media and library glyphs missing (§5.3), and ~23 present in the subset font
   without an `Icon` variant. `directed()` must also swap chevron-left/right.
2. **No group opacity:** chrome auto-hide needs `fade::scoped(alpha)` (§4.7).
3. **Filled glyphs:** the heart and the star must be drawn filled when on. Lucide is
   outline-only. Use a second glyph (`heart` drawn twice: outline in `accent` + a NEW filled
   `heart` SVG path via the canvas), or accept outline + `accent` colour. Owner pick.
4. **Reduced motion on Linux and macOS** is not read (`motion::os_animates` returns `true`).
5. **`text_muted` fails AA** in both themes. Do not use it for readable text, and move `SECTION`
   captions to `text_sub`.
6. **Focus shade alone is < 3:1** (§8.1). Add the accent-coloured glyph or label on focus.
7. **No media widgets:** scrubber, virtual grid, rail, video surface and gradient scrim are all
   new (`components/`).
8. **Spinner and logo** are OpenCircle's: replace them (`spinner.rs`, `logo.rs`).
9. **Slider and progress mirror in RTL.** Correct for volume. The scrubber must opt out (an
   explicit LTR scope).
10. **No density scope:** add `Density` next to `dir` and `scale` (§7).
11. **Tooltips are native-title style pills** (`tooltip.rs`, 10 px gap). Fine. Add the keycap
    hint (`KEYCAP` role) to every icon-button tooltip.
12. **`slide_over` is fixed at 380** and overlays only. The info panel's "docked" mode (pushes
    the image) is new.
