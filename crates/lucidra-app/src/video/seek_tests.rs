// SPDX-License-Identifier: GPL-3.0-or-later
//! Seek previews (docs/specs/seek-previews.md): the queue, the cancel, the fallbacks and the
//! job, with a stand-in for the helper process (the real one is in `tests/seek_previews.rs`).
use super::*;
use std::sync::atomic::AtomicUsize;

use lucidra_media::image::testing::solid_jpeg;

// (per test thread: other tests call `good()` in parallel)
thread_local!(static GRABS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
// (the times the stand-in was asked for)
thread_local!(static ASKED: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) });

fn slow(_: &Path, _: &Path, _: f64, _: &dyn Fn() -> bool) -> Result<Vec<u8>, Fail> {
    Err(Fail::Timeout)
}
fn good(_: &Path, _: &Path, secs: f64, _: &dyn Fn() -> bool) -> Result<Vec<u8>, Fail> {
    GRABS.set(GRABS.get() + 1);
    ASKED.with_borrow_mut(|a| a.push(secs as u64));
    Ok(solid_jpeg(1280, 720, [40, 90, 160]))
}
fn never(_: &Path, _: &Path, _: f64, _: &dyn Fn() -> bool) -> Result<Vec<u8>, Fail> {
    panic!("the grab helper was asked")
}
fn broken(_: &Path, _: &Path, _: f64, _: &dyn Fn() -> bool) -> Result<Vec<u8>, Fail> {
    Err(Fail::Unplayable)
}
fn garbage(_: &Path, _: &Path, _: f64, _: &dyn Fn() -> bool) -> Result<Vec<u8>, Fail> {
    Ok(b"not a jpeg".to_vec())
}
fn missing(_: &Path, _: &Path, _: f64, _: &dyn Fn() -> bool) -> Result<Vec<u8>, Fail> {
    Err(Fail::NoLibrary)
}

