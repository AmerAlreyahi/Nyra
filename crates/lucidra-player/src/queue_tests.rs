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

/// A reference of the list: labels in list order and the current label.
struct Model {
    list: Vec<usize>,
    current: Option<usize>,
    next_label: usize,
}

/// What `Queue::next(User)` must visit from the current item with repeat off and no shuffle: the
/// labels after it, in list order.
fn after(m: &Model) -> Vec<usize> {
    match m.current.and_then(|c| m.list.iter().position(|&l| l == c)) {
        Some(p) => m.list[p + 1..].to_vec(),
        None => m.list.clone(),
    }
}

/// The labels `q` visits by `next(User)` from where it is (a copy: the queue is not moved).
fn walk(q: &Queue<usize>) -> Vec<usize> {
    let mut copy = q.clone();
    copy.set_repeat(Repeat::Off);
    let mut out = Vec::new();
    while let Some(i) = copy.next(Advance::User) {
        out.push(*copy.get(i).unwrap());
    }
    out
}

fn rng(state: &mut u64) -> usize {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 11) as usize
}

/// AC-QC-3: without shuffle the list is the play order, whatever was done to it: after picking a
/// song, adding, removing, moving and "play next", `next` visits exactly the rows below the
/// current one, top to bottom; with repeat all it wraps to the first row.
#[test]
fn ac_qc_3_the_list_order_is_the_play_order_without_shuffle() {
    for seed in 1..40u64 {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut q: Queue<usize> = Queue::new();
        let mut m = Model {
            list: Vec::new(),
            current: None,
            next_label: 0,
        };
        for step in 0..120 {
            let n = m.list.len();
            let op = rng(&mut s) % 6;
            let what = format!("seed {seed} step {step} op {op}");
            match (op, n) {
                (0, _) | (_, 0) => {
                    let k = rng(&mut s) % 4 + 1;
                    let labels: Vec<usize> = (m.next_label..m.next_label + k).collect();
                    m.next_label += k;
                    q.add(labels.clone());
                    m.list.extend(labels);
                }
                (1, _) => {
                    let i = rng(&mut s) % n;
                    q.play(i);
                    m.current = Some(m.list[i]);
                }
                (2, _) => {
                    let i = rng(&mut s) % n;
                    let label = m.list[i];
                    let was_current = m.current == Some(label);
                    q.remove(i);
                    m.list.remove(i);
                    if was_current {
                        // the row that took its place (the next one down), none at the end
                        m.current = m.list.get(i).copied();
                    }
                }
                (3, _) => {
                    let i = rng(&mut s) % n;
                    let by = (rng(&mut s) % 5) as isize - 2;
                    q.move_by(i, by);
                    let to = (i as isize + by).clamp(0, n as isize - 1) as usize;
                    let label = m.list.remove(i);
                    m.list.insert(to, label);
                }
                (4, _) => {
                    let i = rng(&mut s) % n;
                    if let Some(c) = m.current
                        && m.list[i] != c
                    {
                        q.play_next(i);
                        let label = m.list.remove(i);
                        let c = m.list.iter().position(|&l| l == c).unwrap();
                        m.list.insert(c + 1, label);
                    }
                }
                _ => {
                    q.set_repeat(Repeat::All);
                    if m.current.is_some() {
                        let first = q.peek_next(Advance::User);
                        let want = after(&m).first().or(m.list.first()).copied();
                        assert_eq!(
                            first.map(|i| q.get(i).copied().unwrap()),
                            want,
                            "{what}: wrap"
                        );
                    }
                    q.set_repeat(Repeat::Off);
                }
            }
            let items: Vec<usize> = q.items().to_vec();
            assert_eq!(items, m.list, "{what}: list");
            assert_eq!(q.current_item().copied(), m.current, "{what}: current");
            assert_eq!(
                q.play_order(),
                (0..items.len()).collect::<Vec<_>>().as_slice(),
                "{what}: the play order is the list"
            );
            if m.current.is_some() {
                assert_eq!(walk(&q), after(&m), "{what}: next visits the rows below");
            }
        }
    }
}

/// AC-QC-4: with shuffle the play order stays a permutation of the list through picks, adds and
/// removals: the current song leads after a pick, a song added joins what is still to come, a song
/// removed leaves the rest as it was, and `next` visits every song still to come exactly once.
#[test]
fn ac_qc_4_the_shuffled_play_order_stays_whole_through_edits() {
    for seed in 1..40u64 {
        let mut s = seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1;
        let mut q: Queue<usize> = Queue::new();
        q.seed(seed);
        q.add(0..8);
        q.set_shuffle(true);
        let mut next_label = 8;
        for step in 0..120 {
            let n = q.len();
            let what = format!("seed {seed} step {step}");
            match rng(&mut s) % 4 {
                0 => {
                    let before = walk(&q);
                    q.add([next_label]);
                    next_label += 1;
                    if q.current().is_some() {
                        let mut got = walk(&q);
                        let added = got.iter().position(|&l| l == next_label - 1);
                        assert!(added.is_some(), "{what}: the new song is still to come");
                        got.remove(added.unwrap());
                        assert_eq!(got, before, "{what}: the others keep their order");
                    }
                }
                1 if n > 0 => {
                    let i = rng(&mut s) % n;
                    q.play(i);
                    assert_eq!(q.play_order()[0], i, "{what}: a pick leads");
                }
                2 if n > 1 => {
                    let i = rng(&mut s) % n;
                    let label = q.items()[i];
                    let was_current = q.current() == Some(i);
                    let mut want = walk(&q);
                    want.retain(|&l| l != label);
                    q.remove(i);
                    if !was_current && q.current().is_some() {
                        assert_eq!(walk(&q), want, "{what}: removal leaves the order");
                    }
                }
                _ => {
                    if q.next(Advance::User).is_none() && n > 0 {
                        q.play(0);
                    }
                }
            }
            let mut order = q.play_order().to_vec();
            order.sort_unstable();
            assert_eq!(
                order,
                (0..q.len()).collect::<Vec<_>>(),
                "{what}: permutation"
            );
            if q.current().is_some() {
                let seen = walk(&q);
                let mut again = seen.clone();
                again.sort_unstable();
                again.dedup();
                assert_eq!(again.len(), seen.len(), "{what}: a song visited twice");
                assert!(
                    !seen.contains(&q.current_item().copied().unwrap()),
                    "{what}"
                );
            }
        }
    }
}
