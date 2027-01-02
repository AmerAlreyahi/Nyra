// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::*;

fn off() -> Targets {
    Targets {
        viewer: (true, false),
        video: (false, false),
        song: (false, false),
        panel: false,
        info: false,
        modal: Modal::None,
        zoom: false,
        close: false,
        undo: false,
        cast: false,
    }
}

/// AC-FADE-3: the Viewer's chrome fades out over `CHROME_OUT` when it hides after its idle
/// time and in over `CHROME_IN` when the pointer brings it back; the clock is wanted only
/// while it moves; at rest the view's alpha is exactly 1 or 0.
#[test]
fn ac_fade_3_the_chrome_fades_out_and_in_and_then_rests() {
    // (this thread "draws" with wgpu: fades run)
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let shown = Targets {
        viewer: (true, true),
        ..off()
    };
    let mut f = Fades::new(shown, t0);
    assert!(!f.moving());
    assert_eq!(Fades::alpha(&f.viewer, true), 1.0);
    // idle: it hides
    f.follow(shown, off(), None, ms(0));
    assert!(f.moving() && f.viewer.visible());
    f.tick(ms(90));
    let a = Fades::alpha(&f.viewer, false);
    assert!(a > 0.0 && a < 1.0, "{a}");
    f.tick(ms(220));
    assert!(!f.moving() && !f.viewer.visible(), "gone after 220 ms");
    assert_eq!(Fades::alpha(&f.viewer, false), 0.0);
    // the pointer moves: back in 180 ms
    f.follow(off(), shown, None, ms(1000));
    f.tick(ms(1075));
    assert!(f.moving() && Fades::alpha(&f.viewer, true) < 1.0);
    f.tick(ms(1180));
    assert!(!f.moving());
    assert_eq!(Fades::alpha(&f.viewer, true), 1.0);
}

/// AC-ML-5 HERO: a viewer or player coming up over the library grows in (the clock runs, the
/// shift shrinks to nothing) and then rests; going back is at once; the info panel follows its
/// own target.
#[test]
fn ac_ml_5_a_viewer_coming_up_grows_in_and_rests() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let shown = Targets {
        viewer: (true, true),
        ..off()
    };
    let closed = Targets {
        viewer: (false, true),
        ..off()
    };
    let mut f = Fades::new(closed, t0);
    assert!(!f.moving());
    f.follow(closed, shown, None, ms(0));
    f.tick(ms(0)); // (the first drawn frame: the grow begins, AC-OL-4)
    assert!(f.moving() && f.hero.alpha() < 1.0, "it grows in");
    f.tick(ms(60));
    let mid = f.hero.shift(motion::HERO_ENTER, Point::ORIGIN);
    assert!(
        mid.scale > motion::HERO_ENTER.scale && mid.scale < 1.0,
        "{}",
        mid.scale
    );
    f.tick(ms(900));
    assert!(!f.moving());
    assert_eq!(f.hero.shift(motion::HERO_ENTER, Point::ORIGIN).scale, 1.0);
    f.follow(shown, closed, None, ms(1000));
    assert!(!f.moving(), "closing is at once");
    let with_info = Targets {
        info: true,
        ..shown
    };
    f.follow(shown, with_info, None, ms(2000));
    assert!(f.moving() && f.info.on(), "the panel comes in");
}

