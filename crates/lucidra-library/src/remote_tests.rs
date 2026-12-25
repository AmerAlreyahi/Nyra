// SPDX-License-Identifier: GPL-3.0-or-later
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;
use crate::{Catalog, Cmd, Event, Library, Options};

const S: Source = [0x5e; 16];

/// An item on the fake server.
#[derive(Clone)]
struct There {
    n: u8,
    taken: &'static str,
    changed: i64,
    favorite: bool,
    checksum: &'static str,
}

fn there(n: u8, taken: &'static str) -> There {
    There {
        n,
        taken,
        changed: 1000,
        favorite: false,
        checksum: "a",
    }
}

type Items = Arc<Mutex<Vec<There>>>;

fn id(n: u8) -> ItemId {
    [n; 16]
}

/// A server that answers as Immich does (`crates/lucidra-sources` tests the real client): pages of two, what
/// changed from a moment on, the months, a month.
struct Fake {
    items: Items,
    asked: AtomicUsize,
    /// It answers nothing but this.
    broken: bool,
    /// Whose pictures it was told are stale.
    stale: Mutex<Vec<ItemId>>,
}

fn immich(items: &Items) -> Fake {
    Fake {
        items: items.clone(),
        asked: AtomicUsize::new(0),
        broken: false,
        stale: Mutex::default(),
    }
}

impl Fake {
    fn count(&self) -> usize {
        self.asked.load(Ordering::Relaxed)
    }

    fn ask(&self) -> Result<Vec<There>, &'static str> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        match self.broken {
            true => Err("broken"),
            false => Ok(self.items.lock().unwrap().clone()),
        }
    }
}

impl Server for Fake {
    type Fault = &'static str;

    fn page(&self, page: u32, since: Option<i64>) -> Result<Page, &'static str> {
        let mut items = self.ask()?;
        items.retain(|i| since.is_none_or(|s| i.changed >= s));
        let from = (page as usize - 1) * 2;
        Ok(Page {
            assets: items.iter().skip(from).take(2).map(asset).collect(),
            next: (items.len() > from + 2).then_some(page + 1),
        })
    }

    fn months(&self) -> Result<Vec<(String, u64)>, &'static str> {
        let items = self.ask()?;
        let mut months: Vec<&str> = items.iter().map(|i| &i.taken[..7]).collect();
        months.sort_unstable();
        months.dedup();
        let count = |m: &str| items.iter().filter(|i| i.taken.starts_with(m)).count() as u64;
        Ok(months
            .iter()
            .map(|m| (format!("{m}-01"), count(m)))
            .collect())
    }

    fn month(&self, month: &str) -> Result<Vec<ItemId>, &'static str> {
        let items = self.ask()?;
        let of = items.iter().filter(|i| i.taken.starts_with(&month[..7]));
        Ok(of.map(|i| id(i.n)).collect())
    }

    fn stale(&self, items: &[ItemId]) {
        self.stale.lock().unwrap().extend(items);
    }
}

fn asset(i: &There) -> Asset {
    let n = |r: std::ops::Range<usize>| i.taken[r].parse::<i64>().unwrap();
    let (y, m, d) = (n(0..4), n(5..7), n(8..10));
    let day = (0..40_000).find(|&day| civil(day) == (y, m as u32, d as u32));
    Asset {
        item: id(i.n),
        video: i.n.is_multiple_of(5),
        live: false,
        name: format!("photo {}.jpg", i.n),
        size: 1234,
        width: 400,
        height: 300,
        taken: day.unwrap() * 86_400 + 36_000,
        changed: i.changed,
        duration_ms: None,
        favorite: i.favorite,
        camera: None,
        lens: None,
        checksum: i.checksum.into(),
    }
}

pub(crate) struct Lib {
    pub lib: Library,
    events: Receiver<Event>,
    pub dir: std::path::PathBuf,
}

