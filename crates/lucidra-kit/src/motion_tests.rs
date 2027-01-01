// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/motion.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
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
/// move a spring of `ZETA` (critically damped), every exit one that never crosses.
#[test]
fn ac_ml_1_the_tokens_are_the_table() {
    let n = |d: Duration| d.as_millis();
    assert_eq!(
        [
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
            n(FLOAT_CLOSE),
            n(VIDEO_SIZE_LEN),
        ],
        [
            200, 280, 160, 300, 160, 220, 120, 180, 100, 180, 100, 300, 200, 300, 240, 340, 280,
            260, 30, 240, 160, 280, 160, 260, 250, 180, 220, 340, 260, 320
        ]
    );
    assert_eq!(
        (DIALOG_ENTER.scale, MENU_ENTER.scale, DRAG_SCALE),
        (0.9, 0.92, 1.04)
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
    assert_eq!(HOVER_ZOOM, 1.03);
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
    // (the floating player leaves evenly: half gone at half of its time, not in two frames)
    assert_eq!(FLOAT.open, TOAST_PACE.open);
    assert!(FLOAT.close.len < FLOAT.open.len);
    assert!((Curve::Pulse.ease(0.5) - 0.5).abs() < 0.1);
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

/// AC-ML-1 / AC-CH-1: a spring never goes past its target (no bounce), is exactly at it by its
/// length, from either direction, and never goes the wrong way first.
#[test]
fn ac_ml_1_a_spring_settles_on_time_without_overshoot() {
    let t0 = Instant::now();
    for len in [100u64, 180, 300, 340] {
        let mut s = Spring::at_rest(0.0, t0);
        s.retarget(1.0, Move::spring(Duration::from_millis(len)), t0);
        assert!(
            (0..=len).all(|t| (0.0..=1.0).contains(&s.at(ms(t0, t)))),
            "{len} ms: stays inside 0..1"
        );
        assert_eq!(s.at(ms(t0, len)), 1.0);
        assert!(s.moving(ms(t0, len - 1)) && !s.moving(ms(t0, len)));
        // downward (a scale 1 -> 0.9): the mirror image
        let mut d = Spring::at_rest(1.0, t0);
        d.retarget(0.0, Move::spring(Duration::from_millis(len)), t0);
        assert!((0..=len).all(|t| (0.0..=1.0).contains(&d.at(ms(t0, t)))));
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
    assert!((0..=220).all(|t| s.at(ms(t0, t)) <= 1.0), "no overshoot");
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

/// Review item 8: `motion::once` fires once after the delay, and dropping it wakes and exits
/// the sleeper thread immediately (no lingering thread).
#[test]
fn review_ss_8_once_fires_once_and_drop_exits_thread() {
    use iced::futures::{Stream, StreamExt};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::task::{Context, Poll, Waker};

    // 1) Fires once after the delay with the matching key, then never fires again.
    let done = Arc::new(AtomicBool::new(false));
    let start = Instant::now();
    let mut stream = Box::pin(once_stream(
        42,
        Duration::from_millis(20),
        Some(done.clone()),
    ));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(matches!(stream.as_mut().poll_next(&mut cx), Poll::Pending));
    let (key, fired_at) = iced::futures::executor::block_on(stream.next()).expect("fires once");
    assert_eq!(key, 42);
    assert!(fired_at.saturating_duration_since(start) >= Duration::from_millis(15));
    // Polling again stays pending (no second tick).
    assert!(matches!(stream.as_mut().poll_next(&mut cx), Poll::Pending));
    drop(stream);

    // 2) Dropping a long timer (60 s) cancels and exits the sleeper thread immediately.
    let exited = Arc::new(AtomicBool::new(false));
    let mut long = Box::pin(once_stream(
        99,
        Duration::from_secs(60),
        Some(exited.clone()),
    ));
    // First poll spawns the sleeper thread.
    assert!(matches!(long.as_mut().poll_next(&mut cx), Poll::Pending));
    drop(long);
    let deadline = Instant::now() + Duration::from_secs(1);
    while !exited.load(Ordering::Acquire) && Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert!(
        exited.load(Ordering::Acquire),
        "dropping once_stream must exit the sleeper thread immediately"
    );
}

/// AC-CH-1: no animation goes past its target (owner 2026-12-15, "no bounce"). Every `Pace`
/// and `Move` of the table, opening and closing, alone and turned half-way, never leaves 0..1.
#[test]
fn ac_ch_1_no_pace_overshoots() {
    let t0 = Instant::now();
    const { assert!(ZETA >= 1.0, "ZETA is critically damped or more") };
    let paces = [
        WIDGET,
        DIALOG,
        SUBMENU,
        POPOVER,
        PANEL,
        PAGE,
        EXPAND,
        HERO,
        LIST,
        SLIDE_PACE,
        HOVER_PACE,
        CHROME,
        TOAST_PACE,
        FLOAT,
        THUMB,
        CROSSFADE_PACE,
    ];
    let inside = |v: f32, what: &str| assert!((-1e-4..=1.0 + 1e-4).contains(&v), "{what}: {v}");
    for pace in paces {
        for (from, to, mv) in [(0.0, 1.0, pace.open), (1.0, 0.0, pace.close)] {
            let mut s = Spring::at_rest(from, t0);
            s.retarget(to, mv, t0);
            for t in 0..=mv.len.as_millis() as u64 + 20 {
                inside(s.at(ms(t0, t)), &format!("{mv:?} at {t} ms"));
            }
        }
        // turned half-way (a close during the opening)
        for at in (0..pace.open.len.as_millis() as u64).step_by(9) {
            let mut s = Spring::at_rest(0.0, t0);
            s.retarget(1.0, pace.open, t0);
            s.retarget(0.0, pace.close, ms(t0, at));
            let end = at + pace.close.len.as_millis() as u64;
            for t in at..=end {
                inside(s.at(ms(t0, t)), &format!("{pace:?} turned at {at}, {t} ms"));
            }
        }
    }
}

/// The identity of each recipe a subscription is made of (what iced compares to keep or replace it).
fn recipes<T: 'static>(sub: iced::Subscription<T>) -> Vec<u64> {
    use iced::advanced::subscription::{Hasher, into_recipes};
    use std::hash::Hasher as _;
    into_recipes(sub)
        .into_iter()
        .map(|r| {
            let mut h = Hasher::default();
            r.hash(&mut h);
            h.finish()
        })
        .collect()
}

/// AC-OL-3: on a GPU the shared frame clock is the window's own redraw (the screen's refresh),
/// not a thread that sleeps 16 ms (62.5 Hz beating against a 60 Hz panel); where there is no vsync
/// (the CPU renderer) the thread keeps the pace so a small motion does not spin a core.
#[test]
fn ac_ol_3_the_frame_clock_follows_the_screen_on_a_gpu() {
    crate::glass::assume_hardware();
    crate::fade::set_cpu(false);
    let screen = recipes(iced::window::frames());
    assert_eq!(recipes(frames()), screen, "the window's frames, on a GPU");
    crate::fade::set_cpu(true);
    let thread = recipes(frames());
    assert_ne!(
        thread, screen,
        "no vsync on the CPU renderer: the thread's beat"
    );
    assert_ne!(thread, recipes(beats()), "(and not the slow beat)");
}
