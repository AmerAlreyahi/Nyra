// SPDX-License-Identifier: GPL-3.0-or-later
//! Scrolling, jumps, fades and the thumbnails shown or asked for.

use super::*;

impl Library {
    /// The year card (its section at the Years level) that shows catalog item `item` as a cover.
    pub fn year_of(&self, which: Which, item: u32) -> Option<u32> {
        let ord = self.ordered(which, Grouping::Year);
        let k = ord.order.iter().position(|&i| i == item)? as u32;
        Some(
            ord.sections
                .partition_point(|s| s.start <= k)
                .saturating_sub(1) as u32,
        )
    }

    /// Puts grid `which`'s scroll offset at `y` now (a zoom step keeps its anchor in place): the
    /// view draws from it at once and the scroll area is told. A glide to a date lets go.
    pub fn scroll_to(&mut self, which: Which, y: f32) -> Task<Msg> {
        if let Some(v) = self.scroll.get_mut(&which) {
            v.0 = y;
        }
        self.last_scrolled = Some((which, y));
        self.jump = None;
        scroll_both(y)
    }

    /// Where a jump to a date has the scroll offset at `now` (none when not jumping).
    pub fn jump_at(&self, now: Instant) -> Option<f32> {
        self.jump.as_ref().map(|j| j.glide.get(0, now))
    }

    pub fn tick(&mut self, now: Instant) {
        self.fade_now = now;
        self.fresh.retain(|_, shown| shown.moving(now));
    }

    /// Goldens: every fade now began at `at` (so a frame `ms` later is the same on every run).
    #[doc(hidden)]
    pub fn retime_fades(&mut self, at: Instant) {
        self.fade_now = at;
        self.fresh
            .values_mut()
            .for_each(|s| *s = lucidra_kit::motion::Shown::opening(lucidra_kit::motion::THUMB, at));
    }

    /// Some thumbnail is fading in (the frame clock is wanted).
    pub fn fading(&self) -> bool {
        !self.fresh.is_empty() || self.jump.is_some()
    }

    /// Forgets the tree folders that have finished opening or closing (`animating` scans the rest).
    pub fn prune_tree(&mut self, now: Instant) {
        use lucidra_kit::motion::Moving;
        self.tree_x.retain(|_, x| x.moving(now));
    }

    /// A folder is opening or closing in the tree at `now`.
    pub fn tree_moving(&self, now: Instant) -> bool {
        use lucidra_kit::motion::Moving;
        self.tree_x.values().any(|x| x.moving(now))
    }

    /// `id`'s thumbnail opacity (0..1, `Soft`): 1 unless it arrived a moment ago.
    /// Whether `id`'s thumbnail failed this session (it is not asked again).
    pub fn failed(&self, id: &Id) -> bool {
        self.failed.contains(id)
    }

    /// Whether `id`'s thumbnail is being made now (asked, not yet in).
    pub fn asked(&self, id: &Id) -> bool {
        self.pending.contains_key(id)
    }

    pub fn thumb_alpha(&self, id: &Id) -> f32 {
        match self.fresh.get(id) {
            Some(shown) => shown.alpha(self.fade_now),
            None => 1.0,
        }
    }

    /// A base-tier thumbnail arrived (`final_`: not an embedded preview).
    pub(super) fn thumb(
        &mut self,
        id: Id,
        rgba: Option<Arc<Rgba>>,
        final_: bool,
        wrote: u64,
        cap: u64,
    ) {
        // (a preview is no tier's answer: 0)
        let tier = if final_ { thumb::SIDE } else { 0 };
        self.put(id, rgba, (final_, tier), wrote, cap);
    }

    /// A thumbnail of a tier above the base arrived (none: the file has nothing that sharp).
    pub(super) fn sharp(
        &mut self,
        id: Id,
        tier: u32,
        rgba: Option<Arc<Rgba>>,
        wrote: u64,
        cap: u64,
    ) {
        self.put(id, rgba, (true, tier), wrote, cap);
    }

    /// A thumbnail of `tier` arrived (`final_`: not a preview, which stands in only while the
    /// tile has no picture at all).
    fn put(
        &mut self,
        id: Id,
        rgba: Option<Arc<Rgba>>,
        (final_, tier): (bool, u32),
        wrote: u64,
        cap: u64,
    ) {
        if final_ && self.pending.get(&id).is_some_and(|p| p.1 == tier) {
            self.pending.remove(&id);
        }
        let shown = match self.thumbs.peek(&id) {
            Some(Thumb::Picture { tier, .. }) => Some(*tier),
            _ => None,
        };
        let entry = match rgba {
            Some(px) => {
                // a preview never replaces a picture; a smaller tier never replaces a sharper one
                if shown.is_some_and(|t| !final_ || t > tier) {
                    return;
                }
                let bytes = px.pixels.len();
                let px = Arc::try_unwrap(px).unwrap_or_else(|a| (*a).clone());
                let (w, h) = (px.width, px.height);
                (
                    Thumb::Picture {
                        handle: lucidra_kit::upload::handle(w, h, px.pixels),
                        w,
                        h,
                        final_,
                        tier,
                    },
                    bytes,
                )
            }
            // the file has nothing sharper than what shows: that is its answer for this tier
            // (AC-TT-4: a RAW without a large enough preview), asked no more
            None if shown.is_some() => {
                if let Some(Thumb::Picture { tier: t, .. }) = self.thumbs.get_mut(&id) {
                    *t = (*t).max(tier);
                }
                return;
            }
            None => {
                if final_ {
                    self.failed.insert(id);
                }
                (Thumb::None, 64)
            }
        };
        // AC-MR-6: a picture that turns up on a tile that had none fades in, if it was made just
        // now (a preview, or written to the cache: `wrote`); one read back from the disk cache
        // appears at once (it was "already cached"), and so does a final one after its preview.
        // A sharper tier takes the place of the smaller one at once, no fade (AC-TT-2): same
        // picture, same size on screen, only crisper.
        // ponytail: "cached" is the disk cache's, not "already in view at first paint"; track
        // the first frame's tiles if a freshly started grid should not fade its first screen.
        let first = matches!(entry.0, Thumb::Picture { .. }) && shown.is_none();
        if first && (wrote > 0 || !final_) {
            self.fade_in(id);
        }
        self.thumbs.insert(id, entry.0, entry.1);
        self.written += wrote;
        self.maybe_trim(cap);
    }

