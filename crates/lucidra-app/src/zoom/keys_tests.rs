// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TZ-1: the zoom keys.
use iced::keyboard::Modifiers;

use super::keys::{Step, step_of};

/// AC-TZ-1: Ctrl `=` and `+` zoom in, Ctrl `-` out, Ctrl `0` resets; a bare key, Alt and other
/// keys do nothing.
#[test]
fn ac_tz_1_ctrl_equals_minus_and_zero_step_the_zoom() {
    let ctrl = Modifiers::COMMAND;
    assert_eq!(step_of("=", ctrl), Some(Step::Bigger));
    assert_eq!(step_of("+", ctrl | Modifiers::SHIFT), Some(Step::Bigger));
    assert_eq!(step_of("-", ctrl), Some(Step::Smaller));
    assert_eq!(step_of("0", ctrl), Some(Step::Reset));
    assert_eq!(step_of("=", Modifiers::empty()), None);
    assert_eq!(step_of("-", Modifiers::empty()), None);
    assert_eq!(step_of("=", ctrl | Modifiers::ALT), None);
    assert_eq!(step_of("a", ctrl), None);
}
