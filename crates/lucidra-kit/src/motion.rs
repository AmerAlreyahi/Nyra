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

// Lucidra (owner decision 2026-12-15, `docs/specs/calm-hover.md`, reversing the 2026-12-12 "lively
// and springy" one): calm, no bounce. Every spring is critically damped (`ZETA` = 1), so nothing
// goes past its target; exits are shorter; a retarget keeps the position and the velocity. `docs/design/motion.md` is the one
// table; every row is one constant here and nothing else in the app defines a timing
// (`lucidra-app/tests/motion_guard.rs`). Reduced motion = every motion instant.

// --- Hover (`Reactive`) ---
/// Nothing moves on hover or press (owner 2026-12-15); only a media tile's picture, inside its
/// still frame, zooms to `HOVER_ZOOM` over `HOVER`, eased out (no overshoot).
pub const HOVER: Duration = Duration::from_millis(200);
pub const HOVER_ZOOM: f32 = 1.03;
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
/// The floating player leaving: long enough, and even enough, to be seen as a fade (owner
/// 2027-01-01; the toast's 160 ms spring is mostly gone after two frames).
pub const FLOAT_CLOSE: Duration = Duration::from_millis(260);
// --- Values and colours ---
/// A value gliding (`Glide`): toggle knobs, segmented thumb, indicators, slider handle.
pub const GLIDE: Duration = Duration::from_millis(260);
/// Old content fading to new (`Crossfade`): art, text, slideshow, theme, placeholder -> photo.
pub const CROSSFADE: Duration = Duration::from_millis(250);

/// How long the old frame of a look change may take to arrive and still be shown (a later one
/// is dropped: the change stays instant, never a late jump back to the old look).
pub const CROSSFADE_LATE: Duration = Duration::from_millis(50);
/// A thumbnail arriving in the grid.
pub const THUMB_IN: Duration = Duration::from_millis(160);
/// Media chrome appearing and hiding after its idle time (+ `CHROME_SHIFT` px slide of the bars).
pub const CHROME_IN: Duration = Duration::from_millis(180);
pub const CHROME_OUT: Duration = Duration::from_millis(220);
pub const CHROME_SHIFT: f32 = 8.0;
/// A zoom step (wheel, +/-, double-click, menu choices) glides.
pub const ZOOM: Duration = Duration::from_millis(240);
/// A dragged widget let go settles into its corner; picked up it scales to `DRAG_SCALE`.
pub const VIDEO_SIZE_LEN: Duration = Duration::from_millis(320);
pub const DOCK: Duration = Duration::from_millis(340);
/// The floating player picked up by a drag grows by this much (a spring, `DOCK`'s pace).
pub const PICK_UP: f32 = 1.04;
pub const DRAG_SCALE: f32 = 1.04;
/// A widget's scale when closed (menus: it grows to 1 as it opens).
pub const OPEN_SCALE: f32 = 0.92;
/// The logo spinner's one pulse (opacity, a sine ease).
pub const SPIN: Duration = Duration::from_millis(1200);
/// The floating scrollbar stays after the last scroll, then fades.
pub const SCROLLBAR_HOLD: Duration = Duration::from_millis(900);
pub const SCROLLBAR_FADE: Duration = Duration::from_millis(300);

// --- The sidebar's card <-> rail (`EXPAND`): what shows in which part of its openness
/// (0 = rail, 1 = card). Words fade out before the width reaches them; counts and the storage
/// figures, at the line's end, sooner; what only the rail has (its rules, the storage glyph)
/// comes in as the words go.
pub const SIDE_WORDS: (f32, f32) = (0.6, 1.0);
pub const SIDE_COUNTS: (f32, f32) = (0.75, 1.0);
pub const SIDE_RAIL: (f32, f32) = (0.0, 0.5);
/// The storage glyph takes over from the figures: it starts before the rules, so the box it
/// sits in is not left empty between the two.
pub const SIDE_GLYPH: (f32, f32) = (0.25, 0.75);

