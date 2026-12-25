// SPDX-License-Identifier: GPL-3.0-or-later
//! The links the user opened (docs/specs/links.md): written down once they play, with a small picture taken from what
//! is playing. Nothing is asked of the internet for the list.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use iced::widget::image::Handle;
use lucidra_core::settings_links::Opened;
use lucidra_media::image::{Rgba, thumb};

use super::links::LinkMsg;
use super::*;

/// A link's picture: its longer side.
const SIDE: u32 = 480;

/// What the Videos page knows of the links beside the settings' list.
#[derive(Debug, Default)]
pub struct Links {
    pub pictures: HashMap<String, Handle>,
    /// They were read from the disk.
    asked: bool,
    /// All of them show, not one row.
    pub all: bool,
    /// The link playing is written down; its picture was asked for (the file the engine writes).
    noted: Option<PathBuf>,
    taken: Option<(String, PathBuf)>,
}

/// The file of `address`'s picture in `dir`.
fn file(dir: &Path, address: &str) -> PathBuf {
    let id = lucidra_library::ident::of_text(address);
    dir.join(format!(
        "{}.jpg",
        lucidra_core::remote::hex(id.first_chunk().expect("32 bytes"))
    ))
}

fn msg(m: LinkMsg) -> Message {
    Message::Link(m)
}

impl State {
    fn links_dir(&self) -> Option<PathBuf> {
        Some(self.library.cache_dir()?.join("links"))
    }

    /// `address` is in the list, and the list is kept.
    fn listed(&self, address: &str) -> bool {
        let v = &self.settings.video;
        v.keep_links && v.links.iter().any(|l| l.address == address)
    }

    /// After every message of the Player: the link that plays is written down, then its picture asked for.
    pub(super) fn follow_link(&mut self) -> Task<Message> {
        let v = &self.video;
        // (something else plays, or nothing: the same link is new again the next time)
        if v.path != self.links.noted {
            self.links.noted = None;
        }
        let (Some(path), true, true) = (&v.path, v.has_begun(), v.online()) else {
            return Task::none();
        };
        if !self.settings.video.keep_links {
            return Task::none();
        }
        let Some(address) = path.to_str().map(String::from) else {
            return Task::none();
        };
        let (fresh, path_now) = (self.links.noted.as_ref() != Some(path), path.clone());
        if fresh {
            self.links.noted = Some(path.clone());
            let secs = v
                .duration
                .filter(|d| d.is_finite() && *d >= 1.0)
                .map_or(0, |d| d as u32);
            let link = Opened {
                address: address.clone(),
                title: v.title(),
                secs,
                day: crate::library::today(),
                kept: false,
            };
            self.settings.video.opened(link);
            self.library.links = self.settings.video.links.len();
            self.remember();
        }
        let wants = self
            .settings
            .video
            .links
            .iter()
            .any(|l| l.address == address)
            && !self.links.pictures.contains_key(&address);
        if !fresh || !wants || self.links_dir().is_none() {
            return Task::none();
        }
        // (once, after a while: the engine tells of no positions while the controls are hidden)
        let path = path_now;
        let wait = crate::jobs::blocking("lucidra-link-picture", || {
            std::thread::sleep(lucidra_kit::motion::LINK_PICTURE)
        });
        Task::perform(wait, move |_| msg(LinkMsg::PictureDue(path.clone())))
    }

    /// The link has played for a moment: a picture of it, if it still plays.
    fn take_link_picture(&mut self, path: &Path) -> Task<Message> {
        let same = self.video.path.as_deref() == Some(path) && self.video.loaded;
        let wanted = path.to_str().filter(|a| same && self.listed(a));
        let (Some(dir), Some(address)) = (self.links_dir(), wanted) else {
            return Task::none();
        };
        let to = file(&dir, address).with_extension("png");
        self.links.taken = Some((address.into(), to.clone()));
        Task::perform(
            crate::jobs::blocking("lucidra-link-picture", move || {
                std::fs::create_dir_all(&dir).is_ok().then_some(to)
            }),
            |to| msg(LinkMsg::TakePicture(to.flatten())),
        )
    }

    /// The engine's answer to a picture asked for a link (`None`: it is the user's own).
    pub(super) fn link_picture(
        &mut self,
        r: &Result<(PathBuf, u8), String>,
    ) -> Option<Task<Message>> {
        let ours = |to: &PathBuf| r.as_ref().map_or(true, |(path, _)| path == to);
        let (address, from) = self.links.taken.take_if(|(_, to)| ours(to))?;
        let to = file(&self.links_dir()?, &address);
        // (the list was cleared meanwhile: what the engine wrote goes, and nothing is kept)
        let good = r.is_ok() && self.listed(&address);
        Some(Task::perform(
            crate::jobs::blocking("lucidra-link-picture", move || {
                let whole = std::fs::read(&from).ok();
                let _ = std::fs::remove_file(&from);
                let small = thumb::from_bytes_fit(whole.filter(|_| good)?, SIDE).ok()?;
                std::fs::write(&to, thumb::encode(&small)?).ok()?;
                Some(small)
            }),
            move |p| {
                msg(LinkMsg::Pictures(
                    p.flatten()
                        .map(|p| (address.clone(), p))
                        .into_iter()
                        .collect(),
                ))
            },
        ))
    }

