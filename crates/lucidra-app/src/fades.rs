// SPDX-License-Identifier: GPL-3.0-or-later
//! The soft fades of the floating widgets (owner 2026-12-12 "next work"; `docs/design/motion.md`
//! §3: `CHROME_IN` 150 / `CHROME_OUT` 180, `MENU` 140 in / 100 out, `PANEL` 200 / 150; reduced
//! motion and the CPU renderer: instant). Each fader follows what the state asks for after every
//! update ([`Fades::follow`]); the views read [`Fades::alpha`]. The frame clock runs only while
//! one of them moves (`App::subscription`); at rest the views draw exactly as before (alpha 1 or
//! nothing), so goldens and idle are untouched.
use std::time::Instant;

use iced::{Point, Vector};
use lucidra_kit::fade::{Fader, Shift};
use lucidra_kit::motion;

use crate::app::{Modal, State};
use crate::context::{Menu, Place, SubMenu};

/// What each fader follows: (its page is shown, its chrome is asked for).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Targets {
    pub viewer: (bool, bool),
    pub video: (bool, bool),
    pub song: (bool, bool),
    pub panel: bool,
    /// The dialog over the page (`Modal::None`: none).
    pub modal: Modal,
}

impl Targets {
    /// What `state` shows now.
    pub fn of(state: &State) -> Targets {
        let v = &state.video;
        let viewer = state.viewer.shown && !v.covers();
        let song = !v.covers() && !state.viewer.shown && state.song_expanded();
        Targets {
            viewer: (viewer, state.viewer.chrome && !state.viewer.zen),
            video: (v.covers(), v.chrome || v.failure.is_some()),
            song: (song, state.current.chrome || state.player.failure.is_some()),
            panel: state.settings.player.panel && state.expanded(),
            modal: state.modal,
        }
    }
}

/// `f` turns from `before` to `now`: with its page at once (a page is instant), else softly.
fn turn(f: &mut Fader, before: (bool, bool), now: (bool, bool), t: Instant) {
    let on = now.0 && now.1;
    match before.0 != now.0 {
        true => f.jump(on, t),
        false => {
            let _ = f.set(on, t);
        }
    }
}

/// The fades in flight.
#[derive(Debug, Clone)]
pub struct Fades {
    pub viewer: Fader,
    pub video: Fader,
    pub song: Fader,
    pub panel: Fader,
    pub menu: Fader,
    /// The menu fading out after a dismissal (drawn, not live).
    pub leaving: Option<Menu>,
    /// The open menu's spot and target (a new one fades in anew; its rows may change while it
    /// is open, as the Player's gains Audio when tracks arrive, without a new fade).
    menu_key: Option<(Point, Place)>,
    /// A dialog's dim and card (`motion::DIALOG`), and the one fading out after a close.
    pub dialog: Fader,
    pub leaving_modal: Option<Modal>,
    /// The open submenu (`motion::SUBMENU`, opacity only), the one fading out after it closed
    /// while its menu stayed, and the one shown now (to tell a new one from the same).
    pub sub: Fader,
    pub leaving_sub: Option<SubMenu>,
    sub_shown: Option<SubMenu>,
}

impl Fades {
    /// At rest on `targets` (a new window: nothing fades in).
    pub fn new(targets: Targets, now: Instant) -> Fades {
        let on = |(page, chrome): (bool, bool)| page && chrome;
        Fades {
            viewer: Fader::new(motion::CHROME, on(targets.viewer), now),
            video: Fader::new(motion::CHROME, on(targets.video), now),
            song: Fader::new(motion::CHROME, on(targets.song), now),
            panel: Fader::new(motion::PANEL, targets.panel, now),
            menu: Fader::new(motion::WIDGET, false, now),
            leaving: None,
            menu_key: None,
            dialog: Fader::new(motion::DIALOG, targets.modal != Modal::None, now),
            leaving_modal: None,
            sub: Fader::new(motion::SUBMENU, false, now),
            leaving_sub: None,
            sub_shown: None,
        }
    }

    /// After an update: every fader turns toward what the state shows now (`now_t`, it showed
    /// `before`). A page that opens or closes (the Viewer, the Player) takes its chrome with it
    /// at once.
    pub fn follow(&mut self, before: Targets, now_t: Targets, menu: Option<&Menu>, now: Instant) {
        turn(&mut self.viewer, before.viewer, now_t.viewer, now);
        turn(&mut self.video, before.video, now_t.video, now);
        turn(&mut self.song, before.song, now_t.song, now);
        let _ = self.panel.set(now_t.panel, now);
        self.follow_dialog(before.modal, now_t.modal, now);
        // the menu: a new one fades in; one closed by a choice is gone at once (the result
        // shows); a dismissed one (`dismiss`) fades out
        let key = menu.map(|m| (m.at, m.place.clone()));
        let changed = key != self.menu_key;
        if changed {
            let open = key.is_some();
            self.menu_key = key;
            match open {
                true => {
                    self.leaving = None;
                    self.menu.jump(false, now);
                    let _ = self.menu.set(true, now);
                }
                false if self.leaving.is_some() => {
                    let _ = self.menu.set(false, now);
                }
                false => self.menu.jump(false, now),
            }
        }
        self.follow_sub(menu, changed, now);
        self.drop_finished();
    }

