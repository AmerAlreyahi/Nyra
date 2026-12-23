// SPDX-License-Identifier: GPL-3.0-or-later
//! Raw events for the Viewer (keys and the pointer) and the channel its decodes come back on.

use super::*;

/// The Viewer's keys and the pointer while it is shown (a plain `fn`: `listen_with` keys its
/// subscription by it). Keys a widget took (a focused button's Enter / Space) are not the
/// Viewer's; ← / → with a modifier are the shell's.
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
                K::Named(Named::ArrowLeft) if plain => Key::Left,
                K::Named(Named::ArrowRight) if plain => Key::Right,
                K::Named(Named::ArrowUp) if plain => Key::Up,
                K::Named(Named::ArrowDown) if plain => Key::Down,
                K::Named(Named::PageDown) if plain => Key::NextPhoto,
                K::Named(Named::PageUp) if plain => Key::PreviousPhoto,
                K::Named(Named::Enter) if modifiers == keyboard::Modifiers::ALT => Key::Info,
                K::Named(Named::Space) if plain => Key::NextPhoto,
                K::Named(Named::Space) if shift => Key::PreviousPhoto,
                K::Named(Named::F5) if plain => Key::Slideshow,
                K::Named(Named::F11) if plain => Key::Fullscreen,
                K::Named(Named::Home) if plain => Key::Home,
                K::Named(Named::End) if plain => Key::End,
                K::Named(Named::Delete) if plain => Key::Trash,
                K::Named(Named::Backspace)
                    if cfg!(target_os = "macos") && modifiers == keyboard::Modifiers::COMMAND =>
                {
                    Key::Trash
                }
                K::Named(Named::F2) if plain => Key::Rename,
                _ => match (crate::keys::latin(&key, physical_key)?, shift) {
                    ('z', _) if modifiers == keyboard::Modifiers::COMMAND => Key::Undo,
                    ('d', _) if modifiers == keyboard::Modifiers::COMMAND => Key::Favourite,
                    // the Windows Photos app's own (a browser's too): with Ctrl, or bare below
                    ('r', false) if modifiers == keyboard::Modifiers::COMMAND => Key::RotateCw,
                    ('0', false) if modifiers == keyboard::Modifiers::COMMAND => Key::Fit,
                    ('1', false) if modifiers == keyboard::Modifiers::COMMAND => Key::Actual,
                    ('+' | '=', _) if modifiers.command() && !modifiers.alt() => Key::ZoomIn,
                    ('-' | '_', _) if modifiers.command() && !modifiers.alt() => Key::ZoomOut,
                    _ if modifiers.command() || modifiers.alt() => return None,
                    ('+' | '=', _) => Key::ZoomIn,
                    ('-' | '_', _) => Key::ZoomOut,
                    ('0', false) => Key::Fit,
                    ('0' | ')', true) => Key::Fill,
                    ('1', false) => Key::Actual,
                    ('2', false) => Key::Double,
                    ('r', false) => Key::RotateCw,
                    ('r', true) => Key::RotateCcw,
                    ('i', false) => Key::Info,
                    ('z' | 'h', false) => Key::Zen,
                    ('f', false) => Key::Fullscreen,
                    (',', false) => Key::PrevFrame,
                    ('.', false) => Key::NextFrame,
                    _ => return None,
                },
            };
            Some(Msg::Key(k))
        }
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Msg::Moved(position))
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_)) => Some(Msg::Press(false)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_)) => Some(Msg::Press(true)),
        _ => None,
    }
}

/// The pool's results for the subscription keyed `channel` (an empty stream once taken).
pub(super) fn results(channel: &u64) -> impl Stream<Item = Done> + use<> {
    let rx = take_done_rx_for(*channel);
    iced::futures::stream::iter(rx).flatten()
}

pub(super) fn take_done_rx_for(channel: u64) -> Option<mpsc::UnboundedReceiver<Done>> {
    let mut slot = DONE.lock().unwrap_or_else(|e| e.into_inner());
    match slot.take() {
        Some((c, rx)) if c == channel => Some(rx),
        other => {
            *slot = other;
            None
        }
    }
}

impl Viewer {
    /// Test helper: takes the real decode pool's result receiver so integration tests can drive
    /// the real `Pool -> channel -> Done -> Allocated` pipeline (review item 10).
    #[doc(hidden)]
    pub fn take_done_rx(&mut self) -> Option<mpsc::UnboundedReceiver<Done>> {
        let _ = self.pool();
        take_done_rx_for(self.channel)
    }
}
