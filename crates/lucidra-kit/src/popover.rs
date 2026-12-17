// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/popover.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! A popover: a small card anchored to a corner of `base`, over it; a press
//! anywhere outside the card closes it (the press is taken: nothing under it
//! acts). Esc is the host's (it sends the same `close`). For glance-only
//! things (picture info, Position, Actions); big temporary tasks use
//! `slide_over`.
//!
//! **Rule for every host (AC-FD-2):** a host never returns `base` alone. Open and closed have ONE
//! tree shape, [`layers`]: `base` is always child 0 of one `Stack`, the catch and the card are
//! `Space` while closed. A host that returns `base` alone when closed changes the root of the
//! widget tree between a press and its release (the press closes the list), iced rebuilds the
//! tree, and the chip under the press forgets it was pressed: a press on another chip only
//! closed the open list (owner, 2026-12-17). The same rebuild reset the page's scroll and focus.
use iced::advanced::layout::Layout;
use iced::advanced::widget::Tree;
use iced::widget::{container, opaque, pin, stack};
use iced::{Element, Fill, Padding, Point, Rectangle, Size, mouse};
use std::cell::Cell;
use std::rc::Rc;

use super::dir;
use super::icon::Icon;
use super::icon_button;
use super::surface::{Material, surface};
use super::tokens::{radius, space};

/// Which corner of the base the card hangs from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    /// Under the end edge (right; left in right-to-left).
    TopEnd,
    /// Over the start edge, at the bottom.
    BottomStart,
    /// Over the end edge, at the bottom (a menu that opens up from a row of buttons).
    BottomEnd,
    /// Under the start edge (left; right in right-to-left).
    TopStart,
}

/// Width the close button adds to a card (its size + the gap), for the hosts' size estimates.
pub const X_WIDTH: f32 = 36.0;

/// The one card: `content` with the kit's close button at its top end (mirrored in
/// right-to-left); the X, Esc (the host's) and an outside press all send `close`. Or (`x` false) the content alone: a part that is already a panel (the colour
/// picker) is shown as it is in Snip, with no second container and no X (an outside press
/// and Esc close it).
fn card_with<'a, Message: Clone + 'a>(
    content: Element<'a, Message>,
    close: Message,
    x: bool,
) -> Element<'a, Message> {
    if !x {
        return opaque(content);
    }
    let x = icon_button::square(
        Icon::Close.glyph(),
        icon_button::State::default(),
        Some(close),
    );
    opaque(
        surface(
            Material::Widget,
            radius::MENU,
            container(
                crate::dir_row![content, x]
                    .spacing(space::GAP)
                    .align_y(iced::alignment::Vertical::Top),
            )
            .padding(space::GAP + 4.0),
        )
        .padding(0),
    )
}

/// `base` with `content` in a card at `corner`, `gap` px in from the edges
/// on the side it hangs from (`top`: from the base's top).
#[cfg(test)]
pub fn over<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    content: Element<'a, Message>,
    corner: Corner,
    offset: Padding,
    close: Message,
) -> Element<'a, Message> {
    over_with(base, content, corner, offset, close, true)
}

/// `over` for content that is already a panel (a menu): no card around it, no X.
pub fn over_bare<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    content: Element<'a, Message>,
    corner: Corner,
    offset: Padding,
    close: Message,
) -> Element<'a, Message> {
    over_with(base, content, corner, offset, close, false)
}

fn over_with<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    content: Element<'a, Message>,
    corner: Corner,
    offset: Padding,
    close: Message,
    x: bool,
) -> Element<'a, Message> {
    let card = card_with(content, close.clone(), x);
    let placed = container(card)
        .padding(offset)
        .width(Fill)
        .height(Fill)
        .align_x(match corner {
            Corner::TopEnd | Corner::BottomEnd => dir::end(),
            Corner::BottomStart => dir::start(),
            Corner::TopStart => dir::start(),
        })
        .align_y(match corner {
            Corner::TopEnd | Corner::TopStart => iced::alignment::Vertical::Top,
            Corner::BottomEnd => iced::alignment::Vertical::Bottom,
            Corner::BottomStart => iced::alignment::Vertical::Bottom,
        });
    layers(base, Some(catch(close, &[])), Some(placed.into()), None)
}

