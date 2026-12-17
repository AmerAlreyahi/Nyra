// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::sync::Mutex as StdMutex;

/// An engine that records what it was asked.
#[derive(Default)]
pub struct Fake {
    pub calls: StdMutex<Vec<String>>,
}

impl Fake {
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.calls.lock().unwrap())
    }
    fn log(&self, s: String) {
        self.calls.lock().unwrap().push(s);
    }
}

impl PlaybackEngine for Fake {
    fn load(&self, path: &Path, start: f64, paused: bool) {
        self.log(format!("load {} {start} {paused}", name(path)));
    }
    fn set_next(&self, path: Option<&Path>) {
        self.log(format!("next {}", path.map_or("-".into(), name)));
    }
    fn set_paused(&self, paused: bool) {
        self.log(format!("paused {paused}"));
    }
    fn seek(&self, secs: f64) {
        self.log(format!("seek {secs}"));
    }
    fn set_volume(&self, percent: u8) {
        self.log(format!("volume {percent}"));
    }
    fn set_muted(&self, muted: bool) {
        self.log(format!("muted {muted}"));
    }
    fn apply(&self, o: &AudioOptions) {
        self.log(format!("apply {} {:?}", o.gapless, o.replaygain));
    }
    fn want_position(&self, wanted: bool) {
        self.log(format!("want {wanted}"));
    }
    fn stop(&self) {
        self.log("stop".into());
    }
}

fn name(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().into_owned()
}

fn player(n: usize) -> (Player, Arc<Fake>, settings::Player) {
    let fake = Arc::new(Fake::default());
    let mut pl = Player::with_engine(fake.clone());
    pl.queue
        .add((0..n).map(|i| Track::new(PathBuf::from(format!("/m/{i}.flac")))));
    (pl, fake, settings::Player::default())
}

fn go(pl: &mut Player, p: &mut settings::Player, m: Msg) -> Effects {
    pl.update(m, p).1
}

#[test]
fn ac_audio_3_play_loads_the_track_and_links_the_next_for_gapless() {
    let (mut pl, fake, mut p) = player(3);
    go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
    assert_eq!(fake.take(), ["load 1.flac 0 false", "next 2.flac"]);
    go(
        &mut pl,
        &mut p,
        Msg::Engine(Event::Started {
            path: "/m/1.flac".into(),
            duration: Some(100.0),
        }),
    );
    assert!(pl.playing());
    // space pauses, the place is saved
    let fx = go(&mut pl, &mut p, Msg::Key(Key::PlayPause));
    assert!(fx.save);
    assert_eq!(fake.take(), ["paused true"]);
    assert_eq!(p.queue_index, Some(1));
    // gapless: mpv moved on by itself
    go(
        &mut pl,
        &mut p,
        Msg::Engine(Event::Advanced {
            path: "/m/2.flac".into(),
            duration: Some(50.0),
        }),
    );
    assert_eq!(pl.queue.current(), Some(2));
    assert_eq!(fake.take(), ["next -"], "the last one: nothing to preload");
    go(&mut pl, &mut p, Msg::Engine(Event::Ended));
    assert!(pl.ended && !pl.playing());
    assert_eq!(pl.position, 50.0, "the progress stays full");
}

/// Owner 2026-12-12 (Music page = Recently played): a song that starts playing goes on top
/// of the list (saved), gapless moves add the next one, a song loaded paused counts once it
/// plays, a resume of the song on top changes nothing, and tags read later fill its words.
#[test]
fn owner_2026_12_12_songs_that_play_go_on_top_of_recently_played() {
    let (mut pl, _fake, mut p) = player(3);
    let started = |i: usize| {
        Msg::Engine(Event::Started {
            path: format!("/m/{i}.flac").into(),
            duration: Some(100.0),
        })
    };
    go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
    let fx = go(&mut pl, &mut p, started(1));
    assert!(fx.save, "saved with the settings");
    assert_eq!(p.recent.len(), 1);
    assert_eq!(
        (p.recent[0].path.as_str(), p.recent[0].title.as_str()),
        ("/m/1.flac", "1")
    );
    assert!(p.recent[0].at > 1_700_000_000, "when: now");
    go(
        &mut pl,
        &mut p,
        Msg::Engine(Event::Advanced {
            path: "/m/2.flac".into(),
            duration: Some(50.0),
        }),
    );
    let paths: Vec<&str> = p.recent.iter().map(|r| r.path.as_str()).collect();
    assert_eq!(paths, ["/m/2.flac", "/m/1.flac"], "newest first");
    // pause and resume the song on top: no change, no save for it
    go(&mut pl, &mut p, Msg::Engine(Event::Paused(true)));
    let before = p.recent.clone();
    go(&mut pl, &mut p, Msg::Engine(Event::Paused(false)));
    assert_eq!(p.recent, before);
    // the tags arrive: the title and artist follow
    let tags = Tags {
        title: Some("Harbour".into()),
        artist: Some("Coastlines".into()),
        ..Tags::default()
    };
    go(
        &mut pl,
        &mut p,
        Msg::Tagged(vec![(2, "/m/2.flac".into(), tags)]),
    );
    assert_eq!(
        (p.recent[0].title.as_str(), p.recent[0].artist.as_deref()),
        ("Harbour", Some("Coastlines"))
    );
    // a restored queue loads paused: not played until it plays
    let (mut back, _fake, _) = player(3);
    let mut q = settings::Player::default();
    back.paused = true;
    back.queue.play(0);
    go(&mut back, &mut q, started(0));
    assert!(q.recent.is_empty(), "loaded paused: not played");
    back.loaded = true;
    go(&mut back, &mut q, Msg::Engine(Event::Paused(false)));
    assert_eq!(q.recent.len(), 1, "played once it plays");
}

