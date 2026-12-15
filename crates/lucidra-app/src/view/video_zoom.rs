// SPDX-License-Identifier: GPL-3.0-or-later
//! The Player's zoom pill and the Video size words (docs/specs/video-zoom.md AC-VZ-3, AC-VZ-6).
use iced::widget::container;
use iced::{Element, Fill, Padding};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{chrome, text};
use lucidra_player::VideoSize;

use super::video::TOP_ROOM;
use crate::app::Message;
use crate::i18n::{self, Strings};
use crate::video::Video;

/// "Zoom 150 % · Z to exit", top centre under the top bar, on the chrome's glass.
pub(super) fn zoom_pill<'a>(v: &Video, s: &'static Strings) -> Element<'a, Message> {
    let words = i18n::fmt(s.p_zoom_pill, &[&v.zoom.percent()]);
    container(chrome::text_bar(
        text::own(Role::ROW_TITLE, words).color(c().text),
    ))
    .width(Fill)
    .height(Fill)
    .center_x(Fill)
    .align_top(Fill)
    .padding(Padding::ZERO.top(TOP_ROOM))
    .into()
}

/// A size preset's words (the Video size menus).
pub(crate) fn size_label(size: VideoSize, s: &'static Strings) -> &'static str {
    match size {
        VideoSize::Fit => s.p_vs_fit,
        VideoSize::Fill => s.p_vs_fill,
        VideoSize::Stretch => s.p_vs_stretch,
        VideoSize::Actual => s.p_vs_actual,
    }
}
