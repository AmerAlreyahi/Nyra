// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page's state (docs/specs/music-views.md): the groupings of the catalog (made once
//! per catalog on a worker thread, AC-MV-6), the open album or artist, the Covers view's scroll,
//! the messages that change them and the requests for the covers on screen. What is remembered
//! (the view, the cover size, the sort) lives in `settings::Library`.
use lucidra_core::music_view::{self, MusicView, SongCol};
use lucidra_core::zoom::Zoom;
use lucidra_library::albums::{MusicIndex, Order};

use super::music_layout::{self as lay, Geo, Plan};
use super::*;

/// What the Music page has open: an album's songs, or an artist's albums and songs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Album(u32),
    Artist(u32),
}

/// A message of the Music page.
#[derive(Debug, Clone, Copy)]
pub enum Music {
    /// The pill, Ctrl+1 / 2 / 3.
    View(MusicView),
    /// A tile was clicked.
    Open(Detail),
    /// Back from an album or an artist.
    Close,
    /// Play the songs of the album or artist from its `k`-th (the badge on a tile: the first).
    PlayFrom(Detail, u32),
    /// A song list header was clicked.
    Sort(SongCol),
    /// The Size slider.
    Size(Zoom),
    /// Ctrl + wheel over the covers.
    Wheel(lucidra_kit::zoom_input::Zoomed),
    /// The Covers or Artists page scrolled: offset and viewport height.
    Scrolled(f32, f32),
    /// An open album's or artist's page scrolled.
    DetailScrolled(f32, f32),
}

/// The Music page's scroll areas (one per view: a view starts at its top).
pub const COVERS_ID: &str = "library-covers";
pub const ARTISTS_ID: &str = "library-artists";
pub const DETAIL_ID: &str = "library-music-detail";

fn top(id: &'static str) -> Task<Msg> {
    iced::widget::operation::scroll_to(
        id,
        iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
    )
}

impl Library {
    /// Groups the new catalog's songs: on a worker thread in the app (the old groups stay until
    /// the new ones come), at once where there is no thread to ask (tests, goldens).
    pub(super) fn make_music(&mut self, cat: &Arc<Catalog>) {
        if cat.songs.is_empty() {
            self.music = None;
            self.detail = None;
            return;
        }
        let Some(to) = self.to_app.clone() else {
            self.music = Some(Arc::new(MusicIndex::of(cat)));
            return;
        };
        let (cat, generation) = (cat.clone(), self.generation);
        let _ = std::thread::Builder::new()
            .name("lucidra-music".into())
            .spawn(move || {
                let _ = to.unbounded_send(Inbox::Music(generation, Arc::new(MusicIndex::of(&cat))));
            });
    }

    /// The groups made for catalog `generation` came; a newer catalog's are on their way.
    pub(super) fn music_made(&mut self, generation: u64, index: Arc<MusicIndex>) {
        if generation != self.generation {
            return;
        }
        self.music = Some(index);
        // (an album or artist that is no longer there closes)
        if self.detail.is_some_and(|d| !self.has(d)) {
            self.detail = None;
        }
    }

    fn has(&self, d: Detail) -> bool {
        self.music.as_ref().is_some_and(|m| match d {
            Detail::Album(a) => (a as usize) < m.albums.len(),
            Detail::Artist(a) => (a as usize) < m.artists.len(),
        })
    }

    pub(super) fn music_update(
        &mut self,
        msg: Music,
        settings: &mut settings::Library,
        fx: &mut Effects,
    ) -> Task<Msg> {
        match msg {
            Music::View(v) => {
                self.detail = None;
                self.covers_scroll = (0.0, self.covers_scroll.1);
                if settings.music_view != v {
                    settings.music_view = v;
                    fx.save = true;
                }
                Task::batch([top(COVERS_ID), top(ARTISTS_ID), top(SONGS_ID)])
            }
            Music::Open(d) if self.has(d) => {
                self.detail = Some(d);
                self.detail_scroll = (0.0, self.detail_scroll.1);
                top(DETAIL_ID)
            }
            Music::Open(_) => Task::none(),
            Music::Close => {
                self.detail = None;
                Task::none()
            }
            Music::PlayFrom(d, k) => {
                fx.open = self.detail_songs(d, k).map(Open::Music);
                Task::none()
            }
            Music::Sort(col) => {
                settings.songs_sort = settings.songs_sort.click(col);
                fx.save = true;
                top(SONGS_ID)
            }
            Music::Size(z) => {
                self.set_cover_size(z, settings, fx);
                Task::none()
            }
            Music::Wheel(z) => {
                let mut to = music_view::cover_size(settings.cover_size);
                for _ in 0..z.steps.unsigned_abs() {
                    to = match z.steps > 0 {
                        true => to.bigger(),
                        false => to.smaller(),
                    };
                }
                self.set_cover_size(to, settings, fx);
                Task::none()
            }
            Music::Scrolled(y, h) => {
                self.covers_scroll = (y, h);
                Task::none()
            }
            Music::DetailScrolled(y, h) => {
                self.detail_scroll = (y, h);
                Task::none()
            }
        }
    }

    fn set_cover_size(&mut self, z: Zoom, settings: &mut settings::Library, fx: &mut Effects) {
        let z = music_view::cover_size(z);
        if settings.cover_size != z {
            settings.cover_size = z;
            fx.save = true;
        }
    }

