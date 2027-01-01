// SPDX-License-Identifier: GPL-3.0-or-later
//! Raw events for the Player and the engine's event channel, the subtitle dialog.

use super::*;

/// The Player's keys and the pointer, while it is shown (a plain `fn`: `listen_with` keys its
/// subscription by it). Keys a widget took are not the Player's; ←/→ with Alt are the shell's.
pub fn on_event(event: iced::Event, status: iced::event::Status, _: window::Id) -> Option<Msg> {
    use iced::keyboard::{self, Key as K, key::Named};
    let free = status == iced::event::Status::Ignored;
    match event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modifiers,
            physical_key,
            ..
        }) if free => {
            let plain = modifiers.is_empty();
            let shift = modifiers == keyboard::Modifiers::SHIFT;
            let k = match key.as_ref() {
                // Alt: zoom and pan the picture, as mpv's (AC-VZ-2); the keys by what they say or
                // by where they are (Option changes the characters on a Mac)
                K::Named(Named::Enter) if modifiers == keyboard::Modifiers::ALT => Key::Fullscreen,
                _ if modifiers == keyboard::Modifiers::ALT => {
                    Key::Zoom(alt_zoom(&key, physical_key)?)
                }
                K::Named(Named::Space) if plain => Key::PlayPause,
                K::Named(Named::ArrowLeft | Named::ArrowRight) if plain || shift => Key::Seek {
                    forward: matches!(key.as_ref(), K::Named(Named::ArrowRight)),
                    fine: shift,
                },
                K::Named(Named::ArrowLeft | Named::ArrowRight)
                    if modifiers == keyboard::Modifiers::COMMAND =>
                {
                    Key::Chapter {
                        forward: matches!(key.as_ref(), K::Named(Named::ArrowRight)),
                    }
                }
                K::Named(Named::ArrowUp) if plain => Key::VolumeUp,
                K::Named(Named::ArrowDown) if plain => Key::VolumeDown,
                K::Named(Named::F11) if plain => Key::Fullscreen,
                K::Named(Named::Home) if plain => Key::Start,
                K::Named(Named::End) if plain => Key::End,
                K::Named(Named::Enter) if plain => Key::Enter,
                K::Named(Named::Delete) if plain => Key::Trash,
                K::Named(Named::Backspace)
                    if cfg!(target_os = "macos") && modifiers == keyboard::Modifiers::COMMAND =>
                {
                    Key::Trash
                }
                _ if modifiers == keyboard::Modifiers::COMMAND
                    && crate::keys::latin(&key, physical_key) == Some('t') =>
                {
                    Key::GoTo
                }
                _ if modifiers == keyboard::Modifiers::COMMAND
                    && crate::keys::latin(&key, physical_key) == Some('r') =>
                {
                    Key::Record
                }
                _ if !modifiers.command() && !modifiers.control() && !modifiers.alt() => {
                    match (crate::keys::latin(&key, physical_key)?, modifiers.shift()) {
                        ('k', _) => Key::PlayPause,
                        ('j', _) => Key::Jump { forward: false },
                        ('l', false) => Key::Jump { forward: true },
                        ('l', true) => Key::LoopFile,
                        ('b', false) => Key::AbLoop,
                        ('b', true) => Key::Bookmark,
                        ('s', true) => Key::SavePicture,
                        (',', false) => Key::Frame { forward: false },
                        ('.', false) => Key::Frame { forward: true },
                        // `<` and `>` (Shift with them on most keyboards), as YouTube
                        (',' | '<', _) => Key::Slower,
                        ('.' | '>', _) => Key::Faster,
                        ('[', _) => Key::Slower,
                        (']', _) => Key::Faster,
                        ('\\', _) => Key::NormalSpeed,
                        ('n', _) => Key::Step { forward: true },
                        ('p', _) => Key::Step { forward: false },
                        ('m', _) => Key::Mute,
                        ('c', _) => Key::Captions,
                        ('v', _) => Key::NextSubtitle,
                        ('a', _) => Key::AudioMenu,
                        ('f', _) => Key::Fullscreen,
                        ('h', _) => Key::Hide,
                        ('i', false) => Key::Mini,
                        ('x', false) => Key::Cut,
                        ('o', false) => Key::CutEnd,
                        ('g', false) => Key::DiscMenu,
                        ('t', false) => Key::OnTop,
                        ('r', shift) => Key::Turn { clockwise: !shift },
                        (n @ '0'..='9', false) => Key::Tenth(n as u8 - b'0'),
                        _ => return None,
                    }
                }
                _ => return None,
            };
            Some(Msg::Key(k))
        }
        iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Msg::Modifiers(m)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
            Some(Msg::StageRelease)
        }
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Msg::Moved(position))
        }
        // (the scrubber, the volume slider and a long menu take their own wheel)
        iced::Event::Mouse(iced::mouse::Event::WheelScrolled { delta }) if free => {
            Some(Msg::Wheel(delta))
        }
        _ => None,
    }
}

/// Alt+= / Alt+− / Alt+0 and Alt+arrows (docs/specs/video-zoom.md AC-VZ-2).
fn alt_zoom(key: &iced::keyboard::Key, physical: iced::keyboard::key::Physical) -> Option<ZoomKey> {
    use iced::keyboard::Key as K;
    use iced::keyboard::key::{Code, Named, Physical};
    let by_code = match physical {
        Physical::Code(Code::Equal | Code::NumpadAdd) => Some(ZoomKey::In),
        Physical::Code(Code::Minus | Code::NumpadSubtract) => Some(ZoomKey::Out),
        Physical::Code(Code::Digit0 | Code::Numpad0) => Some(ZoomKey::Reset),
        _ => None,
    };
    match crate::keys::latin(key, physical) {
        Some('=' | '+') => return Some(ZoomKey::In),
        Some('-' | '_') => return Some(ZoomKey::Out),
        Some('0') => return Some(ZoomKey::Reset),
        _ => {}
    }
    match key.as_ref() {
        // (the picture follows the key: Alt+← shows more of the picture's left, as mpv's)
        K::Named(Named::ArrowLeft) => Some(ZoomKey::Pan(1, 0)),
        K::Named(Named::ArrowRight) => Some(ZoomKey::Pan(-1, 0)),
        K::Named(Named::ArrowUp) => Some(ZoomKey::Pan(0, 1)),
        K::Named(Named::ArrowDown) => Some(ZoomKey::Pan(0, -1)),
        _ => by_code,
    }
}

/// The system's open dialog for a subtitle file (Load file…).
pub(super) fn pick_subtitle() -> Task<Msg> {
    let s = crate::i18n::s();
    let dialog = rfd::AsyncFileDialog::new()
        .set_title(s.p_load_subtitle)
        .add_filter(
            s.p_subtitle_files,
            lucidra_player::video::SUBTITLE_EXTENSIONS,
        );
    Task::perform(
        async move { dialog.pick_file().await.map(|h| h.path().to_path_buf()) },
        Msg::SubtitlePicked,
    )
}

/// The system's open dialog for a sound file to play with the film (Load a sound file…).
pub(super) fn pick_sound() -> Task<Msg> {
    let s = crate::i18n::s();
    let dialog = rfd::AsyncFileDialog::new()
        .set_title(s.p_load_sound)
        .add_filter(s.p_sound_files, lucidra_player::tags::EXTENSIONS);
    Task::perform(
        async move { dialog.pick_file().await.map(|h| h.path().to_path_buf()) },
        Msg::SoundPicked,
    )
}

pub(super) fn events(generation: &u64) -> impl Stream<Item = VideoEvent> + use<> {
    EVENTS.stream(*generation)
}
