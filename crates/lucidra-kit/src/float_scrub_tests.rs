// SPDX-License-Identifier: GPL-3.0-or-later
//! The floating player's scrubber (AC-FG-2, `docs/specs/float-glass.md`): the thin kit scrubber
//! on the pill's bottom edge seeks by click and drag, shows its timecode while hovered or
//! dragged, and a press on it never starts the card's own drag.
use iced::advanced::clipboard;
use iced::widget::container;
use iced::{Element, Event, Fill, Point, Size, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

use crate::float_player::{self as fp, FloatPlayer, Press, Words};
use crate::scrubber::{Hover, Scrubber};

#[derive(Debug, Clone, PartialEq)]
enum G {
    Press(Press),
    Seek(f32),
    Done(f32),
    Hover(Option<f32>),
}

const ROOM: Size = Size::new(600.0, 400.0);
/// The pill (420 wide, at the window's top-start): the rail spans 14..406 on a 200 s song, its
/// 14 px band is the card's bottom 14 px.
const SONG: f32 = 200.0;
const RAIL_Y: f32 = fp::PILL_H - 7.0;
fn x_of(seconds: f32) -> f32 {
    14.0 + seconds / SONG * 392.0
}

fn pill(hover: Option<f32>) -> Element<'static, G> {
    let mut scrub = Scrubber::new(SONG, 50.0)
        .on_seek(G::Seek)
        .on_release(G::Done)
        .on_hover(G::Hover);
    if let Some(at) = hover {
        scrub = scrub.hover(Hover {
            at,
            chapter: None,
            thumb: None,
        });
    }
    let card = fp::float_player(
        FloatPlayer {
            size: fp::Size::Pill,
            art: None,
            picture: None,
            title: "Glass Harbour",
            byline: "Nadia Saleh",
            playing: true,
            siblings: (true, true),
            scrub,
            words: Words {
                previous: "Previous",
                play: "Play",
                pause: "Pause",
                next: "Next",
                expand: "Open player",
                stop: "Stop",
            },
            width: fp::WIDTH,
            picture_h: crate::float_player::PICTURE.1,
            close: 0.0,
        },
        G::Press,
    );
    container(card).width(Fill).height(Fill).into()
}

/// A window with the pill; each step is one event with the pointer where it says.
struct Run {
    ui: UserInterface<'static, G, iced::Theme, iced::Renderer>,
    r: iced::Renderer,
}

impl Run {
    fn new() -> Run {
        let mut r = crate::testing::shot::renderer();
        let ui = UserInterface::build(pill(None), ROOM, Cache::default(), &mut r);
        Run { ui, r }
    }
    fn at(&mut self, event: mouse::Event, at: Point) -> Vec<G> {
        let mut out = Vec::new();
        let _ = self.ui.update(
            &[Event::Mouse(event)],
            mouse::Cursor::Available(at),
            &mut self.r,
            &mut clipboard::Null,
            &mut out,
        );
        out
    }
    fn moved(&mut self, at: Point) -> Vec<G> {
        self.at(mouse::Event::CursorMoved { position: at }, at)
    }
    fn press(&mut self, at: Point) -> Vec<G> {
        self.at(mouse::Event::ButtonPressed(mouse::Button::Left), at)
    }
    fn release(&mut self, at: Point) -> Vec<G> {
        self.at(mouse::Event::ButtonReleased(mouse::Button::Left), at)
    }
}

fn seconds(m: &[G]) -> Vec<f32> {
    m.iter()
        .filter_map(|m| match m {
            G::Seek(t) | G::Done(t) => Some(*t),
            _ => None,
        })
        .collect()
}

/// AC-FG-2: a click on the line seeks there, and the card's own drag does not start.
#[test]
fn ac_fg_2_a_click_on_the_line_seeks_and_does_not_grab_the_card() {
    let mut run = Run::new();
    let at = Point::new(x_of(100.0), RAIL_Y);
    let _ = run.moved(at);
    let down = run.press(at);
    assert_eq!(seconds(&down), [100.0], "{down:?}");
    assert!(!down.contains(&G::Press(Press::Grab)), "{down:?}");
    let up = run.release(at);
    assert!(!up.contains(&G::Press(Press::Grab)), "{up:?}");
    // (the control: a press on the card's free space does grab it)
    let free = Point::new(150.0, 8.0);
    let _ = run.moved(free);
    assert!(run.press(free).contains(&G::Press(Press::Grab)));
}

