// SPDX-License-Identifier: GPL-3.0-or-later
//! Group opacity for floating widgets (`docs/design/motion.md` §4 "Subtree fade", README §4.7
//! "GPU note"): iced 0.14 cannot draw a group of widgets at an opacity, so a subtree fades by
//! having **every colour it draws with multiplied by the scope's alpha** — the kit's theme
//! (`themes::current` / `themes::c` answer a faded copy inside a scope), the fixed tokens the
//! chrome uses ([`apply`]), images ([`alpha`] as their opacity) and the Liquid Glass (its coverage,
//! `glass::draw`). The scope is open both while the subtree's view is **built** ([`scoped`]: text
//! colours are chosen then) and while it is **drawn** ([`drawn`]: style closures run then).
//!
//! A scope can also move its subtree by a few px or scale it about a point while it fades in
//! (motion tokens: ≤ 4 px, ≥ 0.98); only the drawing moves (layout and hit areas stay put for
//! the 140–200 ms it lasts).
//!
//! Cost: none at rest (alpha 1 is the unscoped path: goldens are unaffected). While a fade runs,
//! the subtree is drawn as usual with other colours: no offscreen texture, no extra pass; the
//! faded themes are made once per (theme, step) and kept (at most 12 × [`STEPS`] small structs).
//! Works the same on both renderers; the app keeps the CPU renderer instant (it has no frame to
//! spare for a fade, `motion` header).
// ponytail: each widget fades on its own (a label over a half-faded card shows a little of the
// card through it mid-fade), not as one flattened group; render the subtree to a texture and
// composite it if a real group opacity is ever needed (wgpu only).
use std::cell::{Cell, RefCell};

use iced::advanced::layout::Layout;
use iced::advanced::widget::Tree;
use iced::advanced::{Renderer as _, renderer};
use iced::{Color, Element, Point, Rectangle, Transformation, Vector, mouse};

use super::themes::{Colours, Theme};
use super::wrap;

/// Opacity steps a fade is quantised to (1/32: below what the eye sees in a 140 ms fade).
pub const STEPS: u8 = 32;

/// How a scope moves its subtree's drawing: by `offset` (px), scaled by `scale` about `origin`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shift {
    pub offset: Vector,
    pub scale: f32,
    pub origin: Point,
    /// Scale about the centre of what is drawn (`origin` is ignored): a tile or a card that is
    /// not placed by the caller (a grid item entering, a pressed button).
    pub centre: bool,
    /// Clip the moved drawing to where the content was laid out (a screen sliding over its
    /// pane must not bleed over the neighbours).
    pub clip: bool,
}

impl Shift {
    pub const NONE: Shift = Shift {
        offset: Vector::ZERO,
        scale: 1.0,
        origin: Point::ORIGIN,
        centre: false,
        clip: false,
    };

    /// The same, scaling about the centre of the content as it is laid out.
    pub fn centred(self) -> Shift {
        Shift {
            centre: true,
            ..self
        }
    }

    /// The same, clipped to the laid-out bounds.
    pub fn clipped(self) -> Shift {
        Shift { clip: true, ..self }
    }

    /// Moved by `offset` px.
    pub fn by(offset: Vector) -> Shift {
        Shift {
            offset,
            ..Shift::NONE
        }
    }

    /// Scaled by `scale` about `origin` (a menu grows from its anchor corner).
    pub fn grow(scale: f32, origin: Point) -> Shift {
        Shift {
            scale,
            origin,
            ..Shift::NONE
        }
    }

    fn is_none(&self) -> bool {
        self.offset == Vector::ZERO && self.scale == 1.0
    }

    fn transformation(&self) -> Transformation {
        let o = Vector::new(self.origin.x, self.origin.y);
        Transformation::translate(o.x + self.offset.x, o.y + self.offset.y)
            * Transformation::scale(self.scale)
            * Transformation::translate(-o.x, -o.y)
    }

    /// `r` where this shift draws it.
    pub fn map(&self, r: Rectangle) -> Rectangle {
        if self.is_none() {
            return r;
        }
        let s = self.scale;
        Rectangle {
            x: self.origin.x + (r.x - self.origin.x) * s + self.offset.x,
            y: self.origin.y + (r.y - self.origin.y) * s + self.offset.y,
            width: r.width * s,
            height: r.height * s,
        }
    }
}

