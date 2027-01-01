// SPDX-License-Identifier: GPL-3.0-or-later
//! Opening files: pickers, forwarded launches, drops, and the video and player messages.

use super::*;

impl State {
    /// Opens `paths`: the first image in the Viewer, the music in the player (playing when
    /// `play` and no image was opened). `unknown`: a file of another type opens in the Viewer
    /// too (its "can't show .xyz" card: the command line), else it is ignored (a drop).
    pub fn open_paths(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        play: bool,
        unknown: bool,
    ) -> Task<Message> {
        use lucidra_media::image::format::is_image;
        // a film opens the Player (the first one; AC-VIDEO-1); the rest as before
        // ponytail: a pick of films with images or music opens the first film alone (the
        // Player covers the window; music queued behind it would play over the film); open
        // the rest as the Viewer's list / the queue once the Player has a playlist.
        if let Some(film) = paths.iter().find(|p| video::disc::opens(p)) {
            return self.open_video(film.clone());
        }
        if let Some(list) = paths.iter().find(|p| video::m3u::is_playlist(p)) {
            return self.read_list(list.clone());
        }
        let first_image = paths.iter().position(|p| is_image(p));
        let music: Vec<_> = paths
            .iter()
            .filter(|p| lucidra_player::tags::is_audio(p))
            .cloned()
            .collect();
        let shown = first_image
            .or_else(|| (unknown && music.is_empty()).then_some(0))
            .and_then(|i| paths.get(i).cloned());
        let mut tasks = Vec::new();
        // the newest open wins (breaker 3): music opened while a film is open closes the
        // Player (its place saved; one media at a time, AC-FP-1); an image opened over the
        // expanded Player collapses it into the floating card (it plays on under the Viewer,
        // §3.7) — never music over the film, never a Viewer behind it
        if self.video.shown && !music.is_empty() {
            tasks.push(self.video_msg(video::Msg::Close));
        } else if self.video.covers() && shown.is_some() {
            tasks.push(self.video_msg(video::Msg::Collapse));
        }
        if let Some(path) = shown.clone() {
            let size = self.window_size;
            tasks.push(self.viewer.open(path, size).map(Message::Viewer));
        }
        if !music.is_empty() {
            tasks.push(self.player_msg(player::Msg::Open(music, play && shown.is_none())));
        }
        Task::batch(tasks)
    }

    /// Paths another launch handed over (ADR 0015): the window comes to the front (out of the
    /// taskbar if minimised) and they open as `lucidra <path>` would open them on a cold start —
    /// a folder in the Viewer (its first image), files as [`State::open_paths`] opens them. A
    /// dialog or menu open over the page closes first (what opened must be seen).
    pub fn forwarded(&mut self, items: Vec<lucidra_platform::instance::Item>) -> Task<Message> {
        let mut tasks = Vec::new();
        // ponytail: no Wayland activation token is forwarded (ADR 0015), so the compositor may
        // only flag the window instead of raising it; send `XDG_ACTIVATION_TOKEN` along.
        tasks.push(self.reveal());
        let Some(first) = items.first() else {
            return Task::batch(tasks);
        };
        self.ctx = None;
        if self.modal != Modal::None {
            tasks.push(self.step(Message::CloseModal));
        }
        if first.folder {
            tasks.push(self.look_for_disc(first.path.clone(), drive::Came::Launch));
        } else {
            // ponytail: folders after the first file are left (the command line's rule: one
            // folder opens); open them as the Viewer's list when "Open with" on many needs it.
            let files: Vec<_> = items
                .into_iter()
                .filter(|i| !i.folder)
                .map(|i| i.path)
                .collect();
            match self.show_in_library(&files) {
                Some(task) => tasks.push(task),
                None => tasks.push(self.open_paths(files, true, true)),
            }
        }
        Task::batch(tasks)
    }

    /// A folder that holds no disc, in the Viewer (its first image).
    pub(super) fn open_folder(&mut self, folder: std::path::PathBuf) -> Task<Message> {
        let collapse = match self.video.covers() {
            true => self.video_msg(video::Msg::Collapse),
            false => Task::none(),
        };
        let size = self.window_size;
        let open = self.viewer.open_folder(folder, size).map(Message::Viewer);
        Task::batch([collapse, open])
    }