/// AC-ML-5 HERO (song stage collapse): the stage folding into the pill leaves as a copy that
/// fades out over the library and then is gone (the clock stops); the song's chrome keeps
/// its look meanwhile; a viewer opening over the stage leaves no copy; reduced motion is
/// instant.
#[test]
fn ac_ml_5_the_song_stage_folds_away_as_a_fading_copy() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let none = Targets {
        viewer: (false, false),
        ..off()
    };
    let up = Targets {
        song: (true, true),
        ..none
    };
    let mut f = Fades::new(up, t0);
    assert!(!f.moving() && !f.stage_out.visible());
    f.follow(up, none, None, ms(0));
    assert!(f.stage_out.visible() && f.moving(), "a copy leaves");
    assert!(f.song.on() && !f.song.moving(), "its chrome stays");
    f.tick(ms(100));
    let a = Fades::alpha(&f.stage_out, false);
    assert!(a > 0.0 && a < 1.0, "{a}");
    f.follow(none, none, None, ms(150));
    assert!(f.stage_out.visible(), "an update does not end it");
    f.tick(ms(900));
    f.follow(none, none, None, ms(900));
    f.tick(ms(2000));
    assert!(!f.moving() && !f.stage_out.visible(), "gone, clock off");
    // over a viewer: no copy
    let mut g = Fades::new(up, t0);
    let viewer = Targets {
        viewer: (true, true),
        ..none
    };
    g.follow(up, viewer, None, ms(0));
    assert!(!g.stage_out.visible());
    // reduced motion: instant
    lucidra_kit::motion::set_reduced(true);
    let mut h = Fades::new(up, t0);
    h.follow(up, none, None, ms(0));
    assert!(!h.stage_out.visible() || !h.moving());
    lucidra_kit::motion::set_reduced(false);
}

/// AC-FADE-4: the Viewer opening brings its chrome at once (the page itself is instant);
/// a state that never updated draws at full opacity.
#[test]
fn ac_fade_4_a_new_page_brings_its_chrome_at_once() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    let t0 = Instant::now();
    let closed = Targets {
        viewer: (false, true),
        ..off()
    };
    let mut f = Fades::new(closed, t0);
    let shown = Targets {
        viewer: (true, true),
        ..off()
    };
    f.follow(closed, shown, None, t0);
    // (the chrome is at once; the page itself grows in: HERO)
    assert!(!f.viewer.moving() && f.hero.moving());
    assert_eq!(Fades::alpha(&f.viewer, true), 1.0);
    // a Fades at rest says 1 for what is on, whatever it was made with
    let rest = Fades::new(off(), t0);
    assert_eq!(Fades::alpha(&rest.video, true), 1.0);
}

/// AC-FADE-5: a menu fades in over `OPEN` (140 ms) growing 0.98 -> 1 from where it opened;
/// dismissed (a press outside, Esc) it fades out over `CLOSE` (100 ms) as a drawn-only copy,
/// then is gone and the clock stops; closed by a choice it is gone at once; a new menu
/// replaces a leaving one at once (two menus never stack).
#[test]
fn ac_fade_5_menus_fade_in_grow_and_fade_out_when_dismissed() {
    use crate::context::{Menu, Place};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let at = Point::new(300.0, 200.0);
    let menu = Menu::new(Place::VideoStage, at, Vec::new(), false);
    let mut f = Fades::new(off(), t0);
    f.follow(off(), off(), Some(&menu), t0);
    let (a, shift) = f.menu_look(at);
    assert!(a < 0.05 && f.moving(), "starts clear: {a}");
    assert!(shift.scale >= motion::MENU_ENTER.scale && shift.scale < 1.0);
    assert_eq!(shift.origin, at, "grows from where it opened");
    f.tick(ms(240));
    let (a, shift) = f.menu_look(at);
    assert_eq!((a, shift.scale, f.moving()), (1.0, 1.0, false));
    // dismissed: drawn while it fades out, opacity only
    f.dismiss(menu.clone());
    f.follow(off(), off(), None, ms(500));
    f.tick(ms(550));
    let (a, shift) = f.menu_look(at);
    assert!(f.leaving.is_some() && a > 0.0 && a < 1.0, "{a}");
    assert_eq!(shift.scale, 1.0, "exits do not move");
    f.tick(ms(620));
    assert!(f.leaving.is_none() && !f.moving(), "gone after 120 ms");
    // a choice: gone at once
    f.follow(off(), off(), Some(&menu), ms(700));
    f.tick(ms(1000));
    f.follow(off(), off(), None, ms(1000));
    assert!(f.leaving.is_none() && !f.moving() && !f.menu.visible());
    // a right-click elsewhere: the old one starts leaving, the new one replaces it
    f.follow(off(), off(), Some(&menu), ms(2000));
    f.tick(ms(2300));
    f.dismiss(menu.clone());
    f.follow(off(), off(), None, ms(2300));
    let other = Menu::new(Place::VideoStage, Point::new(10.0, 10.0), Vec::new(), false);
    f.follow(off(), off(), Some(&other), ms(2310));
    assert!(f.leaving.is_none() && f.menu.on());
    // its rows change while it is open (the Player's menu gains Audio): no new fade
    f.tick(ms(2600));
    assert!(!f.moving());
    let mut grown = other.clone();
    grown.rows.push(crate::context::Row {
        action: crate::context::Action::Speed,
        enabled: true,
        checked: false,
    });
    f.follow(off(), off(), Some(&grown), ms(2610));
    assert!(!f.moving(), "AC-FADE-5: no blink when its rows change");
    assert_eq!(f.menu_look(grown.at).0, 1.0);
}