// --- Behaviour timers (not animations, but time the user feels: defined once, here) ---
/// Media chrome hides after this long without the pointer or a key (viewer, player).
pub const IDLE: Duration = Duration::from_millis(2000);
/// A film that waits for its data shows the loading sign after this long (a normal open or seek is
/// over by then).
pub const WAIT_SHOWN: Duration = Duration::from_millis(500);
/// The window opened with a photo or a film waits, unseen, at most this long after its first frame
/// for the picture: longer, and it shows its dark stage first.
pub const OPEN_HOLD: Duration = Duration::from_millis(400);
/// A new window reports the size it keeps within this (one that opens maximised is small first).
pub const OPEN_SETTLES: Duration = Duration::from_secs(1);
/// Two position reports of a playing film are about a second apart: the same place twice, at
/// least this far apart, is a stall (not a report sent again by a seek).
pub const STUCK_AFTER: Duration = Duration::from_millis(700);
/// The motion clock is taken for stopped when its last frame is this old (a minimised window
/// draws none): an event's time is then the real one again.
pub const CLOCK_STOPPED: Duration = Duration::from_millis(100);
/// How long continued Viewer zoom input dwells on Fit or Fill before passing (docs/specs/zoom-snap.md).
pub const ZOOM_SNAP_DWELL: Duration = Duration::from_millis(120);
/// Pointer movement under this many px does not wake the chrome.
pub const WAKE_SLOP: f32 = 3.0;
/// Pointer activity: records `at` and says whether it moved far enough to wake the chrome
/// (the Viewer and the Player share it, so the rule is one).
pub fn woke(last: &mut Option<iced::Point>, at: iced::Point) -> bool {
    let far = last.is_none_or(|p| p.distance(at) > WAKE_SLOP);
    *last = Some(at);
    far
}
/// The idle warm-up of the glass pipeline starts this long after the window opened (the library has
/// drawn its first screen; a one-shot wait, not a poll), reads the adapter probe `WARM_PROBE` later
/// and keeps its empty primitive in the view for `WARM_HOLD` (a frame or two).
pub const WARM_AFTER: Duration = Duration::from_millis(1500);
pub const WARM_PROBE: Duration = Duration::from_millis(400);
pub const WARM_HOLD: Duration = Duration::from_millis(150);
/// Two clicks this close are a double click.
pub const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// The drives are asked for a new disc this often, while the page that shows it is open.
pub const DRIVES: Duration = Duration::from_secs(3);
/// A link has played this long when its picture is taken (past a black start).
pub const LINK_PICTURE: Duration = Duration::from_secs(5);
/// A toast (resume, Copied, Undo) stays this long.
pub const TOAST_FOR: Duration = Duration::from_secs(4);
/// The Undo toast of a trash or a rename stays this long (PLAN.md §4: 8 s).
pub const UNDO_FOR: Duration = Duration::from_secs(8);
/// A found setting stays marked this long before the mark fades.
pub const MARK: Duration = Duration::from_millis(1500);
/// Type-ahead in a menu: letters typed within this time make one word.
pub const TYPED_FOR: Duration = Duration::from_millis(600);
/// The resume card counts down this long before it plays on.
pub const RESUME_AFTER: Duration = Duration::from_secs(8);
/// The Up next card counts down this long before the next video plays (AC-NV-2).
pub const NEXT_AFTER: Duration = Duration::from_secs(5);
/// The "Copied" note stays this long.
pub const COPIED_FOR: Duration = Duration::from_millis(1500);
/// How long a finished indexing run shows "done" in the pill and the Activity card (ADR 0027 §6).
pub const ACTIVITY_DONE_FOR: Duration = Duration::from_secs(5);
/// The viewer's note (zoom level, rotation) stays this long.
pub const NOTE_FOR: Duration = Duration::from_millis(2000);
/// The volume indicator stays this long after the last wheel notch.
pub const VOLUME_NOTE_FOR: Duration = Duration::from_millis(1200);
/// A tooltip waits this long under a resting pointer (AC-UXF-7).
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
/// Files dropped within this time are one batch.
/// A live glass snapshot (the floating players) is retaken at most this often while the page under it
/// moves (a capture per frame cost +15 ms/frame on lavapipe; spec FG).
pub const GLASS_RETAKE_GAP: Duration = Duration::from_millis(120);
/// (see below)
pub const DROP_BATCH: Duration = Duration::from_millis(600);
/// The CPU renderer shows a video frame at most this often.
pub const CPU_FRAME_EVERY: Duration = Duration::from_millis(80);

/// Damping of every spring: critically damped, so it never passes its target (AC-CH-1).
pub const ZETA: f32 = 1.0;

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

/// A spring of damping ratio `z` (< 1 overshoots; >= 1 never crosses its target), or a
/// bezier ease (a fade that must not move past its end).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Spring(f32),
    Ease(Curve),
}

impl Move {
    /// A spring (`ZETA`: never past its target), settled by `len`.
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
/// Hover (200 ms both ways), ease-out.
pub const HOVER_PACE: Pace = Pace {
    open: Move::ease(HOVER, Curve::Out),
    close: Move::ease(HOVER, Curve::Out),
};
/// Media chrome: 180 ms in, 220 ms out after its idle time (eased: a fade that never overshoots).
pub const CHROME: Pace = Pace {
    open: Move::ease(CHROME_IN, Curve::Soft),
    close: Move::ease(CHROME_OUT, Curve::EXIT),
};
/// The toast pill: 280 ms spring in, 160 ms out.
pub const TOAST_PACE: Pace = Pace::springs(TOAST, TOAST_CLOSE);
/// The floating player: in as the toast, out in an even 260 ms fade.
pub const FLOAT: Pace = Pace {
    open: Move::spring(TOAST),
    close: Move::ease(FLOAT_CLOSE, Curve::Pulse),
};
/// The film growing or shrinking to another Video size: 320 ms, a calm start and a soft landing (most
/// of a spring's way is over in its first frames, and a screenful that jumps reads as a cut).
pub const VIDEO_SIZE: Move = Move::ease(VIDEO_SIZE_LEN, Curve::Ease);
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
/// `Copy`, no allocation. No spring crosses its target (`ZETA` >= 1);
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

