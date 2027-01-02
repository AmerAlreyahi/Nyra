// SPDX-License-Identifier: GPL-3.0-or-later
//! The subscription, the animating test and the iced theme.

use super::*;

impl State {
    /// Only events: keys, the mouse's back / forward buttons, the window moving or closing,
    /// and (in Auto mode) the OS theme changing. No timer: idle is idle. The frame clock runs
    /// only for `--measure-startup`.
    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![event::listen_with(on_event)];
        if self.settings.appearance.mode == ThemeMode::Auto {
            subs.push(iced::system::theme_changes().map(Message::OsTheme));
        }
        if self.measure.is_some() {
            subs.push(window::frames().map(|_| Message::Frame));
        } else {
            // (the OS battery saver: a channel the OS's notification feeds, even when the mode
            // is not Auto, so switching to Auto needs no new registration; not started for
            // `--measure-startup`)
            subs.push(Subscription::run(crate::saver::os_events).map(Message::OsSaver));
        }
        // (Windows: the maximise button's hover while it is the snap layouts' non-client part;
        // a channel that wakes only when the pointer comes or goes)
        if cfg!(windows) {
            subs.push(Subscription::run(snap::hover));
            subs.push(Subscription::run(drops::stream));
        }
        // (the drives are asked only while the Videos page shows what is in them)
        if self.watches_drives() {
            subs.push(Subscription::run(drive::watch));
        }
        if self.watches_cds() {
            subs.push(Subscription::run(cd::watch));
        }
        // (a server's sync says how far it is; nothing without a server)
        if !self.settings.servers.is_empty() {
            subs.push(Subscription::run(crate::servers::steps));
        }
        // (a marked setting fades in, holds, and fades back: a 250 ms beat only while one is marked)
        if self.mark.is_some() {
            subs.push(lucidra_kit::motion::beats().map(Message::MarkTick));
        }
        // (the Copied note: the same beat, only while it shows)
        if self.activity.needs_beat() {
            subs.push(
                lucidra_kit::motion::beats()
                    .map(|at| Message::Activity(crate::activity::Msg::Beat(at))),
            );
        }
        // (the audio engine's events: a channel, only while an engine exists; no timer)
        if let Some(engine) = self.player.subscription() {
            subs.push(engine.map(Message::Player));
        }
        // (the Viewer: the decode pool's channel while the pool exists; its keys and the
        // pointer while it is shown; the chrome's 250 ms beat only while it may hide)
        // (the Player: the engine's channel while it exists; its keys and the pointer while it
        // is shown; the 250 ms beat only while the chrome may hide or the resume card counts)
        if let Some(engine) = self.video.subscription() {
            subs.push(engine.map(Message::Video));
        }
        // (OS media keys / now-playing panel: a channel, only while a session exists; no polling)
        if let Some(os) = self.os_media.subscription() {
            subs.push(os.map(Message::OsMedia));
        }
        // (the tray icon's clicks and menu: a channel, only while a tray exists; no polling)
        if let Some(tray) = self.bg.subscription() {
            subs.push(tray.map(Message::Tray));
        }
        // (the current media's beat: only while the Resume toast counts down or the song
        // stage's chrome may hide; nothing while idle, AC-FP-11)
        // (a drag of the floating player: its release anywhere — outside the content card or the
        // window — and the pointer leaving the window end it; review: it stuck)
        if self.current.drag.is_some() {
            subs.push(event::listen_with(drag_event));
        }
        // (the one frame clock: every animation steps on `Message::Tick`; nothing is subscribed
        // while none moves, so idle costs nothing, AC-ML-7)
        if self.animating() {
            subs.push(lucidra_kit::motion::frames().map(Message::Tick));
        }
        // (the Undo toast's clock and a failure's line: a slow beat only while one is up)
        if self.undo.live() || self.trash_failed.is_some() {
            subs.push(
                lucidra_kit::motion::beats().map(|t| Message::Undo(crate::undo::Msg::Beat(t))),
            );
        }
        if self.trash.note.is_some() {
            subs.push(
                lucidra_kit::motion::beats().map(|t| Message::Trash(crate::trash::Msg::Beat(t))),
            );
        }
        if self.current.needs_beat(self.song_may_hide()) {
            subs.push(
                lucidra_kit::motion::beats().map(|t| Message::Current(current::Msg::Beat(t))),
            );
        }
        if self.song_expanded() {
            subs.push(event::listen_with(song_event));
        }
        if self.video.covers() {
            subs.push(event::listen_with(video::on_event).map(Message::Video));
            if self.video.needs_beat() {
                subs.push(
                    lucidra_kit::motion::beats().map(|t| Message::Video(video::Msg::Beat(t))),
                );
            }
        }
        // (another launch's paths, ADR 0015: a channel that wakes only when one arrives)
        if self.serving {
            subs.push(Subscription::run(crate::instance::inbox).map(Message::Forwarded));
        }
        // (the library's channel: events, thumbnails; it wakes only when something is sent)
        if let Some(lib) = self.library.subscription() {
            subs.push(lib.map(Message::Library));
        }
        if let Some(done) = self.viewer.subscription() {
            subs.push(done.map(Message::Viewer));
        }
        if self.viewer.shown && !self.video.covers() {
            subs.push(event::listen_with(viewer::on_event).map(Message::Viewer));
            if self.viewer.may_hide(self.viewer_held())
                || self.viewer.note.is_some()
                || self.viewer.edits.waiting()
            {
                subs.push(
                    lucidra_kit::motion::beats().map(|t| Message::Viewer(viewer::Msg::Beat(t))),
                );
            }
            if let Some((generation, wait)) = self.viewer.slideshow.timer(&self.settings.viewer) {
                subs.push(lucidra_kit::motion::once(generation, wait).map(|(g, t)| {
                    Message::Viewer(viewer::Msg::Slideshow(viewer::slideshow::Msg::Timer(g, t)))
                }));
            }
            if let Some((key, wait)) = self.viewer.anim_timer() {
                subs.push(lucidra_kit::motion::once(key, wait).map(|(k, t)| {
                    Message::Viewer(viewer::Msg::Anim(viewer::anim::Msg::Timer(k, t)))
                }));
            }
        }
        Subscription::batch(subs)
    }

    /// The Viewer's page grows in or its photo slides: no level is uploaded meanwhile
    /// (`viewer::upload`, AC-OL-1).
    pub fn photo_moving(&self) -> bool {
        self.fades.hero.moving() || self.viewer.sliding(self.now)
    }

    /// Some animation moves: the shared frame clock is wanted (and only then).
    pub fn animating(&self) -> bool {
        self.fades.undo.moving() || self.moving_behind()
    }

    /// Something other than the Undo stack moves: what its glass frosts may have changed.
    pub(crate) fn moving_behind(&self) -> bool {
        self.fades.moving_behind()
            || lucidra_kit::glass::coming()
            // (levels held during the motion are let go a frame at a time)
            || self.viewer.holding()
            || self.select.sweeping()
            || self.video.zoom_gliding()
            || self.video.loading(self.now)
            || self.viewer.gliding()
            || self.viewer.sliding(self.now)
            || self.viewer.slideshow.fading(self.now)
            || self.viewer.spinning(self.now)
            || lucidra_kit::motion::Moving::moving(&self.current.dock, self.now)
            || lucidra_kit::motion::Moving::moving(&self.current.lift, self.now)
            || lucidra_kit::motion::Moving::moving(&self.current.card_h, self.now)
            || lucidra_kit::motion::Moving::moving(&self.current.exit, self.now)
            || lucidra_kit::motion::Moving::moving(&self.notes, self.now)
            || self.library.fading()
            || self.library.music.dropping(self.now)
            || self.library.tree_moving(self.now)
            || self.player.art_moving(self.now)
            || lucidra_kit::motion::Moving::moving(&self.player.list, self.now)
            || self.current.moving()
            || lucidra_kit::motion::Moving::moving(&self.pages, self.now)
            || lucidra_kit::motion::Moving::moving(&self.side, self.now)
            || lucidra_kit::motion::Moving::moving(&self.library.stagger, self.now)
            || lucidra_kit::motion::Moving::moving(&self.rim, self.now)
            || lucidra_kit::motion::Moving::moving(&self.lit_x, self.now)
            || lucidra_kit::motion::Moving::moving(&self.thumbs, self.now)
            || lucidra_kit::motion::Moving::moving(&self.body, self.now)
            || lucidra_kit::motion::Moving::moving(&self.videos_body, self.now)
            || lucidra_kit::motion::Moving::moving(&self.favorites_body, self.now)
            || lucidra_kit::motion::Moving::moving(&self.stage, self.now)
            || self
                .reflow
                .as_ref()
                .is_some_and(|r| lucidra_kit::motion::Moving::moving(r, self.now))
            || lucidra_kit::motion::Moving::moving(&self.drop_over, self.now)
            || lucidra_kit::motion::Moving::moving(&self.cds.card, self.now)
            || self.look_fade.moving(self.now)
            || self.look_fade.pending().is_some()
            || self.mark.is_some() && self.mark_fade.moving(self.now)
            || lucidra_kit::motion::Moving::moving(&self.settings_pages, self.now)
            || lucidra_kit::motion::Moving::moving(&self.settings_find, self.now)
            || lucidra_kit::motion::Moving::moving(&self.search_find, self.now)
            || lucidra_kit::motion::Moving::moving(&self.index_share, self.now)
            || self
                .group_x
                .iter()
                .any(|e| lucidra_kit::motion::Moving::moving(e, self.now))
    }

    /// The iced theme (iced's own widgets' defaults): light or dark as the kit theme.
    pub fn iced_theme(&self) -> iced::Theme {
        match self.theme().light {
            true => iced::Theme::Light,
            false => iced::Theme::Dark,
        }
    }
}