    /// The song of position `pos` in the song list sorted by `sort`: its index in
    /// `Catalog::songs`. (Until the groups are made the list is in the catalog's order.)
    pub fn song_at(&self, sort: music_view::SongsSort, pos: usize) -> Option<usize> {
        let n = self.catalog.as_ref()?.songs.len();
        let p = match sort.desc {
            true => n.checked_sub(1 + pos)?,
            false if pos < n => pos,
            false => return None,
        };
        let order = match sort.col {
            Some(SongCol::Title) => Some(Order::Title),
            Some(SongCol::Album) => Some(Order::Album),
            Some(SongCol::Time) => Some(Order::Time),
            _ => None,
        };
        match (order, &self.music) {
            (Some(o), Some(m)) if m.order(o).len() == n => m.order(o).get(p).map(|&i| i as usize),
            _ => Some(p),
        }
    }

    /// The paths of album or artist `d`'s songs from its `k`-th, for the player's queue.
    // ponytail: at most SONGS_QUEUED songs are queued, as All songs does.
    fn detail_songs(&self, d: Detail, k: u32) -> Option<Vec<PathBuf>> {
        let cat = self.catalog.as_ref()?;
        Some(
            self.detail_list(d)?
                .get(k as usize..)?
                .iter()
                .take(SONGS_QUEUED)
                .filter_map(|&(_, s)| cat.songs.get(s as usize).and_then(|s| cat.path(s.item)))
                .collect(),
        )
    }

    /// The songs of an album, or of an artist (its albums in order, each album's songs in its
    /// own): (album, index into `Catalog::songs`).
    pub fn detail_list(&self, d: Detail) -> Option<Vec<(u32, u32)>> {
        let m = self.music.as_ref()?;
        let cat = self.catalog.as_ref()?;
        match d {
            Detail::Album(a) => Some(
                m.albums
                    .get(a as usize)?
                    .songs
                    .iter()
                    .map(|&s| (a, s))
                    .collect(),
            ),
            Detail::Artist(a) => {
                let artist = m.artists.get(a as usize)?;
                let name = artist.name.to_lowercase();
                let of_artist = |s: &u32| {
                    cat.songs
                        .get(*s as usize)
                        .is_some_and(|s| s.artist.as_deref().unwrap_or("").to_lowercase() == name)
                };
                Some(
                    artist
                        .albums
                        .iter()
                        .filter_map(|&al| m.albums.get(al as usize).map(|x| (al, x)))
                        .flat_map(|(al, x)| {
                            x.songs
                                .iter()
                                .filter(|s| of_artist(s))
                                .map(move |&s| (al, s))
                        })
                        .collect(),
                )
            }
        }
    }

    /// The covers of what the Music page shows now: asks for them (the tiles on screen first),
    /// cancels what left the screen (AC-MV-6). `width` is the page's content width, `recent`
    /// whether the Recently played shelf is there.
    pub fn want_covers(
        &mut self,
        view: MusicView,
        size: Zoom,
        recent: bool,
        width: f32,
        window_h: f32,
    ) {
        let (Some(cat), Some(cache), Some(m)) =
            (self.catalog.clone(), self.cache.clone(), self.music.clone())
        else {
            return;
        };
        let cover = |a: u32| m.cover(&cat, a);
        let (y, h) = (self.covers_scroll.0, self.covers_scroll.1.max(window_h));
        // (on screen first, then the screen above and below it)
        let (mut on, mut near): (Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new());
        match (self.detail, view) {
            (Some(Detail::Album(a)), _) => on.extend(cover(a)),
            (Some(Detail::Artist(a)), _) => {
                let albums = m.artists.get(a as usize).map_or(&[][..], |a| &a.albums[..]);
                on.extend(albums.iter().filter_map(|&al| cover(al)));
            }
            (None, MusicView::Covers) => {
                let plan = self.plan(width, size, recent);
                if plan.shelves_seen(y, h) {
                    let bucket = if y < plan.grid_top() {
                        &mut on
                    } else {
                        &mut near
                    };
                    bucket.extend(m.added.iter().take(plan.geo.cols).filter_map(|&a| cover(a)));
                }
                let n = m.albums.len();
                let w = plan.grid(y, h, n);
                for at in plan.geo.tiles(w.built.clone(), n) {
                    let bucket = if w.seen.contains(&(at / plan.geo.cols)) {
                        &mut on
                    } else {
                        &mut near
                    };
                    bucket.extend(cover(at as u32));
                }
            }
            (None, MusicView::Artists) => {
                let geo = Geo::of(width, lay::ARTIST);
                let n = m.artists.len();
                let w = super::songs::rows(geo.pitch(), y - lay::HEAD, h, geo.rows(n));
                for at in geo.tiles(w.built.clone(), n) {
                    let bucket = if w.seen.contains(&(at / geo.cols)) {
                        &mut on
                    } else {
                        &mut near
                    };
                    bucket.extend(m.artists[at].albums.first().and_then(|&a| cover(a)));
                }
            }
            (None, MusicView::Songs) => return,
        }
        let seen = on.len();
        on.extend(near);
        self.ask(&cat, cache, on, 0..seen, None);
    }

    /// The Covers view's vertical plan at `width` and cover `size`; `recent`: the Recently
    /// played shelf is there.
    pub fn plan(&self, width: f32, size: Zoom, recent: bool) -> Plan {
        let added = self.music.as_ref().is_some_and(|m| !m.albums.is_empty());
        Plan {
            geo: Geo::of(width, size),
            shelves: usize::from(recent) + usize::from(added),
        }
    }
}

#[cfg(test)]
#[path = "music_tests.rs"]
mod tests;