fn with(modal: Modal) -> Targets {
    Targets { modal, ..off() }
}

/// AC-MR-1: a dialog fades in over `DIALOG_OPEN` (180 ms) growing 0.98 -> 1 about the window's
/// centre, its dim with it (one opacity); it fades out over `DIALOG_CLOSE` (130 ms), opacity
/// only, as a drawn copy of what was open; turning into another dialog is at once; the clock
/// stops at the end; at rest the look is exactly 1 (the goldens' path).
#[test]
fn ac_mr_1_a_dialog_fades_in_grows_and_fades_out() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let c = Point::new(640.0, 400.0);
    let mut f = Fades::new(off(), t0);
    assert!(
        f.dialog_look(Modal::None, c).is_none(),
        "no dialog, nothing drawn"
    );
    // opens: first frame clear and small, the focus is the state's (not the fade's)
    f.follow(off(), with(Modal::Shortcuts), None, t0);
    let (m, a, shift) = f.dialog_look(Modal::Shortcuts, c).unwrap();
    assert!(m == Modal::Shortcuts && a < 0.05 && f.moving(), "{a}");
    assert!(shift.scale >= motion::DIALOG_ENTER.scale && shift.scale < 1.0);
    assert_eq!(shift.origin, c);
    assert!(
        (shift.offset.y - motion::DIALOG_ENTER.dy).abs() < 0.5,
        "rises 12 px"
    );
    f.tick(ms(90));
    let (_, a, shift) = f.dialog_look(Modal::Shortcuts, c).unwrap();
    assert!(a > 0.2 && a < 1.0 && shift.scale > motion::DIALOG_ENTER.scale);
    f.tick(ms(300));
    let (_, a, shift) = f.dialog_look(Modal::Shortcuts, c).unwrap();
    assert_eq!(
        (a, shift.scale, f.moving()),
        (1.0, 1.0, false),
        "settled: the clock stops"
    );
    // closes: the copy fades 160 ms, no scale
    f.follow(with(Modal::Shortcuts), off(), None, ms(500));
    f.tick(ms(560));
    let (m, a, shift) = f.dialog_look(Modal::None, c).unwrap();
    assert!(
        m == Modal::Shortcuts && a > 0.0 && a < 1.0 && shift.scale == 1.0,
        "{a}"
    );
    f.tick(ms(660));
    assert!(
        f.dialog_look(Modal::None, c).is_none() && !f.moving(),
        "gone after 160 ms"
    );
    // another dialog replacing the open one is at once
    f.follow(off(), with(Modal::Shortcuts), None, ms(1000));
    f.tick(ms(1200));
    f.tick(ms(1500));
    f.follow(
        with(Modal::Shortcuts),
        with(Modal::Settings(crate::app::SettingsPage::Library)),
        None,
        ms(1500),
    );
    assert!(!f.moving(), "one dialog turning into another is instant");
    // a state that never updated draws a dialog at full opacity
    let rest = Fades::new(off(), t0);
    let (_, a, shift) = rest.dialog_look(Modal::Shortcuts, c).unwrap();
    assert_eq!((a, shift), (1.0, Shift::grow(1.0, c)));
}

