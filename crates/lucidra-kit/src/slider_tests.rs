// SPDX-License-Identifier: GPL-3.0-or-later
use super::super::focus::Step;
use super::*;

/// The accent runs from the middle to the handle, on whichever side it is; none at rest.
#[test]
fn a_centred_rail_is_filled_from_its_middle() {
    let plain = |b: &iced::Background| matches!(b, iced::Background::Color(_));
    let up = from_middle(along(6, 12), 0.0);
    assert!(!plain(&up.0) && plain(&up.1));
    let down = from_middle(along(-6, 12), 0.0);
    assert!(plain(&down.0) && !plain(&down.1));
    let rest = from_middle(along(0, 12), 0.0);
    assert!(plain(&rest.0) && plain(&rest.1));
    assert_eq!((along(-12, 12), along(12, 12)), (0.0, 1.0));
}

#[test]
fn the_arrows_stop_at_the_ends() {
    assert_eq!(stepped(11, 12, Step::On), Some(12));
    assert_eq!(stepped(12, 12, Step::On), None);
    assert_eq!(stepped(-12, 12, Step::Back), None);
}
