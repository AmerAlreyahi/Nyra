// SPDX-License-Identifier: GPL-3.0-or-later
//! The discs in this computer's drives, for the card at the top of the Videos page, and the folders that hold a disc
//! (docs/specs/discs.md). Drives are asked only while the page shows.
use std::path::PathBuf;

use iced::futures::Stream;
use iced::futures::channel::mpsc;
use lucidra_platform::drive;
use lucidra_player::disc::{self, Disc};

use super::*;

/// What the Videos page knows of the drives.
#[derive(Debug, Default)]
pub struct Drives {
    pub discs: Vec<Disc>,
}

/// What a folder was handed over for, until it is known whether it holds a disc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Came {
    /// Another launch, or the file manager's "Open with".
    Launch,
    Dropped,
}

#[derive(Debug, Clone)]
pub enum DriveMsg {
    /// What is in the drives now.
    Found(Vec<Disc>),
    /// The card's Play.
    Play(usize),
    /// A folder was looked into: a disc (its folder), or not one.
    Looked(PathBuf, Came, Option<PathBuf>),
}

fn msg(m: DriveMsg) -> Message {
    Message::Drive(m)
}

/// The discs in the drives: at once, then after each change, for as long as someone listens.
pub(super) fn watch() -> impl Stream<Item = Message> {
    let (tx, rx) = mpsc::unbounded();
    let look = move || {
        let mut before = None;
        loop {
            let now = drive::mounted();
            if tx.is_closed() {
                return;
            }
            if before.as_ref() != Some(&now) {
                let discs = now.iter().filter_map(read).collect();
                if tx.unbounded_send(msg(DriveMsg::Found(discs))).is_err() {
                    return;
                }
                before = Some(now);
            }
            std::thread::sleep(lucidra_kit::motion::DRIVES);
        }
    };
    // (no thread to be had: no card, and nothing else is missing)
    let _ = std::thread::Builder::new()
        .name("lucidra-drives".into())
        .spawn(look);
    rx
}

fn read(d: &drive::Mounted) -> Option<Disc> {
    let mut disc = disc::look(&d.root)?;
    if disc.name.is_empty() {
        disc.name = disc::words(&d.label);
    }
    Some(disc)
}

/// What a disc is called where it says nothing itself: what it is.
pub fn called(d: &Disc) -> String {
    match d.name.is_empty() {
        true => d.kind.name().to_string(),
        false => d.name.clone(),
    }
}

impl State {
    /// The page that shows what is in the drives is on screen.
    pub(super) fn watches_drives(&self) -> bool {
        self.route() == Route::Videos && !self.searching() && !self.video.covers()
    }

    /// Looks whether `path` holds a disc, off this thread; then it opens as one, or as what it is.
    pub(super) fn look_for_disc(&self, path: PathBuf, came: Came) -> Task<Message> {
        let at = path.clone();
        let look = move || disc::look(&at).map(|d| d.root);
        Task::perform(crate::jobs::blocking("lucidra-drives", look), move |root| {
            msg(DriveMsg::Looked(path.clone(), came, root.flatten()))
        })
    }

    pub(super) fn drive_msg(&mut self, m: DriveMsg) -> Task<Message> {
        match m {
            DriveMsg::Found(discs) => {
                self.library.discs = discs.len();
                self.drives.discs = discs;
                Task::none()
            }
            DriveMsg::Play(at) => {
                let Some(d) = self.drives.discs.get(at) else {
                    return Task::none();
                };
                let (root, name) = (d.root.clone(), called(d));
                let task = self.open_video(root);
                self.video.disc.called = name;
                task
            }
            DriveMsg::Looked(_, _, Some(root)) => self.open_video(root),
            DriveMsg::Looked(path, Came::Launch, None) => self.open_folder(path),
            DriveMsg::Looked(path, Came::Dropped, None) => self.dropped(path),
        }
    }
}

#[cfg(test)]
#[path = "drive_tests.rs"]
mod tests;
