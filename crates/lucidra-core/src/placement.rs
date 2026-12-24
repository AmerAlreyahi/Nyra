// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the library window opens: the remembered rectangle, pulled back onto a screen when it
//! is not fully on one any more (a monitor unplugged, a smaller screen, a resolution change), or
//! on the first run centred on the primary monitor. A pure function of the remembered
//! [`Window`] and the current monitors' work areas, so every case is a unit test.
//!
//! All values are in one desktop space: the logical px the window position is given in
//! (`lucidra_platform::monitors` converts the monitors to it).
use crate::settings::Window;

/// A rectangle (x, y = its top-left corner).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    fn right(&self) -> f32 {
        self.x + self.w
    }

    fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// `inner` lies wholly inside this rectangle.
    pub fn contains(&self, inner: &Rect) -> bool {
        inner.x >= self.x
            && inner.y >= self.y
            && inner.right() <= self.right()
            && inner.bottom() <= self.bottom()
    }

    /// The area both rectangles cover (0 when they do not meet).
    fn overlap(&self, other: &Rect) -> f32 {
        let w = self.right().min(other.right()) - self.x.max(other.x);
        let h = self.bottom().min(other.bottom()) - self.y.max(other.y);
        w.max(0.0) * h.max(0.0)
    }

    /// The squared distance from `p` to the nearest point of this rectangle (0 inside).
    fn distance2(&self, (px, py): (f32, f32)) -> f32 {
        let dx = (self.x - px).max(px - self.right()).max(0.0);
        let dy = (self.y - py).max(py - self.bottom()).max(0.0);
        dx * dx + dy * dy
    }

    fn centre(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// A monitor: its work area (the screen without the taskbar / dock / panels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monitor {
    pub work: Rect,
    /// The whole screen's size.
    pub screen: (f32, f32),
    pub primary: bool,
}

/// Where to open the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub width: f32,
    pub height: f32,
    /// `None`: let the toolkit centre it (no monitor is known: nothing to check against).
    pub at: Option<(f32, f32)>,
    pub maximized: bool,
}

/// The first run's size at most (design review size: 1440 × 900, spec §10).
pub const FIRST_RUN: (f32, f32) = (1440.0, 900.0);
/// The first run's share of the work area at most.
pub const FIRST_RUN_SHARE: f32 = 0.9;

/// Where `saved` opens on `monitors`.
///
/// - No monitor known (the platform cannot list them before the window exists): as remembered,
///   centred by the toolkit when no position is remembered.
/// - No position remembered (first run): centred on the primary monitor's work area at
///   `min(1440 × 900, 90 %)`, or at the remembered size if the user had changed it.
/// - Remembered and wholly inside a work area: as remembered.
/// - Otherwise: moved (and shrunk if it must be) into the work area of the monitor it overlaps
///   most, or the nearest one when it overlaps none.
///
/// A maximised window keeps its normal rectangle the same way, so it maximises on a screen that
/// exists and restores onto it.
pub fn place(saved: &Window, monitors: &[Monitor]) -> Placement {
    let (width, height) = saved.size();
    let maximized = saved.maximized;
    let Some(first) = monitors.first() else {
        return Placement {
            width,
            height,
            at: saved.position().map(|(x, y)| (x as f32, y as f32)),
            maximized,
        };
    };
    let Some((x, y)) = saved.position() else {
        let work = monitors.iter().find(|m| m.primary).unwrap_or(first).work;
        let (w, h) = match (width, height) == Window::DEFAULT {
            // never resized: the first run's size
            true => (
                FIRST_RUN.0.min(work.w * FIRST_RUN_SHARE),
                FIRST_RUN.1.min(work.h * FIRST_RUN_SHARE),
            ),
            false => (width.min(work.w), height.min(work.h)),
        };
        let (w, h) = (w.round(), h.round());
        return Placement {
            width: w,
            height: h,
            at: Some((
                (work.x + (work.w - w) / 2.0).round(),
                (work.y + (work.h - h) / 2.0).round(),
            )),
            maximized,
        };
    };
    let rect = Rect::new(x as f32, y as f32, width, height);
    if monitors.iter().any(|m| m.work.contains(&rect)) {
        return Placement {
            width,
            height,
            at: Some((rect.x, rect.y)),
            maximized,
        };
    }
    let work = nearest(&rect, monitors);
    let (w, h) = (width.min(work.w), height.min(work.h));
    Placement {
        width: w,
        height: h,
        at: Some((
            rect.x.clamp(work.x, work.right() - w),
            rect.y.clamp(work.y, work.bottom() - h),
        )),
        maximized,
    }
}

impl Placement {
    /// The monitor it opens on (`None`: none is known).
    pub fn monitor<'a>(&self, monitors: &'a [Monitor]) -> Option<&'a Monitor> {
        let (x, y) = self.at?;
        monitors.first()?;
        let work = nearest(&Rect::new(x, y, self.width, self.height), monitors);
        monitors.iter().find(|m| m.work == work)
    }

    /// The size the window has once it is open: a maximised one fills its screen.
    pub fn opens_at(&self, monitors: &[Monitor]) -> (f32, f32) {
        match self.monitor(monitors) {
            Some(m) if self.maximized => (m.work.w, m.work.h),
            _ => (self.width, self.height),
        }
    }
}

/// The work area `rect` overlaps most; when it overlaps none, the one nearest its centre.
fn nearest(rect: &Rect, monitors: &[Monitor]) -> Rect {
    let by_overlap = monitors
        .iter()
        .map(|m| (m.work.overlap(rect), m.work))
        .filter(|(area, _)| *area > 0.0)
        .max_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, work)) = by_overlap {
        return work;
    }
    let centre = rect.centre();
    monitors
        .iter()
        .map(|m| m.work)
        .min_by(|a, b| a.distance2(centre).total_cmp(&b.distance2(centre)))
        .expect("at least one monitor")
}

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;
