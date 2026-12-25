// SPDX-License-Identifier: GPL-3.0-or-later
//! Doing a plan: deletes (through the trash), what goes up, what comes down. Each file is in the ledger as soon as it
//! is whole on both sides, so a run that ends anywhere goes on from there.
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};

use lucidra_core::remote::{self, ItemId};

use super::here::{HANDS, Stat, each, is_gone, stat};
use super::ledger::{Ledger, Line};
use super::plan::refused;
use super::{Bad, Did, Far, Halt, Into, Item, Mirror, Plan, Sent, Step, Sum, There, Up, Why};

/// Files asked about, and sent, before the next are read.
const LOT: usize = 32;
/// Room left on a drive, whatever is still to come.
const SPARE: u64 = 500 << 20;

/// What the hands share while they work.
struct Work<'a> {
    ledger: Mutex<Ledger>,
    did: Mutex<Did>,
    /// Bytes the hands are about to write.
    held: Mutex<u64>,
    tell: &'a (dyn Fn(Step) + Sync),
}

impl Work<'_> {
    fn note(&self, change: impl FnOnce(&mut Did)) {
        let step = {
            let mut did = self.did.lock().unwrap_or_else(|e| e.into_inner());
            change(&mut did);
            did.step
        };
        (self.tell)(step);
    }

    fn bad(&self, name: &str, why: Why) {
        let name = name.to_string();
        self.note(|d| {
            d.step.bad += 1;
            d.bad.push(Bad { name, why });
        });
    }

    fn write<F>(&self, f: impl FnOnce(&Ledger) -> rusqlite::Result<()>) -> Result<(), Halt<F>> {
        let ledger = self.ledger.lock().unwrap_or_else(|e| e.into_inner());
        f(&ledger).map_err(|_| Halt::Catalog)
    }
}

/// A file to send, as it was when it was read.
type Read<'a> = (&'a Up, Stat, Sum);

/// Why one file was left out, or the whole run ends.
enum Stop<F> {
    File(Why),
    All(Halt<F>),
}

impl<F> From<Halt<F>> for Stop<F> {
    fn from(h: Halt<F>) -> Self {
        Stop::All(h)
    }
}