/// AC-MR-2: a submenu fades in over `SUBMENU_OPEN` (120 ms) and out over `SUBMENU_CLOSE`
/// (80 ms), opacity only, as a drawn copy while its menu stays; a menu closed by a choice
/// takes it along at once; moving the keyboard's row in it is not a new submenu.
#[test]
fn ac_mr_2_a_submenu_fades_in_and_out() {
    use crate::context::{Action, Row, Sub};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let row = |a| Row {
        action: a,
        enabled: true,
        checked: false,
    };
    let mut menu = Menu::new(
        Place::VideoStage,
        Point::new(10.0, 10.0),
        vec![row(Action::Speed)],
        false,
    );
    let mut f = Fades::new(off(), t0);
    f.follow(off(), off(), Some(&menu), t0);
    f.tick(ms(250)); // (the menu has come in)
    let sub = SubMenu {
        parent: 0,
        sub: Sub::Speed,
        focus: None,
    };
    menu.sub = Some(sub);
    f.follow(off(), off(), Some(&menu), ms(300));
    let (_, a) = f.sub_look(menu.sub).unwrap();
    assert!(a < 0.05 && f.moving(), "starts clear: {a}");
    f.tick(ms(360));
    let (_, a) = f.sub_look(menu.sub).unwrap();
    assert!(a > 0.2 && a < 1.0, "{a}");
    f.tick(ms(480));
    assert_eq!((f.sub_look(menu.sub).unwrap().1, f.moving()), (1.0, false));
    // the keyboard moves inside it: no new fade
    menu.sub = Some(SubMenu {
        focus: Some(2),
        ..sub
    });
    f.follow(off(), off(), Some(&menu), ms(500));
    assert!(!f.moving());
    // it closes while the menu stays: a copy fades out over 80 ms
    menu.sub = None;
    f.follow(off(), off(), Some(&menu), ms(600));
    f.tick(ms(640));
    let (old, a) = f.sub_look(None).unwrap();
    assert!(old.sub == Sub::Speed && a > 0.0 && a < 1.0, "{a}");
    f.tick(ms(700));
    assert!(f.sub_look(None).is_none() && f.leaving_sub.is_none() && !f.moving());
    // the menu closed by a choice: gone at once, no submenu fade of its own
    menu.sub = Some(sub);
    f.follow(off(), off(), Some(&menu), ms(800));
    f.tick(ms(1000));
    f.follow(off(), off(), None, ms(1000));
    assert!(f.sub_look(None).is_none());
}

/// AC-MR-7: reduced motion makes the dialog and the submenu instant, and the frame clock is
/// wanted by none of them at rest.
#[test]
fn ac_mr_7_reduced_motion_makes_dialogs_and_submenus_instant() {
    use crate::context::{Action, Row, Sub};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    motion::set_reduced(true);
    let t0 = Instant::now();
    let c = Point::new(100.0, 100.0);
    let mut f = Fades::new(off(), t0);
    f.follow(off(), with(Modal::Shortcuts), None, t0);
    assert_eq!(
        (f.dialog_look(Modal::Shortcuts, c).unwrap().1, f.moving()),
        (1.0, false)
    );
    f.follow(with(Modal::Shortcuts), off(), None, t0);
    assert!(f.dialog_look(Modal::None, c).is_none() && !f.moving());
    let row = Row {
        action: Action::Speed,
        enabled: true,
        checked: false,
    };
    let mut menu = Menu::new(Place::VideoStage, c, vec![row], false);
    menu.sub = Some(SubMenu {
        parent: 0,
        sub: Sub::Speed,
        focus: None,
    });
    f.follow(off(), off(), Some(&menu), t0);
    assert!(!f.moving());
    motion::set_reduced(false);
    // (the CPU renderer: also instant)
    lucidra_kit::fade::set_cpu(true);
    let mut g = Fades::new(off(), t0);
    g.follow(off(), with(Modal::Shortcuts), None, t0);
    assert!(!g.moving());
}

