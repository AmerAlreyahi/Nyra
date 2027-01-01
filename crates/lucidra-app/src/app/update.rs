// SPDX-License-Identifier: GPL-3.0-or-later
//! `update`: every message the window answers, and the one `step` that runs them.

use super::*;

impl State {
    /// The time of an event at `real`. While something moves it is the last frame's: a playing
    /// film sends a message for each of its pictures and the mouse one for each step, at any
    /// moment between two frames, and a motion drawn at such a time advances unevenly (owner
    /// 2026-12-23: "motions arent smooth").
    fn event_time(&self, real: Instant) -> Instant {
        let running = (real.checked_duration_since(self.now))
            .is_some_and(|d| d < lucidra_kit::motion::CLOCK_STOPPED);
        match running && self.animating() {
            true => self.now,
            false => real,
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        self.now = match &message {
            Message::Tick(t)
            | Message::LookShot(_, _, t)
            | Message::Viewer(viewer::Msg::Frame(t))
            | Message::Library(library::Msg::Frame(t))
            | Message::Current(current::Msg::Frame(t))
            | Message::Video(video::Msg::Frame(t))
            | Message::Select(crate::select::Msg::Frame(t)) => *t,
            _ => self.event_time(Instant::now()),
        };
        let grid_before = self.shown_grid();
        let modal_before = self.modal;
        let float_before = self.float_shown().is_some();
        let fades_before = crate::fades::Targets::of(self);
        // the photo the Viewer shows now: the grid comes back to it (AC-UXF-4)
        let last_photo = self
            .viewer
            .shown
            .then(|| self.viewer.current().cloned())
            .flatten();
        let held_before = self.holds_chrome();
        self.freeze_recent();
        let media_before = self.viewer.shown || self.video.covers();
        let saver_before = crate::saver::active();
        let looks = matches!(message, Message::Focus(true));
        let mut task = self.step(message);
        // (a sync that waited for Saver mode to end, or for another connection, goes on: AC-SYNC-8)
        if looks || (saver_before && !crate::saver::active()) {
            task = Task::batch([task, self.resume_held(!looks)]);
        }
        self.follow_recent();
        task = Task::batch([task, self.follow_links_page()]);
        if self.route() == Route::Films {
            self.library.follow_going(&self.settings.video.resume);
        }
        self.follow_search_opened(media_before);
        // a menu, panel or dialog that let go (Esc, a click outside, ×) restarts every idle
        // clock: the chrome does not vanish at the next beat (AC-UXF-1)
        if held_before && !self.holds_chrome() {
            let now = Instant::now();
            self.viewer.touch();
            self.video.touch();
            self.current.touch(now);
        }
        // the open menu follows the state: its rows anew (Pause / Play, Fit after a zoom), its
        // place found again after a catalog reload; a menu whose place went away (the film
        // closed, a dialog opened) goes with it
        if let Some(mut m) = self.ctx.take()
            && m.refresh(self)
        {
            self.ctx = Some(m);
        }
        // the floating widgets fade toward what is shown now (a frame clock only while one
        // moves)
        let fades_now = crate::fades::Targets::of(self);
        let now = self.now;
        self.follow_search_find(modal_before, now);
        // the window's rim and corners glide out and back as it is maximised or full screen
        let rim = self.rim_target();
        if self.rim.target() != rim {
            self.rim.set(rim, now);
        }
        // (the Timeline's body fades between the empty state and the grid; from "nothing yet" it
        // is simply there)
        use crate::view::library::Body;
        for (field, kind) in [
            (&mut self.body, Body::of(&self.library)),
            (&mut self.videos_body, Body::of_videos(&self.library)),
            (&mut self.favorites_body, Body::of_favorites(&self.library)),
            (&mut self.category_body, Body::of_category(&self.library)),
        ] {
            if *field.value() != kind {
                match *field.value() == Body::Waiting {
                    true => *field = lucidra_kit::anim::Crossfade::pages(kind, now),
                    false => {
                        field.show(kind, now);
                    }
                }
            }
        }
        self.library.hits.retitle(crate::i18n::s());
        self.follow_reflow(now);
        self.follow_settings(modal_before, now);
        let look = self.follow_look(now);
        let thumbs = {
            let mut t = self.thumbs;
            t.follow(self, now);
            t
        };
        self.thumbs = thumbs;
        let lit = self.lit_target();
        if self.lit_x.target() != lit {
            self.lit_x.set(lit, now);
        }
        self.fades
            .follow(fades_before, fades_now, self.ctx.as_ref(), now);
        // (a page that starts to grow in holds the Viewer's uploads from here, before any level
        // lands: `viewer::upload`, AC-OL-1)
        self.viewer.set_moving(self.photo_moving());
        // the Up next card fades in (it goes at once: it is gone because the next film started
        // or the user said no)
        let _ = self
            .fades
            .next
            .set(self.video.covers() && self.video.next_card.is_some(), now);
        self.follow_notes(now);
        self.follow_stage(now);
        // the floating player: a copy to leave by, the pick-up of a drag, its pill turning card
        let item = self.float_shown();
        let float = self
            .current
            .float_for(item.map(|item| crate::view::current::look(self, item, crate::i18n::s())));
        self.current.follow(float, now);
        let up = self.current.drag.is_some_and(|d| d.moved());
        self.current.lift_to(up, now);
        // a library grid that comes back (the Viewer or the Player closed, another page left)
        // is a new scroll area: the Timeline is put back where it was (AC-LIB-12), a folder's
        // starts at its top
        let grid_now = self.shown_grid();
        let from_viewer = last_photo.is_some() && !self.viewer.shown;
        let task = match (grid_now != grid_before, grid_now) {
            (true, Some(which))
                if which == Which::Videos
                    || which == Which::Search
                    || which == Which::Favorites
                    || which == Which::Category
                    || from_viewer
                    || which == Which::Timeline =>
            {
                let id = match which {
                    Which::Videos => library::VIDEOS_ID,
                    Which::Search => library::RESULTS_ID,
                    Which::Favorites => library::FAVORITES_ID,
                    Which::Category => library::CATEGORY_ID,
                    _ => library::TIMELINE_ID,
                };
                // back from the Viewer: the grid shows the photo last seen (AC-UXF-4); else
                // where it was
                let revealed = last_photo
                    .as_deref()
                    .filter(|_| from_viewer)
                    .and_then(|p| self.library.reveal(which, p, self.window_size.height));
                let y = revealed.or_else(|| self.library.scroll.get(&which).map(|s| s.0));
                match y {
                    // (a photo at the very top is a scroll to 0: the grid was left elsewhere)
                    Some(y) if y > 0.0 || revealed.is_some() => Task::batch([
                        task,
                        iced::widget::operation::scroll_to(
                            id,
                            iced::widget::scrollable::AbsoluteOffset { x: 0.0, y },
                        ),
                    ]),
                    _ => task,
                }
            }
            (true, Some(folder)) => {
                self.library.scroll.remove(&folder);
                task
            }
            _ => task,
        };
        let os_task = self
            .os_media
            .sync(
                self.settings.player.media_keys,
                self.current_item(),
                &self.player,
                &self.video,
                now,
            )
            .map(Message::OsMedia);
        self.sync_tray();
        let task = Task::batch([task, look, os_task]);
        // a dialog over the Player keeps its chrome (AC-VIDEO-3)
        self.video.set_dialog(self.modal != Modal::None);
        // a context menu or keyboard focus on a control keeps it too (AC-UXF-1)
        self.video.held = self.ctx.is_some() || lucidra_kit::focus::holding();
        // the open Up next panel keeps the film's chrome (AC-FP-8)
        self.video.panel = self.settings.player.panel;
        // the Viewer opened over the song stage: the newest wins, the stage collapses (the
        // floating player hides under the Viewer and the music plays on, §3.7)
        if self.viewer.shown || self.current_item() != Some(Item::Song) {
            self.current.expanded = false;
        }
        // one media at a time, wherever playback started (review blocker: the Music page's
        // Now playing while a film was current): music that plays is the current item — a film
        // hands over (its place saved) and a × before no longer hides it
        let mut handover = Task::none();
        if self.player.playing() {
            if self.video.shown {
                handover = self.video_msg(video::Msg::Close);
            }
            if self.settings.player.stopped {
                self.settings.player.stopped = false;
                self.current.toast = None;
                self.remember();
            }
        }
        let task = Task::batch([task, handover]);
        // position events while a song plays (about one a second), focused or not: the place
        // saved on close and at a hand-over must be current (review: an unfocused window saved
        // 0.0 s); while paused and shown, so the pill and the view show it
        let seen = self.current_item() == Some(Item::Song)
            && (self.player.playing()
                || (self.modal == Modal::None && self.focused && !self.viewer.shown));
        self.player.want_position(seen);
        // the widget's entrance (AC-FP-11; the panel's is `fades.panel`)
        if !float_before && self.float_shown().is_some() {
            let reduced = lucidra_kit::motion::reduced();
            self.current.enter(true, self.now, reduced);
        }
        self.apply();
        self.prefs.langs.follow(&self.settings.video);
        let sample = self.follow_sample();
        // the selection follows the grid (a new catalog, filter or page), and the tile the keyboard
        // went to takes the focus once it is built (after `apply`: the language is current)
        self.select.relabel(crate::i18n::s());
        let focus = self.follow_select();
        self.trash.sel.relabel(crate::i18n::s());
        let trash = self.follow_trash();
        let task = Task::batch([task, focus, trash, sample]);
        self.want_thumbs();
        // Recently played's covers, only while the Music page is on screen (owner 2026-12-12)
        if self.route() == Route::Music && !self.expanded() && !self.viewer.shown {
            let recent = (self.recent_view.as_deref()).unwrap_or(&self.settings.player.recent);
            let covers = (self.player).ask_recent_art(recent).map(Message::Player);
            return Task::batch([task, covers]);
        }
        task
    }

    pub(crate) fn step(&mut self, message: Message) -> Task<Message> {
        match message {
            // the guide, What's new and the tour (`onboarding`, `app/guide.rs`)
            Message::Guide(m) => return self.guide_update(m),
            Message::ShowWelcome => {
                // (Settings closes; the guide opens at step 1 with the settings as they are)
                self.modal = Modal::None;
                return self.open_guide(false, true);
            }
            Message::ShowWhatsNew(from) => {
                self.modal = Modal::None;
                return self.open_news(from);
            }
            // (Esc: the guide's own order, before any other thing that is open)
            // (a list that was open over it all took this one)
            Message::EscapeCaptured if lucidra_kit::dropdown::took_escape() => {}
            // (the question first, then the form it is over)
            Message::Escape | Message::EscapeCaptured
                if !self.find.open()
                    && self.modal == Modal::Settings(SettingsPage::Sources)
                    && self.servers.escape().is_some() =>
            {
                let back = self.servers.escape();
                return back.map_or(Task::none(), |m| self.servers_msg(m));
            }
            Message::Escape | Message::EscapeCaptured
                if self.onboarding_open() || self.tour.is_some() =>
            {
                return self.guide_escape();
            }
            // (the guide traps the keyboard: no other dialog or page opens under it)
            Message::OpenSettings
            | Message::ToggleShortcuts
            | Message::FocusSearch
            | Message::OpenSearch
            | Message::Open
            | Message::Go(_)
            | Message::Back
            | Message::Forward
            | Message::ArrowKey(_)
            | Message::MouseNav(_)
            | Message::PlayerKey(_)
                if self.onboarding_open() || self.tour.is_some() => {}
            Message::Ctx(m) => return self.ctx_msg(m),
            // (the Move to Trash card closes first: Esc is Cancel)
            Message::Escape | Message::EscapeCaptured if self.prefs.trash.is_some() => {
                self.prefs.trash = None;
            }
            Message::Tile(item, key, from) => return self.tile_press(item, key, from),
            Message::Select(m) => return self.select_msg(m),
            Message::Undo(m) => return self.undo_msg(m),
            Message::Trash(m) => return self.trash_msg(m),
            // one Esc closes one thing: an open menu (its submenu first) before anything else
            Message::Escape | Message::EscapeCaptured if self.ctx.is_some() => {
                match self.ctx.as_mut().and_then(|m| m.sub.take()) {
                    Some(_) => {}
                    // (dismissed: it fades out)
                    None => {
                        if let Some(m) = self.ctx.take() {
                            self.fades.dismiss(m);
                        }
                    }
                }
            }
            // (only while its own confirm is open: a second click on the closing dialog, or a
            // late message, removes nothing twice)
            Message::RemoveFolderConfirmed(id) if !matches!(self.modal, Modal::RemoveFolder(open, _) if open == id) =>
                {}
            Message::RemoveFolderConfirmed(id) => {
                let task = self.close_modal();
                return Task::batch([task, self.library_msg(library::Msg::Remove(id))]);
            }
            Message::CopyKey => {
                if self.viewer.shown && !self.video.covers() && self.modal == Modal::None {
                    return self.copy_image();
                }
            }
            Message::PlayRecent(i) => {
                // (the file is looked for off the UI thread; one that is gone is not queued)
                if let Some(r) = self.recent_shown().get(i) {
                    let path = std::path::PathBuf::from(&r.path);
                    return self.open_paths(vec![path], true, false);
                }
            }
            Message::Forwarded(items) => return self.forwarded(items),
            Message::AskRemoveFolder(id) => {
                let back = match self.modal {
                    Modal::Settings(page) => Some(page),
                    _ => None,
                };
                self.modal = Modal::RemoveFolder(id, back);
            }
            Message::ToggleXmp(true) if !self.settings.smart.xmp => {
                let back = match self.modal {
                    Modal::Settings(page) => Some(page),
                    _ => None,
                };
                self.modal = Modal::ConfirmXmp(back);
            }
            Message::ToggleXmp(true) => {}
            Message::ToggleXmp(false) => {
                self.settings.smart.xmp = false;
                self.remember();
                return self.library_msg(library::Msg::SetXmp(false));
            }
            Message::ConfirmXmp if !matches!(self.modal, Modal::ConfirmXmp(_)) => {}
            Message::ConfirmXmp => {
                let task = self.close_modal();
                self.settings.smart.xmp = true;
                self.remember();
                return Task::batch([task, self.library_msg(library::Msg::SetXmp(true))]);
            }
            Message::Go(to) => {
                // (in a series: its list again)
                if to == Route::Films && self.route() == to {
                    self.library.films.open = None;
                }
                // (a sidebar click is leaving the search, even for the page it is on)
                if self.modal == Modal::Search {
                    self.modal = Modal::None;
                }
                self.end_search();
                self.go(to)
            }
            // the expanded player's Back collapses it to the floating player (AC-FP-9)
            Message::Back if self.expanded() && self.modal == Modal::None => {
                return self.collapse();
            }
            Message::Back if self.viewer.shown && self.modal == Modal::None => {
                return self.close_viewer();
            }
            Message::Back => {
                if self.history.back() {
                    self.nav_back = true;
                    self.arrived();
                }
            }
            Message::MouseNav(back) => {
                if self.viewer.shown && !self.video.covers() && self.modal == Modal::None {
                    let go = if back {
                        viewer::Go::Previous
                    } else {
                        viewer::Go::Next
                    };
                    return self.viewer_msg(viewer::Msg::Go(go));
                }
                return self.step(if back {
                    Message::Back
                } else {
                    Message::Forward
                });
            }
            // (the history behind the Viewer stays as it is; a film over it is not the Viewer)
            Message::Forward if self.viewer.shown && !self.video.covers() => {}
            Message::Forward => {
                if self.history.forward() {
                    self.arrived();
                }
            }
            // (Alt+arrows pan a zoomed film; they are not history then, AC-VZ-2)
            Message::ArrowKey(_) if self.video.covers() && self.video.zoomed() => {}
            Message::ArrowKey(left) => {
                // as seen: the back button is at the left in LTR, at the right in RTL
                let back = left != self.rtl();
                return self.step(if back {
                    Message::Back
                } else {
                    Message::Forward
                });
            }
            Message::ToggleSidebar => {
                self.settings.sidebar.collapsed ^= true;
                self.side.set(!self.settings.sidebar.collapsed, self.now);
                self.remember();
            }
            Message::ToggleGroup(g) => {
                let closed = &mut self.settings.sidebar.closed_groups;
                match closed.iter().position(|c| c == g.id()) {
                    Some(i) => {
                        closed.remove(i);
                    }
                    None => closed.push(g.id().to_string()),
                }
                let open = self.group_open(g);
                self.group_x[g.index()].set(open, self.now);
                self.remember();
            }
            Message::OpenSettings => {
                let was_open = !matches!(self.modal, Modal::None);
                if matches!(self.modal, Modal::Settings(_)) {
                    // open already: Ctrl+, goes to its search
                    return iced::widget::operation::focus(SETTINGS_SEARCH_ID);
                }
                self.modal = Modal::Settings(SettingsPage::Appearance);
                self.find.clear();
                self.mark = None;
                if !was_open {
                    return self.remember_focus();
                }
            }
            Message::SettingsAt(page, spot) => {
                return Task::batch([self.remember_focus(), self.open_spot(page, spot)]);
            }
            Message::SettingsPage(p) => {
                self.modal = Modal::Settings(p);
                self.mark = None;
                return self.servers_msg(crate::servers::Msg::Page(None));
            }
            Message::SettingsSearch(query) => {
                if matches!(self.modal, Modal::Settings(_)) {
                    self.find.typed(query);
                }
            }
            Message::SearchMove(by) => {
                if self.modal == Modal::Search {
                    self.search_move(by);
                } else if matches!(self.modal, Modal::Settings(_)) && self.find.open() {
                    self.find.step(by);
                } else if self.modal == Modal::None
                    && self.current_item() == Some(Item::Song)
                    && !self.viewer.shown
                {
                    // (↑ / ↓ with no search open: the queue's cursor or the volume)
                    let key = if by < 0 {
                        PlayerKey::Up
                    } else {
                        PlayerKey::Down
                    };
                    return self.player_msg(player::Msg::Key(key));
                }
            }
            Message::SettingsSearchGo => {
                if let Some(hit) = self.find.open().then(|| self.find.hit(self.find.at)) {
                    return hit.map_or(Task::none(), |e| self.open_hit(e));
                }
            }
            Message::SettingsSearchPick(i) => {
                if let Some(e) = self.find.hit(i) {
                    return self.open_hit(e);
                }
            }
            Message::MarkTick(now) => {
                if let Some((_, since)) = self.mark
                    && now.duration_since(since) >= settings_search::MARK
                {
                    // (it fades back, and goes once it has)
                    self.fade_mark(false, now);
                    if !self.mark_fade.moving(now) {
                        self.mark = None;
                    }
                }
            }
            Message::ToggleShortcuts => match self.modal {
                Modal::Shortcuts => return self.close_modal(),
                Modal::None => {
                    self.modal = Modal::Shortcuts;
                    return self.remember_focus();
                }
                Modal::Settings(_) | Modal::Search => self.modal = Modal::Shortcuts,
                Modal::RemoveFolder(..)
                | Modal::ClearCache
                | Modal::Welcome
                | Modal::WhatsNew
                | Modal::ConfirmXmp(_)
                | Modal::OpenLink
                | Modal::EmptyTrash => {}
            },
            Message::CloseModal => return self.close_modal(),
            Message::Activity(m) => return self.activity_msg(m),
            Message::Storage(m) => return self.storage_msg(m),
            Message::ClearCacheConfirmed => {
                let task = self.close_modal();
                return Task::batch([task, self.library_msg(library::Msg::ClearCache)]);
            }
            // Esc closes the open card first, back to what opened it (AC-ACT-2b)
            Message::Escape if self.card.is_some() && self.modal == Modal::None => {
                return self.close_card();
            }
            // Esc (AC-FP-9): the Player's own order (a menu, the resume card, full screen), then
            // the Up next panel, then the expanded player collapses to the floating player
            // Esc during a drag of the floating player: it goes back to its corner (review)
            Message::Escape | Message::EscapeCaptured if self.modal == Modal::Search => {
                return self.search_escape();
            }
            Message::EscapeCaptured if self.video.goto.is_some() => {
                return self.video_msg(video::Msg::GoTo(video::GoTo::Leave));
            }
            Message::EscapeCaptured if self.video.cut_typing() => {
                return self.video_msg(video::Msg::Cut(video::Cut::Leave));
            }
            Message::EscapeCaptured if self.video.marks.naming.is_some() => {
                return self.video_msg(video::Msg::Marks(video::Marks::Leave));
            }
            // (its field has the keyboard, so the captured Esc counts)
            Message::Escape | Message::EscapeCaptured if self.modal == Modal::OpenLink => {
                return self.close_modal();
            }
            // People: Esc closes the merge card, or ends naming (the field has the keyboard, so the
            // captured Esc counts too)
            Message::Escape | Message::EscapeCaptured
                if self.library.people.naming.is_some()
                    || self.library.people.merging.is_some() =>
            {
                self.library.people.naming = None;
                self.library.people.merging = None;
            }
            Message::Escape if self.current.drag.is_some() => self.current.drag = None,
            Message::Escape if self.modal == Modal::None && self.video.covers() => {
                if !self.video.escape_inside() && self.settings.player.panel {
                    self.settings.player.panel = false;
                    self.remember();
                    return Task::none();
                }
                let (task, fx) = self.video.escape(&mut self.settings);
                if fx.save {
                    self.remember();
                }
                return task.map(Message::Video);
            }
            Message::Escape if self.modal == Modal::None && self.song_expanded() => {
                if self.sheet_open() {
                    self.settings.player.panel = false;
                    self.remember();
                } else {
                    return self.collapse();
                }
            }
            // Esc in the name field (it keeps its own Esc: the shell hears it captured)
            Message::Escape | Message::EscapeCaptured
                if self.modal == Modal::None
                    && self.viewer.shown
                    && self.viewer.edits.renaming.is_some() =>
            {
                return self.viewer_msg(viewer::Msg::Files(viewer::files::Act::Cancel));
            }
            Message::Escape if self.modal == Modal::None && self.viewer.shown => {
                let (task, fx) = self.viewer.escape(&mut self.settings.viewer);
                if fx.save {
                    self.remember();
                }
                return task.map(Message::Viewer);
            }
            Message::Escape if self.modal == Modal::None && self.player.focus.is_some() => {
                self.player.focus = None;
            }
            // Esc ends a selection (the grid's own Esc, before a search ends)
            Message::Escape if self.modal == Modal::None && self.select.active() => {
                self.select.clear();
            }
            // Esc closes the Music filter's checklist, or empties its suggestions
            Message::Escape | Message::EscapeCaptured
                if self.modal == Modal::None && self.library.music.escape() => {}
            // Esc ends a search: the page you came from is back where it was
            Message::Escape | Message::EscapeCaptured
                if self.modal == Modal::None && !self.search.is_empty() =>
            {
                self.end_search();
            }
            Message::Escape => {
                if matches!(self.modal, Modal::Settings(_)) && self.find.open() {
                    self.find.clear();
                } else if self.modal != Modal::None {
                    return self.close_modal();
                }
            }
            // (the Settings search field let go of the focus: Esc clears the results and the field
            // keeps the caret; with nothing typed it closes the dialog, as a free Esc)
            Message::EscapeCaptured => {
                if matches!(self.modal, Modal::Settings(_)) {
                    if self.find.open() {
                        self.find.clear();
                        return iced::widget::operation::focus(SETTINGS_SEARCH_ID);
                    }
                    return self.close_modal();
                }
            }
            // (Ctrl+K and Ctrl+F: the title bar's field, its text selected; a dialog or the
            // Viewer covers the bar: nothing to focus)
            Message::FocusSearch => return self.open_search(true),
            Message::OpenSearch => return self.open_search(false),
            Message::Search(text) => {
                self.search = text;
                self.search_sel = None;
                match self.search_link() {
                    // (nothing to look for: it is not a name)
                    Some(_) => self.library.clear_search(),
                    None => self.library.search(&self.search),
                }
            }
            Message::SearchSubmit => return self.search_submit(),
            Message::SearchPick(pick) => return self.search_pick(pick),
            Message::SearchForget(i) => self.search_forget(i),
            Message::SearchForgetAll => self.search_forget_all(),
            Message::ShuffleAllMusic => return self.shuffle_all_music(),
            Message::Mode(m) => {
                self.settings.appearance.mode = m;
                self.remember();
            }
            Message::LightTheme(id) => {
                self.settings.appearance.light_theme = id.to_string();
                self.remember();
            }
            Message::DarkTheme(id) => {
                self.settings.appearance.dark_theme = id.to_string();
                self.remember();
            }
            Message::Language(lang) => {
                self.settings.appearance.language = lang.code().to_string();
                i18n::set(self.lang());
                self.find.refresh();
                self.video.relabel();
                self.remember();
            }
            Message::ReduceMotion(on) => {
                self.settings.appearance.reduce_motion = on;
                self.remember();
            }
            Message::OsTheme(mode) => {
                self.os_dark = match mode {
                    iced::theme::Mode::Dark => Some(true),
                    iced::theme::Mode::Light => Some(false),
                    iced::theme::Mode::None => None,
                };
            }
            Message::OsSaver(on) => self.os_saver(on),
            Message::Chrome(event) => return self.chrome(event, Instant::now()),
            Message::Warm(step) => {
                let busy = self.viewer.shown || self.video.covers();
                return self.warm.step(step, busy).map(Message::Warm);
            }
            Message::Opened(id) => {
                self.window = Some(id);
                // (`--tray`: this window never shows; where no tray exists it minimises)
                let hidden = std::mem::take(&mut self.tray_start).then(|| self.start_hidden(id));
                if let Some((data, cache)) = self.library_paths.take() {
                    self.library.declined = self.declined();
                    self.library.start(
                        data,
                        cache,
                        &self.settings.library,
                        crate::saver::hold_bits(),
                        self.settings.smart.xmp,
                        &self.settings.smart,
                    );
                }
                self.video.opened_window(id);
                return Task::batch([
                    self.open_servers(),
                    hidden.unwrap_or_else(Task::none),
                    crate::warm::later(crate::warm::AFTER, crate::warm::Step::Start)
                        .map(Message::Warm),
                    snap::install(id),
                    self.updates.start(&self.settings),
                    self.viewer.opened_window(id).map(Message::Viewer),
                    window::scale_factor(id).map(Message::Scale),
                    window::monitor_size(id).map(Message::MonitorSize),
                    self.show_pending(),
                ]);
            }
            // (the whole factor: the OS's is what is left of it after the interface size's)
            Message::Scale(f) if f.is_finite() && f > 0.0 => {
                self.os_scale = f / self.scale_factor();
                return self.rescaled();
            }
            Message::Scale(_) => {}
            Message::Rescaled(f) if f.is_finite() && f > 0.0 => {
                self.os_scale = f;
                return Task::batch([self.rescaled(), self.ask_monitor()]);
            }
            Message::Rescaled(_) => {}
            Message::MonitorSize(Some(size)) => {
                let before = self.ui_percent();
                self.screen = Some(lucidra_core::scale::os_logical(
                    (size.width, size.height),
                    before,
                ));
                return self.interface_changed(before);
            }
            Message::MonitorSize(None) => {}
            Message::InterfaceSize(size) => {
                let before = self.ui_percent();
                self.settings.appearance.interface_size = size;
                self.remember();
                return self.interface_changed(before);
            }
            Message::ReduceTransparency(on) => {
                self.settings.appearance.reduce_transparency = on;
                self.apply();
                self.remember();
            }
            // (a click on the style already shown, with nothing chosen yet, changes nothing: it
            // must not turn the theme's own default into a saved choice)
            Message::Glass(style)
                if self.settings.appearance.glass.is_none() && style == self.glass_style() => {}
            Message::Glass(style) => {
                self.settings.appearance.glass = Some(style);
                self.apply();
                self.remember();
            }
            Message::Updates(msg) => return self.updates_msg(msg),
            Message::Focus(on) => {
                self.focused = on;
                // (minimised or not: the film's pictures are held back while nobody sees them)
                match (on, self.window) {
                    (true, _) => {
                        self.video.set_hidden(false);
                        self.viewer.set_hidden(false);
                        return self.updates.on_focus(&self.settings, self.now);
                    }
                    (false, Some(id)) => {
                        return window::is_minimized(id)
                            .map(|m| Message::Minimised(m.unwrap_or(false)));
                    }
                    (false, None) => {}
                }
            }
            Message::Minimised(hidden) => {
                self.video.set_hidden(hidden);
                self.viewer.set_hidden(hidden);
            }
            Message::SnapHot(hot) => self.maximise_hot = hot,
            Message::Wallpaper(scope, at) => return self.wallpaper_at(scope, at),
            Message::WindowMoved(p) => {
                // (iced divides the position by the interface size too: remembered in the OS's)
                let k = self.scale_factor();
                if !self.settings.window.maximized {
                    self.settings.window.x = Some((p.x * k).round() as i32);
                    self.settings.window.y = Some((p.y * k).round() as i32);
                    self.remember();
                }
                // another monitor may have another size (Auto): ask (an event, not a poll)
                return self.ask_monitor();
            }
            Message::WindowResized(id, size) => {
                self.window_size = size;
                // (a grid that now fits its area is not reported again by iced)
                self.library.resized(self.grid_area());
                let _ = self
                    .video
                    .update(video::Msg::Viewport(size), &mut self.settings);
                return Task::batch([
                    window::is_maximized(id).map(move |m| Message::Maximized(size, m)),
                    // (a tour's targets moved)
                    self.tour_resized(),
                ]);
            }
            Message::Maximized(size, maximized) => {
                let k = self
                    .settings
                    .appearance
                    .interface_size
                    .percent(self.screen, self.settings.appearance.auto_percent)
                    as f32
                    / 100.0;
                let (width, height) = (size.width * k, size.height * k);
                // Windows reports a minimised window as 160 x 28 and not maximised, smaller than any
                // window we allow (the Player's): nothing to come back to (owner 2026-12-22: the
                // next start forgot that the window was maximised)
                let least = crate::video::PLAYER_MIN;
                if !maximized && (width < least.width || height < least.height) {
                    return Task::none();
                }
                let w = &mut self.settings.window;
                // a maximised window keeps the size it returns to, and so does the library when
                // the Player's window is smaller than the library's least
                if !maximized && settings::Window::fits(width, height) {
                    w.width = width;
                    w.height = height;
                }
                w.maximized = maximized;
                self.remember();
            }
            Message::CloseRequested(id) => return self.close_requested(id),
            Message::FocusedBefore(id) => self.focus_before = Some(id),
            Message::Player(msg) => return self.player_msg(msg),
            Message::PlayerKey(key) => {
                // (a key on the song stage restarts its chrome's idle clock)
                self.current.touch(Instant::now());
                // (the Viewer's and the expanded Player's keys take ← → Space while they are
                // shown; after × nothing is current and the keys do nothing, AC-FP-10)
                if self.modal != Modal::None || self.viewer.shown || self.video.covers() {
                    return Task::none();
                }
                match self.current_item() {
                    Some(Item::Song) => return self.player_msg(player::Msg::Key(key)),
                    // a film in the floating card: play / pause, ±10 s, mute
                    Some(Item::Video) => {
                        let k = match key {
                            PlayerKey::PlayPause => video::Key::PlayPause,
                            PlayerKey::SeekBack => video::Key::Jump { forward: false },
                            PlayerKey::SeekForward => video::Key::Jump { forward: true },
                            PlayerKey::Mute => video::Key::Mute,
                            _ => return Task::none(),
                        };
                        return self.video_msg(video::Msg::Key(k));
                    }
                    None => {}
                }
            }
            Message::Viewer(msg) => {
                // a dialog over the Viewer keeps its keys from it
                if self.modal != Modal::None && matches!(msg, viewer::Msg::Key(_)) {
                    return Task::none();
                }
                return self.viewer_msg(msg);
            }
            Message::Video(msg) => {
                // a dialog over the Player keeps its keys from it
                let over = self.modal != Modal::None || self.prefs.trash.is_some();
                if over && matches!(msg, video::Msg::Key(_)) {
                    return Task::none();
                }
                return self.video_msg(msg);
            }
            Message::Zoom(msg) => return self.zoom(msg),
            Message::MusicView(v) => {
                // (Ctrl+1 over a photo is its 100 %)
                let here = self.route() == Route::Music && !self.searching() && !self.viewer.shown;
                return match here {
                    true => self.library_msg(library::Msg::MusicPage(library::Music::View(v))),
                    false => Task::none(),
                };
            }
            Message::Held(m) => lucidra_kit::wrap::set_held(m),
            Message::Library(msg) => return self.library_msg(msg),
            Message::Current(msg) => {
                // (a dialog keeps the page's keys; its own presses still act)
                if self.modal != Modal::None && matches!(msg, current::Msg::Toggle) {
                    return Task::none();
                }
                return self.current_msg(msg);
            }
            Message::StartLast(on) => {
                self.settings.general.start_last = on;
                self.remember();
            }
            Message::ClearResume => {
                self.settings.video.resume.clear();
                self.remember();
            }
            Message::OpenLink(url) => {
                // ponytail: a launcher that fails is silent (the link is also readable in the page);
                // a friendly line comes with the first place that needs it.
                let _ = std::thread::Builder::new()
                    .name("lucidra-open-link".into())
                    .spawn(move || {
                        let _ = lucidra_platform::reveal::open_url(url);
                    });
            }
            Message::ViewerLoop(on) => {
                self.settings.viewer.loop_ends = on;
                self.remember();
            }
            Message::ViewerSlideshowInterval(secs) => {
                return self.viewer_msg(viewer::Msg::Slideshow(
                    viewer::slideshow::Msg::SetInterval(secs),
                ));
            }
            Message::ViewerSlideshowShuffle(on) => {
                return self.viewer_msg(viewer::Msg::Slideshow(
                    viewer::slideshow::Msg::SetShuffle(on),
                ));
            }
            Message::ViewerSlideshowTransition(t) => {
                return self.viewer_msg(viewer::Msg::Slideshow(
                    viewer::slideshow::Msg::SetTransition(t),
                ));
            }
            Message::Hwdec(on) => {
                self.settings.player.hwdec = on;
                self.video.set_hwdec(on);
                self.remember();
            }
            Message::MediaKeys(on) => {
                self.settings.player.media_keys = on;
                if !on {
                    self.os_media.unregister();
                }
                self.remember();
            }
            Message::Prefs(msg) => return self.prefs_msg(msg),
            Message::UpdateCheck(on) => {
                self.settings.general.update_check = on;
                self.remember();
            }
            Message::Tray(ev) => return self.tray_event(ev),
            Message::OsMediaHwnd(h) => self.os_media.set_hwnd(h),
            Message::OsMedia(os_media::Msg::Cover(key, bytes)) => {
                self.os_media.cover_loaded(key, bytes);
            }
            Message::OsMedia(os_media::Msg::Event(ev)) => {
                // (off in Settings: no control from the keyboard either; a key and the shell's
                // copy of the same press count once)
                if self.settings.player.media_keys
                    && self.os_media.accept(ev, self.now)
                    && let Some(msg) =
                        os_media::to_app_message(ev, self.current_item(), &self.player, &self.video)
                {
                    return self.step(msg);
                }
            }
            Message::Open => return pick_media(),
            Message::Link(m) => return self.link_msg(m),
            Message::Servers(m) => return self.servers_msg(m),
            Message::Sample(m) => return self.sample_msg(m),
            Message::OpenMenu => {
                return crate::onboarding::anchor::find_one(links::OPEN_BUTTON)
                    .map(Message::OpenMenuAt);
            }
            Message::OpenMenuAt(at) => return self.open_menu_at(at),
            Message::OriginMenu(shelf) => {
                return crate::onboarding::anchor::find_one(crate::origin::Shelf::CHIP)
                    .map(move |at| Message::OriginMenuAt(shelf, at));
            }
            Message::OriginMenuAt(shelf, at) => {
                let Some(b) = at else {
                    return Task::none();
                };
                let x = if self.rtl() { b.x + b.width } else { b.x };
                let at = Point::new(x, b.y + b.height + 6.0);
                return self.ctx_msg(context::Msg::Open(Place::Origin(shelf), at, false));
            }
            Message::SortMenu(page) => {
                return crate::onboarding::anchor::find_one(crate::view::sort::CHIP)
                    .map(move |at| Message::SortMenuAt(page, at));
            }
            Message::SortMenuAt(page, at) => {
                let Some(b) = at else {
                    return Task::none();
                };
                // (from the button's start; at the end of Folders it ends where the button ends)
                let x = match self.rtl() == (page == lucidra_core::sorting::SortPage::Folders) {
                    true => b.x,
                    false => b.x + b.width,
                };
                let at = Point::new(x, b.y + b.height + 4.0);
                return self.ctx_msg(context::Msg::Open(Place::Sort(page), at, false));
            }
            Message::Picked(paths) => return self.open_paths(paths, true, false),
            Message::DropOver(held) => {
                match (held, self.drop_over.on()) {
                    (Some(held), false) => self.drop_over.show(held, self.now),
                    (None, true) => self.drop_over.hide(self.now),
                    _ => {}
                }
                return Task::none();
            }
            Message::Dropped(path) => {
                self.drop_over.hide(self.now);
                if video::m3u::is_playlist(&path) {
                    return self.read_list(path);
                }
                // a subtitle on the Player is added (AC-VIDEO-7); a film opens it
                if self.video.covers() && lucidra_player::video::is_subtitle(&path) {
                    self.video.add_subtitle(&path);
                    return Task::none();
                }
                if lucidra_player::video::is_video(&path) {
                    return self.open_video(path);
                }
                if lucidra_media::image::format::is_image(&path) {
                    return self.open_paths(vec![path], false, false);
                }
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
                return Task::batch(tasks);
            }
            Message::LookShot(ticket, shot, at) => {
                if self.look_fade.arrive(ticket, shot, at) {
                    self.look_fade.settle(self.live_look());
                }
            }
            Message::Tick(now) => {
                // (each animation's own state steps by the one clock, only if it moves)
                self.fades.tick(now);
                if self.fades.hero.moving() {
                    crate::trace::frame(now);
                }
                self.pages.prune(now);
                self.viewer.prune_slide(now);
                self.viewer.slideshow.prune(now);
                self.notes.prune(now);
                self.body.prune(now);
                self.videos_body.prune(now);
                self.favorites_body.prune(now);
                self.category_body.prune(now);
                self.stage.prune(now);
                if self
                    .reflow
                    .as_ref()
                    .is_some_and(|r| !lucidra_kit::motion::Moving::moving(r, now))
                {
                    self.reflow = None;
                }
                self.drop_over.prune(now);
                self.look_fade.prune(now);
                if self.look_fade.expire(now) {
                    self.look_fade.settle(self.live_look());
                }
                self.settings_pages.prune(now);
                self.settings_find.prune(now);
                self.search_find.prune(now);
                self.library.prune_tree(now);
                self.player.prune_art(now);
                self.player.list.prune(now);
                self.current.exit.prune(now);
                let mut tasks = Vec::new();
                // (what the Viewer held while the page grew in or the photo slid is let go now:
                // the photo on screen first, then a neighbour a frame, AC-OL-1)
                tasks.push(self.viewer.pump(self.photo_moving()).map(Message::Viewer));
                if self.viewer.gliding() {
                    tasks.push(self.update(Message::Viewer(viewer::Msg::Frame(now))));
                }
                // (the film's zoom glide steps by the same clock, only while it runs)
                if self.video.zoom_gliding() {
                    tasks.push(self.update(Message::Video(video::Msg::Frame(now))));
                }
                if self.library.fading() {
                    tasks.push(self.update(Message::Library(library::Msg::Frame(now))));
                }
                if self.current.moving() {
                    tasks.push(self.update(Message::Current(current::Msg::Frame(now))));
                }
                // (a rectangle held near the grid's edge scrolls it, on this same clock)
                if self.select.sweeping() {
                    tasks.push(self.update(Message::Select(crate::select::Msg::Frame(now))));
                }
                return Task::batch(tasks);
            }
            Message::Frame => {
                if let Some(start) = self.measure.take() {
                    println!(
                        "PERF first_frame_ms={:.1}",
                        start.elapsed().as_secs_f64() * 1e3
                    );
                    self.os_media.shutdown();
                    return iced::exit();
                }
            }
        }
        Task::none()
    }
}
