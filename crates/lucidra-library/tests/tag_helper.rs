// SPDX-License-Identifier: GPL-3.0-or-later
//! TAG-HELPER, the library's half (docs/specs/tagging.md AC-TAG-5…10): the driver against a fake
//! helper, a real catalog and the real writer. The helper process itself is tested in
//! `lucidra-app` (`tests/tag_helper.rs`).
mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Rig, jpeg, write};
use lucidra_library::gate::Gate;
use lucidra_library::pathbytes;
use lucidra_library::tagging::driver::{Engine, Event, MakeThumb, Sink, Switches, Tagger};
use lucidra_library::tagging::hold::{Holds, USER};
use lucidra_library::tagging::pending::{self, Kinds};
use lucidra_library::tagging::store::Write;
use lucidra_tag::client::Failed;
use lucidra_tag::wire::{Code, Reply, Scored};

const MODEL: &str = "pe-core-t16-384.1/cats.1";

/// What the fake helper does for the item whose thumbnail file is named `n`.
type Behaviour = dyn Fn(u32) -> Result<Reply, Failed> + Send + Sync;

struct Fake {
    calls: AtomicUsize,
    closed: AtomicUsize,
    old: Mutex<Vec<(u32, Option<u64>)>>,
    act: Box<Behaviour>,
}

impl Fake {
    fn new(act: impl Fn(u32) -> Result<Reply, Failed> + Send + Sync + 'static) -> Arc<Fake> {
        Arc::new(Fake {
            calls: AtomicUsize::new(0),
            closed: AtomicUsize::new(0),
            old: Mutex::new(Vec::new()),
            act: Box::new(act),
        })
    }

