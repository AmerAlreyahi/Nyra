// SPDX-License-Identifier: GPL-3.0-or-later
//! Saver mode's loops (spec `saver-mode.md` AC-SAVER-4, guard `ac_saver_8_every_loop_asks`): with
//! `motion::loops()` off, a looping widget draws one frame whatever the time; one-shot motion is
//! untouched. One test, because it sets the process-wide flag.
use lucidra_kit::{motion, spinner};

/// AC-SAVER-4: the flag defaults to on, and turning it off sticks until turned on.
/// AC-SAVER-8 `ac_saver_8_every_loop_asks`: the logo spinner's frame is the same at every time
/// while loops are off (and does change with them on, so the test would notice a widget that
/// stopped asking).
#[test]
fn ac_saver_4_ac_saver_8_every_loop_asks() {
    assert!(motion::loops(), "loops are on by default");
    let frames = |t: f32| spinner::opacity(t, false);
    assert!(
        (frames(0.0) - frames(0.5)).abs() > 0.3,
        "with loops on the pulse moves"
    );

    motion::set_loops(false);
    assert!(!motion::loops());
    let still = frames(0.0);
    for i in 0..=20 {
        assert_eq!(
            frames(i as f32 / 20.0),
            still,
            "a looping widget drew a new frame"
        );
    }
    assert_eq!(
        still, 1.0,
        "the still logo is full opacity (reduced motion's frame)"
    );

    // one-shot motion keeps playing: a spring is not a loop
    let now = std::time::Instant::now();
    let mut spring = motion::Spring::at_rest(0.0, now);
    spring.retarget(1.0, motion::Move::spring(motion::PAGE_OPEN), now);
    assert_eq!(
        spring.moving(now),
        !motion::reduced(),
        "a one-shot transition still plays with loops off"
    );

    motion::set_loops(true);
    assert!(motion::loops());
    assert!((frames(0.0) - frames(0.5)).abs() > 0.3);
}
