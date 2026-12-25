// SPDX-License-Identifier: GPL-3.0-or-later
//! "Tell the server what I play" (AC-SUB-5; off until the user turns it on): the server hears that its song
//! plays, and once more when half of it, or four minutes, was heard. What was heard is time that played: a jump
//! ahead adds none, a pause neither. A server that does not answer is not asked again, and nothing is said.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::*;

const LONG: Duration = Duration::from_secs(4 * 60);

/// The song that plays, as far as its server is told of it.
#[derive(Default)]
pub struct Told {
    /// The player as it was last looked at: which start of a song this is, and whether it plays.
    seen: (u64, bool),
    song: Option<PathBuf>,
    heard: Duration,
    /// It plays since then.
    since: Option<Instant>,
    /// Half of it.
    enough: Duration,
    /// Both were told, or only that it plays.
    whole: bool,
    /// A wake-up is on its way (one at a time, whatever is paused and played meanwhile).
    waits: bool,
}

impl Told {
    fn left(&self) -> Duration {
        self.enough.saturating_sub(self.heard)
    }

    /// Counts what played until `now`; the song, once enough of it was heard.
    fn count(&mut self, now: Instant) -> Option<PathBuf> {
        if let Some(since) = &mut self.since {
            self.heard += now.saturating_duration_since(*since);
            *since = now;
        }
        let due = !self.whole && self.left().is_zero();
        let song = self.song.clone().filter(|_| due)?;
        self.whole = true;
        Some(song)
    }
}

impl State {
    /// After each message of the player: whether there is something to tell the server of its song.
    pub(crate) fn tell_server(&mut self, now: Instant) -> Task<Message> {
        let seen = (self.player.starts, self.player.playing());
        if seen == self.servers.told.seen {
            return Task::none();
        }
        let mut tasks = Vec::new();
        // (the song before this one, or this one until its pause)
        let due = self.servers.told.count(now).filter(|p| self.told_of(p));
        tasks.extend(due.map(|p| tell(p, true)));
        let told = &mut self.servers.told;
        told.since = None;
        if seen.0 != told.seen.0 {
            *told = Told {
                waits: told.waits,
                ..Told::default()
            };
        }
        told.seen = seen;
        if seen.1 {
            let path = self.player.current().map(|t| t.path.clone());
            let song = path.filter(|p| self.told_of(p));
            let half = self.player.duration.filter(|d| d.is_finite() && *d > 0.0);
            let told = &mut self.servers.told;
            if let Some(path) = song {
                told.since = Some(now);
                if told.song.is_none() {
                    // (held: a file may say any length)
                    told.enough = half.map_or(LONG, |d| {
                        lucidra_platform::os_media::metadata::secs(d / 2.0).min(LONG)
                    });
                    told.song = Some(path.clone());
                    tasks.push(tell(path, false));
                }
                tasks.push(self.wait_for_half());
            }
        }
        Task::batch(tasks)
    }

    /// The switch was turned off: what was heard until now is nobody's business, later neither.
    pub(super) fn tell_no_more(&mut self) {
        self.servers.told = Told {
            seen: self.servers.told.seen,
            waits: self.servers.told.waits,
            ..Told::default()
        };
    }

    /// The wake-up came.
    pub(super) fn heard(&mut self, now: Instant) -> Task<Message> {
        self.servers.told.waits = false;
        let song = self.servers.told.count(now).filter(|p| self.told_of(p));
        match song {
            Some(path) => tell(path, true),
            None => self.wait_for_half(),
        }
    }

    fn wait_for_half(&mut self) -> Task<Message> {
        let told = &mut self.servers.told;
        if told.waits || told.whole || told.since.is_none() {
            return Task::none();
        }
        told.waits = true;
        let left = told.left();
        let wait = blocking("nyra-told", move || std::thread::sleep(left));
        Task::perform(wait, |_| Message::Servers(Msg::Heard))
    }

    /// Whether the song is a server's that is to be told.
    fn told_of(&self, path: &Path) -> bool {
        let saved = remote::source_of(path).and_then(|s| self.server(&s));
        saved.is_some_and(|s| s.kind == ServerKind::Music && s.tell)
    }
}

fn tell(path: PathBuf, whole: bool) -> Task<Message> {
    let ask = blocking("nyra-told", move || clients::played(&path, whole));
    Task::perform(ask, |_| Message::Servers(Msg::Told))
}

#[cfg(test)]
#[path = "told_tests.rs"]
mod tests;
