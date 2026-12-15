// SPDX-License-Identifier: GPL-3.0-or-later
//! Set as wallpaper (docs/specs/wallpaper.md, AC-WP-2..5): the job on real files against the fake
//! desktop (no test ever changes a real wallpaper), and the Viewer's state around it, driven with the
//! answers a job would send.
use std::sync::Arc;

use lucidra_platform::testing::Scratch;
use lucidra_platform::wallpaper::fake::Fake;
use lucidra_platform::wallpaper::{Scope, Spot, Target};

use super::*;
use crate::viewer::files::{Act, Done, words};

const A: &str = "00000000000000a1.jpg";
const B: &str = "00000000000000b2.jpg";

fn spot(x: f64) -> Spot {
    Spot {
        x,
        y: 10.0,
        scale: 1.0,
    }
}

/// A folder holding a photo (a 64 x 48 JPEG) and a `wallpapers` folder with the two copies the fake's
/// screens show.
fn setup() -> (Scratch, PathBuf, PathBuf, Fake) {
    let s = Scratch::new("wp-job");
    let photo = s.0.join("holiday.jpg");
    let px = lucidra_media::image::testing::halves(64, 48, false);
    std::fs::write(&photo, lucidra_media::image::testing::jpeg_of(&px, 64, 48)).unwrap();
    let dir = s.0.join("wallpapers");
    std::fs::create_dir_all(&dir).unwrap();
    for n in [A, B] {
        std::fs::write(dir.join(n), "old").unwrap();
    }
    let fake = Fake::two(&dir);
    {
        let mut screens = fake.screens.lock().unwrap();
        screens[0].shows = Some(dir.join(A));
        screens[1].shows = Some(dir.join(B));
    }
    (s, photo, dir, fake)
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn ac_wp_2_this_screen_sets_a_copy_in_the_data_folder_and_leaves_the_photo_alone() {
    let (_s, photo, dir, fake) = setup();
    let before = std::fs::read(&photo).unwrap();
    let done = jobs::wallpaper(&fake, &photo, Scope::ThisScreen, spot(2000.0), &dir);
    let Done::Wallpaper(Ok(Some(previous))) = done else {
        panic!("{done:?}");
    };
    // the window is on the second screen: only it changed, to a copy inside the folder
    let calls = fake.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, Target::Screen("b".into()));
    let copy = &calls[0].1;
    assert_eq!(copy.parent(), Some(dir.as_path()));
    assert_eq!(copy.extension().and_then(|e| e.to_str()), Some("jpg"));
    assert_eq!(fake.shows("a"), Some(dir.join(A)));
    assert_eq!(fake.shows("b").as_ref(), Some(copy));
    // a real JPEG no larger than the 2560 x 1440 screen (the photo is smaller: its own size)
    let bytes = std::fs::read(copy).unwrap();
    assert_eq!(&bytes[..2], [0xff, 0xd8]);
    // AC-WP-4: what the screen showed before is handed back for Undo
    assert_eq!(previous, vec![(Target::Screen("b".into()), dir.join(B))]);
    // the photo is as it was (AGENTS rule 6)
    assert_eq!(std::fs::read(&photo).unwrap(), before);
}

#[test]
fn ac_wp_2_the_copy_is_cut_to_the_screen_it_is_for() {
    let (_s, photo, dir, fake) = setup();
    // a 64 x 48 photo on a 32 x 24 screen is halved; on 4K it stays
    fake.screens.lock().unwrap()[0].size = (32, 24);
    jobs::wallpaper(&fake, &photo, Scope::ThisScreen, spot(5.0), &dir);
    let copy = fake.shows("a").unwrap();
    let px = lucidra_media::image::thumb::decode_cached(&std::fs::read(copy).unwrap()).unwrap();
    assert_eq!((px.width, px.height), (32, 24));
}

