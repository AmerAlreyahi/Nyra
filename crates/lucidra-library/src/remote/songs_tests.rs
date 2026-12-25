// SPDX-License-Identifier: GPL-3.0-or-later
use std::cell::{Cell, RefCell};
use std::time::Instant;

use super::super::tests::Lib;
use super::*;
use crate::albums::MusicIndex;

const S: Source = [0x5b; 16];

/// A music server: pages of three.
#[derive(Default)]
struct Fake {
    songs: RefCell<Vec<Song>>,
    hearts: RefCell<Vec<ItemId>>,
    lists: RefCell<Vec<Playlist>>,
    lists_read: Cell<u32>,
    state: RefCell<Option<&'static str>>,
    /// It says it has this many more than it shows.
    hides: Cell<u64>,
    asked: Cell<u32>,
}

impl Server for Fake {
    type Fault = &'static str;

    fn state(&self) -> Result<Option<(String, u64)>, &'static str> {
        let n = self.songs.borrow().len() as u64 + self.hides.get();
        Ok(self.state.borrow().map(|s| (s.to_string(), n)))
    }

    fn songs(&self, from: u32) -> Result<Vec<Song>, &'static str> {
        self.asked.set(self.asked.get() + 1);
        let all = self.songs.borrow();
        Ok(all.iter().skip(from as usize).take(3).cloned().collect())
    }

    fn hearts(&self) -> Result<Vec<ItemId>, &'static str> {
        Ok(self.hearts.borrow().clone())
    }

    fn playlists(&self) -> Result<Vec<Playlist>, &'static str> {
        let bare = |p: &Playlist| Playlist {
            songs: None,
            ..p.clone()
        };
        Ok(self.lists.borrow().iter().map(bare).collect())
    }

    fn playlist(&self, id: &str) -> Result<Option<Vec<ItemId>>, &'static str> {
        self.lists_read.set(self.lists_read.get() + 1);
        let all = self.lists.borrow();
        Ok(all.iter().find(|p| p.id == id).unwrap().songs.clone())
    }
}

fn song(n: u8, artist: &str, album: &str) -> Song {
    Song {
        item: [n; 16],
        id: format!("id/{n}"),
        title: format!("Tone {n}"),
        artist: Some(artist.into()),
        album: Some(album.into()),
        genre: Some("Nature".into()),
        track: Some(n.into()),
        year: Some(2020),
        seconds: Some(5),
        size: 9,
        ending: "mp3".into(),
        cover: Some(format!("al-{album}")),
        added: Some(1_798_147_817_000),
        ..Song::default()
    }
}

fn five() -> Fake {
    let songs = vec![
        song(1, "Sea", "Waves"),
        song(2, "Sea", "Waves"),
        song(3, "Sea", "Deep"),
        song(4, "Forest", "Leaves"),
        song(5, "Forest", "Leaves"),
    ];
    Fake {
        songs: songs.into(),
        state: Some("one").into(),
        ..Fake::default()
    }
}

fn sync(l: &Lib, server: &Fake) -> Result<Synced, Stopped<&'static str>> {
    Sync {
        server,
        source: S,
        data: &l.dir,
        cache: &l.dir.join("cache"),
        shelf: &l.lib.shelf(),
        hearts: true,
        shown: true,
    }
    .run(&mut |_| true)
}

