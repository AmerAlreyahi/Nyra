// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/tokens.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The design's sizes, radii, spacing, type roles and fixed colours
//! (`newdesing/styles/ui-kit.css`): every screen takes its numbers from here.

use iced::font::Weight;

/// Corner radii.
pub mod radius {
    pub const KEYCAP: f32 = 6.0;
    /// A menu's row (`rounded-md`) and the menu itself (`rounded-lg`, the tray menu).
    pub const MENU_ITEM: f32 = 6.0;
    pub const MENU: f32 = 8.0;
    pub const PILL: f32 = 7.5;
    /// Button, icon button, nav item.
    pub const CONTROL: f32 = 9.0;
    /// Segmented track, input, shortcut box.
    pub const TRACK: f32 = 10.0;
    /// Card, toast, chip, the bar's input, CTA, tray row.
    pub const CARD: f32 = 12.0;
    pub const DROPDOWN: f32 = 14.0;
    pub const WINDOW: f32 = 16.0;
    pub const DRAWER: f32 = 18.0;
    pub const FULL: f32 = 999.0;
}

/// Gaps and paddings; `[vertical, horizontal]` pairs as iced's `Padding` takes them.
pub mod space {
    pub const GAP: f32 = 6.0;
    pub const BAR_PAD: f32 = 6.0;
    pub const TRACK_PAD: f32 = 3.0;
    pub const TRACK_GAP: f32 = 2.0;
    pub const ROW_Y: f32 = 10.0;
    pub const PAGE: [f32; 2] = [16.0, 20.0];
    pub const CARD: [f32; 2] = [9.0, 10.0];
    /// Inside a toolbar's panel (`surface::panel`).
    pub const PANEL: f32 = 12.0;
}

/// Keyboard focus (`focus::shade`): how far clear of a scroll area's edge a
/// focused control is scrolled. (Its look is the theme's `accent_soft`.)
pub mod focus {
    pub const MARGIN: f32 = 12.0;
}

/// Settings round 2 (owner-approved floating-card design, 2026-11-26): the shell's sizes. One block:
/// every number of the new Settings window that no other part shares.
pub mod settings {
    /// The title bar's height (`r2` `.tbar`: 48 px).
    pub const HEADER: f32 = 48.0;
    /// The sidebar card's width, and its collapsed (icons only) width.
    pub const NAV: f32 = 246.0;
    pub const NAV_THIN: f32 = 60.0;
    /// The gap round and between the two floating cards.
    pub const GUTTER: f32 = 12.0;
    pub const CARD_RADIUS: f32 = 18.0;
    /// The page's widest (padding included), and its padding `[top, side]`.
    pub const CONTENT_MAX: f32 = 880.0;
    pub const CONTENT_PAD: [f32; 2] = [28.0, 36.0];
    /// Between a page's sections.
    pub const SECTION_GAP: f32 = 18.0;
    /// The title bar's search, at its widest.
    pub const SEARCH_W: f32 = 560.0;
    /// The page header's icon tile.
    pub const TILE: f32 = 40.0;
    /// The window width from which a page's clip stands in a column beside the page, that
    /// column's width and its side padding.
    pub const WIDE: f32 = 1560.0;
    pub const CLIP_COLUMN: f32 = 380.0;
    pub const CLIP_PAD_X: f32 = 20.0;
    /// Gap between the page content and the wide-window preview column.
    pub const CLIP_GAP: f32 = 24.0;
    /// The Report a problem dialog's width, and its flag.
    pub const REPORT_W: f32 = 420.0;
    pub const FLAG: f32 = 18.0;
    /// An empty state's glyph and its vertical padding (Extensions).
    pub const EMPTY_GLYPH: f32 = 20.0;
    pub const EMPTY_PAD_Y: f32 = 24.0;
    /// Bottom breathing room inside the page scroll (`r2.css` `.r2 .main .inner`).
    pub const CONTENT_PAD_BOTTOM: f32 = 48.0;
    /// Section box corners, outer padding `[y, x]` and caption padding (`r2.css` `.r2 .sec`).
    pub const SECTION_RADIUS: f32 = 14.0;
    pub const SECTION_PAD: [f32; 2] = [4.0, 20.0];
    pub const SECTION_HEAD_TOP: f32 = 15.0;
    pub const SECTION_HEAD_BOTTOM: f32 = 5.0;
    /// Vertical padding of a row inside a section (`kit.css` `.sec .row`: 12 px + 36 px = 60 px).
    pub const ROW_PAD_Y: f32 = 12.0;
    /// Gap between a block's text and its cards, and between cards in a grid (`extra.css` `.chcs`, `r2.css` `.tgrid`/`.lgrid`).
    pub const BLOCK_GAP: f32 = 12.0;
    pub const CARD_GAP: f32 = 12.0;
    /// Choice card dimensions (`extra.css` `.chc`, `r2.css` `.chc.v`).
    pub const CHOICE_PAD: f32 = 14.0;
    pub const CHOICE_TILE: f32 = 36.0;
    pub const CHOICE_ICON: f32 = 18.0;
    pub const CHOICE_WIDE_H: f32 = 92.0;
    pub const CHOICE_TALL_H: f32 = 136.0;
    /// Appearance mini-window heights (16:10 at 3-col mode and 5-col theme/look widths) and card padding.
    pub const MINI_MODE_H: f32 = 140.0;
    pub const MINI_THEME_H: f32 = 82.0;
    pub const MODE_CARD_PAD: f32 = 10.0;
    pub const MINI_CARD_PAD: f32 = 6.0;
    pub const MINI_CARD_PAD_BOTTOM: f32 = 8.0;
    pub const MINI_CARD_GAP: f32 = 7.0;
    /// Demo drawer (`r2.css` `.r2 .sec.exp` / `r2.py` `drawer`).
    pub const DEMO_W: f32 = 372.0;
    pub const DEMO_H: f32 = 210.0;
    pub const DEMO_GAP: f32 = 22.0;
    pub const DEMO_PAD: f32 = 16.0;
    pub const DEMO_MEDIA_RADIUS: f32 = 11.0;
    /// Active / inactive pager dot sizes (`.clips i`, `.clips i.on`).
    pub const PAGER_DOT: f32 = 6.0;
    pub const PAGER_DOT_ON: f32 = 16.0;
    /// Preview maximise popup (Variant A, `design-v060-preview-max/build.py`).
    pub const PREVIEW_MAX_MARGIN: f32 = 14.0;
    pub const PREVIEW_MAX_RADIUS: f32 = 22.0;
    /// The maximised preview panel's widest size (ultrawide windows).
    pub const PREVIEW_MAX_W: f32 = 1240.0;
    pub const PREVIEW_BIGGER_BTN: f32 = 32.0;
    pub const PREVIEW_BIGGER_INSET: f32 = 10.0;
    pub const PREVIEW_MAX_CLOSE: f32 = 34.0;
    pub const PREVIEW_MAX_PLAY: f32 = 44.0;
    /// Offline model list: icon tile, progress bar width, and row spacing (`extra.css` `.mic`, `.dlp`, `.mrow2`).
    pub const MODEL_TILE: f32 = 30.0;
    pub const MODEL_BAR_W: f32 = 150.0;
    pub const NOTE_TILE: f32 = 28.0;
    /// OpenRouter connection card (Option A, r2.css .concard).
    pub const CONCARD_RADIUS: f32 = 16.0;
    pub const CONCARD_TILE: f32 = 48.0;
    pub const CONCARD_TILE_RADIUS: f32 = 14.0;
    pub const CONCARD_GAP: f32 = 18.0;
    pub const CONCARD_PAD: [f32; 2] = [22.0, 24.0];
    pub const CONCARD_OK_PAD: [f32; 2] = [18.0, 22.0];
    pub const CONCARD_WAIT_MAX: f32 = 420.0;
    pub const CONCARD_DESC_MAX: f32 = 520.0;
    pub const CONCARD_WAIT_PAD: [f32; 2] = [12.0, 14.0];
    pub const CONCARD_ICON: f32 = 20.0;
    pub const CONCARD_ACTION_TOP: f32 = 4.0;
    pub const CONCARD_SPINNER: f32 = 26.0;
    pub const CONCARD_OK_TINT: f32 = 0.07;
    pub const CONCARD_OK_BORDER_A: f32 = 0.32;
    pub const CONCARD_OK_TILE_A: f32 = 0.16;
    pub const CONCARD_OK_TILE_RIM_A: f32 = 0.30;
    pub const CONCARD_ERR_TINT: f32 = 0.05;
    pub const CONCARD_ERR_BORDER_A: f32 = 0.22;
    pub const CONCARD_ERR_TILE_A: f32 = 0.12;
    pub const CONCARD_ERR_TILE_RIM_A: f32 = 0.28;
}

