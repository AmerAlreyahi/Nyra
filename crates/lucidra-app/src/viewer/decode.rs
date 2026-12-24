// SPDX-License-Identifier: GPL-3.0-or-later
//! The decode side: the ±2 window, jobs on the pool, finished decodes, and showing a decoded image.

use super::*;

impl Viewer {
    /// The zoom mode a step or a turn keeps: fit and fill stay, a set zoom resets unless locked.
    pub(super) fn mode_kept(&self, locked: bool) -> zoom::Mode {
        match (self.view.mode, locked) {
            (zoom::Mode::Scale(_), false) => zoom::Mode::Fit,
            (m, _) => m,
        }
    }

    /// The paths of the ±2 window with their priority (current 0, ±1 1, ±2 2).
    /// During a slideshow, neighbours follow the slideshow order (including shuffle and wrap) and
    /// any pending decode target gets priority 0 (AC-SS-4).
    pub(super) fn window(&self) -> Vec<(PathBuf, u8)> {
        let mut out = Vec::new();
        let mut push = |p: &PathBuf, prio: u8| {
            if !out.iter().any(|(existing, _)| existing == p) {
                out.push((p.clone(), prio));
            }
        };
        if let Some(p) = self.current() {
            push(p, 0);
        }
        if self.slideshow.active {
            for (p, prio) in self.slideshow.neighbours(&self.files, NEIGHBOURS) {
                push(&p, prio);
            }
            return out;
        }
        for d in 1..=NEIGHBOURS {
            for i in [self.index.checked_add(d), self.index.checked_sub(d)]
                .into_iter()
                .flatten()
            {
                if let Some(p) = self.files.get(i) {
                    push(p, d as u8);
                }
            }
        }
        out
    }

    /// The stage in device px (what the screen level must cover).
    pub(super) fn room(&self) -> (u32, u32) {
        let px = |side: f32| (side * self.scale).ceil().max(1.0) as u32;
        let (w, h) = (px(self.viewport.width), px(self.viewport.height));
        match self.opening {
            Some((at, until)) if Instant::now() < until => (w.max(at.0), h.max(at.1)),
            _ => (w, h),
        }
    }

    /// The window is about to open with a stage of `size` px at `scale`: photos are decoded for it
    /// from now on.
    pub fn opens_at(&mut self, size: Size, scale: f32) {
        self.scale = scale;
        self.viewport = size;
        self.opening = Some((
            self.room(),
            Instant::now() + lucidra_kit::motion::OPEN_SETTLES,
        ));
    }

    /// Asks the pool for what the window lacks, cancels what left it, trims the LRU.
    pub(super) fn want(&mut self) -> Task<Msg> {
        if !self.shown {
            return Task::none();
        }
        let window = self.window();
        let room = self.room();
        let current = self.current().cloned();
        // Root sync (review item 1): every index/file change (go, trash, undo, listed, open)
        // flows through `want()`. Stop any stale animation or start the new current one.
        if self.anim.path != current {
            self.anim_sync_current();
        }
        // what left the window: cancelled (queued jobs are skipped, running ones stop); the
        // neighbours keep no full level
        for (path, slot) in self.images.iter_mut() {
            if !window.iter().any(|(p, _)| p == path) {
                slot.cancel();
            }
            if current.as_ref() != Some(path) {
                slot.leave_full();
            }
        }
        // what left the window holding no pixels is let go (holding → through a big folder
        // left one empty entry per image, review should-fix 7)
        self.images
            .retain(|p, slot| slot.level.is_some() || window.iter().any(|(w, _)| w == p));
        self.images.reweigh(Slot::bytes);
        let mut jobs = Vec::new();
        for (path, priority) in &window {
            // (asked for once its file is whole again)
            if self.saving(path) {
                continue;
            }
            if !self.images.contains(path) {
                self.next_generation += 1;
                let slot = Slot {
                    generation: self.next_generation,
                    ..Slot::default()
                };
                self.images.insert(path.clone(), slot, 0);
            }
            let Some(slot) = self.images.get_mut(path) else {
                continue;
            };
            if slot.error.is_some() || slot.ticket.is_some() {
                continue;
            }
            if *priority > 0 && slot.preview_missing {
                continue;
            }
            if slot.stale {
                self.next_generation += 1;
                slot.generation = self.next_generation;
                slot.stale = false;
            }
            let fit = slot
                .header
                .map(|h| media::decode::fit_size(h.width, h.height, room));
            let screen = slot.level.as_ref().filter(|l| l.stage >= Stage::Screen);
            let covered = match (screen, fit) {
                (Some(l), Some(f)) => l.width.max(l.height) as f32 >= 0.98 * f.0.max(f.1) as f32,
                _ => false,
            };
            // (a screen level decoded for this stage already: never asked again, even if a
            // decoder gave fewer pixels than the fit; a preview alone is always followed up)
            let asked_enough = slot.asked.0 >= room.0 && slot.asked.1 >= room.1;
            if covered || ((screen.is_some() || slot.coming) && asked_enough) {
                continue;
            }
            slot.asked = room;
            jobs.push((path.clone(), slot.generation, *priority));
        }
        for (path, generation, priority) in jobs {
            let ticket = self.submit_open(&path, generation, priority, room);
            if let Some(slot) = self.images.get_mut(&path) {
                slot.ticket = Some(ticket);
                slot.open_allows_develop = priority == 0;
                slot.open_is_raw = media::Format::of_path(&path) == Some(media::Format::Raw);
            }
        }
        // the full level, when the zoom asks for more pixels than the screen level has
        if let Some(path) = current
            && self.needs_full()
            && !self.saving(&path)
            && let Some(slot) = self.images.get_mut(&path)
            && !slot.full_asked
            && slot.error.is_none()
        {
            slot.full_asked = true;
            let generation = slot.generation;
            let ticket = self.submit_full(&path, generation);
            if let Some(slot) = self.images.get_mut(&path) {
                slot.full_ticket = Some(ticket);
            }
        }
        let keep: Vec<PathBuf> = window.into_iter().map(|(p, _)| p).collect();
        self.images.trim(|p| keep.contains(p));
        Task::none()
    }