    fn ok() -> Arc<Fake> {
        Fake::new(|n| Ok(tagged(n)))
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

fn tagged(n: u32) -> Reply {
    Reply::Tagged {
        phash: u64::from(n) + 1,
        tags: vec![Scored {
            id: if n.is_multiple_of(2) { "cat" } else { "dog" }.into(),
            score: 0.5,
        }],
        faces: Vec::new(),
    }
}

impl Engine for Fake {
    fn tag(
        &self,
        thumb: &Path,
        old: Option<u64>,
        _want: u8,
        _hi: Option<(&Path, u32)>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Reply, Failed> {
        if cancelled() {
            return Err(Failed::Cancelled);
        }
        let n: u32 = thumb
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .unwrap();
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.old.lock().unwrap().push((n, old));
        (self.act)(n)
    }

    fn close(&self) {
        self.closed.fetch_add(1, Ordering::SeqCst);
    }
}

/// The writer thread's stand-in: results go to the test's catalog and are counted.
struct Direct {
    rig: Arc<Mutex<Rig>>,
    written: AtomicUsize,
    /// Called after every write with the count so far (the test's hook: a hold, a stop).
    after: Box<dyn Fn(usize) + Send + Sync>,
}

impl Sink for Direct {
    fn write(&self, w: Write) -> bool {
        let ok = self.rig.lock().unwrap().w.tag(&w).is_ok();
        let n = self.written.fetch_add(1, Ordering::SeqCst) + 1;
        (self.after)(n);
        ok
    }
}

struct World {
    rig: Arc<Mutex<Rig>>,
    data: PathBuf,
    dir: PathBuf,
    root: i64,
    sink: Arc<Direct>,
    holds: Arc<Holds>,
    switches: Arc<Switches>,
    rx: mpsc::Receiver<Event>,
    tx: mpsc::Sender<Event>,
}

impl World {
    /// `n` photos `0 … n-1` named by their number, scanned.
    fn new(name: &str, n: u32, after: impl Fn(usize) + Send + Sync + 'static) -> World {
        let mut rig = Rig::new(name);
        let (root, dir) = rig.root("lib");
        for i in 0..n {
            write(&dir.join(format!("{i}.jpg")), &jpeg(8, 6, i), 10);
        }
        rig.scan(root, &dir);
        let data = rig.data.clone();
        let rig = Arc::new(Mutex::new(rig));
        let (tx, rx) = mpsc::channel();
        World {
            data,
            dir,
            root,
            sink: Arc::new(Direct {
                rig: rig.clone(),
                written: AtomicUsize::new(0),
                after: Box::new(after),
            }),
            rig,
            holds: Arc::new(Holds::new(Arc::new(Gate::new(0)))),
            switches: Arc::new(Switches {
                categories: AtomicBool::new(true),
                faces: AtomicBool::new(false),
                photos: AtomicBool::new(true),
                videos: AtomicBool::new(true),
            }),
            rx,
            tx,
        }
    }

    fn tagger(&self, engine: Arc<Fake>, model: &'static str) -> Arc<Tagger> {
        // (the thumbnail "made" is a path named by the item's file name)
        let make: Arc<MakeThumb> =
            Arc::new(|item, _| Some(PathBuf::from(item.path.file_stem()?.to_str()?.to_string())));
        let tx = Mutex::new(self.tx.clone());
        Arc::new(Tagger::new(
            self.data.clone(),
            model,
            lucidra_tag::models::FACES_ID,
            engine,
            make,
            self.sink.clone(),
            self.holds.clone(),
            self.switches.clone(),
            move |e| {
                let _ = tx.lock().unwrap().send(e);
            },
        ))
    }

    /// Waits for the end of the run: the next event that is not progress.
    fn end(&self) -> Event {
        let until = Instant::now() + Duration::from_secs(120);
        loop {
            match self
                .rx
                .recv_timeout(until.saturating_duration_since(Instant::now()))
            {
                Ok(Event::Progress { .. } | Event::Starting) => {}
                Ok(e) => return e,
                Err(_) => panic!("the run did not end"),
            }
        }
    }

    fn q<T: rusqlite::types::FromSql>(&self, sql: &str) -> T {
        let c = lucidra_library::db::open_reader(&self.data).unwrap();
        c.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// Waits until the run's thread is gone (so a new `start` is not refused).
    fn idle(&self, t: &Tagger) {
        let until = Instant::now() + Duration::from_secs(10);
        while t.running() {
            assert!(Instant::now() < until, "the run's thread did not end");
            std::thread::yield_now();
        }
    }
}

/// AC-TAG-6b: every pending item gets its tags (source 1, score, the model id), an `ml_done` row
/// and a hash in one write each; AC-TAG-5e: the helper is closed at the end of the queue.
#[test]
fn ac_tag_6_b_every_item_gets_tags_a_done_row_and_a_hash_and_the_helper_is_closed() {
    let w = World::new("tag-6b", 20, |_| {});
    let fake = Fake::ok();
    let t = w.tagger(fake.clone(), MODEL);
    assert!(t.start());
    assert!(matches!(
        w.end(),
        Event::Finished {
            done: 20,
            total: 20,
            unreadable: 0
        }
    ));
    assert_eq!(w.q::<i64>("SELECT count(*) FROM tags WHERE source = 1"), 20);
    assert_eq!(
        w.q::<i64>(&format!(
            "SELECT count(*) FROM tags WHERE model = '{MODEL}' AND score = 0.5"
        )),
        20
    );
    assert_eq!(w.q::<i64>("SELECT count(*) FROM ml_done WHERE job = 1"), 20);
    assert_eq!(
        w.q::<i64>("SELECT count(*) FROM assets WHERE phash IS NOT NULL"),
        20
    );
    assert_eq!(fake.calls(), 20);
    assert!(
        fake.closed.load(Ordering::SeqCst) >= 1,
        "the helper is closed at the end"
    );
    // the tag is searchable at once (the search row was made again with the write)
    assert_eq!(
        w.q::<i64>("SELECT count(*) FROM search_fts WHERE search_fts MATCH 'Cat'"),
        10
    );
    // nothing is pending: a second run finds nothing to do
    w.idle(&t);
    assert!(t.start());
    assert!(matches!(
        w.end(),
        Event::Finished {
            done: 20,
            total: 20,
            ..
        }
    ));
    assert_eq!(fake.calls(), 20);
}

/// AC-TAG-6c: stopped after 40 of 100 (the real Stop), then run again, it continues with the
/// rest: at most 61 items (the one in hand may repeat).
#[test]
fn ac_tag_6_c_a_stopped_run_resumes_with_what_is_left() {
    let slot: Arc<Mutex<Option<Arc<Tagger>>>> = Arc::new(Mutex::new(None));
    let s = slot.clone();
    let w = World::new("tag-6c", 100, move |n| {
        if n == 40
            && let Some(t) = s.lock().unwrap().as_ref()
        {
            t.stop();
        }
    });
    let t = w.tagger(Fake::ok(), MODEL);
    *slot.lock().unwrap() = Some(t.clone());
    t.start();
    assert!(matches!(w.end(), Event::Stopped { .. }));
    let done = w.q::<i64>("SELECT count(*) FROM ml_done");
    assert!((40..100).contains(&done), "{done} done at the stop");
    // Index again
    *slot.lock().unwrap() = None;
    let again = Fake::ok();
    let t2 = w.tagger(again.clone(), MODEL);
    assert!(t2.start());
    assert!(matches!(w.end(), Event::Finished { total: 100, .. }));
    assert!(
        again.calls() as i64 <= 100 - done + 1,
        "{} calls",
        again.calls()
    );
    assert_eq!(w.q::<i64>("SELECT count(*) FROM ml_done"), 100);
}

/// AC-TAG-6d: an item whose bytes changed (tags by this model) sends its old hash; `Unchanged`
/// keeps the tags and moves only the content id; a model change sends no hash.
#[test]
fn ac_tag_6_d_a_changed_file_sends_its_old_hash_and_unchanged_keeps_its_tags() {
    let w = World::new("tag-6d", 3, |_| {});
    let t = w.tagger(Fake::ok(), MODEL);
    t.start();
    w.end();
    w.idle(&t);
    let tags_before: String = w
        .q("SELECT group_concat(asset_id || tag, ',') FROM (SELECT * FROM tags ORDER BY asset_id)");
    let content_before: String = w.q("SELECT content_id FROM ml_done ORDER BY asset_id LIMIT 1");
    // item 1 is edited elsewhere (new bytes), the scan sees it
    {
        let mut rig = w.rig.lock().unwrap();
        write(&w.dir.join("1.jpg"), &jpeg(8, 6, 1_000), 99);
        rig.scan(w.root, &w.dir);
    }
    assert_eq!(
        pending::counts(
            &lucidra_library::db::open_reader(&w.data).unwrap(),
            pending::Jobs {
                cats: Some(MODEL),
                faces: None
            },
            Kinds {
                photos: true,
                videos: true
            }
        )
        .unwrap(),
        (2, 3)
    );
    let same_picture = Fake::new(|n| {
        Ok(Reply::Unchanged {
            phash: u64::from(n) + 1,
        })
    });
    let t2 = w.tagger(same_picture.clone(), MODEL);
    t2.start();
    assert!(matches!(w.end(), Event::Finished { total: 3, .. }));
    assert_eq!(same_picture.calls(), 1, "only the changed item is asked");
    assert_eq!(
        same_picture.old.lock().unwrap().as_slice(),
        &[(1, Some(2))],
        "its old hash goes with the request"
    );
    let tags_after: String = w
        .q("SELECT group_concat(asset_id || tag, ',') FROM (SELECT * FROM tags ORDER BY asset_id)");
    assert_eq!(tags_before, tags_after, "Unchanged keeps the tags");
    assert_eq!(
        w.q::<i64>("SELECT count(*) FROM ml_done d JOIN assets a ON a.id = d.asset_id WHERE d.content_id = a.content_id"),
        3
    );
    let _ = content_before;
    // a cropped one: the helper says Tagged with a new hash, the tags are replaced
    {
        let mut rig = w.rig.lock().unwrap();
        write(&w.dir.join("1.jpg"), &jpeg(8, 6, 2_000), 120);
        rig.scan(w.root, &w.dir);
    }
    w.idle(&t2);
    let crop = Fake::new(|_| {
        Ok(Reply::Tagged {
            phash: 77,
            tags: vec![Scored {
                id: "bird".into(),
                score: 0.6,
            }],
            faces: Vec::new(),
        })
    });
    let t3 = w.tagger(crop, MODEL);
    t3.start();
    w.end();
    assert_eq!(
        w.q::<i64>("SELECT count(*) FROM tags WHERE tag = 'bird' AND source = 1"),
        1
    );
    // an item with tags of another model sends no hash: the pixels cannot vouch for old tags
    w.idle(&t3);
    let other_model = Fake::ok();
    let t4 = w.tagger(other_model.clone(), "pe-core-t16-384.1/cats.2");
    t4.start();
    w.end();
    assert!(
        other_model
            .old
            .lock()
            .unwrap()
            .iter()
            .all(|(_, old)| old.is_none())
    );
}

/// AC-TAG-9: a screenshot (the rule's flag) and a screen recording (by name) keep no scene
/// category from the model; a screenshot the user said is not one keeps them.
#[test]
fn ac_tag_9_a_screenshot_or_screen_recording_gets_no_scene_category() {
    let w = World::new("tag-9-screen", 4, |_| {});
    let ids: Vec<String> = {
        let rig = w.rig.lock().unwrap();
        (0..4)
            .map(|n| rig.item(w.root, &format!("{n}.jpg")).unwrap())
            .collect()
    };
    {
        let rig = w.rig.lock().unwrap();
        let (a, b, c) = (&ids[0], &ids[1], &ids[2]);
        rig.exec(&format!(
            "UPDATE assets SET is_screenshot = 1 WHERE id IN ('{a}', '{b}');
             INSERT INTO tags(asset_id, tag, source, rejected) VALUES('{b}', 'screenshot', 2, 1);
             UPDATE assets SET kind = 'video' WHERE id = '{c}'"
        ));
        let name = pathbytes::to_bytes(Path::new("Screen Recording 2.mp4"));
        let name: String = name.iter().map(|x| format!("{x:02x}")).collect();
        rig.exec(&format!(
            "UPDATE asset_paths SET rel_path = X'{name}' WHERE asset_id = '{c}'"
        ));
    }
    let fake = Fake::new(|n| {
        let mut r = tagged(n);
        if let Reply::Tagged { tags, .. } = &mut r {
            tags.push(Scored {
                id: "screenshot".into(),
                score: 0.4,
            });
        }
        Ok(r)
    });
    let t = w.tagger(fake, MODEL);
    assert!(t.start());
    w.end();
    let of = |n: usize| {
        w.q::<String>(&format!(
            "SELECT group_concat(tag) FROM (SELECT tag FROM tags WHERE source = 1 \
             AND asset_id = '{}' ORDER BY tag)",
            ids[n]
        ))
    };
    assert_eq!(of(0), "screenshot");
    assert_eq!(of(1), "dog,screenshot", "the user said it is no screenshot");
    assert_eq!(of(2), "screenshot");
    assert_eq!(of(3), "dog,screenshot");
}

/// AC-TAG-6e: a new model id makes every item pending again; each item's rows are replaced when it
/// finishes (no mixing of two models in one item).
#[test]
fn ac_tag_6_e_a_new_model_id_re_does_every_item_and_replaces_its_rows() {
    let w = World::new("tag-6e", 10, |_| {});
    let t = w.tagger(Fake::ok(), MODEL);
    t.start();
    w.end();
    w.idle(&t);
    let next: &'static str = "pe-core-t16-384.1/cats.2";
    let c = lucidra_library::db::open_reader(&w.data).unwrap();
    let all = Kinds {
        photos: true,
        videos: true,
    };
    assert_eq!(
        pending::counts(
            &c,
            pending::Jobs {
                cats: Some(MODEL),
                faces: None
            },
            all
        )
        .unwrap(),
        (10, 10)
    );
    assert_eq!(
        pending::counts(
            &c,
            pending::Jobs {
                cats: Some(next),
                faces: None
            },
            all
        )
        .unwrap(),
        (0, 10)
    );
    let fake = Fake::ok();
    let t2 = w.tagger(fake.clone(), next);
    t2.start();
    w.end();
    assert_eq!(fake.calls(), 10);
    assert_eq!(
        w.q::<i64>("SELECT count(*) FROM tags WHERE model = 'pe-core-t16-384.1/cats.1'"),
        0
    );
    assert_eq!(
        w.q::<i64>(&format!("SELECT count(*) FROM tags WHERE model = '{next}'")),
        10
    );
    assert_eq!(w.q::<i64>("SELECT count(*) FROM tags"), 10);
}

/// AC-TAG-6f: unticked folders and switched-off kinds are not pending; their tags stay.
#[test]
fn ac_tag_6_f_unticked_folders_and_kinds_are_not_pending_and_keep_their_tags() {
    let w = World::new("tag-6f", 6, |_| {});
    let t = w.tagger(Fake::ok(), MODEL);
    t.start();
    w.end();
    w.idle(&t);
    // a seventh photo arrives, in a folder then unticked
    {
        let mut rig = w.rig.lock().unwrap();
        write(&w.dir.join("6.jpg"), &jpeg(8, 6, 6), 10);
        rig.scan(w.root, &w.dir);
        rig.w.set_smart_root(w.root, false).unwrap();
    }
    let fake = Fake::ok();
    let t2 = w.tagger(fake.clone(), MODEL);
    t2.start();
    assert!(matches!(w.end(), Event::Finished { total: 0, .. }));
    assert_eq!(fake.calls(), 0, "an unticked folder is not tagged");
    assert_eq!(
        w.q::<i64>("SELECT count(*) FROM tags"),
        6,
        "what was found stays"
    );
    w.idle(&t2);
    // ticked again: only the item with no result is pending
    w.rig
        .lock()
        .unwrap()
        .w
        .set_smart_root(w.root, true)
        .unwrap();
    let c = lucidra_library::db::open_reader(&w.data).unwrap();
    assert_eq!(
        pending::counts(
            &c,
            pending::Jobs {
                cats: Some(MODEL),
                faces: None
            },
            Kinds {
                photos: true,
                videos: true
            }
        )
        .unwrap(),
        (6, 7)
    );
    // photos switched off: nothing is pending
    assert_eq!(
        pending::counts(
            &c,
            pending::Jobs {
                cats: Some(MODEL),
                faces: None
            },
            Kinds {
                photos: false,
                videos: true
            }
        )
        .unwrap(),
        (0, 0)
    );
    assert_eq!(pending::roots_off(&c).unwrap(), Vec::<i64>::new());
}

/// AC-TAG-5d: the helper dying on an item is tried again once, then the item is done with no
/// tags and counted unreadable; a damaged model ends the run asking for a new download.
#[test]
fn ac_tag_5_d_a_helper_that_dies_on_one_item_makes_it_unreadable_not_the_run_fail() {
    let w = World::new("tag-5d", 6, |_| {});
    let fake = Fake::new(|n| {
        if n == 3 {
            Err(Failed::Died)
        } else {
            Ok(tagged(n))
        }
    });
    let t = w.tagger(fake.clone(), MODEL);
    t.start();
    assert!(matches!(
        w.end(),
        Event::Finished {
            done: 6,
            unreadable: 1,
            ..
        }
    ));
    assert_eq!(fake.calls(), 7, "the dying item is asked twice");
    assert_eq!(w.q::<i64>("SELECT count(*) FROM ml_done"), 6);
    assert_eq!(w.q::<i64>("SELECT count(*) FROM tags"), 5);
    assert_eq!(
        w.q::<String>("SELECT model FROM ml_done ORDER BY at, asset_id LIMIT 1"),
        MODEL
    );
}

#[test]
fn ac_tag_5_d_three_deaths_on_different_items_stop_the_run_with_the_error_state() {
    let w = World::new("tag-5d3", 10, |_| {});
    // (every odd item kills it: the third death comes with at least two items left)
    let fake = Fake::new(|n| {
        if n % 2 == 1 {
            Err(Failed::Died)
        } else {
            Ok(tagged(n))
        }
    });
    let t = w.tagger(fake, MODEL);
    t.start();
    assert!(matches!(w.end(), Event::Failed { .. }));
    // nothing was lost: what was done is there, the rest is pending
    let done = w.q::<i64>("SELECT count(*) FROM ml_done");
    assert!((3..=8).contains(&done), "{done}");
}

/// RC break: a helper that cannot start says nothing about the photos: the run fails and nothing is
/// marked unreadable until its bytes change.
#[test]
fn rc_a_helper_that_is_unavailable_fails_the_run_and_marks_nothing() {
    let w = World::new("tag-unavail", 6, |_| {});
    let fake = Fake::new(|_| Err(Failed::Unavailable("missing".into())));
    let t = w.tagger(fake, MODEL);
    t.start();
    assert!(matches!(w.end(), Event::Failed { .. }));
    assert_eq!(w.q::<i64>("SELECT count(*) FROM ml_done"), 0);
}

#[test]
fn ac_tag_7_d_a_model_that_cannot_load_ends_the_run_with_its_words() {
    let w = World::new("tag-7d", 3, |_| {});
    let fake = Fake::new(|_| {
        Ok(Reply::Err {
            code: Code::Model,
            message: "model did not load".into(),
        })
    });
    let t = w.tagger(fake, MODEL);
    t.start();
    assert!(matches!(w.end(), Event::ModelBad(m) if m == "model did not load"));
    assert_eq!(
        w.q::<i64>("SELECT count(*) FROM ml_done"),
        0,
        "nothing is marked done"
    );
}

/// AC-TAG-10: a hold after 100 of 2,000 lets at most the item in hand finish; releasing it
/// finishes all 2,000; dropping the tagger while held does not hang.
#[test]
fn ac_tag_10_a_hold_stops_the_run_between_items_and_a_release_finishes_it() {
    let holds: Arc<Mutex<Option<Arc<Holds>>>> = Arc::new(Mutex::new(None));
    let h = holds.clone();
    let w = World::new("tag-10", 2000, move |n| {
        if n == 100
            && let Some(holds) = h.lock().unwrap().as_ref()
        {
            holds.set(USER, true);
        }
    });
    *holds.lock().unwrap() = Some(w.holds.clone());
    let fake = Fake::ok();
    let t = w.tagger(fake.clone(), MODEL);
    t.start();
    // (a slow machine gets as long as it needs to reach the hold)
    let until = Instant::now() + Duration::from_secs(60);
    while w.sink.written.load(Ordering::SeqCst) < 100 {
        assert!(Instant::now() < until, "the run never reached the hold");
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(300));
    let at_hold = w.sink.written.load(Ordering::SeqCst);
    assert!(
        (100..=101).contains(&at_hold),
        "{at_hold} results at the hold"
    );
    assert!(t.running());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        w.sink.written.load(Ordering::SeqCst),
        at_hold,
        "nothing moves while held"
    );
    w.holds.set(USER, false);
    assert!(matches!(
        w.end(),
        Event::Finished {
            done: 2000,
            total: 2000,
            ..
        }
    ));
    assert_eq!(w.q::<i64>("SELECT count(*) FROM ml_done"), 2000);
}

#[test]
fn ac_tag_10_dropping_a_held_tagger_does_not_hang() {
    let w = World::new("tag-10b", 50, |_| {});
    w.holds.set(USER, true);
    let t = w.tagger(Fake::ok(), MODEL);
    t.start();
    std::thread::sleep(Duration::from_millis(100));
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        drop(t);
        let _ = done.send(());
    });
    finished
        .recv_timeout(Duration::from_secs(5))
        .expect("drop while held returned");
    assert!(matches!(w.end(), Event::Stopped { .. }));
    assert_eq!(w.q::<i64>("SELECT count(*) FROM ml_done"), 0);
}

/// A tag the user rejected elsewhere is never put back by a run; the rest are replaced.
#[test]
fn a_rejected_tag_stays_rejected_when_the_model_runs_again() {
    let w = World::new("tag-rej", 2, |_| {});
    let t = w.tagger(Fake::ok(), MODEL);
    t.start();
    w.end();
    w.idle(&t);
    w.rig
        .lock()
        .unwrap()
        .exec("UPDATE tags SET rejected = 1 WHERE tag = 'cat'");
    w.rig.lock().unwrap().exec("DELETE FROM ml_done");
    let t2 = w.tagger(Fake::ok(), MODEL);
    t2.start();
    w.end();
    assert_eq!(
        w.q::<i64>("SELECT count(*) FROM tags WHERE tag = 'cat' AND rejected = 1"),
        1
    );
    assert_eq!(w.q::<i64>("SELECT count(*) FROM tags WHERE tag = 'cat'"), 1);
}

/// "Fix once, guard forever" `ac_tag_guard_one_writer`: results are written in one file.
#[test]
fn ac_tag_guard_one_writer_only_store_rs_writes_model_results() {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs")
                && !p
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .ends_with("_tests.rs")
            {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let flat = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        for stmt in [
            "insert into tags",
            "delete from tags",
            "into ml_done",
            "update ml_done",
            "delete from ml_done",
        ] {
            if flat.contains(stmt) {
                // (the faces' `ml_done` rows, job 2, are written beside the faces by people/store.rs)
                let faces_job =
                    stmt.contains("ml_done") && f.ends_with(Path::new("people").join("store.rs"));
                assert!(
                    f.ends_with(Path::new("tagging").join("store.rs")) || faces_job,
                    "{} writes `{stmt}`: only tagging/store.rs (and people/store.rs for job 2) may",
                    f.display()
                );
            }
        }
    }
    // the CHECK makes a model tag without a model fail
    let w = World::new("tag-guard", 1, |_| {});
    let rig = w.rig.lock().unwrap();
    let id: String = rig.sql("SELECT id FROM assets LIMIT 1");
    assert!(
        rig.w
            .conn()
            .execute(
                "INSERT INTO tags(asset_id, tag, source) VALUES(?1, 'cat', 1)",
                [&id]
            )
            .is_err()
    );
}