    /// Music, or a folder that holds no disc, dropped on the window.
    pub(super) fn dropped(&mut self, path: std::path::PathBuf) -> Task<Message> {
        // on a library page, a folder (anything that is not media) becomes a library
        // folder (AC-LIB-1; the library checks it is one, off this thread)
        if matches!(self.route(), Route::Timeline | Route::Folders)
            && !self.expanded()
            && !self.viewer.shown
            && !lucidra_player::tags::is_audio(&path)
        {
            return self.library_msg(library::Msg::Add(path));
        }
        // music dropped on a film: the Player closes first (breaker 3: no double audio)
        let mut tasks = Vec::new();
        if self.video.shown && lucidra_player::tags::is_audio(&path) {
            tasks.push(self.video_msg(video::Msg::Close));
        }
        tasks.push(self.player_msg(player::Msg::Dropped(path)));
        Task::batch(tasks)
    }

    /// General › Open files in › Library (AC-SET2-3): an image or video the OS handed over that the
    /// library holds is shown in the Folders page at its folder instead of the Viewer. `None`
    /// (open as usual): the setting is Viewer, the file is not an image or video, or the library
    /// does not hold it (or has not loaded yet: a cold start).
    /// ponytail: the tile is not scrolled into view or focused (the focus ring is SEL's; a
    /// cold start has no catalog yet and opens in the Viewer).
    fn show_in_library(&mut self, files: &[std::path::PathBuf]) -> Option<Task<Message>> {
        use lucidra_core::settings_v02::OpenIn;
        let [file, ..] = files else {
            return None;
        };
        let media =
            lucidra_media::image::format::is_image(file) || lucidra_player::video::is_video(file);
        if self.settings.general.open_in != OpenIn::Library || !media {
            return None;
        }
        let (dir, _) = crate::library::dir_of_file(self.library.catalog.as_ref()?, file)?;
        Some(Task::batch([
            self.step(Message::Go(Route::Folders)),
            self.library_msg(library::Msg::Select(dir)),
        ]))
    }

    /// Opens a film, expanded (videos open the player by themselves, AC-FP-7): the music
    /// stops (one media at a time, AC-FP-1), the Viewer closes under it.
    pub fn open_video(&mut self, path: std::path::PathBuf) -> Task<Message> {
        let list = self.film_list(&path);
        self.open_video_in(path, list)
    }

    /// [`open_video`](Self::open_video) with `list` as its Up next.
    pub(super) fn open_video_in(
        &mut self,
        path: std::path::PathBuf,
        list: video::playlist::Playlist,
    ) -> Task<Message> {
        self.open_video_at(path, list, None)
    }

    /// [`Self::open_video_in`], from `at` where that is given.
    pub(super) fn open_video_at(
        &mut self,
        path: std::path::PathBuf,
        list: video::playlist::Playlist,
        at: Option<f64>,
    ) -> Task<Message> {
        let mut tasks = vec![self.stop_music()];
        self.current.toast = None;
        tasks.push(self.close_viewer());
        self.video.viewport = self.window_size;
        self.video.list = list;
        let (task, fx) = self.video.open_at(path, at, &mut self.settings);
        if fx.save {
            self.remember();
        }
        tasks.push(task.map(Message::Video));
        Task::batch(tasks)
    }

    /// The folder of the film `path` as the Player's list (AC-NV-1), from the library; nothing
    /// for a film the library does not hold.
    pub(super) fn film_list(&self, path: &std::path::Path) -> video::playlist::Playlist {
        match &self.library.catalog {
            Some(cat) => video::playlist::Playlist::of(cat, path),
            None => Default::default(),
        }
    }