    /// The move in flight begins at `now`, from where and how fast it was set to start: its
    /// clock was waiting for the first drawn frame (`fade::Fader`, AC-OL-4).
    pub fn restart(&mut self, now: Instant) {
        self.start = now;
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
/// pass 1 only if a spring below `ZETA` 1 were made; `alpha` never does.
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

    /// The opening or closing in flight begins at `now` (see `Spring::restart`).
    pub fn restart(&mut self, now: Instant) {
        self.spring.restart(now);
    }

    /// Opening (or open), not closing.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// How open it is at `now`: 0..1.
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

/// One message per drawn frame (its time) while subscribed: the clock every motion on the
/// overlay steps by. On a GPU it is the window's own redraw (`iced::window::frames`), so it
/// follows the screen's refresh (60, 120, 144 Hz) with no beat against it: a 16 ms sleeping
/// thread ticks at 62.5 Hz, which doubles a frame about every 400 ms on a 60 Hz panel and
/// alternates 1 and 2 refreshes on a faster one (AC-OL-3). Nothing is subscribed while nothing
/// moves: idle costs nothing.
///
/// Where the renderer is the CPU (or wgpu runs on a software adapter) there is no vsync: every
/// message redraws at once, so those frames came as fast as one could be drawn (500 a second for
/// a small motion, a core busy for nothing). There a thread ticks on `FRAME` deadlines instead
/// (a tick the app is still busy with is dropped, no backlog).
pub fn frames() -> iced::Subscription<Instant> {
    match super::fade::cpu() {
        false => iced::window::frames(),
        true => iced::Subscription::run(|| ticks(FRAME)),
    }
}

/// The slow beat of a timer on screen (a recording's `00:12`, a thumbnail's 8 s).
pub const BEAT: Duration = Duration::from_millis(250);

/// One message per `BEAT` while subscribed (`frames`, slower).
pub fn beats() -> iced::Subscription<Instant> {
    iced::Subscription::run(|| ticks(BEAT))
}

/// One message after `wait`, keyed by `key` (zero polling between steps; cancelling the
/// subscription wakes the sleeper immediately so no thread lingers). Used by the slideshow timer
/// (AC-SS-5).
pub fn once(key: u64, wait: Duration) -> iced::Subscription<(u64, Instant)> {
    iced::Subscription::run_with((key, wait), |&(key, wait)| once_stream(key, wait, None))
}

fn once_stream(
    key: u64,
    wait: Duration,
    exited: Option<std::sync::Arc<AtomicBool>>,
) -> impl iced::futures::Stream<Item = (u64, Instant)> {
    iced::stream::channel(1, async move |mut out| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<()>(0);
        std::thread::spawn(move || {
            // Err(Timeout) => deadline elapsed; Err(Disconnected) => subscription cancelled.
            if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(wait) {
                let _ = out.try_send((key, Instant::now()));
            }
            if let Some(flag) = exited {
                flag.store(true, Ordering::Release);
            }
        });
        // Hold `tx` alive while the subscription lives; dropping the future closes `tx` and
        // wakes `rx.recv_timeout` immediately.
        let _keep = tx;
        std::future::pending::<()>().await;
    })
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

/// Saver mode (docs/specs/saver-mode.md AC-SAVER-4): endless loops (the logo spinner, an
/// indeterminate bar) are drawn still while this is false. One-shot transitions are not loops and
/// are not affected (Reduce motion is their switch). On by default.
static LOOPS: AtomicBool = AtomicBool::new(true);

/// Saver mode turns the loops off (`false`) or back on.
pub fn set_loops(on: bool) {
    LOOPS.store(on, Ordering::Relaxed);
}

/// Whether endless loops may move. Every looping widget asks; nothing else does.
pub fn loops() -> bool {
    LOOPS.load(Ordering::Relaxed)
}

/// Reads the OS's animation setting again (when the overlay or a window opens).
pub fn refresh() {
    let off = !os_animates();
    if REDUCED.swap(off, Ordering::Relaxed) != off && off {
        REDUCE_GEN.fetch_add(1, Ordering::Relaxed);
    }
}

/// How far through its pulse a spinner is `elapsed` after it began (0..1, endless: `SPIN` a pulse).
pub fn spin(elapsed: Duration) -> f32 {
    (elapsed.as_secs_f32() / SPIN.as_secs_f32()).fract()
}

/// A sine pulse between `low` and 1 `turn` (0..1) of the way through: 1 at 0, `low` at half.
pub fn pulse(turn: f32, low: f32) -> f32 {
    low + (1.0 - low) * 0.5 * (1.0 + (turn * std::f32::consts::TAU).cos())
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
#[path = "motion_tests.rs"]
mod tests;
