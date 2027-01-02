// SPDX-License-Identifier: GPL-3.0-or-later
//! The audio CDs in this computer's drives, for the card at the top of the Music page and a disc's own page
//! (docs/specs/audio-cds.md). Drives are asked only while the page shows; MusicBrainz only when its dialog says so.
use std::path::Path;
use std::sync::Arc;

use iced::futures::Stream;
use iced::futures::channel::mpsc;
use lucidra_core::cd::{self, Found};
use lucidra_kit::anim::Appear;
use lucidra_sources::cd_names::{self, Fault};

use super::*;
use crate::cds::{self, CdIn};

/// What the Music page knows of the drives.
#[derive(Debug)]
pub struct Cds {
    pub discs: Vec<Arc<CdIn>>,
    /// The disc whose page shows.
    pub open: Option<String>,
    /// The disc whose names are being looked up, and why the last look found none.
    pub finding: Option<String>,
    pub fault: Option<Fault>,
    /// A drive is ejecting.
    pub ejecting: bool,
    /// The card that says a disc can't be read.
    pub card: Appear<Trouble>,
}

/// What that card is about.
#[derive(Debug, Clone, PartialEq)]
pub struct Trouble {
    pub disc: String,
    /// It is out of the drive.
    pub gone: bool,
}

impl Cds {
    pub fn new(now: Instant) -> Cds {
        Cds {
            discs: Vec::new(),
            open: None,
            finding: None,
            fault: None,
            ejecting: false,
            card: Appear::new(
                lucidra_kit::motion::WIDGET,
                lucidra_kit::motion::POPOVER_ENTER,
                now,
            ),
        }
    }

    /// The disc whose page shows.
    pub fn shown(&self) -> Option<&Arc<CdIn>> {
        let id = self.open.as_ref()?;
        self.discs.iter().find(|d| d.id == *id)
    }
}

#[derive(Debug, Clone)]
pub enum CdMsg {
    /// What is in the drives now.
    Found(Vec<Arc<CdIn>>),
    /// The card, not its Play: the disc's page.
    Open(String),
    Back,
    /// Plays the disc from this song on.
    Play(String, u8),
    /// "Find song names": asks first, then looks (its dialog's Find), then has found or not.
    AskNames,
    FindNames,
    Names(String, Result<Arc<CdIn>, Fault>),
    Eject(String),
    Ejected(String, bool),
    /// The failure card's Close, and Esc.
    Dismiss,
}

fn msg(m: CdMsg) -> Message {
    Message::Cd(m)
}

fn found() -> Found {
    Found::path().map_or_else(Found::default, |p| Found::load(&p))
}

/// The audio CDs in the drives: at once, then after each change, for as long as someone listens.
pub(super) fn watch() -> impl Stream<Item = Message> {
    let (tx, rx) = mpsc::unbounded();
    let look = move || {
        let mut before = None;
        loop {
            let now = lucidra_platform::cd::look();
            if tx.is_closed() {
                return;
            }
            if before.as_ref() != Some(&now) {
                let known = found();
                let discs = now
                    .iter()
                    .map(|(d, toc)| Arc::new(CdIn::new(Arc::new(d.clone()), toc.clone(), &known)));
                if tx
                    .unbounded_send(msg(CdMsg::Found(discs.collect())))
                    .is_err()
                {
                    return;
                }
                before = Some(now);
            }
            std::thread::sleep(lucidra_kit::motion::DRIVES);
        }
    };
    // (no thread to be had: no card, and nothing else is missing)
    let _ = std::thread::Builder::new()
        .name("lucidra-cds".into())
        .spawn(look);
    rx
}

/// Looks `disc`'s songs up online, and keeps what is found for the next time it is in.
fn names(disc: &CdIn) -> Result<Arc<CdIn>, Fault> {
    let names = cd_names::find(cd_names::AT, &disc.toc)?;
    if let Some(path) = Found::path() {
        let mut all = Found::load(&path);
        all.set(&disc.id, names.clone());
        // (not kept: the names show now, and are asked for again another day)
        let _ = all.save(&path);
    }
    let mut disc = disc.clone();
    disc.names = names;
    Ok(Arc::new(disc))
}

/// A drive that was read until now takes a moment to let go of its disc.
const TRIES: u32 = 10;

fn eject(disc: &CdIn) -> bool {
    (0..TRIES).any(|at| {
        if at > 0 {
            std::thread::sleep(lucidra_kit::motion::DRIVES / TRIES);
        }
        disc.eject().is_ok()
    })
}

fn is_of(path: &Path, id: &str) -> bool {
    cd::parse(path).is_some_and(|(disc, _)| disc == id)
}

impl State {
    /// The page that shows which CDs are in is on screen.
    pub(super) fn watches_cds(&self) -> bool {
        self.route() == Route::Music && !self.searching() && !self.video.covers()
    }

