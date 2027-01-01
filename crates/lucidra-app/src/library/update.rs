// SPDX-License-Identifier: GPL-3.0-or-later
//! `update`: the library's messages, opening an item and the jump steps.

use super::*;

impl Library {
    pub fn update(&mut self, msg: Msg, settings: &mut settings::Library) -> (Task<Msg>, Effects) {
        let mut fx = Effects::default();
        let task = match msg {
            Msg::In(Inbox::Event(Event::Found(f))) => self.found(f),
            Msg::In(Inbox::Event(Event::Category {
                generation,
                id,
                items,
                complete,
                failed,
            })) => {
                self.category_found(generation, id, items, complete, failed);
                Task::none()
            }
            Msg::In(Inbox::Event(e)) => {
                self.event(e);
                Task::none()
            }
            Msg::In(Inbox::People(generation, list)) => {
                self.people_loaded(generation, list);
                Task::none()
            }
            Msg::In(Inbox::Categories(read)) => {
                self.categories_loaded(read);
                Task::none()
            }
            Msg::In(Inbox::Person(generation, _, page)) => {
                self.person_loaded(generation, page);
                Task::none()
            }
            Msg::In(Inbox::Tag(e)) => {
                // (a run that ended wrote tags the catalog is not loaded again for)
                use lucidra_library::tagging::driver::Event as E;
                if matches!(e, E::Finished { .. } | E::Stopped { .. }) {
                    self.load_categories();
                }
                self.smart.on_tag(e);
                Task::none()
            }
            Msg::In(Inbox::Download(d)) => {
                self.smart.on_download(d);
                Task::none()
            }
            // (routed by the app: it needs the settings; see `State::library_msg`)
            Msg::Smart(_) => Task::none(),
            Msg::Patched(made_at, cat) => {
                if let (Some(cat), true) = (cat, made_at == self.generation) {
                    self.set_catalog(cat);
                }
                Task::none()
            }
            Msg::In(Inbox::Thumb(id, rgba, final_, wrote)) => {
                self.thumb(id, rgba, final_, wrote, settings.cache_bytes());
                Task::none()
            }
            Msg::In(Inbox::Sharp(id, tier, rgba, wrote)) => {
                self.sharp(id, tier, rgba, wrote, settings.cache_bytes());
                Task::none()
            }
            Msg::In(Inbox::Row(id, rgba, wrote)) => {
                self.row(id, rgba, wrote, settings.cache_bytes());
                Task::none()
            }
            Msg::Frame(now) => {
                self.tick(now);
                self.step_jump(now)
            }
            Msg::In(Inbox::CacheUsed(n)) => {
                self.cache_used = Some(n);
                Task::none()
            }
            Msg::Scrolled(which, y, h, w) => {
                self.scroll.insert(which, (y, h, w));
                self.last_scrolled = Some((which, y));
                // the user took the wheel (or a key) mid-glide: the glide lets go
                if self.jump.as_ref().is_some_and(|j| !j.near(y)) {
                    self.jump = None;
                }
                Task::none()
            }
            Msg::Filter(f) => {
                if self.filter != f {
                    self.filter = f;
                    self.reorder();
                    self.scroll.remove(&Which::Timeline);
                    return (to_top(), fx);
                }
                Task::none()
            }
            Msg::Films(m) => self.film_msg(m, &mut fx),
            Msg::Origin(Shelf::Media, o) => {
                if self.set_origin(o) {
                    let top = |id| {
                        let zero = iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 };
                        iced::widget::operation::scroll_to(id, zero)
                    };
                    return (
                        Task::batch([TIMELINE_ID, VIDEOS_ID, FAVORITES_ID].map(top)),
                        fx,
                    );
                }
                Task::none()
            }
            Msg::Origin(Shelf::Music, o) => {
                let cat = self.catalog.clone();
                (self
                    .music
                    .update(crate::music_filter::Msg::Origin(o), cat.as_ref()))
                .map(Msg::Music)
            }
            Msg::People(m) => {
                self.people_msg(m);
                Task::none()
            }
            Msg::PeopleScrolled(y, h) => {
                self.people.scroll = (y, h);
                Task::none()
            }
            Msg::CategoryFilter(f) => {
                if self.category.filter != f {
                    self.category.filter = f;
                    self.rebuild_category();
                    self.scroll.remove(&Which::Category);
                    return (
                        iced::widget::operation::scroll_to(
                            CATEGORY_ID,
                            iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                        ),
                        fx,
                    );
                }
                Task::none()
            }
            Msg::Sort(page, sort) => {
                match page {
                    SortPage::Timeline => settings.timeline_sort = sort,
                    SortPage::Videos => settings.videos_sort = sort,
                    SortPage::Folders => settings.folders_sort = sort,
                }
                fx.save = true;
                if self.set_sort(page, sort) {
                    let zero = iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 };
                    let id = match page {
                        SortPage::Timeline => TIMELINE_ID,
                        SortPage::Videos => VIDEOS_ID,
                        SortPage::Folders => FOLDER_ID,
                    };
                    return (iced::widget::operation::scroll_to(id, zero), fx);
                }
                Task::none()
            }
            Msg::Layout(l) => {
                settings.layout = l;
                fx.save = true;
                Task::none()
            }
            Msg::Open(item, id, from) => {
                fx.open = self.resolve(item, &id).and_then(|i| self.open(i, from));
                if let (Some(Open::Photos(..)), Some(Thumb::Picture { handle, w, h, .. })) =
                    (&fx.open, self.thumbs.peek(&id))
                {
                    fx.cover = Some(Cover {
                        handle: handle.clone(),
                        w: *w,
                        h: *h,
                    });
                }
                Task::none()
            }
            Msg::Favorite(id, on) => self.favorite(id, on),
            Msg::Hearted(ids, on, true) => self.mark(&ids, on),
            Msg::Hearted(..) => {
                fx.heart_failed = true;
                Task::none()
            }
            Msg::Jump(y) => {
                // the offset glides to the date; at once where nothing animates
                use lucidra_kit::motion::Moving;
                let now = Instant::now();
                let from = self.last_scrolled.map_or(y, |(_, at)| at);
                let jump = Jump::new(from, y, now);
                if !jump.glide.moving(now) {
                    self.jump = None;
                    return (scroll_both(y), fx);
                }
                self.jump = Some(jump);
                Task::none()
            }
            Msg::Scrub(y) => {
                self.jump = None;
                scroll_both(y)
            }
            Msg::PickFolder => pick_folder(),
            Msg::Picked(Some(p)) | Msg::Add(p) => {
                self.refusal = None;
                self.send(Cmd::AddRoot(p));
                Task::none()
            }
            Msg::Picked(None) => Task::none(),
            Msg::Remove(id) => {
                self.refusal = None;
                self.send(Cmd::RemoveRoot(id));
                Task::none()
            }
            Msg::Rescan(id) => {
                self.send(Cmd::Rescan(Some(id)));
                Task::none()
            }
            Msg::SkipHidden(on) => {
                settings.skip_hidden = on;
                fx.save = true;
                self.send(Cmd::SkipHidden(on));
                Task::none()
            }
            Msg::SetXmp(on) => {
                self.send(Cmd::SetXmp(on));
                Task::none()
            }
            Msg::CacheSize(gb) => {
                if settings::Library::CACHE_GB.contains(&gb) {
                    settings.thumb_cache_gb = gb;
                    fx.save = true;
                    if let (Some(dir), Some(to)) = (&self.cache, &self.to_app) {
                        trim_later(dir.clone(), settings.cache_bytes(), to.clone());
                    }
                }
                Task::none()
            }
            Msg::ClearCache => {
                if let (Some(dir), Some(to)) = (&self.cache, &self.to_app) {
                    let (dir, to) = (dir.clone(), to.clone());
                    let _ = std::thread::Builder::new()
                        .name("lucidra-cache-clear".into())
                        .spawn(move || {
                            thumbs::clear(&dir);
                            let _ = to.unbounded_send(Inbox::CacheUsed(0));
                        });
                }
                // (the textures on screen stay; new ones are made again from the files)
                Task::none()
            }
            Msg::Select(d) => {
                self.folder = Some(d);
                if let Some(cat) = self.catalog.clone() {
                    self.sort_folder(&cat);
                }
                let mut at = d;
                // the chosen folder's parents open in the tree
                while let Some(p) = self
                    .catalog
                    .as_ref()
                    .and_then(|c| c.dirs.get(at as usize))
                    .and_then(|x| x.parent)
                {
                    self.open_dirs.insert(p);
                    at = p;
                }
                self.scroll.remove(&Which::Folder(d));
                Task::none()
            }
            Msg::Toggle(d) => {
                let open = !self.open_dirs.remove(&d);
                if open {
                    self.open_dirs.insert(d);
                }
                let now = Instant::now();
                let was = !open;
                self.tree_x
                    .entry(d)
                    .or_insert_with(|| lucidra_kit::anim::Expand::new(was, now))
                    .set(open, now);
                Task::none()
            }
            Msg::In(Inbox::Found(mut found)) => {
                found.retain(|f| !self.declined.contains(&f.path));
                // (only folders under the home folder start ticked)
                self.unticked
                    .extend(found.iter().filter(|f| !f.ticked).map(|f| f.path.clone()));
                self.found = found;
                Task::none()
            }
            Msg::FoundToggle(path) => {
                if !self.unticked.remove(&path) {
                    self.unticked.insert(path);
                }
                Task::none()
            }
            Msg::AddFound(kind) => {
                let offered = self.offered(kind);
                self.refusal = None;
                for path in offered.into_iter().filter(|p| !self.unticked.contains(p)) {
                    self.found.retain(|f| f.path != path);
                    self.send(Cmd::AddRoot(path));
                }
                Task::none()
            }
            Msg::MusicPage(m) => self.music_update(m, settings, &mut fx),
            Msg::In(Inbox::Music(generation, index)) => {
                self.music_made(generation, index);
                Task::none()
            }
            Msg::SongsScrolled(y, h) => {
                self.songs_scroll = (y, h);
                Task::none()
            }
            Msg::PlaySong(at, id) => {
                fx.open = self
                    .songs_from(at, &id, settings.songs_sort)
                    .map(Open::Music);
                Task::none()
            }
            Msg::Music(m) => {
                use crate::music_filter::{Field, Msg as Filter};
                let had = self.music.filter.of(Field::Playlist).next().is_some();
                let ticks = matches!(
                    m,
                    Filter::Toggle(Field::Playlist, _) | Filter::Pick(Field::Playlist, _)
                );
                let task = self.music.update(m, self.catalog.as_ref());
                let task = self.music_rewound(task);
                // (a playlist opens as the list it is, in its own order)
                if !ticks || had {
                    return (task, fx);
                }
                settings.songs_sort = Default::default();
                fx.save = true;
                let songs = Music::View(lucidra_core::music_view::MusicView::Songs);
                Task::batch([task, self.music_update(songs, settings, &mut fx)])
            }
        };
        // (a new catalog renumbers the songs: the filter asks again)
        let task = match std::mem::take(&mut self.music_stale) {
            true if self.catalog.is_some() => Task::batch([
                task,
                self.music.refresh(self.catalog.as_ref()).map(Msg::Music),
            ]),
            _ => task,
        };
        (task, fx)
    }

    pub(super) fn event(&mut self, e: Event) {
        match e {
            Event::Opened(Ok(None)) => {}
            Event::Opened(Ok(Some(_))) => {
                self.notice = Some(crate::i18n::s().l_catalog_replaced.to_string());
            }
            Event::Opened(Err(why)) => {
                self.notice = Some(crate::i18n::fmt(crate::i18n::s().l_catalog_failed, &[&why]));
                // the library is off this run: no root, the empty state
                self.set_catalog(Arc::new(Catalog::default()));
            }
            Event::InUse => {
                self.notice = Some(crate::i18n::s().l_in_use.to_string());
                self.set_catalog(Arc::new(Catalog::default()));
            }
            // (the Activity model says it: an Error notice and a stopped run, `activity::feed`)
            Event::WriteFailed(_) => {}
            Event::Catalog(c) => {
                let first = self.catalog.is_none();
                self.set_catalog(c);
                self.load_categories();
                if first {
                    self.look_for_folders();
                }
                // no scan running: the old catalog and the scan's buffers are freed; give the
                // memory back to the system (glibc keeps it otherwise; docs/perf.md), off the UI
                // thread
                if self.progress.is_none() {
                    let _ = std::thread::Builder::new()
                        .name("lucidra-trim".into())
                        .spawn(lucidra_player::trim_heap);
                }
                // the incremental rescan on start (PLAN Phase 3), once the grid can show
                if first {
                    self.send(Cmd::Rescan(None));
                }
            }
            Event::Roots(states) => self.states = states.into_iter().collect(),
            Event::Progress(p) => self.progress = Some(p),
            Event::Idle => {
                self.progress = None;
                self.idles += 1;
                // (the scan is done: what it found is tagged now, AC-TAG-6a)
                self.smart.on_scan_idle();
            }
            Event::Trash(sum) => self.trash_summary = sum,
            Event::TrashRows(g, rows) => self.trash_rows = Some((g, rows)),
            Event::SmartRoots(off) => self.smart.set_roots_off(off),
            // (the Activity model's: `activity::feed`)
            Event::Unreadable { .. } => {}
            // (the People pages read the catalog when they open, and again here)
            Event::People(counts) => {
                self.smart.face_counts = counts;
                // (the People page and the sidebar's count read again: on a thread of their own)
                if self.smart.cfg.faces {
                    self.open_people(self.people.hidden);
                }
            }
            Event::Refused(r) => self.refusal = Some(r),
            // (the sidecar pass is the Activity model's: `activity::feed`)
            Event::SidecarProgress { .. } | Event::SidecarIdle | Event::SidecarFailed { .. } => {}
            Event::TaggedPhotos(n) => self.tagged_photos = n,
            // (answered in `update`: it may scroll)
            Event::Found(_) | Event::Category { .. } => {}
            Event::PeopleDone(d) => self.people_done(d),
        }
    }

    /// The item `item` was when its view was built: the same index if it still holds asset `id`,
    /// else the item that does (the catalog reloaded meanwhile); `None` once it is gone.
    pub(super) fn resolve(&self, item: u32, id: &Id) -> Option<u32> {
        let cat = self.catalog.as_ref()?;
        if cat.items.get(item as usize).is_some_and(|it| it.id == *id) {
            return Some(item);
        }
        cat.items
            .iter()
            .position(|it| it.id == *id)
            .map(|i| i as u32)
    }

    /// What opening `item` means.
    pub(super) fn open(&self, item: u32, from: From) -> Option<Open> {
        if from == From::Cover {
            return None;
        }
        let cat = self.catalog.as_ref()?;
        let it = cat.items.get(item as usize)?;
        let path = cat.path(item)?;
        match it.kind {
            Kind::Video => Some(Open::Video(path)),
            Kind::Audio => {
                // the folder's music in its order, or a search's matches, from this song
                let seq: &[u32] = match from {
                    From::Search => &self.hits.ord.order,
                    From::Favorites => &self.favorites.order,
                    From::Category => &self.category.ord.order,
                    _ => self.items_of(Which::Folder(it.dir)),
                };
                let songs: Vec<u32> = seq
                    .iter()
                    .copied()
                    .filter(|&i| cat.items[i as usize].kind == Kind::Audio)
                    .collect();
                let at = songs.iter().position(|&i| i == item).unwrap_or(0);
                Some(Open::Music(
                    songs[at..].iter().filter_map(|&i| cat.path(i)).collect(),
                ))
            }
            Kind::Image => {
                let seq: &[u32] = match from {
                    From::Timeline => &self.order,
                    From::Search => &self.hits.ord.order,
                    From::Favorites => &self.favorites.order,
                    From::Category => &self.category.ord.order,
                    From::Folder | From::Cover => self.items_of(Which::Folder(it.dir)),
                };
                let photos: Vec<u32> = seq
                    .iter()
                    .copied()
                    .filter(|&i| cat.items[i as usize].kind == Kind::Image)
                    .collect();
                let at = photos.iter().position(|&i| i == item).unwrap_or(0);
                // ponytail: the Viewer gets the ±500 photos around this one (its list is paths);
                // give it a lazy sequence over the whole order when people step that far.
                let lo = at.saturating_sub(VIEWER_SPAN);
                let hi = (at + VIEWER_SPAN + 1).min(photos.len());
                let paths: Vec<PathBuf> =
                    photos[lo..hi].iter().filter_map(|&i| cat.path(i)).collect();
                Some(Open::Photos(paths, at - lo))
            }
        }
    }

    /// A frame of the fade clock: the finished ones leave the list.
    /// One frame of a jump to a date: the grid scrolled to where the glide is now (and exactly to
    /// its end).
    pub(super) fn step_jump(&mut self, now: Instant) -> Task<Msg> {
        use lucidra_kit::motion::Moving;
        let Some(j) = self.jump.as_mut() else {
            return Task::none();
        };
        let (y, moving) = (j.glide.get(0, now).max(0.0), j.glide.moving(now));
        let y = if moving { y } else { j.glide.target()[0] };
        j.sent(y);
        if !moving {
            self.jump = None;
        }
        scroll_both(y)
    }
}
