// SPDX-License-Identifier: GPL-3.0-or-later
//! The library grid the window shows: reflow, thumbnails wanted, indexing and its messages.

use lucidra_core::music_view::MusicView;

use super::*;

impl State {
    /// The search is on and has results: their grid takes the content card.
    pub fn results_grid(&self) -> Option<Which> {
        (self.searching() && !self.library.hits.is_empty()).then_some(Which::Search)
    }

    /// The search field holds a query and the library has something to search: the Search page
    /// shows instead of the page of the route (Esc or an empty field brings that page back).
    pub fn searching(&self) -> bool {
        // (or a link to play, which needs no library: AC-PF-15)
        (self.library.searching() && !self.library.empty()) || self.search_link().is_some()
    }

    /// The library grid in the window's tree (a dialog over it keeps it; the Viewer and the Player
    /// replace it).
    pub fn shown_grid(&self) -> Option<Which> {
        if self.viewer.shown || self.expanded() {
            return None;
        }
        if self.searching() {
            // (the results' grid, or none: the page of the route is not on screen under a search)
            return self.results_grid();
        }
        match self.route() {
            Route::Timeline => Some(Which::Timeline),
            Route::Folders => self.library.folder.map(Which::Folder),
            Route::Videos if !self.library.videos.order.is_empty() => Some(Which::Videos),
            Route::Favorites if !self.library.favorites.order.is_empty() => Some(Which::Favorites),
            Route::Category(_) | Route::Person(_)
                if !self.library.category.ord.order.is_empty() =>
            {
                Some(Which::Category)
            }
            _ => None,
        }
    }

    /// A new width of the card the Timeline's or the Videos page's grid sits in (a resize, the
    /// sidebar toggled) makes its tiles glide from the old layout to the new one (`LIST`); a new
    /// catalog, filter or layout is a plain change (the stagger's), and so is a grid that was not on
    /// screen. Called after every message.
    pub(super) fn follow_reflow(&mut self, now: Instant) {
        let which = self
            .library_grid()
            .filter(|w| !matches!(w, Which::Folder(_)));
        let mode = self.shape_of(which);
        let seen = which.filter(|_| self.window_size.width > 0.0).map(|w| {
            let width = crate::view::library::grid_width(self.content_width(), true).floor();
            let filter = match w {
                Which::Category => (
                    self.library.category.filter,
                    crate::origin::Origin::All,
                    crate::library::Sorts::default(),
                ),
                _ => self.library.cut(),
            };
            (w, self.library.generation, filter, mode, width as u32)
        });
        let before = std::mem::replace(&mut self.grid_seen, seen);
        let (Some(before), Some(seen)) = (before, seen) else {
            self.reflow = None;
            return;
        };
        if (before.0, before.1, before.2, before.3) != (seen.0, seen.1, seen.2, seen.3)
            || before.4 == seen.4
        {
            return;
        }
        match self.reflow.as_mut().filter(|r| r.which == seen.0) {
            Some(r) => r.retarget(seen.4 as f32),
            None => {
                let from = self.library.layout(seen.0, before.4 as f32, mode);
                let r = crate::reflow::Reflow::start(seen.0, from, seen.4 as f32, now);
                // (reduced motion and the CPU renderer: no glide, nothing to draw)
                self.reflow = lucidra_kit::motion::Moving::moving(&r, now).then_some(r);
            }
        }
    }

    /// The library grid on screen (none while a dialog, the Viewer or the Player covers it). The
    /// search window is no cover for its own results: they are the grid it shows (their thumbnails
    /// are asked like any page's), while the page under it stays covered.
    pub fn library_grid(&self) -> Option<Which> {
        if self.viewer.shown || self.expanded() {
            return None;
        }
        if self.modal == Modal::Search {
            return self.results_grid();
        }
        if self.modal != Modal::None {
            return None;
        }
        if self.searching() {
            // (the results' grid, or none: the page of the route is not on screen under a search)
            return self.results_grid();
        }
        match self.route() {
            Route::Timeline => Some(Which::Timeline),
            Route::Folders => self.library.folder.map(Which::Folder),
            Route::Videos if !self.library.videos.order.is_empty() => Some(Which::Videos),
            Route::Favorites if !self.library.favorites.order.is_empty() => Some(Which::Favorites),
            Route::Category(_) | Route::Person(_)
                if !self.library.category.ord.order.is_empty() =>
            {
                Some(Which::Category)
            }
            _ => None,
        }
    }

    /// All songs is on screen (the Music page's list, nothing covering it).
    pub(crate) fn songs_shown(&self) -> bool {
        self.route() == Route::Music
            && self.settings.library.music_view == MusicView::Songs
            && self.library.detail.is_none()
            && self.cds.open.is_none()
            && !self.viewer.shown
            && !self.expanded()
            && self.modal == Modal::None
            && self
                .library
                .catalog
                .as_ref()
                .is_some_and(|c| !c.songs.is_empty())
    }

