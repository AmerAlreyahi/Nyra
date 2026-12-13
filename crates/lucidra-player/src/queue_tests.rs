// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn q(n: usize) -> Queue<usize> {
    let mut q = Queue::new();
    q.seed(42);
    q.add(0..n);
    q
}

#[test]
fn ac_audio_2_add_appends_and_nothing_plays_until_asked() {
    let mut q = q(3);
    assert_eq!(q.current(), None);
    assert_eq!(q.add([10, 11]), 3..5);
    assert_eq!(q.items(), &[0, 1, 2, 10, 11]);
    assert!(q.play(3));
    assert_eq!(q.current_item(), Some(&10));
    assert!(!q.play(9), "no such row");
}

#[test]
fn ac_audio_3_next_and_previous_with_repeat_off() {
    let mut q = q(3);
    q.play(0);
    assert!(!q.has_previous(), "previous dims at the start");
    assert_eq!(q.next(Advance::Auto), Some(1));
    assert_eq!(q.next(Advance::User), Some(2));
    assert_eq!(q.peek_next(Advance::Auto), None);
    assert_eq!(q.previous(), Some(1));
    q.play(2);
    assert_eq!(q.next(Advance::Auto), None, "the end stops");
    assert_eq!(q.current(), None);
}

#[test]
fn ac_audio_3_repeat_all_wraps_and_repeat_one_repeats_only_by_itself() {
    let mut q = q(3);
    q.set_repeat(Repeat::All);
    q.play(2);
    assert_eq!(q.peek_next(Advance::Auto), Some(0));
    q.play(0);
    assert_eq!(q.peek_previous(), Some(2));
    q.set_repeat(Repeat::One);
    assert_eq!(q.peek_next(Advance::Auto), Some(0), "the track again");
    assert_eq!(q.peek_next(Advance::User), Some(1), "the button moves on");
    assert_eq!(Repeat::Off.cycled(), Repeat::All);
    assert_eq!(Repeat::All.cycled(), Repeat::One);
    assert_eq!(Repeat::One.cycled(), Repeat::Off);
}

#[test]
fn ac_audio_3_shuffle_keeps_the_current_track_and_visits_every_item_once() {
    let mut q = q(20);
    q.play(7);
    q.set_shuffle(true);
    assert_eq!(q.play_order()[0], 7);
    let mut seen = vec![7];
    while let Some(n) = q.next(Advance::Auto) {
        seen.push(n);
    }
    seen.sort_unstable();
    assert_eq!(seen, (0..20).collect::<Vec<_>>());
    assert_ne!(q.play_order(), (0..20).collect::<Vec<_>>().as_slice());
    // off again: list order from the current item
    q.play(3);
    q.set_shuffle(false);
    assert_eq!(q.next(Advance::User), Some(4));
}

#[test]
fn ac_audio_3_added_items_join_a_shuffled_order_after_the_current_one() {
    let mut q = q(5);
    q.play(0);
    q.set_shuffle(true);
    q.add([100, 101, 102]);
    let order = q.play_order();
    assert_eq!(order[0], 0);
    let mut all = order.to_vec();
    all.sort_unstable();
    assert_eq!(all, (0..8).collect::<Vec<_>>());
}

#[test]
fn ac_audio_2_remove_keeps_the_current_track_or_moves_on() {
    let mut q = q(4);
    q.play(2);
    // a row before the current one: the current index shifts, the item stays current
    assert_eq!(q.remove(0), Some((0, false)));
    assert_eq!(q.current_item(), Some(&2));
    // the current one: the next plays
    assert_eq!(q.remove(1), Some((2, true)));
    assert_eq!(q.current_item(), Some(&3));
    // the last one, current, repeat off: nothing current
    assert_eq!(q.remove(1), Some((3, true)));
    assert_eq!(q.current(), None);
    assert_eq!(q.items(), &[1]);
    assert_eq!(q.remove(5), None);
}

#[test]
fn ac_audio_2_move_by_reorders_and_the_current_track_follows() {
    let mut q = q(4);
    q.play(1);
    assert_eq!(q.move_by(1, 1), Some(2));
    assert_eq!(q.items(), &[0, 2, 1, 3]);
    assert_eq!(q.current(), Some(2), "the playing row moved with it");
    assert_eq!(q.next(Advance::User), Some(3), "play order = list order");
    assert_eq!(q.move_by(0, -5), Some(0), "clamped at the top");
    assert_eq!(q.move_by(3, 9), Some(3), "clamped at the bottom");
    q.play(0);
    assert_eq!(q.move_by(3, -2), Some(1));
    assert_eq!(q.items(), &[0, 3, 2, 1]);
    assert_eq!(q.current(), Some(0));
}

#[test]
fn ac_audio_2_play_next_puts_a_row_after_the_current_one() {
    let mut q = q(5);
    q.play(1);
    assert_eq!(q.play_next(4), Some(2));
    assert_eq!(q.items(), &[0, 1, 4, 2, 3]);
    assert_eq!(q.peek_next(Advance::User), Some(2));
    // a row before the current one
    assert_eq!(q.play_next(0), Some(1));
    assert_eq!(q.items(), &[1, 0, 4, 2, 3]);
    assert_eq!(q.current_item(), Some(&1));
    assert_eq!(q.peek_next(Advance::User), Some(1));
    assert_eq!(q.play_next(0), None, "the current one");
    // shuffled: still the very next one
    q.set_shuffle(true);
    let i = q.play_next(4).unwrap();
    assert_eq!(q.items()[i], 3);
    assert_eq!(q.peek_next(Advance::User), Some(i));
}

#[test]
fn ac_audio_11_next_matching_skips_rows_and_wraps_with_repeat_all() {
    let mut q = q(4);
    q.play(1);
    let odd_bad = |v: &usize| *v != 2;
    assert_eq!(q.peek_next_matching(Advance::Auto, odd_bad), Some(3));
    q.set_current(3);
    assert_eq!(
        q.peek_next_matching(Advance::Auto, odd_bad),
        None,
        "end, repeat off"
    );
    q.set_repeat(Repeat::All);
    assert_eq!(q.peek_next_matching(Advance::Auto, odd_bad), Some(0));
    q.set_current(1);
    assert_eq!(
        q.peek_next_matching(Advance::Auto, |v| *v == 1),
        None,
        "only the current one is fine: once around, not itself"
    );
    q.set_repeat(Repeat::One);
    assert_eq!(q.peek_next_matching(Advance::Auto, |_| true), Some(1));
    assert_eq!(q.peek_next_matching(Advance::User, |_| true), Some(2));
}

#[test]
fn ac_audio_3_set_current_keeps_the_shuffled_order() {
    let mut q = q(10);
    q.play(0);
    q.set_shuffle(true);
    let order = q.play_order().to_vec();
    let n = q.peek_next(Advance::User).unwrap();
    q.set_current(n);
    assert_eq!(q.play_order(), order.as_slice());
}

#[test]
fn ac_audio_2_clear_empties_everything() {
    let mut q = q(3);
    q.play(1);
    q.clear();
    assert!(q.is_empty());
    assert_eq!(q.current(), None);
    assert_eq!(q.peek_next(Advance::User), None);
    assert!(!q.has_previous());
}
