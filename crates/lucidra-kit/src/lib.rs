// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/mod.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The one UI kit: tokens, themes, looks and motion, and one implementation
//! of each control (a component joins as its first screen uses it; each has a
//! gallery sheet, `testing::gallery`). Depends only on `iced` (with
//! `iced_selection` and `syntect` for the AI's answers), `std` and itself
//! (`arch_tests::kit_depends_only_on_tokens`); components read no
//! config and no clock (animation progress comes in as an `f32`).

pub mod height_of;
pub mod loading_ring;
pub mod looks;
pub mod motion;
pub mod themes;
pub mod tokens;

pub mod anim;
pub mod button;
pub mod card;
pub mod checkbox;
pub mod chip;
pub mod choice_card;
pub mod chrome;
pub mod colour;
pub mod colour_picker;
pub mod compare_view;
pub mod confirm_card;
pub mod context_menu;
pub mod dir;
pub mod divider;
pub mod dotted;
pub mod drag;
mod drag_area;
pub mod dropdown;
pub mod edge_slide;
pub mod empty_state;
pub mod error_card;
pub mod fade;
pub mod field;
pub mod float_player;
pub mod floating_card;
pub mod floating_toolbar;
pub mod focus;
pub mod glass;
pub mod glass_words;
pub mod glow;
pub mod grip;
pub mod header;
pub mod icon;
pub mod icon_button;
pub mod info_panel;
pub mod key_hint;
pub mod keycap;
pub mod logo;
pub mod media;
pub mod mini_player;
pub mod modal;
pub mod nav_card;
pub mod now_playing;
pub mod oled;
pub mod option_bar;
pub mod option_list;
pub mod page_head;
pub mod panel_frame;
pub mod popover;
pub mod press;
pub mod progress;
pub mod scale;
pub mod scroll;
pub mod scrubber;
pub mod search_card;
pub mod section;
pub mod segmented;
pub mod setting_row;
pub mod side_panel;
pub mod sidebar;
pub mod slide_over;
pub mod slide_pages;
pub mod slider;
pub mod spinner;
pub mod surface;
pub mod table;
pub mod text;
pub mod text_area;
pub mod theme_preview;
pub mod toast;
pub mod tooltip;
pub mod upload;
pub mod waveform;
pub mod wrap;
pub mod zoom_input;

#[cfg(feature = "testing")]
pub mod testing;

/// The GPU renderer blends translucent colours in sRGB, as the design, the tiny-skia goldens and
/// OpenCircle do: iced's `web-colors` feature is on (kit `Cargo.toml`; ADR 0001 amendment
/// 2026-12-07). Without it wgpu blends in linear light and every token with alpha draws 2.5-3x
/// too strong on dark surfaces (`docs/design/research/2026-12-07-why-ms-photos-looks-better.md`
/// §2.1). The CPU goldens cannot see this, so the build itself refuses to go on without it.
pub const SRGB_BLENDING: bool = !iced::advanced::graphics::color::GAMMA_CORRECTION;
const _: () = assert!(
    SRGB_BLENDING,
    "iced's `web-colors` feature is off: translucent colours would blend in linear light"
);

#[cfg(test)]
mod levitate_tests;
#[cfg(test)]
mod oled_review_tests;
#[cfg(test)]
mod oled_tests;
#[cfg(test)]
mod zoom_input_tests;

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
