// SPDX-License-Identifier: GPL-3.0-or-later
//! Small helpers of the shell: clipboard, the open dialog, double-click, title-bar actions, the snap flyout.

use super::*;

/// Puts `content` on the OS clipboard on a worker (the clipboard thread answers it there); the
/// result comes back as `Copied` (a failure is said in words).
pub(super) fn copy(content: lucidra_platform::clipboard::Content) -> Task<Message> {
    Task::perform(
        crate::jobs::blocking("lucidra-menu-job", move || {
            lucidra_platform::clipboard::copy(content)
        }),
        |r| {
            let r = r.unwrap_or(Err(lucidra_platform::clipboard::Failed));
            Message::Ctx(context::Msg::Copied(r))
        },
    )
}

/// The system's open dialog for images and music (rfd, as the player's): images open in the
/// Viewer, music goes to the player (AC-VIEW-1).
// ponytail: the dialog has no parent window (not modal to Lucidra's), as the player's.
pub(super) fn pick_media() -> Task<Message> {
    let s = i18n::s();
    let images = lucidra_media::image::format::extensions();
    let music = lucidra_player::tags::EXTENSIONS;
    let videos = lucidra_player::video::EXTENSIONS;
    let lists = crate::video::m3u::EXTENSIONS;
    let all: Vec<&str> = (images.iter().chain(music).chain(videos).chain(lists))
        .copied()
        .collect();
    let dialog = rfd::AsyncFileDialog::new()
        .set_title(s.dialog_open)
        .add_filter(s.dialog_media, &all)
        .add_filter(s.dialog_images, &images)
        .add_filter(s.dialog_filter, music)
        .add_filter(s.dialog_videos, videos)
        .add_filter(s.p_list_files, crate::video::m3u::EXTENSIONS);
    Task::perform(
        async move {
            dialog
                .pick_files()
                .await
                .map(|h| h.into_iter().map(|h| h.path().to_path_buf()).collect())
        },
        |picked: Option<Vec<std::path::PathBuf>>| Message::Picked(picked.unwrap_or_default()),
    )
}

/// Two presses on the title bar within this are a double-click (Windows' default is 500 ms;
/// OpenCircle's 400 ms feels the same and never turns two separate drags into a maximise).
pub(super) const DOUBLE_CLICK: Duration = lucidra_kit::motion::DOUBLE_CLICK;

pub(super) fn is_double_click(last: Option<Instant>, now: Instant) -> bool {
    last.is_some_and(|t| now.saturating_duration_since(t) <= DOUBLE_CLICK)
}

/// What the title bar asks of the window.
#[derive(Debug, Clone, Copy)]
pub(super) enum WindowAct {
    Drag,
    ToggleMaximise,
    Minimise,
    Close,
    Resize(window::Direction),
}

impl WindowAct {
    pub(super) fn on(self, id: window::Id) -> Task<Message> {
        match self {
            WindowAct::Drag => window::drag(id),
            WindowAct::ToggleMaximise => window::toggle_maximize(id),
            WindowAct::Minimise => window::minimize(id, true),
            WindowAct::Close => window::close(id),
            WindowAct::Resize(direction) => window::drag_resize(id, direction),
        }
    }
}

/// Windows 11's snap-layout flyout on the maximise button (ADR 0009, `lucidra_platform::snap`).
pub(super) mod snap {
    use std::sync::Mutex;

    use iced::futures::Stream;
    use iced::futures::channel::mpsc;
    use iced::{Task, window};

    use super::Message;

    /// Where the platform's hover changes go (the subscription's channel).
    static TO_APP: Mutex<Option<mpsc::UnboundedSender<()>>> = Mutex::new(None);

    /// The title bar's layout, as `view` lays it out.
    #[cfg(windows)]
    fn geometry() -> lucidra_platform::snap::Geometry {
        use lucidra_kit::header::{WINDOW_BUTTON, WINDOW_BUTTON_GAP};
        lucidra_platform::snap::Geometry {
            end_inset: crate::view::BAR_PAD,
            button: WINDOW_BUTTON,
            gap: WINDOW_BUTTON_GAP,
            bar: lucidra_kit::tokens::settings::HEADER,
            rim: crate::view::RIM,
        }
    }

    /// Subclasses the window `id` (Windows; elsewhere nothing) and forwards its `HWND` for SMTC.
    #[cfg(windows)]
    pub fn install(id: window::Id) -> Task<Message> {
        window::run(id, |w| {
            use raw_window_handle::RawWindowHandle;
            if let Ok(handle) = w.window_handle()
                && let RawWindowHandle::Win32(h) = handle.as_raw()
            {
                let hwnd = h.hwnd.get();
                lucidra_platform::snap::install(hwnd, geometry(), changed);
                lucidra_platform::dropped::install(hwnd, super::drops::told);
                return Some(hwnd);
            }
            None
        })
        .then(|hwnd| match hwnd {
            Some(h) => Task::done(Message::OsMediaHwnd(h)),
            None => Task::none(),
        })
    }

    #[cfg(not(windows))]
    pub fn install(_: window::Id) -> Task<Message> {
        Task::none()
    }

    /// The window's thread: the pointer came or went.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn changed() {
        if let Some(to) = TO_APP.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = to.unbounded_send(());
        }
    }

    /// The hover changes, as messages.
    pub fn hover() -> impl Stream<Item = Message> {
        use iced::futures::StreamExt;
        let (to, from) = mpsc::unbounded();
        *TO_APP.lock().unwrap_or_else(|e| e.into_inner()) = Some(to);
        from.map(|()| Message::SnapHot(lucidra_platform::snap::hot()))
    }
}

/// What is dropped on the window where the platform takes it itself (`lucidra_platform::dropped`, Windows).
pub(super) mod drops {
    use std::sync::Mutex;

    use iced::futures::Stream;
    use iced::futures::channel::mpsc;
    use lucidra_platform::dropped::Dropped;

    use super::Message;
    use crate::app::links::LinkMsg;

    static TO_APP: Mutex<Option<mpsc::UnboundedSender<Dropped>>> = Mutex::new(None);

    /// The window's thread: called while the other program waits, so it only passes on.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn told(d: Dropped) {
        if let Some(to) = TO_APP.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = to.unbounded_send(d);
        }
    }

    pub fn stream() -> impl Stream<Item = Message> {
        use iced::futures::StreamExt;
        let (to, from) = mpsc::unbounded();
        *TO_APP.lock().unwrap_or_else(|e| e.into_inner()) = Some(to);
        from.map(|d| match d {
            Dropped::Over(held) => Message::DropOver(held),
            Dropped::File(path) => Message::Dropped(path),
            Dropped::Link(link) => Message::Link(LinkMsg::Play(link)),
        })
    }
}