/// Compact kit button sizes and tints (shared across cards and dialogs).
pub mod button {
    pub const COMPACT_ACCENT_H: f32 = 42.0;
    pub const COMPACT_ACCENT_RADIUS: f32 = 11.0;
    pub const COMPACT_ACCENT_PAD_X: f32 = 24.0;
    pub const COMPACT_ACCENT_HOVER_MIX: f32 = 0.10;
    pub const COMPACT_ELEVATED_H: f32 = 38.0;
    pub const COMPACT_ELEVATED_PAD_X: f32 = 20.0;
    pub const COMPACT_PILL_H: f32 = 28.0;
    pub const COMPACT_PILL_PAD_X: f32 = 12.0;
    pub const COMPACT_DANGER_BORDER_A: f32 = 0.34;
    pub const COMPACT_DANGER_HOVER_A: f32 = 0.10;
}

/// Fixed control sizes.
pub mod size {
    use iced::Size;

    pub const ICON_BUTTON: f32 = 34.0;
    /// A toolbar's panel (Snip's group panels, More).
    pub const PANEL: f32 = 252.0;
    pub const HEADER: f32 = 40.0;
    pub const HEADER_COMPACT: f32 = 36.0;
    pub const CAPTION_BUTTON: f32 = 46.0;
    pub const NAV_ITEM: f32 = 36.0;
    /// A settings page's control column (owner, 2026-10-28: every row's
    /// control has this one left edge and width; `setting_row`).
    pub const CONTROL_COLUMN: f32 = 300.0;
    /// A settings row's least height inside its padding (a one-line
    /// description beside a 36 px control).
    pub const ROW_MIN: f32 = 38.0;
    pub const SHORTCUT: Size = Size::new(CONTROL_COLUMN, 36.0);
    pub const KEYCAP_H: f32 = 24.0;
    pub const CTA_H: f32 = 44.0;
    pub const ICON: f32 = 16.0;
    /// A side panel's closed handle (`edge_slide::handle`): its width and height, and its arrow.
    pub const HANDLE: (f32, f32) = (22.0, 64.0);
    pub const HANDLE_ARROW: f32 = 14.0;
    pub const ICON_SMALL: f32 = 14.0;
    pub const DOT: f32 = 6.0;
    pub const TOAST_DOT: f32 = 8.0;
}

/// A text style: size in px, weight, monospace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Role {
    pub size: f32,
    pub weight: Weight,
    pub mono: bool,
}

const fn role(size: f32, weight: Weight) -> Role {
    Role {
        size,
        weight,
        mono: false,
    }
}

