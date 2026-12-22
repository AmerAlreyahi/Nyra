// SPDX-License-Identifier: GPL-3.0-or-later
//! Other systems: no OS saver to follow (Saver mode is the user's On / Off only).
use super::Report;

pub struct Registration;

pub fn register(_: Report) -> Option<Registration> {
    None
}

pub fn now() -> Option<bool> {
    None
}

pub fn has_battery() -> Option<bool> {
    None
}