thread_local! {
    /// The open scope's step (`STEPS` = opaque, no scope).
    static STEP: Cell<u8> = const { Cell::new(STEPS) };
    /// The open draw scope's shift (rectangles a widget hands the GPU itself, as the glass does,
    /// follow it).
    static SHIFT: Cell<Shift> = const { Cell::new(Shift::NONE) };
    /// This thread draws with the CPU renderer, or has not drawn yet (goldens, tests): fades
    /// are instant there until a wgpu renderer is seen.
    static CPU: Cell<bool> = const { Cell::new(true) };
    /// Faded copies of the themes: (theme, step) → its copy.
    static FADED: RefCell<Vec<(usize, u8, &'static Theme)>> = const { RefCell::new(Vec::new()) };
}

/// `alpha` (0..1) as a step: 0 only when it is 0, `STEPS` only when it is 1.
fn step(alpha: f32) -> u8 {
    let a = alpha.clamp(0.0, 1.0);
    if a >= 1.0 {
        STEPS
    } else if a <= 0.0 {
        0
    } else {
        ((a * f32::from(STEPS)).round() as u8).clamp(1, STEPS - 1)
    }
}

/// The open scope's alpha (1 outside a scope).
pub fn alpha() -> f32 {
    f32::from(STEP.get()) / f32::from(STEPS)
}

/// A fade is open (something is drawn at less than full opacity).
pub fn fading() -> bool {
    STEP.get() < STEPS
}

/// `c` at the open scope's opacity (fixed tokens: the chrome's faces, a scrim).
pub fn apply(c: Color) -> Color {
    match STEP.get() {
        STEPS => c,
        _ => Color {
            a: c.a * alpha(),
            ..c
        },
    }
}

/// Notes which renderer draws on this thread (the chrome surface and every fade scope call it):
/// on the CPU renderer a fade redraws its whole area per frame with no frame to spare, so
/// [`Fader`]s there jump (the motion header; reduced motion looks the same).
pub fn note_renderer(renderer: &iced::Renderer) {
    let cpu = !matches!(renderer, iced::Renderer::Primary(_));
    if CPU.get() != cpu {
        CPU.set(cpu);
    }
}

/// This thread draws with the CPU renderer (or has not drawn yet), or wgpu runs on a software
/// adapter (lavapipe, llvmpipe, WARP: `glass::software_adapter_known`): no frame to spare for a
/// fade.
// ponytail: a software adapter is only known once glass or a snapshot first asked (the probe
// starts there, not at start-up), so fades before that animate; start the probe earlier if
// lavapipe/WARP users report janky first fades.
pub fn cpu() -> bool {
    CPU.get() || super::glass::software_adapter_known()
}

/// Says which renderer this thread draws with (`note_renderer` does it while drawing; tests of
/// the timing say "GPU" first).
pub fn set_cpu(cpu: bool) {
    CPU.set(cpu);
}

/// The open draw scope's shift.
pub fn shift() -> Shift {
    SHIFT.get()
}

/// `build` with every kit colour at `alpha` (its view: text and icon colours are chosen here).
pub fn scoped<T>(alpha: f32, build: impl FnOnce() -> T) -> T {
    struct Restore(u8);
    impl Drop for Restore {
        fn drop(&mut self) {
            STEP.set(self.0);
        }
    }
    // (a scope inside a scope multiplies, as `drawn` does at draw time)
    let _restore = Restore(STEP.replace(times(step(alpha), STEP.get())));
    build()
}

/// Two steps multiplied (`STEPS` is 1); never 0 from two non-zero steps.
fn times(a: u8, b: u8) -> u8 {
    match (a, b) {
        (0, _) | (_, 0) => 0,
        _ => ((u16::from(a) * u16::from(b) / u16::from(STEPS)) as u8).max(1),
    }
}

/// `content` drawn at `alpha` (its style closures read the faded theme) and moved by `shift`.
/// At alpha 0 nothing is drawn; at 1 with no shift it is the content as it is.
pub fn drawn<'a, M: 'a>(alpha: f32, shift: Shift, content: Element<'a, M>) -> Element<'a, M> {
    wrap::wrap(
        content,
        Drawn {
            step: step(alpha),
            shift,
            live: None,
        },
    )
}

/// `content` drawn moved by what `pose` says at the moment it is drawn (opaque): a thing that has
/// no `update` to be told the time (a tooltip's pill, drawn by iced's overlay).
pub fn moved_by<'a, M: 'a>(
    content: Element<'a, M>,
    pose: impl Fn() -> Shift + 'a,
) -> Element<'a, M> {
    wrap::wrap(
        content,
        Drawn {
            step: STEPS,
            shift: Shift::NONE,
            live: Some(Box::new(pose)),
        },
    )
}

/// [`scoped`] and [`drawn`] together: the subtree `build` makes, at `alpha`, moved by `shift`.
pub fn fade<'a, M: 'a>(
    alpha: f32,
    shift: Shift,
    build: impl FnOnce() -> Element<'a, M>,
) -> Element<'a, M> {
    drawn(alpha, shift, scoped(alpha, build))
}

