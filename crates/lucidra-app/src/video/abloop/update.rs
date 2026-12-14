// SPDX-License-Identifier: GPL-3.0-or-later
//! Messages and engine updates for A-B loop and file loop (`docs/specs/ab-loop.md`).

/// Actions handled by the A-B loop module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Key B or "A-B loop" menu row: set A → set B → clear.
    CycleAb,
    /// Click on the A-B chip: clear A and B.
    ClearAb,
    /// Toggle "Loop this video" (`loop-file`).
    ToggleLoop,
}
