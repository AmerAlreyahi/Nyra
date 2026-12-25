// SPDX-License-Identifier: GPL-3.0-or-later
//! What a sync would do: the catalog's two sides compared by content, with the ledger's memory of what was
//! paired. No file is written, moved or sent here.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use lucidra_core::paths::real_path;
use lucidra_core::remote::{self, ItemId, Source};
use rusqlite::Connection;

use super::here::{self, Local, Stat, each, is_gone, stat};
use super::ledger::{Ledger, Line};
use super::{Far, Halt, Item, Mirror, Near, Plan, Sum, Take, There, Twins, Up};
use crate::catalog::Catalog;
use crate::db;

/// Checksums asked about at once.
const ASK: usize = 500;

fn catalog<E, F>(_: E) -> Halt<F> {
    Halt::Catalog
}

impl<F: Far> Mirror<'_, F> {
    pub(super) fn go(&self) -> Result<(), Halt<F::Fault>> {
        match (self.stop)() {
            true => Err(Halt::Asked),
            false => Ok(()),
        }
    }

    /// What a run would do now.
    pub fn plan(&self) -> Result<Plan, Halt<F::Fault>> {
        self.really(|m| m.planned())
    }

    /// `f` with the chosen folders as the library has them: one reached by a link, or by Windows' short name, would
    /// hold none of its files.
    pub(super) fn really<T>(&self, f: impl FnOnce(&Mirror<'_, F>) -> T) -> T {
        let mut choice = self.choice.clone();
        for at in choice.up.iter_mut().chain(&mut choice.down) {
            *at = real_path(at);
        }
        f(&Mirror {
            choice: &choice,
            near: Near { ..self.near },
            ..*self
        })
    }

    fn planned(&self) -> Result<Plan, Halt<F::Fault>> {
        let conn = db::open_reader(self.data).map_err(catalog)?;
        let ledger = Ledger::open(self.data, &self.source).map_err(catalog)?;
        let songs = is_music(&conn, &self.source).map_err(catalog)?;
        let items = here::items(&conn, &self.source).map_err(catalog)?;
        let locals = here::locals(&conn, songs).map_err(catalog)?;
        drop(conn);
        let choice = self.choice;
        let mut lines = ledger.all().map_err(catalog)?;
        if let Some(d) = &choice.down
            && !d.is_dir()
            && lines.iter().any(|(p, l)| l.ours && p.starts_with(d))
        {
            return Err(Halt::Away(d.clone()));
        }
        // (a folder that is not there now is left alone, and what was paired in it)
        let folders: Vec<&PathBuf> = choice.up.iter().filter(|f| f.is_dir()).collect();
        let goes_up = |p: &Path| folders.iter().any(|f| p.starts_with(f));
        let there: HashMap<ItemId, &Item> = items.iter().map(|i| (i.id, i)).collect();

        let found = self.pair(&items, &locals, &mut lines, &ledger, &goes_up)?;
        let mut plan = Plan::default();
        let mut present: HashSet<ItemId> = HashSet::new();
        // what was paired: still so, deleted here, or deleted there
        let (mut lost, mut unsure): (Vec<(PathBuf, ItemId)>, Vec<PathBuf>) = Default::default();
        for (path, line) in &lines {
            let Some(item) = line.item else { continue };
            let now = found.get(path).copied().or_else(|| stat(path));
            match (now, there.contains_key(&item)) {
                (Some(_), true) => drop(present.insert(item)),
                (Some(now), false) if now == (line.size, line.changed) && !line.gone => {
                    // (copies are left as they are where nothing is deleted across)
                    if goes_up(path) || (line.ours && choice.deletes) {
                        unsure.push(path.clone());
                    }
                }
                (Some(_), false) => {}
                (None, _) if is_gone(path) => lost.push((path.clone(), item)),
                // (it cannot be looked at now: that says nothing of it)
                (None, true) => drop(present.insert(item)),
                (None, false) => {}
            }
        }
        self.go()?;
        let gone = self.deleted_there(&unsure, &lines)?;
        let write = |f: &dyn Fn() -> rusqlite::Result<()>| ledger.together(f).map_err(catalog);
        if choice.deletes {
            plan.drop_here = gone;
        } else {
            for path in &gone {
                if let Some(l) = lines.get_mut(path) {
                    l.gone = true;
                }
            }
            write(&|| (gone.iter()).try_for_each(|p| ledger.put(p, &lines[p])))?;
        }
        let chosen = |p: &Path| {
            goes_up(p) || (choice.down.as_ref()).is_some_and(|d| d.is_dir() && p.starts_with(d))
        };
        // (a drive's empty mount point is a folder like another: something of what was paired in it has to be there)
        let is_there = |path: &Path| {
            let folder =
                (folders.iter().copied().chain(&choice.down)).find(|f| path.starts_with(f));
            folder.is_some_and(|f| lines.keys().any(|p| p.starts_with(f) && stat(p).is_some()))
        };
        let mut forget = Vec::new();
        for (path, item) in lost {
            // (its folder is not there, or not one of the sync's any more: that says nothing)
            if !chosen(&path) {
                continue;
            }
            match there.contains_key(&item) && !present.contains(&item) {
                true if choice.deletes && !is_there(&path) => {}
                true if choice.deletes => plan.drop_there.push((path, item)),
                known => forget.push((path, known.then_some(item))),
            }
        }
        plan.drop_there.sort_unstable_by_key(|(_, item)| *item);
        plan.drop_there.dedup_by_key(|(_, item)| *item);
        write(&|| {
            for (path, item) in &forget {
                if let Some(item) = item {
                    ledger.skip(item)?;
                }
                ledger.drop(path)?;
            }
            Ok(())
        })?;

        let refused = refused(&lines);
        if !songs {
            for l in locals.iter().filter(|l| goes_up(&l.path)) {
                let now = found.get(&l.path).copied().or_else(|| stat(&l.path));
                let Some((size, changed)) = now else { continue };
                let line = lines.get(&l.path);
                let line = line.filter(|l| (l.size, l.changed) == (size, changed));
                let known = line.is_some_and(|l| {
                    l.item.is_some() || l.gone || l.sum.is_some_and(|s| refused.contains(&s))
                });
                if !known {
                    plan.up.push(Up {
                        path: l.path.clone(),
                        size,
                        taken: l.taken,
                        favorite: l.favorite,
                    });
                }
            }
        }
        if choice.down.is_some() {
            let skipped = ledger.skipped().map_err(catalog)?;
            let wanted = self.wanted(&items)?;
            let lost: HashSet<ItemId> = plan.drop_there.iter().map(|d| d.1).collect();
            plan.down = (items.iter())
                .filter(|i| wanted.as_ref().is_none_or(|w| w.contains(&i.id)))
                .filter(|i| {
                    ![&present, &skipped, &lost]
                        .iter()
                        .any(|set| set.contains(&i.id))
                })
                .cloned()
                .collect();
        }
        plan.same = present.len() as u64;
        Ok(plan)
    }

    /// Finds the files here that are items there, by content, and writes them in the ledger. Only a file as long as
    /// some item is read. The files looked at, as they are now.
    fn pair(
        &self,
        items: &[Item],
        locals: &[Local],
        lines: &mut HashMap<PathBuf, Line>,
        ledger: &Ledger,
        goes_up: &dyn Fn(&Path) -> bool,
    ) -> Result<HashMap<PathBuf, Stat>, Halt<F::Fault>> {
        let mut found = HashMap::new();
        let mut unread = Vec::new();
        let sizes: HashSet<u64> = items.iter().map(|i| i.size).filter(|n| *n > 0).collect();
        let by_sum: HashMap<Sum, ItemId> =
            items.iter().filter_map(|i| Some((i.sum?, i.id))).collect();
        // (a server without checksums: a song as long to the byte, of the same name)
        let by_title: HashMap<(u64, String), ItemId> = (items.iter())
            .filter(|i| i.sum.is_none() && i.size > 0)
            .filter_map(|i| Some(((i.size, i.title.as_ref()?.to_lowercase()), i.id)))
            .collect();
        let mut news: Vec<(PathBuf, Line)> = Vec::new();
        let line = |(size, changed): Stat, sum, item| Line {
            size,
            changed,
            sum,
            item,
            ours: false,
            gone: false,
        };
        for l in locals {
            if self.choice.down.is_none() && !goes_up(&l.path) {
                continue;
            }
            let old = lines.get(&l.path);
            if old.is_none() && !sizes.contains(&l.size) {
                continue;
            }
            let Some(now) = stat(&l.path) else { continue };
            found.insert(l.path.clone(), now);
            match old.filter(|o| (o.size, o.changed) == now) {
                Some(Line {
                    item: None,
                    sum: Some(sum),
                    gone: false,
                    ..
                }) => {
                    if let Some(item) = by_sum.get(sum) {
                        news.push((l.path.clone(), line(now, Some(*sum), Some(*item))));
                    }
                }
                Some(_) => {}
                None if !sizes.contains(&now.0) => {}
                None if by_sum.is_empty() => {
                    let title = l.title.as_ref().map(|t| (now.0, t.to_lowercase()));
                    if let Some(item) = title.and_then(|t| by_title.get(&t)) {
                        news.push((l.path.clone(), line(now, None, Some(*item))));
                    }
                }
                None => unread.push((l.path.clone(), now)),
            }
        }
        let read = Mutex::new(news);
        each(&unread, |(path, now)| {
            self.go()?;
            // (one that cannot be read is met again when it is sent)
            if let Ok(sum) = self.far.sum(path, self.stop) {
                let one = line(*now, Some(sum), by_sum.get(&sum).copied());
                let mut read = read.lock().unwrap_or_else(|e| e.into_inner());
                read.push((path.clone(), one));
            }
            Ok(())
        })?;
        let read = read.into_inner().unwrap_or_else(|e| e.into_inner());
        let write = || {
            for (path, line) in &read {
                ledger.put(path, line)?;
            }
            Ok(())
        };
        ledger.together(write).map_err(catalog)?;
        lines.extend(read);
        Ok(found)
    }

    /// Which of these files' items the server says it has no more (or in its trash): asked, not guessed from a list
    /// that may have been cut short.
    fn deleted_there(
        &self,
        paths: &[PathBuf],
        lines: &HashMap<PathBuf, Line>,
    ) -> Result<Vec<PathBuf>, Halt<F::Fault>> {
        let of = |p: &PathBuf| Some((p.clone(), lines.get(p)?.sum?));
        let known: Vec<(PathBuf, Sum)> = paths.iter().filter_map(of).collect();
        let mut out = Vec::new();
        for some in known.chunks(ASK) {
            self.go()?;
            let sums: Vec<Sum> = some.iter().map(|s| s.1).collect();
            let says = self.far.has(&sums).map_err(Halt::Server)?;
            let gone = |t: &There| matches!(t, There::No | There::Yes { trashed: true, .. });
            let gone = some.iter().zip(&says).filter(|(_, t)| gone(t));
            out.extend(gone.map(|((p, _), _)| p.clone()));
        }
        out.sort_unstable();
        Ok(out)
    }

    /// The items to have here; `None`: all.
    fn wanted(&self, items: &[Item]) -> Result<Option<HashSet<ItemId>>, Halt<F::Fault>> {
        Ok(match &self.choice.take {
            Take::Everything => None,
            Take::Favorites => Some(
                (items.iter().filter(|i| i.favorite))
                    .map(|i| i.id)
                    .collect(),
            ),
            Take::Chosen(ids) => {
                let mut out = HashSet::new();
                for id in ids {
                    self.go()?;
                    out.extend(self.far.chosen(id).map_err(Halt::Server)?);
                }
                Some(out)
            }
        })
    }
}