struct Drawn<'a> {
    step: u8,
    shift: Shift,
    /// The shift as it is when drawn (instead of `shift`).
    live: Option<Box<dyn Fn() -> Shift + 'a>>,
}

impl<M> wrap::Hook<M> for Drawn<'_> {
    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        note_renderer(renderer);
        if self.step == 0 {
            return;
        }
        struct Restore(u8, Shift);
        impl Drop for Restore {
            fn drop(&mut self) {
                STEP.set(self.0);
                SHIFT.set(self.1);
            }
        }
        // (a scope inside a scope multiplies)
        let _restore = Restore(STEP.replace(times(self.step, STEP.get())), SHIFT.get());
        // (about its own centre: the origin is where the content was laid out)
        let base = self.live.as_ref().map_or(self.shift, |f| f());
        let shift = match base.centre {
            true => Shift {
                origin: layout.bounds().center(),
                ..base
            },
            false => base,
        };
        // (clipped: the children's own layers are given the pane as seen before the move, so
        // that after it they land inside the pane; the loose drawing is in a layer of the pane)
        let bounds = layout.bounds();
        let seen = match shift.clip {
            true => viewport
                .intersection(&Rectangle {
                    x: bounds.x - shift.offset.x,
                    y: bounds.y - shift.offset.y,
                    ..bounds
                })
                .unwrap_or(Rectangle::new(Point::ORIGIN, iced::Size::ZERO)),
            false => *viewport,
        };
        let draw = |r: &mut iced::Renderer| {
            content
                .as_widget()
                .draw(tree, r, theme, style, layout, cursor, &seen)
        };
        if shift.is_none() {
            return draw(renderer);
        }
        let outer = SHIFT.get();
        SHIFT.set(Shift {
            offset: outer.offset + shift.offset,
            ..shift
        });
        match (shift.clip, bounds.intersection(viewport)) {
            (false, _) => renderer.with_transformation(shift.transformation(), draw),
            (true, Some(pane)) => renderer.with_layer(pane, |r| {
                r.with_transformation(shift.transformation(), draw)
            }),
            (true, None) => {}
        }
    }
}

/// The theme in use as the open scope draws it (`themes::current` calls this).
pub(crate) fn theme(t: &'static Theme) -> &'static Theme {
    let step = STEP.get();
    if step == STEPS {
        return t;
    }
    let key = t as *const Theme as usize;
    FADED.with_borrow_mut(|faded| {
        if let Some((_, _, f)) = faded.iter().find(|(k, s, _)| *k == key && *s == step) {
            return *f;
        }
        let a = f32::from(step) / f32::from(STEPS);
        // (bounded: one per theme and step, made the first time a fade passes through it)
        let made: &'static Theme = Box::leak(Box::new(Theme {
            c: faded_colours(&t.c, a),
            ..*t
        }));
        faded.push((key, step, made));
        made
    })
}

