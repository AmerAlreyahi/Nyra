// SPDX-License-Identifier: GPL-3.0-or-later
//! Slideshow stage crossfade and floating control bar (`docs/specs/slideshow.md`, AC-SS-2, AC-SS-4).
//!
//! Reuses `floating_toolbar`, `chrome::menu`, `option_list::floating_item`, and `Crossfade`
//! directly — no new widgets, colours, or hardcoded sizes.

use iced::widget::{Space, column, container, mouse_area, opaque};
use iced::{Element, Fill, Length, Padding};
use lucidra_core::settings::SLIDESHOW_INTERVALS;
use lucidra_kit::chrome;
use lucidra_kit::floating_toolbar::{self as bar, Action};
use lucidra_kit::icon::Icon;
use lucidra_kit::media::{self, Stage};
use lucidra_kit::option_list;
use lucidra_kit::tokens::widget_e;

use super::{MENU_W, Photo, vm};
use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::viewer::{Msg, region, slideshow::Msg as SsMsg};

fn ss(m: SsMsg) -> Message {
    vm(Msg::Slideshow(m))
}

/// Shared interval label used by both the floating control bar and Settings › Viewer.
pub fn interval_label(secs: u8, s: &'static Strings) -> &'static str {
    match secs {
        2 => s.secs_2,
        3 => s.secs_3,
        10 => s.secs_10,
        20 => s.secs_20,
        _ => s.secs_5,
    }
}

/// Crossfading photo stage while the slideshow is running (AC-SS-4: no dip to black).
pub(super) fn photo_layer<'a>(
    state: &'a State,
    stage_kind: Stage,
    controls_on: bool,
) -> Element<'a, Message> {
    let vw = &state.viewer;
    let current_path = vw.current().cloned();
    let backdrop = vw.slot().and_then(|s| s.backdrop()).cloned();
    let hide_pointer = !controls_on && !vw.over.any();
    let scale = vw.scale;
    let stage = media::stage_colour(stage_kind);

    vw.slideshow.crossfade.view(state.now, move |frame| {
        let Some(frame) = frame else {
            return Photo::empty().into();
        };
        let is_current = current_path.as_ref() == Some(&frame.path);
        Photo {
            handle: Some(frame.ghost.handle.clone()),
            image: frame.ghost.image,
            view: frame.ghost.view,
            turns: frame.ghost.turns,
            spin: 0.0,
            scale,
            sharp: false,
            hide_pointer,
            backdrop: is_current.then(|| backdrop.clone()).flatten(),
            stage,
            dx: 0.0,
            opacity: 1.0,
            live: true,
        }
        .into()
    })
}

/// Floating slideshow control bar: pause/play, previous, next, interval, shuffle, stop (AC-SS-2).
pub(super) fn control_layer<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let vw = &state.viewer;
    let settings = &state.settings.viewer;
    let several = vw.files.len() > 1;
    let (back_key, next_key) = match state.rtl() {
        false => ("←", "→"),
        true => ("→", "←"),
    };
    let (play_icon, play_label) = match vw.slideshow.paused {
        true => (Icon::Play, s.w_play),
        false => (Icon::Pause, s.w_pause),
    };

    let bar_el = bar::toolbar(vec![
        bar::segment(vec![
            bar::action(Action::new(
                play_icon,
                play_label,
                "Space",
                Some(ss(SsMsg::PauseToggle)),
            )),
            bar::action(Action::new(
                Icon::ChevronLeft.directed(),
                s.v_previous,
                back_key,
                several.then(|| ss(SsMsg::Previous)),
            )),
            bar::action(Action::new(
                Icon::ChevronRight.directed(),
                s.v_next,
                next_key,
                several.then(|| ss(SsMsg::Next)),
            )),
        ]),
        bar::segment(vec![
            bar::readout(
                interval_label(settings.slideshow_interval, s).to_string(),
                s.ss_interval,
                Some(ss(SsMsg::IntervalMenu)),
            ),
            bar::action(
                Action::new(
                    Icon::Shuffle,
                    s.w_shuffle,
                    "",
                    Some(ss(SsMsg::ToggleShuffle)),
                )
                .on(settings.slideshow_shuffle),
            ),
        ]),
        bar::segment(vec![bar::action(Action::new(
            Icon::Stop,
            s.fp_stop,
            "Esc",
            Some(ss(SsMsg::Stop)),
        ))]),
    ]);

    let menu: Element<'a, Message> = match vw.slideshow.interval_menu {
        true => container(interval_menu(settings.slideshow_interval, s))
            .center_x(Fill)
            .padding(Padding::ZERO.bottom(widget_e::WIDGET_GAP))
            .into(),
        false => Space::new().into(),
    };
    let body: Element<'a, Message> = column![menu, bar_el].width(Length::Shrink).into();
    bar::bottom(
        mouse_area(opaque(body))
            .on_enter(vm(Msg::Over(region::TOOLBAR, true)))
            .on_exit(vm(Msg::Over(region::TOOLBAR, false))),
    )
}

fn interval_menu<'a>(current: u8, s: &'static Strings) -> Element<'a, Message> {
    let items = SLIDESHOW_INTERVALS
        .into_iter()
        .map(|secs| {
            let on = secs == current;
            option_list::floating_item(
                interval_label(secs, s),
                on,
                None,
                false,
                on,
                ss(SsMsg::SetInterval(secs)),
            )
        })
        .collect();
    chrome::menu(MENU_W, items)
}