static TRIES: AtomicUsize = AtomicUsize::new(0);
fn unavailable(_: &Path, _: &Path, _: f64, _: &dyn Fn() -> bool) -> Result<Vec<u8>, Fail> {
    TRIES.fetch_add(1, Ordering::Relaxed);
    Err(Fail::Unavailable)
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-sp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A 6000 s film (slots of 10 s, 600 of them) on disk, with its cache beside it.
fn film(name: &str, source: FrameFn) -> (Video, PathBuf) {
    let d = dir(name);
    let path = d.join("film.mp4");
    std::fs::write(&path, vec![9u8; 4096]).unwrap();
    let mut v = Video {
        path: Some(path),
        duration: Some(6000.0),
        ..Video::default()
    };
    v.seek.cache = Some(d.join("cache"));
    v.seek.source = source;
    (v, d)
}

fn flying(v: &Video) -> Option<u32> {
    v.seek.flying.as_ref().map(|f| f.0)
}

/// Runs the job the hover started and feeds its answer back, as the app does.
fn finish(v: &mut Video) -> Task<Msg> {
    let (slot, flag) = v.seek.flying.clone().expect("a grab in flight");
    let secs = seek::time_of(slot, v.duration.unwrap());
    let made = make(
        v.seek.cache.as_ref().unwrap(),
        v.path.as_ref().unwrap(),
        v.seek.token,
        v.seek.id,
        slot,
        secs,
        v.seek.source,
        &flag,
    );
    v.seek_made(made)
}

#[test]
fn ac_sp_2_nothing_is_made_before_the_first_hover() {
    let (mut v, _d) = film("lazy", never);
    assert!(!v.seek.busy());
    assert_eq!(v.seek.token, 0, "not even a token");
    assert_eq!(
        v.seek_hover(None).units(),
        0,
        "leaving a scrubber never entered"
    );
    // no length known yet: no slots
    v.duration = None;
    assert_eq!(v.seek_hover(Some(42.0)).units(), 0);
    assert!(!v.seek.busy());
    // a Player that is only playing (no hover) asks nothing either
    assert!(v.seek_thumb(5.0).is_none());
}

#[test]
fn ac_sp_2_the_hovered_slot_first_then_five_either_side_nearest_first_one_at_a_time() {
    let (mut v, _d) = film("order", never);
    assert_eq!(v.seek_hover(Some(105.0)).units(), 1);
    assert_eq!(flying(&v), Some(10), "105 s is in slot 10");
    let queue: Vec<_> = v.seek.queue.iter().copied().collect();
    assert_eq!(
        queue,
        vec![11, 9, 12, 8, 13, 7, 14, 6, 15, 5],
        "the hovered slot is already in flight"
    );
    // a second hover in the same slot starts nothing more (one grab at a time per film)
    assert_eq!(v.seek_hover(Some(106.0)).units(), 0);
    assert_eq!(flying(&v), Some(10));
}

#[test]
fn ac_sp_2_a_new_hover_reprioritises_and_stops_a_grab_that_is_no_longer_near() {
    let (mut v, _d) = film("repri", never);
    let _ = v.seek_hover(Some(5.0));
    let (n, flag) = v.seek.flying.clone().unwrap();
    assert_eq!(n, 0);
    assert!(!flag.load(Ordering::Relaxed));
    // the pointer jumps to the far end: slot 0's grab is stale, the queue is the new one
    let _ = v.seek_hover(Some(5995.0));
    assert!(
        flag.load(Ordering::Relaxed),
        "the stale grab is told to stop"
    );
    let queue: Vec<_> = v.seek.queue.iter().copied().collect();
    assert_eq!(
        queue,
        vec![599, 598, 597, 596, 595, 594],
        "599 first, nothing stale left"
    );
    // its answer (stopped) is not final and not a failure; the next slot goes on
    let t = v.seek_made(Made {
        token: v.seek.token,
        slot: 0,
        id: None,
        outcome: Outcome::Later,
    });
    assert_eq!(t.units(), 1);
    assert_eq!(flying(&v), Some(599));
    assert!(v.seek.failed.is_empty());
}

#[test]
fn ac_sp_2_leaving_the_scrubber_cancels_the_prefetch() {
    let (mut v, _d) = film("leave", never);
    let _ = v.seek_hover(Some(50.0));
    let (_, flag) = v.seek.flying.clone().unwrap();
    assert!(!v.seek.queue.is_empty());
    assert_eq!(v.seek_hover(None).units(), 0);
    assert!(v.seek.queue.is_empty());
    assert!(flag.load(Ordering::Relaxed));
    // the stopped grab's answer starts nothing
    let t = v.seek_made(Made {
        token: v.seek.token,
        slot: 5,
        id: None,
        outcome: Outcome::Later,
    });
    assert_eq!(t.units(), 0);
    assert!(!v.seek.busy());
    // a replaced film stops its grab too
    let _ = v.seek_hover(Some(50.0));
    let (_, flag) = v.seek.flying.clone().unwrap();
    drop(std::mem::take(&mut v.seek));
    assert!(flag.load(Ordering::Relaxed));
}

#[test]
fn ac_sp_2_an_answer_from_an_earlier_film_is_dropped() {
    let (mut v, _d) = film("stale", never);
    let _ = v.seek_hover(Some(50.0));
    let old = v.seek.token;
    // the next film: a fresh state, a new token at its first job
    v.seek = SeekThumbs::default();
    v.seek.cache = Some(dir("stale2"));
    v.seek.source = never;
    let _ = v.seek_hover(Some(50.0));
    assert_ne!(v.seek.token, old);
    let t = v.seek_made(Made {
        token: old,
        slot: 5,
        id: None,
        outcome: Outcome::Ready(lucidra_kit::upload::handle(1, 1, vec![0; 4]), 1.0),
    });
    assert_eq!(t.units(), 0);
    assert_eq!(v.seek.held(), 0, "the earlier film's picture is not kept");
    assert_eq!(flying(&v), Some(5), "this film's grab goes on");
}

#[test]
fn ac_sp_3_the_card_shows_the_nearest_made_picture_and_never_waits() {
    let (mut v, _d) = film("nearest", good);
    assert!(
        v.seek_thumb(55.0).is_none(),
        "nothing made: the timecode alone"
    );
    let _ = v.seek_hover(Some(55.0));
    assert!(
        v.seek_thumb(55.0).is_none(),
        "a grab in flight shows no spinner and no picture"
    );
    let _ = finish(&mut v);
    let (_, aspect) = v.seek_thumb(55.0).expect("slot 5 is made");
    assert!((aspect - 16.0 / 9.0).abs() < 0.01, "{aspect}");
    // slot 6 is not made yet: the card shows slot 5's, and far away too
    assert!(v.seek_thumb(65.0).is_some());
    assert!(v.seek_thumb(5999.0).is_some());
}

#[test]
fn ac_sp_4_a_made_preview_is_cached_and_reused_in_the_next_session() {
    let (mut v, d) = film("cache", good);
    let _ = v.seek_hover(Some(55.0));
    let before = GRABS.get();
    let _ = finish(&mut v);
    assert_eq!(GRABS.get(), before + 1);
    let id = v
        .seek
        .id
        .expect("the film's id is known after its first job");
    assert!(seek::file(&d.join("cache"), &id, 55.0).is_file());
    // the next session: a fresh state, a helper that must not be asked
    let mut w = Video {
        path: v.path.clone(),
        duration: Some(6000.0),
        ..Video::default()
    };
    w.seek.cache = Some(d.join("cache"));
    w.seek.source = never;
    let _ = w.seek_hover(Some(55.0));
    let _ = finish(&mut w);
    assert!(w.seek_thumb(55.0).is_some(), "read from the cache");
}

#[test]
fn ac_sp_4_a_broken_film_gives_no_thumbs_and_no_retry_storm() {
    let (mut v, _d) = film("broken", broken);
    let _ = v.seek_hover(Some(55.0));
    let mut grabs = 0;
    while v.seek.flying.is_some() {
        grabs += 1;
        let _ = finish(&mut v);
        assert!(grabs <= 10, "it must stop");
    }
    assert_eq!(grabs, 3, "three strikes and the film is left alone");
    assert!(v.seek.dead);
    assert!(v.seek_thumb(55.0).is_none());
    assert_eq!(
        v.seek_hover(Some(120.0)).units(),
        0,
        "hovering again asks nothing"
    );
    // bytes that are no picture count the same
    let (mut g, _d) = film("garbage", garbage);
    let _ = g.seek_hover(Some(55.0));
    let _ = finish(&mut g);
    assert_eq!(g.seek.failed.len(), 1);
    assert_eq!(g.seek.held(), 0);
}

#[test]
fn ac_sp_4_no_libmpv_stops_everything_for_the_film_at_once() {
    let (mut v, _d) = film("nolib", missing);
    let _ = v.seek_hover(Some(55.0));
    assert_eq!(finish(&mut v).units(), 0);
    assert!(v.seek.dead);
    assert_eq!(v.seek_hover(Some(60.0)).units(), 0);
}

#[test]
fn ac_sp_4_an_unreadable_film_is_a_failure_not_a_crash() {
    let (mut v, _d) = film("gone", never);
    std::fs::remove_file(v.path.as_ref().unwrap()).unwrap();
    let _ = v.seek_hover(Some(55.0));
    let _ = finish(&mut v);
    assert_eq!(v.seek.failed.len(), 1);
}

#[test]
fn ac_sp_5_at_most_64_pictures_stay_in_memory_the_least_used_leave() {
    let mut s = SeekThumbs::default();
    for slot in 0..70 {
        s.keep(slot, lucidra_kit::upload::handle(1, 1, vec![0; 4]), 1.0);
    }
    assert_eq!(s.held(), KEPT);
    assert!(
        s.nearest(0)
            .is_some_and(|_| s.ready.iter().all(|r| r.slot >= 6)),
        "the oldest went"
    );
    s.keep(69, lucidra_kit::upload::handle(1, 1, vec![0; 4]), 1.0);
    assert_eq!(
        s.held(),
        KEPT,
        "the same slot again replaces, never doubles"
    );
}

#[test]
fn ac_sp_1_each_slot_is_taken_at_its_middle() {
    let (mut v, _d) = film("middle", good);
    let _ = v.seek_hover(Some(33.0));
    let _ = finish(&mut v);
    assert_eq!(
        ASKED.take(),
        vec![35],
        "slot 3 of 10 s is shown by the frame at 35 s"
    );
}

/// Review 1: a helper that cannot start is a strike each time: hovering again and again starts at
/// most three attempts, then previews stop for the film.
#[test]
fn ac_sp_4_a_helper_that_cannot_start_is_tried_three_times_not_on_every_hover() {
    let (mut v, _d) = film("unavail", unavailable);
    TRIES.store(0, Ordering::Relaxed);
    for i in 0..40 {
        let _ = v.seek_hover(Some(5.0 + i as f32 * 4.0));
        if v.seek.flying.is_some() {
            let _ = finish(&mut v);
        }
    }
    assert_eq!(TRIES.load(Ordering::Relaxed), 3);
    assert!(v.seek.dead);
}

/// Review 4: a job whose thread never answered is a failure, not a grab in flight for ever.
#[test]
fn ac_sp_2_a_job_that_never_answered_is_a_failure() {
    let (mut v, _d) = film("lost", never);
    let _ = v.seek_hover(Some(55.0));
    let (token, slot) = (v.seek.token, 5);
    let lost = or_failed(None, token, slot, None);
    assert!(matches!(lost.outcome, Outcome::Failed));
    let _ = v.seek_made(lost);
    assert!(v.seek.failed.contains(&5));
    assert!(
        v.seek.flying.as_ref().is_none_or(|f| f.0 != 5),
        "slot 5 is no longer in flight"
    );
}

/// Review 6: the cache directory is looked up once, at the first hover.
#[test]
fn ac_sp_2_the_cache_dir_is_looked_up_at_the_first_hover_only() {
    let d = dir("cachedir");
    let path = d.join("film.mp4");
    std::fs::write(&path, vec![1u8; 4096]).unwrap();
    let mut v = Video {
        path: Some(path),
        duration: Some(6000.0),
        ..Video::default()
    };
    v.seek.source = never;
    assert!(v.seek.cache.is_none(), "nothing looked up before a hover");
    let _ = v.seek_hover(Some(5.0));
    let first = v.seek.cache.clone();
    assert_eq!(first, lucidra_core::paths::cache_dir());
    let _ = v.seek_hover(Some(25.0));
    assert_eq!(v.seek.cache, first);
}

/// AC-FG-2: the floating card's scrubber shows the timecode alone: a hover on it keeps the
/// Player's `hover` (for the timecode) but starts no preview grab; the expanded Player's does.
#[test]
fn ac_fg_2_a_hover_on_the_floating_card_makes_no_preview() {
    let (mut v, _d) = film("card", never);
    v.mini = true;
    let mut settings = lucidra_core::settings::Settings::default();
    let (task, _) = v.update(Msg::Hover(Some(105.0)), &mut settings);
    assert_eq!(task.units(), 0);
    assert_eq!(v.hover, Some(105.0), "the timecode follows the pointer");
    assert!(!v.seek.busy(), "no grab for a picture nobody shows");
    v.mini = false;
    let (task, _) = v.update(Msg::Hover(Some(105.0)), &mut settings);
    assert_eq!(task.units(), 1, "the expanded Player still makes previews");
}

#[test]
fn ac_sp_2_the_hover_does_not_wait_for_a_grab_made_ahead_of_it() {
    let (mut v, _d) = film("ahead", good);
    let _ = v.seek_hover(Some(105.0));
    let _ = finish(&mut v); // slot 10 is made; slot 11 is being made ahead
    let (n, flag) = v.seek.flying.clone().unwrap();
    assert_eq!(n, 11);
    let _ = v.seek_hover(Some(105.0));
    assert!(!flag.load(Ordering::Relaxed), "the picture is there: go on");
    let _ = v.seek_hover(Some(145.0));
    assert!(flag.load(Ordering::Relaxed), "slot 14 goes first");
    assert_eq!(v.seek.queue.front(), Some(&14));
}

#[test]
fn ac_sp_4_a_slot_too_far_from_a_keyframe_does_not_end_the_films_previews() {
    let (mut v, _d) = film("far", good);
    let _ = v.seek_hover(Some(5.0));
    let _ = finish(&mut v);
    v.seek.source = slow;
    for _ in 0..5 {
        let _ = finish(&mut v);
    }
    assert!(!v.seek.dead);
    assert_eq!(v.seek.failed.len(), 5);
    assert!(v.seek_thumb(15.0).is_some(), "the nearest picture stays");
    // a film that never answers in time is still left alone
    let (mut w, _d) = film("never-in-time", slow);
    let _ = w.seek_hover(Some(5.0));
    for _ in 0..3 {
        let _ = finish(&mut w);
    }
    assert!(w.seek.dead);
}