    /// The Videos page shows: its links' pictures are read, once.
    pub(super) fn follow_links_page(&mut self) -> Task<Message> {
        self.library.links = match self.settings.video.keep_links {
            true => self.settings.video.links.len(),
            false => 0,
        };
        self.library.all_links = self.links.all;
        // (with no link in the list too: what is left of forgotten ones goes)
        if self.links.asked || self.route() != Route::Videos {
            return Task::none();
        }
        let Some(dir) = self.links_dir() else {
            return Task::none();
        };
        self.links.asked = true;
        let all: Vec<String> = self
            .settings
            .video
            .links
            .iter()
            .map(|l| l.address.clone())
            .collect();
        let read = move || -> Vec<(String, Rgba)> {
            // (pictures of links that are no longer in the list go)
            let files: Vec<PathBuf> = all.iter().map(|a| file(&dir, a)).collect();
            for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                if !files.contains(&old.path()) {
                    let _ = std::fs::remove_file(old.path());
                }
            }
            let small = |at: &PathBuf| thumb::decode_cached_at(&std::fs::read(at).ok()?, SIDE).ok();
            (all.into_iter().zip(&files))
                .filter_map(|(a, at)| Some((a, small(at)?)))
                .collect()
        };
        Task::perform(crate::jobs::blocking("lucidra-link-picture", read), |p| {
            msg(LinkMsg::Pictures(p.unwrap_or_default()))
        })
    }

    pub(super) fn opened_msg(&mut self, m: LinkMsg) -> Task<Message> {
        let links = &mut self.settings.video.links;
        match m {
            LinkMsg::PictureDue(path) => return self.take_link_picture(&path),
            LinkMsg::TakePicture(Some(to)) => {
                let wanted = self
                    .links
                    .taken
                    .as_ref()
                    .is_some_and(|(a, _)| self.listed(a));
                if !wanted || !self.video.picture_to(&to) {
                    self.links.taken = None;
                }
                return Task::none();
            }
            LinkMsg::TakePicture(None) => {
                self.links.taken = None;
                return Task::none();
            }
            LinkMsg::Pictures(all) => {
                // (made while its link was forgotten: it goes too)
                let (all, late): (Vec<_>, Vec<_>) =
                    all.into_iter().partition(|(a, _)| self.listed(a));
                let late: Vec<String> = late.into_iter().map(|(a, _)| a).collect();
                for (address, p) in all {
                    let handle = lucidra_kit::upload::handle(p.width, p.height, p.pixels);
                    self.links.pictures.insert(address, handle);
                }
                return match late.is_empty() {
                    true => Task::none(),
                    false => self.forget_pictures(late),
                };
            }
            LinkMsg::All(on) => {
                self.links.all = on;
                return Task::none();
            }
            LinkMsg::Keep(address) => {
                if let Some(l) = links.iter_mut().find(|l| l.address == address) {
                    l.kept = !l.kept;
                }
            }
            LinkMsg::Forget(address) => {
                links.retain(|l| l.address != address);
                self.links.pictures.remove(&address);
                self.remember();
                return self.forget_pictures(vec![address]);
            }
            LinkMsg::Remember(on) => {
                self.settings.video.keep_links = on;
                self.links.noted = None;
                if !on {
                    return self.opened_msg(LinkMsg::Clear);
                }
            }
            LinkMsg::Clear => {
                let gone = std::mem::take(links)
                    .into_iter()
                    .map(|l| l.address)
                    .collect();
                self.links.pictures.clear();
                self.links.all = false;
                self.remember();
                return self.forget_pictures(gone);
            }
            _ => return Task::none(),
        }
        self.remember();
        Task::none()
    }

    fn forget_pictures(&self, gone: Vec<String>) -> Task<Message> {
        let Some(dir) = self.links_dir() else {
            return Task::none();
        };
        let job = crate::jobs::blocking("lucidra-link-picture", move || {
            for address in gone {
                let _ = std::fs::remove_file(file(&dir, &address));
            }
        });
        Task::perform(job, |_| msg(LinkMsg::Pictures(Vec::new())))
    }
}

#[cfg(test)]
#[path = "opened_tests.rs"]
mod tests;