#[test]
fn ac_audio_3_previous_restarts_after_three_seconds_and_seek_keys_use_the_skip() {
    let (mut pl, fake, mut p) = player(3);
    go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
    go(
        &mut pl,
        &mut p,
        Msg::Engine(Event::Started {
            path: "/m/1.flac".into(),
            duration: Some(100.0),
        }),
    );
    fake.take();
    go(&mut pl, &mut p, Msg::Engine(Event::Position(30.0)));
    go(&mut pl, &mut p, Msg::Key(Key::SeekForward));
    p.skip_seconds = 10;
    go(&mut pl, &mut p, Msg::Key(Key::SeekBack));
    go(&mut pl, &mut p, Msg::Key(Key::Previous));
    assert_eq!(fake.take(), ["seek 35", "seek 25", "seek 0"]);
    go(&mut pl, &mut p, Msg::Key(Key::Previous));
    assert_eq!(pl.queue.current(), Some(0));
    assert!(!pl.has_previous(), "previous dims at the start");
}

#[test]
fn ac_audio_2_removing_the_playing_row_plays_the_next_and_keys_reorder() {
    let (mut pl, fake, mut p) = player(4);
    go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
    fake.take();
    go(&mut pl, &mut p, Msg::Key(Key::Down));
    assert_eq!(pl.focus, Some(2));
    go(&mut pl, &mut p, Msg::Key(Key::MoveUp));
    assert_eq!(pl.focus, Some(1));
    assert_eq!(name(&pl.queue.get(1).unwrap().path), "2.flac");
    assert_eq!(pl.queue.current(), Some(2), "the playing row moved down");
    go(&mut pl, &mut p, Msg::Key(Key::Down));
    // the playing row: the next one plays
    go(&mut pl, &mut p, Msg::Key(Key::Remove));
    assert_eq!(
        fake.take(),
        ["next 3.flac", "load 3.flac 0 false", "next -"]
    );
    assert_eq!(name(&pl.current().unwrap().path), "3.flac");
    go(&mut pl, &mut p, Msg::Clear);
    assert!(pl.queue.is_empty() && p.queue.is_empty());
}

/// AC-ML-5 LIST: moving a row (Alt+Up) makes the rows glide from where they were; removing
/// one makes the rest slide up and the removed row leave as a copy; the clock stops after;
/// reduced motion moves nothing.
#[test]
fn ac_ml_5_queue_reorder_and_remove_glide_and_the_clock_stops() {
    use lucidra_kit::motion::Moving;
    use lucidra_kit::now_playing::Change;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let (mut pl, _fake, mut p) = player(4);
    go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
    go(&mut pl, &mut p, Msg::Key(Key::Down));
    assert_eq!(pl.focus, Some(2));
    let now = std::time::Instant::now();
    assert!(!pl.list.moving(now) && pl.list.steps().is_empty());
    go(&mut pl, &mut p, Msg::Key(Key::MoveUp));
    let now = std::time::Instant::now();
    assert!(pl.list.moving(now), "the rows glide");
    let [mv] = pl.list.steps() else {
        panic!("{:?}", pl.list)
    };
    let Change::Moved { from, to } = mv.change else {
        panic!("{:?}", mv.change)
    };
    assert_eq!((from, to), (2, 1));
    let mid = mv.k(now + std::time::Duration::from_millis(60));
    assert!(mid > 0.0 && mid < 1.0, "{mid}");
    // the row now at `to` was drawn one place lower, the one it passed one place higher
    assert_eq!(mv.change.steps(1), 1.0);
    assert_eq!(mv.change.steps(2), -1.0);
    assert_eq!(mv.change.steps(3), 0.0);
    go(&mut pl, &mut p, Msg::Key(Key::Remove));
    // (the removal runs on top of the move still settling)
    let [_, rm] = pl.list.steps() else {
        panic!("{:?}", pl.list)
    };
    assert!(matches!(rm.change, Change::Removed { at: 1 }));
    let (at, gone) = rm.leaving.as_ref().expect("the removed row is kept");
    assert_eq!((*at, gone.title.as_str()), (1, "2"), "{:?}", gone.title);
    let later = now + std::time::Duration::from_secs(3);
    pl.list.prune(later);
    assert!(
        !pl.list.moving(later) && pl.list.steps().is_empty(),
        "clock off"
    );
    lucidra_kit::motion::set_reduced(true);
    go(&mut pl, &mut p, Msg::Key(Key::MoveDown));
    lucidra_kit::motion::set_reduced(false);
    assert!(!pl.list.moving(std::time::Instant::now()), "instant");
}

