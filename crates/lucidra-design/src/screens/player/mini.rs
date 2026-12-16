// SPDX-License-Identifier: GPL-3.0-or-later
//! The mini player (`mini_player.md`): picture in picture (hover chrome, at rest, paused) and the
//! audio mini player, each at its own size in the bottom end corner of a desktop (a wallpaper
//! and another app's window), 16 px in from the work area's edges.
use iced::widget::{Space, column, container, stack};
use iced::{Element, Fill, Padding, Size};
use lucidra_kit::floating_card;
use lucidra_kit::mini_player::{self, Audio, Video, Words};
use lucidra_kit::scrubber::Scrubber;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{player as p, radius};
use lucidra_kit::{dir, media};

use super::chrome::{FILM, rounded};
use crate::mock::{self, A1, A2, Scene, V1, V2};

/// The desktop the mini windows float over.
pub const DESKTOP_VIDEO: Size = Size::new(640.0, 400.0);
pub const DESKTOP_AUDIO: Size = Size::new(560.0, 240.0);

fn words() -> Words {
    match dir::rtl() {
        false => Words::EN,
        true => Words {
            back: "العودة إلى المشغّل",
            close: "إغلاق",
            previous: "السابق",
            play: "تشغيل",
            pause: "إيقاف مؤقت",
            next: "التالي",
        },
    }
}

/// Another app's window on the desktop (its lines only), in the theme.
fn other_window() -> Element<'static, ()> {
    let line = |w: f32| -> Element<'static, ()> {
        container(Space::new().width(w).height(8))
            .style(|_| {
                container::Style::default()
                    .background(c().track)
                    .border(iced::Border::default().rounded(4))
            })
            .into()
    };
    let body = column![
        line(180.0),
        line(260.0),
        line(220.0),
        Space::new().height(10),
        line(240.0),
        line(200.0),
    ]
    .spacing(10);
    floating_card::floating_card(container(body).padding(24).align_x(dir::start()))
        .width(340)
        .height(220)
        .into()
}

/// The desktop: wallpaper, another window at the top start, `mini` (`size`) in the bottom end
/// corner, 16 px in.
fn desktop(window: Size, size: Size, mini: Element<'static, ()>) -> Element<'static, ()> {
    let wall = media::cover(mock::photo(Scene::Dunes, 2, window));
    let inset = 16.0;
    stack![
        wall,
        container(other_window())
            .width(Fill)
            .height(Fill)
            .align_x(dir::start())
            .padding(dir::pad(Padding {
                left: 24.0,
                top: 24.0,
                ..Padding::ZERO
            })),
        container(container(mini).width(size.width).height(size.height))
            .width(Fill)
            .height(Fill)
            .align_x(dir::end())
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(inset),
    ]
    .into()
}

fn pip(chrome: bool, playing: bool) -> Element<'static, ()> {
    let (vw, vh) = p::MINI_VIDEO;
    let size = Size::new(vw, vh);
    let (scene, seed) = V1;
    let frame = rounded(scene, seed, Size::new(vh * FILM, vh), radius::WINDOW);
    let progress = Scrubber::new(V2.duration as f32, V2.position as f32)
        .buffered(V2.buffered as f32)
        .chapters(V2.chapters.iter().map(|c| c.0 as f32))
        .on_seek(|_| ());
    let mini = mini_player::video(
        Video {
            frame,
            chrome,
            playing,
            held: false,
            progress,
            siblings: (true, true),
            words: words(),
        },
        |_| (),
    );
    desktop(DESKTOP_VIDEO, size, mini)
}

/// Hovered: scrims, back and close, transport, the thin scrubber.
pub fn video() -> Element<'static, ()> {
    pip(true, true)
}

/// At rest, playing: the video alone.
pub fn video_rest() -> Element<'static, ()> {
    pip(false, true)
}

/// Paused, pointer away: the play button stays.
pub fn video_paused() -> Element<'static, ()> {
    pip(false, false)
}

/// The audio mini player (360 × 88).
pub fn audio() -> Element<'static, ()> {
    let (aw, ah) = p::MINI_AUDIO;
    let (scene, seed) = A1;
    let track = A2[2];
    let art = rounded(
        scene,
        seed,
        Size::new(p::MINI_ART, p::MINI_ART),
        radius::CONTROL,
    );
    // tags are the files' own: never translated
    let byline = "Nadia Haddad · Coastlines";
    let mini = mini_player::audio(
        Audio {
            art: Some(art),
            title: track.0,
            byline,
            position: 72.0,
            duration: track.3 as f32,
            playing: true,
            siblings: (true, true),
            held: false,
            words: words(),
            on_seek: None,
        },
        |_| (),
    );
    desktop(DESKTOP_AUDIO, Size::new(aw, ah), mini)
}
