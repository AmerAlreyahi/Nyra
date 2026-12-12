// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/motion.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! Widget motion, one place for every animation: the overlay's opening, the
//! bar's glide and its turn into the editing toolbar, a snapped selection's
//! morph, a window's or a widget's open and close (`Shown`), the toast's fade
//! and rise. The durations and curves are the new design's
//! (`core/motion.js`, DESIGN_BEHAVIOR 1.5 and 12), always by the time since
//! the motion began (never a step per frame, so a slow frame shows the motion
//! further on, it never jumps nor slows it down). With the OS's animations
//! off (Windows "Show animations"), every motion is instant.
//!
//! Cost: the CPU renderer has no alpha for a group of widgets, and a fade of
//! anything big redraws all of it every frame. So a whole window fades by
//! its opacity (the OS composites it: `windows::opacity`), and widgets inside
//! the overlay move (rise, glide, scale) and redraw only round themselves.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

// Lucidra (owner-approved 2026-12-07, `docs/design/motion.md`): soft, short, no bounce. Every UI
// transition 100-200 ms, entries on `Curve::Soft`, exits ~25-30 % shorter on `Curve::EXIT`,
// transforms at most 4 px or a 0.98 scale. Reduced motion = every duration 0.

/// A menu, drop-down or widget opening (`MENU`: opacity, scale 0.98 -> 1 from its anchor).
pub const OPEN: Duration = Duration::from_millis(140);
/// A dialog opening (`DIALOG`: confirm, shortcut sheet, Settings; the dim with it).
pub const DIALOG_OPEN: Duration = Duration::from_millis(180);
/// A menu closing (opacity only, `Curve::EXIT`); a dialog closing.
pub const CLOSE: Duration = Duration::from_millis(100);
pub const DIALOG_CLOSE: Duration = Duration::from_millis(130);
/// A submenu opening and closing (opacity only).
pub const SUBMENU_OPEN: Duration = Duration::from_millis(120);
pub const SUBMENU_CLOSE: Duration = Duration::from_millis(80);
/// The bar's body swapped in place (actions <-> editor, viewer <-> selection bar): a crossfade.
pub const MORPH: Duration = Duration::from_millis(160);
/// Something gliding to a new place (a segment thumb, the rail bubble, scroll-to-date).
pub const GLIDE: Duration = Duration::from_millis(180);
/// A dragged widget let go: it settles into its place (`SETTLE`).
pub const DOCK: Duration = Duration::from_millis(200);
/// The toast pill showing (opacity and `TOAST_RISE` px) and hiding (opacity only).
pub const TOAST: Duration = Duration::from_millis(180);
pub const TOAST_CLOSE: Duration = Duration::from_millis(130);
pub const TOAST_RISE: f32 = 4.0;
/// Media chrome appearing, and hiding after its idle time (opacity only).
pub const CHROME_IN: Duration = Duration::from_millis(150);
pub const CHROME_OUT: Duration = Duration::from_millis(180);
/// A zoom step (wheel, +/-, double-click), the slideshow's crossfade, a thumbnail arriving.
pub const ZOOM: Duration = Duration::from_millis(160);
pub const CROSSFADE: Duration = Duration::from_millis(200);
pub const THUMB_IN: Duration = Duration::from_millis(120);
/// A widget's scale when closed (it grows to 1 as it opens).
pub const OPEN_SCALE: f32 = 0.98;
/// A dragged widget, picked up (1.01); back to 1 on release.
pub const DRAG_SCALE: f32 = 1.01;
/// How near a dragged widget may come to the screen's left, right and top
/// edges, and to its bottom (the taskbar strip), design 3.4.
pub const DRAG_EDGE: f32 = 6.0;
pub const DRAG_EDGE_BOTTOM: f32 = 54.0;

/// A side panel (info panel, playlist) coming in from its end edge: `PANEL_SHIFT` px and a fade,
/// in with `Curve::Soft`, out with `Curve::EXIT`; never a full-width slide; reduced motion = none.
pub const PANEL_OPEN: Duration = Duration::from_millis(200);
pub const PANEL_CLOSE: Duration = Duration::from_millis(150);
pub const PANEL_SHIFT: f32 = 4.0;
/// How far a popover, dialog or toast rises as it opens (px).
pub const RISE: f32 = 4.0;