impl Lib {
    pub fn new(name: &str) -> Lib {
        let dir = std::env::temp_dir().join(format!("nyra-remote-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (tx, events) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let lib = Library::start(dir.clone(), Options::default(), move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        Lib { lib, events, dir }
    }

    fn sync(&self, server: &Fake) -> Result<Synced, Stopped<&'static str>> {
        self.sync_while(server, &mut |_| true)
    }

    fn sync_while(
        &self,
        server: &Fake,
        step: &mut dyn FnMut(Step) -> bool,
    ) -> Result<Synced, Stopped<&'static str>> {
        Sync {
            server,
            source: S,
            data: &self.dir,
            cache: &self.dir.join("cache"),
            shelf: &self.lib.shelf(),
            hearts: true,
            shown: true,
        }
        .run(step)
    }

    /// The catalog once `want` holds.
    pub fn catalog(&self, want: impl Fn(&Catalog) -> bool) -> Arc<Catalog> {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self
                .events
                .recv_timeout(left)
                .expect("the catalog never came to that")
            {
                Event::Catalog(c) if want(&c) => return c,
                Event::WriteFailed(e) => panic!("{e}"),
                _ => {}
            }
        }
    }
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn five() -> Items {
    Arc::new(Mutex::new(vec![
        there(1, "2026-12-05"),
        there(2, "2026-12-04"),
        there(3, "2026-11-30"),
        there(4, "2025-01-01"),
        there(5, "2024-02-29"),
    ]))
}

#[test]
fn ac_imm_5_the_items_stand_in_the_timeline_with_a_path_that_says_where_they_are() {
    let items = five();
    items.lock().unwrap()[1].favorite = true;
    let server = immich(&items);
    let lib = Lib::new("first");
    assert_eq!(
        lib.sync(&server),
        Ok(Synced {
            put: 5,
            gone: 0,
            of: 5
        })
    );
    let cat = lib.catalog(|c| c.items.len() == 5);
    assert_eq!((cat.images, cat.videos, cat.timeline.len()), (4, 1, 5));
    let newest = cat.timeline[0];
    assert_eq!(&*cat.items[newest as usize].name, "photo 1.jpg");
    let path = cat.path(newest).unwrap();
    assert_eq!(
        remote::parse(&path),
        Some(Remote {
            source: S,
            item: id(1)
        })
    );
    assert!(cat.items[cat.timeline[1] as usize].favorite);
    // every item is found by its path again (the Viewer's heart, a film's neighbours)
    for i in 0..cat.items.len() as u32 {
        assert_eq!(cat.find(&cat.path(i).unwrap()), Some(i));
        assert!(cat.is_remote(i));
    }
    // the folders: years and months, no folder per photo
    let dirs: Vec<String> = cat
        .dirs
        .iter()
        .map(|d| d.name.to_string_lossy().into_owned())
        .collect();
    for d in ["2026", "12", "11", "2025", "2024"] {
        assert!(dirs.iter().any(|x| x == d), "{dirs:?}");
    }
    assert!(dirs.iter().all(|d| d.len() <= 4), "{dirs:?}");
    // not to be shown: gone from the views, there again when they are
    assert!(lib.lib.shelf().show(S, false));
    lib.catalog(|c| c.items.is_empty() && c.roots.is_empty());
    assert!(lib.lib.shelf().show(S, true));
    let cat = lib.catalog(|c| c.items.len() == 5);
    let newest = cat.timeline[0];
    // a rescan of everything leaves them (there is no folder to walk)
    lib.lib.send(Cmd::Rescan(None));
    lib.lib.send(Cmd::Favorite(cat.item_id(newest), true));
    let cat = lib.catalog(|c| c.items.iter().filter(|i| i.favorite).count() == 2);
    assert_eq!(cat.items.len(), 5);
    // nothing of them is looked at for tags or faces, nor waits in the change log
    let conn = db::open_reader(&lib.dir).unwrap();
    let n = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(n("SELECT count(*) FROM roots WHERE smart = 1"), 0);
    assert_eq!(n("SELECT count(*) FROM search_fts"), 5);
}

