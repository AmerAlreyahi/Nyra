// SPDX-License-Identifier: GPL-3.0-or-later
//! The screen registry, one module per group, so each group can be worked on alone. A group's
//! `screens()` lists its states in review order.
use super::Screen;

pub mod brand;
pub mod library;
pub mod mock;
pub mod organise;
pub mod player;
pub mod settings;
pub mod sources;
pub mod viewer;

/// Every screen, group by group (`render-screens` draws them in this order).
pub fn all() -> Vec<Screen> {
    [
        brand::screens(),
        mock::screens(),
        viewer::screens(),
        player::screens(),
        library::screens(),
        organise::screens(),
        settings::screens(),
        sources::screens(),
    ]
    .concat()
}