    /// The zoom shows more image pixels than the drawn level has.
    pub(super) fn needs_full(&self) -> bool {
        let (Some(slot), Some(image)) = (self.slot(), self.turned()) else {
            return false;
        };
        let (Some(level), Some(h)) = (&slot.level, slot.header) else {
            return false;
        };
        // (a screen level for another stage size is on its way: the window opened larger, or grew)
        if slot.ticket.is_some() {
            return false;
        }
        // (a preview alone says nothing: the screen level is on its way; the full one is never
        // asked for before it; nor when it would give no more pixels than the screen level. For
        // RAW, Stage::Screen is the embedded JPEG preview, so zooming past its resolution still
        // triggers a full RAW develop even when the preview matches sensor dimensions.)
        let long = level.width.max(level.height);
        let at_full_res = h.format != media::Format::Raw
            && (long >= h.width.max(h.height) || long >= media::decode::full_long_side(&h));
        if level.stage != Stage::Screen || slot.error.is_some() || at_full_res {
            return false;
        }
        let z = self.view.zoom(image, self.viewport, self.scale);
        let have = level.width.max(level.height) as f32 / h.width.max(h.height) as f32;
        z > have * 1.05
    }

    /// The pool, its channel and its subscription key, made on the first decode.
    pub(super) fn pool(&mut self) -> (&Pool, mpsc::UnboundedSender<Done>) {
        if self.pool.is_none() {
            let (to, from) = mpsc::unbounded();
            self.channel = NEXT_CHANNEL.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            *DONE.lock().unwrap_or_else(|e| e.into_inner()) = Some((self.channel, from));
            self.to_app = Some(to);
            self.pool = Some(Pool::new(Pool::threads_for_this_machine()));
        }
        let to = self.to_app.clone().expect("made with the pool");
        (self.pool.as_ref().expect("made above"), to)
    }

