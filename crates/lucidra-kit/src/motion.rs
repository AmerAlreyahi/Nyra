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

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

// Lucidra (owner decision 2026-12-12, `docs/specs/motion-lively.md`): lively and springy everywhere.
// Entries are springs with a small overshoot (<= 6 %, `ZETA`), exits are shorter and never
// overshoot, a retarget keeps the position and the velocity. `docs/design/motion.md` is the one
// table; every row is one constant here and nothing else in the app defines a timing
// (`lucidra-app/tests/motion_guard.rs`). Reduced motion = every motion instant.

// --- Press and hover (`Press`, `Lift`) ---
/// A press shrinks to `PRESS_SCALE` in 90 ms and springs back in 220 ms.
pub const PRESS_IN: Duration = Duration::from_millis(90);
pub const PRESS_OUT: Duration = Duration::from_millis(220);
pub const PRESS_SCALE: f32 = 0.96;
/// Hover: in and out 160 ms; lifts 2 px (tiles 4 px), tiles and cards scale 1.02.
pub const HOVER: Duration = Duration::from_millis(160);
pub const HOVER_LIFT: f32 = 2.0;
pub const HOVER_LIFT_TILE: f32 = 4.0;
pub const HOVER_SCALE_TILE: f32 = 1.02;
// --- Screens, dialogs, menus, popovers, panels ---
/// A screen switch (`Switch`): 280 ms spring in, 160 ms out, sliding `PAGE_SHIFT` px and fading.
pub const PAGE_OPEN: Duration = Duration::from_millis(280);
pub const PAGE_CLOSE: Duration = Duration::from_millis(160);
pub const PAGE_SHIFT: f32 = 24.0;
/// A dialog (`DIALOG`): scale 0.9 -> 1, rises 12 px, the dim fades with it.
pub const DIALOG_OPEN: Duration = Duration::from_millis(300);
pub const DIALOG_CLOSE: Duration = Duration::from_millis(160);
/// A menu or drop-down (`MENU`): scale 0.92 -> 1 from its anchor corner, rises 6 px.
pub const OPEN: Duration = Duration::from_millis(220);
pub const CLOSE: Duration = Duration::from_millis(120);
/// A submenu: slides 8 px from its parent and fades.
pub const SUBMENU_OPEN: Duration = Duration::from_millis(180);
pub const SUBMENU_CLOSE: Duration = Duration::from_millis(100);
/// A popover or tooltip: fades and rises 6 px from its anchor.
pub const POPOVER_OPEN: Duration = Duration::from_millis(180);
pub const POPOVER_CLOSE: Duration = Duration::from_millis(100);
/// A side panel (info, up next, queue) slides in from its edge; the content beside it follows
/// with `Expand`. (Part A: the floating panel's slide is `PANEL_SHIFT` px with a fade.)
pub const PANEL_OPEN: Duration = Duration::from_millis(300);
pub const PANEL_CLOSE: Duration = Duration::from_millis(200);
pub const PANEL_SHIFT: f32 = 32.0;
// --- Size, morph, slide, stagger, list ---
/// Animated size (`Expand`): sidebar, groups, error details, controls card.
pub const EXPAND_OPEN: Duration = Duration::from_millis(300);
pub const EXPAND_CLOSE: Duration = Duration::from_millis(240);
/// A rect turning into another (`Morph`): grid tile -> viewer, mini player <-> stage.
pub const HERO_OPEN: Duration = Duration::from_millis(340);
pub const HERO_CLOSE: Duration = Duration::from_millis(280);
/// Next / previous photo or video: the new one slides `SLIDE_SHIFT` px over the old, fading.
pub const SLIDE: Duration = Duration::from_millis(260);
pub const SLIDE_SHIFT: f32 = 40.0;
/// `Stagger`: 30 ms per item, at most 12 items (<= 360 ms); items enter scale 0.9, 10 px, fade.
pub const STAGGER_STEP: Duration = Duration::from_millis(30);
pub const STAGGER_MAX: u32 = 12;
/// Queue / list rows moving to new places; removed rows collapse.
pub const LIST_OPEN: Duration = Duration::from_millis(240);
pub const LIST_CLOSE: Duration = Duration::from_millis(160);
/// The toast pill (Undo, Copied, resume): rises 12 px and fades.
pub const TOAST: Duration = Duration::from_millis(280);
pub const TOAST_CLOSE: Duration = Duration::from_millis(160);
pub const TOAST_RISE: f32 = 12.0;
// --- Values and colours ---
/// A value gliding (`Glide`): toggle knobs, segmented thumb, indicators, slider handle.
pub const GLIDE: Duration = Duration::from_millis(260);
/// Old content fading to new (`Crossfade`): art, text, slideshow, theme, placeholder -> photo.
pub const CROSSFADE: Duration = Duration::from_millis(250);

