// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-ML-5 DOCK: a widget let go off its new corner settles into it by a spring, from where
/// it was let go, and the clock stops after; reduced motion puts it there at once.
#[test]
fn ac_ml_5_a_dropped_widget_settles_into_its_corner() {
    lucidra_kit::fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let mut c = Current::default();
    c.dock_from(-300.0, t0);
    assert_eq!(c.dock.get(0, t0), -300.0, "starts where it was let go");
    let mid = c.dock.get(0, t0 + std::time::Duration::from_millis(100));
    assert!(mid < 0.0 && mid > -300.0, "{mid}");
    let end = t0 + std::time::Duration::from_secs(2);
    assert!(!motion::Moving::moving(&c.dock, end));
    assert!(c.dock.get(0, end).abs() < 0.5);
    motion::set_reduced(true);
    c.dock_from(-300.0, t0);
    motion::set_reduced(false);
    assert_eq!(c.dock.get(0, t0), 0.0, "reduced: already there");
}

fn gone(size: Size) -> Gone {
    Gone {
        size,
        art: None,
        film: None,
        title: "Glass Harbour".into(),
        byline: "Artist".into(),
        playing: true,
        siblings: (false, true),
        progress: 0.4,
        width: 420.0,
        picture_h: 230.0,
    }
}

/// AC-ML-5 Appear exit: a widget that goes (×, a stage over it) leaves as a copy of how it
/// was, which fades out and is let go; the clock stops after; reduced motion is instant.
#[test]
fn ac_ml_5_the_floating_player_leaves_as_a_fading_copy() {
    use lucidra_kit::motion::Moving;
    lucidra_kit::fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let mut c = Current::default();
    c.follow_float(Some(gone(Size::Pill)), t0);
    assert!(c.exit.on() && c.exit.value().is_some());
    c.follow_float(Some(gone(Size::Pill)), ms(2000));
    assert!(!c.exit.moving(ms(2000)), "it stays while shown");
    c.follow_float(None, ms(2000));
    assert!(!c.exit.on() && c.exit.visible(ms(2050)), "a copy leaves");
    assert!(c.exit.alpha(ms(2050)) < 1.0 && c.exit.moving(ms(2050)));
    assert_eq!(
        c.exit.value().map(|g| g.title.as_str()),
        Some("Glass Harbour"),
        "as it was"
    );
    c.exit.prune(ms(5000));
    assert!(
        !c.exit.visible(ms(5000)) && !c.exit.moving(ms(5000)),
        "gone"
    );
    motion::set_reduced(true);
    let mut c = Current::default();
    c.follow_float(Some(gone(Size::Pill)), t0);
    c.follow_float(None, t0);
    motion::set_reduced(false);
    assert!(!c.exit.visible(t0) && !c.exit.moving(t0), "instant");
}

fn look(g: &Gone) -> Look<'_> {
    Look {
        size: g.size,
        art: g.art.as_ref(),
        film: g.film.clone(),
        title: &g.title,
        byline: &g.byline,
        playing: g.playing,
        siblings: g.siblings,
        progress: g.progress,
        width: g.width,
        picture_h: g.picture_h,
    }
}

/// AC-ML-5 (review): a card that is resized with the window (or the sidebar) follows the
/// width at once; only a pill turning card, or back, glides in height.
#[test]
fn ac_ml_5_a_resized_card_follows_the_width_and_does_not_glide() {
    use lucidra_kit::motion::Moving;
    lucidra_kit::fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let mut c = Current::default();
    c.follow_float(Some(gone(Size::Card)), t0);
    for (i, w) in [400.0, 380.0, 360.0, 340.0].into_iter().enumerate() {
        let now = t0 + Duration::from_millis(16 * (i as u64 + 1));
        let mut g = gone(Size::Card);
        g.width = w;
        g.picture_h = lucidra_kit::float_player::picture_height(w);
        let h = g.height();
        c.follow_float(Some(g), now);
        assert!(!c.card_h.moving(now), "step {i}: no spring while resizing");
        assert_eq!(c.card_h.get(0, now), h, "step {i}");
    }
    // a pill turning card still glides
    let mut p = Current::default();
    p.follow_float(Some(gone(Size::Pill)), t0);
    p.follow_float(Some(gone(Size::Card)), t0 + Duration::from_millis(50));
    assert!(p.card_h.moving(t0 + Duration::from_millis(50)));
}