/// [`glass_card`] dropping in, `k` of the way (0 just opened .. 1 in place; `anim::Appear::alpha`):
/// the glass (blur, tint, rim) is at FULL strength from the first frame, so nothing of the page
/// shows through the card at any frame (owner, 2026-12-17); only its place moves (it starts a few
/// px up, `motion::POPOVER_ENTER`, and drops into place) and its rows fade in INSIDE the card.
/// `content` is built here, in the fade's scope. Reduced motion and the CPU renderer never see
/// `k < 1` (`Appear` jumps).
pub fn glass_card_dropping<'a, Message: 'a>(
    k: f32,
    content: impl FnOnce() -> Element<'a, Message>,
    width: f32,
    pad: f32,
) -> Element<'a, Message> {
    if k >= 1.0 {
        return glass_card(content(), width, pad);
    }
    let rows = super::fade::scoped(k.max(0.0), content);
    let up = super::motion::POPOVER_ENTER.dy * (1.0 - k.max(0.0));
    super::fade::drawn(
        1.0,
        super::fade::Shift::by(iced::Vector::new(0.0, -up)),
        glass_card(rows, width, pad),
    )
}

/// What lies behind a popover's card, for its glass: the whole `window` (captured once, retaken
/// when `stamp` changes: the caller's fingerprint of the page and its scroll), and the `region`
/// the card can lie in (only that band is blurred).
#[derive(Debug, Clone, Copy)]
pub struct Behind {
    pub window: Size,
    pub region: Rectangle,
    pub stamp: u64,
}

/// The one shape of a popover host, open or closed: `base`, then the `catch` and the `card`
/// layers, each an empty `Space` when `None` (closed). Every host goes through it (`over_with`,
/// `anchored_with`, the Music filters' `with_panels`), so the tree never changes shape.
///
/// An open `card` is on the menus' glass (owner, 2026-12-17: "no real glass"): its layer
/// captures what lies behind it (`glass::live` with `behind`, or `glass::snapshot` of the host's
/// own area when it is `None`: a host that fills the window) for the card's [`glass_card`] to
/// frost; a closed host captures nothing. On the CPU renderer, with Reduce transparency and in OLED
/// the card is the menus' flat face.
pub fn layers<'a, Message: 'a>(
    base: Element<'a, Message>,
    catch: Option<Element<'a, Message>>,
    card: Option<Element<'a, Message>>,
    behind: Option<Behind>,
) -> Element<'a, Message> {
    let space = || iced::widget::Space::new().into();
    let card = match (card, behind) {
        (None, _) => space(),
        (Some(card), Some(b)) => super::glass::live(b.window, b.region, b.stamp, card),
        (Some(card), None) => super::glass::snapshot(card),
    };
    stack![base, catch.unwrap_or_else(space), card].into()
}

/// A dropdown's card: `content` `pad` px in, `width` wide, on the menus' surface (what a context
/// menu over the app's own pages uses: `glass::frosted` over the layer's snapshot, else the
/// dropdown's flat face). Put it in the card slot of [`layers`]; fade or slide it whole
/// (`anim::Appear`) so its blur, tint and rows move together.
pub fn glass_card<'a, Message: 'a>(
    content: Element<'a, Message>,
    width: f32,
    pad: f32,
) -> Element<'a, Message> {
    opaque(super::glass::frosted(
        super::scale::half(radius::DROPDOWN),
        super::option_list::frame(content).padding(pad).width(width),
    ))
}

/// The layer under an open card that catches a press outside it: a press sends `close` and is
/// taken (nothing under it acts), except a left press on one of the `pass` places (the other
/// triggers of a row of dropdowns, `track`ed): that one also goes on to the trigger, so a press
/// on another chip closes this list AND opens the other in one click (owner, 2026-12-15). Pass
/// every trigger but the open one's own, whose press must only close. Esc is the host's.
pub fn catch<'a, Message: Clone + 'a>(close: Message, pass: &[Anchor]) -> Element<'a, Message> {
    super::wrap::wrap(
        container(iced::widget::Space::new())
            .width(Fill)
            .height(Fill),
        Catch {
            close,
            pass: pass.to_vec(),
        },
    )
}