    /// A dialog opens (fades in from clear), closes (fades out, drawn as it was) or turns into
    /// another one at once (Settings under its Remove confirm: only the confirm is new).
    fn follow_dialog(&mut self, before: Modal, now_m: Modal, now: Instant) {
        // Remove folder's confirm over the Settings page it was asked from: only the confirm
        // fades (in, and out back to Settings); Settings itself stays
        let confirm = |m: Modal, p: Modal| matches!((m, p), (Modal::RemoveFolder(_, Some(a)), Modal::Settings(b)) if a == b);
        match (before == Modal::None, now_m == Modal::None) {
            (true, false) => {
                // (opened again while it fades out: from where it is, no blink)
                if self.leaving_modal != Some(now_m) || !self.dialog.visible() {
                    self.dialog.jump(false, now);
                }
                self.leaving_modal = None;
                let _ = self.dialog.set(true, now);
            }
            (false, true) => {
                self.leaving_modal = Some(before);
                let _ = self.dialog.set(false, now);
            }
            (false, false) if before != now_m && confirm(now_m, before) => {
                self.leaving_modal = None;
                self.dialog.jump(false, now);
                let _ = self.dialog.set(true, now);
            }
            (false, false) if before != now_m && confirm(before, now_m) => {
                self.leaving_modal = Some(before);
                let _ = self.dialog.set(false, now);
            }
            (false, false) if before != now_m => {
                self.leaving_modal = None;
                self.dialog.jump(true, now);
            }
            _ => {}
        }
    }

    /// A submenu opens (fades in), or closes while its menu stays (fades out, drawn as it was);
    /// the menu closing takes it along (a choice: at once; a dismissal: with the menu's fade).
    fn follow_sub(&mut self, menu: Option<&Menu>, menu_changed: bool, now: Instant) {
        // no menu, or another one: nothing of the last one's submenu goes on (a leaving menu
        // draws its own submenu with its own fade)
        if menu.is_none() || menu_changed {
            self.sub_shown = None;
            self.leaving_sub = None;
            self.sub.jump(false, now);
        }
        let Some(menu) = menu else { return };
        let same = |a: Option<SubMenu>, b: Option<SubMenu>| {
            a.map(|s| (s.parent, s.sub)) == b.map(|s| (s.parent, s.sub))
        };
        let (before, now_s) = (self.sub_shown, menu.sub);
        self.sub_shown = now_s;
        if same(before, now_s) {
            return;
        }
        match (now_s, before) {
            (Some(_), _) => {
                self.leaving_sub = None;
                self.sub.jump(false, now);
                let _ = self.sub.set(true, now);
            }
            (None, Some(old)) => {
                self.leaving_sub = Some(old);
                let _ = self.sub.set(false, now);
            }
            (None, None) => {}
        }
    }

    /// The dialog to draw now: the open one, or the one fading out, with its opacity and its
    /// growth (0.98 -> 1 about `centre` as it opens; leaving is opacity only).
    pub fn dialog_look(&self, open: Modal, centre: Point) -> Option<(Modal, f32, Shift)> {
        // (a confirm leaving back to Settings: Settings is steady, see `confirm_leaving`)
        if open != Modal::None && self.leaving_modal.is_some() {
            return Some((open, 1.0, Shift::NONE));
        }
        let (modal, on) = match (open, self.leaving_modal) {
            (Modal::None, Some(m)) if self.dialog.visible() => (m, false),
            (Modal::None, _) => return None,
            (m, _) => (m, true),
        };
        let alpha = Fades::alpha(&self.dialog, on);
        let grow = 1.0 - self.dialog.rest(1.0 - motion::OPEN_SCALE);
        Some((modal, alpha, Shift::grow(grow, centre)))
    }

    /// The Remove-folder confirm fading out over the Settings page it was asked from (`open` is
    /// that page): the copy to draw, its opacity (exits do not move).
    pub fn confirm_leaving(&self, open: Modal) -> Option<(Modal, f32, Shift)> {
        let m = self
            .leaving_modal
            .filter(|_| open != Modal::None && self.dialog.visible())?;
        Some((m, Fades::alpha(&self.dialog, false), Shift::NONE))
    }

