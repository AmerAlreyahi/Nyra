// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SYNC-*: both sides are real here but for the network: files on the disk in a real library, and a server that
//! keeps its files in memory and answers as Immich does (`lucidra-sources/tests/real.rs` asks the real one).
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use lucidra_core::remote::{Asset, Page};

use lucidra_core::paths::real_path;

use super::*;
use crate::Cmd;
use crate::remote::tests::Lib;

const S: Source = [0x5e; 16];
/// 2026-12-05 10:00.
const DAY: i64 = 1_796_464_800;

#[derive(Clone, Default)]
struct Kept {
    name: String,
    bytes: Vec<u8>,
    trashed: bool,
    favorite: bool,
    film: Option<Vec<u8>>,
}

#[derive(Default)]
struct Fake {
    items: Mutex<BTreeMap<ItemId, Kept>>,
    albums: Mutex<BTreeMap<String, HashSet<ItemId>>>,
    puts: AtomicUsize,
    gets: AtomicUsize,
    /// It gives this item with a byte wrong.
    spoils: Mutex<Option<ItemId>>,
    /// It is gone after so many more files.
    lasts: Mutex<Option<usize>>,
}

/// (any checksum will do: the real one is SHA-1)
fn sum_of(bytes: &[u8]) -> Sum {
    blake3::hash(bytes).as_bytes()[..20].try_into().unwrap()
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let n = three.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - three.len()));
        for i in 0..4 {
            out.push(match i <= three.len() {
                true => char::from(ABC[(n >> (18 - 6 * i) & 63) as usize]),
                false => '=',
            });
        }
    }
    out
}

impl Fake {
    fn add(&self, n: u8, name: &str, bytes: &[u8]) -> ItemId {
        let kept = Kept {
            name: name.into(),
            bytes: bytes.into(),
            ..Kept::default()
        };
        self.items.lock().unwrap().insert([n; 16], kept);
        [n; 16]
    }

    fn edit(&self, id: ItemId, f: impl FnOnce(&mut Kept)) {
        f(self.items.lock().unwrap().get_mut(&id).unwrap());
    }

    fn names(&self) -> Vec<String> {
        let items = self.items.lock().unwrap();
        let mut out: Vec<_> = (items.values().filter(|k| !k.trashed))
            .map(|k| k.name.clone())
            .collect();
        out.sort();
        out
    }

    fn one_more(&self) -> Result<(), &'static str> {
        match &mut *self.lasts.lock().unwrap() {
            Some(0) => Err("down"),
            Some(n) => {
                *n -= 1;
                Ok(())
            }
            None => Ok(()),
        }
    }
}

/// The catalog's own sync of the same server.
impl crate::remote::Server for Fake {
    type Fault = &'static str;

    fn page(&self, _: u32, _: Option<i64>) -> Result<Page, &'static str> {
        let items = self.items.lock().unwrap();
        let live = items.iter().filter(|(_, k)| !k.trashed);
        Ok(Page {
            assets: live
                .map(|(id, k)| Asset {
                    item: *id,
                    video: k.name.ends_with("mp4"),
                    live: k.film.is_some(),
                    name: k.name.clone(),
                    size: k.bytes.len() as u64,
                    width: 40,
                    height: 30,
                    taken: DAY,
                    changed: 1,
                    duration_ms: None,
                    favorite: k.favorite,
                    camera: None,
                    lens: None,
                    checksum: base64(&sum_of(&k.bytes)),
                })
                .collect(),
            next: None,
        })
    }

    fn months(&self) -> Result<Vec<(String, u64)>, &'static str> {
        Ok(vec![("2026-12-01".into(), self.names().len() as u64)])
    }

    fn month(&self, _: &str) -> Result<Vec<ItemId>, &'static str> {
        let items = self.items.lock().unwrap();
        let live = items.iter().filter(|(_, k)| !k.trashed);
        Ok(live.map(|(id, _)| *id).collect())
    }

    fn stale(&self, _: &[ItemId]) {}
}

