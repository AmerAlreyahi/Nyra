// SPDX-License-Identifier: GPL-3.0-or-later
//! Translates OS media-key events into existing player/video messages (`AC-MK-1`, `AC-MK-3`).

use iced::keyboard::key::Named;
use lucidra_kit::float_player::Press as FloatPress;
use lucidra_platform::os_media::Event;

use crate::app::Message;
use crate::current::{self, Item};
use crate::player::{self, Player};
use crate::video::{self, Video};

/// Maps an OS media-key / now-playing panel [`Event`] onto the existing app [`Message`] for the
/// current media (`Song` or `Video`). Returns `None` when there is no current media or when a
/// `Play`/`Pause` event is already satisfied.
pub fn to_app_message(
    ev: Event,
    item: Option<Item>,
    player: &Player,
    video: &Video,
) -> Option<Message> {
    let item = item?;
    match ev {
        Event::Toggle => Some(Message::Current(current::Msg::Press(FloatPress::PlayPause))),
        Event::Play => match item {
            Item::Song if !player.playing() => {
                Some(Message::Current(current::Msg::Press(FloatPress::PlayPause)))
            }
            Item::Video if !video.playing() => Some(Message::Video(video::Msg::PlayPause)),
            _ => None,
        },
        Event::Pause => match item {
            Item::Song if player.playing() => {
                Some(Message::Current(current::Msg::Press(FloatPress::PlayPause)))
            }
            Item::Video if video.playing() => Some(Message::Video(video::Msg::PlayPause)),
            _ => None,
        },
        Event::Next => Some(Message::Current(current::Msg::Press(FloatPress::Next))),
        Event::Previous => Some(Message::Current(current::Msg::Press(FloatPress::Previous))),
        Event::Stop => Some(Message::Current(current::Msg::Press(FloatPress::Stop))),
        Event::SeekTo(secs) => {
            if !secs.is_finite() {
                return None;
            }
            let target = secs.max(0.0) as f32;
            match item {
                Item::Song => Some(Message::Player(player::Msg::Seek(target))),
                Item::Video => Some(Message::Video(video::Msg::SeekDone(target))),
            }
        }
        Event::SeekBy(delta) => {
            if !delta.is_finite() {
                return None;
            }
            match item {
                Item::Song => {
                    let target = (player.position + delta).max(0.0) as f32;
                    Some(Message::Player(player::Msg::Seek(target)))
                }
                Item::Video => {
                    let target = (video.position + delta).max(0.0) as f32;
                    Some(Message::Video(video::Msg::SeekDone(target)))
                }
            }
        }
    }
}

/// The keyboard's hardware media keys as iced reports them. With Lucidra focused, Windows hands
/// them to the window as `VK_MEDIA_*` key presses, which winit turns into key events and never
/// forwards to the shell, so the SMTC panel (the other source of [`Event`]) never sees them.
/// They join the same [`Event`] path here, so [`to_app_message`] stays the one mapping to the
/// player for every route (song stage, mini player, Viewer, video Player).
pub fn media_key(key: Named) -> Option<Event> {
    match key {
        Named::MediaPlayPause => Some(Event::Toggle),
        Named::MediaPlay => Some(Event::Play),
        Named::MediaPause => Some(Event::Pause),
        Named::MediaTrackNext => Some(Event::Next),
        Named::MediaTrackPrevious => Some(Event::Previous),
        Named::MediaStop => Some(Event::Stop),
        _ => None,
    }
}