/// How long the old frame of a look change may take to arrive and still be shown (a later one
/// is dropped: the change stays instant, never a late jump back to the old look).
pub const CROSSFADE_LATE: Duration = Duration::from_millis(50);
/// The bar's body swapped in place (viewer <-> selection bar).
pub const MORPH: Duration = Duration::from_millis(200);
/// A thumbnail arriving in the grid.
pub const THUMB_IN: Duration = Duration::from_millis(160);
/// Media chrome appearing and hiding after its idle time (+ `CHROME_SHIFT` px slide of the bars).
pub const CHROME_IN: Duration = Duration::from_millis(180);
pub const CHROME_OUT: Duration = Duration::from_millis(220);
// ponytail: the media chrome only fades (one faded layer); the 8 px slide of the bars is a token
// (`CHROME_ENTER`) nobody applies yet; apply it when the chrome is rebuilt as top and bottom bars.
pub const CHROME_SHIFT: f32 = 8.0;
/// A zoom step (wheel, +/-, double-click, menu choices) glides.
pub const ZOOM: Duration = Duration::from_millis(240);
/// A dragged widget let go settles into its corner; picked up it scales to `DRAG_SCALE`.
pub const DOCK: Duration = Duration::from_millis(340);
/// The floating player picked up by a drag grows by this much (a spring, `DOCK`'s pace).
pub const PICK_UP: f32 = 1.04;
pub const DRAG_SCALE: f32 = 1.04;
/// How near a dragged widget may come to the screen's left, right and top
/// edges, and to its bottom (the taskbar strip), design 3.4.
pub const DRAG_EDGE: f32 = 6.0;
pub const DRAG_EDGE_BOTTOM: f32 = 54.0;
/// A widget's scale when closed (menus: it grows to 1 as it opens).
pub const OPEN_SCALE: f32 = 0.92;
/// The logo spinner's one turn (linear: the only steady motion).
pub const SPIN: Duration = Duration::from_millis(1200);
/// The floating scrollbar stays after the last scroll, then fades.
pub const SCROLLBAR_HOLD: Duration = Duration::from_millis(900);
pub const SCROLLBAR_FADE: Duration = Duration::from_millis(300);

// --- Behaviour timers (not animations, but time the user feels: defined once, here) ---
/// Media chrome hides after this long without the pointer or a key (viewer, player).
pub const IDLE: Duration = Duration::from_millis(2000);
/// The idle warm-up of the glass pipeline starts this long after the window opened (the library has
/// drawn its first screen; a one-shot wait, not a poll), reads the adapter probe `WARM_PROBE` later
/// and keeps its empty primitive in the view for `WARM_HOLD` (a frame or two).
pub const WARM_AFTER: Duration = Duration::from_millis(1500);
pub const WARM_PROBE: Duration = Duration::from_millis(400);
pub const WARM_HOLD: Duration = Duration::from_millis(150);
/// Two clicks this close are a double click.
pub const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// A toast (resume, Copied, Undo) stays this long.
pub const TOAST_FOR: Duration = Duration::from_secs(4);
/// A found setting stays marked this long before the mark fades.
pub const MARK: Duration = Duration::from_millis(1500);
/// Type-ahead in a menu: letters typed within this time make one word.
pub const TYPED_FOR: Duration = Duration::from_millis(600);
/// The resume card counts down this long before it plays on.
pub const RESUME_AFTER: Duration = Duration::from_secs(8);
/// The "Copied" note stays this long.
pub const COPIED_FOR: Duration = Duration::from_millis(1500);
/// The viewer's note (zoom level, rotation) stays this long.
pub const NOTE_FOR: Duration = Duration::from_millis(2000);
/// The volume indicator stays this long after the last wheel notch.
pub const VOLUME_NOTE_FOR: Duration = Duration::from_millis(1200);
/// A tooltip waits this long under a resting pointer (AC-UXF-7).
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
/// Files dropped within this time are one batch.
pub const DROP_BATCH: Duration = Duration::from_millis(600);
/// The CPU renderer shows a video frame at most this often.
pub const CPU_FRAME_EVERY: Duration = Duration::from_millis(80);

/// Damping of every entering spring: overshoot exp(-pi z / sqrt(1 - z^2)) = 4.6 % (<= 6 %).
pub const ZETA: f32 = 0.7;

/// What a thing moves by as it enters: it starts `scale` (about its anchor) and `dx`/`dy` px
/// away from its place and comes to rest. Exits are opacity only (no overshoot to undo).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Enter {
    pub scale: f32,
    pub dx: f32,
    pub dy: f32,
}

impl Enter {
    pub const NONE: Enter = Enter {
        scale: 1.0,
        dx: 0.0,
        dy: 0.0,
    };
    pub const fn rise(scale: f32, dy: f32) -> Enter {
        Enter { scale, dx: 0.0, dy }
    }
}
pub const DIALOG_ENTER: Enter = Enter::rise(0.9, 12.0);
pub const MENU_ENTER: Enter = Enter::rise(OPEN_SCALE, 6.0);
pub const SUBMENU_ENTER: Enter = Enter {
    scale: 1.0,
    dx: 8.0,
    dy: 0.0,
};
pub const POPOVER_ENTER: Enter = Enter::rise(1.0, 6.0);
pub const PANEL_ENTER: Enter = Enter {
    scale: 1.0,
    dx: PANEL_SHIFT,
    dy: 0.0,
};
pub const TOAST_ENTER: Enter = Enter::rise(1.0, TOAST_RISE);
pub const STAGGER_ENTER: Enter = Enter::rise(0.9, 10.0);
/// A viewer or player opening over the library (`HERO`): it grows from 0.94 about the window centre.
// ponytail: not yet a Morph from the tile's own rect (the grid does not report it); the tile
// rect arrives with the hero rework, and the page leaves at once (no exit copy).
pub const HERO_ENTER: Enter = Enter::rise(0.94, 0.0);
pub const CHROME_ENTER: Enter = Enter::rise(1.0, CHROME_SHIFT);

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

