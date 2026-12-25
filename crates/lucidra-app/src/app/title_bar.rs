// SPDX-License-Identifier: GPL-3.0-or-later
//! Title-bar events, closing, and the focus the window remembers.

use super::*;

impl State {
    /// First: a launch from here on is not told "OK" and lost (it starts on its own); then the tray
    /// and the OS media session go.
    pub(super) fn wind_down(&mut self) {
        if let Some(primary) = &self.primary {
            primary.stop();
        }
        self.bg.drop_tray();
        self.os_media.shutdown();
    }

    /// Where the queue and the film are, then everything pending, saved (at most a second).
    pub(super) fn save_state(&mut self) {
        self.player.remember(&mut self.settings.player);
        self.video.remember(&mut self.settings);
        self.remember();
        if let Some(saver) = &self.saver {
            saver.flush(Duration::from_secs(1));
        }
    }

    /// Saves what is pending (at most a second), then closes the window and exits.
    pub(super) fn close(&mut self, id: window::Id) -> Task<Message> {
        self.wind_down();
        self.save_state();
        // an update staged for this quit installs now, once the window is gone (ADR 0026 §7)
        let install = self.updates.on_quit(&self.settings);
        window::close(id)
            .chain(install.unwrap_or_else(Task::none))
            .chain(iced::exit())
    }

    /// The title bar and the resize edges (ADR 0009). A press on the bar's free space drags the
    /// window (the OS's move: snapping to screen edges and Win+arrows stay the OS's); a second
    /// press within `DOUBLE_CLICK` maximises or restores instead. Edges resize through the OS
    /// (`drag_resize`: Win32 sizing, Wayland's xdg resize request, X11 _NET_WM_MOVERESIZE).
    pub(super) fn chrome(&mut self, event: Chrome, now: Instant) -> Task<Message> {
        let press = match event {
            Chrome::Caption(Caption::Drag) => match is_double_click(self.last_bar_press, now) {
                true => {
                    self.last_bar_press = None;
                    WindowAct::ToggleMaximise
                }
                false => {
                    self.last_bar_press = Some(now);
                    WindowAct::Drag
                }
            },
            Chrome::Caption(Caption::Minimise) => WindowAct::Minimise,
            Chrome::Caption(Caption::Maximise) => WindowAct::ToggleMaximise,
            Chrome::Caption(Caption::Close) => WindowAct::Close,
            Chrome::Resize(_) if self.settings.window.maximized => return Task::none(),
            Chrome::Resize(direction) => WindowAct::Resize(direction),
        };
        match (press, self.window) {
            (WindowAct::Close, Some(id)) => self.close_requested(id),
            (act, Some(id)) => act.on(id),
            // (no Opened event seen yet: ask iced for the window)
            (WindowAct::Close, None) => {
                self.os_media.shutdown();
                window::oldest().and_then(|id| window::close(id).chain(iced::exit()))
            }
            (act, None) => window::oldest().and_then(move |id| act.on(id)),
        }
    }

    /// The mark fades in (`on`) or back out (`CROSSFADE`; at once on the CPU renderer).
    pub(super) fn fade_mark(&mut self, on: bool, now: Instant) {
        let pace = lucidra_kit::motion::CROSSFADE_PACE;
        match lucidra_kit::fade::cpu() {
            true => self.mark_fade = lucidra_kit::motion::Shown::at_rest(pace, on, now),
            false if on => self.mark_fade = lucidra_kit::motion::Shown::opening(pace, now),
            false => self.mark_fade.close(now),
        }
    }

    /// A search hit: its page, the row marked for a moment, scrolled to it; the query stays
    /// (AC-UXF-7: only the clear button, Esc or closing the dialog wipe it).
    pub(super) fn open_hit(&mut self, e: &'static Entry) -> Task<Message> {
        self.open_spot(e.page, e.spot)
    }

    /// Settings at `spot` of `page`, the row marked.
    pub(super) fn open_spot(&mut self, page: SettingsPage, spot: Spot) -> Task<Message> {
        self.modal = Modal::Settings(page);
        self.servers.close();
        self.mark = (spot != Spot::Page).then(|| (spot, Instant::now()));
        self.fade_mark(self.mark.is_some(), self.now);
        iced::widget::operation::snap_to(
            SETTINGS_PAGE_ID,
            iced::widget::operation::RelativeOffset {
                x: 0.0,
                y: spot.at(),
            },
        )
    }

    /// Notes what has the keyboard focus (a dialog opened over it).
    pub(crate) fn remember_focus(&mut self) -> Task<Message> {
        self.focus_before = None;
        iced::advanced::widget::operate(iced::advanced::widget::operation::focusable::find_focused())
            .map(Message::FocusedBefore)
    }
}
