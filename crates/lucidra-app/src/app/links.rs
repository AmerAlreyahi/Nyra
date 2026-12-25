// SPDX-License-Identifier: GPL-3.0-or-later
//! Opening a link and playlist files (docs/specs/player-features.md AC-PF-9, AC-PF-10). A link is played
//! only by the user's own press on Open or on its row: a playlist that starts with one asks first.

use super::*;
use crate::video::{m3u, playlist::Playlist};
use lucidra_core::{film, tube};
use std::path::PathBuf;

/// The link field's id (it has the keyboard when the dialog opens).
pub const FIELD: &str = "open-link";
/// The Open button's (its menu hangs from it).
pub const OPEN_BUTTON: &str = "open-button";

/// What the "Open a link" dialog holds.
#[derive(Debug, Clone, Default)]
pub struct Form {
    pub text: String,
    /// Open was pressed and this is not an address Nyra plays.
    pub bad: bool,
    /// The playlist the link is the first of.
    list: Option<Playlist>,
}

#[derive(Debug, Clone)]
pub enum LinkMsg {
    /// Ctrl+N, "Open a link…".
    Ask,
    Typed(String),
    Open,
    /// A link dropped on the window, or "Play this link" in the search: played at once (the drop, the press,
    /// is the user's word).
    Play(String),
    /// "Open a playlist…": the dialog, what it picked, what that lists.
    PickList,
    ListPicked(Option<PathBuf>),
    ListRead(Vec<PathBuf>),
    /// "Save as playlist…": the dialog, where to, how it went.
    SaveList,
    ListTo(Option<PathBuf>),
    ListSaved(bool),
    /// The links that were opened (`opened.rs`): all or one row, a heart, one or all of them forgotten, Settings'
    /// switch, their pictures.
    All(bool),
    Keep(String),
    Forget(String),
    Clear,
    Remember(bool),
    PictureDue(PathBuf),
    TakePicture(Option<PathBuf>),
    Pictures(Vec<(String, lucidra_media::image::Rgba)>),
}

/// The address the Player keeps for a link: YouTube's without what says who shared it.
fn plain(link: PathBuf) -> PathBuf {
    tube::of(&link).map_or(link, |p| p.address().into())
}

fn link(m: LinkMsg) -> Message {
    Message::Link(m)
}

impl State {
    pub(super) fn link_msg(&mut self, msg: LinkMsg) -> Task<Message> {
        match msg {
            LinkMsg::Ask => {
                return self.ask_link(Form::default());
            }
            LinkMsg::Typed(text) => {
                self.link.text = text;
                self.link.bad = false;
            }
            LinkMsg::Open if self.modal == Modal::OpenLink => match film::link(&self.link.text) {
                Some(link) if !film::is_web_page(&link) => {
                    let list = self.link.list.take();
                    self.link = Form::default();
                    let closed = self.close_modal();
                    let path = plain(link.clone().into());
                    let list = list.filter(|l| l.entries.first().is_some_and(|e| e.path == path));
                    let opened = self.play_link(&link, list.unwrap_or_default());
                    return Task::batch([closed, opened]);
                }
                _ => self.link.bad = true,
            },
            LinkMsg::Open => {}
            LinkMsg::Play(words) => {
                let question = !matches!(
                    self.modal,
                    Modal::None | Modal::Settings(_) | Modal::Search | Modal::Shortcuts
                );
                if let (Some(link), false) = (film::link(&words), question) {
                    if film::is_web_page(&link) {
                        // (the dialog says why, with the address in it)
                        return self.ask_link(Form {
                            text: link,
                            bad: true,
                            list: None,
                        });
                    }
                    self.end_search();
                    self.ctx = None;
                    self.modal = Modal::None;
                    return self.play_link(&link, Playlist::default());
                }
            }
            LinkMsg::PickList => {
                let s = i18n::s();
                let dialog = rfd::AsyncFileDialog::new()
                    .set_title(s.p_list_files)
                    .add_filter(s.p_list_files, m3u::EXTENSIONS);
                return Task::perform(
                    async move { dialog.pick_file().await.map(|h| h.path().to_path_buf()) },
                    |p| link(LinkMsg::ListPicked(p)),
                );
            }
            LinkMsg::ListPicked(None) | LinkMsg::ListTo(None) => {}
            LinkMsg::ListPicked(Some(path)) => return self.read_list(path),
            LinkMsg::ListRead(paths) => return self.play_list_of(paths),
            LinkMsg::SaveList => {
                let s = i18n::s();
                let v = &self.video;
                let folder = v.path.as_deref().filter(|_| !v.online());
                let mut dialog = rfd::AsyncFileDialog::new()
                    .set_title(s.p_list_files)
                    .add_filter(s.p_list_files, &["m3u8"])
                    .set_file_name("Nyra.m3u8");
                if let Some(dir) = folder.and_then(std::path::Path::parent) {
                    dialog = dialog.set_directory(dir);
                }
                return Task::perform(
                    async move { dialog.save_file().await.map(|h| h.path().to_path_buf()) },
                    |p| link(LinkMsg::ListTo(p)),
                );
            }
            LinkMsg::ListTo(Some(to)) => {
                let dir = to.parent().unwrap_or(std::path::Path::new(""));
                let v = &self.video;
                let films = v.list.entries.iter().map(|e| (e.path.as_path(), e.length));
                // (a film the library does not hold is a list of itself)
                let alone = v.path.as_deref().filter(|_| v.list.is_empty());
                let text = m3u::write(films.chain(alone.map(|p| (p, v.duration))), dir);
                return Task::perform(
                    crate::jobs::blocking("lucidra-video-job", move || {
                        m3u::save(&to, &text).is_ok()
                    }),
                    |ok| link(LinkMsg::ListSaved(ok == Some(true))),
                );
            }
            LinkMsg::ListSaved(ok) => {
                let s = i18n::s();
                let words = if ok { s.p_list_saved } else { s.p_list_failed };
                self.video.say(words.to_string());
            }
            m => return self.opened_msg(m),
        }
        Task::none()
    }