#[test]
fn ac_imm_6_a_later_sync_asks_for_changes_alone_and_sees_what_is_gone() {
    let items = five();
    // (the server answers "since" with that very moment in it: only this one is of it)
    items.lock().unwrap()[0].changed = 2000;
    let server = immich(&items);
    let lib = Lib::new("later");
    lib.sync(&server).unwrap();
    let first = server.count();
    assert_eq!(first, 5, "three pages, and the months before and after");
    assert_eq!(lib.sync(&server).unwrap().gone, 0);
    {
        let mut i = items.lock().unwrap();
        // one deleted, one with another heart, one new
        i.remove(3);
        i[0].favorite = true;
        i[0].changed = 3000;
        i.push(There {
            changed: 3000,
            ..there(6, "2023-06-01")
        });
    }
    let thumb = thumbs::file_at(
        &lib.dir.join("cache"),
        &Remote {
            source: S,
            item: id(4),
        }
        .id(),
        320,
    );
    std::fs::create_dir_all(thumb.parent().unwrap()).unwrap();
    std::fs::write(&thumb, "x").unwrap();
    let before = server.count();
    assert_eq!(
        lib.sync(&server),
        Ok(Synced {
            put: 2,
            gone: 1,
            of: 0
        })
    );
    assert!(!thumb.exists());
    // (one page, the months; the month of the deleted one is empty there: not asked for)
    assert_eq!(server.count() - before, 2);
    let cat =
        lib.catalog(|c| c.items.len() == 5 && c.items.iter().any(|i| &*i.name == "photo 6.jpg"));
    let names: Vec<_> = cat
        .timeline
        .iter()
        .map(|&i| cat.items[i as usize].name.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        [
            "photo 1.jpg",
            "photo 2.jpg",
            "photo 3.jpg",
            "photo 5.jpg",
            "photo 6.jpg"
        ]
    );
    assert!(cat.items[cat.timeline[0] as usize].favorite);
    // an old one comes back without having changed (out of the archive): it is found all the same
    items.lock().unwrap().push(there(4, "2025-01-01"));
    lib.sync(&server).unwrap();
    lib.catalog(|c| c.items.len() == 6);
}

#[test]
fn ac_imm_6_another_day_or_name_moves_the_item_and_a_new_picture_is_told() {
    let items = five();
    let server = immich(&items);
    let lib = Lib::new("moved");
    lib.sync(&server).unwrap();
    {
        let mut i = items.lock().unwrap();
        i[0].taken = "2020-05-05";
        i[0].changed = 2000;
    }
    lib.sync(&server).unwrap();
    let cat = lib.catalog(|c| {
        c.timeline
            .last()
            .is_some_and(|&i| &*c.items[i as usize].name == "photo 1.jpg")
    });
    assert_eq!(cat.items.len(), 5, "it was copied, not moved");
    // another picture under the same item: whoever keeps a copy is told, once
    assert!(server.stale.lock().unwrap().is_empty());
    {
        let mut i = items.lock().unwrap();
        i[1].checksum = "b";
        i[1].changed = 3000;
    }
    lib.sync(&server).unwrap();
    lib.sync(&server).unwrap();
    assert_eq!(*server.stale.lock().unwrap(), [id(2)]);
}