/// The design's easing curves (cubic Béziers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    /// Lucidra's one entry curve, cubic-bezier(0.2, 0, 0, 1): a calm start and a long, soft
    /// landing (`docs/design/motion.md` §2). Every enter, glide and settle.
    Soft,
    /// Expo-out (open, page rise): a fast start, a soft landing.
    Out,
    /// Standard-out (glide, dock, drawer, card).
    Standard,
    /// Ease-in (close): a soft start, a quick leave.
    In,
    /// The plain ease (the toast's fade and rise).
    Ease,
    /// `animate-pulse`'s in-out (the setup's logo while installing).
    Pulse,
}

impl Curve {
    /// Every exit: cubic-bezier(0.4, 0, 1, 1), the kit's ease-in.
    pub const EXIT: Curve = Curve::In;

    /// The control points of its cubic Bézier (x1, y1, x2, y2).
    fn points(self) -> [f32; 4] {
        match self {
            Curve::Soft => [0.2, 0.0, 0.0, 1.0],
            Curve::Out => [0.16, 1.0, 0.3, 1.0],
            Curve::Standard => [0.22, 1.0, 0.36, 1.0],
            Curve::In => [0.4, 0.0, 1.0, 1.0],
            Curve::Ease => [0.4, 0.0, 0.2, 1.0],
            Curve::Pulse => [0.4, 0.0, 0.6, 1.0],
        }
    }

    /// `t` (0..1 of the time) eased: 0..1 of the way, never past it.
    pub fn ease(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        if t == 0.0 || t == 1.0 {
            return t;
        }
        let [x1, y1, x2, y2] = self.points();
        let at = |a: f32, b: f32, s: f32| {
            let u = 1.0 - s;
            3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
        };
        // the curve's parameter where its x is t (x rises with s: bisect)
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            match at(x1, x2, mid) < t {
                true => lo = mid,
                false => hi = mid,
            }
        }
        at(y1, y2, (lo + hi) / 2.0).clamp(0.0, 1.0)
    }
}

/// How a thing opens and closes: each way's length and curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    pub open: (Duration, Curve),
    pub close: (Duration, Curve),
}

/// Menus and widgets: 140 ms soft in, 100 ms out.
pub const WIDGET: Pace = Pace {
    open: (OPEN, Curve::Soft),
    close: (CLOSE, Curve::EXIT),
};
/// Dialogs (and the dim behind them): 180 ms soft in, 130 ms out.
pub const DIALOG: Pace = Pace {
    open: (DIALOG_OPEN, Curve::Soft),
    close: (DIALOG_CLOSE, Curve::EXIT),
};
/// Submenus: 120 ms soft in, 80 ms out, opacity only.
pub const SUBMENU: Pace = Pace {
    open: (SUBMENU_OPEN, Curve::Soft),
    close: (SUBMENU_CLOSE, Curve::EXIT),
};
/// Side panels: 200 ms soft in, 150 ms out.
pub const PANEL: Pace = Pace {
    open: (PANEL_OPEN, Curve::Soft),
    close: (PANEL_CLOSE, Curve::EXIT),
};
/// Media chrome (and the floating player's widget): 150 ms soft in, 180 ms out after its idle
/// time (`CHROME_IN` / `CHROME_OUT`; opacity only).
pub const CHROME: Pace = Pace {
    open: (CHROME_IN, Curve::Soft),
    close: (CHROME_OUT, Curve::EXIT),
};
/// The toast pill: 180 ms soft in, 130 ms out.
pub const TOAST_PACE: Pace = Pace {
    open: (TOAST, Curve::Soft),
    close: (TOAST_CLOSE, Curve::EXIT),
};

/// A thing opening or closing by `Pace`: 0 = closed .. 1 = open (its
/// opacity), from wherever it was when it turned (a close during the opening
/// goes back from there, no jump).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shown {
    pace: Pace,
    open: bool,
    from: f32,
    start: Instant,
}

impl Shown {
    /// Starting to open at `now`, from closed.
    pub fn opening(pace: Pace, now: Instant) -> Shown {
        Shown {
            pace,
            open: true,
            from: 0.0,
            start: now,
        }
    }

    /// At rest at `now`: open (`open`) or closed, nothing moving.
    pub fn at_rest(pace: Pace, open: bool, now: Instant) -> Shown {
        Shown {
            pace,
            open,
            from: if open { 1.0 } else { 0.0 },
            start: now,
        }
    }