#[test]
fn ac_sub_2_songs_stand_in_music_with_albums_and_artists() {
    let (l, server) = (Lib::new("songs"), five());
    server.hearts.borrow_mut().push([4; 16]);
    assert_eq!(
        sync(&l, &server).unwrap(),
        Synced {
            put: 5,
            gone: 0,
            of: 5
        }
    );
    let cat = l.catalog(|c| c.audio == 5 && c.items.iter().any(|i| i.favorite));
    assert_eq!((cat.images, cat.videos, cat.timeline.len()), (0, 0, 0));
    assert_eq!(cat.sizes.total(), 0, "nothing of it is on this computer");
    let index = MusicIndex::of(&cat);
    let albums: Vec<_> = index
        .albums
        .iter()
        .map(|a| (&*a.name, a.songs.len()))
        .collect();
    assert_eq!(albums, [("Deep", 1), ("Leaves", 2), ("Waves", 2)]);
    assert_eq!(index.artists.len(), 2);
    let one = cat
        .songs
        .iter()
        .find(|s| s.title.as_deref() == Some("Tone 4"))
        .unwrap();
    assert_eq!(
        (one.genre.as_deref(), one.year, one.track),
        (Some("Nature"), 2020, 4)
    );
    assert!(cat.items[one.item as usize].favorite && cat.is_remote(one.item));
    let at = remote::parse(&cat.path(one.item).unwrap()).unwrap();
    assert_eq!(
        at,
        Remote {
            source: S,
            item: [4; 16]
        }
    );
    let own = super::song(&l.dir, &at).unwrap();
    assert_eq!(
        (&*own.id, own.cover.as_deref()),
        ("id/4", Some("al-Leaves"))
    );
    assert_eq!(
        (&*own.title, own.seconds, own.track),
        ("Tone 4", Some(5), Some(4))
    );
    let other = Remote {
        source: S,
        item: [9; 16],
    };
    assert_eq!(super::song(&l.dir, &other), None);
}

#[test]
fn ac_sub_2_songs_are_read_again_only_after_a_scan_and_hearts_always() {
    let (l, server) = (Lib::new("songs-again"), five());
    sync(&l, &server).unwrap();
    let asked = server.asked.get();
    server.hearts.borrow_mut().push([1; 16]);
    sync(&l, &server).unwrap();
    assert_eq!(server.asked.get(), asked, "nothing was scanned");
    l.catalog(|c| c.items.iter().filter(|i| i.favorite).count() == 1);
    server.hearts.borrow_mut().clear();
    server.songs.borrow_mut().remove(0);
    server.songs.borrow_mut()[0].cover = Some("new".into());
    *server.state.borrow_mut() = Some("two");
    let done = sync(&l, &server).unwrap();
    assert_eq!((done.put, done.gone, done.of), (4, 1, 0));
    l.catalog(|c| c.audio == 4 && !c.items.iter().any(|i| i.favorite));
}

#[test]
fn ac_sub_2_a_server_that_shows_less_than_it_has_loses_nothing_here() {
    let (l, server) = (Lib::new("songs-half"), five());
    sync(&l, &server).unwrap();
    server.songs.borrow_mut().truncate(2);
    for (state, hides) in [(None, 0), (Some("two"), 3)] {
        *server.state.borrow_mut() = state;
        server.hides.set(hides);
        assert_eq!(sync(&l, &server).unwrap().gone, 0);
    }
    server.hides.set(0);
    assert_eq!(
        sync(&l, &server).unwrap().gone,
        3,
        "and is asked again next time"
    );
}

fn list(id: &str, name: &str, stamp: Option<&str>, songs: &[u8]) -> Playlist {
    Playlist {
        id: id.into(),
        name: name.into(),
        stamp: stamp.map(Into::into),
        songs: Some(songs.iter().map(|&n| [n; 16]).collect()),
    }
}

/// The playlists of a catalog: name and the titles of the songs.
fn lists(cat: &crate::Catalog) -> Vec<(String, Vec<String>)> {
    let title = |&i: &u32| cat.songs[i as usize].title.clone().unwrap().into();
    (cat.playlists.iter())
        .map(|p| (p.name.to_string(), p.songs.iter().map(title).collect()))
        .collect()
}