/// How one way of a motion goes: its length and its shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    pub len: Duration,
    pub shape: Shape,
}

/// A spring of damping ratio `z` (< 1 overshoots a little; >= 1 never crosses its target), or a
/// bezier ease (a fade that must not move past its end).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Spring(f32),
    Ease(Curve),
}

impl Move {
    /// An entering spring (`ZETA`), settled by `len`.
    pub const fn spring(len: Duration) -> Move {
        Move {
            len,
            shape: Shape::Spring(ZETA),
        }
    }
    /// A leaving spring: critically damped, never past its target, settled by `len`.
    pub const fn exit(len: Duration) -> Move {
        Move {
            len,
            shape: Shape::Spring(1.0),
        }
    }
    pub const fn ease(len: Duration, curve: Curve) -> Move {
        Move {
            len,
            shape: Shape::Ease(curve),
        }
    }
    /// The natural frequency that has the spring settled (under 1 %) at `len`.
    fn omega(self, zeta: f32) -> f32 {
        let t = self.len.as_secs_f32();
        if zeta >= 1.0 {
            7.0 / t
        } else {
            5.0 / (zeta * t)
        }
    }
}

/// How a thing opens and closes: each way's move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    pub open: Move,
    pub close: Move,
}

impl Pace {
    /// Springs in over `open`, out over `close`.
    pub const fn springs(open: Duration, close: Duration) -> Pace {
        Pace {
            open: Move::spring(open),
            close: Move::exit(close),
        }
    }
}

/// Menus and drop-downs (`MENU`): 220 ms spring in, 120 ms out.
pub const WIDGET: Pace = Pace::springs(OPEN, CLOSE);
/// Dialogs (and the dim behind them): 300 ms spring in, 160 ms out.
pub const DIALOG: Pace = Pace::springs(DIALOG_OPEN, DIALOG_CLOSE);
/// Submenus: 180 ms spring in, 100 ms out.
pub const SUBMENU: Pace = Pace::springs(SUBMENU_OPEN, SUBMENU_CLOSE);
/// Popovers and tooltips: 180 ms in, 100 ms out.
pub const POPOVER: Pace = Pace::springs(POPOVER_OPEN, POPOVER_CLOSE);
/// Side panels: 300 ms spring in, 200 ms out.
pub const PANEL: Pace = Pace::springs(PANEL_OPEN, PANEL_CLOSE);
/// Screen switches: 280 ms spring in, 160 ms out.
pub const PAGE: Pace = Pace::springs(PAGE_OPEN, PAGE_CLOSE);
/// Animated size: 300 ms spring, 240 ms out.
pub const EXPAND: Pace = Pace::springs(EXPAND_OPEN, EXPAND_CLOSE);
/// Hero morphs: 340 ms spring, 280 ms out.
pub const HERO: Pace = Pace::springs(HERO_OPEN, HERO_CLOSE);
/// List rows: 240 ms spring, 160 ms out.
pub const LIST: Pace = Pace::springs(LIST_OPEN, LIST_CLOSE);
/// Next / previous: 260 ms spring (the old one leaves on the same).
pub const SLIDE_PACE: Pace = Pace::springs(SLIDE, SLIDE);
/// Hover (160 ms both ways) and press (90 ms in, 220 ms spring back).
pub const HOVER_PACE: Pace = Pace::springs(HOVER, HOVER);
pub const PRESS: Pace = Pace {
    open: Move::exit(PRESS_IN),
    close: Move::spring(PRESS_OUT),
};
/// Media chrome: 180 ms in, 220 ms out after its idle time (eased: a fade that never overshoots).
pub const CHROME: Pace = Pace {
    open: Move::ease(CHROME_IN, Curve::Soft),
    close: Move::ease(CHROME_OUT, Curve::EXIT),
};
/// The toast pill: 280 ms spring in, 160 ms out.
pub const TOAST_PACE: Pace = Pace::springs(TOAST, TOAST_CLOSE);
/// A thumbnail arriving: 160 ms eased fade-in (never moves, never overshoots).
pub const THUMB: Pace = Pace {
    open: Move::ease(THUMB_IN, Curve::Soft),
    close: Move::ease(THUMB_IN, Curve::EXIT),
};
/// A crossfade (old content to new): 250 ms, eased.
pub const CROSSFADE_PACE: Pace = Pace {
    open: Move::ease(CROSSFADE, Curve::Soft),
    close: Move::ease(CROSSFADE, Curve::Soft),
};

/// One value moving to a target by a `Move`, from the position **and velocity** it has when
/// retargeted (no jump when it turns mid-way). Pure in time (`at(now)`: never a step per frame),
/// `Copy`, no allocation. `ZETA` springs overshoot <= 6 %; exit springs never cross the target;
/// instant under reduced motion and when its length is zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    mv: Move,
    from: f32,
    v0: f32,
    to: f32,
    start: Instant,
    /// `reduce_gen` when it began: a spring older than the last reduction is at rest.
    born: u32,
}