#[test]
fn ac_wp_2_older_copies_go_but_the_ones_screens_show_and_the_undo_needs_stay() {
    let (_s, photo, dir, fake) = setup();
    // ten stale copies nothing shows, older than everything else
    for i in 0..10u64 {
        let f = std::fs::File::create(dir.join(format!("{:016x}.jpg", 0x100 + i))).unwrap();
        f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(1000 + i))
            .unwrap();
    }
    std::fs::write(dir.join("readme.txt"), "not ours").unwrap();
    jobs::wallpaper(&fake, &photo, Scope::ThisScreen, spot(5.0), &dir);
    let now = names(&dir);
    // what screens showed when the job began (the previous picture Undo gives back, and the other
    // screen's) stays; the new copy is there; the oldest stale copies are gone, the newest eight stay
    assert!(
        now.contains(&A.to_string()) && now.contains(&B.to_string()),
        "{now:?}"
    );
    let copies = now.iter().filter(|n| n.ends_with(".jpg")).count();
    assert_eq!(
        copies,
        2 + 1 + 5,
        "{now:?}: A, B, the new copy and the newest stale ones"
    );
    assert!(!now.contains(&format!("{:016x}.jpg", 0x100 + 9)), "{now:?}");
    assert!(
        now.contains(&"readme.txt".to_string()),
        "never a file that is not ours"
    );
}

/// Review 3: an OS that cannot say what it shows (`in_use` unknown) gets nothing deleted.
#[test]
fn review_wp_3_when_the_os_cannot_say_what_is_in_use_nothing_is_deleted() {
    let (_s, photo, dir, mut fake) = setup();
    fake.blind_in_use = true;
    for i in 0..10u64 {
        let f = std::fs::File::create(dir.join(format!("{:016x}.jpg", 0x100 + i))).unwrap();
        f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(1000 + i))
            .unwrap();
    }
    jobs::wallpaper(&fake, &photo, Scope::ThisScreen, spot(5.0), &dir);
    assert_eq!(
        names(&dir).iter().filter(|n| n.ends_with(".jpg")).count(),
        13
    );
}

/// Review (WP-2 item 2): a failed set keeps the copy when the OS may already use it (it lists it, or it
/// cannot say what it shows).
#[test]
fn review_wp2_2_a_failed_set_keeps_a_copy_the_os_may_use() {
    let meta = |p: &Path| {
        let m = std::fs::metadata(p).unwrap();
        (
            m.len(),
            m.modified()
                .unwrap()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        )
    };
    // the OS cannot say
    let (_s, photo, dir, mut fake) = setup();
    fake.blind_in_use = true;
    *fake.fail.lock().unwrap() = Some(Failure::Failed("x".into()));
    jobs::wallpaper(&fake, &photo, Scope::ThisScreen, spot(5.0), &dir);
    assert_eq!(names(&dir).len(), 3, "{:?}", names(&dir));
    // the OS lists the copy as shown although the call failed
    let (_s, photo, dir, fake) = setup();
    let (len, secs) = meta(&photo);
    let copy = lucidra_platform::wallpaper::store::copy_path(
        &dir,
        &lucidra_platform::wallpaper::store::Source {
            photo: &photo,
            len,
            modified_secs: secs,
            room: (1920, 1080),
        },
    );
    fake.screens.lock().unwrap()[0].shows = Some(copy.clone());
    *fake.fail.lock().unwrap() = Some(Failure::Failed("x".into()));
    jobs::wallpaper(&fake, &photo, Scope::ThisScreen, spot(5.0), &dir);
    assert!(copy.exists());
}

#[test]
fn ac_wp_3_all_screens_is_one_call_for_every_screen() {
    let (_s, photo, dir, fake) = setup();
    let done = jobs::wallpaper(&fake, &photo, Scope::AllScreens, spot(0.0), &dir);
    let Done::Wallpaper(Ok(Some(previous))) = done else {
        panic!("{done:?}");
    };
    assert_eq!(fake.calls.lock().unwrap()[0].0, Target::All);
    assert_eq!(fake.shows("a"), fake.shows("b"));
    assert_eq!(previous.len(), 2, "each screen's own previous picture");
}

