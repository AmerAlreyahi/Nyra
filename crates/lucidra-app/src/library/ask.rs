// SPDX-License-Identifier: GPL-3.0-or-later
//! Asking for thumbnails, folders and songs; cancelling; reveal; the years rail.

use super::*;

impl Library {
    /// Pins `items` (catalog indexes: what is on screen and around it), cancels the requests of
    /// what left it and asks for the thumbnails not made yet, the `urgent` positions first, each
    /// at the tier `tier_of(position)` (AC-TT-1; a sharper one replaces a smaller request still out).
    /// With `row`, a picture is made that many px square (a song's cover in a list row) on the worker.
    pub(super) fn ask(
        &mut self,
        cat: &Arc<Catalog>,
        cache: PathBuf,
        items: Vec<u32>,
        urgent: std::ops::Range<usize>,
        row: Option<u32>,
        tier_of: &dyn Fn(usize) -> u32,
    ) {
        let wanted: HashSet<Id> = items.iter().map(|&i| cat.items[i as usize].id).collect();
        let rows = row.is_some();
        {
            let (store, pending) = match rows {
                true => (&mut self.rows, &mut self.row_pending),
                false => (&mut self.thumbs, &mut self.pending),
            };
            // what is on screen and around it stays in memory whatever the budget (it is asked
            // first, so it is the oldest: an unpinned LRU evicted the screen for the prefetch)
            store.pin(wanted.clone());
            // stale requests: cancelled before they start
            pending.retain(|id, (t, _)| {
                let keep = wanted.contains(id);
                if !keep {
                    t.cancel();
                }
                keep
            });
        }
        let Some(to) = self.to_app.clone() else {
            return;
        };
        if self.pool.is_none() {
            self.pool = Some(Pool::new(
                THUMB_THREADS.min(Pool::threads_for_this_machine()),
            ));
        }
        let pool = self.pool.as_ref().expect("made above");
        let (store, pending) = match rows {
            true => (&mut self.rows, &mut self.row_pending),
            false => (&mut self.thumbs, &mut self.pending),
        };
        for (k, &item) in items.iter().enumerate() {
            let it = &cat.items[item as usize];
            let side = if rows { thumb::SIDE } else { tier_of(k) };
            let have = match store.get_mut(&it.id) {
                Some(Thumb::None) => u32::MAX,
                Some(Thumb::Picture {
                    final_: true, tier, ..
                }) => *tier,
                _ => 0,
            };
            if have >= side || (!rows && self.failed.contains(&it.id)) {
                continue;
            }
            match pending.get(&it.id) {
                Some((_, asked)) if *asked >= side => continue,
                // (the smaller one is not wanted any more: the sharper request shows its own
                // smaller tier from the disk first)
                Some((old, _)) => old.cancel(),
                None => {}
            }
            let Some(path) = cat.path(item) else { continue };
            let on_screen = urgent.contains(&k);
            let (id, kind, cache, to, to_panic) =
                (it.id, it.kind, cache.clone(), to.clone(), to.clone());
            let ticket = pool.submit(
                if on_screen { 0 } else { 1 },
                move |ticket| {
                    if ticket.cancelled() {
                        return;
                    }
                    let before = thumbs::file_at(&cache, &id, side).exists();
                    let preview_to = to.clone();
                    let made = thumbs::load_or_make_at(
                        &cache,
                        &id,
                        &path,
                        kind,
                        side,
                        ticket,
                        |p| {
                            if row.is_none() {
                                let _ = preview_to.unbounded_send(Inbox::Thumb(
                                    id,
                                    Some(Arc::new(p)),
                                    false,
                                    0,
                                ));
                            }
                        },
                        &*crate::film_frames::source(ticket),
                    );
                    let wrote = match (&made, before) {
                        (thumbs::Made::Picture(_), false) => {
                            std::fs::metadata(thumbs::file_at(&cache, &id, side))
                                .map_or(0, |m| m.len())
                        }
                        _ => 0,
                    };
                    let px = match made {
                        thumbs::Made::Picture(p) => Some(Arc::new(p)),
                        thumbs::Made::None => None,
                        // nothing final: the tile left the screen (its request is already out of
                        // `pending`); asked again when it comes back
                        thumbs::Made::Cancelled => return,
                    };
                    let _ = match row {
                        // (a list row's cover: shrunk here, off the UI thread, to a small texture
                        // of its own; the 320 px thumbnail stays the file's one cached picture)
                        Some(side) => to.unbounded_send(Inbox::Row(
                            id,
                            px.and_then(|p| {
                                lucidra_media::cover::row_from_thumb(&p, side).map(Arc::new)
                            }),
                            wrote,
                        )),
                        None if side > thumb::SIDE => {
                            to.unbounded_send(Inbox::Sharp(id, side, px, wrote))
                        }
                        None => to.unbounded_send(Inbox::Thumb(id, px, true, wrote)),
                    };
                },
                move || {
                    let _ = match row {
                        Some(_) => to_panic.unbounded_send(Inbox::Row(id, None, 0)),
                        None if side > thumb::SIDE => {
                            to_panic.unbounded_send(Inbox::Sharp(id, side, None, 0))
                        }
                        None => to_panic.unbounded_send(Inbox::Thumb(id, None, true, 0)),
                    };
                },
            );
            pending.insert(it.id, (ticket, side));
        }
    }