impl<F: Far> Mirror<'_, F> {
    /// Does `plan`; `tell` hears after every file. What was done is answered, however it ended.
    pub fn run(
        &self,
        plan: Plan,
        tell: &(dyn Fn(Step) + Sync),
    ) -> (Did, Result<(), Halt<F::Fault>>) {
        self.really(|m| m.ran(plan, tell))
    }

    fn ran(&self, plan: Plan, tell: &(dyn Fn(Step) + Sync)) -> (Did, Result<(), Halt<F::Fault>>) {
        let ledger = match Ledger::open(self.data, &self.source) {
            Ok(l) => l,
            Err(_) => return (Did::default(), Err(Halt::Catalog)),
        };
        let mut did = Did::default();
        did.step.up_of = plan.up.len() as u64;
        did.step.down_of = plan.down.len() as u64;
        let work = Work {
            ledger: Mutex::new(ledger),
            did: Mutex::new(did),
            held: Mutex::new(0),
            tell,
        };
        let done = self
            .delete(&plan, &work)
            .and_then(|()| self.send(&plan.up, &work))
            .and_then(|()| self.fetch(&plan.down, &work));
        let did = work.did.into_inner().unwrap_or_else(|e| e.into_inner());
        (did, done)
    }

    /// A fault of one thing asked: the whole run's end, or that file's.
    fn fault(&self, f: F::Fault, why: Why) -> Stop<F::Fault> {
        match (self.stop)() {
            true => Stop::All(Halt::Asked),
            false if F::is_over(&f) => Stop::All(Halt::Server(f)),
            false => Stop::File(why),
        }
    }

    fn delete(&self, plan: &Plan, work: &Work) -> Result<(), Halt<F::Fault>> {
        if !plan.drop_here.is_empty() {
            let lines = {
                let ledger = work.ledger.lock().unwrap_or_else(|e| e.into_inner());
                ledger.all().map_err(|_| Halt::Catalog)?
            };
            let mut same = Vec::new();
            for path in &plan.drop_here {
                self.go()?;
                // (looked at once more, whole: a file that is not what was synced stays)
                let line = lines.get(path);
                let as_was = line.is_some_and(|l| {
                    stat(path) == Some((l.size, l.changed))
                        && l.sum.is_some()
                        && self.far.sum(path, self.stop).ok() == l.sum
                });
                if as_was {
                    same.push(path.clone());
                }
            }
            for some in same.chunks(LOT) {
                self.go()?;
                let went = (self.near.trash)(some.to_vec());
                work.write(|l| l.together(|| went.iter().try_for_each(|p| l.drop(p))))?;
                work.note(|d| d.trashed_here.extend(went));
            }
        }
        for some in plan.drop_there.chunks(100) {
            self.go()?;
            // (it may be back since)
            let gone = some.iter().filter(|(path, _)| is_gone(path));
            let gone: Vec<ItemId> = gone.map(|(_, item)| *item).collect();
            if !gone.is_empty() {
                self.far.trash(&gone).map_err(Halt::Server)?;
                work.note(|d| d.trashed_there += gone.len() as u64);
            }
        }
        // (their files' lines go with the next plan, which finds neither side)
        Ok(())
    }

    fn send(&self, all: &[Up], work: &Work) -> Result<(), Halt<F::Fault>> {
        if all.is_empty() {
            return Ok(());
        }
        let refused = {
            let ledger = work.ledger.lock().unwrap_or_else(|e| e.into_inner());
            refused(&ledger.all().map_err(|_| Halt::Catalog)?)
        };
        for lot in all.chunks(LOT) {
            let read: Mutex<Vec<Read>> = Mutex::default();
            each(lot, |up| {
                self.go()?;
                let sum = stat(&up.path).and_then(|at| {
                    let sum = self.far.sum(&up.path, self.stop).ok()?;
                    Some((up, at, sum))
                });
                match sum {
                    Some(one) => read.lock().unwrap_or_else(|e| e.into_inner()).push(one),
                    None => {
                        self.go()?;
                        work.bad(&name_of(&up.path), Why::Unreadable);
                    }
                }
                Ok(())
            })?;
            let read = read.into_inner().unwrap_or_else(|e| e.into_inner());
            let sums: Vec<Sum> = read.iter().map(|r| r.2).collect();
            if sums.is_empty() {
                continue;
            }
            let says = self.far.has(&sums).map_err(Halt::Server)?;
            let asked: Vec<_> = read.into_iter().zip(says).collect();
            let sent: Mutex<Vec<(String, ItemId)>> = Mutex::default();
            each(&asked, |((up, (size, changed), sum), says)| {
                self.go()?;
                let (item, gone) = match says {
                    // (deleted there, and the file moved here since)
                    There::No if refused.contains(sum) => (None, true),
                    // (what the user put in the trash there stays there)
                    There::Yes { item, trashed } => (Some(*item), *trashed),
                    There::Unwanted => {
                        work.bad(&name_of(&up.path), Why::Refused);
                        return Ok(());
                    }
                    There::No => {
                        let file = Sent {
                            path: &up.path,
                            sum: *sum,
                            made: up.taken.map_or(*changed, |t| t * 1000),
                            changed: *changed,
                            favorite: up.favorite,
                        };
                        match self.far.put(&file, self.stop) {
                            Ok(item) => {
                                let folder = up.path.parent().map(name_of);
                                let mut sent = sent.lock().unwrap_or_else(|e| e.into_inner());
                                sent.push((folder.unwrap_or_default(), item));
                                (Some(item), false)
                            }
                            Err(f) => match self.fault(f, Why::Refused) {
                                Stop::All(h) => return Err(h),
                                Stop::File(why) => {
                                    work.bad(&name_of(&up.path), why);
                                    return Ok(());
                                }
                            },
                        }
                    }
                };
                let line = Line {
                    size: *size,
                    changed: *changed,
                    sum: Some(*sum),
                    item,
                    ours: false,
                    gone,
                };
                work.write(|l| l.put(&up.path, &line))?;
                work.note(|d| d.step.up += 1);
                Ok(())
            })?;
            let sent = sent.into_inner().unwrap_or_else(|e| e.into_inner());
            self.to_albums(sent)?;
        }
        Ok(())
    }

    fn to_albums(&self, sent: Vec<(String, ItemId)>) -> Result<(), Halt<F::Fault>> {
        let mut by: std::collections::BTreeMap<&str, Vec<ItemId>> = Default::default();
        for (folder, item) in &sent {
            let name = match &self.choice.album {
                Into::None => return Ok(()),
                Into::One(name) => name,
                Into::Folders => folder,
            };
            by.entry(name).or_default().push(*item);
        }
        for (name, items) in by.iter().filter(|(name, _)| !name.is_empty()) {
            match self.far.album(name, items) {
                Err(f) if F::is_over(&f) => return Err(Halt::Server(f)),
                // (the files are there: an album that did not take them is no reason to send them again)
                _ => {}
            }
        }
        Ok(())
    }

    fn fetch(&self, all: &[Item], work: &Work) -> Result<(), Halt<F::Fault>> {
        let Some(copies) = self.choice.down.as_ref().filter(|_| !all.is_empty()) else {
            return Ok(());
        };
        fs::create_dir_all(copies).map_err(|_| Halt::Away(copies.clone()))?;
        sweep(copies, all);
        each(all, |item| {
            self.go()?;
            match self.fetch_one(item, copies, work) {
                Ok(()) => {
                    work.note(|d| d.step.down += 1);
                    Ok(())
                }
                Err(Stop::File(why)) => {
                    work.bad(&item.name, why);
                    Ok(())
                }
                Err(Stop::All(h)) => Err(h),
            }
        })
    }

    fn fetch_one(&self, item: &Item, copies: &Path, work: &Work) -> Result<(), Stop<F::Fault>> {
        let free = || {
            (self.near.room)(copies)
                .unwrap_or(u64::MAX)
                .saturating_sub(SPARE)
        };
        let all = |h: Halt<F::Fault>| Stop::All(h);
        // (a server may send more than it said: no hand writes more than it has spoken for)
        let held = Held::of(&work.held, free(), item.size);
        let held = held.ok_or_else(|| all(Halt::Full(copies.to_path_buf())))?;
        let folder = copies.join(folder_of(item));
        fs::create_dir_all(&folder).map_err(|_| Stop::File(Why::Unwritable))?;
        let part = |n: &str| folder.join(format!("{HALF}{}{n}.part", remote::hex(&item.id)));
        let (photo, film) = (Part(part("")), Part(part("-film")));
        let failed = |f| match free() == 0 {
            true => Stop::All(Halt::Full(copies.to_path_buf())),
            false => self.fault(f, Why::Damaged),
        };
        (self.far.get(item, held.1, &photo.0, self.stop)).map_err(failed)?;
        let sum = match item.sum {
            // (checked before it gets a name)
            Some(sum) => match self.far.sum(&photo.0, self.stop) {
                Ok(s) if s == sum => Some(sum),
                Ok(_) => return Err(Stop::File(Why::Damaged)),
                Err(_) => {
                    self.go()?;
                    return Err(Stop::File(Why::Unwritable));
                }
            },
            None => {
                let long = stat(&photo.0).map(|s| s.0);
                if item.size > 0 && long != Some(item.size) {
                    return Err(Stop::File(Why::Damaged));
                }
                None
            }
        };
        let moves = match item.live {
            true => {
                let held = Held::of(&work.held, free(), 0);
                let held = held.ok_or_else(|| all(Halt::Full(copies.to_path_buf())))?;
                (self.far.film(item, held.1, &film.0, self.stop)).map_err(failed)?
            }
            false => None,
        };
        let same = |at: &Path| sum.is_some() && self.far.sum(at, self.stop).ok() == sum;
        let write = |_: io::Error| Stop::File(Why::Unwritable);
        let at = place(&photo.0, &folder, &plain(&item.name), item.taken, &same).map_err(write)?;
        let line = |path: &Path, sum| {
            let (size, changed) = stat(path).unwrap_or_default();
            Line {
                size,
                changed,
                sum,
                item: Some(item.id),
                ours: true,
                gone: false,
            }
        };
        if let Some(name) = moves {
            // (beside its photo, under the photo's name: that is what makes the two one)
            let end = name.rsplit_once('.').map_or("", |n| n.1);
            let known = FILMS.iter().any(|f| f.eq_ignore_ascii_case(end));
            let name = name_of(&at.with_extension(if known { end } else { "MOV" }));
            let film = place(&film.0, &folder, &name, item.taken, &|_| false).map_err(write)?;
            work.write(|l| l.put(&film, &line(&film, None)))?;
        }
        work.write(|l| l.put(&at, &line(&at, sum)))?;
        Ok(())
    }
}

