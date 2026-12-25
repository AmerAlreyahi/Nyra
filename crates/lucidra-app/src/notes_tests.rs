// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::*;

/// AC-ML-5 Appear: a note rises in when asked, stays drawn as a copy while it leaves, is let
/// go after, and the clock is wanted only meanwhile; under reduced motion nothing moves.
#[test]
fn ac_ml_5_a_note_comes_in_leaves_as_a_copy_and_the_clock_stops() {
    lucidra_kit::fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let mut n = Notes::new(t0);
    assert!(!n.moving(t0) && !n.wrap.visible(t0));
    n.follow(
        Asked {
            wrap: Some(Wrap::First),
            ..Asked::default()
        },
        t0,
    );
    assert!(n.moving(t0) && n.wrap.visible(t0) && n.wrap.alpha(t0) < 1.0);
    let in_ = t0 + Duration::from_secs(2);
    assert!(!n.moving(in_) && n.wrap.alpha(in_) == 1.0);
    n.follow(Asked::default(), in_);
    assert!(n.moving(in_), "it leaves softly");
    assert!(
        n.wrap.visible(in_) && n.wrap.value() == Some(&Wrap::First),
        "as a copy"
    );
    let gone = in_ + Duration::from_secs(2);
    n.prune(gone);
    assert!(!n.moving(gone) && !n.wrap.visible(gone) && n.wrap.value().is_none());
    // the volume indicator follows the wheel without restarting its entrance
    let v = |percent| Asked {
        volume: Some(Volume {
            silent: false,
            percent,
            said: None,
        }),
        ..Asked::default()
    };
    n.follow(
        Asked {
            zoom_menu: true,
            ..v(40)
        },
        gone,
    );
    assert!(
        n.zoom_menu.on() && n.zoom_menu.visible(gone),
        "the zoom menu comes in"
    );
    let part = gone + Duration::from_millis(40);
    let a = n.volume.alpha(part);
    n.follow(v(45), part);
    assert_eq!(n.volume.alpha(part), a, "refreshed in place");
    assert_eq!(n.volume.value().map(|v| v.percent), Some(45));
    motion::set_reduced(true);
    let mut n = Notes::new(gone);
    n.follow(
        Asked {
            copied: true,
            ..Asked::default()
        },
        gone,
    );
    assert!(!n.moving(gone) && n.copied.alpha(gone) == 1.0, "instant");
    motion::set_reduced(false);
}

/// AC-ML-5 MENU / Appear: the Player's speed, subtitle and audio menus grow in and leave as a
/// copy (one menu turns into another in place), the resume and error cards likewise; the
/// clock stops after; reduced motion is instant.
#[test]
fn ac_ml_5_the_player_menus_and_cards_come_in_and_leave_as_copies() {
    use crate::video::{Failure, Menu};
    lucidra_kit::fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let mut n = Notes::new(t0);
    n.follow(
        Asked {
            video_menu: Some(Menu::More),
            video_card: Some(Card::Resume(2467.0)),
            ..Asked::default()
        },
        t0,
    );
    assert!(n.moving(t0) && n.video_menu.alpha(t0) < 1.0 && n.video_card.alpha(t0) < 1.0);
    let in_ = t0 + Duration::from_secs(2);
    assert!(!n.moving(in_));
    // the menu closes: it stays as a copy while it leaves
    n.follow(
        Asked {
            video_card: Some(Card::Failure(Failure::Unplayable("x".into()))),
            ..Asked::default()
        },
        in_,
    );
    assert!(n.moving(in_) && n.video_menu.visible(in_));
    assert_eq!(n.video_menu.value(), Some(&Menu::More), "as a copy");
    assert!(
        matches!(n.video_card.value(), Some(Card::Failure(_))),
        "the card turns into the error in place"
    );
    let gone = in_ + Duration::from_secs(2);
    n.prune(gone);
    assert!(!n.video_menu.visible(gone) && !n.moving(gone), "clock off");
    motion::set_reduced(true);
    let mut n = Notes::new(gone);
    n.follow(
        Asked {
            video_menu: Some(Menu::Audio),
            ..Asked::default()
        },
        gone,
    );
    assert!(
        !n.moving(gone) && n.video_menu.alpha(gone) == 1.0,
        "instant"
    );
    motion::set_reduced(false);
}
