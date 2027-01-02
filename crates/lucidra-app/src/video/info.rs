// SPDX-License-Identifier: GPL-3.0-or-later
//! What the film shows and allows: title, tracks, rates, chrome hiding, dialogs.

use super::*;

impl Video {
    /// The film's name without its extension (the controls card's title).
    // ponytail: the file's name; mpv's `media-title` (the container's title tag) once the
    // library reads video metadata
    pub fn title(&self) -> String {
        match &self.disc.disc {
            Some(d) if !d.name.is_empty() => return d.name.clone(),
            // (a bare drive, or the folder every DVD has)
            Some(d)
                if !d
                    .root
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("iso")) =>
            {
                return d.kind.name().to_string();
            }
            None if !self.disc.called.is_empty() => return self.disc.called.clone(),
            _ => {}
        }
        self.path
            .as_deref()
            .map(playlist::title_of)
            .unwrap_or_default()
    }

    /// The tracks of a kind, in mpv's order.
    pub fn tracks_of(&self, kind: TrackKind) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(move |t| t.kind == kind)
    }

    /// A subtitle track is on.
    pub fn subtitles_on(&self) -> bool {
        self.tracks_of(TrackKind::Subtitle).any(|t| t.selected)
    }

    /// Something can be played (no error, loaded).
    pub fn playable(&self) -> bool {
        self.failure.is_none() && self.loaded
    }

    pub fn playing(&self) -> bool {
        self.playable() && !self.paused && !self.ended
    }

    /// What plays is a link, not a file.
    pub fn online(&self) -> bool {
        self.path
            .as_deref()
            .is_some_and(lucidra_core::film::is_link)
    }

    /// The file that plays, when it is one of this computer's: not a link, not a server's, not a disc.
    pub fn local(&self) -> Option<&Path> {
        self.path
            .as_deref()
            .filter(|p| !self.online() && !lucidra_core::remote::is_remote(p))
            .filter(|_| self.disc.disc.is_none())
    }

    /// The narrow layout (`⋯`).
    pub fn narrow(&self) -> bool {
        self.viewport.width < NARROW
    }

    /// The window was minimised (`true`) or shown again: the picture rate follows.
    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
        self.sync();
    }

    /// How many pictures a second the engine publishes (`None`: all of them).
    pub fn max_rate(&self) -> Option<u32> {
        match (self.hidden, self.mini) {
            (true, _) => Some(HIDDEN_FPS),
            (false, true) => Some(CARD_FPS),
            (false, false) => None,
        }
    }

    /// The film's shape, width / height, rotation applied (an iPhone's portrait film is tall):
    /// from the engine's frames, else the still a golden uses; 16:9 until it is known.
    pub fn aspect(&self) -> f32 {
        let (w, h) = match (&self.frames, &self.still) {
            (Some(f), _) if f.video().0 > 0 => {
                let (w, h) = f.display();
                (w as f32, h as f32)
            }
            (_, Some(iced::widget::image::Handle::Rgba { width, height, .. })) => {
                (*width as f32, *height as f32)
            }
            _ => (16.0, 9.0),
        };
        match h > 0.0 {
            true => w / h,
            false => 16.0 / 9.0,
        }
    }

    /// The expanded Player covers the window (a film is open and not collapsed into the card).
    pub fn covers(&self) -> bool {
        self.shown && !self.mini
    }

    /// The chrome may hide by itself now (design spec §9.2).
    pub fn may_hide(&self) -> bool {
        self.covers()
            && !self.panel
            && self.chrome
            // (paused too: a still frame can be looked at bare, owner 2026-12-23)
            && self.playable()
            && !self.ended
            && !self.over.any()
            && !self.held
            && self.menu.is_none()
            && self.goto.is_none()
            && self.marks.naming.is_none()
            && !self.cutting()
            && self.resume.is_none()
            && !self.cast.active()
            && !self.scrubbing
            && !self.dialog
    }

    /// Since when the film has waited for its data, while the Player shows it.
    fn wait(&self) -> Option<Instant> {
        let since = match (self.waiting, self.stalled) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        since.filter(|_| self.covers() && self.failure.is_none())
    }

    /// When the wait began (the sign's turn counts from it).
    pub fn wait_from(&self) -> Instant {
        self.wait().unwrap_or_else(Instant::now)
    }

    /// Goldens and tests: the film has waited long enough for the sign (its turn a quarter round).
    #[doc(hidden)]
    pub fn test_wait(&mut self) {
        self.waiting = Some(Instant::now() - WAIT_SHOWN * 2);
    }

    /// The loading sign shows: the wait is longer than a normal open or seek.
    pub fn loading(&self, now: Instant) -> bool {
        self.wait()
            .is_some_and(|since| now.saturating_duration_since(since) >= WAIT_SHOWN)
    }

    /// The chapter at `at` seconds, when it has a title.
    pub fn chapter_at(&self, at: f32) -> Option<&str> {
        let n = self.chapters.partition_point(|c| c.0 <= at);
        self.chapters.get(n.checked_sub(1)?)?.1.as_deref()
    }

    /// The resume card is on screen (it shows once the film loaded: the engine is there);
    /// before that, Enter and Esc do not act on it (the saved place must not be lost).
    pub fn resume_shown(&self) -> bool {
        self.resume.is_some() && self.loaded && self.failure.is_none()
    }

    /// A dialog opened or closed over the Player: the chrome stays while it is open, and its
    /// idle clock starts again when it closes.
    pub fn set_dialog(&mut self, open: bool) {
        if self.dialog != open {
            self.dialog = open;
            self.show_chrome();
        }
    }

    /// A beat is needed: the chrome may hide, or the resume card or the Up next card counts down.
    pub fn needs_beat(&self) -> bool {
        self.may_hide()
            || self.wait().is_some()
            || self.next_card.is_some()
            || (self.covers()
                && (self.volume_note.is_some()
                    || self.saved.is_some()
                    || self.marks.note.is_some()))
            || (self.covers() && self.resume.is_some_and(|r| r.since.is_some()))
    }

    /// The window opened: fullscreen acts on it.
    pub fn opened_window(&mut self, id: window::Id) {
        self.window = Some(id);
    }

    /// The engine's events and the beat, while they can happen.
    pub fn subscription(&self) -> Option<Subscription<Msg>> {
        let engine = (self.engine.is_some() || self.starting)
            .then(|| Subscription::run_with(self.generation, events).map(Msg::Engine))?;
        // (the TVs are looked for while their page is on screen, and no longer)
        let page = self.covers() && self.menu == Some(Menu::Cast);
        let search = page.then(|| Subscription::run(cast::search));
        let told = self.cast.subscription();
        Some(Subscription::batch(
            [Some(engine), search, told].into_iter().flatten(),
        ))
    }
}
