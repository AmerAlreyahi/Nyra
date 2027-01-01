// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn timecodes_keep_one_width_per_media() {
    assert_eq!(timecode(761.0, 6482.0), "0:12:41");
    assert_eq!(timecode(6482.0, 6482.0), "1:48:02");
    assert_eq!(timecode(72.0, 220.0), "1:12");
    assert_eq!(timecode(0.0, 220.0), "0:00");
}

/// Review: a drag released outside the window (no cursor position) still ends the scrub,
/// at the drag's last time; the Player was stuck in scrub mode.
#[test]
fn review_a_drag_released_outside_the_window_still_ends() {
    use iced::advanced::clipboard;
    use iced_runtime::user_interface::{Cache, UserInterface};
    #[derive(Debug, Clone, PartialEq)]
    enum M {
        Seek(f32),
        Done(f32),
    }
    let mut r = crate::testing::shot::renderer();
    let view: Element<'_, M> = Scrubber::new(100.0, 25.0)
        .on_seek(M::Seek)
        .on_release(M::Done)
        .thin();
    let mut ui = UserInterface::build(view, Size::new(200.0, 14.0), Cache::default(), &mut r);
    let mut out = Vec::new();
    let at = |x| mouse::Cursor::Available(Point::new(x, 7.0));
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let moved = Event::Mouse(mouse::Event::CursorMoved {
        position: Point::new(150.0, 7.0),
    });
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let _ = ui.update(&[press], at(100.0), &mut r, &mut clipboard::Null, &mut out);
    let _ = ui.update(&[moved], at(150.0), &mut r, &mut clipboard::Null, &mut out);
    let _ = ui.update(
        &[release],
        mouse::Cursor::Unavailable,
        &mut r,
        &mut clipboard::Null,
        &mut out,
    );
    let done: Vec<f32> = out
        .iter()
        .filter_map(|m| match m {
            M::Done(t) => Some(*t),
            M::Seek(_) => None,
        })
        .collect();
    assert_eq!(done.len(), 1, "{out:?}");
    assert!((done[0] - 75.0).abs() < 2.0, "{done:?}");
}

/// The rail never mirrors: the played range starts at the left in both directions.
#[test]
fn the_played_range_grows_from_the_left_in_rtl_too() {
    use crate::testing::shot;
    for rtl in [false, true] {
        let _d = dir::scope(rtl);
        let view = Scrubber::<()>::new(100.0, 25.0).thin();
        let px = shot::render(view, 200, 14);
        let accent = c().accent.into_rgba8();
        // the rail's middle row
        let at = |x: usize| px[(7 * 200 + x) * 4..(7 * 200 + x) * 4 + 4] == accent;
        assert!(at(20), "rtl {rtl}: the left quarter is played");
        assert!(!at(180), "rtl {rtl}: the right end is not");
    }
}

/// AC-AB-2: A-only draws an accent mark at A without a band; A-B draws both marks and the tinted
/// span in LTR and RTL (the rail stays LTR).
#[test]
fn ac_ab_2_scrubber_draws_a_only_mark_and_ab_span_in_ltr_and_rtl() {
    use crate::testing::shot;
    for rtl in [false, true] {
        let _d = dir::scope(rtl);
        let accent = c().accent.into_rgba8();
        // A-only at 50% (x = 100 in a 200 px rail), position at 10% (x = 20)
        let a_only = Scrubber::<()>::new(100.0, 10.0).ab_span(50.0, None).thin();
        let px_a = shot::render(a_only, 200, 14);
        let mid_accent =
            |px: &[u8], x: usize| px[(7 * 200 + x) * 4..(7 * 200 + x) * 4 + 4] == accent;
        assert!(mid_accent(&px_a, 100), "rtl {rtl}: A mark at x=100");
        assert!(!mid_accent(&px_a, 150), "rtl {rtl}: no B mark yet");

        // A-B from 50% to 75% (x = 100..150): both marks appear, and the band tints pixels above
        // the rail (row y = 3, where the 3px thin rail does not reach but the 10px AB_BAND does).
        let ab = Scrubber::<()>::new(100.0, 10.0)
            .ab_span(50.0, Some(75.0))
            .thin();
        let px_ab = shot::render(ab, 200, 14);
        assert!(mid_accent(&px_ab, 100), "rtl {rtl}: A mark at x=100");
        assert!(mid_accent(&px_ab, 150), "rtl {rtl}: B mark at x=150");
        let band_px = &px_ab[(3 * 200 + 125) * 4..(3 * 200 + 125) * 4 + 4];
        let outside_px = &px_ab[(3 * 200 + 180) * 4..(3 * 200 + 180) * 4 + 4];
        assert_ne!(band_px, outside_px, "rtl {rtl}: A-B span is tinted");
    }
}

#[test]
fn review_ab_7_ab_delegates_to_ab_span() {
    let a = Scrubber::<()>::new(100.0, 10.0).ab(75.0, 50.0);
    let b = Scrubber::<()>::new(100.0, 10.0).ab_span(75.0, Some(50.0));
    assert_eq!(a.ab, Some((50.0, Some(75.0))));
    assert_eq!(a.ab, b.ab);
}