impl Far for Fake {
    type Fault = &'static str;

    fn sum(&self, path: &Path, _: &dyn Fn() -> bool) -> io::Result<Sum> {
        fs::read(path).map(|b| sum_of(&b))
    }

    fn has(&self, sums: &[Sum]) -> Result<Vec<There>, &'static str> {
        let items = self.items.lock().unwrap();
        let of = |s: &Sum| {
            let same = |(_, k): &(&ItemId, &Kept)| sum_of(&k.bytes) == *s;
            items.iter().find(same).map_or(There::No, |(id, k)| {
                let (item, trashed) = (*id, k.trashed);
                There::Yes { item, trashed }
            })
        };
        Ok(sums.iter().map(of).collect())
    }

    fn put(&self, f: &Sent, _: &(dyn Fn() -> bool + Sync)) -> Result<ItemId, &'static str> {
        self.one_more()?;
        let name = f.path.file_name().unwrap().to_string_lossy().into_owned();
        if name.contains("unwanted") {
            return Err("no such kind");
        }
        let n = self.puts.fetch_add(1, Ordering::Relaxed) as u8;
        let id = self.add(100 + n, &name, &fs::read(f.path).unwrap());
        self.edit(id, |k| k.favorite = f.favorite);
        Ok(id)
    }

    fn get(
        &self,
        i: &Item,
        most: u64,
        to: &Path,
        _: &dyn Fn() -> bool,
    ) -> Result<(), &'static str> {
        assert_eq!(most, i.size);
        self.one_more()?;
        self.gets.fetch_add(1, Ordering::Relaxed);
        let mut bytes = self.items.lock().unwrap()[&i.id].bytes.clone();
        if *self.spoils.lock().unwrap() == Some(i.id) {
            bytes[0] ^= 1;
        }
        fs::write(to, bytes).map_err(|_| "disk")
    }

    fn film(
        &self,
        i: &Item,
        _: u64,
        to: &Path,
        _: &dyn Fn() -> bool,
    ) -> Result<Option<String>, &'static str> {
        let film = self.items.lock().unwrap()[&i.id].film.clone();
        let film = film.ok_or("no film")?;
        fs::write(to, film).map_err(|_| "disk")?;
        Ok(Some("whatever/..\\x:.exe".into()))
    }

    fn trash(&self, items: &[ItemId]) -> Result<(), &'static str> {
        items
            .iter()
            .for_each(|i| self.edit(*i, |k| k.trashed = true));
        Ok(())
    }

    fn album(&self, name: &str, items: &[ItemId]) -> Result<(), &'static str> {
        let mut all = self.albums.lock().unwrap();
        all.entry(name.into()).or_default().extend(items);
        Ok(())
    }

    fn chosen(&self, id: &str) -> Result<Vec<ItemId>, &'static str> {
        Ok(self.albums.lock().unwrap()[id].iter().copied().collect())
    }

    fn is_over(f: &&'static str) -> bool {
        *f == "down"
    }
}

/// A library with one folder, a server, and a folder for copies in the library too.
struct Bench {
    server: Fake,
    lib: Lib,
    here: PathBuf,
    copies: PathBuf,
    room: Mutex<Option<u64>>,
    stop: AtomicBool,
}

impl Bench {
    fn new(name: &str) -> Bench {
        let lib = Lib::new(&format!("mirror-{name}"));
        let (here, copies) = (lib.dir.join("Pictures"), lib.dir.join("Immich"));
        fs::create_dir_all(&here).unwrap();
        Bench {
            server: Fake::default(),
            lib,
            here,
            copies,
            room: Mutex::default(),
            stop: AtomicBool::new(false),
        }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let at = self.here.join(name);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(&at, bytes).unwrap();
        at
    }