#[test]
fn ac_sub_6_playlists_keep_their_order_and_follow_the_server() {
    let (l, server) = (Lib::new("lists"), five());
    // (9: a song the catalog does not have; 4 twice; one with no song here does not show)
    *server.lists.borrow_mut() = vec![
        list("p1", "Rain", Some("a"), &[4, 1, 9, 4, 3]),
        list("p2", "Calm", None, &[2]),
        list("p3", "Nothing", Some("a"), &[]),
        Playlist {
            id: "p4".into(),
            name: "Gone meanwhile".into(),
            ..Playlist::default()
        },
    ];
    sync(&l, &server).unwrap();
    let want = |name: &str, songs: &[u8]| {
        let songs = songs.iter().map(|n| format!("Tone {n}")).collect();
        (name.to_string(), songs)
    };
    let cat = l.catalog(|c| c.playlists.len() == 2);
    assert_eq!(lists(&cat), [want("Calm", &[2]), want("Rain", &[4, 1, 3])]);
    // the one that says it is the same is not read again; its new name is taken, and a song it always had comes in
    let read = server.lists_read.get();
    server.lists.borrow_mut()[0].name = "Rain, long".into();
    server.lists.borrow_mut().truncate(2);
    server.songs.borrow_mut().push(song(9, "Sea", "Deep"));
    *server.state.borrow_mut() = Some("two");
    sync(&l, &server).unwrap();
    assert_eq!(
        server.lists_read.get(),
        read + 1,
        "only the one without a stamp"
    );
    let cat = l.catalog(|c| c.audio == 6 && c.playlists.iter().any(|p| &*p.name == "Rain, long"));
    assert_eq!(lists(&cat)[1], want("Rain, long", &[4, 1, 9, 3]));
    // changed, and one that left
    *server.lists.borrow_mut() = vec![list("p1", "Rain", Some("b"), &[5, 4])];
    sync(&l, &server).unwrap();
    let cat = l.catalog(|c| c.playlists.len() == 1);
    assert_eq!(lists(&cat), [want("Rain", &[5, 4])]);
    assert!(l.lib.shelf().show(S, false));
    l.catalog(|c| c.playlists.is_empty() && c.audio == 0);
}

#[test]
fn ac_sub_9_disconnecting_leaves_no_song() {
    let (l, server) = (Lib::new("songs-gone"), five());
    *server.lists.borrow_mut() = vec![list("p", "P", None, &[1])];
    sync(&l, &server).unwrap();
    l.catalog(|c| c.audio == 5);
    assert!(l.lib.shelf().show(S, false));
    l.catalog(|c| c.audio == 0);
    assert!(l.lib.shelf().close(S, &l.dir.join("cache")));
    let conn = db::open_reader(&l.dir).unwrap();
    let left = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    for table in ["assets", "asset_paths", "roots", "search_fts", "playlists"] {
        assert_eq!(left(&format!("SELECT count(*) FROM {table}")), 0, "{table}");
    }
    assert_eq!(
        left("SELECT count(*) FROM meta WHERE key LIKE 'server:%'"),
        0
    );
}

/// By hand, `--release`: 50,000 songs.
#[test]
#[ignore = "a measurement"]
fn ac_sub_2_fifty_thousand_songs() {
    let l = Lib::new("songs-many");
    let many = |n: u32| {
        let mut item = [0; 16];
        item[..4].copy_from_slice(&n.to_be_bytes());
        Song {
            item,
            id: n.to_string(),
            ..song(
                1,
                &format!("Artist {}", n / 200),
                &format!("Album {}", n / 12),
            )
        }
    };
    let shelf = l.lib.shelf();
    let root = shelf.ask(Write::OpenMusic(S, true)).unwrap().root;
    let t = Instant::now();
    for page in 0..100 {
        let songs = (page * 500..(page + 1) * 500).map(many).collect();
        shelf.ask(Write::Songs(root, S, songs, true)).unwrap();
    }
    println!("PERF 50k songs written: {} ms", t.elapsed().as_millis());
    let conn = db::open_reader(&l.dir).unwrap();
    let t = Instant::now();
    let cat = crate::catalog::load(&conn).unwrap();
    println!("PERF 50k songs loaded: {} ms", t.elapsed().as_millis());
    let t = Instant::now();
    let index = MusicIndex::of(&cat);
    println!(
        "PERF {} albums grouped: {} ms",
        index.albums.len(),
        t.elapsed().as_millis()
    );
    assert_eq!(cat.audio, 50_000);
}