/// The content of files whose item was deleted there, wherever the file is now.
pub(super) fn refused(lines: &HashMap<PathBuf, Line>) -> HashSet<Sum> {
    let gone = lines.values().filter(|l| l.gone);
    gone.filter_map(|l| l.sum).collect()
}

fn is_music(conn: &Connection, s: &Source) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT count(*) > 0 FROM roots WHERE path = ?1",
        [crate::pathbytes::to_bytes(&remote::music_root(s))],
        |r| r.get(0),
    )
}

/// The files Nyra downloaded from the server that are as they came, and their sizes (AC-SYNC-11).
pub fn copies(data: &Path, source: &Source) -> Vec<(PathBuf, u64)> {
    let Ok(Some(ledger)) = Ledger::known(data, source) else {
        return Vec::new();
    };
    let lines = ledger.all().unwrap_or_default().into_iter();
    let ours = lines.filter(|(p, l)| l.ours && stat(p) == Some((l.size, l.changed)));
    ours.map(|(p, l)| (p, l.size)).collect()
}

/// Notes in `cat` which files here a server has too, and shows once.
pub(crate) fn on_both(data: &Path, conn: &Connection, cat: &mut Catalog) {
    let servers: Vec<(u32, Source)> = (cat.roots.iter().zip(0..))
        .filter_map(|(r, i)| Some((i, remote::source_of(&r.path)?)))
        .collect();
    let mut pairs = Vec::new();
    for (root, s) in servers {
        // (what is not paired, or no longer left out, is on one side only)
        let left = here::left_out(conn, &s).unwrap_or_default();
        if left.is_empty() {
            continue;
        }
        let lines = Ledger::known(data, &s).ok().flatten();
        let lines = lines.and_then(|l| l.all().ok()).unwrap_or_default();
        let paired = lines
            .into_iter()
            .filter(|(_, l)| l.item.is_some_and(|i| left.contains(&i)));
        pairs.extend(paired.map(|(path, _)| (path, root)));
    }
    cat.mark_both(&pairs);
}