/// AC-SP-6: the mini player's thin bar shows the timecode only, whatever picture it is given: the
/// window is too small for one. The same pixels with and without a thumbnail.
#[test]
fn ac_sp_6_the_thin_scrubber_never_draws_a_picture() {
    use crate::testing::{mock, shot};
    let draw = |thumb| {
        let hover = Hover {
            at: 40.0,
            chapter: None,
            thumb,
        };
        let bar: Element<'static, ()> = Scrubber::new(100.0, 25.0).hover(hover).thin();
        let view = iced::widget::container(bar)
            .align_bottom(iced::Length::Fill)
            .padding([0, 12]);
        shot::render(view.into(), 300, 160)
    };
    let with = draw(Some((
        mock::handle(mock::Scene::Beach, 320, 180, 3),
        16.0 / 9.0,
    )));
    let without = draw(None);
    assert!(with == without, "the thin bar drew the thumbnail");
    // (and the full bar does draw it: the test sees a difference where there is one)
    let full = |thumb| {
        let hover = Hover {
            at: 40.0,
            chapter: None,
            thumb,
        };
        let bar: Element<'static, ()> = Scrubber::new(100.0, 25.0).hover(hover).full();
        shot::render(
            iced::widget::container(bar)
                .align_bottom(iced::Length::Fill)
                .padding([0, 12])
                .into(),
            300,
            160,
        )
    };
    let shown = full(Some((
        mock::handle(mock::Scene::Beach, 320, 180, 3),
        16.0 / 9.0,
    )));
    assert!(shown != full(None), "the full bar shows the thumbnail");
}

/// Player review 3: an arrow key on the focused seek bar ends the seek too (seek, then
/// release, as a wheel notch); without it the Player stays in scrub mode.
#[test]
fn review_an_arrow_on_the_focused_bar_sends_the_release() {
    use iced::advanced::clipboard;
    use iced::keyboard::key::Named;
    use iced_runtime::user_interface::{Cache, UserInterface};
    #[derive(Debug, Clone, PartialEq)]
    enum M {
        Seek(f32),
        Done(f32),
    }
    let mut r = crate::testing::shot::renderer();
    let bar = Scrubber::new(100.0, 25.0)
        .on_seek(M::Seek)
        .on_release(M::Done)
        .thin();
    let view: Element<'_, M> = crate::focus::scope(bar);
    let mut ui = UserInterface::build(view, Size::new(200.0, 14.0), Cache::default(), &mut r);
    let mut out = Vec::new();
    for k in [Named::Tab, Named::ArrowRight] {
        let press = crate::testing::shot::named(k, false)[1].clone();
        let _ = ui.update(
            &[press],
            mouse::Cursor::Unavailable,
            &mut r,
            &mut clipboard::Null,
            &mut out,
        );
    }
    assert_eq!(out, [M::Seek(30.0), M::Done(30.0)]);
}

/// AC-BM-6: a flag stands on the rail where its moment is, LTR and RTL; pointing near one, or pressing it, goes to
/// its moment exactly, and a drag past one does not stop at it.
#[test]
fn ac_bm_6_flags_stand_on_the_rail_and_are_exact() {
    use crate::testing::shot;
    use iced::advanced::clipboard;
    use iced_runtime::user_interface::{Cache, UserInterface};
    for rtl in [false, true] {
        let _d = dir::scope(rtl);
        let plain = shot::render(Scrubber::<()>::new(100.0, 10.0).full(), 200, 40);
        let bar = Scrubber::<()>::new(100.0, 10.0).flags([50.3]).full();
        let with = shot::render(bar, 200, 40);
        let changed: Vec<usize> = (0..200 * 40)
            .filter(|i| plain[i * 4..i * 4 + 4] != with[i * 4..i * 4 + 4])
            .map(|i| i % 200)
            .collect();
        assert!(!changed.is_empty(), "rtl {rtl}: a flag is drawn");
        assert!(
            changed.iter().all(|x| (95..=110).contains(x)),
            "rtl {rtl}: at its moment only, {changed:?}"
        );
    }

    #[derive(Debug, Clone, PartialEq)]
    enum M {
        Hover(Option<f32>),
        Seek(f32),
        Done(f32),
    }
    let mut r = shot::renderer();
    let view: Element<'_, M> = Scrubber::new(100.0, 10.0)
        .flags([50.3])
        .on_hover(M::Hover)
        .on_seek(M::Seek)
        .on_release(M::Done)
        .full();
    let mut ui = UserInterface::build(view, Size::new(200.0, 40.0), Cache::default(), &mut r);
    let mut out = Vec::new();
    let at = |x| mouse::Cursor::Available(Point::new(x, 20.0));
    let moved = |x| {
        Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(x, 20.0),
        })
    };
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let mut go = |e: Event, x: f32| {
        out.clear();
        let _ = ui.update(&[e], at(x), &mut r, &mut clipboard::Null, &mut out);
        out.clone()
    };
    assert_eq!(go(moved(103.0), 103.0), [M::Hover(Some(50.3))]);
    assert_eq!(go(press.clone(), 103.0), [M::Seek(50.3)]);
    assert_eq!(go(release.clone(), 103.0), [M::Done(50.3)]);
    assert!(!go(moved(130.0), 130.0).contains(&M::Hover(Some(50.3))));
    go(press, 130.0);
    let dragged = go(moved(103.0), 103.0);
    assert!(
        dragged.iter().all(|m| *m != M::Seek(50.3)),
        "a drag is not caught: {dragged:?}"
    );
}