    pub(super) fn submit_open(
        &mut self,
        path: &Path,
        generation: u64,
        priority: u8,
        room: (u32, u32),
    ) -> Ticket {
        let turn = self.turns.get(path).copied().unwrap_or_default();
        let (pool, to) = self.pool();
        let (path, failed_path) = (path.to_path_buf(), path.to_path_buf());
        let failed_to = to.clone();
        let allow_raw_develop = priority == 0;
        pool.submit(
            priority,
            move |ticket| {
                crate::trace::mark("decode job started");
                let mut sent_level = false;
                let mut failed = false;
                // (a server's photo: its preview, copied here; the original comes when zoomed past it)
                let mut soon = |px| {
                    let preview = level(&path, generation, Stage::Preview, px, turn, false);
                    let _ = to.unbounded_send(preview);
                };
                let (at, facts) = match remote::of(&path, room, ticket, &mut soon) {
                    Some(Ok((copy, facts))) => (copy, Some(facts)),
                    Some(Err(e)) => {
                        let failed = Done::Failed(path, generation, e, Stage::Screen);
                        let _ = to.unbounded_send(failed);
                        return;
                    }
                    None => (path.clone(), None),
                };
                media::open_with(&at, room, allow_raw_develop, ticket, |step| {
                    let step = match (step, &facts) {
                        (Ok(Step::Header(h)), Some(f)) => Ok(Step::Header(f.header(h))),
                        (Ok(Step::Meta(m)), Some(f)) => Ok(Step::Meta(f.meta(m))),
                        (step, _) => step,
                    };
                    if crate::trace::on() {
                        let n = match &step {
                            Ok(Step::Header(_)) => "header read",
                            Ok(Step::Meta(_)) => "facts read",
                            Ok(Step::Preview(_)) => "preview decoded",
                            Ok(Step::Screen(_)) => "screen level decoded",
                            Ok(Step::Full(_)) => "full level decoded",
                            Ok(Step::Animated(_, _)) => "animated probed",
                            Err(_) => "decode failed",
                        };
                        crate::trace::mark(format_args!("{n} ({})", path.display()));
                    }
                    let done = match step {
                        Ok(Step::Header(h)) => {
                            let h = header_unturned(h, turn.saved);
                            Done::Header(path.clone(), generation, h)
                        }
                        Ok(Step::Meta(m)) => Done::Meta(path.clone(), generation, m),
                        Ok(Step::Preview(px)) => {
                            level(&path, generation, Stage::Preview, px, turn, false)
                        }
                        Ok(Step::Screen(px)) => {
                            sent_level = true;
                            level(&path, generation, Stage::Screen, px, turn, true)
                        }
                        Ok(Step::Full(px)) => {
                            sent_level = true;
                            level(&path, generation, Stage::Full, px, turn, true)
                        }
                        Ok(Step::Animated(info, source)) => {
                            Done::Animated(path.clone(), generation, info, source)
                        }
                        Err(e) => {
                            failed = true;
                            Done::Failed(path.clone(), generation, e, Stage::Screen)
                        }
                    };
                    let _ = to.unbounded_send(done);
                });
                if !sent_level && !failed && !ticket.cancelled() {
                    let _ = to.unbounded_send(Done::Deferred(path, generation));
                }
            },
            move || {
                let _ = failed_to.unbounded_send(Done::Failed(
                    failed_path,
                    generation,
                    Error::Crashed,
                    Stage::Screen,
                ));
            },
        )
    }

    pub(super) fn submit_full(&mut self, path: &Path, generation: u64) -> Ticket {
        let turn = self.turns.get(path).copied().unwrap_or_default();
        let (pool, to) = self.pool();
        let (path, failed_path) = (path.to_path_buf(), path.to_path_buf());
        let failed_to = to.clone();
        pool.submit(
            3,
            move |ticket| {
                let at = match remote::original(&path, ticket) {
                    Some(Ok(copy)) => copy,
                    Some(Err(e)) => {
                        let _ = to.unbounded_send(Done::Failed(path, generation, e, Stage::Full));
                        return;
                    }
                    None => path.clone(),
                };
                media::full(&at, ticket, |step| {
                    let done = match step {
                        Ok(Step::Full(px)) => {
                            level(&path, generation, Stage::Full, px, turn, false)
                        }
                        Ok(_) => return,
                        Err(e) => Done::Failed(path.clone(), generation, e, Stage::Full),
                    };
                    let _ = to.unbounded_send(done);
                });
            },
            move || {
                let _ = failed_to.unbounded_send(Done::Failed(
                    failed_path,
                    generation,
                    Error::Crashed,
                    Stage::Full,
                ));
            },
        )
    }

    /// Mirrors the shown level of `path` on the pool (the view's flip); the mirrored copy
    /// replaces it once allocated.
    pub(super) fn flip_shown(&mut self, path: &Path) -> Task<Msg> {
        let want = self.turns.get(path).is_some_and(|t| t.flip);
        let Some(level) = self
            .images
            .peek(&path.to_path_buf())
            .and_then(|s| s.level.clone())
        else {
            return Task::none();
        };
        if level.flipped == want {
            return Task::none();
        }
        let generation = self
            .images
            .peek(&path.to_path_buf())
            .map_or(0, |s| s.generation);
        if let Some(slot) = self.images.get_mut(&path.to_path_buf()) {
            slot.flip_asked = true;
        }
        let (pool, to) = self.pool();
        let path = path.to_path_buf();
        pool.submit(
            0,
            move |_| {
                if let Some(level) = mirrored(&level) {
                    let _ = to.unbounded_send(Done::Level {
                        path,
                        generation,
                        level,
                        alpha: None,
                        histogram: None,
                    });
                }
            },
            || {},
        );
        Task::none()
    }