    /// Its timing.
    pub fn pace(&self) -> Pace {
        self.pace
    }

    /// Starting to close at `now`, from open.
    pub fn closing(pace: Pace, now: Instant) -> Shown {
        let mut shown = Shown {
            pace,
            open: true,
            from: 1.0,
            start: now,
        };
        shown.close(now);
        shown
    }

    /// Turns to close at `now` (nothing if closing already).
    pub fn close(&mut self, now: Instant) {
        if self.open {
            *self = Shown {
                open: false,
                from: self.at(now),
                start: now,
                ..*self
            };
        }
    }

    /// Turns to open at `now`, from where it is (nothing if opening already).
    pub fn open(&mut self, now: Instant) {
        if !self.open {
            *self = Shown {
                open: true,
                from: self.at(now),
                start: now,
                ..*self
            };
        }
    }

    /// Opening (or open), not closing.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// How open it is at `now` (0..1, eased).
    pub fn at(&self, now: Instant) -> f32 {
        let (length, curve) = match self.open {
            true => self.pace.open,
            false => self.pace.close,
        };
        let to = if self.open { 1.0 } else { 0.0 };
        self.from + (to - self.from) * progress(self.start, now, length, curve)
    }

    /// Still moving at `now` (a window's fade steps on until it isn't).
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub fn moving(&self, now: Instant) -> bool {
        let to = if self.open { 1.0 } else { 0.0 };
        self.at(now) != to
    }
}

/// The frame clock's beat: 16 ms (62.5 a second; the frame budget, #23).
pub const FRAME: Duration = Duration::from_millis(16);

/// One message per `FRAME` (its time) while subscribed: the clock every motion
/// on the overlay steps by. A thread ticks on deadlines; a tick the app is
/// still busy with is dropped (no backlog). Not iced's `window::frames`:
/// with no vsync on the CPU renderer every message redraws at once, so those
/// came as fast as a frame could be drawn (500 a second for a small motion,
/// a core busy for nothing).
pub fn frames() -> iced::Subscription<Instant> {
    iced::Subscription::run(|| ticks(FRAME))
}

/// The slow beat of a timer on screen (a recording's `00:12`, a thumbnail's 8 s).
pub const BEAT: Duration = Duration::from_millis(250);

/// One message per `BEAT` while subscribed (`frames`, slower).
pub fn beats() -> iced::Subscription<Instant> {
    iced::Subscription::run(|| ticks(BEAT))
}

fn ticks(period: Duration) -> impl iced::futures::Stream<Item = Instant> {
    iced::stream::channel(1, async move |mut out| {
        std::thread::spawn(move || {
            let mut next = Instant::now();
            loop {
                next += period;
                let now = Instant::now();
                match next.checked_duration_since(now) {
                    Some(wait) => std::thread::sleep(wait),
                    None => next = now, // behind: start again from now
                }
                // the subscription ended (nothing moves): the clock stops
                if out
                    .try_send(Instant::now())
                    .is_err_and(|e| e.is_disconnected())
                {
                    return;
                }
            }
        });
        std::future::pending::<()>().await;
    })
}

/// The OS asks for no animations (read by `refresh`).
static REDUCED: AtomicBool = AtomicBool::new(false);