/// Review (High): hover Speed >, choose 1.5x (the menu goes at once), then right-click
/// elsewhere: the old submenu does not come back to fade out beside the new menu.
#[test]
fn review_a_new_menu_has_no_leftover_submenu() {
    use crate::context::{Action, Row, Sub};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let row = Row {
        action: Action::Speed,
        enabled: true,
        checked: false,
    };
    let mut menu = Menu::new(Place::VideoStage, Point::new(10.0, 10.0), vec![row], false);
    let mut f = Fades::new(off(), t0);
    f.follow(off(), off(), Some(&menu), t0);
    menu.sub = Some(SubMenu {
        parent: 0,
        sub: Sub::Speed,
        focus: None,
    });
    f.follow(off(), off(), Some(&menu), ms(300));
    f.tick(ms(500));
    // a choice: no menu; then a right-click elsewhere
    f.follow(off(), off(), None, ms(600));
    let other = Menu::new(
        Place::VideoStage,
        Point::new(400.0, 300.0),
        vec![row],
        false,
    );
    f.follow(off(), off(), Some(&other), ms(700));
    assert!(f.sub_look(other.sub).is_none() && f.sub_look(None).is_none());
    assert!(f.leaving_sub.is_none());
    f.tick(ms(710));
    assert!(
        !f.moving() || f.menu.moving(),
        "only the new menu's own fade runs"
    );
    f.tick(ms(950));
    assert!(!f.moving());
    // a menu that replaces another one that had its submenu closing
    let mut third = other.clone();
    third.sub = Some(SubMenu {
        parent: 0,
        sub: Sub::Speed,
        focus: None,
    });
    f.follow(off(), off(), Some(&third), ms(1000));
    third.sub = None;
    f.follow(off(), off(), Some(&third), ms(1100));
    assert!(f.leaving_sub.is_some());
    let again = Menu::new(Place::VideoStage, Point::new(5.0, 5.0), vec![row], false);
    f.follow(off(), off(), Some(&again), ms(1110));
    assert!(
        f.sub_look(None).is_none(),
        "the closing submenu did not follow the old menu"
    );
}

