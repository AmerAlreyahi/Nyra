// SPDX-License-Identifier: GPL-3.0-or-later
//! The one current item (film or music), expand / collapse / stop, and the Viewer messages.

use super::*;

/// The Microsoft Store pages of the two extensions a HEIC may need (AC-HC-5).
const HEIF_STORE_LINK: &str = "ms-windows-store://pdp/?ProductId=9PMMSR1CGPWG";
const HEVC_STORE_LINK: &str = "ms-windows-store://pdp/?ProductId=9NMZLZ57R3T7";

impl State {
    /// What is the current media (one item at a time, AC-FP-1): the open film, else the music
    /// queue unless × stopped it.
    pub fn current_item(&self) -> Option<Item> {
        if self.video.shown {
            Some(Item::Video)
        } else if !self.player.queue.is_empty() && !self.settings.player.stopped {
            Some(Item::Song)
        } else {
            None
        }
    }

    /// The song's expanded stage covers the window.
    pub fn song_expanded(&self) -> bool {
        self.current.expanded && self.current_item() == Some(Item::Song)
    }

    /// An expanded player covers the window (the film's Player or the song's stage).
    pub fn expanded(&self) -> bool {
        self.video.covers() || self.song_expanded()
    }

    /// The floating player shows, and as what (AC-FP-2 / -3): something current, collapsed,
    /// the library on screen (not under the Viewer).
    pub fn float_shown(&self) -> Option<Item> {
        let item = self.current_item()?;
        // (the Music page is Recently played, owner 2026-12-12: no transport of its own, so the
        // pill shows there as on every page)
        (!self.expanded() && !self.viewer.shown).then_some(item)
    }

    /// The bottom padding scrolling pages keep clear for the floating player (AC-FP-6): its
    /// height + 32 px while it shows, else none.
    pub fn clearance(&self) -> f32 {
        use lucidra_kit::float_player as fp;
        match self.float_shown() {
            None => 0.0,
            Some(Item::Video) => self.float_card().height() + fp::CLEARANCE,
            Some(i) => i.size().clearance_at(self.float_width()),
        }
    }

    /// The song view lays its Up next / Info column beside the cover (window at least
    /// `SONG_WIDE` wide); narrower, the column is the floating sheet.
    pub fn song_wide(&self) -> bool {
        self.window_size.width >= crate::current::SONG_WIDE
    }

    /// The Up next / Info sheet floats over the expanded player (a film's, or a narrow song's):
    /// the wide song view has its column inside the layout instead.
    pub fn sheet_open(&self) -> bool {
        self.settings.player.panel && !(self.song_expanded() && self.song_wide())
    }

    /// The floating player's width: 420, or the content card's room in a narrow window; a
    /// film's card follows the film's shape (a tall film is narrower).
    pub fn float_width(&self) -> f32 {
        match self.float_shown() {
            Some(Item::Video) => self.float_card().width,
            _ => self.float_room_width(),
        }
    }

    fn float_room_width(&self) -> f32 {
        let inset = lucidra_kit::float_player::INSET;
        lucidra_kit::float_player::width_for(self.content_width() - 2.0 * inset)
    }

    /// The video card now: the room, the window and the film's shape (16:9 until it is known).
    pub fn float_card(&self) -> lucidra_kit::float_player::Card {
        let room = self.float_room_width();
        lucidra_kit::float_player::card_for(room, self.window_size.height, self.video.aspect())
    }

    /// The floating player's left edge in the content card (px) at `corner`, `dx` px off it
    /// (a drag), kept within the card.
    pub fn float_left(&self, corner: lucidra_core::settings::Corner, dx: f32) -> f32 {
        use lucidra_kit::float_player as fp;
        let room = (self.content_width() - self.float_width() - 2.0 * fp::INSET).max(0.0);
        match fp::corner_x(corner == lucidra_core::settings::Corner::End) {
            iced::alignment::Horizontal::Right => {
                self.content_width() - self.float_width() - fp::INSET - (-dx).clamp(0.0, room)
            }
            _ => fp::INSET + dx.clamp(0.0, room),
        }
    }

    /// The content card's width (logical px): the window less the sidebar, the gutters and the rim.
    pub fn content_width(&self) -> f32 {
        use lucidra_kit::tokens::settings::GUTTER;
        let side = match self.settings.sidebar.collapsed {
            true => lucidra_kit::sidebar::RAIL,
            false => lucidra_kit::sidebar::WIDTH,
        };
        (self.window_size.width - side - 3.0 * GUTTER - 2.0 * crate::view::FRAME_RIM).max(0.0)
    }

