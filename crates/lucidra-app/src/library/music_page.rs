// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page's state (docs/specs/music-views.md): the groupings of the catalog (made once
//! per catalog on a worker thread, AC-MV-6), the open album or artist, the Covers view's scroll,
//! the messages that change them and the requests for the covers on screen. What is remembered
//! (the view, the cover size, the sort) lives in `settings::Library`.
use std::path::Path;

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

/// The albums and artists the Music page shows under the filter.
#[derive(Debug, Default)]
pub struct Visible {
    /// Indices into the groups' albums, in their order.
    pub albums: Vec<u32>,
    /// The same, newest first.
    pub added: Vec<u32>,
    /// (index into the groups' artists, songs shown), in their order.
    pub artists: Vec<(u32, u32)>,
}

enum Base<'a> {
    Shown(crate::music_filter::Shown<'a>),
    Order(&'a [u32]),
    /// A playlist's order, and how many songs there are: one that a newer catalog left behind is skipped.
    List(&'a [u32], usize),
    Cached(Rc<[u32]>),
}

/// The song list of the Songs view: row `k` is song `song(k)` (an index into `Catalog::songs`).
pub struct Rows<'a> {
    base: Base<'a>,
    desc: bool,
}

impl Rows<'_> {
    pub fn len(&self) -> usize {
        match &self.base {
            Base::Shown(s) => s.len(),
            Base::Order(o) | Base::List(o, _) => o.len(),
            Base::Cached(c) => c.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn song(&self, k: usize) -> Option<usize> {
        let k = match self.desc {
            true => self.len().checked_sub(1 + k)?,
            false => k,
        };
        match &self.base {
            Base::Shown(s) => s.song(k),
            Base::Order(o) => o.get(k).map(|&i| i as usize),
            Base::List(o, all) => o.get(k).map(|&i| i as usize).filter(|i| i < all),
            Base::Cached(c) => c.get(k).map(|&i| i as usize),
        }
    }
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
    /// The "Title · Artist" header: title up, title down, artist up, artist down.
    SortWords,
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
            self.index = None;
            self.detail = None;
            return;
        }
        let Some(to) = self.to_app.clone() else {
            self.index = Some(Arc::new(MusicIndex::of(cat)));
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
        self.index = Some(index);
        // (an album or artist that is no longer there closes)
        if self.detail.is_some_and(|d| !self.has(d)) {
            self.detail = None;
        }
    }

    fn has(&self, d: Detail) -> bool {
        self.index.as_ref().is_some_and(|m| match d {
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
            Music::SortWords => {
                settings.songs_sort = settings.songs_sort.cycle_words();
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

    /// The song list the Songs view shows and plays: the filter's songs (every one without a
    /// filter), sorted by `sort` (the library's own order by default).
    pub fn rows(&self, sort: music_view::SongsSort) -> Rows<'_> {
        let shown = self.music_shown();
        let order = match (sort.col, &self.index) {
            (Some(c), Some(m)) if c != SongCol::Artist => {
                let o = m.order(match c {
                    SongCol::Title => Order::Title,
                    SongCol::Album => Order::Album,
                    _ => Order::Time,
                });
                (o.len() == self.catalog.as_ref().map_or(0, |c| c.songs.len())).then_some(o)
            }
            // (a playlist's own order, when no column was asked for)
            (None, _) => {
                let hits = self.music.hits.as_ref();
                if let Some(o) = hits.and_then(|a| a.order.as_deref()) {
                    return Rows {
                        base: Base::List(o, self.catalog.as_ref().map_or(0, |c| c.songs.len())),
                        desc: false,
                    };
                }
                None
            }
            _ => None,
        };
        let base = match (order, shown.filtered()) {
            (None, _) => Base::Shown(shown),
            (Some(o), false) => Base::Order(o),
            (Some(o), true) => {
                let key = (self.generation, self.hits_id(), sort.col);
                let mut cache = self.rows_cache.borrow_mut();
                if cache.as_ref().is_none_or(|(k, _)| *k != key) {
                    let on: Rc<[u32]> = o
                        .iter()
                        .copied()
                        .filter(|&s| shown.row_of(s as usize).is_some())
                        .collect();
                    *cache = Some((key, on));
                }
                Base::Cached(cache.as_ref().map(|(_, r)| r.clone()).unwrap_or_default())
            }
        };
        Rows {
            base,
            desc: sort.desc,
        }
    }

    /// The position in the song list (`rows`) of song `pos`: its index in `Catalog::songs`.
    pub fn song_at(&self, sort: music_view::SongsSort, pos: usize) -> Option<usize> {
        self.rows(sort).song(pos)
    }

    /// A number that changes when the Music page's lists do: the filter's answer, the groups and
    /// the sort (what the covers on screen were asked for is asked again when it does).
    pub fn music_rev(&self, sort: music_view::SongsSort) -> usize {
        let col = sort.col.map_or(0, |c| c as usize + 1);
        self.hits_id() ^ (col << 1 | usize::from(sort.desc)).rotate_left(40)
    }

    /// Which filter answer and groups the cached lists were made from.
    fn hits_id(&self) -> usize {
        self.music
            .hits
            .as_ref()
            .map_or(0, |a| Arc::as_ptr(a) as usize)
            ^ self
                .index
                .as_ref()
                .map_or(0, |g| Arc::as_ptr(g) as usize)
                .rotate_left(7)
    }

    /// The albums and artists that have a song the filter shows (all of them without a filter).
    pub fn visible(&self) -> Rc<Visible> {
        let (Some(m), Some(cat)) = (&self.index, &self.catalog) else {
            return Rc::default();
        };
        let key = (self.generation, self.hits_id());
        if let Some((k, v)) = &*self.visible_cache.borrow()
            && *k == key
        {
            return v.clone();
        }
        let shown = self.music_shown();
        let v = Rc::new(match shown.filtered() {
            false => Visible {
                albums: (0..m.albums.len() as u32).collect(),
                added: m.added.clone(),
                artists: m
                    .artists
                    .iter()
                    .enumerate()
                    .map(|(i, a)| (i as u32, a.songs))
                    .collect(),
            },
            true => {
                let has = |s: &u32| shown.row_of(*s as usize).is_some();
                let on: Vec<bool> = m.albums.iter().map(|a| a.songs.iter().any(has)).collect();
                let same = |a: Option<&str>, b: &str| {
                    let a = a.unwrap_or("");
                    a == b || a.to_lowercase() == b.to_lowercase()
                };
                Visible {
                    albums: (0..on.len() as u32).filter(|&a| on[a as usize]).collect(),
                    added: m
                        .added
                        .iter()
                        .copied()
                        .filter(|&a| on[a as usize])
                        .collect(),
                    artists: m
                        .artists
                        .iter()
                        .enumerate()
                        .filter_map(|(i, ar)| {
                            let n = ar
                                .albums
                                .iter()
                                .filter_map(|&al| m.albums.get(al as usize))
                                .flat_map(|al| al.songs.iter().filter(|s| has(s)))
                                .filter(|&&s| {
                                    cat.songs
                                        .get(s as usize)
                                        .is_some_and(|x| same(x.artist.as_deref(), &ar.name))
                                })
                                .count();
                            (n > 0).then_some((i as u32, n as u32))
                        })
                        .collect(),
                }
            }
        });
        *self.visible_cache.borrow_mut() = Some((key, v.clone()));
        v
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
        let m = self.index.as_ref()?;
        let cat = self.catalog.as_ref()?;
        let shown = self.music_shown();
        match d {
            Detail::Album(a) => Some(
                m.albums
                    .get(a as usize)?
                    .songs
                    .iter()
                    .filter(|&&s| shown.row_of(s as usize).is_some())
                    .map(|&s| (a, s))
                    .collect(),
            ),
            Detail::Artist(a) => {
                let artist = m.artists.get(a as usize)?;
                let name = artist.name.to_lowercase();
                let of_artist = |s: &u32| {
                    shown.row_of(*s as usize).is_some()
                        && cat.songs.get(*s as usize).is_some_and(|s| {
                            s.artist.as_deref().unwrap_or("").to_lowercase() == name
                        })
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

    /// The covers of what the Music page shows now: asks for them (the tiles on screen first, each
    /// at the tier that covers it in device pixels, AC-TT-1), cancels what left the screen
    /// (AC-MV-6). `width` is the page's content width, `recent` the songs on the Recently played
    /// shelf, newest first (none: no shelf); those in the library are asked at the tile's size like
    /// the albums (their row picture is too small for a tile).
    pub fn want_covers(
        &mut self,
        view: MusicView,
        size: Zoom,
        recent: &[&Path],
        width: f32,
        window_h: f32,
    ) {
        let (Some(cat), Some(cache), Some(m)) =
            (self.catalog.clone(), self.cache.clone(), self.index.clone())
        else {
            return;
        };
        let vis = self.visible();
        let cover = |a: u32| m.cover(&cat, a);
        // (the cards of the CDs that are in stand above either view's own head)
        let y = self.covers_scroll.0 - crate::view::drive::height(self.cds);
        let h = self.covers_scroll.1.max(window_h);
        // (on screen first, then the screen above and below it)
        let (mut on, mut near): (Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new());
        let tile;
        match (self.detail, view) {
            (Some(Detail::Album(a)), _) => {
                tile = DETAIL_TILE;
                on.extend(cover(a));
            }
            (Some(Detail::Artist(a)), _) => {
                tile = Geo::of(width, lay::ARTIST).tile;
                let albums = m.artists.get(a as usize).map_or(&[][..], |a| &a.albums[..]);
                on.extend(
                    albums
                        .iter()
                        .filter(|al| vis.albums.binary_search(al).is_ok())
                        .filter_map(|&al| cover(al)),
                );
            }
            (None, MusicView::Covers) => {
                let plan = self.plan(width, size, !recent.is_empty());
                tile = plan.geo.tile;
                if plan.shelves_seen(y, h) {
                    let bucket = if y < plan.grid_top() {
                        &mut on
                    } else {
                        &mut near
                    };
                    bucket.extend(
                        recent
                            .iter()
                            .take(plan.geo.cols)
                            .filter_map(|p| cat.find(p)),
                    );
                    bucket.extend(
                        vis.added
                            .iter()
                            .take(plan.geo.cols)
                            .filter_map(|&a| cover(a)),
                    );
                }
                let n = vis.albums.len();
                let w = plan.grid(y, h, n);
                for at in plan.geo.tiles(w.built.clone(), n) {
                    let bucket = if w.seen.contains(&(at / plan.geo.cols)) {
                        &mut on
                    } else {
                        &mut near
                    };
                    bucket.extend(cover(vis.albums[at]));
                }
            }
            (None, MusicView::Artists) => {
                let geo = Geo::of(width, lay::ARTIST);
                tile = geo.tile;
                let n = vis.artists.len();
                let w = super::songs::rows(geo.pitch(), y - lay::HEAD, h, geo.rows(n));
                for at in geo.tiles(w.built.clone(), n) {
                    let bucket = if w.seen.contains(&(at / geo.cols)) {
                        &mut on
                    } else {
                        &mut near
                    };
                    bucket.extend(m.artist_cover(&cat, vis.artists[at].0));
                }
            }
            (None, MusicView::Songs) => return,
        }
        // (the detail page's song rows on screen: their pictures are their own when they have no
        // album, so the album's request does not bring them)
        if let Some(d) = self.detail
            && let Some(list) = self.detail_list(d)
        {
            let y = self.detail_scroll.0
                - lay::songs_top(d, Geo::of(width, lay::ARTIST), on.len())
                - lay::HEAD;
            let rows = super::songs::rows(
                super::songs::PITCH,
                y,
                self.detail_scroll.1.max(window_h),
                list.len(),
            );
            near.extend(
                list[rows.built.clone()]
                    .iter()
                    .filter_map(|&(al, song)| m.song_cover(&cat, al, song))
                    .filter(|i| !on.contains(i)),
            );
        }
        let seen = on.len();
        on.extend(near);
        let px = lucidra_media::image::thumb::tier_for(tile * self.scale);
        let tier_of = |k: usize| match k < seen {
            true => px,
            false => lucidra_media::image::thumb::SIDE,
        };
        self.ask(&cat, cache, on, 0..seen, None, &tier_of);
    }

    /// The Covers view's vertical plan at `width` and cover `size`; `recent`: the Recently
    /// played shelf is there.
    pub fn plan(&self, width: f32, size: Zoom, recent: bool) -> Plan {
        Plan {
            geo: Geo::of(width, size),
            shelves: usize::from(recent) + usize::from(!self.visible().albums.is_empty()),
        }
    }
}

/// An album's own tile on its page, px.
pub const DETAIL_TILE: f32 = 160.0;

#[cfg(test)]
#[path = "music_page_tests.rs"]
mod tests;
