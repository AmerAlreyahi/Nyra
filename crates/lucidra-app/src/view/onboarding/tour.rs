// SPDX-License-Identifier: GPL-3.0-or-later
//! The tour's notes and the coach mark (AC-ONBOARD-9, boards `onboarding-A-tour-*` and `-coach`):
//! a glass note with a small rotated-square pointer, the window dimmed lightly, no outline or
//! spotlight round the target. Placed by `onboarding::tour::place`.
use iced::widget::canvas::{self, Frame, Geometry, Path};
use iced::widget::{Space, column, container, mouse_area, opaque, stack};
use iced::{Border, Center, Color, Element, Fill, Padding, Point, Rectangle, Size, alignment};
use lucidra_kit::button::Kind;
use lucidra_kit::icon;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{button as kit_button, dir, text};

use super::{Message, g, hint};
use crate::app::State;
use crate::i18n::{self, Strings};
use crate::onboarding::Msg;
use crate::onboarding::tour::{Side, place};

const NOTE_W: f32 = 360.0;
/// A note two lines of body tall; the vertical centring beside a target uses it.
const NOTE_H: f32 = 176.0;
const RADIUS: f32 = 20.0;
/// The pointer: a square this wide, turned 45 degrees.
const POINTER: f32 = 12.0;
/// The light dim behind a note (the boards' "dimmed a little").
const DIM: f32 = 0.22;

/// The pointer: a diamond in the note's own fill.
struct Diamond(Color);

impl<M> canvas::Program<M> for Diamond {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        bounds: Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let path = Path::new(|b| {
            b.move_to(Point::new(w / 2.0, 0.0));
            b.line_to(Point::new(w, h / 2.0));
            b.line_to(Point::new(w / 2.0, h));
            b.line_to(Point::new(0.0, h / 2.0));
            b.close();
        });
        frame.fill(&path, self.0);
        vec![frame.into_geometry()]
    }
}

fn pointer<'a>() -> Element<'a, Message> {
    canvas::Canvas::new(Diamond(c().widget))
        .width(POINTER)
        .height(POINTER)
        .into()
}

/// `el` at `at` (window px), top-left.
fn at<'a>(el: Element<'a, Message>, at: Point) -> Element<'a, Message> {
    container(el)
        .width(Fill)
        .height(Fill)
        .align_x(alignment::Horizontal::Left)
        .align_y(alignment::Vertical::Top)
        .padding(Padding {
            top: at.y.max(0.0),
            left: at.x.max(0.0),
            right: 0.0,
            bottom: 0.0,
        })
        .into()
}

fn note<'a>(state: &'a State, s: &'static Strings) -> Option<(Element<'a, Message>, Rectangle)> {
    let tour = state.tour.as_ref()?;
    let mark = tour.current()?;
    let target = tour.rect(mark)?;
    let (n, of) = tour.count();
    let people = state.settings.smart.faces;
    let label = match tour.coach {
        true => s.tour_tip.to_string(),
        false => i18n::fmt(s.tour_n, &[&n, &of]),
    };
    let last = n == of;
    let top = dir::row([
        text::accent(Role::META_STRONG, label).into(),
        Space::new().width(Fill).into(),
        match tour.coach {
            true => Space::new().into(),
            false => kit_button::button(
                kit_button::label(s.tour_skip),
                Kind::Quiet,
                Some(g(Msg::TourEnd)),
            ),
        },
    ])
    .align_y(Center);
    let title = dir::row([
        icon::icon(mark.icon(), 18.0).color(c().accent).into(),
        text::text(Role::CARD_HEADING, mark.title(s))
            .size(16)
            .into(),
    ])
    .spacing(8)
    .align_y(Center);
    let keys: Vec<(&str, Option<&str>)> = match tour.coach {
        true => vec![("Enter", Some(s.tour_got)), ("Esc", None)],
        false => vec![("Enter", Some(s.ob_next)), ("Esc", None)],
    };
    let mut buttons: Vec<Element<'a, Message>> = Vec::new();
    if n > 1 {
        buttons.push(kit_button::button(
            kit_button::label(s.ob_back).font(text::weight(iced::font::Weight::Semibold)),
            Kind::Quiet,
            Some(g(Msg::TourBack)),
        ));
    }
    let (word, press) = match (tour.coach, last) {
        (true, _) => (s.tour_got, Msg::TourEnd),
        (false, true) => (s.tour_got, Msg::TourEnd),
        (false, false) => (s.ob_next, Msg::TourNext),
    };
    buttons.push(kit_button::dialog(word, 72.0, Kind::Accent, g(press)));
    let content = column![
        top,
        title,
        container(text::sub(Role::EMPTY_BODY, mark.body(s, people)).size(13))
            .width(Fill)
            .align_x(dir::start()),
        dir::row([
            hint(&keys),
            Space::new().width(Fill).into(),
            dir::row(buttons).spacing(10).align_y(Center).into()
        ])
        .align_y(Center),
    ]
    .spacing(10);
    let card = container(content)
        .width(NOTE_W)
        .padding(20)
        .style(|_| container::Style {
            background: (!lucidra_kit::glass::frosting()).then(|| c().widget.into()),
            border: Border::default().rounded(RADIUS),
            ..container::Style::default()
        });
    let card = lucidra_kit::glass::frosted(RADIUS, card);
    let (origin, side) = place(target, Size::new(NOTE_W, NOTE_H), state.window_size);
    let bounds = Rectangle::new(origin, Size::new(NOTE_W, NOTE_H));
    // the pointer sits on the note's edge facing the target, level with the target's centre
    // (kept off the note's corners)
    let centre = target.center();
    let (px, py) = match side {
        Side::Top => (
            (centre.x - POINTER / 2.0)
                .clamp(origin.x + RADIUS, origin.x + NOTE_W - RADIUS - POINTER),
            origin.y - POINTER / 2.0,
        ),
        Side::Left => (
            origin.x - POINTER / 2.0,
            (centre.y - POINTER / 2.0)
                .clamp(origin.y + RADIUS, origin.y + NOTE_H - RADIUS - POINTER),
        ),
        Side::Right => (
            origin.x + NOTE_W - POINTER / 2.0,
            (centre.y - POINTER / 2.0)
                .clamp(origin.y + RADIUS, origin.y + NOTE_H - RADIUS - POINTER),
        ),
    };
    let el = stack![at(pointer(), Point::new(px, py)), at(opaque(card), origin)]
        .width(Fill)
        .height(Fill)
        .into();
    Some((el, bounds))
}

/// The tour's layer: the light dim and the note of the current mark. Nothing while no mark has a
/// target yet.
pub(super) fn layer<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    let (note, _) = note(state, s)?;
    let dim =
        mouse_area(
            container(Space::new().width(Fill).height(Fill)).style(|_| container::Style {
                background: Some(Color::from_rgba(0.0, 0.0, 0.0, DIM).into()),
                ..container::Style::default()
            }),
        )
        .on_press(g(Msg::Noop));
    Some(stack![dim, note].width(Fill).height(Fill).into())
}