    /// What the player can't read now, unless a photo or a film covers the page: then it says so after.
    fn trouble(&self) -> Option<Trouble> {
        let Some(player::Failure::Disc { gone }) = self.player.failure else {
            return None;
        };
        let free = !self.viewer.shown && !self.video.covers() && self.modal == Modal::None;
        let (id, _) = cd::parse(&self.player.current()?.path).filter(|_| free)?;
        let disc = id.to_string();
        Some(Trouble { disc, gone })
    }

    /// After each message: the card follows the player; the song's stage makes room for it.
    pub(super) fn follow_disc(&mut self) -> Task<Message> {
        match (self.trouble(), self.cds.card.on()) {
            (Some(t), false) => {
                self.cds.card.show(t, self.now);
                if self.song_expanded() {
                    return self.collapse();
                }
            }
            (None, true) => self.cds.card.hide(self.now),
            _ => {}
        }
        Task::none()
    }

    fn cds_are(&mut self, discs: Vec<Arc<CdIn>>) {
        discs.iter().for_each(cds::keep);
        self.library.cds = discs.len();
        self.cds.discs = discs;
        if self.cds.shown().is_none() {
            self.cds.open = None;
        }
    }

    pub(super) fn cd_msg(&mut self, m: CdMsg) -> Task<Message> {
        match m {
            CdMsg::Found(discs) => self.cds_are(discs),
            CdMsg::Open(id) => {
                self.cds.open = Some(id);
                self.cds.fault = None;
            }
            CdMsg::Back => self.cds.open = None,
            CdMsg::Play(id, from) => {
                let songs = cds::disc(&id).map(|d| d.paths(from));
                let songs = songs.unwrap_or_default();
                return self.player_msg(player::Msg::PlayList(songs));
            }
            CdMsg::AskNames => {
                if self.cds.shown().is_some() && self.cds.finding.is_none() {
                    self.modal = Modal::FindNames;
                    return self.remember_focus();
                }
            }
            CdMsg::FindNames => {
                let closed = self.close_modal();
                let Some(disc) = self.cds.shown().cloned() else {
                    return closed;
                };
                self.cds.finding = Some(disc.id.clone());
                self.cds.fault = None;
                let id = disc.id.clone();
                let look = Task::perform(
                    crate::jobs::blocking("lucidra-cd-names", move || names(&disc)),
                    move |r| {
                        let r = r.unwrap_or(Err(Fault::Unreachable));
                        msg(CdMsg::Names(id.clone(), r))
                    },
                );
                return Task::batch([closed, look]);
            }
            CdMsg::Names(id, got) => {
                self.cds.finding = None;
                match got {
                    Ok(disc) => return self.named(disc),
                    Err(f) if self.cds.open.as_ref() == Some(&id) => self.cds.fault = Some(f),
                    Err(_) => {}
                }
            }
            CdMsg::Eject(id) => {
                let Some(disc) = cds::disc(&id).filter(|_| !self.cds.ejecting) else {
                    return Task::none();
                };
                self.cds.ejecting = true;
                // (the drive is let go of first)
                let of_it = |p: &Path| is_of(p, &id);
                let songs = self.player.forget(&of_it, &mut self.settings.player);
                self.player.failure = None;
                self.remember();
                let id = id.clone();
                let out = Task::perform(
                    crate::jobs::blocking("lucidra-eject", move || eject(&disc)),
                    move |r| msg(CdMsg::Ejected(id.clone(), r == Some(true))),
                );
                return Task::batch([songs.map(Message::Player), out]);
            }
            CdMsg::Ejected(id, out) => {
                self.cds.ejecting = false;
                match out {
                    // (now, not at the next look)
                    true => {
                        let mut left = self.cds.discs.clone();
                        left.retain(|d| d.id != id);
                        self.cds_are(left);
                    }
                    false => self.notify(crate::activity::New::info(
                        crate::activity::What::DriveKeeps,
                    )),
                }
            }
            CdMsg::Dismiss => self.player.failure = None,
        }
        Task::none()
    }

    /// A disc has names now: its card, its page and its songs in the queue show them.
    fn named(&mut self, disc: Arc<CdIn>) -> Task<Message> {
        cds::keep(&disc);
        if let Some(at) = self.cds.discs.iter_mut().find(|d| d.id == disc.id) {
            *at = disc.clone();
        }
        let queue = self.player.queue.items().iter().enumerate();
        let of_it = queue.filter(|(_, t)| is_of(&t.path, &disc.id));
        let tags = of_it.map(|(i, t)| (i, t.path.clone(), cds::tags(&t.path)));
        let tags = tags.collect();
        self.player_msg(player::Msg::Tagged(tags))
    }
}

#[cfg(test)]
#[path = "cd_tests.rs"]
mod tests;