impl Role {
    pub const PAGE_TITLE: Role = role(16.0, Weight::Semibold);
    /// A top-level page's title in the content card (Timeline, Folders...): polish 2026-12-07,
    /// 28 / 600 (owner: "the proposed 28").
    pub const PAGE: Role = role(28.0, Weight::Semibold);
    /// An empty state's heading and body (polish 2026-12-07: 22 / 600 and 14, line 1.5).
    pub const EMPTY_HEAD: Role = role(22.0, Weight::Semibold);
    pub const EMPTY_BODY: Role = role(14.0, Weight::Normal);
    /// Settings round 2: a page header's title and subtitle (`r2.css` `.ph h1`, `.ph p`).
    pub const PAGE_HEAD: Role = role(20.0, Weight::Semibold);
    pub const PAGE_SUB: Role = role(12.5, Weight::Normal);
    /// Settings round 2: a choice card's title and description (`extra.css` `.chc .ct`, `.chc .cd`).
    pub const CHOICE_TITLE: Role = role(13.5, Weight::Semibold);
    pub const CHOICE_DESC: Role = role(12.0, Weight::Normal);
    /// Settings round 2: a demo block's title (`extra.css` `.rt.big`).
    pub const DEMO_TITLE: Role = role(15.5, Weight::Semibold);
    /// Preview maximise popup title (`build.py` `.m_ttl h2`: 21 px).
    pub const PREVIEW_MAX_TITLE: Role = role(21.0, Weight::Semibold);
    /// OpenRouter connection card heading, connected heading, CTA label, and mono countdown.
    pub const CONCARD_HEAD: Role = role(16.0, Weight::Semibold);
    pub const CONCARD_OK_HEAD: Role = role(15.0, Weight::Semibold);
    pub const CONCARD_CTA: Role = role(13.5, Weight::Semibold);
    pub const CONCARD_COUNT: Role = Role {
        size: 12.5,
        weight: Weight::Normal,
        mono: true,
    };
    pub const ROW_TITLE: Role = role(13.0, Weight::Medium);
    pub const ROW_DESC: Role = role(11.5, Weight::Normal);
    pub const NAV: Role = role(12.5, Weight::Medium);
    pub const CONTROL: Role = role(12.0, Weight::Medium);
    /// A pill of onboarding's step track (`!text-[11px]`).
    pub const STEP: Role = role(11.0, Weight::Medium);
    /// A call to action's label (`button::cta_label`, the setup's "→").
    pub const CTA: Role = role(13.0, Weight::Semibold);
    /// A figure in mono (the setup's progress percent).
    pub const FIGURE: Role = Role {
        mono: true,
        ..role(12.0, Weight::Semibold)
    };
    /// A card's title (the model download card's, `.oc-model-title`).
    pub const CARD_HEADING: Role = role(14.0, Weight::Semibold);
    /// A small line beside a title (`.oc-model-meta`), and its strong part.
    pub const META: Role = role(11.0, Weight::Normal);
    pub const META_STRONG: Role = role(11.0, Weight::Semibold);
    pub const BAR_PILL: Role = role(11.5, Weight::Medium);
    /// A small label over a control (the chat drawer's "AI chat stays open").
    pub const LABEL: Role = role(11.5, Weight::Medium);
    pub const CHAT: Role = role(13.0, Weight::Normal);
    /// A menu row's label and its shortcut hint (the tray menu).
    pub const MENU: Role = role(13.0, Weight::Normal);
    pub const MENU_HINT: Role = role(10.5, Weight::Normal);
    /// A card's note and a toast's line (`.as-note`, `.oc-toast`).
    pub const NOTE: Role = role(12.0, Weight::Normal);
    pub const CARD_TITLE: Role = role(11.5, Weight::Semibold);
    pub const CARD_DESC: Role = role(10.5, Weight::Normal);
    pub const BADGE: Role = role(10.0, Weight::Semibold);
    pub const KEYCAP: Role = Role {
        mono: true,
        ..role(11.0, Weight::Medium)
    };
    /// Upper case, muted text (`kit::text` applies both).
    pub const SECTION: Role = role(10.5, Weight::Semibold);
    pub const APP_NAME: Role = role(18.0, Weight::Semibold);
    /// Lucidra (spec §4.2 NEW): the Player's elapsed / total time (`1:02:03`), mono so the
    /// scrubber row never jitters.
    pub const TIMECODE: Role = Role {
        mono: true,
        ..role(12.5, Weight::Medium)
    };
}

/// Colours that stay the same in every theme.
pub mod fixed {
    use iced::Color;

