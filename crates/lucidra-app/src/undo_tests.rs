// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/selection.md AC-SEL-6: the stacked Undo, per item.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::*;

fn files(range: std::ops::Range<u32>) -> Vec<Target> {
    range
        .map(|i| Target {
            path: PathBuf::from(format!("/pics/IMG_{i}.heic")),
            asset: Some([i as u8; 32]),
            name: format!("IMG_{i}.heic"),
            at: i as usize,
            ..Default::default()
        })
        .collect()
}

fn names(s: &Stack, n: usize) -> Vec<String> {
    s.newest(n).iter().map(|e| e.name.clone()).collect()
}

/// AC-SEL-6: after a Trash of 7 the toast counts 7 and the list holds the newest 5, oldest first.
#[test]
fn ac_sel_6_seven_trashed_show_the_newest_five() {
    let mut s = Stack::default();
    s.push_batch(files(0..7), Instant::now());
    assert_eq!(s.len(), 7);
    assert_eq!(
        names(&s, LIST),
        [
            "IMG_2.heic",
            "IMG_3.heic",
            "IMG_4.heic",
            "IMG_5.heic",
            "IMG_6.heic"
        ]
    );
}

/// AC-SEL-6: Undo on one restores only that file; the count falls to 6 and the 6th newest joins
/// the list (mock v3, panel 3).
#[test]
fn ac_sel_6_undo_one_restores_only_that_file_and_the_next_one_joins() {
    let mut s = Stack::default();
    s.push_batch(files(0..7), Instant::now());
    let e = s
        .take_one(std::path::Path::new("/pics/IMG_5.heic"), Instant::now())
        .unwrap();
    assert_eq!(e.name, "IMG_5.heic");
    assert_eq!(s.len(), 6);
    assert_eq!(
        names(&s, LIST),
        [
            "IMG_1.heic",
            "IMG_2.heic",
            "IMG_3.heic",
            "IMG_4.heic",
            "IMG_6.heic"
        ]
    );
    assert!(
        s.take_one(std::path::Path::new("/nope"), Instant::now())
            .is_none()
    );
}

/// AC-SEL-6: Undo all takes everything, newest first (the order to put back), and clears the
/// toast; Ctrl/Cmd+Z takes the last batch only.
#[test]
fn ac_sel_6_undo_all_and_the_last_batch() {
    let mut s = Stack::default();
    let now = Instant::now();
    s.push_batch(files(0..3), now);
    s.push_batch(files(10..12), now);
    let last = s.take_last_batch(now);
    assert_eq!(
        last.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        ["IMG_11.heic", "IMG_10.heic"]
    );
    assert_eq!(s.len(), 3);
    let all = s.take_all();
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].name, "IMG_2.heic");
    assert!(!s.live());
}

/// AC-SEL-6: ✕ closes the toast (the files stay in the trash); the toast goes 8 s after the last
/// delete, but not while the list is open or the pointer is over it.
#[test]
fn ac_sel_6_the_toast_goes_after_8_s_unless_open_or_hovered() {
    let t0 = Instant::now();
    let later = t0 + Duration::from_secs(9);
    let mut s = Stack::default();
    s.push_batch(files(0..3), t0);
    assert!(!s.tick(t0 + Duration::from_secs(7)), "not yet");
    s.hovered = true;
    assert!(!s.tick(later), "under the pointer it stays");
    s.hovered = false;
    s.open = true;
    assert!(!s.tick(later), "with the list open it stays");
    s.open = false;
    s.touch(later);
    assert!(
        !s.tick(later + Duration::from_secs(7)),
        "the clock starts again when it lets go"
    );
    assert!(s.tick(later + Duration::from_secs(9)));
    assert!(!s.live());
    s.push_batch(files(0..2), t0);
    s.close();
    assert!(!s.live());
}

/// AC-SEL-6: the list never stays open over one file.
#[test]
fn ac_sel_6_the_list_closes_when_one_is_left() {
    let mut s = Stack::default();
    s.push_batch(files(0..2), Instant::now());
    s.open = true;
    s.take_one(std::path::Path::new("/pics/IMG_0.heic"), Instant::now());
    assert!(!s.open);
}

/// AC-SEL-6 guard: the Viewer's delete and a grid's delete are on ONE stack (a second Undo never
/// appears), and the Viewer's stays undoable after it closes.
#[test]
fn ac_sel_6_viewer_and_grid_share_one_stack() {
    use crate::app::{Message, State};
    use crate::viewer::files::{Act, Done};
    let mut s = State::new(lucidra_core::settings::Settings::default());
    let a = PathBuf::from("/pics/a.jpg");
    s.viewer.files = vec![a.clone(), PathBuf::from("/pics/b.jpg")];
    s.viewer.shown = true;
    let done = Done::Trashed {
        path: a,
        result: Ok(()),
    };
    let _ = s.update(Message::Viewer(crate::viewer::Msg::Files(Act::Done(done))));
    assert_eq!(s.undo.len(), 1, "the Viewer's trash is on the app's stack");
    // the grid's
    let t = files(5..7);
    let answers = t.iter().map(|x| (x.path.clone(), Ok(()))).collect();
    let _ = s.update(Message::Select(crate::select::Msg::Trashed(t, answers)));
    assert_eq!(s.undo.len(), 3, "one stack for both");
    // the Viewer closes: the entries stay
    s.viewer.shown = false;
    assert_eq!(s.undo.len(), 3);
}

/// AC-SEL-6 / AC-TRASH-1: a handle found for an entry is kept with it (Undo restores by it, with no
/// OS trash listing); an entry without one still goes through the one listing.
#[test]
fn ac_trash_1_undo_entries_keep_their_handles() {
    let mut s = Stack::default();
    let mut f = files(0..2);
    f[0].at_ms = 5;
    f[1].at_ms = 5;
    s.push_batch(f, Instant::now());
    s.set_handles(&[((PathBuf::from("/pics/IMG_1.heic"), 5), b"h1".to_vec())]);
    let all = s.take_all();
    assert_eq!(all[0].handle.as_deref(), Some(&b"h1"[..]));
    assert_eq!(all[1].handle, None);
}