/// AC-ML-5 LIST (breaker B4): a held Delete keeps every leaving copy fading and starts each
/// new glide from where the rows are drawn (no copy cut short, no jump of a row); the list is
/// bounded.
#[test]
fn ac_ml_5_rapid_removals_keep_every_leaving_copy_and_stay_bounded() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let (mut pl, _fake, mut p) = player(30);
    pl.focus = Some(3);
    for _ in 0..6 {
        go(&mut pl, &mut p, Msg::Key(Key::Remove));
    }
    let now = std::time::Instant::now();
    let copies = pl
        .list
        .steps()
        .iter()
        .filter(|s| s.leaving.is_some())
        .count();
    assert_eq!(copies, 6, "no leaving copy was dropped for the next one");
    for _ in 0..20 {
        go(&mut pl, &mut p, Msg::Key(Key::Remove));
    }
    assert!(pl.list.steps().len() <= LIST_STEPS, "bounded");
    let later = now + std::time::Duration::from_secs(3);
    pl.list.prune(later);
    assert!(pl.list.steps().is_empty());
}

/// AC-ML-5 LIST (review): a queue that is replaced (cleared, or a new list picked) leaves no
/// glide behind for rows that are not the old ones.
#[test]
fn ac_ml_5_a_replaced_queue_resets_the_list_motion() {
    use lucidra_kit::motion::Moving;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let (mut pl, _fake, mut p) = player(5);
    pl.focus = Some(2);
    go(&mut pl, &mut p, Msg::Key(Key::Remove));
    assert!(pl.list.moving(std::time::Instant::now()));
    go(&mut pl, &mut p, Msg::Clear);
    assert!(pl.list.steps().is_empty(), "cleared");
    let (mut pl, _fake, mut p) = player(5);
    pl.focus = Some(2);
    go(&mut pl, &mut p, Msg::Key(Key::Remove));
    go(&mut pl, &mut p, Msg::PlayList(vec!["/m/new.mp3".into()]));
    assert!(pl.list.steps().is_empty(), "a new list");
}

#[test]
fn ac_audio_11_a_failed_track_is_marked_and_skipped_all_failed_shows_the_card() {
    let (mut pl, fake, mut p) = player(2);
    go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
    fake.take();
    go(
        &mut pl,
        &mut p,
        Msg::Engine(Event::Failed {
            path: "/m/0.flac".into(),
            message: "unrecognized file format".into(),
        }),
    );
    assert!(pl.queue.get(0).unwrap().failed);
    assert_eq!(fake.take()[0], "load 1.flac 0 false");
    let fx = go(
        &mut pl,
        &mut p,
        Msg::Engine(Event::Failed {
            path: "/m/1.flac".into(),
            message: "unrecognized file format".into(),
        }),
    );
    assert!(fx.go_music);
    assert_eq!(
        pl.failure,
        Some(Failure::Unplayable("unrecognized file format".into()))
    );
}

/// Review B2: a broken preloaded next — the engine says Advanced then Failed; the app moves
/// to that row, marks it and plays the one after (no stall).
#[test]
fn ac_audio_11_a_broken_next_that_took_over_is_skipped() {
    let (mut pl, fake, mut p) = player(3);
    go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
    fake.take();
    go(
        &mut pl,
        &mut p,
        Msg::Engine(Event::Advanced {
            path: "/m/1.flac".into(),
            duration: None,
        }),
    );
    assert_eq!(pl.queue.current(), Some(1));
    fake.take();
    go(
        &mut pl,
        &mut p,
        Msg::Engine(Event::Failed {
            path: "/m/1.flac".into(),
            message: "unrecognized file format".into(),
        }),
    );
    assert!(pl.queue.get(1).unwrap().failed);
    assert_eq!(fake.take(), ["load 2.flac 0 false", "next -"]);
    assert_eq!(pl.failure, None);
}

