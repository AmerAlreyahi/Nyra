// SPDX-License-Identifier: GPL-3.0-or-later
//! Opening and closing: the folder, the list, the cover, and `update`.

use lucidra_platform::folder_order;

use super::*;

impl Viewer {
    /// The Viewer comes up (a new open): chrome shown, zoom to fit. Stops any running slideshow.
    pub(super) fn begin(&mut self, window: Size) -> (u64, Task<Msg>) {
        crate::trace::start("photo asked for");
        let fs_restore = if self.slideshow.active {
            let was_fs = self.slideshow.was_fullscreen;
            self.slideshow.reset(self.now());
            if self.fullscreen != was_fs {
                self.set_fullscreen(was_fs)
            } else {
                Task::none()
            }
        } else {
            Task::none()
        };
        if !self.shown && window.width > 0.0 && window.height > 0.0 {
            self.viewport = window;
        }
        self.shown = true;
        // (the last photo's Undo, name field, animation and job are not this one's)
        self.anim.stop();
        self.edits.close();
        self.zen = false;
        self.menu = false;
        // (a region the pointer was on when the last Viewer closed never said it left; nor a
        // pan's button-up)
        self.over.clear();
        self.panning = false;
        // (a stop focused on the last page is not on this one)
        lucidra_kit::focus::release();
        self.chrome = true;
        self.last_move = self.now();
        self.view = zoom::View {
            mode: self.default_mode,
            pan: Vector::ZERO,
        };
        self.zoom_snap.reset();
        self.snap();
        self.next_generation += 1;
        self.opened = self.next_generation;
        (self.opened, fs_restore)
    }

    /// Shows the first image of the folder `dir` (listed off the UI thread; an empty folder
    /// shows the empty state).
    pub fn open_folder(&mut self, dir: PathBuf, window: Size) -> Task<Msg> {
        let (opened, fs_restore) = self.begin(window);
        self.files.clear();
        self.index = 0;
        let list = Task::perform(
            crate::jobs::blocking("lucidra-viewer-job", move || {
                let mut files = folder::images_in(&dir).map_err(|e| e.to_string())?;
                // (as its window shows it, AC-VIEW-2)
                if let Some(order) = folder_order::of(&dir, None) {
                    folder::arrange(&mut files, &order);
                }
                Ok(Siblings { files, index: 0 })
            }),
            move |r| Msg::Listed(opened, r.unwrap_or_else(|| Err("no thread".into()))),
        );
        Task::batch([fs_restore, list])
    }

    /// Shows `files[index]` with `files` as the sequence ← / → step through (the library's
    /// Timeline or folder order, AC-LIB-12); no folder listing.
    /// `cover` is the grid's thumbnail of that photo, drawn from the first frame (scaled up,
    /// the photo's own levels replace it as they arrive).
    pub fn open_list(
        &mut self,
        files: Vec<PathBuf>,
        index: usize,
        window: Size,
        cover: Option<Cover>,
    ) -> Task<Msg> {
        if files.is_empty() {
            return Task::none();
        }
        let (_, fs_restore) = self.begin(window);
        self.index = index.min(files.len() - 1);
        self.files = files;
        if let Some(cover) = cover {
            self.put_cover(cover);
        }
        Task::batch([fs_restore, self.want()])
    }

    /// The current photo's slot starts with `cover` as its level (nothing to decode or upload:
    /// the grid already drew it, so its texture is on the GPU). Not for a flipped photo (the
    /// cover is not mirrored).
    pub(super) fn put_cover(&mut self, cover: Cover) {
        let Some(path) = self.current().cloned() else {
            return;
        };
        if self.images.contains(&path) || self.turns.get(&path).is_some_and(|t| t.flip) {
            return;
        }
        self.next_generation += 1;
        let level = Level {
            stage: Stage::Thumb,
            width: cover.w,
            height: cover.h,
            // (the thumbnail is also the glass's backdrop until the photo's own copy is made)
            backdrop: Some(cover.handle.clone()),
            handle: cover.handle,
            flipped: false,
            alloc: None,
        };
        let bytes = level.bytes();
        let slot = Slot {
            generation: self.next_generation,
            level: Some(level),
            ..Slot::default()
        };
        self.images.insert(path, slot, bytes);
        crate::trace::mark("cover (grid thumbnail) set as the first level");
    }