    /// The submenu to draw now: the open one (`live`), or the one fading out, and its opacity.
    pub fn sub_look(&self, open: Option<SubMenu>) -> Option<(SubMenu, f32)> {
        match (open, self.leaving_sub) {
            (Some(s), _) => Some((s, Fades::alpha(&self.sub, true))),
            (None, Some(s)) if self.sub.visible() => Some((s, Fades::alpha(&self.sub, false))),
            _ => None,
        }
    }

    /// The open menu is dismissed (a press outside, Esc): it fades out from where it is.
    pub fn dismiss(&mut self, menu: Menu) {
        self.leaving = Some(menu);
    }

    /// A frame of the clock.
    pub fn tick(&mut self, now: Instant) {
        for f in [
            &mut self.viewer,
            &mut self.video,
            &mut self.song,
            &mut self.panel,
            &mut self.menu,
            &mut self.dialog,
            &mut self.sub,
        ] {
            f.tick(now);
        }
        self.drop_finished();
    }

    fn drop_finished(&mut self) {
        if self.leaving.is_some() && !self.menu.visible() {
            self.leaving = None;
        }
        if self.leaving_modal.is_some() && !self.dialog.visible() {
            self.leaving_modal = None;
        }
        if self.leaving_sub.is_some() && !self.sub.visible() {
            self.leaving_sub = None;
        }
    }

    /// One of them moves: the frame clock is wanted (only then: idle CPU 0).
    pub fn moving(&self) -> bool {
        [
            self.viewer,
            self.video,
            self.song,
            self.panel,
            self.menu,
            self.dialog,
            self.sub,
        ]
        .iter()
        .any(Fader::moving)
    }

    /// `f`'s opacity for a thing the state shows (`on`) or not: at rest exactly 1 or 0, so a
    /// state built without updates (goldens, tests) draws as it always has.
    pub fn alpha(f: &Fader, on: bool) -> f32 {
        match f.moving() {
            true => f.alpha(),
            false => f32::from(u8::from(on)),
        }
    }

    /// The open (or leaving) menu's opacity and its growth from `anchor` (0.98 → 1 as it
    /// comes in; leaving is opacity only).
    pub fn menu_look(&self, anchor: Point) -> (f32, Shift) {
        let alpha = match (self.menu.moving(), self.leaving.is_some()) {
            (true, _) => self.menu.alpha(),
            (false, true) => 0.0,
            (false, false) => 1.0,
        };
        let grow = 1.0 - self.menu.rest(1.0 - motion::OPEN_SCALE);
        (alpha, Shift::grow(grow, anchor))
    }

    /// A floating widget's shift while it rises `px` px into place.
    pub fn rise(px: f32) -> Shift {
        Shift::by(Vector::new(0.0, px))
    }
}

/// `build`'s layer at `alpha` (moved by `shift`): as it is at full opacity (no wrapper, the
/// goldens' path), nothing at 0.
pub fn layer<'a, M: 'a>(
    alpha: f32,
    shift: Shift,
    build: impl FnOnce() -> iced::Element<'a, M>,
) -> Option<iced::Element<'a, M>> {
    match alpha {
        a if a <= 0.0 => None,
        a if a >= 1.0 && shift == Shift::NONE => Some(build()),
        a => Some(lucidra_kit::fade::fade(a, shift, build)),
    }
}