    pub(super) fn done(&mut self, done: Done) -> Task<Msg> {
        match done {
            Done::Header(path, generation, header) => {
                if let Some(slot) = self.live_slot(&path, generation) {
                    slot.header = Some(header);
                }
            }
            Done::Meta(path, generation, meta) => {
                if let Some(slot) = self.live_slot(&path, generation) {
                    slot.meta = Some(meta);
                }
            }
            Done::Animated(path, generation, info, source) => {
                if let Some(slot) = self.live_slot(&path, generation) {
                    slot.anim_info = Some(info);
                }
                // Round-2 item 1: only hand the SharedSource to the CURRENT animation; neighbours
                // drop `source` immediately so idle LRU slots hold zero decode-budget reservations.
                if self.current() == Some(&path) && !self.slideshow.active && !self.anim.active {
                    self.anim_start(path, info, Some(source));
                }
            }
            Done::Anim(anim_done) => return self.anim_done(anim_done),
            Done::Deferred(path, generation) => {
                if let Some(slot) = self.live_slot(&path, generation) {
                    slot.ticket = None;
                    slot.open_allows_develop = false;
                    slot.preview_missing = true;
                }
            }
            Done::Failed(path, generation, error, stage) => {
                if let Some(slot) = self.live_slot(&path, generation) {
                    eprintln!("nyra: {}: {error}", path.display());
                    match stage {
                        // a failed full level keeps the screen level (it is still the image),
                        // and is not asked again for this visit
                        Stage::Full => slot.full_ticket = None,
                        // the open failed: the card, even over an embedded preview (it is not
                        // the photo; review should-fix 4); it is not asked again while shown
                        _ => {
                            slot.ticket = None;
                            slot.open_allows_develop = false;
                            if slot
                                .level
                                .as_ref()
                                .is_none_or(|l| l.stage <= Stage::Preview)
                            {
                                slot.error = Some(error);
                            }
                        }
                    }
                    // (only the photo on screen, and only now that it is live, takes the hint)
                    self.claim_hint();
                }
            }
            Done::Level {
                path,
                generation,
                level,
                alpha,
                histogram,
            } => {
                let want_flip = self.turns.get(&path).is_some_and(|t| t.flip);
                let Some(slot) = self.live_slot(&path, generation) else {
                    return Task::none();
                };
                if (level.stage == Stage::Screen || level.stage == Stage::Full) && alpha.is_some() {
                    slot.ticket = None;
                    slot.coming = true;
                    slot.open_allows_develop = false;
                    slot.preview_missing = false;
                }
                if level.stage == Stage::Full {
                    slot.full_ticket = None;
                }
                if let Some(a) = alpha {
                    slot.alpha = a;
                }
                if histogram.is_some() {
                    slot.histogram = histogram;
                }
                if level.flipped != want_flip {
                    // flipped while it decoded: mirror it first
                    let (pool, to) = self.pool();
                    pool.submit(
                        0,
                        move |_| {
                            if let Some(level) = mirrored(&level) {
                                let _ = to.unbounded_send(Done::Level {
                                    path,
                                    generation,
                                    level,
                                    alpha: None,
                                    histogram: None,
                                });
                            }
                        },
                        || {},
                    );
                    return Task::none();
                }
                return self.upload(path, generation, level);
            }
        }
        Task::none()
    }

    /// A level is on the GPU: it replaces the shown one unless that is better (a late preview
    /// never covers the screen level, nor a smaller one a sharper one: `upload::better`) or
    /// already mirrored as the view wants.
    pub(super) fn allocated(&mut self, path: &PathBuf, generation: u64, level: Level) {
        crate::trace::mark(format_args!(
            "{:?} level uploaded ({}x{})",
            level.stage, level.width, level.height
        ));
        let want_flip = self.turns.get(path).is_some_and(|t| t.flip);
        let Some(slot) = self.live_slot(path, generation) else {
            return;
        };
        slot.coming &= level.stage < Stage::Screen;
        if upload::better(slot.level.as_ref(), &level, want_flip) {
            slot.flip_asked = false;
            let old = slot.level.replace(level);
            let now = slot.level.as_ref().expect("just put");
            // the screen level stays beside the full one (same flip); anything else is let go
            slot.spare = match (now.stage, old) {
                (Stage::Full, Some(o)) if o.stage == Stage::Screen && o.flipped == now.flipped => {
                    Some(o)
                }
                (Stage::Full, _) => slot.spare.take().filter(|s| s.flipped == now.flipped),
                _ => None,
            };
            let bytes = slot.bytes();
            self.images.set_bytes(path, bytes);
            let _ = self.want();
        }
    }