/// The endings a Live Photo's film has.
const FILMS: [&str; 3] = ["mov", "mp4", "m4v"];

/// Room on the drive one hand has spoken for.
struct Held<'a>(&'a Mutex<u64>, u64);

impl<'a> Held<'a> {
    /// Speaks for `need` bytes of the `free` ones (0: not known, a hand's share of them), in one step with what the
    /// others have spoken for; `None`: there is too little.
    fn of(held: &'a Mutex<u64>, free: u64, need: u64) -> Option<Held<'a>> {
        let mut all = held.lock().unwrap_or_else(|e| e.into_inner());
        let left = free.saturating_sub(*all);
        let need = if need == 0 { left / HANDS as u64 } else { need };
        if need == 0 || need > left {
            return None;
        }
        *all += need;
        Some(Held(held, need))
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) -= self.1;
    }
}

/// What a half file's name begins with.
const HALF: &str = ".nyra-";

fn folder_of(item: &Item) -> PathBuf {
    let part = |p: &std::ffi::OsStr| plain(&p.to_string_lossy());
    item.folder.iter().map(part).collect()
}

/// Half files of a run that was killed: they are in the folders of what is still to come.
fn sweep(copies: &Path, all: &[Item]) {
    let folders: std::collections::HashSet<PathBuf> = all.iter().map(folder_of).collect();
    for folder in folders {
        let files = fs::read_dir(copies.join(folder)).into_iter().flatten();
        for f in files.flatten() {
            let name = f.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(HALF) && name.contains(".part") {
                let _ = fs::remove_file(f.path());
            }
        }
    }
}