#[cfg(any(test, feature = "testing"))]
thread_local! {
    /// Tests: this thread's "Show animations" (CI runners turn it off).
    static TEST_REDUCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Tests: the OS setting as `reduced` for this thread.
#[cfg(any(test, feature = "testing"))]
pub fn set_reduced(reduced: bool) {
    TEST_REDUCED.set(reduced);
}

/// Lucidra: the user's own "Reduce motion" (Settings › Appearance), on top of the OS's.
static USER_REDUCED: AtomicBool = AtomicBool::new(false);

/// Lucidra: the user asks for reduced motion (or stops asking); the OS's setting still counts.
pub fn prefer_reduced(on: bool) {
    USER_REDUCED.store(on, Ordering::Relaxed);
}

/// Reads the OS's animation setting again (when the overlay or a window opens).
pub fn refresh() {
    REDUCED.store(!os_animates(), Ordering::Relaxed);
}

/// The OS or the user asks for no animations: motions are instant.
pub fn reduced() -> bool {
    #[cfg(test)]
    return TEST_REDUCED.get();
    // (the app's tests, and crates that take the kit with `testing`: this thread's setting, the
    // OS's and the user's own)
    #[cfg(all(feature = "testing", not(test)))]
    return TEST_REDUCED.get()
        || REDUCED.load(Ordering::Relaxed)
        || USER_REDUCED.load(Ordering::Relaxed);
    #[cfg(not(any(test, feature = "testing")))]
    (REDUCED.load(Ordering::Relaxed) || USER_REDUCED.load(Ordering::Relaxed))
}

/// How much of a motion `length` long begun at `start` is done at `now`
/// (0..1 of the time, linear; 1 at once when motion is reduced).
pub fn done(start: Instant, now: Instant, length: Duration) -> f32 {
    if reduced() || length.is_zero() {
        return 1.0;
    }
    (now.saturating_duration_since(start).as_secs_f32() / length.as_secs_f32()).min(1.0)
}

/// How far a motion `length` long begun at `start` is at `now` (0..1, `curve`).
pub fn progress(start: Instant, now: Instant, length: Duration, curve: Curve) -> f32 {
    curve.ease(done(start, now, length))
}

/// The OS's "show animations" setting (Windows); elsewhere motion is on.
#[cfg(windows)]
fn os_animates() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut on = windows::core::BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL into `on`.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut on as *mut windows::core::BOOL as *mut std::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || on.as_bool()
}

