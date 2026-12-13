// SPDX-License-Identifier: GPL-3.0-or-later
//! Idle warm-up of the one GPU cost the first photo would otherwise pay (docs/specs/first-open.md,
//! AC-FO-2, docs/perf.md "First open"): the glass pipeline (its shaders compiled, its pipelines
//! created) is made on the first glass primitive, which without this is the frame in which the
//! first photo appears. A moment after the window is up and the library has drawn, one empty
//! glass primitive is drawn for a few frames in the library (nothing shows), and the adapter
//! probe the glass needs starts. Nothing of this runs before then (cold start is untouched), it
//! runs once, and it asks for nothing again (idle CPU stays 0).
use std::time::Duration;

use iced::Task;

pub use lucidra_kit::motion::{WARM_AFTER as AFTER, WARM_HOLD as HOLD, WARM_PROBE as PROBE};

/// What the warm-up is doing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Waiting,
    /// The adapter probe runs; the verdict is read at `Step::Draw`.
    Probing,
    /// The empty glass primitive is in the library's view.
    Drawing,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Start,
    Draw,
    End,
}

/// `step` after `wait`, once (a thread that sleeps, not a timer that repeats).
pub fn later(wait: Duration, step: Step) -> Task<Step> {
    Task::perform(
        crate::jobs::blocking("lucidra-menu-job", move || std::thread::sleep(wait)),
        move |_| step,
    )
}

/// The warm-up's state and what each step does. `busy`: the Viewer (or anything else that makes
/// the pipeline itself) is up, so there is nothing to warm.
#[derive(Debug, Default)]
pub struct Warm {
    pub phase: Phase,
}

impl Warm {
    /// The glass is drawn (enabled, hardware wgpu not ruled out, pipeline not made yet).
    fn wanted() -> bool {
        // (the CPU renderer draws no glass: its probe would be a wgpu instance for nothing)
        lucidra_kit::glass::enabled()
            && lucidra_kit::glass::support().is_none()
            && std::env::var("ICED_BACKEND").as_deref() != Ok("tiny-skia")
    }

    pub fn step(&mut self, step: Step, busy: bool) -> Task<Step> {
        match (step, self.phase) {
            (Step::Start, Phase::Waiting) if !busy && Self::wanted() => {
                // (starts the probe on its own thread; the answer is read at `Draw`)
                let _ = lucidra_kit::glass::software_adapter();
                self.phase = Phase::Probing;
                crate::trace::warm("adapter probe started");
                later(PROBE, Step::Draw)
            }
            (Step::End, Phase::Drawing) => {
                // (the primitive was drawn: the pipeline exists now)
                crate::trace::pipeline("idle");
                self.phase = Phase::Done;
                Task::none()
            }
            (Step::Draw, Phase::Probing)
                if !busy && Self::wanted() && !lucidra_kit::glass::software_adapter() =>
            {
                self.phase = Phase::Drawing;
                crate::trace::warm("drawing the empty glass primitive");
                later(HOLD, Step::End)
            }
            (Step::Start | Step::Draw | Step::End, _) => {
                if self.phase != Phase::Done {
                    crate::trace::warm(
                        "skipped (viewer up, glass off, already made, or a software adapter)",
                    );
                }
                self.phase = Phase::Done;
                Task::none()
            }
        }
    }

    /// The empty glass primitive belongs in this frame.
    pub fn drawing(&self) -> bool {
        self.phase == Phase::Drawing
    }
}