impl Spring {
    /// At rest on `value`.
    pub fn at_rest(value: f32, now: Instant) -> Spring {
        Spring {
            mv: Move::spring(Duration::ZERO),
            from: value,
            v0: 0.0,
            to: value,
            start: now,
            born: reduce_gen(),
        }
    }

    /// Where it is going.
    pub fn target(&self) -> f32 {
        self.to
    }

    /// Turns toward `to` by `mv` from where it is and how fast it goes at `now`; `false` (and
    /// nothing changes) when it was going there already.
    pub fn retarget(&mut self, to: f32, mv: Move, now: Instant) -> bool {
        if self.to == to {
            return false;
        }
        // (reduced motion jumps: the move is not stored, or turning it off again would revive it)
        if reduced() {
            self.jump(to, now);
            return true;
        }
        let (from, v0) = self.state(now);
        *self = Spring {
            mv,
            from,
            v0,
            to,
            start: now,
            born: reduce_gen(),
        };
        true
    }

    /// Jumps to `value` at once, at rest.
    pub fn jump(&mut self, value: f32, now: Instant) {
        *self = Spring::at_rest(value, now);
    }

    /// The value at `now` (a spring may be past its target for a moment).
    pub fn at(&self, now: Instant) -> f32 {
        self.state(now).0
    }

    /// Its speed at `now` (per second).
    pub fn velocity(&self, now: Instant) -> f32 {
        self.state(now).1
    }

    /// Still moving at `now`.
    pub fn moving(&self, now: Instant) -> bool {
        !self.settled(now)
    }

    fn settled(&self, now: Instant) -> bool {
        reduced()
            || self.born != reduce_gen()
            || self.mv.len.is_zero()
            || (self.from == self.to && self.v0 == 0.0)
            || now.saturating_duration_since(self.start) >= self.mv.len
    }

    /// (position, velocity) at `now`: the closed-form solution of the damped oscillator.
    fn state(&self, now: Instant) -> (f32, f32) {
        if self.settled(now) {
            return (self.to, 0.0);
        }
        let t = now.saturating_duration_since(self.start).as_secs_f32();
        let e0 = self.from - self.to;
        match self.mv.shape {
            Shape::Ease(curve) => (
                self.from + (self.to - self.from) * curve.ease(t / self.mv.len.as_secs_f32()),
                0.0,
            ),
            Shape::Spring(z) => {
                let z = z.max(0.05);
                let w = self.mv.omega(z);
                let v0 = self.v0;
                // (the error to the target and its speed)
                let (e, ev) = if z >= 1.0 {
                    let b = v0 + w * e0;
                    let k = (-w * t).exp();
                    let e = k * (e0 + b * t);
                    // an exit never crosses its target
                    if e0 == 0.0 || e * e0 < 0.0 {
                        return (self.to, 0.0);
                    }
                    (e, k * (v0 - w * b * t))
                } else {
                    let sigma = z * w;
                    let wd = w * (1.0 - z * z).sqrt();
                    let k = (-sigma * t).exp();
                    let (s, c) = (wd * t).sin_cos();
                    (
                        k * (e0 * c + (v0 + sigma * e0) / wd * s),
                        k * (v0 * c - (sigma * v0 + w * w * e0) / wd * s),
                    )
                };
                // The exponential is still ~0.7 % of the way at `len`: a 1000 px move would pop
                // 7 px at the end. The last fifth of the length takes the rest of the error to
                // nothing with a smoothstep (position and speed continuous, 0 at `len`).
                let (win, dwin) = settle_window(t, self.mv.len.as_secs_f32());
                (self.to + e * win, ev * win + e * dwin)
            }
        }
    }
}

/// The last fifth of a move's length: (1 until 0.8 of it, then a smoothstep down to 0 at the
/// end, its slope per second).
fn settle_window(t: f32, len: f32) -> (f32, f32) {
    let x = ((t / len - 0.8) / 0.2).clamp(0.0, 1.0);
    match x {
        0.0 => (1.0, 0.0),
        _ => (
            1.0 - x * x * (3.0 - 2.0 * x),
            -6.0 * x * (1.0 - x) / (0.2 * len),
        ),
    }
}

/// A thing opening or closing by `Pace`: 0 = closed .. 1 = open, from wherever it was when it
/// turned (a close during the opening goes back from there with its velocity, no jump). `at` may
/// pass 1 a little as a spring settles (scale and offsets use that); `alpha` never does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shown {
    pace: Pace,
    open: bool,
    spring: Spring,
}

impl Shown {
    /// Starting to open at `now`, from closed.
    pub fn opening(pace: Pace, now: Instant) -> Shown {
        let mut s = Shown::at_rest(pace, false, now);
        s.open(now);
        s
    }

    /// At rest at `now`: open (`open`) or closed, nothing moving.
    pub fn at_rest(pace: Pace, open: bool, now: Instant) -> Shown {
        Shown {
            pace,
            open,
            spring: Spring::at_rest(if open { 1.0 } else { 0.0 }, now),
        }
    }

    /// Its timing.
    pub fn pace(&self) -> Pace {
        self.pace
    }