    /// emerald-400.
    pub const SUCCESS: Color = Color::from_rgb8(0x34, 0xd3, 0x99);
    /// The recording red (light, dark theme) and the paused amber (R1 bar design).
    pub const REC: (Color, Color) = (
        Color::from_rgb8(0xdc, 0x26, 0x26),
        Color::from_rgb8(0xf8, 0x71, 0x71),
    );
    pub const AMBER: (Color, Color) = (
        Color::from_rgb8(0xb4, 0x53, 0x09),
        Color::from_rgb8(0xfb, 0xbf, 0x24),
    );
    /// The duration chip's dark glass and the thumbnail's timer line rest colour.
    pub const GLASS: Color = Color::from_rgba8(8, 12, 24, 0.72);
    pub const GLASS_LINE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.25);
    /// rose-400.
    pub const DANGER: Color = Color::from_rgb8(0xfb, 0x71, 0x85);
    /// amber-400/500 (older version / warning chip).
    pub const WARN: Color = Color::from_rgb8(0xf5, 0x9e, 0x0b);
    /// The window's close button under the cursor, and its glyph.
    pub const CLOSE_HOVER: Color = Color::from_rgb8(0xc4, 0x2b, 0x1c);
    pub const ON_CLOSE: Color = Color::WHITE;
    /// Text on an accent or success button (slate-950).
    pub const ON_ACCENT: Color = Color::from_rgb8(0x02, 0x06, 0x17);
    /// Mini-window outer stroke and screen-border look preview colours (`theme_preview`).
    pub const MINI_BORDER: Color = Color::from_rgba8(100, 116, 139, 0.28);
    pub const LOOK_MINI_BG: Color = Color::from_rgb8(0x0d, 0x15, 0x26);
    pub const LOOK_MINI_WIN: Color = Color::from_rgb8(0xe8, 0xed, 0xf6);
    pub const LOOK_MINI_BAR: Color = Color::from_rgb8(0x9a, 0xa7, 0xbd);
    /// The theme preview's mini window: the light pane's tint and its text lines (light, dark).
    pub const MINI_PANE_TINT: Color = Color::from_rgb8(0xb8, 0xc4, 0xd6);
    pub const MINI_LINE: (Color, Color) = (
        Color::from_rgb8(0x64, 0x74, 0x8b),
        Color::from_rgb8(0x9f, 0xb4, 0xd8),
    );
    /// A swatch of a selection with mixed colours.
    pub const MIXED_SWATCH: Color = Color::from_rgb8(128, 128, 128);
    /// Preview demo block (dark theme) and Variant A maximised panel surfaces (`hero`).
    pub const DEMO_DARK_BG: Color = Color::from_rgba8(5, 12, 28, 0.35);
    pub const PREVIEW_DIM_LIGHT: Color = Color::from_rgba8(15, 23, 42, 0.34);
    pub const PREVIEW_DIM_DARK: Color = Color::from_rgba8(3, 8, 20, 0.56);
    pub const PREVIEW_PANEL_BG: Color = Color::from_rgb8(0x0b, 0x12, 0x26);
    pub const PREVIEW_EYEBROW: Color = Color::from_rgb8(0x7d, 0xd3, 0xfc);
    pub const PREVIEW_BTN_BG: Color = Color::from_rgba8(8, 14, 30, 0.46);
    pub const PREVIEW_BTN_HOT: Color = Color::from_rgba8(8, 14, 30, 0.72);
    pub const PREVIEW_CLOSE_BG: Color = Color::from_rgba8(8, 14, 30, 0.50);
    pub const PREVIEW_CLOSE_HOT: Color = Color::from_rgba8(8, 14, 30, 0.78);
    pub const PREVIEW_RM_BG: Color = Color::from_rgba8(8, 14, 30, 0.78);
    pub const PREVIEW_WHITE_12: Color = Color::from_rgba8(255, 255, 255, 0.12);
    pub const PREVIEW_WHITE_14: Color = Color::from_rgba8(255, 255, 255, 0.14);
    pub const PREVIEW_WHITE_20: Color = Color::from_rgba8(255, 255, 255, 0.20);
    pub const PREVIEW_WHITE_22: Color = Color::from_rgba8(255, 255, 255, 0.22);
    pub const PREVIEW_WHITE_28: Color = Color::from_rgba8(255, 255, 255, 0.28);
    pub const PREVIEW_WHITE_38: Color = Color::from_rgba8(255, 255, 255, 0.38);
    pub const PREVIEW_WHITE_42: Color = Color::from_rgba8(255, 255, 255, 0.42);
    pub const PREVIEW_WHITE_78: Color = Color::from_rgba8(255, 255, 255, 0.78);
    pub const PREVIEW_WHITE_82: Color = Color::from_rgba8(255, 255, 255, 0.82);
    pub const PREVIEW_WHITE_86: Color = Color::from_rgba8(255, 255, 255, 0.86);
    /// Simple trim player (D-07 B: same dark panel family as Settings preview popup).
    pub const TRIM_PANEL_TOP: Color = Color::from_rgb8(0x12, 0x1b, 0x33);
    pub const TRIM_PANEL_BOT: Color = Color::from_rgb8(0x0c, 0x13, 0x26);
    pub const TRIM_TEXT: Color = Color::from_rgb8(0xf1, 0xf5, 0xf9);
    pub const TRIM_SUB: Color = Color::from_rgba8(226, 232, 240, 0.72);
    pub const TRIM_ACCENT: Color = Color::from_rgb8(0x60, 0xa5, 0xfa);
    pub const TRIM_ACCENT_TEXT: Color = Color::from_rgb8(0x06, 0x10, 0x1f);
    pub const TRIM_ACCENT_GLOW: Color = Color::from_rgba8(96, 165, 250, 0.55);
    pub const TRIM_LINE: Color = Color::from_rgba8(255, 255, 255, 0.10);
    pub const TRIM_RING: Color = Color::from_rgba8(255, 255, 255, 0.16);
    pub const TRIM_BORDER: Color = Color::from_rgba8(255, 255, 255, 0.08);
    pub const TRIM_WAVE_BG: Color = Color::from_rgba8(255, 255, 255, 0.04);
    pub const TRIM_SHADE: Color = Color::from_rgba8(8, 12, 24, 0.42);
    pub const TRIM_PLAY_OVERLAY: Color = Color::from_rgba8(8, 12, 24, 0.55);
    pub const TRIM_PLAY_INK: Color = Color::from_rgb8(0x0b, 0x12, 0x20);
    pub const TRIM_GRIP: Color = Color::from_rgb8(0x64, 0x74, 0x8b);
    pub const TRIM_MEDIA_TOP: Color = Color::from_rgb8(0x1e, 0x3a, 0x8a);
    pub const TRIM_MEDIA_BOT: Color = Color::from_rgb8(0x0f, 0x17, 0x2a);
    pub const TRIM_SPINNER_TRACK: Color = Color::from_rgba8(96, 165, 250, 0.30);
    /// `.oc-code-surface`: (background, text) on dark and on light themes.
    pub const CODE_DARK: (Color, Color) = (
        Color::from_rgba8(12, 16, 26, 0.72),
        Color::from_rgb8(0xe2, 0xe8, 0xf0),
    );
    pub const CODE_LIGHT: (Color, Color) = (
        Color::from_rgba8(15, 23, 42, 0.06),
        Color::from_rgb8(0x0f, 0x17, 0x2a),
    );
    /// A code block's colours per `code_colors::Kind` (plain, keyword, string,
    /// number, comment, function, type) on the dark and on the light surface
    /// (each >= 4.5:1 on it: `code_kinds_read_on_their_surface`).
    pub const CODE_DARK_KINDS: [Color; 7] = [
        CODE_DARK.1,
        Color::from_rgb8(0xff, 0x7b, 0x72),
        Color::from_rgb8(0xa5, 0xd6, 0xff),
        Color::from_rgb8(0x79, 0xc0, 0xff),
        Color::from_rgb8(0x8b, 0x94, 0x9e),
        Color::from_rgb8(0xd2, 0xa8, 0xff),
        Color::from_rgb8(0xff, 0xa6, 0x57),
    ];
    pub const CODE_LIGHT_KINDS: [Color; 7] = [
        CODE_LIGHT.1,
        Color::from_rgb8(0xcf, 0x22, 0x2e),
        Color::from_rgb8(0x0a, 0x30, 0x69),
        Color::from_rgb8(0x05, 0x50, 0xae),
        Color::from_rgb8(0x57, 0x60, 0x6a),
        Color::from_rgb8(0x6f, 0x42, 0xc1),
        Color::from_rgb8(0x95, 0x38, 0x00),
    ];

    /// The overlay's own marks over the frozen frame (the same over any
    /// picture, so no theme): text found in select-text mode, every word and
    /// the picked ones; a selected word (flat, like a document's selection);
    /// a selection's handles, and the shadow under its corner brackets; the
    /// black behind a zoomed-out frame.
    pub const WORD: Color = Color::from_rgba8(0x9b, 0xb4, 0xff, 0.22);
    pub const WORD_PICKED: Color = Color::from_rgba8(0x5a, 0x8c, 0xff, 0.55);
    pub const TEXT_SELECTION: Color = Color::from_rgba8(0x8f, 0x80, 0xff, 0.35);
    pub const HANDLE: Color = Color::WHITE;
    pub const BRACKET_SHADOW: Color = Color::from_rgba8(0, 0, 0, 0.35);
    pub const BACKDROP: Color = Color::BLACK;
    /// The dim over a window behind a modal dialog: black 55 %, ONE rule for all 9 themes (polish
    /// 2026-12-07, proposal §3.8): black scales every colour alike, so the app behind keeps the
    /// same presence in every theme (its text ~3.9-4.2:1, recognisable, clearly behind).
    pub const MODAL_DIM: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.55);
    /// The squares behind a picture with a cut-out background (the same on
    /// any theme, like every editor's transparency grid).
    pub const CHECKER: (Color, Color) = (
        Color::from_rgb8(0xf4, 0xf4, 0xf5),
        Color::from_rgb8(0xd4, 0xd4, 0xd8),
    );
}