/// Review B2: with repeat all, a row that failed before is skipped by the gapless preload
/// (it does not end playback there).
#[test]
fn ac_audio_11_repeat_all_preloads_past_a_failed_row() {
    let (mut pl, fake, mut p) = player(3);
    pl.queue.get_mut(1).unwrap().failed = true;
    go(&mut pl, &mut p, Msg::Key(Key::Repeat)); // off → all
    go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
    assert_eq!(fake.take(), ["load 0.flac 0 false", "next 2.flac"]);
    go(
        &mut pl,
        &mut p,
        Msg::Engine(Event::Advanced {
            path: "/m/2.flac".into(),
            duration: Some(1.0),
        }),
    );
    assert_eq!(
        fake.take(),
        ["next 0.flac"],
        "wraps past the failed row to the start"
    );
}

/// Review should-fix 5 and the tail check: Next on the last track keeps it current; mpv's
/// own end is not followed by a stop (it would cut the buffered tail).
#[test]
fn ac_audio_3_next_at_the_end_keeps_the_last_track_and_ended_does_not_stop() {
    let (mut pl, fake, mut p) = player(2);
    go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
    fake.take();
    go(&mut pl, &mut p, Msg::Engine(Event::Ended));
    assert!(fake.take().is_empty(), "no stop after mpv's own end");
    assert_eq!(pl.queue.current(), Some(1));
    go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
    fake.take();
    go(&mut pl, &mut p, Msg::Key(Key::Next));
    assert_eq!(pl.queue.current(), Some(1), "the last track stays current");
    assert!(pl.ended);
    assert_eq!(fake.take(), ["stop"]);
}

/// Review should-fix 3: an idle timeout that races a resume keeps the engine.
#[test]
fn ac_audio_9_an_idle_timeout_while_playing_is_ignored() {
    let (mut pl, _fake, mut p) = player(1);
    go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
    go(
        &mut pl,
        &mut p,
        Msg::Engine(Event::Started {
            path: "/m/0.flac".into(),
            duration: Some(10.0),
        }),
    );
    go(&mut pl, &mut p, Msg::Engine(Event::IdleTimeout));
    assert!(pl.has_engine());
    go(&mut pl, &mut p, Msg::Engine(Event::Position(-0.3)));
    assert_eq!(pl.position, 0.0, "never negative");
}

/// Review should-fix 7: a drop burst is one ordered batch (one wait, not a task per file).
#[test]
fn ac_audio_1_a_drop_burst_is_one_batch_in_name_order() {
    let (mut pl, _fake, mut p) = player(0);
    let _ = pl.update(Msg::Dropped("/d/10 b.flac".into()), &mut p);
    let _ = pl.update(Msg::Dropped("/d/notes.txt".into()), &mut p);
    let _ = pl.update(Msg::Dropped("/d/2 a.flac".into()), &mut p);
    assert_eq!(pl.dropping.len(), 3);
    let batch: Vec<String> = pl
        .take_drops()
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    assert_eq!(batch, ["/d/2 a.flac", "/d/10 b.flac", "/d/notes.txt"]);
    assert!(pl.dropping.is_empty());
}