#[cfg(not(windows))]
fn os_animates() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every curve starts at 0, ends at 1 and only ever goes forward; the
    /// outs are ahead of the clock (fast start), ease-in behind it.
    #[test]
    fn curves_are_monotonic_and_bounded() {
        for curve in [
            Curve::Soft,
            Curve::Out,
            Curve::Standard,
            Curve::In,
            Curve::Ease,
        ] {
            let mut last = 0.0;
            for i in 0..=100 {
                let v = curve.ease(i as f32 / 100.0);
                assert!((0.0..=1.0).contains(&v) && v >= last, "{curve:?} at {i}");
                last = v;
            }
            assert_eq!((curve.ease(0.0), curve.ease(1.0)), (0.0, 1.0));
        }
        assert!(Curve::Out.ease(0.3) > 0.8);
        assert!(Curve::Standard.ease(0.3) > 0.6);
        assert!(Curve::In.ease(0.3) < 0.2);
        // cubic-bezier(0.4, 0, 0.2, 1) at half time (CSS: 0.78)
        assert!((Curve::Ease.ease(0.5) - 0.78).abs() < 0.02);
    }

    /// AC-POLISH-10: the tokens are `docs/design/motion.md`'s (owner-approved 2026-12-07): every
    /// duration at most 200 ms, exits shorter than their entries, transforms at most 4 px or a
    /// 0.98 scale, every entry on `Soft` and every exit on `EXIT`, and no curve overshoots.
    #[test]
    fn ac_polish_10_the_tokens_are_soft_and_short() {
        let ms = |d: Duration| d.as_millis();
        assert_eq!(
            [
                ms(OPEN),
                ms(DIALOG_OPEN),
                ms(CLOSE),
                ms(DIALOG_CLOSE),
                ms(MORPH),
                ms(GLIDE),
                ms(DOCK),
                ms(TOAST),
                ms(TOAST_CLOSE),
                ms(PANEL_OPEN),
                ms(PANEL_CLOSE),
            ],
            [140, 180, 100, 130, 160, 180, 200, 180, 130, 200, 150]
        );
        let all = [
            OPEN,
            DIALOG_OPEN,
            CLOSE,
            DIALOG_CLOSE,
            SUBMENU_OPEN,
            SUBMENU_CLOSE,
            MORPH,
            GLIDE,
            DOCK,
            TOAST,
            TOAST_CLOSE,
            CHROME_IN,
            CHROME_OUT,
            ZOOM,
            CROSSFADE,
            THUMB_IN,
            PANEL_OPEN,
            PANEL_CLOSE,
        ];
        assert!(all.iter().all(|d| ms(*d) <= 200), "{all:?}");
        for pace in [WIDGET, DIALOG, SUBMENU, PANEL, TOAST_PACE] {
            assert_eq!(pace.open.1, Curve::Soft);
            assert_eq!(pace.close.1, Curve::EXIT);
            assert!(
                pace.close.0 < pace.open.0,
                "{pace:?}: leave faster than you arrive"
            );
        }
        assert!(SUBMENU_CLOSE < SUBMENU_OPEN);
        // AC-MR-7: the six newer uses (dialog 180/130, submenu 120/80, morph 160, zoom 160,
        // crossfade 200, thumbnail 120) are the approved numbers, on `Soft`, and the zoom's
        // retargeting curve is the same one
        assert_eq!(
            [
                ms(SUBMENU_OPEN),
                ms(SUBMENU_CLOSE),
                ms(ZOOM),
                ms(CROSSFADE),
                ms(THUMB_IN)
            ],
            [120, 80, 160, 200, 120]
        );
        assert_eq!(DIALOG.open.0, DIALOG_OPEN);
        for px in [RISE, TOAST_RISE, PANEL_SHIFT] {
            assert!(px <= 4.0);
        }
        const { assert!(OPEN_SCALE >= 0.98 && DRAG_SCALE <= 1.01) };
        // Soft: a calm start, a long landing, never past 1
        assert!(Curve::Soft.ease(0.1) < 0.2 && Curve::Soft.ease(0.5) > 0.8);
        for i in 0..=1000 {
            let v = Curve::Soft.ease(i as f32 / 1000.0);
            assert!((0.0..=1.0).contains(&v));
        }
    }

    /// Progress is the time since the start, whatever the frames: one slow
    /// frame lands where the clock is (no jump past it, no lag behind), and
    /// it is done exactly at its length.
    #[test]
    fn progress_follows_the_clock_not_the_frames() {
        let t0 = Instant::now();
        let at = |ms| progress(t0, t0 + Duration::from_millis(ms), GLIDE, Curve::Out);
        // 60 fps or one 100 ms frame: the same place at 100 ms
        let smooth = (0..=6).map(|i| at(i * 16)).next_back().unwrap();
        assert!((smooth - at(96)).abs() < 1e-6);
        assert!(at(100) > at(96) && at(100) < 1.0);
        assert_eq!(at(200), 1.0);
        assert_eq!(at(5000), 1.0);
        assert_eq!(done(t0, t0 - Duration::from_millis(5), GLIDE), 0.0);
    }

    /// Open: 140 ms soft to 1; a close half-way turns back from where it is
    /// (no jump) and is gone 100 ms later.
    #[test]
    fn shown_opens_and_closes_from_where_it_is() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut s = Shown::opening(WIDGET, t0);
        assert_eq!(s.at(t0), 0.0);
        assert!(s.at(ms(50)) > 0.5 && s.moving(ms(50)), "eased out");
        assert_eq!(s.at(ms(140)), 1.0);
        assert!(!s.moving(ms(140)));
        let mid = s.at(ms(60));
        s.close(ms(60));
        assert_eq!(s.at(ms(60)), mid, "no jump");
        assert!(s.at(ms(100)) < mid && s.moving(ms(100)));
        assert_eq!(s.at(ms(160)), 0.0);
        assert!(!s.moving(ms(160)));
        s.close(ms(300)); // closing already: nothing
        assert_eq!(s.at(ms(300)), 0.0);
        // a close from open: 100 ms on the exit curve
        let c = Shown::closing(WIDGET, t0);
        assert_eq!(c.at(t0), 1.0);
        assert!(c.at(ms(30)) > 0.8, "soft start");
        assert_eq!(c.at(ms(100)), 0.0);
        // opened again while closing: from where it is
        let mut c = Shown::closing(WIDGET, t0);
        let mid = c.at(ms(75));
        c.open(ms(75));
        assert!(c.is_open() && c.at(ms(75)) == mid, "no jump");
        assert_eq!(c.at(ms(300)), 1.0);
    }

    /// The OS asks for no animation: every motion is there at once.
    #[test]
    fn reduced_motion_is_instant() {
        let t0 = Instant::now();
        set_reduced(true);
        let s = Shown::opening(WIDGET, t0);
        assert_eq!((s.at(t0), s.moving(t0)), (1.0, false));
        assert_eq!(progress(t0, t0, DOCK, Curve::Standard), 1.0);
        let mut c = s;
        c.close(t0);
        assert_eq!((c.at(t0), c.moving(t0)), (0.0, false));
        set_reduced(false);
        assert_eq!(Shown::opening(WIDGET, t0).at(t0), 0.0);
    }
}