/// AC-ML-5 (review): the update borrows what the widget shows and only builds a new `Gone`
/// (clones its strings) when something but the progress changed.
#[test]
fn ac_ml_5_the_float_is_rebuilt_only_when_its_inputs_change() {
    lucidra_kit::fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let mut c = Current::default();
    c.follow_float(Some(gone(Size::Pill)), t0);
    let mut g = gone(Size::Pill);
    g.progress = 0.9;
    assert!(matches!(c.float_for(Some(look(&g))), Float::Progress(p) if p == 0.9));
    c.follow(c.float_for(Some(look(&g))), t0);
    assert_eq!(
        c.exit.value().map(|g| g.progress),
        Some(0.9),
        "progress moves in place"
    );
    g.title.push('!');
    assert!(
        matches!(c.float_for(Some(look(&g))), Float::Set(Some(_))),
        "a title"
    );
    let mut g = gone(Size::Pill);
    g.playing = false;
    assert!(
        matches!(c.float_for(Some(look(&g))), Float::Set(Some(_))),
        "playing"
    );
    assert!(matches!(c.float_for(None), Float::Set(None)));
}

/// AC-ML-5 HERO (pill to card): a pill that turns into a card grows in height by a spring
/// and rests at the card's; a widget that appears starts at its height; the pick-up scale
/// grows to `PICK_UP` on a drag and returns on the drop.
#[test]
fn ac_ml_5_a_pill_grows_into_a_card_and_a_drag_picks_it_up() {
    use lucidra_kit::motion::Moving;
    lucidra_kit::fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let mut c = Current::default();
    c.follow_float(Some(gone(Size::Pill)), t0);
    assert_eq!(c.card_h.get(0, t0), Size::Pill.height_at(420.0));
    assert!(!c.card_h.moving(t0), "a new widget starts at rest");
    c.follow_float(Some(gone(Size::Card)), ms(100));
    assert!(c.card_h.moving(ms(100)));
    let mid = c.card_h.get(0, ms(180));
    let (a, b) = (Size::Pill.height_at(420.0), Size::Card.height_at(420.0));
    assert!(mid > a && mid < b + 8.0, "{mid}");
    assert!(!c.card_h.moving(ms(3000)) && (c.card_h.get(0, ms(3000)) - b).abs() < 0.5);
    // the pick-up
    assert_eq!(c.lift_at(t0), 1.0);
    c.lift_to(true, ms(3000));
    let m = c.lift_at(ms(3060));
    assert!(m > 1.0 && m < motion::PICK_UP + 0.02, "{m}");
    assert!((c.lift_at(ms(6000)) - motion::PICK_UP).abs() < 0.002);
    c.lift_to(false, ms(6000));
    assert!((c.lift_at(ms(9000)) - 1.0).abs() < 0.002, "put down");
    assert!(!c.lift.moving(ms(9000)));
}

/// AC-FP-5: a drop snaps to the nearer bottom corner, in reading order.
#[test]
fn ac_fp_5_a_drop_snaps_to_the_nearer_corner_in_reading_order() {
    assert_eq!(snap(100.0, 1000.0, false), Corner::Start);
    assert_eq!(snap(900.0, 1000.0, false), Corner::End);
    // RTL: the left corner is the end
    assert_eq!(snap(100.0, 1000.0, true), Corner::End);
    assert_eq!(snap(900.0, 1000.0, true), Corner::Start);
}

/// AC-FP-5: a press that barely moves is a click (it expands), not a drag.
#[test]
fn ac_fp_5_a_small_move_is_a_click() {
    let d = Drag {
        from: Some(500.0),
        at: 503.0,
    };
    assert!(!d.moved());
    let d = Drag {
        from: Some(500.0),
        at: 420.0,
    };
    assert!(d.moved());
    assert_eq!(d.dx(), -80.0);
}