    /// Shows the file `path` (the window size until the stage reports its own).
    pub fn open(&mut self, path: PathBuf, window: Size) -> Task<Msg> {
        let (opened, fs_restore) = self.begin(window);
        // the image first, its folder after (the listing never delays the first pixels)
        self.files = vec![path.clone()];
        self.index = 0;
        let decode = self.want();
        let list = Task::perform(
            crate::jobs::blocking("lucidra-viewer-job", move || {
                let found = folder::siblings(&path).map_err(|e| e.to_string())?;
                // (as the window it was opened from shows it, AC-VIEW-2)
                let order = path.parent().and_then(|d| folder_order::of(d, Some(&path)));
                Ok(found.arranged(order.as_ref()))
            }),
            move |r| Msg::Listed(opened, r.unwrap_or_else(|| Err("no thread".into()))),
        );
        Task::batch([fs_restore, decode, list])
    }

    /// Back to the library: every job cancelled, every image let go (idle RAM, AC-VIEW-7).
    pub fn close(&mut self) -> Task<Msg> {
        self.zoom_snap.reset();
        self.snap();
        self.spin = lucidra_kit::anim::Glide::new([0.0], Instant::now());
        self.shown = false;
        self.menu = false;
        self.over.clear();
        self.panning = false;
        self.note = None;
        self.anim.stop();
        self.edits.close();
        self.ghost = None;
        self.zen = false;
        self.slideshow.reset(self.now());
        for (_, slot) in self.images.iter_mut() {
            slot.cancel();
        }
        self.images = ByteLru::new(BUDGET);
        self.drop_held();
        self.settle_turns();
        self.files.clear();
        self.index = 0;
        // the pool stays (threads asleep on a condvar cost nothing); its channel too
        // (leaving the Viewer any way leaves full screen: the library is not a full-screen page)
        match self.fullscreen {
            true => self.set_fullscreen(false),
            false => Task::none(),
        }
    }

    pub fn update(
        &mut self,
        msg: Msg,
        settings: &mut settings::Viewer,
        rtl: bool,
    ) -> (Task<Msg>, Effects) {
        let mut fx = Effects::default();
        // (a photo that was prefetched with a missing decoder and is now on screen claims here)
        self.claim_hint();
        // any action on the chrome or the photo restarts the idle clock (AC-UXF-1)
        let acts = matches!(
            msg,
            Msg::Go(_)
                | Msg::Key(_)
                | Msg::ZoomIn
                | Msg::ZoomOut
                | Msg::Zoom(_)
                | Msg::Menu
                | Msg::MenuClose
                | Msg::Wheel { .. }
                | Msg::Toggle(_)
                | Msg::Click
                | Msg::UndoClick
                | Msg::LockZoom
                | Msg::Pan(_)
                | Msg::Rotate(_)
                | Msg::Flip
                | Msg::Info
                | Msg::CloseInfo
                | Msg::Zen
                | Msg::Fullscreen
                | Msg::Press(_)
                | Msg::ShowInFolder
                | Msg::CopyPath
                | Msg::Favourite
                | Msg::Slideshow(
                    slideshow::Msg::Start
                        | slideshow::Msg::Stop
                        | slideshow::Msg::Toggle
                        | slideshow::Msg::PauseToggle
                        | slideshow::Msg::Next
                        | slideshow::Msg::Previous
                        | slideshow::Msg::SetInterval(_)
                        | slideshow::Msg::SetShuffle(_)
                        | slideshow::Msg::SetTransition(_)
                        | slideshow::Msg::ToggleShuffle
                        | slideshow::Msg::IntervalMenu
                        | slideshow::Msg::IntervalMenuClose
                )
                | Msg::Files(_)
        );
        if acts {
            self.last_move = self.now();
        }
        let task = self.step(msg, settings, rtl, &mut fx);
        // a region that went away under the pointer never says it left
        if !self.minimap_shown() {
            self.over.set(region::MINIMAP, false);
        }
        if self.files.len() < 2 {
            self.over.set(region::SIDES, false);
        }
        (task, fx)
    }
}
