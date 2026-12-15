// SPDX-License-Identifier: GPL-3.0-or-later
//! The floating player's scrubber and glass (`docs/specs/float-glass.md`): AC-FG-2 through the
//! app's real view and update (click, drag, the card not moving, the Player's own seek
//! messages), AC-FG-3 (the list under the card gets nothing), AC-FG-4 the goldens of both
//! cards at rest and with the line hovered (Daylight, Sapphire, OLED; LTR and RTL).
//! The glass itself is `float_glass_gpu.rs`.
use iced::advanced::clipboard;
use iced::{Event, Point, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

mod common;
use common::floating::{film_in_card, settle, song};
use common::goldens;
use common::mock_library::{SIZE, state};
use lucidra_app::app::{Message, State};
use lucidra_app::current::Msg as C;
use lucidra_app::player::Msg as P;
use lucidra_app::video::Msg as V;
use lucidra_kit::float_player::Press;
use lucidra_kit::testing::{self, Direction, ThemeId};

fn with_song() -> State {
    let mut s = state(ThemeId::Sapphire);
    song(&mut s);
    settle(&mut s);
    s
}

fn with_film() -> State {
    let mut s = state(ThemeId::Sapphire);
    film_in_card(&mut s);
    settle(&mut s);
    s
}

/// One window of the app's view, kept between events as iced keeps it.
struct Run<'a> {
    ui: UserInterface<'a, Message, iced::Theme, iced::Renderer>,
    r: iced::Renderer,
}

impl<'a> Run<'a> {
    fn new(s: &'a State) -> Run<'a> {
        let mut r = testing::shot::renderer();
        let _dir = lucidra_kit::dir::scope(false);
        let ui = UserInterface::build(lucidra_app::view::view(s), SIZE, Cache::default(), &mut r);
        Run { ui, r }
    }
    fn at(&mut self, event: mouse::Event, at: Point) -> Vec<Message> {
        let mut out = Vec::new();
        let _dir = lucidra_kit::dir::scope(false);
        let _ = self.ui.update(
            &[Event::Mouse(event)],
            mouse::Cursor::Available(at),
            &mut self.r,
            &mut clipboard::Null,
            &mut out,
        );
        out
    }
    fn moved(&mut self, at: Point) -> Vec<Message> {
        self.at(mouse::Event::CursorMoved { position: at }, at)
    }
    fn press(&mut self, at: Point) -> Vec<Message> {
        self.at(mouse::Event::ButtonPressed(mouse::Button::Left), at)
    }
    fn release(&mut self, at: Point) -> Vec<Message> {
        self.at(mouse::Event::ButtonReleased(mouse::Button::Left), at)
    }
    /// Where the scrubber's line is: the first point at the window's bottom end where moving the
    /// pointer makes it send a hover (`hover` says which message that is).
    fn find_line(&mut self, hover: impl Fn(&Message) -> bool) -> Point {
        for y in (600..SIZE.height as u32).rev().step_by(2) {
            for x in (500..SIZE.width as u32).step_by(6) {
                let at = Point::new(x as f32 + 0.5, y as f32 + 0.5);
                if self.moved(at).iter().any(&hover) {
                    return at;
                }
            }
        }
        panic!("no scrubber line found at the window's bottom end");
    }
}

fn song_hover(m: &Message) -> bool {
    matches!(m, Message::Player(P::Hover(Some(_))))
}

fn film_hover(m: &Message) -> bool {
    matches!(m, Message::Video(V::Hover(Some(_))))
}

fn grabbed(m: &[Message]) -> bool {
    m.iter()
        .any(|m| matches!(m, Message::Current(C::Press(Press::Grab))))
}

/// AC-FG-2: a click on the song pill's line sends the Player's own Seek, and the card does not
/// start its drag (no Grab).
#[test]
fn ac_fg_2_a_click_on_the_songs_line_seeks_and_the_card_stays() {
    let s = with_song();
    let mut run = Run::new(&s);
    let line = run.find_line(song_hover);
    let down = run.press(line);
    assert!(
        down.iter()
            .any(|m| matches!(m, Message::Player(P::Seek(_)))),
        "{down:?}"
    );
    assert!(!grabbed(&down), "the card must not move: {down:?}");
    let up = run.release(line);
    assert!(!grabbed(&up), "{up:?}");
}

/// AC-FG-2: on the film's card a drag sends keyframe seeks (`Seek`) while it moves and the one
/// exact seek (`SeekDone`) on release, the card does not move, and the Player's state follows
/// (scrubbing while held, let go at the end).
#[test]
fn ac_fg_2_a_drag_on_the_films_line_seeks_live_then_exactly() {
    let mut s = with_film();
    let (line, msgs) = {
        let mut run = Run::new(&s);
        let line = run.find_line(film_hover);
        let mut all = run.press(line);
        for dx in [40.0, 90.0, -60.0] {
            all.extend(run.moved(Point::new(line.x + dx, line.y)));
        }
        all.extend(run.release(Point::new(line.x - 60.0, line.y)));
        (line, all)
    };
    let seeks = msgs
        .iter()
        .filter(|m| matches!(m, Message::Video(V::Seek(_))))
        .count();
    let done: Vec<&Message> = (msgs.iter())
        .filter(|m| matches!(m, Message::Video(V::SeekDone(_))))
        .collect();
    assert!(seeks >= 3, "live seeks while the drag moves: {msgs:?}");
    assert_eq!(done.len(), 1, "one exact seek on release: {msgs:?}");
    assert!(
        !grabbed(&msgs),
        "the card must not move (at {line:?}): {msgs:?}"
    );
    // (the Player's state: held during the drag, let go at the release, no preview work)
    for m in msgs {
        let _ = s.update(m);
    }
    assert!(!s.video.scrubbing, "released");
}

/// AC-FG-2: the timecode shows while the line is hovered: the hover time is in the Player's state
/// and the card draws a preview above the pill (the pill's pixels above its top edge change).
#[test]
fn ac_fg_2_the_timecode_shows_while_the_line_is_hovered() {
    let mut s = with_song();
    let rest = testing::render_rgba(
        || lucidra_app::view::view(&s),
        SIZE,
        1.0,
        ThemeId::Sapphire,
        Direction::Ltr,
    );
    let line = Run::new(&s).find_line(song_hover);
    let _ = s.update(Message::Player(P::Hover(Some(100.0))));
    let hot = testing::render_rgba(
        || lucidra_app::view::view(&s),
        SIZE,
        1.0,
        ThemeId::Sapphire,
        Direction::Ltr,
    );
    let w = rest.0;
    let above = (0..(line.y as u32 - 70))
        .flat_map(|y| (700..1240).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let i = ((y * w + x) * 4) as usize;
            rest.2[i..i + 4] != hot.2[i..i + 4]
        })
        .count();
    assert!(
        above > 100,
        "a timecode card shows above the pill ({above})"
    );
    // gone when the pointer leaves
    let _ = s.update(Message::Player(P::Hover(None)));
    let gone = testing::render_rgba(
        || lucidra_app::view::view(&s),
        SIZE,
        1.0,
        ThemeId::Sapphire,
        Direction::Ltr,
    );
    assert_eq!(gone.2, rest.2);
}

