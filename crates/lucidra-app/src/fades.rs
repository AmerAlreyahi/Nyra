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
    /// The Viewer's info panel is open.
    pub info: bool,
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
            info: viewer && state.settings.viewer.info,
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

/// The base dialog of `m`: Settings under its Remove confirm, else `m`.
pub fn base_of(m: Modal) -> Modal {
    match m {
        Modal::RemoveFolder(_, Some(page)) => Modal::Settings(page),
        m => m,
    }
}

/// The Remove confirm of `m` when it is asked from Settings (over it).
fn confirm_of(m: Modal) -> Option<Modal> {
    matches!(m, Modal::RemoveFolder(_, Some(_))).then_some(m)
}

fn some_base(m: Modal) -> Option<Modal> {
    Some(base_of(m)).filter(|b| *b != Modal::None)
}

/// One dialog layer turns from `before` to `now_m`: in from clear (or from where it is when it
/// is asked again while it fades out), out as a copy, or into another at once.
fn turn_layer(
    f: &mut Fader,
    leaving: &mut Option<Modal>,
    before: Option<Modal>,
    now_m: Option<Modal>,
    now: Instant,
) {
    match (before, now_m) {
        (None, Some(new)) => {
            if *leaving != Some(new) || !f.visible() {
                f.jump(false, now);
            }
            *leaving = None;
            let _ = f.set(true, now);
        }
        (Some(old), None) => {
            *leaving = Some(old);
            let _ = f.set(false, now);
        }
        (Some(old), Some(new)) if old != new => {
            *leaving = None;
            f.jump(true, now);
        }
        _ => {}
    }
}

/// What a layer's fader draws: the open dialog `open` (at rest exactly 1), or the one leaving.
fn look(
    f: &Fader,
    leaving: Option<Modal>,
    open: Option<Modal>,
    centre: Point,
) -> Option<(Modal, f32, Shift)> {
    let (modal, on) = match (open, leaving) {
        (Some(m), _) => (m, true),
        (None, Some(m)) if f.visible() => (m, false),
        _ => return None,
    };
    Some((
        modal,
        Fades::alpha(f, on),
        f.shift(motion::DIALOG_ENTER, centre),
    ))
}

/// The fades in flight.
#[derive(Debug, Clone)]
pub struct Fades {
    pub viewer: Fader,
    pub video: Fader,
    pub song: Fader,
    pub panel: Fader,
    /// The Viewer's info panel (`PANEL`).
    pub info: Fader,
    /// A viewer or player opening over the library (`HERO`).
    pub hero: Fader,
    /// The song stage collapsing to the pill: it leaves as a drawn copy over the library
    /// (`HERO` exit, opacity only), the reverse of the grow-in (AC-ML-5).
    pub stage_out: Fader,
    pub menu: Fader,
    /// The menu fading out after a dismissal (drawn, not live).
    pub leaving: Option<Menu>,
    /// The open menu's spot and target (a new one fades in anew; its rows may change while it
    /// is open, as the Player's gains Audio when tracks arrive, without a new fade).
    menu_key: Option<(Point, Place)>,
    /// A dialog's dim and card (`motion::DIALOG`), and the one fading out after a close.
    /// (the base dialog: Settings, the `?` sheet, a Remove confirm asked from the tree)
    pub dialog: Fader,
    pub leaving_modal: Option<Modal>,
    /// The Remove-folder confirm asked from Settings, over it (its own fade; Settings stays).
    pub confirm: Fader,
    pub leaving_confirm: Option<Modal>,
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
            info: Fader::new(motion::PANEL, targets.info, now),
            hero: Fader::new(motion::HERO, false, now),
            stage_out: Fader::new(motion::HERO, false, now),
            menu: Fader::new(motion::WIDGET, false, now),
            leaving: None,
            menu_key: None,
            dialog: Fader::new(motion::DIALOG, base_of(targets.modal) != Modal::None, now),
            leaving_modal: None,
            confirm: Fader::new(motion::DIALOG, confirm_of(targets.modal).is_some(), now),
            leaving_confirm: None,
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
        // (a song stage that closes keeps its chrome as it was: it leaves as a copy of itself)
        let stage_leaving = !now_t.song.0 && (before.song.0 || self.stage_out.visible());
        match (now_t.song.0, stage_leaving) {
            (true, _) => turn(&mut self.song, before.song, now_t.song, now),
            (false, false) if self.song.visible() => self.song.jump(false, now),
            _ => {}
        }
        let _ = self.panel.set(now_t.panel, now);
        let _ = self.info.set(now_t.info, now);
        // a viewer or player coming up grows in; leaving is at once (the library is there)
        let media = |t: Targets| t.viewer.0 || t.video.0 || t.song.0;
        match (media(before), media(now_t)) {
            (false, true) => {
                self.hero.jump(false, now);
                let _ = self.hero.set(true, now);
            }
            (_, false) => self.hero.jump(false, now),
            _ => {}
        }
        // the song stage folding into the pill: a copy of it fades out over the library
        match (before.song.0 && !now_t.song.0, media(now_t)) {
            (true, false) => {
                self.stage_out.jump(true, now);
                let _ = self.stage_out.set(false, now);
            }
            (_, true) => self.stage_out.jump(false, now),
            _ => {}
        }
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