#[test]
fn ac_wp_4_undo_puts_each_screen_back() {
    let (_s, photo, dir, fake) = setup();
    let Done::Wallpaper(Ok(Some(previous))) =
        jobs::wallpaper(&fake, &photo, Scope::AllScreens, spot(0.0), &dir)
    else {
        panic!()
    };
    let back = jobs::wallpaper_back(&fake, previous);
    assert!(matches!(back, Done::WallpaperBack(Ok(()))), "{back:?}");
    assert_eq!(fake.shows("a"), Some(dir.join(A)));
    assert_eq!(fake.shows("b"), Some(dir.join(B)));
}

#[test]
fn ac_wp_4_an_os_that_does_not_say_what_it_showed_gives_no_undo() {
    let (_s, photo, dir, mut fake) = setup();
    fake.blind = true;
    let done = jobs::wallpaper(&fake, &photo, Scope::ThisScreen, spot(5.0), &dir);
    assert!(matches!(done, Done::Wallpaper(Ok(None))), "{done:?}");
}

#[test]
fn ac_wp_3_a_desktop_that_fails_changes_nothing_and_leaves_no_new_copy() {
    let (_s, photo, dir, fake) = setup();
    *fake.fail.lock().unwrap() = Some(Failure::Unsupported);
    let done = jobs::wallpaper(&fake, &photo, Scope::ThisScreen, spot(5.0), &dir);
    assert!(
        matches!(done, Done::Wallpaper(Err(Failure::Unsupported))),
        "{done:?}"
    );
    assert!(fake.calls.lock().unwrap().is_empty());
    assert_eq!(fake.shows("a"), Some(dir.join(A)));
    // review 10: the copy made for the refused set is not left behind
    assert_eq!(names(&dir), [A, B], "no new copy in the folder");
    // a photo that is gone: said so, nothing set
    *fake.fail.lock().unwrap() = None;
    let done = jobs::wallpaper(
        &fake,
        &photo.with_file_name("gone.jpg"),
        Scope::ThisScreen,
        spot(5.0),
        &dir,
    );
    assert!(
        matches!(done, Done::Wallpaper(Err(Failure::Missing))),
        "{done:?}"
    );
    // a file that is not a picture: said so, nothing set
    let junk = photo.with_file_name("junk.jpg");
    std::fs::write(&junk, "nope").unwrap();
    let done = jobs::wallpaper(&fake, &junk, Scope::ThisScreen, spot(5.0), &dir);
    assert!(
        matches!(done, Done::Wallpaper(Err(Failure::Failed(_)))),
        "{done:?}"
    );
    assert!(fake.calls.lock().unwrap().is_empty());
}

// ---- the Viewer's state around the job ----

fn viewer() -> Viewer {
    Viewer {
        files: vec![PathBuf::from("/p/0.jpg"), PathBuf::from("/p/1.jpg")],
        shown: true,
        desktop: Arc::new(Fake::two(Path::new("/w"))),
        ..Viewer::default()
    }
}

fn send(v: &mut Viewer, act: Act) {
    let mut fx = Effects::default();
    let _ = v.files_step(act, &settings::Viewer::default(), &mut fx);
}

#[test]
fn ac_wp_4_the_note_offers_undo_for_eight_seconds_when_there_is_something_to_put_back() {
    let mut v = viewer();
    let prev = vec![(Target::Screen("a".into()), PathBuf::from("/w/a.jpg"))];
    send(&mut v, Act::Wallpaper(Scope::ThisScreen, spot(0.0)));
    assert!(v.edits.busy, "the job runs off the UI thread");
    send(&mut v, Act::Done(Done::Wallpaper(Ok(Some(prev)))));
    assert_eq!(v.edits.line(), Some(Line::Wallpaper { undo: true }));
    assert!(v.edits.waiting());
    v.edits.tick(Instant::now() + UNDO_FOR);
    assert_eq!(v.edits.line(), None, "gone after 8 s");
}