    /// A message for the current media.
    pub(super) fn current_msg(&mut self, msg: current::Msg) -> Task<Message> {
        use lucidra_kit::float_player::Press;
        use lucidra_kit::now_playing::Press as Np;
        let now = Instant::now();
        match msg {
            current::Msg::Press(press) => match (press, self.current_item()) {
                (_, None) => {}
                (Press::Previous, Some(Item::Song)) => {
                    return self.player_msg(player::Msg::Press(Np::Previous));
                }
                (Press::Next, Some(Item::Song)) => {
                    return self.player_msg(player::Msg::Press(Np::Next));
                }
                (Press::PlayPause, Some(Item::Song)) => {
                    return self.player_msg(player::Msg::Press(Np::PlayPause));
                }
                (Press::PlayPause, Some(Item::Video)) => {
                    return self.video_msg(video::Msg::PlayPause);
                }
                // ponytail: a film has no playlist yet (video spec out of scope 3): previous /
                // next are dimmed on its card; wire them with the Player's playlist.
                (Press::Previous | Press::Next, Some(Item::Video)) => {}
                (Press::Expand, Some(_)) => return self.expand(now),
                (Press::Stop, Some(_)) => return self.stop(now),
                (Press::CloseZone(over), _) => self.current.over.set(current::region::CLOSE, over),
                (Press::Grab, Some(_)) => {
                    self.current.drag = Some(current::Drag {
                        from: None,
                        at: 0.0,
                    });
                }
            },
            current::Msg::Dragged(at) => {
                if let Some(d) = &mut self.current.drag {
                    d.from.get_or_insert(at.x);
                    d.at = at.x;
                }
            }
            current::Msg::Dropped => {
                if let Some(d) = self.current.drag.take() {
                    match d.moved() {
                        true => {
                            let corner = current::snap(d.at, self.content_width(), self.rtl());
                            if corner != self.settings.player.corner {
                                // (it settles from where it was let go: AC-ML-5 DOCK)
                                let from = self.float_left(self.settings.player.corner, d.dx())
                                    - self.float_left(corner, 0.0);
                                self.current.dock_from(from, now);
                                self.settings.player.corner = corner;
                                self.remember();
                            }
                        }
                        false => return self.expand(now),
                    }
                }
            }
            current::Msg::Toggle => match self.expanded() {
                true => return self.collapse(),
                false if self.current_item().is_some() => return self.expand(now),
                false => {}
            },
            current::Msg::Collapse => return self.collapse(),
            current::Msg::Panel => {
                self.settings.player.panel ^= true;
                self.current.show_chrome(now);
                self.remember();
            }
            current::Msg::Tab(tab) => self.current.tab = tab,
            current::Msg::ShowTab(tab) => {
                // (wide column or narrow sheet, one rule: opens on the tab, switches to it, or
                // closes when it is the one on show)
                let same = self.current.tab == tab;
                self.current.tab = tab;
                self.settings.player.panel = !(self.settings.player.panel && same);
                self.current.show_chrome(now);
                self.remember();
            }
            current::Msg::Reveal | current::Msg::CopyPath => {
                let path = self.player.current().map(|t| t.path.clone());
                let Some(path) = path else {
                    return Task::none();
                };
                if matches!(msg, current::Msg::CopyPath) {
                    return iced::clipboard::write(path.to_string_lossy().into_owned());
                }
                return Task::perform(
                    crate::jobs::blocking("lucidra-reveal", move || {
                        lucidra_platform::reveal::show_in_folder(&path)
                    }),
                    |r| {
                        let r = r.unwrap_or(Err(lucidra_platform::reveal::Failure::Failed));
                        Message::Ctx(crate::context::Msg::Launched(false, r))
                    },
                );
            }
            current::Msg::Resume => {
                if let Some(toast) = self.current.toast.take() {
                    return self.resume(toast.what);
                }
            }
            current::Msg::Beat(at) => {
                let may_hide = self.song_may_hide();
                self.current.beat(at, may_hide);
            }
            current::Msg::Moved(at) => self.current.moved(at, now),
            current::Msg::Over(region, over) => {
                self.current.over.set(region, over);
                self.current.touch(now);
            }
            current::Msg::Held(down) => {
                self.current.pressed = down;
                self.current.touch(now);
            }
            current::Msg::Frame(at) => self.current.frame(at),
        }
        Task::none()
    }

    /// A menu, the info panel, the Up next panel or a context menu holds some chrome up.
    pub(super) fn holds_chrome(&self) -> bool {
        self.ctx.is_some()
            || self.viewer.menu
            || self.settings.viewer.info
            || self.video.menu.is_some()
            || self.sheet_open()
    }