// === widgets style E ===
/// Floating-widget style E (two-tone, grouped segments): recessed `track`
/// tray with raised `widget` segments. Radii and the gap reuse `radius::*` / `space::GAP`.
pub mod widget_e {
    /// Outer tray padding, rim included (design: `.ws` 1 px border + 5 px margin).
    pub const TRAY_PAD_X: f32 = 6.0;
    pub const TRAY_PAD_Y: f32 = 6.0;
    /// Raised segment (`.gp`) inner padding and item gap.
    pub const SEGMENT_PAD_X: f32 = 5.0;
    /// The bar's (36 px pills in a 56 px tray); the Snip toolbar's is 3 (34 px buttons, 52 px tray),
    /// the translate pill's 1 (34 px chips, 48 px tray).
    pub const SEGMENT_PAD_Y: f32 = 4.0;
    pub const SEGMENT_PAD_Y_SNIP: f32 = 3.0;
    pub const SEGMENT_PAD_Y_PILL: f32 = 1.0;
    pub const SEGMENT_GAP: f32 = 2.0;
    /// The space between two segments of a tray (design: 8).
    pub const TRAY_GAP: f32 = 8.0;
    /// The space between two floating widgets that belong together (the Snip toolbar and its options
    /// row: two separate widgets, owner 2026-11-28), logical px, scaled with the window.
    pub const WIDGET_GAP: f32 = 8.0;
    /// The chat composer's round send / stop button (`.send`).
    pub const SEND: f32 = 30.0;
    /// Quiet close button (`.qx`).
    pub const QUIET_X: f32 = 28.0;
    /// Action pill height inside a segment (`.pl`).
    pub const PILL_H: f32 = 36.0;
    /// Size readout pill inside a segment (`.szc`).
    pub const SIZE_PILL_H: f32 = 30.0;
    /// Menu padding and row height (`.mn` / `.mr`).
    pub const MENU_PAD: f32 = 7.0;
    /// A floating menu's width (`.mn` 244 with the glossary's 272 / the language list's 264 apart)
    /// and its separator (`.mhr`: 1 px + 5 px above and below).
    pub const MENU_W: f32 = 244.0;
    /// The rest of the menu width family (design widths): language list `.mn` 264, glossary 272,
    /// recording device menu 280, the Snip More menu 290 (Arabic labels need 304).
    pub const MENU_W_LANG: f32 = 264.0;
    pub const MENU_W_GLOSSARY: f32 = 272.0;
    pub const MENU_W_REC: f32 = 280.0;
    pub const MENU_W_MORE: f32 = 290.0;
    /// Settings' menu buttons (the glossary "More"): the design draws no width, today's 220 stays.
    pub const MENU_W_BUTTON: f32 = 220.0;
    pub const MENU_W_MORE_AR: f32 = 304.0;
    pub const MENU_SEP_H: f32 = 11.0;
    pub const MENU_ITEM_H: f32 = 34.0;
    /// Current-row start indicator bar (`.mr.cur::before`).
    pub const CURRENT_BAR_W: f32 = 3.0;
    pub const CURRENT_BAR_H: f32 = 16.0;
    /// Steps strip (`.strip`, `.sth`, `.stp`, `.btnw`): padding/gap, header,
    /// header quiet buttons, thumbnail height, badge inset, action buttons.
    pub const STRIP_PAD: f32 = 8.0;
    /// The strip's 1 px rim (design `.strip`: 112 = 94 + 2 x 8 + 2, 418 = 4 steps).
    pub const STRIP_RIM: f32 = 1.0;
    pub const STRIP_TOP: f32 = 24.0;
    pub const STRIP_HEAD_BTN: f32 = 22.0;
    pub const STRIP_THUMB_W: f32 = 94.0;
    pub const STRIP_THUMB_H: f32 = 64.0;
    pub const STRIP_BADGE_INSET: f32 = 5.0;
    pub const STRIP_BTN_H: f32 = 36.0;
    pub const STRIP_BTN_RADIUS: f32 = 11.0;
    /// Live pin frame border (`.pinw`) and hover toolbar inset (`.pinbar`).
    pub const PIN_BORDER: f32 = 3.0;
    pub const PIN_BAR_INSET: f32 = 10.0;
    /// The hover bar's size (`.pinbar`: 44 high, 6 px + the rim in from its sides; 34 px buttons).
    pub const PIN_BAR_H: f32 = 44.0;
    pub const PIN_BAR_PAD_X: f32 = 7.0;