/// AC-FP-4: the toast goes after 4 s; nothing beats once it has.
#[test]
fn ac_fp_4_the_resume_toast_goes_after_four_seconds() {
    let mut c = Current::default();
    let t0 = Instant::now();
    c.toast = Some(Toast {
        label: String::new(),
        what: Stopped::Song,
        since: t0,
    });
    assert!(c.needs_beat(false));
    c.beat(t0 + Duration::from_millis(3900), false);
    assert!(c.toast.is_some());
    c.beat(t0 + TOAST_FOR, false);
    assert!(c.toast.is_none());
    assert!(!c.needs_beat(false), "idle: no timer");
}

/// AC-FP-11 (motion): the widget rises 12 px with a spring over 280 ms and the frames stop when it is there;
/// reduced motion is instant.
#[test]
fn ac_fp_11_the_entrance_springs_twelve_px_and_stops() {
    let t0 = Instant::now();
    // (the motion clock reads the process-wide "reduce motion" switch: when this process
    // runs with it on — the OS's setting, read by another test — only the reduced half)
    let mut c = Current::default();
    c.enter(true, t0, false);
    assert!(c.moving());
    if !motion::reduced() {
        assert_eq!(c.rise_px(), motion::TOAST_ENTER.dy);
        c.frame(t0 + Duration::from_millis(100));
        assert!(c.rise_px() > 0.0 && c.rise_px() < motion::TOAST_ENTER.dy);
    }
    c.frame(t0 + motion::TOAST);
    assert!(!c.moving(), "no frames once it is there");
    assert_eq!(c.rise_px(), 0.0);
    let mut c = Current::default();
    c.enter(true, t0, true);
    assert!(!c.moving(), "reduced motion: instant");
}

/// AC-UXF-1: the song stage's chrome stays while paused, while a button is down (a scrub or
/// slider drag), over any of its regions, or while something holds it; a hover or key
/// restarts the clock.
#[test]
fn ac_uxf_1_the_song_chrome_stays_while_paused_pressed_or_over() {
    let mut c = Current::default();
    let t0 = Instant::now();
    c.expand(t0);
    assert!(c.may_hide(false, true));
    assert!(!c.may_hide(false, false), "paused: it stays");
    assert!(
        !c.may_hide(true, true),
        "held (context menu, focus, panel, dialog)"
    );
    c.pressed = true;
    assert!(!c.may_hide(false, true), "a drag keeps it");
    c.pressed = false;
    c.over.set(region::CONTROLS, true);
    c.over.set(region::TOP, true);
    c.over.set(region::TOP, false);
    assert!(!c.may_hide(false, true), "still over the controls");
    c.over.set(region::CONTROLS, false);
    assert!(c.may_hide(false, true));
    // a click or key restarts the clock
    c.touch(t0 + IDLE);
    c.beat(t0 + IDLE, true);
    assert!(c.chrome, "touched at t0 + IDLE: not idle yet");
}

/// AC-UXF-1 (review): the song stage opened again starts with no region held, whatever the
/// pointer was on when it collapsed.
#[test]
fn ac_uxf_1_a_collapsed_song_stage_forgets_the_hover() {
    let mut c = Current::default();
    let t0 = Instant::now();
    c.expand(t0);
    c.over.set(region::TOP, true);
    c.expanded = false;
    c.expand(t0);
    assert!(c.may_hide(false, true));
}

/// AC-FP-8: the song stage's chrome hides like the Viewer's, never with the panel open.
#[test]
fn ac_fp_8_the_song_chrome_hides_like_the_viewers() {
    let mut c = Current::default();
    let t0 = Instant::now();
    c.expand(t0);
    assert!(!c.may_hide(true, true), "the panel keeps it");
    assert!(c.may_hide(false, true));
    c.beat(t0 + IDLE, true);
    assert!(!c.chrome);
    c.moved(Point::new(3.0, 4.0), t0 + IDLE);
    assert!(c.chrome);
}
