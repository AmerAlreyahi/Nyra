//! NYRA: the window is not seen before it has something to show.
//!
//! Windows shows a new window at once, filled with the system's blank colour (white under a light
//! theme) until the first frame arrives; and `winit` shows and hides a maximised one while it makes
//! it. So the window is made plain, cloaked (DWM keeps it off the screen while it is a visible window
//! to everything else: it is laid out, painted and presented to as usual), maximised under the cloak,
//! and uncloaked once a frame of it has been presented.
//!
//! An app that opens a document may ask to wait a little longer, for the frame with the document in
//! it: [`hold`] before it runs, [`ready`] when it draws it.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

static HOLD_MS: AtomicU32 = AtomicU32::new(0);
static READY: AtomicBool = AtomicBool::new(false);

/// The first window may wait for [`ready`], at most this long after its first frame.
pub fn hold(at_most: Duration) {
    HOLD_MS.store(
        u32::try_from(at_most.as_millis()).unwrap_or(u32::MAX),
        Ordering::Relaxed,
    );
}

/// What the window waits for is in the frame being drawn.
pub fn ready() {
    READY.store(true, Ordering::Relaxed);
}

/// Where a cloaked window is on its way to the screen.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Nothing worth showing presented yet; the first frame came at the instant, if one did.
    Waiting(Option<Instant>),
    /// A frame worth showing was handed over. The next one waits for it: then it is on the screen's
    /// side, and the window can be seen.
    Presented,
}

impl Step {
    /// A frame was presented at `now`: the step after it, `None` when the window may be seen.
    fn next(self, now: Instant, ready: bool, hold: Duration) -> Option<Step> {
        match self {
            Step::Waiting(first) => {
                let first = first.unwrap_or(now);
                Some(if ready || now.duration_since(first) >= hold {
                    Step::Presented
                } else {
                    Step::Waiting(Some(first))
                })
            }
            Step::Presented => None,
        }
    }
}

/// A cloaked window. Dropping it uncloaks (an error on the way never leaves a window unseen).
#[derive(Debug)]
pub(crate) struct Veil {
    #[cfg(windows)]
    window: isize,
    step: Step,
}

impl Veil {
    /// Cloaks `window`; `None` where there is nothing to do (another system, or it was refused).
    pub(crate) fn over(window: &winit::window::Window) -> Option<Veil> {
        #[cfg(windows)]
        {
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
                return None;
            };
            let window = handle.hwnd.get();
            dwm::cloak(window, true).then_some(Veil {
                window,
                step: Step::Waiting(None),
            })
        }
        #[cfg(not(windows))]
        {
            let _ = window;
            None
        }
    }

    /// A frame of the window was presented: `false` when it is on the screen now and the veil is to
    /// be dropped; until then another frame is wanted.
    pub(crate) fn presented(&mut self) -> bool {
        let hold = Duration::from_millis(HOLD_MS.load(Ordering::Relaxed).into());
        match self
            .step
            .next(Instant::now(), READY.load(Ordering::Relaxed), hold)
        {
            Some(step) => {
                self.step = step;
                true
            }
            None => false,
        }
    }
}

#[cfg(windows)]
impl Drop for Veil {
    fn drop(&mut self) {
        dwm::settled();
        let _ = dwm::cloak(self.window, false);
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod dwm {
    const DWMWA_CLOAK: u32 = 13;

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            window: isize,
            attribute: u32,
            value: *const core::ffi::c_void,
            size: u32,
        ) -> i32;
        fn DwmFlush() -> i32;
    }

    pub(super) fn cloak(window: isize, on: bool) -> bool {
        let on = i32::from(on);
        // SAFETY: the attribute takes a BOOL, read during the call; a window that is gone is an
        // error code.
        unsafe { DwmSetWindowAttribute(window, DWMWA_CLOAK, (&raw const on).cast(), 4) >= 0 }
    }

    /// Waits for the desktop's next composition (one screen refresh), so the frames handed over are
    /// in it.
    pub(super) fn settled() {
        // SAFETY: no arguments; without composition it returns an error at once.
        let _ = unsafe { DwmFlush() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seen_only_after_a_frame_worth_showing_and_never_later_than_the_hold() {
        let t = Instant::now();
        let ms = Duration::from_millis;
        let start = Step::Waiting(None);
        // no document: the first frame, then one more behind it
        assert_eq!(start.next(t, false, ms(0)), Some(Step::Presented));
        assert_eq!(Step::Presented.next(t, false, ms(0)), None);
        // a document: frames without it wait...
        let waiting = start.next(t, false, ms(400)).unwrap();
        assert_eq!(waiting, Step::Waiting(Some(t)));
        assert_eq!(waiting.next(t + ms(399), false, ms(400)), Some(waiting));
        // ...the one with it does not, nor one past the hold
        assert_eq!(waiting.next(t + ms(50), true, ms(400)), Some(Step::Presented));
        assert_eq!(waiting.next(t + ms(400), false, ms(400)), Some(Step::Presented));
    }
}