struct Catch<M> {
    close: M,
    pass: Vec<Anchor>,
}

impl<M: Clone> super::wrap::Hook<M> for Catch<M> {
    fn update(
        &mut self,
        _: &mut Element<'_, M>,
        _: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &iced::Renderer,
        _: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, M>,
        _: &Rectangle,
    ) {
        use mouse::{Button, Event};
        // mouse only: Esc is the host's
        let left = match event {
            iced::Event::Mouse(Event::ButtonPressed(Button::Left)) => true,
            iced::Event::Mouse(Event::ButtonPressed(Button::Right)) => false,
            _ => return,
        };
        if !cursor.is_over(layout.bounds()) {
            return;
        }
        shell.publish(self.close.clone());
        if !(left && self.pass.iter().any(|a| cursor.is_over(a.get()))) {
            shell.capture_event();
        }
    }
}

/// Where a card of `size` sits so that it hangs from `corner` of `content` (the large rounded
/// content card): the edges are flush with it, so the card overlaps it (AC-ACT-2). The one
/// placement rule for every popover *card* (menus and dropdowns keep `place_in`); right-to-left
/// mirrors start and end. The caller caps `size.width` at the content card's width.
pub fn snap(content: Rectangle, corner: Corner, size: Size) -> Point {
    let end = matches!(corner, Corner::TopEnd | Corner::BottomEnd);
    let right = end != dir::rtl();
    let x = match right {
        true => content.x + content.width - size.width,
        false => content.x,
    };
    let y = match corner {
        Corner::TopEnd | Corner::TopStart => content.y,
        Corner::BottomEnd | Corner::BottomStart => content.y + content.height - size.height,
    };
    Point::new(x, y)
}

/// `base` with `card` hung from `corner` of `content` (the same rule as [`snap`], for a card whose
/// size is only known once laid out: the edges are flush by alignment, not by a computed
/// point). `window` is the base's size. A press outside the card sends `close` and is taken; Esc
/// is the host's. The card is as it is: no frame, no X.
pub fn snapped<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    card: Element<'a, Message>,
    content: Rectangle,
    window: Size,
    corner: Corner,
    close: Message,
) -> Element<'a, Message> {
    let end = matches!(corner, Corner::TopEnd | Corner::BottomEnd);
    let top = matches!(corner, Corner::TopEnd | Corner::TopStart);
    let right = end != dir::rtl();
    let pad = Padding {
        top: content.y,
        left: content.x,
        right: (window.width - content.x - content.width).max(0.0),
        bottom: (window.height - content.y - content.height).max(0.0),
    };
    let placed = container(opaque(card))
        .padding(pad)
        .width(Fill)
        .height(Fill)
        .align_x(match right {
            true => iced::alignment::Horizontal::Right,
            false => iced::alignment::Horizontal::Left,
        })
        .align_y(match top {
            true => iced::alignment::Vertical::Top,
            false => iced::alignment::Vertical::Bottom,
        });
    stack![base, catch(close, &[]), placed].into()
}

/// Where a button was last drawn (window px): `track` writes it, `anchored` reads it.
#[derive(Debug, Clone, Default)]
pub struct Anchor(Rc<Cell<Rectangle>>);

impl Anchor {
    pub fn get(&self) -> Rectangle {
        self.0.get()
    }
}

struct Tracked(Anchor);

impl<M> super::wrap::Hook<M> for Tracked {
    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.0.0.set(layout.bounds());
        (content.as_widget()).draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
}

/// `button` that remembers where it is drawn in `anchor`.
pub fn track<'a, Message: 'a>(
    button: impl Into<Element<'a, Message>>,
    anchor: &Anchor,
) -> Element<'a, Message> {
    super::wrap::wrap(button, Tracked(anchor.clone()))
}