    /// The library has what is on the disk and on the server.
    fn look(&self) {
        for dir in [&self.here, &self.copies] {
            if dir.is_dir() {
                self.lib.lib.send(Cmd::AddRoot(dir.clone()));
            }
        }
        self.lib.lib.send(Cmd::Rescan(None));
        let media = |dir| files(dir).keys().filter(|n| !n.contains(".nyra")).count();
        let on_disk = media(&self.here) + media(&self.copies);
        crate::remote::Sync {
            server: &self.server,
            source: S,
            data: &self.lib.dir,
            cache: &self.lib.dir.join("cache"),
            shelf: &self.lib.lib.shelf(),
            hearts: true,
            shown: true,
        }
        .run(&mut |_| true)
        .unwrap();
        let until = Instant::now() + Duration::from_secs(60);
        let conn = crate::db::open_reader(&self.lib.dir).unwrap();
        while super::here::locals(&conn, false).unwrap().len() != on_disk {
            assert!(Instant::now() < until, "the scan did not see {on_disk}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn mirror<T>(&self, choice: &Choice, f: impl FnOnce(&Mirror<Fake>) -> T) -> T {
        let trash = |all: Vec<PathBuf>| {
            all.iter().for_each(|p| fs::remove_file(p).unwrap());
            all
        };
        let (room, stop) = (&self.room, &self.stop);
        f(&Mirror {
            far: &self.server,
            near: Near {
                trash: &trash,
                room: &|_| *room.lock().unwrap(),
            },
            source: S,
            data: &self.lib.dir,
            choice,
            stop: &|| stop.load(Ordering::Relaxed),
        })
    }

    fn plan(&self, choice: &Choice) -> Plan {
        self.look();
        self.mirror(choice, |m| m.plan().unwrap())
    }

    /// Plans and does it; what it did.
    fn go(&self, choice: &Choice) -> Did {
        let plan = self.plan(choice);
        let (did, end) = self.mirror(choice, |m| m.run(plan, &|_| {}));
        assert_eq!(end, Ok(()), "{did:?}");
        did
    }

    fn both(&self) -> Choice {
        Choice {
            up: vec![self.here.clone()],
            down: Some(self.copies.clone()),
            ..Choice::default()
        }
    }
}

/// Every file under `dir`, by its path there.
fn files(dir: &Path) -> HashMap<String, Vec<u8>> {
    let mut out = HashMap::new();
    let mut open = vec![dir.to_path_buf()];
    while let Some(d) = open.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let at = e.path();
            if at.is_dir() {
                open.push(at);
            } else {
                let name = at.strip_prefix(dir).unwrap().to_string_lossy();
                out.insert(name.replace('\\', "/"), fs::read(&at).unwrap());
            }
        }
    }
    out
}

fn sizes(p: &Plan) -> [usize; 4] {
    [
        p.up.len(),
        p.down.len(),
        p.drop_here.len(),
        p.drop_there.len(),
    ]
}