    /// A message for the Player; a save it asks for is done here.
    pub(crate) fn video_msg(&mut self, msg: video::Msg) -> Task<Message> {
        if let video::Msg::Engine(lucidra_player::video::VideoEvent::PictureSaved(r)) = &msg
            && let Some(task) = self.link_picture(r)
        {
            return task;
        }
        if matches!(msg, video::Msg::Key(video::Key::Trash)) {
            return self.trash_film();
        }
        self.video.held = self.ctx.is_some() || lucidra_kit::focus::holding();
        let before = (self.settings.player.volume, self.settings.player.muted);
        let (task, fx) = self.video.update(msg, &mut self.settings);
        // the volume and mute are shared with music (AC-VIDEO-5): its engine follows at once
        if before != (self.settings.player.volume, self.settings.player.muted) {
            self.player.sync_volume(&self.settings.player);
        }
        if fx.save {
            self.remember();
        }
        if let Some(path) = fx.seen {
            self.library.film_seen(&path);
        }
        // (a copy came while the library shows)
        if let Some(wrote) = fx.wrote {
            let s = crate::i18n::s();
            let (label, what) = match wrote {
                Ok((video::tune::Wrote::Sound, path)) => {
                    (s.cv_sound_saved, current::Stopped::Wrote(path))
                }
                Ok((video::tune::Wrote::Recording { .. }, path)) => {
                    (s.rl_saved, current::Stopped::Wrote(path))
                }
                Ok((_, path)) => (s.cv_clip_saved, current::Stopped::Wrote(path)),
                Err(words) => (words, current::Stopped::Nothing),
            };
            self.current.toast = Some(current::Toast {
                label: label.to_string(),
                what,
                since: std::time::Instant::now(),
            });
        }
        Task::batch([task.map(Message::Video), self.follow_link()])
    }

    /// Move to Trash on the video the Player shows (its menu, Del; docs/specs/trash-rename.md
    /// AC-TR-6): the same card, Undo and record as everywhere. A link or a server's has no file here.
    pub(super) fn trash_film(&mut self) -> Task<Message> {
        let Some(path) = self.video.local().map(std::path::Path::to_path_buf) else {
            return Task::none();
        };
        let files = vec![self.target_of(path, 0)];
        self.ask_trash(crate::select::Ask {
            files,
            viewer: false,
        })
    }

    /// A message for the player; what it asks of the app (save, show an error) is done here.
    pub(super) fn player_msg(&mut self, msg: player::Msg) -> Task<Message> {
        if let player::Msg::Press(lucidra_kit::now_playing::Press::RowMenu(i, [x, y], key)) = msg {
            let at = Point::new(x as f32, y as f32);
            // (the menu is for the song the row shows, whatever the rows do while it is open)
            let song = self.player.queue.item_at_row(i).unwrap_or(usize::MAX);
            return self.ctx_msg(context::Msg::Open(Place::QueueRow(song), at, key));
        }
        if let player::Msg::Press(lucidra_kit::now_playing::Press::Favourite) = msg {
            return self.favourite_song();
        }
        // music opened (or dropped) is the current media again after ×
        let opens = matches!(
            msg,
            player::Msg::Open(..)
                | player::Msg::PlayList(..)
                | player::Msg::Found(..)
                | player::Msg::DropDone
        );
        let (task, fx) = self.player.update(msg, &mut self.settings.player);
        if opens && !self.player.queue.is_empty() && self.settings.player.stopped {
            self.settings.player.stopped = false;
            self.current.toast = None;
            self.remember();
        }
        if fx.save {
            self.remember();
        }
        // an error must be seen: the song stage shows its card (songs stay in the pill
        // otherwise, AC-FP-7)
        if fx.go_music && self.player.failure.is_some() && !self.video.shown {
            self.current.expand(Instant::now());
        }
        let told = self.tell_server(Instant::now());
        Task::batch([task.map(Message::Player), told])
    }

    /// ♥ on or off for the song the open song view shows (AC-SH-1); a song that is not in the
    /// library has none, and with the view closed Ctrl+D is nothing here (the Viewer has its own).
    fn favourite_song(&mut self) -> Task<Message> {
        if !self.song_expanded() {
            return Task::none();
        }
        match self
            .player
            .shown()
            .and_then(|t| self.library.favorite_at(&t.path))
        {
            Some((id, on)) => self.library_msg(library::Msg::Favorite(id, !on)),
            None => Task::none(),
        }
    }
}

#[cfg(test)]
#[path = "open_in_tests.rs"]
mod open_in_tests;