    /// Starting to close at `now`, from open.
    pub fn closing(pace: Pace, now: Instant) -> Shown {
        let mut shown = Shown::at_rest(pace, true, now);
        shown.close(now);
        shown
    }

    /// Turns to close at `now` (nothing if closing already).
    pub fn close(&mut self, now: Instant) {
        if self.open {
            self.open = false;
            self.spring.retarget(0.0, self.pace.close, now);
        }
    }

    /// Turns to open at `now`, from where it is (nothing if opening already).
    pub fn open(&mut self, now: Instant) {
        if !self.open {
            self.open = true;
            self.spring.retarget(1.0, self.pace.open, now);
        }
    }

    /// Opening (or open), not closing.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// How open it is at `now`: 0..1, past 1 by at most 6 % while an entering spring settles.
    pub fn at(&self, now: Instant) -> f32 {
        self.spring.at(now)
    }

    /// Its opacity at `now` (`at`, held to 0..1).
    pub fn alpha(&self, now: Instant) -> f32 {
        self.at(now).clamp(0.0, 1.0)
    }

    /// Still moving at `now` (the frame clock is wanted until it isn't).
    pub fn moving(&self, now: Instant) -> bool {
        self.spring.moving(now)
    }

    /// `px` toward its place while it comes in (0 once in, and on the way out: exits are
    /// opacity only); negative while a spring is past its place.
    pub fn rest(&self, now: Instant, px: f32) -> f32 {
        match self.open {
            true => (1.0 - self.at(now)) * px,
            false => 0.0,
        }
    }

    /// What `enter` asks of the drawing at `now`: its (scale, dx, dy), 1 / 0 / 0 at rest.
    pub fn pose(&self, now: Instant, enter: Enter) -> (f32, f32, f32) {
        (
            1.0 - self.rest(now, 1.0 - enter.scale),
            self.rest(now, enter.dx),
            self.rest(now, enter.dy),
        )
    }
}

/// Something that may still be moving at `now` (every motion widget's state).
pub trait Moving {
    fn moving(&self, now: Instant) -> bool;
}

impl Moving for Spring {
    fn moving(&self, now: Instant) -> bool {
        Spring::moving(self, now)
    }
}

impl Moving for Shown {
    fn moving(&self, now: Instant) -> bool {
        Shown::moving(self, now)
    }
}

/// One of `things` moves at `now`: the shared frame clock is wanted (only then: idle CPU 0).
pub fn any_moving(now: Instant, things: &[&dyn Moving]) -> bool {
    things.iter().any(|t| t.moving(now))
}

/// `a` to `b` by `k` (0 = `a`, 1 = `b`; past it for a spring's overshoot): the one place that
/// mixes two visual values by an animation's progress.
pub fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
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
    /// Tests: how many times this thread's reduction came on (`REDUCE_GEN`'s counterpart).
    static TEST_GEN: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// How many times reduced motion has come on. A spring remembers the count it began at and is
/// at rest once it changed: reduction stops what is in flight for good (breaker B3: `settled`
/// reads `reduced()` live, so turning it off again revived the motions it had stopped).
static REDUCE_GEN: AtomicU32 = AtomicU32::new(0);

fn reduce_gen() -> u32 {
    // (the kit's own tests see this thread's only, like `reduced`)
    #[cfg(test)]
    return TEST_GEN.get();
    #[cfg(all(feature = "testing", not(test)))]
    return TEST_GEN
        .get()
        .wrapping_add(REDUCE_GEN.load(Ordering::Relaxed));
    #[cfg(not(any(test, feature = "testing")))]
    REDUCE_GEN.load(Ordering::Relaxed)
}

/// Tests: the OS setting as `reduced` for this thread.
#[cfg(any(test, feature = "testing"))]
pub fn set_reduced(reduced: bool) {
    if reduced && !TEST_REDUCED.replace(true) {
        TEST_GEN.set(TEST_GEN.get().wrapping_add(1));
    }
    TEST_REDUCED.set(reduced);
}

/// Lucidra: the user's own "Reduce motion" (Settings › Appearance), on top of the OS's.
static USER_REDUCED: AtomicBool = AtomicBool::new(false);

/// Lucidra: the user asks for reduced motion (or stops asking); the OS's setting still counts.
pub fn prefer_reduced(on: bool) {
    if USER_REDUCED.swap(on, Ordering::Relaxed) != on && on {
        REDUCE_GEN.fetch_add(1, Ordering::Relaxed);
    }
}

/// Reads the OS's animation setting again (when the overlay or a window opens).
pub fn refresh() {
    let off = !os_animates();
    if REDUCED.swap(off, Ordering::Relaxed) != off && off {
        REDUCE_GEN.fetch_add(1, Ordering::Relaxed);
    }
}

