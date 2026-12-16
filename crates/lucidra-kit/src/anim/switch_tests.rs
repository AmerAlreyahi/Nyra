// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::super::super::{dir, fade};
use super::*;
use iced::Fill;

fn gpu() {
    fade::set_cpu(false);
    motion::set_reduced(false);
}

/// AC-ML-1: forward comes in from the end edge and the old leaves toward the start edge;
/// back is the opposite; RTL mirrors both; at the end nothing is left of the old one.
#[test]
fn ac_ml_1_switch_slides_by_direction_and_mirrors_in_rtl() {
    gpu();
    let t0 = Instant::now();
    let mut s = Switch::page("a", t0);
    assert!(!s.go("a", true, t0), "the same key: nothing");
    assert!(s.go("b", true, t0));
    let (a, new_dx, old_dx) = s.pose(t0);
    assert_eq!((a, new_dx, old_dx), (0.0, motion::PAGE_SHIFT, 0.0));
    {
        let _rtl = dir::scope(true);
        assert_eq!(s.pose(t0).1, -motion::PAGE_SHIFT, "mirrored");
    }
    let mid = t0 + Duration::from_millis(200);
    let (a, new_dx, old_dx) = s.pose(mid);
    assert!(a > 0.0 && a < 1.0 && new_dx > 0.0 && old_dx < 0.0);
    let end = t0 + motion::PAGE_OPEN;
    assert!(s.moving(mid) && !s.moving(end));
    assert_eq!(s.pose(end), (1.0, 0.0, -motion::PAGE_SHIFT * 1.0));
    // back: from the start edge; the key is the new one
    assert!(s.go("a", false, end));
    assert_eq!(s.key(), &"a");
    assert!(s.pose(end).1 < 0.0);
}

/// AC-ML-1 (review 3): the focus and the scroll offset of the current content survive the
/// start and the end of a switch (the tree keeps its shape).
#[test]
fn ac_ml_1_switch_keeps_the_content_state_across_the_motion() {
    gpu();
    let t0 = Instant::now();
    let mut s = Switch::page(1, t0);
    s.go(2, true, t0);
    let ms = |n| t0 + Duration::from_millis(n);
    let view = |now| s.view(now, |_| super::super::stateful());
    assert!(s.moving(ms(100)) && !s.moving(ms(400)));
    assert_eq!(
        super::super::state_kept(view, ms(100), ms(400)),
        (true, 50.0)
    );
    // and the other way: from rest into a motion
    let mut s = Switch::page(1, t0);
    s.go(2, true, ms(500));
    let view = |now| s.view(now, |_| super::super::stateful());
    assert_eq!(
        super::super::state_kept(view, ms(490), ms(600)),
        (true, 50.0)
    );
}

/// A full-size screen of one colour.
fn screen(c: iced::Color) -> Element<'static, ()> {
    iced::widget::container(Space::new())
        .width(Fill)
        .height(Fill)
        .style(move |_| iced::widget::container::Style {
            background: Some(c.into()),
            ..Default::default()
        })
        .into()
}

fn colour_of(key: &u8) -> iced::Color {
    match key {
        1 => iced::Color::from_rgb(1.0, 0.0, 0.0),
        2 => iced::Color::from_rgb(0.0, 1.0, 0.0),
        _ => iced::Color::from_rgb(0.0, 0.0, 1.0),
    }
}

fn frame(s: &Switch<u8>, now: Instant) -> Vec<u8> {
    gpu();
    let (_, _, px) = super::super::super::testing::render_rgba(
        || {
            gpu();
            s.view(now, |k| screen(colour_of(k)))
        },
        iced::Size::new(80.0, 30.0),
        1.0,
        super::super::super::testing::ThemeId::Daylight,
        super::super::super::testing::Direction::Ltr,
    );
    px
}

/// AC-ML-3: the page that leaves slides out exactly as it was: a scrolled page keeps its
/// scroll offset (its widget state stays in its own place of the stack) while it leaves.
#[test]
fn ac_ml_3_a_leaving_page_keeps_its_scroll_offset() {
    use iced::advanced::widget::{Id, operation::scrollable};
    use iced_runtime::user_interface::{Cache, UserInterface};
    gpu();
    let t0 = Instant::now();
    // page 1: 60 px of red, then blue; page 2: nothing (so only page 1 can be seen)
    let page = |k: &u8| -> Element<'static, ()> {
        match k {
            1 => super::super::super::scroll::scroll(iced::widget::column![
                iced::widget::container(Space::new())
                    .width(Fill)
                    .height(60)
                    .style(|_| iced::widget::container::Style {
                        background: Some(iced::Color::from_rgb(1.0, 0.0, 0.0).into()),
                        ..Default::default()
                    }),
                iced::widget::container(Space::new())
                    .width(Fill)
                    .height(600)
                    .style(|_| iced::widget::container::Style {
                        background: Some(iced::Color::from_rgb(0.0, 0.0, 1.0).into()),
                        ..Default::default()
                    }),
            ])
            .id("page")
            .height(Fill)
            .into(),
            _ => Space::new().into(),
        }
    };
    let size = iced::Size::new(80.0, 40.0);
    let mut r = super::super::super::testing::shot::renderer();
    let mut s = Switch::page(1u8, t0);
    let mut ui = UserInterface::build(s.view(t0, page), size, Cache::default(), &mut r);
    ui.operate(
        &r,
        &mut scrollable::scroll_to::<()>(
            Id::new("page"),
            scrollable::AbsoluteOffset {
                x: None,
                y: Some(60.0),
            },
        ),
    );
    let cache = ui.into_cache();
    gpu();
    s.go(2, true, t0);
    let mid = t0 + Duration::from_millis(40);
    let ui = UserInterface::build(s.view(mid, page), size, cache, &mut r);
    let mut ui = ui;
    let style = iced::advanced::renderer::Style {
        text_color: iced::Color::WHITE,
    };
    ui.draw(
        &mut r,
        &iced::Theme::Dark,
        &style,
        iced::mouse::Cursor::Unavailable,
    );
    let (w, h) = (80u32, 40u32);
    let mut pixmap = tiny_skia::Pixmap::new(w, h).unwrap();
    let mut mask = tiny_skia::Mask::new(w, h).unwrap();
    super::super::super::testing::shot::cpu(&mut r).draw(
        &mut pixmap.as_mut(),
        &mut mask,
        &iced::advanced::graphics::Viewport::with_physical_size(iced::Size::new(w, h), 1.0),
        &[iced::Rectangle::with_size(size)],
        iced::Color::BLACK,
    );
    let px = pixmap.data();
    let at = |x: usize, y: usize| &px[(y * 80 + x) * 4..][..4];
    // (BGRA) at the top of the leaving page: scrolled by 60 px it is blue, not red
    let p = at(40, 2);
    assert!(p[0] > p[2], "blue over red at the top: {p:?}");
}