/// AC-FG-2: a drag seeks live along the pointer and does one release (the exact seek) at its
/// end; the card never moves (no Grab) even when the pointer strays off the line.
#[test]
fn ac_fg_2_a_drag_seeks_live_and_ends_with_a_release_without_moving_the_card() {
    let mut run = Run::new();
    let from = Point::new(x_of(20.0), RAIL_Y);
    let _ = run.moved(from);
    let mut all = run.press(from);
    for t in [60.0, 120.0] {
        all.extend(run.moved(Point::new(x_of(t), RAIL_Y)));
    }
    // off the line (above it, over the pill's buttons): still seeking by x
    all.extend(run.moved(Point::new(x_of(170.0), 20.0)));
    let end = Point::new(x_of(170.0), 20.0);
    all.extend(run.release(end));
    let seeks = seconds(&all);
    assert_eq!(seeks.len(), 5, "{all:?}");
    assert!(
        (seeks[0] - 20.0).abs() < 0.5 && (seeks[3] - 170.0).abs() < 0.5,
        "{seeks:?}"
    );
    assert!(
        matches!(all.last(), Some(G::Done(t)) if (*t - 170.0).abs() < 0.5)
            || all
                .iter()
                .rev()
                .take(3)
                .any(|m| matches!(m, G::Done(t) if (*t - 170.0).abs() < 0.5)),
        "one exact seek on release: {all:?}"
    );
    assert_eq!(
        all.iter().filter(|m| matches!(m, G::Done(_))).count(),
        1,
        "{all:?}"
    );
    assert!(
        !all.contains(&G::Press(Press::Grab)),
        "the card did not move: {all:?}"
    );
    // (a later move over the card is no drag of anything)
    assert!(seconds(&run.moved(Point::new(300.0, 30.0))).is_empty());
}

/// AC-FG-2: the timecode shows while the pointer is over the line or a drag holds it, and goes
/// when the pointer is off the line and nothing is held.
#[test]
fn ac_fg_2_the_timecode_shows_while_hovered_or_dragged() {
    let mut run = Run::new();
    let on = Point::new(x_of(80.0), RAIL_Y);
    let hovered = run.moved(on);
    assert!(
        matches!(hovered.as_slice(), [G::Hover(Some(t))] if (*t - 80.0).abs() < 0.5),
        "{hovered:?}"
    );
    // pressed, then off the line: the drag keeps the hover (the preview follows the pointer)
    let _ = run.press(on);
    let away = run.moved(Point::new(x_of(90.0), 10.0));
    assert!(
        away.iter().any(|m| matches!(m, G::Hover(Some(_)))),
        "{away:?}"
    );
    // released off the line: the preview goes
    let up = run.release(Point::new(x_of(90.0), 10.0));
    assert!(up.contains(&G::Hover(None)), "{up:?}");
    // and plainly leaving the line unhovers it
    let _ = run.moved(on);
    let gone = run.moved(Point::new(x_of(80.0), 20.0));
    assert_eq!(gone, [G::Hover(None)]);
}

/// AC-FG-2: the hovered pill draws the timecode in a card above itself, clear of its words (the
/// pixels above the pill change, the pill's own row keeps its title), and the line grows.
#[test]
fn ac_fg_2_a_hovered_pill_draws_the_timecode_above_itself() {
    use crate::testing::{self, Direction, ThemeId};
    let shot = |hover: Option<f32>| {
        let view = || -> Element<'static, G> {
            container(pill(hover))
                .padding(iced::Padding {
                    top: 100.0,
                    left: 100.0,
                    ..iced::Padding::ZERO
                })
                .into()
        };
        testing::render_rgba(
            view,
            Size::new(640.0, 240.0),
            1.0,
            ThemeId::Sapphire,
            Direction::Ltr,
        )
    };
    let (w, _, rest) = shot(None);
    let (_, _, hot) = shot(Some(100.0));
    let changed = |x0: u32, x1: u32, y0: u32, y1: u32| {
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let i = ((y * w + x) * 4) as usize;
                rest[i..i + 4] != hot[i..i + 4]
            })
            .count()
    };
    // (the card of the timecode, over the hovered time: above the pill's top edge at y = 100)
    assert!(
        changed(100, 520, 40, 98) > 100,
        "the timecode shows above the pill"
    );
    // (the title and byline row is untouched: the preview clears it)
    assert_eq!(changed(150, 330, 110, 150), 0, "the words are not covered");
    // (the line itself grew: 3 px -> 6 px at the hovered slot)
    assert!(
        changed(100, 520, 100 + 50, 100 + 64) > 20,
        "the line grows and shows its handle"
    );
}
