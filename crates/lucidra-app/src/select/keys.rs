// SPDX-License-Identifier: GPL-3.0-or-later
//! The keys of a focused tile (AC-SEL-4): what each one means, and where the arrows go.
//! A key a tile takes never reaches the player's keys (`lucidra_kit::focus::Stop::keys` captures
//! it); with no tile focused Space and the arrows stay the player's.
use iced::keyboard::{self, Key, key::Named};

use crate::grid::{Grid, Kind};

/// What a key does to the keyboard's tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// An arrow as seen: `(dx, dy)`, right and down positive; `extend` is Shift (a range from the
    /// anchor).
    Move { dx: i32, dy: i32, extend: bool },
    /// Space.
    Toggle,
    /// Enter.
    Open,
    /// Delete.
    Trash,
    /// Esc.
    Clear,
}

impl Act {
    /// The act of a key pressed with `m` on a focused tile (`None`: not a tile's key).
    pub fn of(key: &Key, m: keyboard::Modifiers) -> Option<Act> {
        act_of(key, m)
    }
}

fn act_of(key: &Key, m: keyboard::Modifiers) -> Option<Act> {
    let Key::Named(n) = key else { return None };
    if m.command() || m.alt() {
        return None;
    }
    let extend = m.shift();
    let mv = |dx, dy| Some(Act::Move { dx, dy, extend });
    match n {
        Named::ArrowLeft => mv(-1, 0),
        Named::ArrowRight => mv(1, 0),
        Named::ArrowUp => mv(0, -1),
        Named::ArrowDown => mv(0, 1),
        Named::Space if !extend => Some(Act::Toggle),
        Named::Enter if !extend => Some(Act::Open),
        Named::Delete if !extend => Some(Act::Trash),
        Named::Escape => Some(Act::Clear),
        _ => None,
    }
}

/// Where the keyboard goes from tile `k` of a grid's order: one step in reading order for ←/→
/// (right to left, ← goes on: the reading order runs the other way), one row for ↑/↓ (the tile
/// above or below whose span holds `k`'s middle; a day heading is stepped over). `None`: at the
/// edge.
pub fn step(grid: &Grid, k: u32, dx: i32, dy: i32, rtl: bool, len: u32) -> Option<u32> {
    match (dx, dy) {
        (0, 0) => None,
        (dx, 0) => {
            // (as seen: right = +1; mirrored it is -1 in the order)
            let forward = (dx > 0) != rtl;
            match forward {
                true => (k + 1 < len).then_some(k + 1),
                false => k.checked_sub(1),
            }
        }
        (_, dy) => {
            let (x, y, w, _) = grid.place(k)?;
            let mid = x + w / 2.0;
            let here = grid.rows.partition_point(|r| r.y + r.h <= y + 0.5);
            let rows = &grid.rows;
            let there = match dy > 0 {
                true => {
                    (here + 1..rows.len()).find(|&i| matches!(rows[i].kind, Kind::Tiles { .. }))
                }
                false => (0..here)
                    .rev()
                    .find(|&i| matches!(rows[i].kind, Kind::Tiles { .. })),
            }?;
            let Kind::Tiles { items } = rows[there].kind else {
                return None;
            };
            // (the tile of that row under `mid`, else its nearest end)
            let mut best = (items.0, f32::MAX);
            for j in items.0..items.1 {
                let (jx, _, jw, _) = grid.place(j)?;
                if mid >= jx && mid < jx + jw {
                    return Some(j);
                }
                let d = (jx + jw / 2.0 - mid).abs();
                if d < best.1 {
                    best = (j, d);
                }
            }
            Some(best.0)
        }
    }
}
