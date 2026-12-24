// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// 1920 × 1080 at the origin with a 48 px taskbar at the bottom.
const HD: Monitor = Monitor {
    work: Rect::new(0.0, 0.0, 1920.0, 1032.0),
    screen: (1920.0, 1032.0),
    primary: true,
};

fn saved(x: i32, y: i32, w: f32, h: f32) -> Window {
    Window {
        width: w,
        height: h,
        x: Some(x),
        y: Some(y),
        maximized: false,
    }
}

fn fully_on(p: &Placement, monitors: &[Monitor]) -> bool {
    let (x, y) = p.at.expect("placed");
    let r = Rect::new(x, y, p.width, p.height);
    monitors.iter().any(|m| m.work.contains(&r))
}

#[test]
fn a_window_on_screen_stays_where_it_was() {
    let p = place(&saved(100, 80, 1280.0, 800.0), &[HD]);
    assert_eq!(p.at, Some((100.0, 80.0)));
    assert_eq!((p.width, p.height), (1280.0, 800.0));
}

#[test]
fn off_screen_to_the_right_comes_back() {
    // the owner's first Windows test: the left edge at 722 of a 1920 screen
    let p = place(&saved(722, 100, 1440.0, 900.0), &[HD]);
    assert_eq!(p.at, Some((480.0, 100.0)));
    assert!(fully_on(&p, &[HD]));
    let p = place(&saved(5000, 3000, 1280.0, 800.0), &[HD]);
    assert_eq!(p.at, Some((640.0, 232.0)));
}

#[test]
fn a_removed_monitor_moves_the_window_to_one_that_is_left() {
    // it was on a second screen at the right, which is gone
    let p = place(&saved(2100, 200, 1280.0, 800.0), &[HD]);
    assert!(fully_on(&p, &[HD]));
    assert_eq!(p.at, Some((640.0, 200.0)));
    // two screens: it lands on the one nearest to where it was
    let left = Monitor {
        work: Rect::new(-1280.0, 0.0, 1280.0, 984.0),
        screen: (1280.0, 984.0),
        primary: false,
    };
    let p = place(&saved(-3000, 100, 800.0, 600.0), &[HD, left]);
    assert_eq!(p.at, Some((-1280.0, 100.0)));
}

#[test]
fn a_smaller_screen_shrinks_the_window_to_its_work_area() {
    let small = Monitor {
        work: Rect::new(0.0, 0.0, 1366.0, 728.0),
        screen: (1366.0, 728.0),
        primary: true,
    };
    let p = place(&saved(0, 0, 1920.0, 1080.0), &[small]);
    assert_eq!((p.width, p.height), (1366.0, 728.0));
    assert_eq!(p.at, Some((0.0, 0.0)));
}

#[test]
fn negative_coordinates_are_fine_where_a_monitor_is() {
    // a monitor left of and above the primary one
    let up_left = Monitor {
        work: Rect::new(-1920.0, -1080.0, 1920.0, 1080.0),
        screen: (1920.0, 1080.0),
        primary: false,
    };
    let p = place(&saved(-1500, -900, 1000.0, 700.0), &[HD, up_left]);
    assert_eq!(p.at, Some((-1500.0, -900.0)), "fully visible: untouched");
    // straddling the two: pulled into the one it covers most
    let p = place(&saved(-300, -200, 1000.0, 700.0), &[HD, up_left]);
    assert!(fully_on(&p, &[HD, up_left]));
    assert_eq!(p.at, Some((0.0, 0.0)));
}

#[test]
fn a_maximised_window_keeps_maximised_on_a_screen_that_exists() {
    let mut w = saved(2100, 200, 1280.0, 800.0);
    w.maximized = true;
    let p = place(&w, &[HD]);
    assert!(p.maximized);
    assert!(fully_on(&p, &[HD]), "it maximises on, and restores to, HD");
}

#[test]
fn the_first_run_centres_on_the_primary_monitor() {
    let second = Monitor {
        work: Rect::new(1920.0, 0.0, 2560.0, 1400.0),
        screen: (2560.0, 1400.0),
        primary: false,
    };
    let p = place(&Window::default(), &[second, HD]);
    assert_eq!((p.width, p.height), (1440.0, 900.0));
    assert_eq!(p.at, Some((240.0, 66.0)));
    // a small laptop screen: 90 % of its work area
    let small = Monitor {
        work: Rect::new(0.0, 0.0, 1280.0, 680.0),
        screen: (1280.0, 680.0),
        primary: true,
    };
    let p = place(&Window::default(), &[small]);
    assert_eq!((p.width, p.height), (1152.0, 612.0));
    assert!(fully_on(&p, &[small]));
    // resized before but never moved (maximised): that size, centred
    let mut w = Window::default();
    (w.width, w.height) = (1000.0, 700.0);
    let p = place(&w, &[HD]);
    assert_eq!(
        (p.width, p.height, p.at),
        (1000.0, 700.0, Some((460.0, 166.0)))
    );
}

#[test]
fn no_monitor_known_keeps_what_was_remembered() {
    let p = place(&saved(722, 100, 1440.0, 900.0), &[]);
    assert_eq!(p.at, Some((722.0, 100.0)));
    let p = place(&Window::default(), &[]);
    assert_eq!(p.at, None, "the toolkit centres it");
    assert_eq!((p.width, p.height), Window::DEFAULT);
}

/// A photo opened with a maximised window is decoded for the size the window will have, once, not for
/// the small one it returns to (2026-12-24: four decodes, the last of all 20 megapixels).
#[test]
fn a_maximised_window_opens_at_its_screens_size() {
    let screen = |x, w, h, primary| Monitor {
        work: Rect::new(x, 0.0, w, h),
        screen: (w, h),
        primary,
    };
    let screens = [
        screen(0.0, 5120.0, 1440.0, true),
        screen(5120.0, 1920.0, 1040.0, false),
    ];
    let at = |x: f32, maximized| Placement {
        width: 900.0,
        height: 600.0,
        at: Some((x, 100.0)),
        maximized,
    };
    assert_eq!(at(100.0, true).opens_at(&screens), (5120.0, 1440.0));
    assert_eq!(at(5300.0, true).opens_at(&screens), (1920.0, 1040.0));
    assert_eq!(at(100.0, false).opens_at(&screens), (900.0, 600.0));
    assert_eq!(
        at(100.0, true).opens_at(&[]),
        (900.0, 600.0),
        "no screen known"
    );
}
