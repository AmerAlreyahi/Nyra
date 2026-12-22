// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! Sizes and text roles of the Settings dialog (ADR 0007).

use super::*;

/// The frame at its largest (it shrinks with the window), its corners and padding, the gap
/// between its cards, and the room kept round it.
pub(super) const FRAME: (f32, f32) = (1044.0, 780.0);
pub(super) const FRAME_RADIUS: f32 = 24.0;
pub(super) const FRAME_PAD: f32 = 12.0;
pub(super) const GAP: f32 = 12.0;
/// Half the close button (the frame is inset by it so the button's centre is on its corner).
pub(super) const CLOSE_HALF: f32 = 16.0;
pub(super) const MARGIN: f32 = 24.0;
/// The cards: the page list's width, their corners and the list card's padding.
pub(super) const NAV_W: f32 = 240.0;
pub(super) const CARD_RADIUS: f32 = 18.0;
pub(super) const NAV_PAD: f32 = 8.0;
/// The search field's height, the title's.
pub(super) const FIELD_H: f32 = 36.0;
pub(super) const TITLE_H: f32 = 44.0;
/// A result row: its icon tile, its padding across, the gap after the tile, and the most lines
/// its title takes (then "…").
pub(super) const TILE: f32 = 32.0;
pub(super) const HIT_PAD_X: f32 = 10.0;
pub(super) const HIT_GAP: f32 = 10.0;
pub(super) const HIT_LINES: usize = 2;
/// The room a result's title wraps in: the card's inside less the row's padding and tile.
pub(super) const HIT_TEXT_W: f32 = NAV_W - 2.0 * NAV_PAD - 2.0 * HIT_PAD_X - TILE - HIT_GAP;
/// The page's side padding and a section's room above and below (a section's own 8 px
/// highlight padding inside it).
pub(super) const PAGE_X: f32 = 36.0;
pub(super) const MARK_PAD: f32 = 8.0;
pub(super) const SECTION_Y: f32 = 32.0;
/// A section's raised box: its padding (+ the mark's 8 = 20 to the text), corners, the gap
/// between boxes and the room between the page's head and the first box.
pub(super) const BOX_PAD: f32 = 12.0;
pub(super) const BOX_RADIUS: f32 = 16.0;
pub(super) const BOX_GAP: f32 = 16.0;
pub(super) const BOX_TOP: f32 = 24.0;
/// The theme cards' columns and preview heights, the gap between cards.
pub(super) const MODE_COLUMNS: usize = 4;
/// A preview card's label with a quiet line: the name's line and room for two lines under it.
pub(super) const PREVIEW_LABEL_H_WITH_LINE: f32 = 24.0 + 2.0 + 2.0 * 16.0 + 2.0 + 4.0;
pub(super) const THEME_COLUMNS: usize = 5;
pub(super) const MODE_PREVIEW_H: f32 = 104.0;
pub(super) const THEME_PREVIEW_H: f32 = 68.0;
pub(super) const CARD_GAP: f32 = 16.0;

pub(super) const fn role(size: f32, weight: Weight) -> Role {
    Role {
        size,
        weight,
        mono: false,
    }
}

/// The design's type (`.an`, `.pg h1`, `.lead`, `.sec h2`, `.sd`, `.op`, `.lr`, the results).
pub(super) const DIALOG_TITLE: Role = role(16.0, Weight::Semibold);
pub(super) const NAV: Role = role(14.0, Weight::Normal);
pub(super) const NAV_ON: Role = role(14.0, Weight::Semibold);
pub(super) const GROUP: Role = role(11.0, Weight::Medium);
/// Polish 2026-12-07 (proposal §3.3): the Settings page head 24 / 600 over a 14 px line.
pub(super) const PAGE_TITLE: Role = role(24.0, Weight::Semibold);
pub(super) const LEAD: Role = role(14.0, Weight::Normal);
pub(super) const H2: Role = role(15.0, Weight::Semibold);
pub(super) const DESC: Role = role(13.0, Weight::Normal);
pub(super) const OPTION: Role = role(13.0, Weight::Medium);
pub(super) const CHOICE: Role = role(14.0, Weight::Medium);
pub(super) const FIELD: Role = role(14.0, Weight::Normal);
pub(super) const SMALL: Role = role(12.0, Weight::Normal);