/// The card's top-left for a card `size` hung under (or, with no room below, over) the
/// `button`, its end edge on the button's end edge (`end`) or its start edge on the
/// button's start edge, kept `GAP` inside `window`. Right-to-left mirrors the edges.
#[cfg(test)]
pub fn place(button: Rectangle, size: Size, end: bool, window: Size) -> Point {
    place_in(button, size, end, Rectangle::new(Point::ORIGIN, window))
}

/// `place` inside `free` (the window less a side panel the card must not cover).
pub fn place_in(button: Rectangle, size: Size, end: bool, free: Rectangle) -> Point {
    const GAP: f32 = 6.0;
    let window = Size::new(free.x + free.width, free.y + free.height);
    let right_edge = end != dir::rtl();
    let x = match right_edge {
        true => button.x + button.width - size.width,
        false => button.x,
    };
    let x = x.min(window.width - size.width - GAP).max(free.x + GAP);
    let below = button.y + button.height + 4.0;
    let y = match opens_above(
        button.y,
        button.height + 4.0,
        size.height + GAP,
        window.height,
    ) {
        false => below,
        true => (button.y - size.height - 4.0).max(GAP),
    };
    Point::new(x, y)
}

/// THE rule for the menu or popover of ANY floating widget (the Snip toolbar's options row, the
/// recording bar's lists and cards, a card in a window): `room` tall, under the widget at
/// `widget_y` (`widget_h` tall), it goes ABOVE it when there is no room below in the work
/// area (`bottom` = the area's bottom edge). Where it goes is then kept inside that area
/// (`widget::spot::inside`).
pub fn opens_above(widget_y: f32, widget_h: f32, room: f32, bottom: f32) -> bool {
    widget_y + widget_h + room > bottom
}

/// `base` with `content` in a card hung from `button` (a `track`ed rectangle): the card
/// is `size` big (an estimate: it is placed by it), `end`-aligned or start-aligned with the
/// button, inside `window`. A button not drawn yet (an empty rectangle) falls back to
/// `corner` / `offset`, as `over`.
/// (`rise` px lower than it rests while it opens: the host lowers it to 0 over `motion::OPEN`;
/// nothing else redraws but the popover's own place.)
#[allow(clippy::too_many_arguments)]
pub fn anchored_rising<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    content: Element<'a, Message>,
    button: Rectangle,
    size: Size,
    end: bool,
    free: Rectangle,
    fallback: (Corner, Padding),
    close: Message,
    rise: f32,
) -> Element<'a, Message> {
    anchored_with(
        base, content, button, size, end, free, fallback, close, rise, true,
    )
}

/// `anchored_rising` for content that is already a panel: no card around it, no X.
#[allow(clippy::too_many_arguments)]
pub fn anchored_bare<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    content: Element<'a, Message>,
    button: Rectangle,
    size: Size,
    end: bool,
    free: Rectangle,
    fallback: (Corner, Padding),
    close: Message,
    rise: f32,
) -> Element<'a, Message> {
    anchored_with(
        base, content, button, size, end, free, fallback, close, rise, false,
    )
}

#[allow(clippy::too_many_arguments)]
fn anchored_with<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    content: Element<'a, Message>,
    button: Rectangle,
    size: Size,
    end: bool,
    free: Rectangle,
    fallback: (Corner, Padding),
    close: Message,
    rise: f32,
    x: bool,
) -> Element<'a, Message> {
    if button.width <= 0.0 {
        let lower = Padding {
            top: fallback.1.top + rise,
            ..fallback.1
        };
        return over_with(base, content, fallback.0, lower, close, x);
    }
    let mut at = place_in(button, size, end, free);
    at.y += rise;
    let card = card_with(content, close.clone(), x);
    layers(
        base,
        Some(catch(close, &[])),
        Some(pin(card).position(at).into()),
        None,
    )
}

#[cfg(test)]
#[path = "popover_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "popover_snap_tests.rs"]
mod snap_tests;