/// AC-ML-1 (review 6): a switch inside a pane slides **inside** it: the leaving screen,
/// shifted toward the start edge, does not bleed over the neighbour (the sidebar) next to it.
#[test]
fn ac_ml_1_switch_slide_is_clipped_to_its_pane() {
    gpu();
    let t0 = Instant::now();
    let mut s = Switch::page(1u8, t0);
    s.go(2, true, t0);
    let now = t0 + Duration::from_millis(100);
    let (a, _, old_dx) = s.pose(now);
    assert!(a > 0.2 && old_dx < -3.0, "mid-slide: {a} {old_dx}");
    let (w, _, px) = super::super::super::testing::render_rgba(
        || {
            gpu();
            iced::widget::row![
                iced::widget::container(Space::new())
                    .width(20)
                    .height(Fill)
                    .style(|_| iced::widget::container::Style {
                        background: Some(iced::Color::from_rgb(0.0, 0.0, 1.0).into()),
                        ..Default::default()
                    }),
                s.view(now, |k| screen(colour_of(k)))
            ]
            .into()
        },
        iced::Size::new(100.0, 30.0),
        1.0,
        super::super::super::testing::ThemeId::Daylight,
        super::super::super::testing::Direction::Ltr,
    );
    let blue = |x: usize, y: usize| px[(y * w as usize + x) * 4..][..3] == [0, 0, 255];
    assert!(
        (0..30).all(|y| (0..20).all(|x| blue(x, y))),
        "the neighbour is untouched"
    );
    assert!(!blue(40, 10), "the screens are drawn in the pane");
}

/// AC-ML-1 (review 8): a second switch within the first one's 280 ms starts from what is
/// shown: the picture at that instant is the same before and after the second `go` (the
/// half-arrived screen leaves from its pose and the first one keeps leaving; before, the
/// half-arrived one jumped to full and the leaving one vanished).
#[test]
fn ac_ml_1_switching_again_midway_does_not_jump() {
    gpu();
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let mut s = Switch::page(1u8, t0);
    s.go(2, true, t0);
    for at in [60, 120, 200] {
        let before = frame(&s, ms(at));
        let mut again = s.clone();
        gpu();
        assert!(again.go(3, true, ms(at)));
        assert!(frame(&again, ms(at)) == before, "at {at} ms: a jump");
        gpu();
        assert!(again.moving(ms(at + 150)), "it carries on");
        // both earlier screens are still on their way out a little later
        assert_eq!(again.leaving.len(), 2);
        assert!(again.leaving.iter().all(|l| l.k.moving(ms(at + 20))));
    }
    // everything is gone once the last one has arrived
    let mut s2 = s.clone();
    gpu();
    s2.go(3, true, ms(100));
    assert!(!s2.moving(ms(100) + motion::PAGE_OPEN));
    s2.prune(ms(100) + motion::PAGE_OPEN);
    assert!(s2.leaving.is_empty());
}

/// AC-ML-1: switching mid-way keeps the screen shown now as the one that leaves; reduced
/// motion and the CPU renderer switch at once.
#[test]
fn ac_ml_1_switch_is_instant_when_reduced_or_on_the_cpu() {
    let t0 = Instant::now();
    gpu();
    motion::set_reduced(true);
    let mut s = Switch::slide(1, t0);
    s.go(2, true, t0);
    assert!(!s.moving(t0));
    motion::set_reduced(false);
    fade::set_cpu(true);
    let mut s = Switch::slide(1, t0);
    s.go(2, true, t0);
    assert!(!s.moving(t0));
    gpu();
}

/// A page switch never shows the old and the new page together (owner 2026-12-15: both pages
/// drawn over each other mid-switch): at every frame one of them has no opacity, and the old one
/// is gone before the new one comes.
#[test]
fn a_switch_never_has_both_pages_on_screen() {
    gpu();
    let t0 = Instant::now();
    let mut s = Switch::page("a", t0);
    s.go("b", true, t0);
    let (mut old_seen, mut new_seen) = (false, false);
    for ms in 0..=300u64 {
        let now = t0 + Duration::from_millis(ms);
        let new = s.current(now).0;
        let old = s
            .leaving
            .last()
            .map_or(0.0, |l| l.alpha * (1.0 - fade::first_half(l.k.at(now))));
        assert!(
            old == 0.0 || new == 0.0,
            "{ms} ms: old {old} and new {new} together"
        );
        old_seen |= old > 0.0;
        new_seen |= new > 0.0;
    }
    assert!(old_seen && new_seen, "both are shown, one after the other");
}
