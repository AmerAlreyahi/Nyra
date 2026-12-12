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

use crate::app::State;
use crate::context::{Menu, Place};

/// What each fader follows: (its page is shown, its chrome is asked for).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Targets {
    pub viewer: (bool, bool),
    pub video: (bool, bool),
    pub song: (bool, bool),
    pub panel: bool,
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
        // the menu: a new one fades in; one closed by a choice is gone at once (the result
        // shows); a dismissed one (`dismiss`) fades out
        let key = menu.map(|m| (m.at, m.place.clone()));
        if key != self.menu_key {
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
        self.drop_finished();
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
        ] {
            f.tick(now);
        }
        self.drop_finished();
    }

    fn drop_finished(&mut self) {
        if self.leaving.is_some() && !self.menu.visible() {
            self.leaving = None;
        }
    }

    /// One of them moves: the frame clock is wanted (only then: idle CPU 0).
    pub fn moving(&self) -> bool {
        [self.viewer, self.video, self.song, self.panel, self.menu]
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
}
