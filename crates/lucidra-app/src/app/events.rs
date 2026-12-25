// SPDX-License-Identifier: GPL-3.0-or-later
//! Raw events the window listens to (keys, drops, drags) and the pure functions that read them.

use super::*;

/// The OS-specific window settings (ADR 0009).
pub(super) fn platform_window() -> window::settings::PlatformSpecific {
    #[cfg(target_os = "windows")]
    return window::settings::PlatformSpecific {
        // Windows 11 rounds an undecorated window's corners and keeps its shadow (10 ignores it)
        corner_preference: window::settings::platform::CornerPreference::Round,
        undecorated_shadow: true,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    return window::settings::PlatformSpecific {
        // the traffic lights float over Lucidra's own bar
        title_hidden: true,
        titlebar_transparent: true,
        fullsize_content_view: true,
    };
    #[cfg(target_os = "linux")]
    return window::settings::PlatformSpecific {
        // Wayland's app id / X11's class: the desktop file's name, so the dock shows its icon
        application_id: "nyra".into(),
        ..Default::default()
    };
    #[allow(unreachable_code)]
    window::settings::PlatformSpecific::default()
}

/// The Settings page's scroll area back at its top (another page).
pub(crate) fn settings_to_top() -> Task<Message> {
    iced::widget::operation::snap_to(
        SETTINGS_PAGE_ID,
        iced::widget::operation::RelativeOffset::START,
    )
}

pub(super) fn only_alt(m: keyboard::Modifiers) -> bool {
    m == keyboard::Modifiers::ALT
}

pub(super) fn only_command(m: keyboard::Modifiers) -> bool {
    m == keyboard::Modifiers::COMMAND
}

/// The song stage's mouse buttons (a scrub or slider drag keeps its chrome up, AC-UXF-1).
pub fn song_event(event: Event, _: event::Status, _: window::Id) -> Option<Message> {
    match event {
        Event::Mouse(mouse::Event::ButtonPressed(_)) => {
            Some(Message::Current(current::Msg::Held(true)))
        }
        Event::Mouse(mouse::Event::ButtonReleased(_) | mouse::Event::CursorLeft) => {
            Some(Message::Current(current::Msg::Held(false)))
        }
        _ => None,
    }
}

/// While the floating player is dragged: the button's release (anywhere: iced reports it to the
/// window even outside the content card) or the pointer leaving the window drops it.
pub fn drag_event(event: Event, _: event::Status, _: window::Id) -> Option<Message> {
    match event {
        Event::Mouse(
            mouse::Event::ButtonReleased(mouse::Button::Left) | mouse::Event::CursorLeft,
        ) => Some(Message::Current(current::Msg::Dropped)),
        _ => None,
    }
}

/// The shell's keys and window events (a plain `fn`: `listen_with` keys its subscription by it).
pub(super) fn on_event(event: Event, status: event::Status, id: window::Id) -> Option<Message> {
    let free = status == event::Status::Ignored;
    match event {
        Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::Held(m)),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modified_key,
            modifiers,
            physical_key,
            ..
        }) => match key.as_ref() {
            // the hardware media keys: whatever has the focus, whichever route is shown
            Key::Named(n) if os_media::media_key(n).is_some() => {
                os_media::media_key(n).map(|ev| Message::OsMedia(os_media::Msg::Event(ev)))
            }
            Key::Named(Named::ArrowLeft) if modifiers.alt() => Some(Message::ArrowKey(true)),
            Key::Named(Named::ArrowRight) if modifiers.alt() => Some(Message::ArrowKey(false)),
            Key::Named(Named::ArrowUp) if free && only_alt(modifiers) => {
                Some(Message::PlayerKey(PlayerKey::MoveUp))
            }
            Key::Named(Named::ArrowDown) if free && only_alt(modifiers) => {
                Some(Message::PlayerKey(PlayerKey::MoveDown))
            }
            // the player (spec §10.3; never mirrored: ← always seeks back)
            Key::Named(Named::Space) if free && modifiers.is_empty() => {
                Some(Message::PlayerKey(PlayerKey::PlayPause))
            }
            Key::Named(Named::ArrowLeft) if free && modifiers.is_empty() => {
                Some(Message::PlayerKey(PlayerKey::SeekBack))
            }
            Key::Named(Named::ArrowRight) if free && modifiers.is_empty() => {
                Some(Message::PlayerKey(PlayerKey::SeekForward))
            }
            Key::Named(Named::ArrowLeft) if free && only_command(modifiers) => {
                Some(Message::PlayerKey(PlayerKey::Previous))
            }
            Key::Named(Named::ArrowRight) if free && only_command(modifiers) => {
                Some(Message::PlayerKey(PlayerKey::Next))
            }
            Key::Named(Named::Delete) if free && modifiers.is_empty() => {
                Some(Message::PlayerKey(PlayerKey::Remove))
            }
            Key::Named(Named::Enter) if free && modifiers.is_empty() => {
                Some(Message::PlayerKey(PlayerKey::Enter))
            }
            Key::Named(Named::Enter) if free && modifiers == keyboard::Modifiers::SHIFT => {
                Some(Message::PlayerKey(PlayerKey::PlayNext))
            }
            _ if free && lucidra_kit::context_menu::is_menu_key(&key, modifiers) => {
                Some(Message::Ctx(context::Msg::KeyOpen))
            }
            Key::Named(Named::Escape) => Some(match free {
                true => Message::Escape,
                false => Message::EscapeCaptured,
            }),
            Key::Named(Named::ArrowUp) if free && modifiers.is_empty() => {
                Some(Message::SearchMove(-1))
            }
            Key::Named(Named::ArrowDown) if free && modifiers.is_empty() => {
                Some(Message::SearchMove(1))
            }
            _ if modifiers.command() && !modifiers.alt() => {
                let c = crate::keys::latin(&key, physical_key)?.to_string();
                let c = c.as_str();
                if let Some(step) = crate::zoom::keys::step_of(c, modifiers) {
                    return Some(Message::Zoom(crate::zoom::Msg::Key(step)));
                }
                if let Some(v) = lucidra_core::music_view::MusicView::of_key(c) {
                    return Some(Message::MusicView(v));
                }
                match c {
                    "b" => Some(Message::ToggleSidebar),
                    "," => Some(Message::OpenSettings),
                    "k" | "f" => Some(Message::FocusSearch),
                    "o" if modifiers.shift() => Some(Message::Player(player::Msg::OpenFolder)),
                    "p" if modifiers.shift() && free => {
                        Some(Message::Current(current::Msg::Toggle))
                    }
                    "o" => Some(Message::Open),
                    // (VLC's "Open network stream")
                    "n" if !modifiers.shift() => Some(Message::Link(super::links::LinkMsg::Ask)),
                    // (a text field's own Ctrl+C copies its text: only when none has the focus)
                    "c" if free && !modifiers.shift() => Some(Message::CopyKey),
                    // (the open song's heart; the Viewer has its own Ctrl+D)
                    "d" if free && !modifiers.shift() => Some(Message::Player(player::Msg::Press(
                        lucidra_kit::now_playing::Press::Favourite,
                    ))),
                    // Select all and Undo (a field's own Ctrl+A / Ctrl+Z keep the key: `free`)
                    "a" if free && !modifiers.shift() => {
                        Some(Message::Select(crate::select::Msg::AllKey))
                    }
                    "z" if free && !modifiers.shift() => {
                        Some(Message::Undo(crate::undo::Msg::Last))
                    }
                    _ => None,
                }
            }
            _ if free && !modifiers.command() => {
                if crate::keys::is_question(&key, &modified_key) {
                    return Some(Message::ToggleShortcuts);
                }
                let c = crate::keys::latin(&key, physical_key)?;
                let k = match (c, modifiers.alt(), modifiers.shift()) {
                    ('k', false, false) => PlayerKey::PlayPause,
                    ('j', false, false) => PlayerKey::SeekBack,
                    ('l', false, false) => PlayerKey::SeekForward,
                    // (with Shift as YouTube has them, without as VLC: owner 2026-12-23)
                    ('n', false, _) => PlayerKey::Next,
                    ('p', false, _) => PlayerKey::Previous,
                    ('m', false, false) => PlayerKey::Mute,
                    ('q', false, false) => PlayerKey::FocusQueue,
                    ('s', true, false) => PlayerKey::Shuffle,
                    ('r', true, false) => PlayerKey::Repeat,
                    _ => return None,
                };
                Some(Message::PlayerKey(k))
            }
            _ => None,
        },
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => {
            Some(Message::MouseNav(true))
        }
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Forward)) => {
            Some(Message::MouseNav(false))
        }
        // (the pointer left the window from the film card's ✕ corner: no "leave" comes from there)
        Event::Mouse(mouse::Event::CursorLeft) => Some(Message::Current(current::Msg::Press(
            lucidra_kit::float_player::Press::CloseZone(false),
        ))),
        Event::Window(window::Event::Opened { .. }) => Some(Message::Opened(id)),
        Event::Window(window::Event::Moved(p)) => Some(Message::WindowMoved(p)),
        Event::Window(window::Event::Resized(size)) => Some(Message::WindowResized(id, size)),
        Event::Window(window::Event::CloseRequested) => Some(Message::CloseRequested(id)),
        Event::Window(window::Event::Rescaled(f)) => Some(Message::Rescaled(f)),
        Event::Window(window::Event::Focused) => Some(Message::Focus(true)),
        Event::Window(window::Event::Unfocused) => Some(Message::Focus(false)),
        Event::Window(window::Event::FileDropped(path)) => Some(Message::Dropped(path)),
        Event::Window(window::Event::FileHovered(path)) => Some(Message::DropOver(Some(
            lucidra_platform::dropped::Held::Files(path, 1),
        ))),
        Event::Window(window::Event::FilesHoveredLeft) => Some(Message::DropOver(None)),
        _ => None,
    }
}
