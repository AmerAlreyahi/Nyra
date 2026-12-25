// SPDX-License-Identifier: GPL-3.0-or-later
//! Files between this computer and a server (ADR 0033, docs/specs/service-pages.md AC-SYNC-*): what goes which
//! way ([`Mirror::plan`], which moves nothing), doing it ([`Mirror::run`]), and what is on both sides
//! ([`twins`]). This crate has no way to the network and no trash of its own: both are handed in.
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use lucidra_core::remote::{ItemId, Source};

mod here;
mod ledger;
mod plan;
mod run;

pub use ledger::forget;
pub(crate) use plan::on_both;
pub use plan::{copies, twins, twins_changed};

/// A file's SHA-1, what a server compares files by.
pub type Sum = [u8; 20];

/// What the server says of a checksum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum There {
    No,
    Yes {
        item: ItemId,
        trashed: bool,
    },
    /// It takes no such file.
    Unwanted,
}

/// A file to send.
pub struct Sent<'a> {
    pub path: &'a Path,
    pub sum: Sum,
    /// When it was made and changed (ms).
    pub made: i64,
    pub changed: i64,
    pub favorite: bool,
}

/// An item of the server's, as the catalog has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: ItemId,
    pub name: String,
    /// Folders under the copies' own: year and month, or artist and album.
    pub folder: PathBuf,
    /// 0: not known.
    pub size: u64,
    /// `None`: this server has no checksums.
    pub sum: Option<Sum>,
    /// When it was taken (seconds).
    pub taken: Option<i64>,
    pub favorite: bool,
    pub title: Option<String>,
    /// A Live Photo: it has a film.
    pub live: bool,
}

/// The server, as a sync needs it. Each call blocks; several may run at once.
pub trait Far: Sync {
    type Fault: Send;
    fn sum(&self, path: &Path, stop: &dyn Fn() -> bool) -> io::Result<Sum>;
    /// Which of these it has, in their order.
    fn has(&self, sums: &[Sum]) -> Result<Vec<There>, Self::Fault>;
    fn put(&self, file: &Sent, stop: &(dyn Fn() -> bool + Sync)) -> Result<ItemId, Self::Fault>;
    /// Writes the item's own file to `to`, no more than `most` bytes of it.
    fn get(
        &self,
        item: &Item,
        most: u64,
        to: &Path,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Self::Fault>;
    /// The film of a Live Photo: written to `to` like [`Self::get`], its name answered.
    fn film(
        &self,
        item: &Item,
        most: u64,
        to: &Path,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<String>, Self::Fault>;
    fn trash(&self, items: &[ItemId]) -> Result<(), Self::Fault>;
    /// Puts items into the album called `name`, made if there is none.
    fn album(&self, name: &str, items: &[ItemId]) -> Result<(), Self::Fault>;
    /// The items of what the user chose to download.
    fn chosen(&self, id: &str) -> Result<Vec<ItemId>, Self::Fault>;
    /// Whether nothing more can be asked of it (it is gone, or will not let Nyra in), or this one thing failed.
    fn is_over(fault: &Self::Fault) -> bool;
}

/// What this computer does for a sync.
pub struct Near<'a> {
    /// Moves files to the system's trash; which went.
    pub trash: &'a (dyn Fn(Vec<PathBuf>) -> Vec<PathBuf> + Sync),
    /// Bytes free where a folder is; `None`: not known.
    pub room: &'a (dyn Fn(&Path) -> Option<u64> + Sync),
}

/// What to download.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Take {
    #[default]
    Everything,
    Favorites,
    /// Albums (or playlists), by the server's ids.
    Chosen(Vec<String>),
}

/// Which album what is uploaded goes into.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Into {
    #[default]
    None,
    One(String),
    /// One for each folder, by its name.
    Folders,
}

/// What the user chose.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Choice {
    /// The folders to upload; none: nothing goes up.
    pub up: Vec<PathBuf>,
    pub album: Into,
    /// Where copies go; `None`: nothing comes down.
    pub down: Option<PathBuf>,
    pub take: Take,
    /// A delete on one side goes to the other (with both ways only).
    pub deletes: bool,
}

/// A file here to upload.
#[derive(Debug, Clone, PartialEq)]
pub struct Up {
    pub path: PathBuf,
    pub size: u64,
    /// Seconds.
    pub taken: Option<i64>,
    pub favorite: bool,
}

/// What a sync would do.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub up: Vec<Up>,
    pub down: Vec<Item>,
    /// Already on both sides.
    pub same: u64,
    /// Files here whose item was deleted there, and the other way round.
    pub drop_here: Vec<PathBuf>,
    pub drop_there: Vec<(PathBuf, ItemId)>,
}

impl Plan {
    pub fn up_bytes(&self) -> u64 {
        self.up.iter().map(|u| u.size).sum()
    }

    pub fn down_bytes(&self) -> u64 {
        self.down.iter().map(|d| d.size).sum()
    }

    pub fn deletes(&self) -> usize {
        self.drop_here.len() + self.drop_there.len()
    }

    pub fn is_empty(&self) -> bool {
        self.up.is_empty() && self.down.is_empty() && self.deletes() == 0
    }
}

/// How far a run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Step {
    pub up: u64,
    pub up_of: u64,
    pub down: u64,
    pub down_of: u64,
    pub bad: u64,
}

/// A file that was left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bad {
    pub name: String,
    pub why: Why,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// It could not be read here.
    Unreadable,
    /// The server did not take it.
    Refused,
    /// The server did not give it whole.
    Damaged,
    /// It could not be written here.
    Unwritable,
}

/// What a run did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Did {
    pub step: Step,
    pub trashed_here: Vec<PathBuf>,
    pub trashed_there: u64,
    pub bad: Vec<Bad>,
}

/// Why nothing more was done. What was done stays; the next run goes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Halt<F> {
    Server(F),
    /// The catalog or the ledger could not be read or written.
    Catalog,
    /// Asked to stop.
    Asked,
    /// This folder is not there now (a drive that is not plugged in).
    Away(PathBuf),
    /// Too little room where the copies go.
    Full(PathBuf),
}

/// One server's files.
pub struct Mirror<'a, F: Far> {
    pub far: &'a F,
    pub near: Near<'a>,
    pub source: Source,
    /// The catalog's folder.
    pub data: &'a Path,
    pub choice: &'a Choice,
    pub stop: &'a (dyn Fn() -> bool + Sync),
}

/// The items a server has whose file is here, for the views to show once.
pub type Twins = HashSet<ItemId>;

#[cfg(test)]
mod tests;