/// A half file: gone when it is let go of (the whole one has its name by then).
struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn name_of(path: &Path) -> String {
    (path.file_name().unwrap_or_default().to_string_lossy()).into_owned()
}

/// Moves `part` to `name` in `folder`; where that is taken, to "name (2)": nothing is ever replaced. A file there
/// that `is_it` keeps its place.
fn place(
    part: &Path,
    folder: &Path,
    name: &str,
    taken: Option<i64>,
    is_it: &dyn Fn(&Path) -> bool,
) -> io::Result<PathBuf> {
    // (the photo's day, for what goes by a file's time)
    if let Some(t) = taken {
        let d = Duration::from_secs(t.unsigned_abs());
        let at = match t < 0 {
            true => UNIX_EPOCH.checked_sub(d),
            false => UNIX_EPOCH.checked_add(d),
        };
        let file = OpenOptions::new().write(true).open(part);
        if let Some((at, file)) = at.zip(file.ok()) {
            let _ = file.set_modified(at);
        }
    }
    let whole = Path::new(name);
    let (stem, end) = (whole.file_stem(), whole.extension());
    let stem = stem.unwrap_or_default().to_string_lossy();
    let end = end.map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
    for n in 1..10_000 {
        let at = match n {
            1 => folder.join(name),
            n => folder.join(format!("{stem} ({n}){end}")),
        };
        // (an empty file of ours takes the name, or fails if there is one)
        match OpenOptions::new().write(true).create_new(true).open(&at) {
            Ok(_) => {
                let moved = fs::rename(part, &at);
                if moved.is_err() {
                    let _ = fs::remove_file(&at);
                }
                return moved.map(|()| at);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if is_it(&at) {
                    return Ok(at);
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// A server's word as a file's name any system takes.
fn plain(name: &str) -> String {
    let name: String = (name.chars())
        .map(|c| match c {
            '<' | '>' | '"' | '|' | '?' | '*' | ':' | '/' | '\\' | '\0'..='\x1f' => '_',
            c => c,
        })
        .collect();
    // (Windows drops a dot or a space at the end, and a dot at the start hides a file)
    let name = name.trim().trim_end_matches(['.', ' ']);
    let name = match name.strip_prefix('.') {
        Some(rest) => format!("_{rest}"),
        None => name.to_string(),
    };
    let (stem, end) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && e.len() <= 10 => (s, format!(".{e}")),
        _ => (&*name, String::new()),
    };
    let first = stem.split('.').next().unwrap_or_default().to_uppercase();
    let device = matches!(&*first, "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|d| {
            first
                .strip_prefix(d)
                .is_some_and(|n| n.len() == 1 && n != "0")
        });
    let mut stem = match (stem, device) {
        ("", _) => "item".to_string(),
        (s, true) => format!("_{s}"),
        (s, false) => s.to_string(),
    };
    // (255 bytes is the most a name has, with room for " (2)" and the part's own)
    while stem.len() + end.len() > 200 {
        stem.pop();
    }
    stem + &end
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