    /// Dialogs follow `Modal`: the base one (Settings, the `?` sheet) and, over Settings, the
    /// Remove confirm each have their own fade. A dialog opens (fades in from clear), closes
    /// (fades out as a drawn copy) or turns into another base dialog at once. The whole stack
    /// closing (Settings and its confirm) fades together.
    fn follow_dialog(&mut self, before: Modal, now_m: Modal, now: Instant) {
        turn_layer(
            &mut self.dialog,
            &mut self.leaving_modal,
            some_base(before),
            some_base(now_m),
            now,
        );
        turn_layer(
            &mut self.confirm,
            &mut self.leaving_confirm,
            confirm_of(before),
            confirm_of(now_m),
            now,
        );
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
            (Some(new), _) => {
                // (back onto its row while it fades out: from where it is, no blink)
                let back = self.leaving_sub.is_some_and(|l| same(Some(l), Some(new)));
                if !back || !self.sub.visible() {
                    self.sub.jump(false, now);
                }
                self.leaving_sub = None;
                let _ = self.sub.set(true, now);
            }
            (None, Some(old)) => {
                self.leaving_sub = Some(old);
                let _ = self.sub.set(false, now);
            }
            (None, None) => {}
        }
    }

    /// The base dialog to draw now: the open one, or the one fading out (a closed copy), with
    /// its opacity and its growth (0.98 -> 1 about `centre` as it opens; leaving is opacity
    /// only). `open` is `state.modal`.
    pub fn dialog_look(&self, open: Modal, centre: Point) -> Option<(Modal, f32, Shift)> {
        look(&self.dialog, self.leaving_modal, some_base(open), centre)
    }

    /// The Remove confirm over Settings to draw now (open, or a closed copy fading out: the
    /// `bool`), with its opacity and growth.
    pub fn confirm_look(&self, open: Modal, centre: Point) -> Option<(Modal, f32, Shift, bool)> {
        let (m, a, shift) = look(
            &self.confirm,
            self.leaving_confirm,
            confirm_of(open),
            centre,
        )?;
        Some((m, a, shift, confirm_of(open).is_none()))
    }

    /// The submenu to draw now: the open one (`live`), or the one fading out, and its opacity.
    pub fn sub_look(&self, open: Option<SubMenu>) -> Option<(SubMenu, f32)> {
        match (open, self.leaving_sub) {
            (Some(s), _) => Some((s, Fades::alpha(&self.sub, true))),
            (None, Some(s)) if self.sub.visible() => Some((s, Fades::alpha(&self.sub, false))),
            _ => None,
        }
    }

    /// How far (px, 0 once in) the submenu still is from its place, toward its parent (the view
    /// moves it that way: left of a submenu on the right, in either direction).
    pub fn sub_slide(&self) -> f32 {
        self.sub
            .shift(motion::SUBMENU_ENTER, Point::ORIGIN)
            .offset
            .x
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
            &mut self.info,
            &mut self.hero,
            &mut self.stage_out,
            &mut self.menu,
            &mut self.dialog,
            &mut self.confirm,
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
        if self.leaving_confirm.is_some() && !self.confirm.visible() {
            self.leaving_confirm = None;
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
            self.info,
            self.hero,
            self.stage_out,
            self.menu,
            self.dialog,
            self.confirm,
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
        (alpha, self.menu.shift(motion::MENU_ENTER, anchor))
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

/// A bar of media chrome at `alpha`: faded and riding `CHROME_SHIFT` px toward its `edge` while
/// it shows or hides (AC-ML-5); in place at 1, an empty space at 0.
pub fn chrome<'a, M: 'a>(
    alpha: f32,
    edge: lucidra_kit::anim::Edge,
    build: impl FnOnce() -> iced::Element<'a, M>,
) -> iced::Element<'a, M> {
    layer(alpha, lucidra_kit::anim::bar_shift(alpha, edge), build)
        .unwrap_or_else(|| iced::widget::Space::new().into())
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
            info: false,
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
}