/// Review (Medium) and break B1-B4: the Remove-folder confirm asked from Settings fades in
/// and out over a steady Settings; the whole stack closing fades together, all as closed
/// copies; the confirm asked again while it fades out, and Settings still fading in under it,
/// go on from where they are.
#[test]
fn review_the_confirm_fades_over_settings_and_a_reopen_does_not_blink() {
    use crate::app::SettingsPage::Library as Page;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let c = Point::new(640.0, 400.0);
    let (settings, confirm) = (Modal::Settings(Page), Modal::RemoveFolder(7, Some(Page)));
    let mut f = Fades::new(with(settings), t0);
    f.follow(with(settings), with(confirm), None, t0);
    let (m, a, _, inert) = f.confirm_look(confirm, c).unwrap();
    assert!(
        m == confirm && a < 0.05 && !inert && f.moving(),
        "the confirm fades in"
    );
    assert_eq!(f.dialog_look(confirm, c).unwrap().1, 1.0, "Settings stays");
    f.tick(ms(300));
    assert_eq!(f.confirm_look(confirm, c).unwrap().1, 1.0);
    // back to Settings: Settings steady, the confirm leaving over it as a closed copy
    f.follow(with(confirm), with(settings), None, ms(300));
    f.tick(ms(360));
    assert_eq!(f.dialog_look(settings, c).unwrap().1, 1.0);
    let (m, a, _, inert) = f.confirm_look(settings, c).unwrap();
    assert!(m == confirm && a > 0.0 && a < 1.0 && inert);
    // B2: asked again while it fades out: from where it is
    let mid = f.confirm.alpha();
    f.follow(with(settings), with(confirm), None, ms(360));
    assert!((f.confirm.alpha() - mid).abs() < 1e-6, "no blink");
    // B3: Esc, then Esc 40 ms later: Settings fades out from 1, not from the confirm's alpha
    f.follow(with(confirm), with(settings), None, ms(400));
    f.follow(with(settings), off(), None, ms(440));
    assert_eq!(f.dialog.alpha(), 1.0);
    f.tick(ms(500));
    let a = f.dialog_look(Modal::None, c).unwrap().1;
    assert!(a > 0.0 && a < 1.0);
    f.tick(ms(700));
    assert!(!f.moving() && f.dialog_look(Modal::None, c).is_none());
    // B1: the whole stack closing (Ctrl+K from the confirm): both fade, both inert
    let mut f = Fades::new(with(confirm), t0);
    f.follow(with(confirm), off(), None, ms(0));
    f.tick(ms(60));
    let (m, a, _) = f.dialog_look(Modal::None, c).unwrap();
    assert!(m == settings && a > 0.0 && a < 1.0, "Settings fades out");
    let (_, a, _, inert) = f.confirm_look(Modal::None, c).unwrap();
    assert!(a > 0.0 && a < 1.0 && inert);
    f.tick(ms(200));
    assert!(!f.moving() && f.dialog_look(Modal::None, c).is_none());
    // B4: the confirm opened while Settings still fades in: Settings goes on
    let mut f = Fades::new(off(), t0);
    f.follow(off(), with(settings), None, ms(0));
    f.tick(ms(60));
    let mid = f.dialog.alpha();
    f.follow(with(settings), with(confirm), None, ms(60));
    assert!(f.dialog.alpha() == mid && mid < 1.0 && f.dialog.moving());
    f.tick(ms(400));
    assert_eq!(f.dialog_look(confirm, c).unwrap().1, 1.0);
    // reopening the sheet while it fades out: no jump back to clear
    f.follow(off(), with(Modal::Shortcuts), None, ms(1000));
    f.tick(ms(1400));
    f.follow(with(Modal::Shortcuts), off(), None, ms(1500));
    f.tick(ms(1530));
    let mid = f.dialog.alpha();
    assert!(mid > 0.0 && mid < 1.0);
    f.follow(off(), with(Modal::Shortcuts), None, ms(1530));
    assert!(
        (f.dialog.alpha() - mid).abs() < 1e-6,
        "turns from where it is"
    );
}

/// Break B5: back onto a submenu's row while it fades out: it fades back in from where it is.
#[test]
fn review_a_submenu_asked_again_while_it_leaves_does_not_blink() {
    use crate::context::{Action, Row, Sub};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let row = Row {
        action: Action::Speed,
        enabled: true,
        checked: false,
    };
    let mut menu = Menu::new(Place::VideoStage, Point::new(10.0, 10.0), vec![row], false);
    let sub = SubMenu {
        parent: 0,
        sub: Sub::Speed,
        focus: None,
    };
    let mut f = Fades::new(off(), t0);
    f.follow(off(), off(), Some(&menu), t0);
    menu.sub = Some(sub);
    f.follow(off(), off(), Some(&menu), ms(200));
    f.tick(ms(400));
    menu.sub = None;
    f.follow(off(), off(), Some(&menu), ms(500));
    f.tick(ms(540));
    let mid = f.sub.alpha();
    assert!(mid > 0.0 && mid < 1.0);
    menu.sub = Some(sub);
    f.follow(off(), off(), Some(&menu), ms(540));
    assert!((f.sub.alpha() - mid).abs() < 1e-6, "from where it is");
}