fn faded_colours(c: &Colours, a: f32) -> Colours {
    let f = |c: Color| Color { a: c.a * a, ..c };
    Colours {
        bg: f(c.bg),
        sidebar: f(c.sidebar),
        widget: f(c.widget),
        dropdown: f(c.dropdown),
        track: f(c.track),
        track_glass: f(c.track_glass),
        canvas_dark: f(c.canvas_dark),
        elevated: f(c.elevated),
        elevated_hover: f(c.elevated_hover),
        elevated_hi: f(c.elevated_hi),
        elevated_border: f(c.elevated_border),
        card_idle: f(c.card_idle),
        card_selected: f(c.card_selected),
        card_ring: c.card_ring.map(f),
        rim: f(c.rim),
        divider: f(c.divider),
        hover: f(c.hover),
        keycap: f(c.keycap),
        keycap_border: f(c.keycap_border),
        text: f(c.text),
        text_sub: f(c.text_sub),
        text_muted: f(c.text_muted),
        accent: f(c.accent),
        accent_soft: f(c.accent_soft),
    }
}

/// The opacity a fade shows at `now`, its state kept by the app: a thing that shows and hides
/// (chrome, a menu, a floating card) follows its `on` with `pace`'s timing, from where it is
/// and how fast it goes. The frame clock is wanted only while [`Fader::moving`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fader {
    shown: super::motion::Shown,
    /// How open at the last `set` / `tick` (past 1 a little while a spring settles).
    pos: f32,
    at: std::time::Instant,
}

impl Fader {
    /// At rest: shown (`on`) or hidden, no motion.
    pub fn new(pace: super::motion::Pace, on: bool, now: std::time::Instant) -> Fader {
        Fader {
            shown: super::motion::Shown::at_rest(pace, on, now),
            pos: if on { 1.0 } else { 0.0 },
            at: now,
        }
    }

    /// Show (`true`) or hide from where it is at `now`; `false` when it was going there already.
    pub fn set(&mut self, on: bool, now: std::time::Instant) -> bool {
        if self.shown.is_open() == on {
            return false;
        }
        if cpu() {
            self.jump(on, now);
            return true;
        }
        match on {
            true => self.shown.open(now),
            false => self.shown.close(now),
        }
        self.tick(now);
        true
    }

    /// Show or hide at once (a chosen menu item: the result is seen immediately).
    pub fn jump(&mut self, on: bool, now: std::time::Instant) {
        *self = Fader::new(self.shown.pace(), on, now);
    }

    /// A frame at `now`: the opacity steps on.
    pub fn tick(&mut self, now: std::time::Instant) {
        self.pos = self.shown.at(now);
        self.at = now;
    }

    /// The opacity at the last `set` / `tick` (0..1).
    pub fn alpha(&self) -> f32 {
        self.pos.clamp(0.0, 1.0)
    }

    /// Asked to be shown (opening or open).
    pub fn on(&self) -> bool {
        self.shown.is_open()
    }

    /// Drawn at all: shown, or still fading out.
    pub fn visible(&self) -> bool {
        self.on() || self.alpha() > 0.0
    }

    /// Still moving as of the last `set` / `tick` (the app keeps the frame clock while any
    /// fader moves).
    pub fn moving(&self) -> bool {
        self.shown.moving(self.at)
    }

    /// How far (0..1) it has come in: a shift of `px` toward its place shrinks to 0 by the end
    /// (negative while the spring is past its place).
    pub fn rest(&self, px: f32) -> f32 {
        match self.on() {
            true => (1.0 - self.pos) * px,
            // (exits are opacity only)
            false => 0.0,
        }
    }

    /// What it asks of the drawing as it enters (`enter`'s scale about `origin` and px): a menu
    /// grows from its anchor, a dialog from its centre, a toast rises. `Shift::NONE` at rest and
    /// on the way out.
    pub fn shift(&self, enter: super::motion::Enter, origin: Point) -> Shift {
        let k = self.rest(1.0);
        Shift {
            offset: Vector::new(enter.dx * k, enter.dy * k),
            scale: 1.0 - (1.0 - enter.scale) * k,
            origin,
            centre: false,
            clip: false,
        }
    }
}