    /// The faint click-through mark's glyph on a live pin.
    pub const PIN_MARK: f32 = 14.0;
    /// The live pin's corner (`.pinw`, 14 px).
    pub const PIN_CORNER: f32 = super::radius::DROPDOWN;
}
// === end widgets style E ===

/// Lucidra's media tokens: chrome over arbitrary photos and video
/// (`docs/design/README.md` §3.4 "NEW media tokens", §4.5, §5.1, §8.2, §9). The theme-dependent
/// ones (the image stage, the card edge over media) are read through `media::`.
pub mod media {
    use iced::Color;

    /// Player letterbox in both themes (§3.4 `STAGE_VIDEO`): video is mastered for black.
    pub const STAGE_VIDEO: Color = Color::BLACK;
    /// The Viewer's user stage options besides Theme (§3.4 `STAGE_IMAGE`): Black, Grey.
    pub const STAGE_BLACK: Color = Color::BLACK;
    pub const STAGE_GREY: Color = Color::from_rgb8(0x80, 0x80, 0x80);
    /// The transparency checker's two squares and their side (§3.3 `CHECKER`, §3.4).
    pub const CHECKER: (Color, Color) = (
        Color::from_rgb8(0xf4, 0xf4, 0xf5),
        Color::from_rgb8(0xd4, 0xd4, 0xd8),
    );
    pub const CHECKER_SQUARE: f32 = 16.0;
    /// The scrims' colour at full strength (black; §3.4 `SCRIM_TOP` / `SCRIM_BOTTOM`).
    pub const SCRIM: Color = Color::BLACK;
    /// `SCRIM_TOP`: 40 % black at the top edge to clear at 112 px.
    pub const SCRIM_TOP_ALPHA: f32 = 0.40;
    pub const SCRIM_TOP_H: f32 = 112.0;
    /// `SCRIM_BOTTOM`: clear to 45 % black at the bottom edge, 176 px tall.
    pub const SCRIM_BOTTOM_ALPHA: f32 = 0.45;
    pub const SCRIM_BOTTOM_H: f32 = 176.0;
    /// `CARD_EDGE` on light themes (Daylight): a floating card's 1 px edge over media (dark
    /// themes use `rim`).
    pub const CARD_EDGE_LIGHT: Color = Color::from_rgba8(15, 23, 42, 0.18);
    /// `SELECT_RING` (§8.2): a 2 px `accent` ring outside a 2 px `widget` gap, round a tile of
    /// `TILE_RADIUS` (the ring's radius is the tile's + 4).
    pub const SELECT_RING: f32 = 2.0;
    pub const SELECT_GAP: f32 = 2.0;
    pub const TILE_RADIUS: f32 = 6.0;
    /// `CONTROL_PRIMARY` (§4.5): the round play / pause button, with an `ICON_PRIMARY` glyph
    /// (§5.1: 20 px, also the Viewer's previous / next).
    pub const CONTROL_PRIMARY: f32 = 44.0;
    pub const ICON_PRIMARY: f32 = 20.0;
    /// A floating card over media: radius 18 (§4.6 level 2).
    pub const CARD_RADIUS: f32 = 18.0;
    /// `SUBTITLE` (§3.4): white text, a 2 px outline of 85 % black, no box (mpv's defaults).
    pub const SUBTITLE: Color = Color::WHITE;
    pub const SUBTITLE_OUTLINE: Color = Color::from_rgba8(0, 0, 0, 0.85);
    pub const SUBTITLE_OUTLINE_W: f32 = 2.0;
    /// Text on `fixed::GLASS` over media (the title pill, badges: §9.3).
    pub const ON_GLASS: Color = Color::WHITE;
    /// The title pill on `GLASS` over media: padding [6, 10] (§9.3).
    pub const GLASS_PAD: [f32; 2] = [6.0, 10.0];
    /// The chrome surface's 1 px hairline over media (`chrome::surface`, both themes) and the
    /// divider between the groups of a chrome bar.
    pub const CHROME_RIM: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.14);
    pub const CHROME_DIVIDER: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.18);
    /// The same on light themes (the glass face follows the theme, owner 2026-12-07): a light
    /// frosted face, a dark hairline and divider.
    pub const CHROME_FILL_LIGHT: Color = Color::from_rgba(0.973, 0.98, 0.988, 0.80);
    pub const CHROME_RIM_LIGHT: Color = Color::from_rgba(0.059, 0.09, 0.165, 0.14);
    pub const CHROME_DIVIDER_LIGHT: Color = Color::from_rgba(0.059, 0.09, 0.165, 0.16);
    /// How far toward white a dark theme's `widget` is lifted for a tray's flat capsules (the
    /// design's lighter navy, `design/screens/viewer-toolbar`).
    pub const CHROME_CAPSULE_LIFT: f32 = 0.04;
    /// A tray's raised group (`chrome::tray`) under glass: a light wash on the dark glass, a dark
    /// one on the light glass (the design's lighter pills in a darker tray; AC-UXF-9).
    pub const CHROME_SEGMENT: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.09);
    pub const CHROME_SEGMENT_LIGHT: Color = Color::from_rgba(0.059, 0.09, 0.165, 0.08);
}