    /// The slot of `path` if `generation` is still its generation and its jobs were not
    /// cancelled since (a result in flight at the cancel is dropped, breaker 9).
    pub(super) fn live_slot(&mut self, path: &PathBuf, generation: u64) -> Option<&mut Slot> {
        self.images
            .get_mut(path)
            .filter(|s| s.generation == generation && !s.stale)
    }

    /// A test or a golden: `path` shown with `level` (as if decoded and uploaded), `header`,
    /// `meta`, the histogram of `pixels`.
    #[doc(hidden)]
    pub fn show_decoded(
        &mut self,
        files: Vec<PathBuf>,
        index: usize,
        header: Header,
        pixels: (u32, u32, Vec<u8>),
        meta: Option<Meta>,
    ) {
        self.show_decoded_at(Stage::Screen, files, index, header, pixels, meta);
    }

    /// [`Self::show_decoded`] with the level at `stage` (the full level has no backdrop copy).
    #[doc(hidden)]
    pub fn show_decoded_at(
        &mut self,
        stage: Stage,
        files: Vec<PathBuf>,
        index: usize,
        header: Header,
        pixels: (u32, u32, Vec<u8>),
        meta: Option<Meta>,
    ) {
        self.shown = true;
        self.files = files;
        self.index = index;
        let path = self.files[index].clone();
        let alpha = pixels.2.as_chunks::<4>().0.iter().any(|p| p[3] != 255);
        let histogram = Some(Histogram::of_rgba(&pixels.2));
        let (w, h, px) = pixels;
        let px_copy = if stage == Stage::Full {
            px.clone()
        } else {
            Vec::new()
        };
        let backdrop = (stage != Stage::Full).then(|| lucidra_kit::glass::backdrop_copy(&px, w, h));
        let level = Level {
            stage,
            handle: lucidra_kit::upload::handle(w, h, px),
            width: w,
            height: h,
            flipped: false,
            alloc: None,
            backdrop,
        };
        // (the full level has the screen level beside it, as after a zoom past the fit)
        let spare = (stage == Stage::Full).then(|| Level {
            stage: Stage::Screen,
            backdrop: Some(lucidra_kit::glass::backdrop_copy(&px_copy, w, h)),
            ..level.clone()
        });
        let bytes = level.bytes();
        let slot = Slot {
            header: Some(header),
            spare,
            level: Some(level),
            meta,
            histogram,
            alpha,
            ..Slot::default()
        };
        self.images.insert(path, slot, bytes);
    }

    /// A test: `pixels` as the level `stage` of `path`, made as the pool makes it (its histogram,
    /// its glass copy), for the slot's generation: what `Msg::Done` carries. `None`: no such slot.
    #[doc(hidden)]
    pub fn decoded_level(
        &self,
        path: &Path,
        stage: Stage,
        pixels: (u32, u32, Vec<u8>),
    ) -> Option<Done> {
        let generation = self.images.peek(&path.to_path_buf())?.generation;
        let (width, height, pixels) = pixels;
        Some(level(
            path,
            generation,
            stage,
            media::Rgba {
                width,
                height,
                pixels,
            },
            Turn::default(),
            stage != Stage::Preview,
        ))
    }

    /// A test: the Flip button's effect on the shown level, at once (the pool's mirror job and the
    /// upload, in one step: the same `mirrored` and `allocated`).
    #[doc(hidden)]
    pub fn flip_now(&mut self) {
        let Some(path) = self.current().cloned() else {
            return;
        };
        let t = self.turns.entry(path.clone()).or_default();
        t.flip = !t.flip;
        let Some(slot) = self.images.peek(&path) else {
            return;
        };
        let generation = slot.generation;
        if let Some(level) = slot.level.as_ref().and_then(mirrored) {
            self.allocated(&path, generation, level);
        }
    }

    /// A test or a golden: `path` (current) failed with `error`, or has only its header.
    #[doc(hidden)]
    pub fn show_state(
        &mut self,
        files: Vec<PathBuf>,
        index: usize,
        header: Option<Header>,
        error: Option<Error>,
    ) {
        self.shown = true;
        self.files = files;
        self.index = index;
        let path = self.files[index].clone();
        let slot = Slot {
            header,
            error,
            ..Slot::default()
        };
        self.images.insert(path, slot, 0);
    }
}