    /// Plays `link`, in `list`. YouTube's says which video and from where; with no list of ours, its own is
    /// fetched beside it.
    fn play_link(&mut self, link: &str, list: Playlist) -> Task<Message> {
        let path = plain(link.into());
        let Some(page) = tube::page(link) else {
            return self.open_video_in(path, list);
        };
        let own = list.is_empty();
        let opened = self.open_video_at(path, list, page.at.map(f64::from));
        if !own {
            return opened;
        }
        let listed = self.video.list_with(page, &self.settings);
        Task::batch([opened, listed.map(Message::Video)])
    }

    /// The app itself, not a test or a golden: it has a library of its own.
    pub(crate) fn real_run(&self) -> bool {
        self.real
    }

    /// The typed search is a link, written whole.
    pub fn search_link(&self) -> Option<String> {
        self.search
            .contains("://")
            .then(|| film::link(&self.search))
            .flatten()
    }

    /// The Open button's menu, hanging from it.
    pub(super) fn open_menu_at(&mut self, at: Option<iced::Rectangle>) -> Task<Message> {
        let Some(b) = at else {
            return Task::none();
        };
        let x = if self.rtl() { b.x } else { b.x + b.width };
        let at = Point::new(x, b.y + b.height + 6.0);
        self.ctx_msg(context::Msg::Open(Place::OpenButton, at, false))
    }

    fn ask_link(&mut self, form: Form) -> Task<Message> {
        // (never over a question that waits for its answer, or the welcome guide)
        match self.modal {
            Modal::None => self.link = form,
            Modal::Settings(_) | Modal::Search | Modal::Shortcuts => self.link = form,
            _ => return Task::none(),
        }
        self.ctx = None;
        self.modal = Modal::OpenLink;
        Task::batch([self.remember_focus(), iced::widget::operation::focus(FIELD)])
    }

    /// Reads the playlist file `path` (a worker thread), then plays what it lists.
    pub(super) fn read_list(&mut self, path: PathBuf) -> Task<Message> {
        Task::perform(
            crate::jobs::blocking("lucidra-video-job", move || m3u::read(&path)),
            |paths| link(LinkMsg::ListRead(paths.unwrap_or_default())),
        )
    }

    /// A playlist's films from the first; one of music alone goes to the music player.
    fn play_list_of(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        let plays = |p: &PathBuf| film::is_link(p) || lucidra_player::video::is_video(p);
        if !paths.iter().any(plays) && !paths.is_empty() {
            return self.open_paths(paths, true, false);
        }
        let films = paths.into_iter().filter(plays).map(plain).collect();
        let list = Playlist::listed(self.library.catalog.as_deref(), films);
        let Some(first) = list.entries.first().map(|e| e.path.clone()) else {
            match self.video.covers() {
                true => self.video.say(i18n::s().p_list_empty.to_string()),
                false => self.notify(crate::activity::New::info(
                    crate::activity::What::PlaylistEmpty,
                )),
            }
            return Task::none();
        };
        match film::is_link(&first) {
            true => self.ask_link(Form {
                text: first.to_string_lossy().into_owned(),
                bad: false,
                list: Some(list),
            }),
            false => self.open_video_in(first, list),
        }
    }
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod links_tests;