/// AC-SYNC-1, -2, -3, AC-SVC-7: both ways; what is on both sides under another name is left alone; the second time
/// there is nothing to do.
#[test]
fn ac_sync_1_both_sides_get_what_they_miss_and_nothing_twice() {
    let b = Bench::new("both");
    b.write("a.jpg", b"only here");
    b.write("trip/b.jpg", b"on both sides");
    b.server.add(1, "other name.jpg", b"on both sides");
    b.server.add(2, "c.jpg", b"only there!");
    // (as long as another, and not it)
    b.server.add(3, "a.jpg", b"only her!");
    let plan = b.plan(&b.both());
    assert_eq!((sizes(&plan), plan.same), ([1, 2, 0, 0], 1));
    assert_eq!((plan.up_bytes(), plan.down_bytes()), (9, 20));
    assert!(files(&b.copies).is_empty(), "a plan writes no file");
    let did = b.go(&b.both());
    assert_eq!((did.step.up, did.step.down, did.bad), (1, 2, vec![]));
    let copies = files(&b.copies);
    assert_eq!(copies["2026/12/c.jpg"], b"only there!");
    assert_eq!(copies["2026/12/a.jpg"], b"only her!");
    assert_eq!(copies.len(), 2, "{:?}", copies.keys());
    assert_eq!(
        b.server.names(),
        ["a.jpg", "a.jpg", "c.jpg", "other name.jpg"]
    );
    let at = fs::metadata(b.copies.join("2026/12/c.jpg")).unwrap();
    let at = at.modified().unwrap().duration_since(std::time::UNIX_EPOCH);
    assert_eq!(at.unwrap().as_secs() as i64, DAY, "the photo's day");
    let again = b.plan(&b.both());
    assert!(again.is_empty(), "{again:?}");
    assert_eq!(again.same, 4);
    // each shows once: the file here
    let twins = twins(&b.lib.dir, &S).unwrap();
    assert_eq!(twins.len(), 4);
    b.lib.lib.shelf().twins(S, twins);
    let cat = b.lib.catalog(|c| c.timeline.len() == 4);
    assert!((0..4).all(|i| !cat.is_remote(i)));
    // (AC-SF-2: and each is known to be there too, also when another file goes)
    let there = |cat: &crate::Catalog| {
        let root = cat
            .roots
            .iter()
            .position(|r| lucidra_core::remote::is_remote(&r.path))
            .unwrap();
        (0..cat.items.len() as u32)
            .filter(|&i| cat.is_on(i, root as u32))
            .count()
    };
    assert_eq!((cat.both.len(), there(&cat)), (4, 4));
    let less = cat.without_many(&[1]).unwrap();
    assert_eq!((less.items.len(), there(&less)), (3, 3));
    // the file goes: the server's shows again
    fs::remove_file(b.here.join("a.jpg")).unwrap();
    b.look();
    b.lib
        .lib
        .shelf()
        .twins(S, super::twins(&b.lib.dir, &S).unwrap());
    b.lib
        .catalog(|c| c.timeline.len() == 4 && (0..4).any(|i| c.is_remote(i)));
}

/// AC-SYNC-1: a folder chosen by a link (or by Windows' short name) is the folder it leads to: the library knows its
/// files by their real place, and none of them went up. The copies' folder is still to be made.
#[cfg(unix)]
#[test]
fn ac_sync_1_a_folder_chosen_by_a_link() {
    let mut b = Bench::new("link");
    let link = b.lib.dir.join("link");
    std::os::unix::fs::symlink(&b.lib.dir, &link).unwrap();
    (b.here, b.copies) = (link.join("Pictures"), link.join("Immich"));
    b.write("a.jpg", b"only here");
    b.server.add(1, "c.jpg", b"only there!");
    let did = b.go(&b.both());
    assert_eq!((did.step.up, did.step.down, did.bad), (1, 1, vec![]));
    let again = b.plan(&b.both());
    assert!(again.is_empty(), "{again:?}");
    // and a delete there is a delete of the copy
    b.server
        .items
        .lock()
        .unwrap()
        .retain(|_, k| k.name != "c.jpg");
    let choice = Choice {
        deletes: true,
        ..b.both()
    };
    assert_eq!(sizes(&b.plan(&choice)), [0, 0, 1, 0]);
}

/// AC-SYNC-4: by default a delete does not travel, and what was deleted does not come back.
#[test]
fn ac_sync_4_a_delete_stays_on_its_side() {
    let b = Bench::new("stays");
    b.write("a.jpg", b"from here");
    b.write("b.jpg", b"from here too");
    b.server.add(1, "c.jpg", b"from there");
    b.server.add(2, "d.jpg", b"from there too");
    b.go(&b.both());
    // one of each deleted here, one of each there
    fs::remove_file(b.here.join("a.jpg")).unwrap();
    fs::remove_file(b.copies.join("2026/12/c.jpg")).unwrap();
    let sent = |name: &str| {
        let items = b.server.items.lock().unwrap();
        *items.iter().find(|(_, k)| k.name == name).unwrap().0
    };
    b.server.trash(&[sent("b.jpg")]).unwrap();
    // (gone for good, not only in the trash)
    let d = sent("d.jpg");
    b.server.items.lock().unwrap().remove(&d);
    for _ in 0..2 {
        let did = b.go(&b.both());
        assert_eq!((did.step.up, did.step.down), (0, 0));
        assert!(did.trashed_here.is_empty() && did.trashed_there == 0);
    }
    assert_eq!(b.server.names(), ["a.jpg", "c.jpg"]);
    assert_eq!(files(&b.here).len() + files(&b.copies).len(), 2);
    // moved since, it is still the file whose item was deleted there
    fs::rename(b.here.join("b.jpg"), b.here.join("moved.jpg")).unwrap();
    b.go(&b.both());
    assert_eq!(b.server.names(), ["a.jpg", "c.jpg"]);
}

