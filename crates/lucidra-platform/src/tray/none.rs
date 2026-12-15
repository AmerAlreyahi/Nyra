// SPDX-License-Identifier: GPL-3.0-or-later
//! No tray on this platform (Linux): the app minimises instead.

use super::{Art, Labels, Sink};

pub struct Tray;

impl Tray {
    /// Always `None`: there is nothing to make.
    pub fn new(_art: &Art, _labels: &Labels, _tooltip: &str, _sink: Sink) -> Option<Tray> {
        None
    }

    pub fn set_visible(&self, _on: bool) {}

    pub fn set_tooltip(&self, _text: &str) {}

    pub fn set_labels(&self, _labels: &Labels) {}
}
