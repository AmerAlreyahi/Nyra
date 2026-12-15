// SPDX-License-Identifier: GPL-3.0-or-later
//! The tray on Windows and macOS, over `tray-icon` (+ its `muda` menu). Made and used on the
//! main (event-loop) thread: both platforms need it there and deliver clicks to the handlers
//! below on that same thread.

use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{Art, Event, Labels, Sink, tooltip_fit};

const SHOW: &str = "lucidra-show";
const PLAY_PAUSE: &str = "lucidra-play-pause";
const NEXT: &str = "lucidra-next";
const PREVIOUS: &str = "lucidra-previous";
const QUIT: &str = "lucidra-quit";

pub struct Tray {
    icon: TrayIcon,
}

fn menu(labels: &Labels) -> Menu {
    let menu = Menu::new();
    let item = |id: &str, text: &str| MenuItem::with_id(id, text, true, None);
    // (append only fails for an item of another menu kind: never here)
    let _ = menu.append_items(&[
        &item(SHOW, labels.show),
        &item(PLAY_PAUSE, labels.play_pause),
        &item(NEXT, labels.next),
        &item(PREVIOUS, labels.previous),
        &item(QUIT, labels.quit),
    ]);
    menu
}

impl Tray {
    /// Makes the icon (hidden until [`set_visible`](Self::set_visible)) and routes its clicks and
    /// menu to `sink`. `None` when the OS refuses (the app then minimises instead).
    pub fn new(art: &Art, labels: &Labels, tooltip: &str, sink: Sink) -> Option<Tray> {
        let icon = Icon::from_rgba(art.rgba.clone(), art.width, art.height).ok()?;
        let on_click = sink.clone();
        // only a left button release is wanted: moves and hovers never wake the app
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                on_click(Event::Show);
            }
        }));
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            let ev = match e.id.0.as_str() {
                SHOW => Event::Show,
                PLAY_PAUSE => Event::PlayPause,
                NEXT => Event::Next,
                PREVIOUS => Event::Previous,
                QUIT => Event::Quit,
                _ => return,
            };
            sink(ev);
        }));
        let icon = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip(tooltip_fit(tooltip))
            .with_menu(Box::new(menu(labels)))
            .with_menu_on_left_click(false)
            .build()
            .ok()?;
        let _ = icon.set_visible(false);
        Some(Tray { icon })
    }

    pub fn set_visible(&self, on: bool) {
        let _ = self.icon.set_visible(on);
    }

    pub fn set_tooltip(&self, text: &str) {
        let _ = self.icon.set_tooltip(Some(tooltip_fit(text)));
    }

    /// The menu again, in the app's current language.
    pub fn set_labels(&self, labels: &Labels) {
        self.icon.set_menu(Some(Box::new(menu(labels))));
    }
}