/// AC-SYNC-5: with the switch on it goes to the other side's trash; not a file that changed, not with its folder
/// away.
#[test]
fn ac_sync_5_a_delete_travels_when_asked_and_only_what_was_synced() {
    let b = Bench::new("travels");
    for n in ["a.jpg", "b.jpg", "c.jpg"] {
        b.write(n, n.as_bytes());
    }
    b.server.add(1, "d.jpg", b"from there");
    let choice = Choice {
        deletes: true,
        ..b.both()
    };
    b.go(&choice);
    let id = |name: &str| {
        let items = b.server.items.lock().unwrap();
        *items.iter().find(|(_, k)| k.name == name).unwrap().0
    };
    fs::remove_file(b.here.join("a.jpg")).unwrap();
    b.server
        .trash(&[id("b.jpg"), id("c.jpg"), id("d.jpg")])
        .unwrap();
    b.write("c.jpg", b"edited since");
    let plan = b.plan(&choice);
    assert_eq!(sizes(&plan), [1, 0, 2, 1], "{plan:?}");
    // edited between the plan and the run: it stays too
    b.write("b.jpg", b"b.jpX");
    let (did, end) = b.mirror(&choice, |m| m.run(plan, &|_| {}));
    assert_eq!(end, Ok(()));
    assert_eq!(
        did.trashed_here,
        [real_path(&b.copies.join("2026/12/d.jpg"))]
    );
    assert_eq!(did.trashed_there, 1);
    assert_eq!(files(&b.here).len(), 2);
    assert_eq!(b.server.names(), ["c.jpg"], "the edited one went up");
    // the folder is away (a drive): nothing is deleted for it, and nothing sent
    let away = b.lib.dir.join("away");
    b.go(&choice);
    fs::rename(&b.here, &away).unwrap();
    let plan = b.mirror(&choice, |m| m.plan().unwrap());
    assert_eq!((sizes(&plan)[0], plan.deletes()), (0, 0), "{plan:?}");
    // (its empty mount point is there: the same)
    fs::create_dir_all(&b.here).unwrap();
    let plan = b.mirror(&choice, |m| m.plan().unwrap());
    assert_eq!((sizes(&plan)[0], plan.deletes()), (0, 0), "{plan:?}");
    fs::remove_dir(&b.here).unwrap();
    fs::rename(&away, &b.here).unwrap();
    // (back before it is deleted there: it is not)
    fs::rename(b.here.join("c.jpg"), b.lib.dir.join("x")).unwrap();
    let plan = b.plan(&choice);
    assert_eq!(plan.deletes(), 1, "{plan:?}");
    fs::rename(b.lib.dir.join("x"), b.here.join("c.jpg")).unwrap();
    let (did, _) = b.mirror(&choice, |m| m.run(plan, &|_| {}));
    assert_eq!(did.trashed_there, 0);
}

/// AC-SYNC-5: a server's answer that is short of items deletes nothing: each is asked about.
#[test]
fn ac_sync_5_a_list_cut_short_deletes_nothing() {
    let b = Bench::new("short");
    b.write("a.jpg", b"a");
    let choice = Choice {
        deletes: true,
        ..b.both()
    };
    b.go(&choice);
    b.look();
    // (the catalog lost the item: the server has it)
    let shelf = b.lib.lib.shelf();
    let conn = crate::db::open_reader(&b.lib.dir).unwrap();
    let root = crate::remote::root_id(&conn, &S).unwrap().unwrap();
    let all = b.server.items.lock().unwrap().keys().copied().collect();
    assert!(shelf.gone(root, S, all));
    let plan = b.mirror(&choice, |m| m.plan().unwrap());
    assert_eq!(plan.deletes(), 0, "{plan:?}");
}