/// [`twins`], when they are not the ones the catalog leaves out now.
pub fn twins_changed(data: &Path, source: &Source) -> Option<Twins> {
    let all = twins(data, source).ok()?;
    let conn = db::open_reader(data).ok()?;
    let left_out = here::left_out(&conn, source).ok()?;
    (left_out != all).then_some(all)
}

/// The items whose file is in the library too (AC-SYNC-3): the ledger's, and one as long to the byte, of the same
/// name and day. (Only what the views show hangs on it: a file is never skipped or deleted by its name.)
pub fn twins(data: &Path, source: &Source) -> rusqlite::Result<Twins> {
    let conn = db::open_reader(data)?;
    let songs = is_music(&conn, source)?;
    let items = here::items(&conn, source)?;
    let mut out = Twins::new();
    if items.is_empty() {
        return Ok(out);
    }
    let locals = here::locals(&conn, songs)?;
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    let said = |i: &Item| match songs {
        true => i.title.as_ref().map(|t| t.to_lowercase()),
        false => Some(i.name.to_lowercase()),
    };
    let lines = match Ledger::known(data, source)? {
        Some(ledger) => ledger.all()?,
        None => HashMap::new(),
    };
    let paired = |l: &Local| lines.get(&l.path)?.item;
    out.extend(locals.iter().filter_map(paired));
    let mut alike: HashMap<(u64, String), Option<i64>> = HashMap::new();
    // (a file whose item is known is no other's)
    for l in locals.iter().filter(|l| paired(l).is_none()) {
        let word = match songs {
            true => l.title.as_ref().map(|t| t.to_lowercase()),
            false => name(&l.path),
        };
        if let Some(w) = word.filter(|_| l.size > 0) {
            alike.insert((l.size, w), l.taken);
        }
    }
    for i in &items {
        let Some(taken) = said(i).and_then(|w| alike.get(&(i.size, w))) else {
            continue;
        };
        let days = |(a, b): (&i64, &i64)| (a - b).abs() <= 86_400;
        if songs || taken.as_ref().zip(i.taken.as_ref()).is_none_or(days) {
            out.insert(i.id);
        }
    }
    Ok(out)
}
