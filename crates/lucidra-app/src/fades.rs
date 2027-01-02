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
    /// The Player is zoomed in (its pill shows).
    pub zoom: bool,
    /// The film's card shows its ✕: the pointer is in its corner, or a control holds the focus.
    pub close: bool,
    /// The Undo toast's list is open (more than one file, so it is a stack).
    pub undo: bool,
    /// The film plays on a TV.
    pub cast: bool,
}

impl Targets {
    /// What `state` shows now.
    pub fn of(state: &State) -> Targets {
        let v = &state.video;
        let viewer = state.viewer.shown && !v.covers();
        let song = !v.covers() && !state.viewer.shown && state.song_expanded();
        Targets {
            viewer: (
                viewer,
                state
                    .viewer
                    .slideshow
                    .controls_visible(state.viewer.chrome, state.viewer.zen),
            ),
            video: (v.covers(), v.chrome || v.failure.is_some()),
            song: (song, state.current.chrome || state.player.failure.is_some()),
            panel: state.sheet_open() && state.expanded(),
            info: viewer && state.settings.viewer.info && state.viewer.slideshow.allows_info(),
            modal: state.modal,
            // (one toast at a time: the volume note replaces the zoom pill)
            zoom: v.zoom_pill_shown(),
            close: state.float_shown() == Some(crate::current::Item::Video)
                && (state.current.over.has(crate::current::region::CLOSE)
                    || lucidra_kit::float_player::holds_close()),
            undo: state.undo.open && state.undo.len() > 1,
            cast: v.cast.active(),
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

/// The base dialog of `m`: Settings under its Remove/XMP confirm, else `m`.
pub fn base_of(m: Modal) -> Modal {
    match m {
        Modal::RemoveFolder(_, Some(page)) | Modal::ConfirmXmp(Some(page)) => Modal::Settings(page),
        m => m,
    }
}

/// The confirm modal of `m` when it is asked from Settings (over it).
fn confirm_of(m: Modal) -> Option<Modal> {
    matches!(
        m,
        Modal::RemoveFolder(_, Some(_)) | Modal::ConfirmXmp(Some(_))
    )
    .then_some(m)
}

fn of_search(m: Modal) -> Option<Modal> {
    (m == Modal::Search).then_some(m)
}

fn some_base(m: Modal) -> Option<Modal> {
    Some(base_of(m)).filter(|b| !matches!(b, Modal::None | Modal::Search))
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
    /// The Player's Up next card (`PANEL`, opacity only).
    pub next: Fader,
    /// The Viewer's info panel (`PANEL`).
    pub info: Fader,
    /// The Player's zoom pill (`CHROME`, opacity only; AC-VZ-3).
    pub zoom: Fader,
    /// The film card's ✕ (`CHROME`, opacity only: calm, no bounce).
    pub float_close: Fader,
    /// The Undo stack folding and unfolding (`EXPAND`): its toasts slide out of the pill and back
    /// (`undo::view`).
    pub undo: Fader,
    /// The Player's stage while the film plays on a TV (`PANEL`, opacity only).
    pub cast: Fader,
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
    /// The search window's dim and card (`motion::DIALOG`, the same as Settings' own), and the
    /// one fading out after it closed.
    pub search: Fader,
    pub leaving_search: Option<Modal>,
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
            next: Fader::new(motion::PANEL, false, now),
            info: Fader::new(motion::PANEL, targets.info, now),
            zoom: Fader::new(motion::CHROME, targets.zoom, now),
            float_close: Fader::new(motion::CHROME, targets.close, now),
            undo: Fader::new(motion::EXPAND, targets.undo, now),
            cast: Fader::new(motion::PANEL, targets.cast, now),
            hero: Fader::new(motion::HERO, false, now),
            stage_out: Fader::new(motion::HERO, false, now),
            menu: Fader::new(motion::WIDGET, false, now),
            leaving: None,
            menu_key: None,
            dialog: Fader::new(motion::DIALOG, some_base(targets.modal).is_some(), now),
            leaving_modal: None,
            search: Fader::new(motion::DIALOG, targets.modal == Modal::Search, now),
            leaving_search: None,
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
        let _ = self.zoom.set(now_t.zoom, now);
        let _ = self.float_close.set(now_t.close, now);
        let _ = self.undo.set(now_t.undo, now);
        let _ = self.cast.set(now_t.cast, now);
        // a viewer or player coming up grows in; leaving is at once (the library is there)
        let media = |t: Targets| t.viewer.0 || t.video.0 || t.song.0;
        match (media(before), media(now_t)) {
            (false, true) => {
                self.hero.jump(false, now);
                // (the grow's clock starts at its first drawn frame, AC-OL-4)
                let _ = self.hero.set_when_drawn(true, now);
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
        self.follow_search(before.modal, now_t, now);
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

    /// The search window fades in and out on its own pace. Another dialog taking its place (its
    /// action: Settings), or a page opening over it (a photo from the results), ends it at once:
    /// two frosted layers never stack.
    fn follow_search(&mut self, before: Modal, now_t: Targets, now: Instant) {
        let of = |m: Modal| (m == Modal::Search).then_some(m);
        turn_layer(
            &mut self.search,
            &mut self.leaving_search,
            of(before),
            of(now_t.modal),
            now,
        );
        let page = now_t.viewer.0 || now_t.video.0 || now_t.song.0;
        if now_t.modal != Modal::Search && (now_t.modal != Modal::None || page) {
            self.search.jump(false, now);
            self.leaving_search = None;
        }
    }

    /// The search window to draw now (its opacity, whether it is closed already and only fading
    /// out, and its growth about the card's `centre`, as a dialog's), or `None`. `open` is
    /// `state.modal`.
    pub fn search_look(&self, open: Modal, centre: Point) -> Option<(f32, bool, Shift)> {
        look(&self.search, self.leaving_search, of_search(open), centre)
            .map(|(_, alpha, shift)| (alpha, open != Modal::Search, shift))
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
            &mut self.next,
            &mut self.info,
            &mut self.zoom,
            &mut self.float_close,
            &mut self.undo,
            &mut self.cast,
            &mut self.hero,
            &mut self.stage_out,
            &mut self.menu,
            &mut self.dialog,
            &mut self.search,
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
        if self.leaving_search.is_some() && !self.search.visible() {
            self.leaving_search = None;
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
        self.undo.moving() || self.moving_behind()
    }

    /// One of them moves behind the bars at the window's foot (the Undo stack is one of those:
    /// its own motion changes nothing its glass frosts, so no snapshot is retaken for it).
    pub fn moving_behind(&self) -> bool {
        [
            self.viewer,
            self.video,
            self.song,
            self.panel,
            self.next,
            self.info,
            self.zoom,
            self.float_close,
            self.cast,
            self.hero,
            self.stage_out,
            self.menu,
            self.dialog,
            self.search,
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
#[path = "fades_tests.rs"]
mod tests;