    /// Looks for the user's standard media folders once, off the UI thread, when a page could
    /// offer one (no library folder yet, or no music or no videos in it): a few stats, no walk.
    pub(super) fn look_for_folders(&mut self) {
        let Some(cat) = &self.catalog else { return };
        let wanted = cat.roots.is_empty() || cat.audio == 0 || cat.videos == 0;
        if self.found_asked || !wanted {
            return;
        }
        let Some(to) = self.to_app.clone() else {
            return;
        };
        self.found_asked = true;
        let _ = std::thread::Builder::new()
            .name("lucidra-folders".into())
            .spawn(move || {
                let _ = to.unbounded_send(Inbox::Found(lucidra_core::folders::detect()));
            });
    }

    /// The found folders a page offers: of `kind` (all kinds: `None`), not a library folder yet
    /// (nor inside one: it is indexed already, nor holding one: adding it would be refused).
    pub fn offered(&self, kind: Option<lucidra_core::folders::Standard>) -> Vec<PathBuf> {
        let roots: Vec<&std::path::Path> = self
            .catalog
            .as_ref()
            .map(|c| c.roots.iter().map(|r| r.path.as_path()).collect())
            .unwrap_or_default();
        self.found
            .iter()
            .filter(|f| kind.is_none_or(|k| f.kind == k))
            .filter(|f| !roots.iter().any(|r| overlaps(&f.path, r)))
            .map(|f| f.path.clone())
            .collect()
    }

    /// The songs of All songs from position `at` of the list sorted by `sort` (asset `id`; found
    /// again after a reload) on, in the list's order, as paths for the player's queue.
    // ponytail: at most SONGS_QUEUED songs are queued from the clicked one; queue lazily once
    // the Music library has its own queue.
    pub(super) fn songs_from(
        &self,
        at: u32,
        id: &Id,
        sort: lucidra_core::music_view::SongsSort,
    ) -> Option<Vec<PathBuf>> {
        let cat = self.catalog.as_ref()?;
        let rows = self.rows(sort);
        let song = |pos: usize| rows.song(pos).and_then(|i| cat.songs.get(i));
        let same = |pos: usize| {
            song(pos)
                .and_then(|s| cat.items.get(s.item as usize))
                .is_some_and(|it| it.id == *id)
        };
        let at = match same(at as usize) {
            true => at as usize,
            false => (0..rows.len()).find(|&p| same(p))?,
        };
        Some(
            (at..rows.len())
                .filter_map(|k| rows.song(k))
                .take(SONGS_QUEUED)
                .filter_map(|i| cat.path(cat.songs[i].item))
                .collect(),
        )
    }

    /// Every song in `sort`'s order (as far as `songs_from` queues), for "Shuffle all music".
    pub fn all_songs(&self, sort: lucidra_core::music_view::SongsSort) -> Option<Vec<PathBuf>> {
        let cat = self.catalog.as_ref()?;
        let first = self.rows(sort).song(0).and_then(|i| cat.songs.get(i))?;
        let id = cat.items.get(first.item as usize)?.id;
        self.songs_from(0, &id, sort)
    }

    pub(super) fn cancel_all(&mut self) {
        for (_, (t, _)) in self.pending.drain().chain(self.row_pending.drain()) {
            t.cancel();
        }
    }

    /// Where grid `which` scrolls to bring the photo at `path` into view after the Viewer
    /// closed (AC-UXF-4): `None` when it is on screen already, is not in the grid, or the grid
    /// was never laid out; else the offset that centres its row.
    // ponytail: a linear scan of the grid's items by file name (one user action, 100k names in
    // a few ms); an id -> position map when the Viewer carries ids instead of paths.
    // ponytail: a grid never scrolled has no viewport height on record: the window's stands in
    // for it (the grid is a little shorter); the real height when the grid reports it at open.
    pub fn reveal(&self, which: Which, path: &std::path::Path, window_h: f32) -> Option<f32> {
        let cat = self.catalog.as_ref()?;
        let name = path.file_name()?;
        let at = self.items_of(which).iter().position(|&i| {
            *cat.items[i as usize].name == *name && cat.path(i).as_deref() == Some(path)
        })?;
        let (y, h, w) = self.scroll.get(&which).copied().unwrap_or((0.0, 0.0, 0.0));
        // (the layout the rows are read from is the one this catalog, filter and width made: a
        // grid laid out before a reload, a filter or a resize has other rows)
        let grid = self
            .layouts
            .borrow()
            .iter()
            .find(|c| {
                c.key.0 == which
                    && c.key.1 == self.generation
                    && c.key.2 == self.filter
                    // (a year card lays out covers: its indexes are not day-order positions)
                    && c.key.3.grouping() != Grouping::Year
                    && (w <= 0.0 || c.key.4 == w.max(1.0).floor() as u32)
            })
            .map(|c| c.grid.clone())?;
        let row = grid.rows.iter().find(|r| match r.kind {
            crate::grid::Kind::Tiles { items } => {
                (items.0 as usize..items.1 as usize).contains(&at)
            }
            crate::grid::Kind::Header(_) => false,
        })?;
        let h = if h > 0.0 { h } else { window_h };
        if h <= 0.0 || (row.y >= y && row.y + row.h <= y + h) {
            return None;
        }
        Some((row.y + row.h / 2.0 - h / 2.0).max(0.0))
    }

    /// A grid's year rail: (year, y) for the first section of each year, newest first, at the
    /// level `shape` (the Years level has none).
    pub fn years(&self, which: Which, grid: &Grid, shape: impl Into<Shape>) -> Vec<(i64, f32)> {
        let shape = shape.into();
        if shape.zoom == lucidra_core::zoom::Zoom::Years || matches!(which, Which::Folder(_)) {
            return Vec::new();
        }
        let ord = self.ordered(which, shape.grouping());
        ord.years
            .iter()
            .filter_map(|&(year, s)| grid.section_y(s).map(|y| (year, y)))
            .collect()
    }
}