/// Owner 2026-12-23 ("motions arent smooth"): the Player's Up next panel moves on every frame of
/// its entrance, from its whole distance to its place (it stood still at the window's edge for
/// two thirds of it, then jumped), and closing it does not move it.
#[test]
fn owner_2026_12_23_the_up_next_panel_moves_on_every_frame() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    motion::set_reduced(false);
    let _ltr = lucidra_kit::dir::scope(false);
    let mut s = State::new(lucidra_core::settings::Settings::default());
    s.video.shown = true;
    s.window_size = iced::Size::new(1280.0, 800.0);
    let panel = |s: &mut State| {
        lucidra_kit::fade::set_cpu(false);
        let _ = s.update(crate::app::Message::Current(crate::current::Msg::Panel));
    };
    if s.settings.player.panel {
        panel(&mut s);
        let _ = s.update(crate::app::Message::Tick(s.now + Duration::from_secs(1)));
    }
    panel(&mut s);
    let x = |s: &State| crate::view::current::panel_shift(s).offset.x;
    assert_eq!(
        x(&s),
        motion::PANEL_ENTER.dx,
        "it starts its whole distance away"
    );
    let start = s.now;
    let mut last = x(&s);
    for ms in (8..=200).step_by(8) {
        let _ = s.update(crate::app::Message::Tick(start + Duration::from_millis(ms)));
        assert!(
            x(&s) < last,
            "at {ms} ms it stands still: {last} -> {}",
            x(&s)
        );
        last = x(&s);
    }
    let _ = s.update(crate::app::Message::Tick(start + Duration::from_secs(1)));
    assert_eq!(x(&s), 0.0);
}

/// The same: a playing film's pictures (a message each) and the mouse do not move the clock of a
/// motion between two frames; with nothing moving, or no frames drawn, the time is the real one.
#[test]
fn owner_2026_12_23_events_between_frames_do_not_move_a_motion() {
    use crate::app::Message;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    motion::set_reduced(false);
    let mut s = State::new(lucidra_core::settings::Settings::default());
    let film = || {
        Message::Video(crate::video::Msg::Engine(
            lucidra_player::video::VideoEvent::Frame,
        ))
    };
    let t = Instant::now();
    let _ = s.update(film());
    assert!(s.now >= t, "at rest: the real time");
    let _ = s.update(Message::ToggleShortcuts);
    assert!(s.animating());
    let frame = Instant::now();
    let _ = s.update(Message::Tick(frame));
    std::thread::sleep(Duration::from_millis(5));
    let _ = s.update(film());
    assert_eq!(s.now, frame, "the motion waits for the next frame");
    // (minimised: no frame is drawn, the time goes on)
    std::thread::sleep(Duration::from_millis(110));
    let _ = s.update(film());
    assert!(s.now > frame);
}

/// The Undo list, folded and unfolded as fast as a hand can click: it turns round where it is and
/// never jumps, ends where the last click left it, and stops the clock. Reduced motion and the CPU
/// renderer: at once, each time.
#[test]
fn the_undo_list_clicked_fast_never_jumps() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    motion::set_reduced(false);
    let at = |open| Targets {
        undo: open,
        ..off()
    };
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let mut f = Fades::new(at(false), t0);
    let (mut open, mut now, mut last) = (false, 0, 0.0f32);
    // (uneven clicks, 8 to 70 ms apart, a frame every 4 ms)
    for click in 0..40u64 {
        f.follow(at(open), at(!open), None, ms(now));
        open = !open;
        for _ in 0..2 + click * 7 % 16 {
            now += 4;
            f.tick(ms(now));
            let a = Fades::alpha(&f.undo, open);
            assert!((0.0..=1.0).contains(&a), "{a}");
            assert!((a - last).abs() < 0.12, "{last} to {a} in 4 ms ({now} ms)");
            last = a;
        }
    }
    f.tick(ms(now + 1000));
    assert!(!f.moving());
    assert_eq!(Fades::alpha(&f.undo, open), f32::from(u8::from(open)));
    // at once
    for (reduced, cpu) in [(true, false), (false, true)] {
        motion::set_reduced(reduced);
        lucidra_kit::fade::set_cpu(cpu);
        for _ in 0..3 {
            now += 2000;
            f.follow(at(open), at(!open), None, ms(now));
            open = !open;
            assert!(!f.moving(), "reduced {reduced}, cpu {cpu}");
            assert_eq!(Fades::alpha(&f.undo, open), f32::from(u8::from(open)));
        }
    }
    motion::set_reduced(false);
    lucidra_kit::fade::set_cpu(false);
}