    /// The song stage's chrome may hide by itself now.
    pub(super) fn song_may_hide(&self) -> bool {
        self.song_expanded()
            && self.current.may_hide(
                self.sheet_open()
                    || self.modal != Modal::None
                    || self.player.failure.is_some()
                    || self.ctx.is_some()
                    || lucidra_kit::focus::holding(),
                self.player.playing(),
            )
    }

    /// Expands the current media over the window (AC-FP-7).
    pub(super) fn expand(&mut self, now: Instant) -> Task<Message> {
        self.current.drag = None;
        self.unhover_scrubbers();
        match self.current_item() {
            Some(Item::Song) => self.current.expand(now),
            Some(Item::Video) => return self.video_msg(video::Msg::Expand),
            None => {}
        }
        Task::none()
    }

    /// The floating player goes (expanded, stopped): its scrubber's timecode goes with it, not
    /// back when it returns.
    fn unhover_scrubbers(&mut self) {
        self.player.hover = None;
        self.video.hover = None;
    }

    /// Collapses the expanded player back to the floating player (Back, ⌄, Esc).
    pub(super) fn collapse(&mut self) -> Task<Message> {
        self.current.expanded = false;
        if self.video.covers() {
            return self.video_msg(video::Msg::Collapse);
        }
        Task::none()
    }

    /// × (AC-FP-4): stops what plays, remembers its place, removes the widget and its padding,
    /// and shows the Resume toast for 4 s.
    pub(super) fn stop(&mut self, now: Instant) -> Task<Message> {
        let s = i18n::s();
        self.current.drag = None;
        self.unhover_scrubbers();
        self.current.expanded = false;
        let (title, at, what, task) = match self.current_item() {
            Some(Item::Song) => {
                let title = self
                    .player
                    .current()
                    .map(|t| t.title.clone())
                    .unwrap_or_default();
                let at = self.player.position;
                self.player.pause_now();
                let task = Task::none();
                self.settings.player.stopped = true;
                self.player.remember(&mut self.settings.player);
                self.remember();
                (title, at, current::Stopped::Song, task)
            }
            Some(Item::Video) => {
                let (title, at) = (self.video.title(), self.video.position);
                let path = self.video.path.clone().unwrap_or_default();
                let mini = self.video.mini;
                let task = self.video_msg(video::Msg::Close);
                (title, at, current::Stopped::Video(path, at, mini), task)
            }
            None => return Task::none(),
        };
        let time = lucidra_kit::scrubber::timecode(at as f32, at as f32);
        let words = s.fp_stopped;
        let label = words.replacen("{}", &title, 1).replacen("{}", &time, 1);
        self.current.toast = Some(current::Toast {
            label,
            what,
            since: now,
        });
        task
    }

    /// The toast's Resume: what × stopped plays again from where it was.
    pub(super) fn resume(&mut self, what: current::Stopped) -> Task<Message> {
        match what {
            current::Stopped::Nothing => Task::none(),
            current::Stopped::Wrote(path) => Task::perform(
                crate::jobs::blocking("lucidra-reveal", move || {
                    lucidra_platform::reveal::show_in_folder(&path).is_ok()
                }),
                |ok| video::Msg::Tune(video::tune::Tune::PictureShown(ok == Some(true))),
            )
            .map(Message::Video),
            current::Stopped::Song => {
                self.settings.player.stopped = false;
                self.remember();
                if self.video.shown || self.player.playing() {
                    return Task::none();
                }
                self.player_msg(player::Msg::Press(
                    lucidra_kit::now_playing::Press::PlayPause,
                ))
            }
            current::Stopped::Video(path, at, mini) => {
                let quiet = self.stop_music();
                let left = self.close_viewer();
                self.video.viewport = self.window_size;
                self.video.list = self.film_list(&path);
                let (task, fx) = self.video.open_at(path, Some(at), &mut self.settings);
                if fx.save {
                    self.remember();
                }
                // (back where it was stopped: the card stays a card, review nit)
                self.video.mini = mini;
                let small = match mini {
                    true => self.video.window_min(false).map(Message::Video),
                    false => Task::none(),
                };
                Task::batch([quiet, left, task.map(Message::Video), small])
            }
        }
    }

    /// One media at a time (AC-FP-1): the music stops for a film; it does not resume after it.
    pub(super) fn stop_music(&mut self) -> Task<Message> {
        if self.current_item() != Some(Item::Song) {
            return Task::none();
        }
        self.current.expanded = false;
        self.settings.player.stopped = true;
        self.player.pause_now();
        self.player.remember(&mut self.settings.player);
        self.remember();
        Task::none()
    }

