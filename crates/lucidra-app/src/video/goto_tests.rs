// SPDX-License-Identifier: GPL-3.0-or-later
use super::super::tests::{playing, send};
use super::*;

/// AC-PF-17: what can be typed, and the time it names.
#[test]
fn ac_pf_17_a_typed_time_is_read() {
    for (typed, secs) in [
        ("1:23:45", 5025.0),
        ("83:20", 5000.0),
        ("12345", 5025.0),
        ("130", 90.0),
        ("90", 90.0),
        ("5", 5.0),
        ("1:", 60.0),
        (":30", 30.0),
        ("1.30", 90.0),
        ("\u{661}:\u{663}\u{660}", 90.0),
        ("\u{6f1}\u{6f3}\u{6f0}", 90.0),
        ("\u{2066}1:30\u{2069}", 90.0),
    ] {
        assert_eq!(parse(typed), Some(secs), "{typed:?}");
    }
    for nothing in ["", ":", "abc", "1:2:3:4"] {
        assert_eq!(parse(nothing), None, "{nothing:?}");
    }
    // (as many figures as fit never overflow)
    assert!(parse("9999999999999999999999").is_some());
}

/// AC-PF-17: the clock opens with the time, the preview shows the place named, Enter goes there and
/// Esc does not; a place past the end is the end.
#[test]
fn ac_pf_17_the_clock_goes_to_a_time() {
    let mut s = Settings::default();
    let (mut v, fake) = playing("a.mkv", 5400.0, &mut s);
    send(&mut v, Msg::Key(Key::GoTo), &mut s);
    assert_eq!(v.goto.as_deref(), Some("0:00:00"));
    assert!(!v.may_hide(), "the controls stay while a time is typed");
    send(&mut v, Msg::GoTo(GoTo::Typed("2x0:00".into())), &mut s);
    assert_eq!((v.goto.as_deref(), v.hover), (Some("20:00"), Some(1200.0)));
    fake.take();
    send(&mut v, Msg::GoTo(GoTo::Go), &mut s);
    assert_eq!((v.goto.clone(), v.hover, v.position), (None, None, 1200.0));
    assert!(fake.take().iter().any(|c| c.starts_with("seek 1200")));

    send(&mut v, Msg::GoTo(GoTo::Open), &mut s);
    send(&mut v, Msg::GoTo(GoTo::Typed("9:00:00".into())), &mut s);
    assert_eq!(v.hover, Some(5400.0));
    let _ = v.escape(&mut s);
    assert!(v.goto.is_none() && v.hover.is_none() && v.covers());
    assert!(!fake.take().iter().any(|c| c.starts_with("seek")));

    // another control, or a press on the film, makes it a clock again and does its own work
    send(&mut v, Msg::GoTo(GoTo::Open), &mut s);
    fake.take();
    send(&mut v, Msg::PlayPause, &mut s);
    assert!(v.goto.is_none());
    assert_eq!(fake.take().len(), 1, "and the button did its own work");
    send(&mut v, Msg::GoTo(GoTo::Open), &mut s);
    send(&mut v, Msg::StagePress, &mut s);
    assert!(v.goto.is_none() && v.chrome);
}