#[test]
fn ac_imm_3_disconnecting_leaves_nothing_behind() {
    let items = five();
    let server = immich(&items);
    let lib = Lib::new("closed");
    lib.sync(&server).unwrap();
    let cat = lib.catalog(|c| c.items.len() == 5);
    let cache = lib.dir.join("cache");
    let here = |i: usize, side| thumbs::file_at(&cache, &cat.items[i].id, side);
    let other = thumbs::file_at(&cache, &[0x5e; 32].map(|b: u8| b ^ 1), 320);
    for f in [here(0, 320), here(1, 640), here(2, 1280), other.clone()] {
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, "x").unwrap();
    }
    let shelf = lib.lib.shelf();
    let root = shelf.ask(Write::Open(S, true)).unwrap().root;
    assert!(shelf.close(S, &cache));
    assert!(!here(0, 320).exists() && !here(1, 640).exists() && !here(2, 1280).exists());
    assert!(other.exists(), "another's thumbnail went too");
    // what a sync still brings does not bring the server back, nor after it was connected anew
    assert_eq!(shelf.ask(Write::Put(root, S, vec![], true)), None);
    assert_eq!(shelf.ask(Write::Synced(root, S, "5".into())), None);
    let anew = shelf.ask(Write::Open(S, true)).unwrap().root;
    assert_ne!(anew, root);
    assert_eq!(shelf.ask(Write::Put(root, S, vec![], true)), None);
    assert!(shelf.close(S, &cache));
    lib.catalog(|c| c.items.is_empty() && c.roots.is_empty());
    let conn = db::open_reader(&lib.dir).unwrap();
    for table in ["roots", "assets", "asset_paths", "search_fts", "gone_paths"] {
        let n: i64 = conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    assert_eq!(last_sync(&conn, &S), Ok(None));
}

#[test]
fn ac_imm_5_a_sync_can_be_stopped_and_a_broken_one_is_not_taken_for_whole() {
    let items = five();
    let server = immich(&items);
    let lib = Lib::new("stopped");
    let r = lib.sync_while(&server, &mut |s| {
        assert_eq!(s.of, 5, "a first sync knows how much there is");
        s.done < 2
    });
    assert_eq!(r, Err(Stopped::Asked));
    lib.catalog(|c| c.items.len() == 2);
    let broken = Fake {
        broken: true,
        ..immich(&items)
    };
    assert_eq!(lib.sync(&broken), Err(Stopped::Server("broken")));
    assert_eq!(
        lib.sync(&server),
        Ok(Synced {
            put: 5,
            gone: 0,
            of: 5
        }),
        "the next one reads it whole"
    );
}

/// AC-IMM-12: `cargo test -p lucidra-library --release -- --ignored imm_12 --nocapture`.
#[test]
#[ignore = "a measurement"]
fn ac_imm_12_a_hundred_thousand_server_items() {
    let lib = Lib::new("many");
    let shelf = lib.lib.shelf();
    let root = shelf.ask(Write::Open(S, true)).unwrap().root;
    let t = Instant::now();
    for page in 0..100u32 {
        let of = |i: u32| {
            let n = page * 1000 + i;
            let mut item = [0; 16];
            item[..4].copy_from_slice(&n.to_be_bytes());
            Asset {
                item,
                video: n.is_multiple_of(20),
                live: false,
                name: format!("IMG_{n:06}.jpg"),
                size: 3_000_000,
                width: 4000,
                height: 3000,
                taken: 1_766_000_000 - i64::from(n) * 3000,
                changed: 1,
                duration_ms: None,
                favorite: false,
                camera: Some("Canon R6".into()),
                lens: None,
                checksum: n.to_string(),
            }
        };
        shelf
            .ask(Write::Put(root, S, (0..1000).map(of).collect(), true))
            .unwrap();
    }
    eprintln!("written in {} ms", t.elapsed().as_millis());
    let conn = db::open_reader(&lib.dir).unwrap();
    let t = Instant::now();
    let cat = crate::catalog::load(&conn).unwrap();
    eprintln!(
        "loaded in {} ms, {} items, {} folders",
        t.elapsed().as_millis(),
        cat.items.len(),
        cat.dirs.len()
    );
    let t = Instant::now();
    let known: usize = known(&conn, &S).unwrap().values().map(HashSet::len).sum();
    eprintln!("compared in {} ms, {known}", t.elapsed().as_millis());
}
