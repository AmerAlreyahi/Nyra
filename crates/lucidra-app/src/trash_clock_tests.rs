// SPDX-License-Identifier: GPL-3.0-or-later
//! RC break (open since 12-18): a clock set forward never purges Nyra's Trash.
use super::*;

const DAY: i64 = 24 * 60 * 60 * 1000;

#[test]
fn a_normal_day_moves_the_clock_a_day() {
    assert_eq!(
        advance(Some((10 * DAY, 10 * DAY)), 11 * DAY),
        (11 * DAY, 11 * DAY)
    );
}

#[test]
fn a_jump_forward_is_taken_in_as_two_days_and_the_rest_stays_behind() {
    let (last, clock) = advance(Some((10 * DAY, 10 * DAY)), 41 * DAY);
    assert_eq!((last, clock), (41 * DAY, 12 * DAY));
    // and from then on the clock moves with the wall, still 29 days behind it
    assert_eq!(advance(Some((last, clock)), 42 * DAY), (42 * DAY, 13 * DAY));
}

#[test]
fn a_clock_set_back_does_not_move_it_and_never_runs_ahead_of_the_wall() {
    assert_eq!(
        advance(Some((10 * DAY, 10 * DAY)), 5 * DAY),
        (5 * DAY, 5 * DAY)
    );
    assert_eq!(advance(None, 7 * DAY), (7 * DAY, 7 * DAY));
}

#[test]
fn the_expiry_does_not_fire_on_a_jump_forward() {
    use lucidra_library::trash::KEEP_MS;
    let trashed = 10 * DAY;
    let (_, clock) = advance(Some((11 * DAY, 11 * DAY)), 11 * DAY + KEEP_MS + 5 * DAY);
    assert!(clock < trashed + KEEP_MS, "a file 1 day old is not 30");
}

#[test]
fn it_is_remembered_between_runs() {
    let dir = std::env::temp_dir().join(format!("nyra-clock-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let _ = std::fs::remove_file(dir.join(FILE));
    assert_eq!(now(&dir, 100 * DAY), 100 * DAY);
    assert_eq!(now(&dir, 200 * DAY), 102 * DAY, "the jump is two days");
    let _ = std::fs::remove_dir_all(&dir);
}