    /// The Films page is on screen, nothing over it.
    fn films_shown(&self) -> bool {
        let free = !self.viewer.shown && !self.expanded() && self.modal == Modal::None;
        self.route() == Route::Films && free && !self.searching()
    }

    /// The Covers or Artists view, or an album or artist opened from them, is on screen.
    pub(crate) fn covers_shown(&self) -> bool {
        self.route() == Route::Music
            && (self.settings.library.music_view != MusicView::Songs
                || self.library.detail.is_some())
            && self.cds.open.is_none()
            && !self.viewer.shown
            && !self.expanded()
            && self.modal == Modal::None
            && !self.searching()
            && self.library.index.is_some()
    }

    /// Asks for the thumbnails of the grid on screen, or the covers of All songs' rows on screen,
    /// when what is on screen changed (AC-LIB-6, AC-SC-1).
    pub(super) fn want_thumbs(&mut self) {
        let which = self.library_grid();
        let songs = self.songs_shown().then_some((
            self.library.songs_scroll.0 as u32,
            self.window_size.height as u32,
            self.library.music_rev(self.settings.library.songs_sort),
        ));
        let width = (self.content_width() - 2.0 * crate::view::library::PAD_X).max(0.0);
        let recent: Vec<std::path::PathBuf> = self
            .recent_shown()
            .iter()
            .map(|r| std::path::PathBuf::from(&r.path))
            .collect();
        let recent_key = (
            recent.len(),
            self.recent_shown().first().map_or(0, |r| r.at),
        );
        let covers = self.covers_shown().then(|| CoversWanted {
            view: self.settings.library.music_view as u8,
            size: self.settings.library.cover_size,
            detail: self.library.detail,
            index: self.library.music_rev(Default::default()),
            scroll: (
                self.library.covers_scroll.0 as u32,
                self.library.covers_scroll.1 as u32,
            ),
            width: width as u32,
            recent: recent_key,
        });
        let (y, h, w) = which
            .and_then(|w| self.library.scroll.get(&w).copied())
            .unwrap_or((0.0, 0.0, 0.0));
        // (a film's Up next list or card is on screen: the frames round the playing film)
        let films = self.film_frames();
        // (the Films page: its posters and frames near the screen)
        let page = match self.films_shown() {
            true => self.library.film_pictures(width, self.window_size.height),
            false => Vec::new(),
        };
        let key = (
            which,
            self.library.generation,
            y as u32,
            h as u32,
            w as u32,
            (self.library.cut(), self.settings.library.layout),
            self.library.hits.rev,
            self.shape_of(which).zoom,
            songs,
            films.as_ref().map(|f| (f.0, f.1.len())),
            covers,
            // (a tile's tier follows the device scale: a move to another screen asks again)
            ((self.device_scale() * 100.0) as u32, page.clone()),
        );
        if self.wanted.as_ref() == Some(&key) {
            return;
        }
        self.wanted = Some(key);
        if let Some((_, paths)) = films {
            let paths: Vec<&std::path::Path> = paths.iter().map(|p| p.as_path()).collect();
            self.library.want_films(&paths);
            return;
        }
        if self.films_shown() {
            let side = lucidra_media::image::thumb::tier_for(300.0 * self.device_scale());
            self.library.want_pictures(page, side);
            return;
        }
        if songs.is_some() {
            self.library.want_songs_sorted(
                self.clearance().max(24.0),
                self.window_size.height,
                self.settings.library.songs_sort,
            );
            return;
        }
        if covers.is_some() {
            let recent: Vec<&std::path::Path> = recent.iter().map(|p| p.as_path()).collect();
            self.library.want_covers(
                self.settings.library.music_view,
                self.settings.library.cover_size,
                &recent,
                width,
                self.window_size.height,
            );
            return;
        }
        let fallback = self.grid_area().width;
        let shape = self.shape_of(which);
        self.library.scale = self.device_scale();
        self.library.want(which, shape, fallback);
    }

    /// The films whose frames Up next shows: (the playing film's place, the paths round it), when
    /// the film's list or its Up next card is on screen.
    fn film_frames(&self) -> Option<(usize, Vec<std::path::PathBuf>)> {
        let v = &self.video;
        let listed = self.settings.player.panel && self.current.tab == crate::current::Tab::UpNext;
        let at = v
            .list
            .at
            .filter(|_| v.covers() && (listed || v.next_card.is_some()))?;
        let near = crate::view::film_list_near();
        let from = at.saturating_sub(near);
        let to = (at + near + 1).min(v.list.entries.len());
        Some((
            at,
            v.list.entries[from..to]
                .iter()
                .map(|e| e.path.clone())
                .collect(),
        ))
    }