/// Review should-fix 8: FIFOs (and other non-regular files) named like audio are never
/// queued or read.
#[cfg(unix)]
#[test]
fn ac_audio_1_fifos_are_not_queued_or_read() {
    let dir = std::env::temp_dir().join(format!("lucidra-fifo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fifo = dir.join("01 pipe.mp3");
    let made = std::process::Command::new("mkfifo").arg(&fifo).status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("SKIP: no mkfifo here");
        return;
    }
    std::fs::write(dir.join("02 good.flac"), b"x").unwrap();
    let found = find_audio(std::slice::from_ref(&dir));
    assert_eq!(found, [dir.join("02 good.flac")]);
    assert!(find_audio(std::slice::from_ref(&fifo)).is_empty());
    // the tag reader returns at once instead of blocking on the pipe
    let t = std::time::Instant::now();
    assert_eq!(tags::read(&fifo, None), Tags::default());
    assert!(t.elapsed() < Duration::from_secs(1));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review should-fix 6: the remembered index names the current track even when an earlier
/// path is not text, and a long queue keeps the rows around the current one.
#[cfg(unix)]
#[test]
fn ac_audio_8_the_remembered_index_survives_odd_paths_and_long_queues() {
    use std::os::unix::ffi::OsStrExt;
    let (mut pl, _fake, mut p) = player(0);
    pl.queue.add([
        Track::new(PathBuf::from(std::ffi::OsStr::from_bytes(
            b"/m/bad \xff.flac",
        ))),
        Track::new("/m/b.flac".into()),
        Track::new("/m/c.flac".into()),
    ]);
    pl.queue.play(2);
    pl.remember(&mut p);
    assert_eq!(p.queue, ["/m/b.flac", "/m/c.flac"]);
    assert_eq!(p.queue_index, Some(1), "still c.flac");
    // 2,500 rows, the current one at 2,400: it is in the saved window
    let (mut pl, _fake, mut p) = player(2500);
    pl.queue.play(2400);
    pl.remember(&mut p);
    assert_eq!(p.queue.len(), settings::Player::MAX_QUEUE);
    let i = p.queue_index.expect("the current row is saved");
    assert_eq!(p.queue[i], "/m/2400.flac");
    // and it restores there; an entry that was not text is skipped, the index follows
    p.queue[0] = String::new();
    let (back, _) = Player::restore(&p);
    assert_eq!(back.current().unwrap().path, PathBuf::from("/m/2400.flac"));
}

/// AC-ML-4 (THUMB_IN): a cover that has just arrived fades in over `THUMB_IN` (the clock is
/// wanted while it does and not after); one that was there all along is whole.
#[test]
fn ac_ml_4_a_cover_that_arrives_fades_in() {
    use std::time::{Duration, Instant};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let (mut pl, _fake, mut p) = player(1);
    let handle = lucidra_kit::upload::handle(1, 1, vec![0, 0, 0, 255]);
    let row = RowArt {
        row: handle.clone(),
        tint: Color::BLACK,
    };
    let _ = pl.update(Msg::Cover("k".into(), Some((row, handle))), &mut p);
    let t = Instant::now();
    assert_eq!(pl.art_alpha("other", t), 1.0);
    assert!(pl.art_moving(t) && pl.art_alpha("k", t) < 0.5);
    let mid = pl.art_alpha("k", t + Duration::from_millis(80));
    assert!(mid > 0.0 && mid < 1.0, "{mid}");
    let later = t + Duration::from_secs(2);
    assert!(!pl.art_moving(later) && pl.art_alpha("k", later) == 1.0);
    // review (low): finished fades are forgotten, not scanned for ever
    pl.prune_art(t);
    assert_eq!(pl.art_at.len(), 1, "still fading: kept");
    pl.prune_art(later);
    assert!(pl.art_at.is_empty());
    assert_eq!(pl.art_alpha("k", later), 1.0);
}

/// Review should-fix 9: a cover that did not decode is not asked for again.
#[test]
fn ac_audio_5_an_undecodable_cover_is_asked_once() {
    let (mut pl, _fake, mut p) = player(1);
    pl.queue.get_mut(0).unwrap().tagged(Tags {
        art: Some(Art::Folder("/m/cover.jpg".into())),
        ..Tags::default()
    });
    let _ = pl.update(Msg::Cover("/m/cover.jpg".into(), None), &mut p);
    let _ = pl.ask_art();
    assert!(
        pl.art_asked.is_empty(),
        "not asked again: {:?}",
        pl.art_asked
    );
}

/// AC-UXF-6: a song picked from a list replaces the queue with that list, from that song;
/// picking again does not append a second copy.
#[test]
fn ac_uxf_6_a_picked_list_replaces_the_queue() {
    let (mut pl, _fake, mut p) = player(0);
    let list =
        |from: usize| -> Vec<PathBuf> { (from..5).map(|i| format!("/m/{i}.mp3").into()).collect() };
    let _ = pl.update(Msg::Found(vec!["/m/old.mp3".into()], false), &mut p);
    let _ = pl.update(Msg::PlayList(list(2)), &mut p);
    assert_eq!(pl.queue.len(), 3, "old.mp3 is gone, the list is the queue");
    assert_eq!(pl.queue.get(0).unwrap().path, PathBuf::from("/m/2.mp3"));
    assert_eq!(pl.queue.current(), Some(0), "it plays from the picked song");
    let _ = pl.update(Msg::PlayList(list(2)), &mut p);
    assert_eq!(pl.queue.len(), 3, "the same pick twice is not six songs");
    let _ = pl.update(Msg::PlayList(list(4)), &mut p);
    assert_eq!(pl.queue.len(), 1);
    // an empty pick leaves the queue alone
    let _ = pl.update(Msg::PlayList(Vec::new()), &mut p);
    assert_eq!(pl.queue.len(), 1);
}

/// AC-UXF-6 (break B10): a picked list that replaces a longer queue leaves no focus past its
/// end.
#[test]
fn ac_uxf_6_a_picked_list_clears_the_queue_focus() {
    let (mut pl, _fake, mut p) = player(0);
    let many: Vec<PathBuf> = (0..50).map(|i| format!("/m/{i}.mp3").into()).collect();
    let _ = pl.update(Msg::Found(many, false), &mut p);
    pl.focus = Some(40);
    let _ = pl.update(Msg::PlayList(vec!["/m/a.mp3".into()]), &mut p);
    assert!(
        pl.focus.is_none_or(|f| f < pl.queue.len()),
        "{:?}",
        pl.focus
    );
}

/// Review perf 12/13: 10,000 queued files cost the UI thread little — the tag batches are
/// matched by row, saves do not rebuild an unchanged queue. (Prints the numbers; the bound
/// is loose enough for a debug build on a busy runner.)
#[test]
fn ac_audio_9_ten_thousand_files_cost_the_ui_thread_little() {
    let n: usize = 10_000;
    let (mut pl, _fake, mut p) = player(0);
    let paths: Vec<PathBuf> = (0..n)
        .map(|i| format!("/big/d/track {i}.mp3").into())
        .collect();
    let t = std::time::Instant::now();
    let _ = pl.update(Msg::Found(paths.clone(), true), &mut p);
    let found = t.elapsed();
    let mut worst = Duration::ZERO;
    let t = std::time::Instant::now();
    for (k, chunk) in paths.chunks(32).enumerate() {
        let batch = (chunk.iter().enumerate())
            .map(|(j, path)| {
                let tags = Tags {
                    title: Some("T".into()),
                    artist: Some("A".into()),
                    album: Some("Alb".into()),
                    seconds: Some(1.0),
                    ..Tags::default()
                };
                (k * 32 + j, path.clone(), tags)
            })
            .collect();
        let b = std::time::Instant::now();
        let _ = pl.update(Msg::Tagged(batch), &mut p);
        worst = worst.max(b.elapsed());
    }
    let tagged = t.elapsed();
    let t = std::time::Instant::now();
    for _ in 0..100 {
        pl.remember(&mut p);
    }
    let saves = t.elapsed();
    eprintln!(
        "10k files: Found {found:?}; {} tag batches {tagged:?} (worst {worst:?}); 100 saves {saves:?}",
        n.div_ceil(32)
    );
    assert!(pl.queue.items().iter().all(|t| t.tags.is_some()));
    assert!(tagged < Duration::from_secs(2), "{tagged:?}");
    assert!(saves < Duration::from_millis(500), "{saves:?}");
}

/// AC-AUDIO-6: waveforms are computed for the current and the next track only; a track
/// change cancels the job that is no longer needed; a computed one is kept (small LRU) and
/// one that cannot be decoded is not asked again.
#[test]
fn ac_audio_6_waveforms_for_current_and_next_only_cancelled_on_change() {
    let (mut pl, _fake, mut p) = player(4);
    go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
    let _ = pl.ask_waves();
    let jobs: Vec<String> = pl.wave_jobs.iter().map(|(p, _)| name(p)).collect();
    assert_eq!(jobs, ["0.flac", "1.flac"]);
    let first = pl.wave_jobs[0].1.clone();
    go(&mut pl, &mut p, Msg::Press(Press::Row(2)));
    let _ = pl.ask_waves();
    assert!(
        first.load(std::sync::atomic::Ordering::Relaxed),
        "0.flac cancelled"
    );
    let jobs: Vec<String> = pl.wave_jobs.iter().map(|(p, _)| name(p)).collect();
    assert_eq!(jobs, ["2.flac", "3.flac"]);
    go(
        &mut pl,
        &mut p,
        Msg::Wave("/m/2.flac".into(), Some(vec![7; 84])),
    );
    go(&mut pl, &mut p, Msg::Wave("/m/3.flac".into(), None));
    assert_eq!(pl.wave(Path::new("/m/2.flac")).map(<[u8]>::len), Some(84));
    let _ = pl.ask_waves();
    assert!(
        pl.wave_jobs.is_empty(),
        "nothing asked again: {:?}",
        pl.wave_jobs.len()
    );
}

#[test]
fn ac_audio_9_an_idle_engine_is_dropped_and_the_next_play_makes_one() {
    let (mut pl, _fake, mut p) = player(1);
    go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
    go(&mut pl, &mut p, Msg::Engine(Event::IdleTimeout));
    assert!(!pl.has_engine());
    assert!(pl.subscription().is_none(), "no engine: no subscription");
    // the next play asks for an engine (the task makes it) and remembers what to play
    let _ = pl.update(Msg::Key(Key::PlayPause), &mut p);
    assert!(pl.starting);
    assert!(pl.pending.is_some());
}

#[test]
fn ac_audio_8_the_place_is_remembered_and_restored_paused_without_an_engine() {
    let (mut pl, _fake, mut p) = player(3);
    go(&mut pl, &mut p, Msg::Press(Press::Row(2)));
    go(&mut pl, &mut p, Msg::Engine(Event::Position(42.5)));
    go(&mut pl, &mut p, Msg::Key(Key::Repeat));
    assert_eq!(p.queue.len(), 3);
    assert_eq!(p.queue_index, Some(2));
    assert_eq!(p.queue_position, 42.5);
    assert_eq!(p.repeat, settings::Repeat::All);
    let (back, _) = Player::restore(&p);
    assert_eq!(back.queue.current(), Some(2));
    assert_eq!(back.position, 42.5);
    assert!(back.paused && !back.has_engine() && !back.starting);
    assert_eq!(back.queue.repeat(), settings::Repeat::All);
}

#[test]
fn ac_audio_1_folders_are_walked_in_name_order_and_only_audio_is_kept() {
    let dir = std::env::temp_dir().join(format!("lucidra-walk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("CD 2")).unwrap();
    std::fs::create_dir_all(dir.join("CD 10")).unwrap();
    for f in [
        "10 b.flac",
        "2 a.mp3",
        "cover.jpg",
        "notes.txt",
        "CD 2/1.ogg",
        "CD 10/1.m4a",
    ] {
        std::fs::write(dir.join(f), b"x").unwrap();
    }
    let found: Vec<String> = find_audio(std::slice::from_ref(&dir))
        .iter()
        .map(|p| {
            p.strip_prefix(&dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    assert_eq!(found, ["2 a.mp3", "10 b.flac", "CD 2/1.ogg", "CD 10/1.m4a"]);
    assert!(find_audio(&[dir.join("notes.txt")]).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_audio_8_settings_reach_the_engine() {
    let (mut pl, fake, mut p) = player(1);
    go(&mut pl, &mut p, Msg::Gapless(false));
    go(
        &mut pl,
        &mut p,
        Msg::ReplayGain(settings::ReplayGain::Track),
    );
    go(&mut pl, &mut p, Msg::Volume(140));
    go(&mut pl, &mut p, Msg::Key(Key::Down));
    go(&mut pl, &mut p, Msg::Key(Key::Mute));
    assert_eq!(
        fake.take(),
        [
            "apply false Album",
            "apply false Track",
            "volume 100",
            "volume 95",
            "muted true"
        ]
    );
    assert_eq!(p.volume, 95);
}

/// A player of `n` songs with shuffle on (seeded), the song `at` playing; its fake engine's calls
/// forgotten.
fn shuffled(n: usize, seed: u64, at: usize) -> (Player, Arc<Fake>, settings::Player) {
    let (mut pl, fake, mut p) = player(n);
    pl.queue.seed(seed);
    go(&mut pl, &mut p, Msg::Press(Press::Row(at)));
    go(&mut pl, &mut p, Msg::Key(Key::Shuffle));
    assert!(pl.queue.shuffle());
    fake.take();
    (pl, fake, p)
}

fn song(pl: &Player, row: usize) -> String {
    name(
        &pl.queue
            .get(pl.queue.item_at_row(row).unwrap())
            .unwrap()
            .path,
    )
}

/// AC-SHUF-1: with shuffle on the second row is exactly what Next plays, at every step of the
/// queue, for 20 seeds; the playing song leads the rows.
#[test]
fn ac_shuf_1_the_second_row_is_what_next_plays() {
    for seed in 1..=20 {
        let (mut pl, _, mut p) = shuffled(9, seed, (seed % 9) as usize);
        for _ in 0..8 {
            let (playing, second) = (song(&pl, 0), song(&pl, 1));
            assert_eq!(name(&pl.current().unwrap().path), playing, "seed {seed}");
            go(&mut pl, &mut p, Msg::Key(Key::Next));
            assert_eq!(name(&pl.current().unwrap().path), second, "seed {seed}");
        }
    }
}

/// AC-SHUF-2: every row action acts on the song its row shows (20 seeds): play, remove, play next,
/// move, and Enter on the focused row.
#[test]
fn ac_shuf_2_row_actions_map_to_the_right_song() {
    for seed in 1..=20 {
        // play (a click on a row)
        let (mut pl, fake, mut p) = shuffled(9, seed, 0);
        let pick = song(&pl, 4);
        go(&mut pl, &mut p, Msg::Press(Press::Row(4)));
        assert_eq!(name(&pl.current().unwrap().path), pick, "seed {seed}");
        assert!(
            fake.take()
                .iter()
                .any(|c| *c == format!("load {pick} 0 false"))
        );
        assert_eq!(
            (song(&pl, 0), pl.focus),
            (pick, Some(0)),
            "it leads the rows"
        );

        // remove (Del on the focused row): that song is gone, the rest keep their order
        let (mut pl, _, mut p) = shuffled(9, seed, 0);
        let rows: Vec<String> = (0..9).map(|r| song(&pl, r)).collect();
        pl.focus = Some(5);
        go(&mut pl, &mut p, Msg::Key(Key::Remove));
        let mut want = rows.clone();
        let gone = want.remove(5);
        let have: Vec<String> = (0..pl.queue.rows()).map(|r| song(&pl, r)).collect();
        assert_eq!(have, want, "seed {seed}: {gone} removed");
        assert!(!(0..pl.queue.len()).any(|i| name(&pl.queue.get(i).unwrap().path) == gone));

        // play next (Shift+Enter): the focused row's song is row 1 and what Next plays
        let (mut pl, _, mut p) = shuffled(9, seed, 0);
        let pick = song(&pl, 6);
        pl.focus = Some(6);
        go(&mut pl, &mut p, Msg::Key(Key::PlayNext));
        assert_eq!(
            (song(&pl, 1), pl.focus),
            (pick.clone(), Some(1)),
            "seed {seed}"
        );
        go(&mut pl, &mut p, Msg::Key(Key::Next));
        assert_eq!(name(&pl.current().unwrap().path), pick);

        // move (Alt+↓): the row goes one place down the rows; focus follows
        let (mut pl, _, mut p) = shuffled(9, seed, 0);
        let (a, b) = (song(&pl, 2), song(&pl, 3));
        pl.focus = Some(2);
        go(&mut pl, &mut p, Msg::Key(Key::MoveDown));
        assert_eq!(
            (song(&pl, 2), song(&pl, 3), pl.focus),
            (b, a, Some(3)),
            "seed {seed}"
        );

        // Enter on a focused row plays its song
        let (mut pl, _, mut p) = shuffled(9, seed, 0);
        let pick = song(&pl, 7);
        pl.focus = Some(7);
        go(&mut pl, &mut p, Msg::Key(Key::Enter));
        assert_eq!(name(&pl.current().unwrap().path), pick, "seed {seed}");

        // Down walks the rows (not the list), and stops at the last
        let (mut pl, _, mut p) = shuffled(9, seed, 0);
        pl.focus = Some(7);
        for _ in 0..4 {
            go(&mut pl, &mut p, Msg::Key(Key::Down));
        }
        assert_eq!(pl.focus, Some(8));
    }
}

/// AC-SHUF-2: the keyboard stays on its song when the rows move under it (Next).
#[test]
fn ac_shuf_2_the_focus_stays_on_its_song_when_next_moves_the_rows() {
    let (mut pl, _, mut p) = shuffled(9, 3, 0);
    let pick = song(&pl, 5);
    pl.focus = Some(5);
    go(&mut pl, &mut p, Msg::Key(Key::Next));
    assert_eq!(pl.focus, Some(4));
    assert_eq!(song(&pl, 4), pick);
}

/// AC-SHUF-3: with shuffle off the rows are the list and every row action is as before.
#[test]
fn ac_shuf_3_shuffle_off_nothing_changes() {
    let (mut pl, _, mut p) = player(6);
    go(&mut pl, &mut p, Msg::Press(Press::Row(3)));
    assert_eq!(
        (pl.queue.rows(), pl.focus, pl.queue.current_row()),
        (6, Some(3), Some(3))
    );
    assert_eq!(
        (0..6).map(|r| song(&pl, r)).collect::<Vec<_>>(),
        ["0.flac", "1.flac", "2.flac", "3.flac", "4.flac", "5.flac"]
    );
    pl.focus = Some(1);
    go(&mut pl, &mut p, Msg::Key(Key::Remove));
    assert_eq!(
        (0..5).map(|r| song(&pl, r)).collect::<Vec<_>>(),
        ["0.flac", "2.flac", "3.flac", "4.flac", "5.flac"]
    );
}