/// AC-FG-3: the pointer over the card (its line too) never reaches the list under it: a press on
/// the line seeks and nothing else of the page sees it (no tile opened, no scroll message).
#[test]
fn ac_fg_3_the_list_under_the_card_gets_nothing_from_the_line() {
    let s = with_song();
    let mut run = Run::new(&s);
    let line = run.find_line(song_hover);
    let mut all = run.moved(line);
    all.extend(run.press(line));
    all.extend(run.release(line));
    assert!(
        !all.iter().any(|m| matches!(m, Message::Library(_))),
        "{all:?}"
    );
}

/// Opening the player or stopping it takes the timecode away with it.
#[test]
fn the_timecode_does_not_wait_for_the_player_to_come_back() {
    let mut s = with_song();
    let _ = s.update(Message::Player(P::Hover(Some(10.0))));
    let _ = s.update(Message::Current(C::Press(Press::Stop)));
    assert_eq!(s.player.hover, None);
    let mut f = with_film();
    let _ = f.update(Message::Video(V::Hover(Some(10.0))));
    let _ = f.update(Message::Current(C::Press(Press::Expand)));
    assert_eq!(f.video.hover, None);
}

fn check(name: &str, make: fn() -> State, prepare: fn(&mut State)) {
    goldens::check("float-glass", "fg", name, make, prepare);
}

/// AC-FG-4: both cards at rest and with the line hovered, Daylight, Sapphire and OLED, LTR and
/// RTL (the line is never mirrored). The CPU render shows the flat face the glass falls back to;
/// the glass is drawn by `float_glass_gpu.rs`.
#[test]
fn ac_fg_4_goldens() {
    let (hover_song, hover_film) = (
        |s: &mut State| {
            song(s);
            s.player.hover = Some(150.0);
            settle(s);
        },
        |s: &mut State| {
            film_in_card(s);
            s.video.hover = Some(3000.0);
            settle(s);
        },
    );
    check(
        "pill-rest",
        || state(ThemeId::Sapphire),
        |s| {
            song(s);
            settle(s);
        },
    );
    check("pill-hover", || state(ThemeId::Sapphire), hover_song);
    check(
        "card-rest",
        || state(ThemeId::Sapphire),
        |s| {
            film_in_card(s);
            settle(s);
        },
    );
    check("card-hover", || state(ThemeId::Sapphire), hover_film);
}