/// AC-SYNC-6, -7: a server that goes away stops the run and what was done is kept; a file that is bad is told and
/// the others go on; no half file is left.
#[test]
fn ac_sync_6_a_run_goes_on_from_where_it_ended() {
    let b = Bench::new("goes-on");
    for n in 0..10u8 {
        b.server
            .add(n, &format!("{n}.jpg"), format!("picture {n}").as_bytes());
    }
    b.write("unwanted.jpg", b"?");
    *b.server.lasts.lock().unwrap() = Some(4);
    let plan = b.plan(&b.both());
    let (did, end) = b.mirror(&b.both(), |m| m.run(plan, &|_| {}));
    assert_eq!(end, Err(Halt::Server("down")));
    // (the one it does not take was one of the four)
    assert_eq!((did.step.down, did.step.bad), (3, 1), "{did:?}");
    *b.server.lasts.lock().unwrap() = None;
    *b.server.spoils.lock().unwrap() = Some([9; 16]);
    // (killed as it wrote: what that left goes; a file of the user's of nearly that name does not)
    let month = b.copies.join("2026/12");
    fs::write(month.join(".nyra-0909.partThreadId(7)"), b"half").unwrap();
    fs::write(b.copies.join(".nyra-mine"), b"not Nyra's").unwrap();
    let done = b.server.gets.load(Ordering::Relaxed);
    let did = b.go(&b.both());
    let copies = files(&b.copies);
    assert_eq!(copies.len(), 10, "{:?}", copies.keys());
    fs::remove_file(b.copies.join(".nyra-mine")).unwrap();
    assert!(copies.keys().all(|n| !n.contains("part")));
    assert_eq!(b.server.gets.load(Ordering::Relaxed) - done, 7);
    let bad: HashMap<&str, Why> = did.bad.iter().map(|b| (&*b.name, b.why)).collect();
    let want = [("9.jpg", Why::Damaged), ("unwanted.jpg", Why::Refused)];
    assert_eq!(bad, want.into());
    // stopped before it began
    b.stop.store(true, Ordering::Relaxed);
    let end = b.mirror(&b.both(), |m| m.plan());
    assert_eq!(end, Err(Halt::Asked));
    b.stop.store(false, Ordering::Relaxed);
    // no room
    *b.server.spoils.lock().unwrap() = None;
    *b.room.lock().unwrap() = Some(100 << 20);
    let plan = b.plan(&b.both());
    let (_, end) = b.mirror(&b.both(), |m| m.run(plan, &|_| {}));
    assert_eq!(end, Err(Halt::Full(real_path(&b.copies))));
    assert_eq!(files(&b.copies).len(), 9);
}

/// AC-SYNC-2: a name that is taken is never replaced; the server's word for a name leads nowhere.
#[test]
fn ac_sync_2_nothing_is_replaced_and_names_are_made_safe() {
    let b = Bench::new("names");
    b.server.add(1, "a.jpg", b"first");
    b.server.add(2, "a.jpg", b"second");
    b.server.add(3, "../../x.jpg", b"third");
    b.server.add(4, "CON.jpg", b"fourth");
    b.server
        .add(5, &format!("{}.jpg", "ص".repeat(200)), b"fifth");
    let there = b.copies.join("2026/12");
    fs::create_dir_all(&there).unwrap();
    fs::write(there.join("a.jpg"), b"the user's own").unwrap();
    b.go(&Choice {
        up: vec![],
        ..b.both()
    });
    let copies = files(&b.copies);
    assert_eq!(copies["2026/12/a.jpg"], b"the user's own");
    let two = [&copies["2026/12/a (2).jpg"], &copies["2026/12/a (3).jpg"]];
    assert!(two.iter().any(|t| *t == b"first") && two.iter().any(|t| *t == b"second"));
    assert_eq!(copies["2026/12/_CON.jpg"], b"fourth");
    assert_eq!(copies.len(), 6, "{:?}", copies.keys());
    assert!(copies.keys().all(|n| n.starts_with("2026/12/")));
}

