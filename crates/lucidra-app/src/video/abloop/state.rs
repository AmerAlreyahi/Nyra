// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure state for A-B loop and file loop (`docs/specs/ab-loop.md`).

/// Minimum A–B span (seconds; one frame at 10 fps); shorter spans are refused.
const MIN_SPAN: f64 = 0.1;
/// Margin at the end of the file (seconds) within which setting A is refused (e.g. end card).
// ponytail: a clip shorter than or equal to END_MARGIN (0.1 s) cannot take an A point because
// (d - END_MARGIN).max(0.0) == 0.0; relax or scale the margin if sub-100 ms clips need A-B loop.
const END_MARGIN: f64 = 0.1;

/// Session-only A-B loop points and file-loop toggle for the active video.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct AbLoop {
    /// Loop start (seconds).
    pub a: Option<f64>,
    /// Loop end (seconds); always strictly greater than `a` when set.
    pub b: Option<f64>,
    /// Repeat the current file (`mpv` `loop-file=inf`).
    pub loop_file: bool,
}

impl AbLoop {
    /// Key B / "A-B loop" menu row: first press sets A (refused within the last 0.1 s of the
    /// file), second sets B (swapping if B < A, ignoring if B == A), third clears both. Returns
    /// `true` when the state changed.
    pub fn press_ab(&mut self, position: f64, duration: Option<f64>) -> bool {
        if !position.is_finite() {
            return false;
        }
        let t = position.max(0.0);
        match (self.a, self.b) {
            (None, _) => {
                if duration
                    .is_some_and(|d| d.is_finite() && d > 0.0 && t >= (d - END_MARGIN).max(0.0))
                {
                    return false;
                }
                self.a = Some(t);
                self.b = None;
                true
            }
            (Some(a), None) => {
                if (t - a).abs() + 1e-9 < MIN_SPAN {
                    return false;
                }
                if t < a {
                    self.a = Some(t);
                    self.b = Some(a);
                } else {
                    self.b = Some(t);
                }
                true
            }
            (Some(_), Some(_)) => {
                self.a = None;
                self.b = None;
                true
            }
        }
    }

    /// Clears A and B without changing `loop_file`. Returns `true` if either was set.
    pub fn clear_ab(&mut self) -> bool {
        let had = self.a.is_some() || self.b.is_some();
        self.a = None;
        self.b = None;
        had
    }

    /// Toggles "Loop this video" and returns the new state.
    pub fn toggle_loop(&mut self) -> bool {
        self.loop_file = !self.loop_file;
        self.loop_file
    }

    /// Clears A, B, and `loop_file`. Returns `true` if anything was active.
    pub fn clear_all(&mut self) -> bool {
        let had = self.a.is_some() || self.b.is_some() || self.loop_file;
        *self = AbLoop::default();
        had
    }

    /// Whether at least A is set.
    pub fn has_ab(&self) -> bool {
        self.a.is_some()
    }

    /// Whether both A and B are set (active A-B loop).
    pub fn active(&self) -> bool {
        self.a.is_some() && self.b.is_some()
    }

    /// The scrubber span `(a, b)` in `f32` seconds when A is set.
    pub fn span_f32(&self) -> Option<(f32, Option<f32>)> {
        self.a.map(|a| (a as f32, self.b.map(|b| b as f32)))
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