impl super::motion::Moving for Fader {
    fn moving(&self, _now: std::time::Instant) -> bool {
        Fader::moving(self)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::super::motion::{self, Curve};
    use super::super::themes::{self, SAPPHIRE};
    use super::*;

    /// AC-FADE-1: outside a scope nothing changes (the goldens at rest are the same pixels); in
    /// one every theme colour and fixed token is at the scope's opacity, scopes nest by
    /// multiplying, and the step is restored after a panic-free exit.
    #[test]
    fn ac_fade_1_a_scope_fades_every_colour_and_only_inside() {
        themes::set(&SAPPHIRE);
        let plain = themes::c().text;
        assert!(std::ptr::eq(themes::current(), themes::base()));
        assert_eq!(alpha(), 1.0);
        let half = scoped(0.5, || {
            assert!(fading());
            assert_eq!(apply(Color::WHITE).a, 0.5);
            (
                themes::c().text,
                themes::c().accent,
                themes::current().light,
            )
        });
        assert_eq!(half.0.a, plain.a * 0.5);
        assert_eq!((half.0.r, half.0.g, half.0.b), (plain.r, plain.g, plain.b));
        assert_eq!(half.1.a, SAPPHIRE.c.accent.a * 0.5);
        assert!(!half.2, "the theme is the same theme, faded");
        assert_eq!(themes::c().text, plain, "restored");
        assert!(!fading());
        // the copies are made once per (theme, step)
        let a = scoped(0.5, || themes::current() as *const _);
        let b = scoped(0.5, || themes::current() as *const _);
        assert_eq!(a, b);
        // a 0 scope draws nothing; a full one is the plain theme
        assert_eq!(scoped(0.0, alpha), 0.0);
        assert!(scoped(1.0, || std::ptr::eq(
            themes::current(),
            themes::base()
        )));
        // tiny alphas still show (step ≥ 1), almost-1 still fades
        assert!(scoped(0.001, alpha) > 0.0);
        assert!(scoped(0.999, alpha) < 1.0);
        // scopes nest by multiplying, at build time as at draw time
        assert_eq!(scoped(0.5, || scoped(0.5, alpha)), 0.25);
        assert_eq!(scoped(0.5, || scoped(1.0, alpha)), 0.5);
        assert_eq!(scoped(0.5, || scoped(0.0, alpha)), 0.0);
        assert_eq!(alpha(), 1.0);
    }

    /// AC-FADE-2: a fader follows the approved timing — in 150 ms soft (chrome), out 180 ms on
    /// the exit curve, from where it is when it turns; it stops moving at its end (no frame
    /// clock after), and reduced motion is instant.
    #[test]
    fn ac_fade_2_a_fader_follows_the_motion_tokens() {
        motion::set_reduced(false);
        // (on the CPU renderer, and before anything is drawn, a fader jumps)
        let t0 = Instant::now();
        let mut cpu = Fader::new(motion::WIDGET, false, t0);
        cpu.set(true, t0);
        assert_eq!((cpu.alpha(), cpu.moving()), (1.0, false));
        set_cpu(false);
        super::super::glass::assume_hardware();
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut f = Fader::new(motion::CHROME, false, t0);
        assert_eq!((f.alpha(), f.visible(), f.moving()), (0.0, false, false));
        assert!(f.set(true, t0));
        assert!(!f.set(true, t0), "opening already");
        f.tick(ms(40));
        assert!(f.moving() && f.alpha() > 0.0 && f.alpha() < 1.0);
        assert!((f.alpha() - Curve::Soft.ease(40.0 / 180.0)).abs() < 1e-4);
        assert!(f.rest(4.0) > 0.0 && f.rest(4.0) <= 4.0);
        f.tick(ms(180));
        assert_eq!((f.alpha(), f.moving()), (1.0, false));
        assert_eq!(f.rest(4.0), 0.0);
        // out: 180 ms, exits are faster than they come in for menus; opacity only
        f.set(false, ms(1000));
        f.tick(ms(1090));
        assert!(f.visible() && f.moving() && f.alpha() < 1.0);
        assert_eq!(f.rest(4.0), 0.0, "exits do not move");
        let mid = f.alpha();
        f.set(true, ms(1090));
        assert_eq!(f.alpha(), mid, "turns from where it is");
        f.set(false, ms(1100));
        f.tick(ms(1100 + 220));
        assert_eq!((f.alpha(), f.visible(), f.moving()), (0.0, false, false));
        // a spring pace (AC-ML-1): the shift comes in and passes its place a little, opacity never
        let mut sp = Fader::new(motion::DIALOG, false, t0);
        sp.set(true, t0);
        let pose = sp.shift(motion::DIALOG_ENTER, Point::new(10.0, 10.0));
        assert!((pose.scale - 0.9).abs() < 1e-3 && (pose.offset.y - 12.0).abs() < 1e-2);
        let mut past = false;
        for t in 0..=300 {
            sp.tick(ms(t));
            past |= sp.shift(motion::DIALOG_ENTER, Point::ORIGIN).scale > 1.0;
            assert!(sp.alpha() <= 1.0);
        }
        assert!(past && !sp.moving());
        assert_eq!(sp.shift(motion::DIALOG_ENTER, Point::ORIGIN).scale, 1.0);
        // a jump: at once, whatever the pace
        let mut m = Fader::new(motion::WIDGET, true, t0);
        m.jump(false, t0);
        assert_eq!((m.alpha(), m.visible(), m.moving()), (0.0, false, false));
        // reduced motion: instant both ways
        motion::set_reduced(true);
        let mut r = Fader::new(motion::WIDGET, false, t0);
        r.set(true, t0);
        assert_eq!((r.alpha(), r.moving()), (1.0, false));
        r.set(false, t0);
        assert_eq!((r.alpha(), r.visible()), (0.0, false));
        motion::set_reduced(false);
        set_cpu(true);
    }

    /// AC-FADE-1 (review): pictures fade with their scope as colours do — the floating player's
    /// art, the Viewer's minimap picture (and its veil), the scrubber's preview.
    #[test]
    fn ac_fade_1_pictures_fade_with_their_scope() {
        use crate::testing::{self, Direction, ThemeId};
        use iced::widget::container;
        let white = iced::widget::image::Handle::from_rgba(8, 8, vec![255u8; 8 * 8 * 4]);
        let centre = |faded: f32, minimap: bool| {
            let white = white.clone();
            let (w, _, px) = testing::render_rgba(
                move || -> Element<'static, ()> {
                    let pic = fade(faded, Shift::NONE, move || match minimap {
                        true => super::super::floating_toolbar::minimap(
                            white,
                            1.0,
                            80.0,
                            Rectangle::new(Point::ORIGIN, iced::Size::new(1.0, 1.0)),
                        ),
                        false => super::super::now_playing::art(Some(white), 80.0, 0.0),
                    });
                    container(pic)
                        .style(|_| container::Style::default().background(Color::BLACK))
                        .width(160)
                        .height(160)
                        .into()
                },
                iced::Size::new(160.0, 160.0),
                1.0,
                ThemeId::Sapphire,
                Direction::Ltr,
            );
            // the picture's middle
            let i = ((45 * w + 45) * 4) as usize;
            px[i]
        };
        for minimap in [false, true] {
            let (full, half) = (centre(1.0, minimap), centre(0.5, minimap));
            assert!(full > 240, "minimap {minimap}: {full}");
            assert!(half < 200 && half > 60, "minimap {minimap}: half {half}");
        }
    }

    /// A shift moves rectangles the way the transformation draws them.
    #[test]
    fn a_shift_maps_rectangles_like_its_transformation() {
        let r = Rectangle::new(Point::new(100.0, 50.0), iced::Size::new(40.0, 20.0));
        assert_eq!(Shift::NONE.map(r), r);
        let up = Shift::by(Vector::new(0.0, 4.0));
        assert_eq!(up.map(r).y, 54.0);
        let g = Shift::grow(0.98, Point::new(100.0, 50.0));
        let m = g.map(r);
        assert_eq!((m.x, m.y), (100.0, 50.0), "grows from its anchor");
        assert!((m.width - 39.2).abs() < 1e-4);
        let t = g.transformation();
        let p = Point::new(140.0, 70.0) * t;
        assert!((p.x - (m.x + m.width)).abs() < 1e-3 && (p.y - (m.y + m.height)).abs() < 1e-3);
    }
}