/// The one floating widget over media (`chrome`, owner 2026-12-07: "we have to standardise"):
/// every chrome surface in the Viewer and the Player — the top bar's pills and round buttons,
/// the edge buttons, the toolbar, the minimap, the info panel over the photo, the controls card,
/// the menus — has these. Its material is Liquid Glass on wgpu (`glass`), `fixed::GLASS` with a
/// `media::CHROME_RIM` hairline elsewhere.
pub mod chrome {
    /// A bar's height: the toolbar, the title pill, the caption pill, the round buttons (the
    /// edge buttons' 44 the owner liked).
    pub const HEIGHT: f32 = 44.0;
    /// Every chrome surface's corner: a bar is a capsule; a panel has the same corner.
    pub const RADIUS: f32 = 22.0;
    /// Inside a bar: (44 − 34) / 2, so its 34 px buttons sit 5 px from its edge.
    pub const PAD: f32 = 5.0;
    /// Inside a panel (controls card, info panel, menu), from its edge to its rows.
    pub const PANEL_PAD: f32 = 10.0;
    /// A bar's text (the title pill) from its ends.
    pub const TEXT_PAD: f32 = 16.0;
    /// The divider between a bar's groups: its height and the room on each side.
    pub const DIVIDER_H: f32 = 20.0;
    pub const DIVIDER_GAP: f32 = 6.0;
}

/// Lucidra's Viewer parts (`docs/design/components/{floating_toolbar,info_panel,compare_view,
/// empty_state}.md`).
pub mod viewer {
    use iced::Color;

    /// Every chrome surface's inset from the window's edge over media (`media::EDGE`, §4.3;
    /// one rule for all of them since the chrome was standardised, 2026-12-07: the design's
    /// 12 px gutter).
    pub const EDGE: f32 = 12.0;
    /// The media top bar's height: its 44 px chrome bar `EDGE` from the window's top and the
    /// same room under it (what the info panel keeps clear of).
    pub const TOP_BAR: f32 = EDGE + super::chrome::HEIGHT + EDGE;
    /// Info panel: the key column, a row's vertical padding, the histogram's height.
    pub const KEY_W: f32 = 96.0;
    pub const ROW_PAD_Y: f32 = 5.0;
    pub const HISTOGRAM_H: f32 = 64.0;
    /// The histogram's channels (theme-independent) and their alpha; luminance is `text_sub`
    /// at `HISTOGRAM_LUMA_ALPHA`.
    pub const HISTOGRAM_RGB: [Color; 3] = [
        Color::from_rgb8(0xf8, 0x71, 0x71),
        Color::from_rgb8(0x4a, 0xde, 0x80),
        Color::from_rgb8(0x60, 0xa5, 0xfa),
    ];
    pub const HISTOGRAM_ALPHA: f32 = 0.35;
    pub const HISTOGRAM_LUMA_ALPHA: f32 = 0.6;
    /// Compare view: the divider between panes, the focused pane's ring inset, a label's
    /// inset from its pane's top start, the difference underline.
    pub const PANE_DIVIDER: f32 = 2.0;
    pub const PANE_RING_INSET: f32 = 4.0;
    pub const PANE_LABEL_INSET: f32 = 12.0;
    pub const DIFF_LINE: f32 = 2.0;
    /// Empty state (polish 2026-12-07, proposal §3.5): the block's widest, the glyph tile, its
    /// corners and its glyph, the gaps (tile → headline, headline → body, body → buttons,
    /// between buttons), the primary button's height, side padding and corners.
    pub const EMPTY_MAX_W: f32 = 440.0;
    pub const EMPTY_TILE: f32 = 72.0;
    pub const EMPTY_TILE_RADIUS: f32 = 20.0;
    pub const EMPTY_GLYPH: f32 = 32.0;
    pub const EMPTY_GAPS: [f32; 4] = [20.0, 8.0, 20.0, 8.0];
    pub const EMPTY_BUTTON_H: f32 = 36.0;
    pub const EMPTY_BUTTON_PAD: f32 = 18.0;
    pub const EMPTY_BUTTON_RADIUS: f32 = 10.0;
}