/// [`layer`] with no shift, an empty space at 0 (a chrome layer that fades).
pub fn faded<'a, M: 'a>(
    alpha: f32,
    build: impl FnOnce() -> iced::Element<'a, M>,
) -> iced::Element<'a, M> {
    layer(alpha, Shift::NONE, build).unwrap_or_else(|| iced::widget::Space::new().into())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn off() -> Targets {
        Targets {
            viewer: (true, false),
            video: (false, false),
            song: (false, false),
            panel: false,
            modal: Modal::None,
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
        f.tick(ms(180));
        assert!(!f.moving() && !f.viewer.visible(), "gone after 180 ms");
        assert_eq!(Fades::alpha(&f.viewer, false), 0.0);
        // the pointer moves: back in 150 ms
        f.follow(off(), shown, None, ms(1000));
        f.tick(ms(1075));
        assert!(f.moving() && Fades::alpha(&f.viewer, true) < 1.0);
        f.tick(ms(1150));
        assert!(!f.moving());
        assert_eq!(Fades::alpha(&f.viewer, true), 1.0);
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
        assert!(!f.moving());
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
        assert!(shift.scale >= motion::OPEN_SCALE && shift.scale < 1.0);
        assert_eq!(shift.origin, at, "grows from where it opened");
        f.tick(ms(140));
        let (a, shift) = f.menu_look(at);
        assert_eq!((a, shift.scale, f.moving()), (1.0, 1.0, false));
        // dismissed: drawn while it fades out, opacity only
        f.dismiss(menu.clone());
        f.follow(off(), off(), None, ms(500));
        f.tick(ms(550));
        let (a, shift) = f.menu_look(at);
        assert!(f.leaving.is_some() && a > 0.0 && a < 1.0, "{a}");
        assert_eq!(shift.scale, 1.0, "exits do not move");
        f.tick(ms(600));
        assert!(f.leaving.is_none() && !f.moving(), "gone after 100 ms");
        // a choice: gone at once
        f.follow(off(), off(), Some(&menu), ms(700));
        f.tick(ms(900));
        f.follow(off(), off(), None, ms(900));
        assert!(f.leaving.is_none() && !f.moving() && !f.menu.visible());
        // a right-click elsewhere: the old one starts leaving, the new one replaces it
        f.follow(off(), off(), Some(&menu), ms(1000));
        f.tick(ms(1200));
        f.dismiss(menu.clone());
        f.follow(off(), off(), None, ms(1200));
        let other = Menu::new(Place::VideoStage, Point::new(10.0, 10.0), Vec::new(), false);
        f.follow(off(), off(), Some(&other), ms(1210));
        assert!(f.leaving.is_none() && f.menu.on());
        // its rows change while it is open (the Player's menu gains Audio): no new fade
        f.tick(ms(1400));
        assert!(!f.moving());
        let mut grown = other.clone();
        grown.rows.push(crate::context::Row {
            action: crate::context::Action::Speed,
            enabled: true,
            checked: false,
        });
        f.follow(off(), off(), Some(&grown), ms(1410));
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
        assert!(shift.scale >= motion::OPEN_SCALE && shift.scale < 1.0);
        assert_eq!(shift.origin, c);
        f.tick(ms(90));
        let (_, a, shift) = f.dialog_look(Modal::Shortcuts, c).unwrap();
        assert!(a > 0.2 && a < 1.0 && shift.scale > motion::OPEN_SCALE && shift.scale < 1.0);
        f.tick(ms(180));
        let (_, a, shift) = f.dialog_look(Modal::Shortcuts, c).unwrap();
        assert_eq!(
            (a, shift.scale, f.moving()),
            (1.0, 1.0, false),
            "settled: the clock stops"
        );
        // closes: the copy fades 130 ms, no scale
        f.follow(with(Modal::Shortcuts), off(), None, ms(500));
        f.tick(ms(560));
        let (m, a, shift) = f.dialog_look(Modal::None, c).unwrap();
        assert!(
            m == Modal::Shortcuts && a > 0.0 && a < 1.0 && shift.scale == 1.0,
            "{a}"
        );
        f.tick(ms(630));
        assert!(
            f.dialog_look(Modal::None, c).is_none() && !f.moving(),
            "gone after 130 ms"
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
        f.tick(ms(200)); // (the menu has come in)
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
        f.tick(ms(420));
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
        f.tick(ms(680));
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
        f.tick(ms(900));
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

    /// Review (Medium): the Remove-folder confirm asked from Settings fades in and out over
    /// Settings, which stays steady; a dialog opened again while it fades out starts from
    /// where it is.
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
        let (m, a, _) = f.dialog_look(confirm, c).unwrap();
        assert!(
            m == confirm && a < 0.05 && f.moving(),
            "the confirm fades in"
        );
        f.tick(ms(180));
        assert_eq!(f.dialog_look(confirm, c).unwrap().1, 1.0);
        // back to Settings: Settings steady, the confirm leaving over it
        f.follow(with(confirm), with(settings), None, ms(300));
        f.tick(ms(360));
        let (m, a, shift) = f.dialog_look(settings, c).unwrap();
        assert_eq!((m, a, shift), (settings, 1.0, Shift::NONE));
        let (m, a, _) = f.confirm_leaving(settings).unwrap();
        assert!(m == confirm && a > 0.0 && a < 1.0);
        f.tick(ms(500));
        assert!(f.confirm_leaving(settings).is_none() && !f.moving());
        // reopening the sheet while it fades out: no jump back to clear
        f.follow(off(), with(Modal::Shortcuts), None, ms(1000));
        f.tick(ms(1180));
        f.follow(with(Modal::Shortcuts), off(), None, ms(1200));
        f.tick(ms(1230));
        let mid = f.dialog.alpha();
        assert!(mid > 0.0 && mid < 1.0);
        f.follow(off(), with(Modal::Shortcuts), None, ms(1230));
        assert!(
            (f.dialog.alpha() - mid).abs() < 1e-6,
            "turns from where it is"
        );
    }
}
