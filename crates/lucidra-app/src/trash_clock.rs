// SPDX-License-Identifier: GPL-3.0-or-later
//! The clock the 30-day expiry reads (RC break: a wall clock set forward, by a dead CMOS battery
//! or a slip, must never empty Nyra's Trash at the next sweep). It follows the wall clock but
//! moves forward at most [`MAX_STEP`] between two looks, so a jump of a month is taken in as
//! two days and the clock stays behind the wall by the rest: files are kept longer, never shorter.
//! A real absence is slower to expire too, which only ever keeps a file.
//!
//! The pair (last wall time seen, this clock) is kept in the data folder between runs.
use std::path::Path;

/// (ms) The most one look at the wall clock moves this clock: a normal gap between runs, not a jump.
pub const MAX_STEP: i64 = 2 * lucidra_library::trash::SWEEP_EVERY;

const FILE: &str = "trash_clock";

/// The pair after looking at the wall clock `wall` (unix ms), given the pair of the last look.
/// Without one the clock starts at the wall.
pub fn advance(prev: Option<(i64, i64)>, wall: i64) -> (i64, i64) {
    let Some((last, clock)) = prev else {
        return (wall, wall);
    };
    let step = (wall - last).clamp(0, MAX_STEP);
    (wall, (clock + step).min(wall))
}

/// `now` for the expiry: the clock after this look, kept in `dir` for the next one. A pair that
/// cannot be read starts over at the wall; one that cannot be written is only a lost memory.
pub fn now(dir: &Path, wall: i64) -> i64 {
    let file = dir.join(FILE);
    let prev = std::fs::read_to_string(&file).ok().and_then(|t| {
        let (a, b) = t.trim().split_once(' ')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    });
    let (last, clock) = advance(prev, wall);
    let _ = std::fs::write(&file, format!("{last} {clock}"));
    clock
}

#[cfg(test)]
#[path = "trash_clock_tests.rs"]
mod tests;