#[test]
fn ac_wp_4_no_undo_is_offered_when_the_os_does_not_say() {
    let mut v = viewer();
    send(&mut v, Act::Done(Done::Wallpaper(Ok(None))));
    assert_eq!(v.edits.line(), Some(Line::Wallpaper { undo: false }));
    // Ctrl+Z puts nothing back (and starts no job)
    send(&mut v, Act::Undo);
    assert!(!v.edits.busy);
}

#[test]
fn ac_wp_4_undo_starts_the_put_back_off_the_ui_thread() {
    let mut v = viewer();
    let prev = vec![(Target::Screen("a".into()), PathBuf::from("/w/a.jpg"))];
    send(&mut v, Act::Done(Done::Wallpaper(Ok(Some(prev)))));
    send(&mut v, Act::Undo);
    assert!(v.edits.busy);
    assert!(!v.edits.undo.live(), "taken");
    send(&mut v, Act::Done(Done::WallpaperBack(Err(Failure::Denied))));
    assert!(matches!(
        v.edits.line(),
        Some(Line::Failed(Op::Restore, Failure::Denied))
    ));
}

#[test]
fn ac_wp_3_a_failure_is_a_friendly_note_and_a_second_request_waits_for_the_first() {
    let mut v = viewer();
    send(&mut v, Act::Wallpaper(Scope::AllScreens, spot(0.0)));
    assert!(v.edits.busy);
    // (the second is ignored: the first's answer is what the user sees)
    send(&mut v, Act::Wallpaper(Scope::ThisScreen, spot(0.0)));
    send(
        &mut v,
        Act::Done(Done::Wallpaper(Err(Failure::Unsupported))),
    );
    assert!(!v.edits.busy);
    let line = v.edits.line().unwrap();
    assert_eq!(line, Line::Failed(Op::Wallpaper, Failure::Unsupported));
    assert_eq!(
        words::line(&line, crate::i18n::s()),
        "Your desktop isn't supported yet."
    );
    // another failure says what went wrong
    send(&mut v, Act::Done(Done::Wallpaper(Err(Failure::Denied))));
    let line = v.edits.line().unwrap();
    assert!(words::line(&line, crate::i18n::s()).starts_with("Couldn't set the wallpaper."));
}

/// AC-WP-5: nothing a test builds by default reaches the OS.
#[test]
fn ac_wp_5_a_default_viewer_has_no_real_desktop() {
    let v = Viewer::default();
    let r = v.desktop.resolve(Scope::AllScreens, spot(0.0));
    assert_eq!(r, Err(Failure::Unsupported));
}

#[test]
fn ac_wp_1_the_notes_have_words_in_english_and_arabic() {
    for lang in &crate::i18n::LANGUAGES {
        let s = lang.strings;
        for line in [
            Line::Failed(Op::Wallpaper, Failure::UnsafePath),
            Line::Wallpaper { undo: true },
            Line::Failed(Op::Wallpaper, Failure::Unsupported),
        ] {
            assert!(!words::line(&line, s).is_empty(), "{}", lang.code);
        }
        assert!(!s.m_wallpaper.is_empty() && !s.m_wp_this.is_empty() && !s.m_wp_all.is_empty());
    }
}

/// Review 2: a new wallpaper replaces the older wallpaper entry in the Undo stack, so Undo never
/// restores a picture whose copy the clean-up of the newer set has deleted.
#[test]
fn review_wp_2_a_second_set_replaces_the_first_undo_entry() {
    let mut v = viewer();
    let first = vec![(Target::Screen("a".into()), PathBuf::from("/w/one.jpg"))];
    let second = vec![(Target::Screen("a".into()), PathBuf::from("/w/two.jpg"))];
    send(&mut v, Act::Done(Done::Wallpaper(Ok(Some(first)))));
    send(&mut v, Act::Done(Done::Wallpaper(Ok(Some(second.clone())))));
    let taken = v.edits.undo.take();
    assert_eq!(
        taken,
        [crate::viewer::files::Entry::Wallpaper {
            previous: Some(second)
        }]
    );
    // ... and nothing older is left behind it to be offered next
    assert!(!v.edits.undo.live());
}