    /// A message for the Viewer; a save it asks for is done here.
    /// The Viewer goes back to the library (leaving full screen, AC-UXF-3); nothing when it is not
    /// shown.
    pub(super) fn close_viewer(&mut self) -> Task<Message> {
        match self.viewer.shown {
            true => self.viewer.close().map(Message::Viewer),
            false => Task::none(),
        }
    }

    /// Something other than the pointer keeps the Viewer's chrome up (AC-UXF-1): its info panel, a
    /// menu or dialog over it, keyboard focus on a chrome control.
    pub(super) fn viewer_held(&self) -> bool {
        (self.settings.viewer.info && self.viewer.slideshow.allows_info())
            || self.viewer.edits.renaming.is_some()
            || self.ctx.is_some()
            || self.modal != Modal::None
            || lucidra_kit::focus::holding()
    }

    /// ♥ on or off for the photo the Viewer shows (AC-FAV-1): by its asset id in the library, so a
    /// photo opened from outside the library, or while a slideshow runs, does nothing.
    pub(super) fn favourite_shown(&mut self) -> Task<Message> {
        if self.viewer.slideshow.active {
            return Task::none();
        }
        let Some((id, on)) = self
            .viewer
            .current()
            .and_then(|p| self.library.favorite_at(p))
        else {
            return Task::none();
        };
        self.library_msg(library::Msg::Favorite(id, !on))
    }

    pub(crate) fn viewer_msg(&mut self, msg: viewer::Msg) -> Task<Message> {
        if crate::servers::changes_file(&msg)
            && (self.viewer.current()).is_some_and(|p| lucidra_core::remote::is_remote(p))
        {
            self.notify(crate::activity::New::info(crate::activity::What::ReadOnly));
            return Task::none();
        }
        // Show in folder (the error card) and Copy path (the info panel) say how they went
        // (AC-UXF-7): the failure line, the Copied note
        match msg {
            viewer::Msg::ShowInFolder => {
                self.viewer.menu = false;
                return match self.viewer.current().cloned() {
                    Some(path) => Task::perform(
                        crate::jobs::blocking("lucidra-menu-job", move || {
                            lucidra_platform::reveal::show_in_folder(&path)
                        }),
                        |r| {
                            let r = r.unwrap_or(Err(lucidra_platform::reveal::Failure::Failed));
                            Message::Ctx(context::Msg::Launched(false, r))
                        },
                    ),
                    None => Task::none(),
                };
            }
            viewer::Msg::GetDecoder => {
                // the click is the only thing that reaches the Store (AC-HC-5, AGENTS rule 4)
                let link = match self.viewer.slot().and_then(|s| s.error.as_ref()) {
                    Some(lucidra_media::image::Error::NoDecoder(
                        lucidra_media::image::heic::Missing::Hevc,
                    )) => HEVC_STORE_LINK,
                    _ => HEIF_STORE_LINK,
                };
                return Task::perform(
                    crate::jobs::blocking("lucidra-menu-job", move || {
                        lucidra_platform::reveal::open_url(link)
                    }),
                    |r| {
                        let r = r.unwrap_or(Err(lucidra_platform::reveal::Failure::Failed));
                        Message::Ctx(context::Msg::Launched(false, r))
                    },
                );
            }
            viewer::Msg::Favourite | viewer::Msg::Key(viewer::Key::Favourite) => {
                return self.favourite_shown();
            }
            viewer::Msg::CopyPath => {
                self.notify(crate::activity::New::info(
                    crate::activity::What::PathCopied,
                ));
                return match self.viewer.current() {
                    Some(path) => iced::clipboard::write(path.to_string_lossy().into_owned()),
                    None => Task::none(),
                };
            }
            _ => {}
        }
        let rtl = self.rtl();
        self.viewer.held = self.viewer_held();
        let (task, mut fx) = self.viewer.update(msg, &mut self.settings.viewer, rtl);
        if fx.save {
            self.remember();
        }
        // the Viewer's trashes go on the app's one Undo stack, each its own batch (the catalog still
        // holds the files here: their asset and name are read before the library drops them)
        let mut record = Vec::new();
        for (path, at) in std::mem::take(&mut fx.trashed) {
            let t = self.target_of(path, at);
            record.push(self.record_trashed(vec![t]));
        }
        // Del asked: the delete card first (or straight through)
        let ask = match fx.ask_trash.take() {
            Some((path, at)) => {
                let files = vec![self.target_of(path, at)];
                self.ask_trash(crate::select::Ask {
                    files,
                    viewer: true,
                })
            }
            None => Task::none(),
        };
        // the library follows the files that left, came back or were renamed (one catalog update)
        let follow = self.library.changed_many(&fx.changed).map(Message::Library);
        Task::batch(
            record
                .into_iter()
                .chain([follow, ask, task.map(Message::Viewer)]),
        )
    }
}