/// How far round a spinner is `elapsed` after it began (0..1, linear, endless: `SPIN` a turn).
pub fn spin(elapsed: Duration) -> f32 {
    (elapsed.as_secs_f32() / SPIN.as_secs_f32()).fract()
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

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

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
        assert!(Curve::In.ease(0.3) < 0.2);
        assert!((Curve::Ease.ease(0.5) - 0.78).abs() < 0.02);
    }

    /// AC-ML-1: the tokens are `docs/design/motion.md`'s table (owner decision 2026-12-12): the
    /// numbers, every exit shorter than its entry, the stagger inside 360 ms, every entering
    /// move a spring of `ZETA`, every exit one that never crosses.
    #[test]
    fn ac_ml_1_the_tokens_are_the_table() {
        let n = |d: Duration| d.as_millis();
        assert_eq!(
            [
                n(PRESS_IN),
                n(PRESS_OUT),
                n(HOVER),
                n(PAGE_OPEN),
                n(PAGE_CLOSE),
                n(DIALOG_OPEN),
                n(DIALOG_CLOSE),
                n(OPEN),
                n(CLOSE),
                n(SUBMENU_OPEN),
                n(SUBMENU_CLOSE),
                n(POPOVER_OPEN),
                n(POPOVER_CLOSE),
                n(PANEL_OPEN),
                n(PANEL_CLOSE),
                n(EXPAND_OPEN),
                n(EXPAND_CLOSE),
                n(HERO_OPEN),
                n(HERO_CLOSE),
                n(SLIDE),
                n(STAGGER_STEP),
                n(LIST_OPEN),
                n(LIST_CLOSE),
                n(TOAST),
                n(TOAST_CLOSE),
                n(GLIDE),
                n(CROSSFADE),
                n(CHROME_IN),
                n(CHROME_OUT),
                n(DOCK),
            ],
            [
                90, 220, 160, 280, 160, 300, 160, 220, 120, 180, 100, 180, 100, 300, 200, 300, 240,
                340, 280, 260, 30, 240, 160, 280, 160, 260, 250, 180, 220, 340
            ]
        );
        assert_eq!(
            (
                PRESS_SCALE,
                DIALOG_ENTER.scale,
                MENU_ENTER.scale,
                DRAG_SCALE
            ),
            (0.96, 0.9, 0.92, 1.04)
        );
        assert_eq!(
            (
                DIALOG_ENTER.dy,
                MENU_ENTER.dy,
                SUBMENU_ENTER.dx,
                TOAST_ENTER.dy
            ),
            (12.0, 6.0, 8.0, 12.0)
        );
        assert_eq!(
            (HOVER_LIFT, HOVER_LIFT_TILE, HOVER_SCALE_TILE),
            (2.0, 4.0, 1.02)
        );
        assert_eq!(
            (PAGE_SHIFT, SLIDE_SHIFT, STAGGER_ENTER.dy),
            (24.0, 40.0, 10.0)
        );
        assert!(STAGGER_STEP * STAGGER_MAX <= Duration::from_millis(360));
        for pace in [
            WIDGET, DIALOG, SUBMENU, POPOVER, PANEL, PAGE, EXPAND, HERO, LIST, TOAST_PACE,
        ] {
            assert_eq!(pace.open.shape, Shape::Spring(ZETA), "{pace:?}");
            assert_eq!(
                pace.close.shape,
                Shape::Spring(1.0),
                "exits do not overshoot"
            );
            assert!(
                pace.close.len < pace.open.len,
                "{pace:?}: leave faster than you arrive"
            );
        }
        assert!(
            CHROME.close.len > CHROME.open.len,
            "chrome fades out after its idle time"
        );
        assert_eq!(
            (IDLE, DOUBLE_CLICK, TOAST_FOR, MARK, TYPED_FOR),
            (
                Duration::from_millis(2000),
                Duration::from_millis(400),
                Duration::from_secs(4),
                Duration::from_millis(1500),
                Duration::from_millis(600)
            )
        );
    }

    /// AC-ML-1: an entering spring overshoots a little (more than 0, at most 6 %) and is exactly
    /// at its target by its length, from either direction; it never goes the wrong way first.
    #[test]
    fn ac_ml_1_a_spring_overshoots_at_most_six_percent_and_settles_on_time() {
        let t0 = Instant::now();
        for len in [100u64, 180, 300, 340] {
            let mut s = Spring::at_rest(0.0, t0);
            s.retarget(1.0, Move::spring(Duration::from_millis(len)), t0);
            let peak = (0..=len).map(|t| s.at(ms(t0, t))).fold(0.0f32, f32::max);
            assert!(peak > 1.01 && peak <= 1.06, "{len} ms: peak {peak}");
            assert!(
                (0..=len).all(|t| s.at(ms(t0, t)) >= 0.0),
                "never backwards first"
            );
            assert_eq!(s.at(ms(t0, len)), 1.0);
            assert!(s.moving(ms(t0, len - 1)) && !s.moving(ms(t0, len)));
            // downward (a scale 1 -> 0.9): the mirror image
            let mut d = Spring::at_rest(1.0, t0);
            d.retarget(0.0, Move::spring(Duration::from_millis(len)), t0);
            let low = (0..=len).map(|t| d.at(ms(t0, t))).fold(0.0f32, f32::min);
            assert!((-0.06..-0.01).contains(&low), "{len} ms: low {low}");
        }
    }

    /// AC-ML-1: retargeting mid-way keeps the position AND the velocity: no jump when the target
    /// flips (the spring goes on from where it is at the speed it has).
    #[test]
    fn ac_ml_1_a_retarget_keeps_position_and_velocity() {
        let t0 = Instant::now();
        let mut s = Spring::at_rest(0.0, t0);
        s.retarget(1.0, Move::spring(Duration::from_millis(300)), t0);
        for at in [30u64, 80, 140, 220] {
            let mut r = s;
            let now = ms(t0, at);
            let (p, v) = (r.at(now), r.velocity(now));
            assert!(v.abs() > 0.1, "moving at {at} ms: {v}");
            assert!(r.retarget(0.0, Move::exit(Duration::from_millis(160)), now));
            assert!((r.at(now) - p).abs() < 1e-5, "no jump at {at} ms");
            assert!((r.velocity(now) - v).abs() < 1e-3, "same speed at {at} ms");
            // and it is continuous right after (1 ms later is one velocity step away)
            let step = (r.at(ms(t0, at + 1)) - p).abs();
            assert!(step <= v.abs() * 0.001 + 5e-3, "{at} ms: step {step}");
        }
        // the same target: nothing happens
        let mut same = s;
        assert!(!same.retarget(1.0, Move::exit(Duration::from_millis(50)), ms(t0, 10)));
        assert_eq!(same, s);
    }

    /// AC-ML-1: an exit never overshoots, even from the top of an entering spring's overshoot or
    /// with its velocity pointing past the target.
    /// AC-ML-1 (review 7): a spring ends without a pop: the last millisecond moves a 1000 px
    /// Morph or a 300 px Expand by under half a pixel, entering or leaving (the exponential used
    /// to be cut at 0.7 %, 7 px on 1000 px), and nothing in the move leaves its envelope.
    #[test]
    fn ac_ml_1_a_spring_settles_to_sub_pixel_before_it_ends() {
        let t0 = Instant::now();
        for (px, len, mv) in [
            (1000.0, 340, Move::exit(Duration::from_millis(340))),
            (1000.0, 340, Move::spring(Duration::from_millis(340))),
            (300.0, 240, Move::exit(Duration::from_millis(240))),
            (300.0, 300, Move::spring(Duration::from_millis(300))),
        ] {
            let mut s = Spring::at_rest(0.0, t0);
            s.retarget(px, mv, t0);
            let last = s.at(t0 + Duration::from_millis(len - 1));
            assert!((px - last).abs() < 0.5, "{px} px / {len} ms: {last}");
            assert_eq!(s.at(t0 + Duration::from_millis(len)), px);
            // and no step of one frame (4 ms) is a pop anywhere near the end
            let step = (len - 20..len)
                .map(|t| {
                    (s.at(t0 + Duration::from_millis(t + 1)) - s.at(t0 + Duration::from_millis(t)))
                        .abs()
                })
                .fold(0.0f32, f32::max);
            assert!(step < 0.01 * px, "{px} px: a step of {step}");
        }
    }

    /// A damping ratio of 0 or less (a typo in a token) is not a NaN on screen.
    #[test]
    fn ac_ml_1_a_bad_damping_ratio_is_not_nan() {
        let t0 = Instant::now();
        for z in [0.0, -1.0, f32::MIN_POSITIVE] {
            let mut s = Spring::at_rest(0.0, t0);
            let mv = Move {
                len: Duration::from_millis(200),
                shape: Shape::Spring(z),
            };
            s.retarget(1.0, mv, t0);
            assert!((0..=200).all(|t| s.at(t0 + Duration::from_millis(t)).is_finite()));
        }
    }

    #[test]
    fn ac_ml_1_an_exit_never_overshoots() {
        let t0 = Instant::now();
        let exit = Move::exit(Duration::from_millis(160));
        let mut s = Spring::at_rest(1.0, t0);
        s.retarget(0.0, exit, t0);
        let mut last = 1.0;
        for t in 0..=160 {
            let v = s.at(ms(t0, t));
            assert!((0.0..=1.0).contains(&v) && v <= last + 1e-6, "{t} ms: {v}");
            last = v;
        }
        assert_eq!(s.at(ms(t0, 160)), 0.0);
        // opened (peak overshoot ~120 ms in), then closed at every moment of the opening
        let mut open = Spring::at_rest(0.0, t0);
        open.retarget(1.0, Move::spring(Duration::from_millis(300)), t0);
        for at in (0..300).step_by(7) {
            let mut c = open;
            let now = ms(t0, at);
            c.retarget(0.0, exit, now);
            for t in at..=at + 160 {
                let v = c.at(ms(t0, t));
                // (never below its target; its first moments carry the velocity it had)
                assert!((0.0..=1.1).contains(&v), "closed at {at} ms, {t}: {v}");
            }
        }
    }

    /// Progress is the time since the start, whatever the frames: one slow frame lands where
    /// the clock is (no jump past it, no lag behind).
    #[test]
    fn a_spring_follows_the_clock_not_the_frames() {
        let t0 = Instant::now();
        let mut s = Spring::at_rest(0.0, t0);
        s.retarget(1.0, Move::spring(Duration::from_millis(300)), t0);
        let smooth = (0..=6).map(|i| s.at(ms(t0, i * 16))).next_back().unwrap();
        assert!((smooth - s.at(ms(t0, 96))).abs() < 1e-6);
        assert_eq!(s.at(ms(t0, 5000)), 1.0);
        assert_eq!(
            s.at(t0 - Duration::from_millis(5)),
            0.0,
            "a time before the start"
        );
    }

    /// Open: spring to 1; a close half-way turns back from where it is (no jump) and is gone
    /// by its length; alpha never leaves 0..1 though the spring does.
    #[test]
    fn shown_opens_and_closes_from_where_it_is() {
        let t0 = Instant::now();
        let mut s = Shown::opening(WIDGET, t0);
        assert_eq!(s.at(t0), 0.0);
        assert!(s.at(ms(t0, 100)) > 0.5 && s.moving(ms(t0, 100)));
        assert!((0..=220).any(|t| s.at(ms(t0, t)) > 1.0), "overshoots");
        assert!((0..=220).all(|t| s.alpha(ms(t0, t)) <= 1.0), "alpha never");
        assert_eq!(s.at(ms(t0, 220)), 1.0);
        assert!(!s.moving(ms(t0, 220)));
        let mid = s.at(ms(t0, 60));
        s.close(ms(t0, 60));
        assert!((s.at(ms(t0, 60)) - mid).abs() < 1e-5, "no jump");
        assert!(s.at(ms(t0, 120)) < mid && s.moving(ms(t0, 120)));
        assert_eq!(s.at(ms(t0, 180)), 0.0);
        assert!(!s.moving(ms(t0, 180)));
        s.close(ms(t0, 300)); // closing already: nothing
        assert_eq!(s.at(ms(t0, 300)), 0.0);
        let c = Shown::closing(WIDGET, t0);
        assert_eq!(c.at(t0), 1.0);
        assert_eq!(c.at(ms(t0, 120)), 0.0);
        let mut c = Shown::closing(WIDGET, t0);
        let mid = c.at(ms(t0, 60));
        c.open(ms(t0, 60));
        assert!(
            c.is_open() && (c.at(ms(t0, 60)) - mid).abs() < 1e-5,
            "no jump"
        );
        assert_eq!(c.at(ms(t0, 500)), 1.0);
    }

    /// AC-ML-1: the entering pose: dialog scale 0.9 / 12 px at the start, 1 / 0 once in, and
    /// opacity only on the way out.
    #[test]
    fn ac_ml_1_the_enter_pose_goes_from_its_start_to_rest() {
        let t0 = Instant::now();
        let s = Shown::opening(DIALOG, t0);
        assert_eq!(s.pose(t0, DIALOG_ENTER), (0.9, 0.0, 12.0));
        assert_eq!(s.pose(ms(t0, 300), DIALOG_ENTER), (1.0, 0.0, 0.0));
        let c = Shown::closing(DIALOG, t0);
        assert_eq!(c.pose(ms(t0, 50), DIALOG_ENTER), (1.0, 0.0, 0.0));
    }

    /// AC-ML-8: the OS asks for no animation: every motion is there at once.
    #[test]
    fn ac_ml_8_reduced_motion_is_instant() {
        let t0 = Instant::now();
        set_reduced(true);
        let s = Shown::opening(WIDGET, t0);
        assert_eq!((s.at(t0), s.moving(t0)), (1.0, false));
        assert_eq!(s.pose(t0, MENU_ENTER), (1.0, 0.0, 0.0));
        let mut c = s;
        c.close(t0);
        assert_eq!((c.at(t0), c.moving(t0)), (0.0, false));
        let mut sp = Spring::at_rest(0.0, t0);
        sp.retarget(5.0, Move::spring(GLIDE), t0);
        assert_eq!(
            (sp.at(t0), sp.velocity(t0), sp.moving(t0)),
            (5.0, 0.0, false)
        );
        set_reduced(false);
        assert_eq!(Shown::opening(WIDGET, t0).at(t0), 0.0);
        // (break B5: a move set while reduced stays where it jumped when reduction is turned off)
        assert_eq!((sp.at(t0), sp.moving(t0)), (5.0, false), "not revived");
    }

    /// AC-ML-8 (breaker B3): a spring that reduced motion stopped stays stopped when reduction
    /// goes off again; one begun after it moves normally.
    #[test]
    fn ac_ml_8_a_motion_reduce_stopped_is_not_revived() {
        set_reduced(false);
        let t0 = Instant::now();
        let mut sp = Spring::at_rest(0.0, t0);
        sp.retarget(5.0, Move::spring(GLIDE), t0);
        assert!(sp.moving(t0), "in flight");
        set_reduced(true);
        assert!(!sp.moving(t0));
        set_reduced(false);
        assert_eq!((sp.at(t0), sp.moving(t0)), (5.0, false), "not revived");
        sp.retarget(0.0, Move::spring(GLIDE), t0);
        assert!(sp.moving(t0), "a motion begun after it moves");
    }

    /// AC-ML-7: nothing moves at rest, so the shared clock is not wanted.
    #[test]
    fn ac_ml_7_at_rest_nothing_is_moving() {
        let t0 = Instant::now();
        let rest = Shown::at_rest(DIALOG, false, t0);
        let sp = Spring::at_rest(3.0, t0);
        assert!(!any_moving(t0, &[&rest, &sp]));
        let go = Shown::opening(DIALOG, t0);
        assert!(any_moving(t0, &[&rest, &go, &sp]));
        assert!(!any_moving(ms(t0, 400), &[&rest, &go, &sp]));
    }
}
