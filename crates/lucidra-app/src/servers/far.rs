// SPDX-License-Identifier: GPL-3.0-or-later
//! The servers as the library's sync of files knows them (ADR 0033): the library has no way to the network.
use std::io;
use std::path::Path;

use lucidra_core::remote::{ItemId, Remote};
use lucidra_library::mirror::{Far, Item, Sent, Sum, There};
use lucidra_sources::immich::Immich;
use lucidra_sources::send;
use lucidra_sources::subsonic::Subsonic;

use super::*;

/// Whether nothing more can be asked of a server that said this.
fn is_over(f: &Fault) -> bool {
    !matches!(f, Fault::Gone | Fault::Refused(_) | Fault::TooOld(_))
}

/// An Immich.
pub(super) struct Album<'a>(pub &'a Immich);

impl Far for Album<'_> {
    type Fault = Fault;

    fn sum(&self, path: &Path, stop: &dyn Fn() -> bool) -> io::Result<Sum> {
        send::sum(path, stop)
    }

    fn has(&self, sums: &[Sum]) -> Result<Vec<There>, Fault> {
        let says = self.0.has(sums)?;
        Ok(says
            .into_iter()
            .map(|t| match t {
                send::There::No => There::No,
                send::There::Yes { item, trashed } => There::Yes { item, trashed },
                send::There::Unwanted => There::Unwanted,
            })
            .collect())
    }

    fn put(&self, f: &Sent, stop: &(dyn Fn() -> bool + Sync)) -> Result<ItemId, Fault> {
        let file = send::Sent {
            path: f.path,
            sum: f.sum,
            made: f.made,
            changed: f.changed,
            favorite: f.favorite,
        };
        self.0.put(&file, stop)
    }

    fn get(&self, i: &Item, most: u64, to: &Path, stop: &dyn Fn() -> bool) -> Result<(), Fault> {
        self.0.original(&i.id, i.size, most, to, stop)
    }

    fn film(
        &self,
        i: &Item,
        most: u64,
        to: &Path,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<String>, Fault> {
        let Some((film, name, size)) = self.0.moving(&i.id)? else {
            return Ok(None);
        };
        self.0.original(&film, size, most, to, stop)?;
        Ok(Some(name))
    }

    fn trash(&self, items: &[ItemId]) -> Result<(), Fault> {
        self.0.trash(items)
    }

    fn album(&self, name: &str, items: &[ItemId]) -> Result<(), Fault> {
        self.0.into_album(&self.0.album_named(name)?, items)
    }

    fn chosen(&self, id: &str) -> Result<Vec<ItemId>, Fault> {
        match self.0.album(id) {
            // (an album deleted since has nothing in it)
            Err(Fault::Gone | Fault::Refused(400)) => Ok(Vec::new()),
            r => r,
        }
    }

    fn is_over(f: &Fault) -> bool {
        is_over(f)
    }
}

/// A music server: its songs come down, nothing goes up.
pub(super) struct Records<'a>(pub &'a Subsonic, pub Source, pub &'a Path);

impl Far for Records<'_> {
    type Fault = Fault;

    fn sum(&self, path: &Path, stop: &dyn Fn() -> bool) -> io::Result<Sum> {
        send::sum(path, stop)
    }

    fn has(&self, sums: &[Sum]) -> Result<Vec<There>, Fault> {
        Ok(vec![There::Unwanted; sums.len()])
    }

    fn put(&self, _: &Sent, _: &(dyn Fn() -> bool + Sync)) -> Result<ItemId, Fault> {
        Err(Fault::NotAllowed)
    }

    fn get(&self, i: &Item, most: u64, to: &Path, stop: &dyn Fn() -> bool) -> Result<(), Fault> {
        let at = Remote {
            source: self.1,
            item: i.id,
        };
        let song = lucidra_library::remote::songs::song(self.2, &at).ok_or(Fault::Gone)?;
        self.0.original(&song.id, most, to, stop)?;
        // (the server keeps covers apart: without it the copy would have none. A cover that does not come is no
        // reason to do without the song.)
        let beside = to.with_file_name(lucidra_core::folder_art::OWN);
        if let Some(word) = &song.cover
            && !beside.exists()
            && lucidra_core::cover_bytes::embedded(to).is_none()
        {
            let _ = self.0.cover(word, open::COVER, &beside, stop);
        }
        Ok(())
    }

    fn film(
        &self,
        _: &Item,
        _: u64,
        _: &Path,
        _: &dyn Fn() -> bool,
    ) -> Result<Option<String>, Fault> {
        Ok(None)
    }

    fn trash(&self, _: &[ItemId]) -> Result<(), Fault> {
        Err(Fault::NotAllowed)
    }

    fn album(&self, _: &str, _: &[ItemId]) -> Result<(), Fault> {
        Ok(())
    }

    fn chosen(&self, id: &str) -> Result<Vec<ItemId>, Fault> {
        match self.0.playlist(id) {
            Err(Fault::Gone) => Ok(Vec::new()),
            r => r,
        }
    }

    fn is_over(f: &Fault) -> bool {
        is_over(f)
    }
}