    /// `id`'s picture fades in from now (not with reduced motion or on the CPU renderer).
    pub(super) fn fade_in(&mut self, id: Id) {
        if lucidra_kit::motion::reduced() || lucidra_kit::fade::cpu() {
            return;
        }
        let now = Instant::now();
        self.fade_now = now;
        self.fresh.insert(
            id,
            lucidra_kit::motion::Shown::opening(lucidra_kit::motion::THUMB, now),
        );
    }

    /// Trims the disk cache to `cap` once enough was written since the last trim.
    pub(super) fn maybe_trim(&mut self, cap: u64) {
        if self.written >= TRIM_EVERY {
            self.written = 0;
            if let (Some(dir), Some(to)) = (&self.cache, &self.to_app) {
                trim_later(dir.clone(), cap, to.clone());
            }
        }
    }

    /// A song row's cover arrived (or none: the song has no cover). Fades in like a thumbnail made
    /// just now (`wrote`), appears at once when it came from the disk cache.
    pub(super) fn row(&mut self, id: Id, rgba: Option<Arc<Rgba>>, wrote: u64, cap: u64) {
        self.row_pending.remove(&id);
        let entry = match rgba {
            Some(px) => {
                let bytes = px.pixels.len();
                let px = Arc::try_unwrap(px).unwrap_or_else(|a| (*a).clone());
                let (w, h) = (px.width, px.height);
                let picture = Thumb::Picture {
                    handle: lucidra_kit::upload::handle(w, h, px.pixels),
                    w,
                    h,
                    final_: true,
                    tier: thumb::SIDE,
                };
                if wrote > 0 && !matches!(self.rows.peek(&id), Some(Thumb::Picture { .. })) {
                    self.fade_in(id);
                }
                (picture, bytes)
            }
            None => (Thumb::None, 64),
        };
        self.rows.insert(id, entry.0, entry.1);
        self.written += wrote;
        self.maybe_trim(cap);
    }

    /// Asks for the thumbnails of what `which` shows (and one screen ahead), cancels what left
    /// it (AC-LIB-6). Called after every update that may change what is on screen.
    pub fn want(&mut self, which: Option<Which>, shape: impl Into<Shape>, fallback_width: f32) {
        let shape = shape.into();
        let Some(which) = which else {
            self.cancel_all();
            self.thumbs.pin(HashSet::new());
            self.rows.pin(HashSet::new());
            return;
        };
        let Some(cat) = self.catalog.clone() else {
            return;
        };
        let Some(cache) = self.cache.clone() else {
            return;
        };
        let (y, h, w) = self
            .scroll
            .get(&which)
            .copied()
            .unwrap_or((0.0, 900.0, fallback_width));
        let grid = self.layout(which, w, shape);
        let screen = grid.items_in(y, y + h);
        let ahead = grid.items_in((y - h).max(0.0), y + 2.0 * h);
        let items: Vec<u32> = match which {
            Which::Folder(_) => self.items_of(which)[ahead.clone()].to_vec(),
            _ => self.ordered(which, shape.grouping()).order[ahead.clone()].to_vec(),
        };
        let urgent =
            screen.start.saturating_sub(ahead.start)..screen.end.saturating_sub(ahead.start);
        // each tile on screen asks for the tier that covers it in device pixels (AC-TT-1); what is
        // only around it keeps to the base tier (AC-TT-3: nothing sharper is made unseen)
        // ponytail: a tile cropped to a square cell (Folders) is sized by its longer side, not by
        // the thumbnail's own scale-to-cover; measure it if a folder tile shows soft.
        let first = ahead.start;
        let scale = self.scale;
        let tier_of = |k: usize| match urgent.contains(&k) {
            true => grid
                .place((first + k) as u32)
                .map_or(thumb::SIDE, |(_, _, w, h)| {
                    thumb::tier_for(w.max(h) * scale)
                }),
            false => thumb::SIDE,
        };
        self.ask(&cat, cache, items, urgent.clone(), None, &tier_of);
    }
}