/// AC-SYNC-9, -10, -2: albums for what goes up, a Live Photo with its film, favourites and albums alone.
#[test]
fn ac_sync_9_albums_live_photos_and_only_what_is_chosen() {
    let b = Bench::new("albums");
    b.write("trip/a.jpg", b"a");
    b.write("b.jpg", b"bb");
    let live = b.server.add(1, "IMG_1.HEIC", b"still");
    b.server.edit(live, |k| k.film = Some(b"moves".to_vec()));
    b.server.edit(live, |k| k.favorite = true);
    let two = b.server.add(2, "c.jpg", b"ccc");
    b.server.add(3, "d.jpg", b"dddd");
    b.server.album("x", &[two]).unwrap();
    let mut choice = Choice {
        album: Into::Folders,
        take: Take::Favorites,
        ..b.both()
    };
    b.go(&choice);
    let copies = files(&b.copies);
    assert_eq!(copies["2026/12/IMG_1.HEIC"], b"still");
    assert_eq!(copies["2026/12/IMG_1.MOV"], b"moves");
    assert_eq!(copies.len(), 2);
    let albums = b.server.albums.lock().unwrap().clone();
    let sizes: Vec<_> = albums.iter().map(|(n, i)| (&**n, i.len())).collect();
    assert_eq!(sizes, [("Pictures", 1), ("trip", 1), ("x", 1)]);
    choice.take = Take::Chosen(vec!["x".into()]);
    let did = b.go(&choice);
    assert_eq!((did.step.up, did.step.down), (0, 1), "{did:?}");
    assert!(files(&b.copies).contains_key("2026/12/c.jpg"));
}

/// The ledger is lost: it is made again, and nothing is deleted or copied for want of it.
#[test]
fn ac_sync_6_without_its_ledger_nothing_moves() {
    let b = Bench::new("lost");
    b.write("a.jpg", b"from here");
    b.server.add(1, "c.jpg", b"from there");
    let choice = Choice {
        deletes: true,
        ..b.both()
    };
    b.go(&choice);
    assert!(forget(&b.lib.dir, &S));
    let plan = b.plan(&choice);
    // (what goes up is asked about when it is read; it is there)
    let did = b.go(&choice);
    assert_eq!(plan.down.len() + plan.deletes(), 0, "{plan:?}");
    assert_eq!(b.server.puts.load(Ordering::Relaxed), 1, "{did:?}");
}

/// 50,000 items and files: a plan that finds nothing new is quick.
#[test]
#[ignore = "a measure, by hand"]
fn ac_sync_a_plan_of_a_large_library() {
    let b = Bench::new("large");
    for n in 0..50_000u32 {
        let name = format!("{:03}/{n}.jpg", n / 500);
        b.write(&name, format!("{n:06}").as_bytes());
        let mut id = [0; 16];
        id[..4].copy_from_slice(&n.to_be_bytes());
        let kept = Kept {
            name: format!("{n}.jpg"),
            bytes: format!("{n:06}").into(),
            ..Kept::default()
        };
        b.server.items.lock().unwrap().insert(id, kept);
    }
    b.look();
    for _ in 0..2 {
        let t = Instant::now();
        let plan = b.mirror(&b.both(), |m| m.plan().unwrap());
        eprintln!("plan: {:?}, same {}", t.elapsed(), plan.same);
        assert!(plan.is_empty() && plan.same == 50_000);
    }
    let t = Instant::now();
    assert_eq!(twins(&b.lib.dir, &S).unwrap().len(), 50_000);
    eprintln!("twins: {:?}", t.elapsed());
}
