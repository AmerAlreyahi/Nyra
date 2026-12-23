// SPDX-License-Identifier: GPL-3.0-or-later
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
    // a spring pace (AC-ML-1): the shift comes in and never passes its place (AC-CH-1), nor does opacity
    let mut sp = Fader::new(motion::DIALOG, false, t0);
    sp.set(true, t0);
    let pose = sp.shift(motion::DIALOG_ENTER, Point::new(10.0, 10.0));
    assert!((pose.scale - 0.9).abs() < 1e-3 && (pose.offset.y - 12.0).abs() < 1e-2);
    for t in 0..=300 {
        sp.tick(ms(t));
        assert!(sp.shift(motion::DIALOG_ENTER, Point::ORIGIN).scale <= 1.0);
        assert!(sp.alpha() <= 1.0);
    }
    assert!(!sp.moving());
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

/// AC-OL-4: a move set with `set_when_drawn` starts at the first frame drawn after it, not at the
/// event that set it: the open grow's first frame is at its start value (scale 0.94) whatever the
/// delay before it. A plain `set` still starts at once.
#[test]
fn ac_ol_4_a_move_starts_at_its_first_drawn_frame() {
    motion::set_reduced(false);
    set_cpu(false);
    super::super::glass::assume_hardware();
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let mut hero = Fader::new(motion::HERO, false, t0);
    assert!(hero.set_when_drawn(true, t0));
    // (the frame is drawn 80 ms after the click: the first one is still the start)
    hero.tick(ms(80));
    let start = hero.shift(motion::HERO_ENTER, Point::ORIGIN);
    assert_eq!(
        hero.alpha(),
        0.0,
        "the first drawn frame is the start value"
    );
    assert!((start.scale - motion::HERO_ENTER.scale).abs() < 1e-6);
    assert!(hero.moving());
    hero.tick(ms(80 + 100));
    assert!(
        hero.alpha() > 0.0 && hero.alpha() < 1.0,
        "it runs from that frame"
    );
    hero.tick(ms(80 + 400));
    assert_eq!((hero.alpha(), hero.moving()), (1.0, false));
    // a plain set starts at the event
    let mut plain = Fader::new(motion::HERO, false, t0);
    plain.set(true, t0);
    plain.tick(ms(80));
    assert!(plain.alpha() > 0.0, "set: from the event");
    set_cpu(true);
}

/// AC-FADE-1 (review): pictures fade with their scope as colours do — the floating player's
/// art, the Viewer's minimap picture (and its veil), the scrubber's preview.
#[test]
fn ac_fade_1_pictures_fade_with_their_scope() {
    use crate::testing::{self, Direction, ThemeId};
    use iced::widget::container;
    let white = crate::upload::handle(8, 8, vec![255u8; 8 * 8 * 4]);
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

/// Owner 2026-12-23 ("motions arent smooth"): the Up next films' pictures stood there solid while
/// their panel was still coming in. Every picture is made by `picture`, which follows the open
/// fade; the few that set an opacity of their own are named here with why.
#[test]
fn owner_2026_12_23_every_picture_follows_its_fade() {
    assert_eq!(scoped(0.5, alpha), 0.5);
    let own = [
        // the old theme's frame, with an opacity of its own (nothing fades around it)
        ("view/mod.rs", "iced::widget::image(picture.clone())"),
        // `picture` itself
        ("fade.rs", "iced::widget::image(handle.into())"),
    ];
    let kit = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut dirs = vec![kit.join("src"), kit.join("../lucidra-app/src")];
    let mut seen = 0;
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let path = e.path();
            let name = path.to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                if !name.ends_with("/testing") {
                    dirs.push(path);
                }
                continue;
            }
            if !name.ends_with(".rs") || name.ends_with("tests.rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for (n, line) in src.lines().enumerate() {
                let code = line.trim_start();
                let made = code.match_indices("image(").any(|(i, _)| {
                    let before = code[..i].chars().next_back();
                    code[..i].ends_with("widget::")
                        || !before.is_some_and(|c| c.is_alphanumeric() || "_:.".contains(c))
                });
                // (`image()` with nothing in it is no picture)
                if code.starts_with("//") || !made || code.contains("image()") {
                    continue;
                }
                seen += 1;
                assert!(
                    own.iter()
                        .any(|(f, c)| name.ends_with(f) && code.contains(c)),
                    "{name}:{}: make it with `fade::picture`: {code}",
                    n + 1
                );
            }
        }
    }
    assert_eq!(seen, own.len(), "the scan finds the two that are allowed");
}