    /// A library grid's area until the grid reports its own: the window's width less the sidebar
    /// and the gutters, and the window's height (no smaller than the grid's).
    // ponytail: one estimate for the Timeline and a folder (the folder's is narrower, its tree
    // aside) and the sidebar counted as open; the grid's own report (iced's, while its content
    // overflows) replaces it; measure the real areas if a folder ever asks too few thumbnails.
    pub(crate) fn grid_area(&self) -> Size {
        Size::new(
            crate::view::library::grid_width(
                self.window_size.width - lucidra_kit::sidebar::WIDTH - 3.0 * 12.0 - 2.0,
                true,
            ),
            self.window_size.height,
        )
    }

    /// A message for the library; what it asks of the app (open, save) is done here.
    pub(crate) fn library_msg(&mut self, msg: library::Msg) -> Task<Message> {
        // (a year card's cover opens nothing: it zooms to that year's months)
        if let library::Msg::Open(item, _, library::From::Cover) = msg {
            return match self
                .library_grid()
                .and_then(|w| self.library.year_of(w, item))
            {
                Some(year) => self.zoom(crate::zoom::Msg::Into(year)),
                None => Task::none(),
            };
        }
        // (Ctrl+1, 2 and 3 over a disc's page)
        if let library::Msg::MusicPage(library::Music::View(_)) = msg {
            self.cds.open = None;
        }
        // (naming a person: the field takes the keyboard at once)
        if let library::Msg::People(library::people::PeopleMsg::StartName(_)) = msg {
            self.library.update_people_only(msg);
            return iced::widget::operation::focus(crate::view::people::NAME_FIELD);
        }
        if let library::Msg::Smart(m) = msg {
            let out = self.library.smart.update(m, &mut self.settings.smart);
            for cmd in out.cmds {
                self.library.send(cmd);
            }
            if out.save {
                self.remember();
            }
            return Task::none();
        }
        // (a run that ends while the window is hidden for it: nothing keeps the process now)
        let ended = matches!(
            msg,
            library::Msg::In(library::Inbox::Tag(
                lucidra_library::tagging::driver::Event::Finished { .. }
                    | lucidra_library::tagging::driver::Event::Stopped { .. }
                    | lucidra_library::tagging::driver::Event::Failed { .. }
                    | lucidra_library::tagging::driver::Event::ModelBad(_)
            ))
        );
        // (what the pill, the notices and the Storage row follow: fed after the library took it)
        let event = match &msg {
            library::Msg::In(library::Inbox::Event(
                e @ (lucidra_library::Event::Progress(_)
                | lucidra_library::Event::Idle
                | lucidra_library::Event::WriteFailed(_)
                | lucidra_library::Event::Unreadable { .. }
                | lucidra_library::Event::SidecarProgress { .. }
                | lucidra_library::Event::SidecarIdle
                | lucidra_library::Event::SidecarFailed { .. }
                | lucidra_library::Event::Roots(_)
                | lucidra_library::Event::Catalog(_)),
            )) => Some(e.clone()),
            _ => None,
        };
        let before = (self.library.cut(), self.settings.library.layout);
        let (task, mut fx) = self.library.update(msg, &mut self.settings.library);
        // (a filter or a layout change: the tiles enter again, one after another)
        if before != (self.library.cut(), self.settings.library.layout) {
            self.library.stagger.restart(self.now);
        }
        if fx.save {
            self.remember();
        }
        if fx.heart_failed {
            self.notify(crate::activity::New::info(
                crate::activity::What::HeartFailed,
            ));
        }
        let task = task.map(Message::Library);
        let status = match event {
            Some(e) => self.feed_library(e),
            None => Task::none(),
        };
        let task = if ended && self.bg.hidden && self.current_item() != Some(Item::Song) {
            Task::batch([
                task,
                self.close(self.window.unwrap_or_else(window::Id::unique)),
            ])
        } else {
            task
        };
        let open = match fx.open {
            Some(library::Open::Photos(files, at)) => {
                let size = self.window_size;
                let cover = fx.cover.take();
                self.viewer
                    .open_list(files, at, size, cover)
                    .map(Message::Viewer)
            }
            Some(library::Open::Video(path)) => self.open_video(path),
            // (a film closes first, one media at a time, AC-FP-1; the list replaces the queue,
            // AC-UXF-6)
            Some(library::Open::Music(paths)) => {
                let mut tasks = Vec::new();
                if self.video.shown {
                    tasks.push(self.video_msg(video::Msg::Close));
                }
                tasks.push(self.player_msg(player::Msg::PlayList(paths)));
                Task::batch(tasks)
            }
            None => Task::none(),
        };
        Task::batch([task, status, open])
    }
}