/// Lucidra's Player parts (`docs/design/components/{scrubber,mini_player,now_playing}.md`):
/// the scrubber, the mini player and the audio now-playing view.
pub mod player {
    /// Scrubber: the rail (4 px, the hovered chapter segment 6), the 2 px gaps cut between
    /// chapters, the hit height (24; the full row is 32 with the timecodes).
    pub const RAIL: f32 = 4.0;
    pub const RAIL_HOT: f32 = 6.0;
    pub const CHAPTER_GAP: f32 = 2.0;
    pub const HIT: f32 = 24.0;
    pub const ROW: f32 = 32.0;
    /// The handle (14 px; 16 while dragged) and the hover line (2 px, the rail + 4 tall).
    pub const HANDLE: f32 = 14.0;
    pub const HANDLE_HELD: f32 = 16.0;
    pub const HOVER_LINE: f32 = 2.0;
    pub const HOVER_LINE_ALPHA: f32 = 0.6;
    /// The buffered range: `text_sub` at this alpha.
    pub const BUFFERED_ALPHA: f32 = 0.35;
    /// A-B loop: the `accent_soft` band's height and the two `accent` marks (2 × 10).
    pub const AB_BAND: f32 = 10.0;
    pub const AB_MARK: [f32; 2] = [2.0, 10.0];
    /// Between a timecode and the rail.
    pub const TIME_GAP: f32 = 12.0;
    /// The hover preview: the thumbnail's width (height by aspect, clamped), its card's frame
    /// and corner, the gap above the rail and the least room kept from the window's edges.
    pub const PREVIEW_W: f32 = 160.0;
    pub const PREVIEW_H: (f32, f32) = (68.0, 120.0);
    pub const PREVIEW_FRAME: f32 = 3.0;
    pub const PREVIEW_GAP: f32 = 10.0;
    pub const PREVIEW_EDGE: f32 = 6.0;
    /// The mini player's thin scrubber: 3 px at rest, 6 under the pointer.
    pub const THIN: f32 = 3.0;
    pub const THIN_HOT: f32 = 6.0;
    pub const THIN_HIT: f32 = 14.0;
    /// Mini player sizes: video default 400 × 225, audio 360 × 88; its round buttons over
    /// video, the art of the audio body.
    pub const MINI_VIDEO: (f32, f32) = (400.0, 225.0);
    pub const MINI_AUDIO: (f32, f32) = (360.0, 88.0);
    pub const MINI_ART: f32 = 64.0;
    pub const MINI_PAD: f32 = 12.0;
    /// Now playing: the art at most (480 on wide windows), the progress' widest, a queue
    /// row's height and art, the queue card's width.
    pub const ART: f32 = 360.0;
    pub const ART_WIDE: f32 = 480.0;
    pub const PROGRESS_MAX: f32 = 480.0;
    pub const QUEUE_ROW: f32 = 52.0;
    pub const QUEUE_ART: f32 = 40.0;
    pub const QUEUE_W: f32 = 380.0;
    /// The stage card's fill: the art's dominant colour at this strength over `widget`.
    pub const ART_TINT: f32 = 0.12;
    /// The now-playing bar docked under a page (`LibraryMusic.dc.html`): its height, corner,
    /// room from the content card's edges and side padding; the art (and its corner); the
    /// title column; the progress row's widest; the volume rail.
    pub const DOCK_H: f32 = 76.0;
    pub const DOCK_RADIUS: f32 = 16.0;
    pub const DOCK_MARGIN: f32 = 12.0;
    pub const DOCK_PAD: f32 = 18.0;
    pub const DOCK_GAP: f32 = 16.0;
    pub const DOCK_ART: f32 = 48.0;
    pub const DOCK_ART_RADIUS: f32 = 6.0;
    pub const DOCK_TEXT_W: f32 = 200.0;
    pub const DOCK_PROGRESS_MAX: f32 = 440.0;
    pub const DOCK_VOLUME_W: f32 = 80.0;
    /// Now playing in a window: below `NARROW_W` the queue folds into a toggle; from `WIDE`
    /// the art is `ART_WIDE`; the art leaves `STAGE_ROOM` of the stage card's height for the
    /// words and controls, and is never under `ART_MIN`.
    pub const NARROW_W: f32 = 1100.0;
    pub const WIDE: (f32, f32) = (1800.0, 1000.0);
    pub const STAGE_ROOM: f32 = 300.0;
    pub const ART_MIN: f32 = 120.0;
    /// The queue toggle's inset in a card's top end corner, and the room kept beside it for
    /// the card's own `⋯` (narrow window, queue shown).
    pub const TOGGLE_INSET: f32 = 10.0;
    pub const TOGGLE_ROOM: f32 = 52.0;
    /// The error card on the stage.
    pub const ERROR_CARD_W: f32 = 420.0;
    /// Now playing's waveform (canvas NowPlaying.dc.html: an SVG 420 × 40, 84 round-capped
    /// 3 px bars every 5 px from x = 1.5, 6 to 28 px tall round the middle), and the room to the
    /// times under it.
    pub const WAVE_W: f32 = 420.0;
    pub const WAVE_H: f32 = 40.0;
    pub const WAVE_BARS: usize = 84;
    pub const WAVE_PITCH: f32 = 5.0;
    pub const WAVE_FIRST: f32 = 1.5;
    pub const WAVE_BAR_W: f32 = 3.0;
    pub const WAVE_BAR_MIN: f32 = 6.0;
    pub const WAVE_BAR_MAX: f32 = 28.0;
    pub const WAVE_TIME_GAP: f32 = 6.0;
}

#[cfg(test)]
mod tests {
    use super::fixed::*;

    /// U05B-8: the trim player's colours are never copies of a preview colour (reuse the one).
    #[test]
    fn the_trim_colours_copy_no_preview_white() {
        let whites = [
            PREVIEW_WHITE_12,
            PREVIEW_WHITE_14,
            PREVIEW_WHITE_20,
            PREVIEW_WHITE_22,
            PREVIEW_WHITE_28,
            PREVIEW_WHITE_38,
            PREVIEW_WHITE_42,
            PREVIEW_WHITE_78,
            PREVIEW_WHITE_82,
            PREVIEW_WHITE_86,
        ];
        let trim = [TRIM_LINE, TRIM_RING, TRIM_BORDER, TRIM_WAVE_BG];
        for t in trim {
            assert!(!whites.contains(&t), "{t:?} is a preview white");
        }
    }
}
