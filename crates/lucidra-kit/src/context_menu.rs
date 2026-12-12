// SPDX-License-Identifier: GPL-3.0-or-later
//! The one right-click (context) menu (`docs/design/components/context-menu.md`, flow
//! `docs/design/flows/context-menus.md`): what opens one, its card, its rows and where it goes.
//!
//! - [`root`] wraps the whole window: it remembers where the pointer is in window coordinates
//!   (inside a scroll area a widget only sees its content's coordinates).
//! - [`area`] wraps a place that has a menu (a tile, a row, the video stage): a right-click on it
//!   (Windows: on release; macOS and Linux: on press; macOS: Ctrl+click too) or Shift+F10 / the
//!   Menu key while the content has the keyboard focus sends `on_open(point)`, the point in window
//!   coordinates. The innermost area wins (it sees the event first and takes it).
//! - [`text_area`] is [`area`] for a text field: it also says what is selected ([`Selection`]),
//!   read from the field's own state (nothing is read from the clipboard on open).
//! - [`layer`] is the open menu over the window: its cards where the host placed them, a press
//!   outside closes it (and is taken), the keys go to the menu ([`Key`]).
//! - [`row`] is a menu row: a 16 px icon, the label, the shortcut hint at the end, a chevron for
//!   a submenu; [`card`] puts rows on the chrome's glass (over media) or the flat card.
//! - [`place`] puts a menu by the pointer, flipping (never squashing) at the window's edges.
//!
//! Nothing here reads the disk, the clipboard or a clock: a menu is built from what the host
//! already holds, and opens in one frame.
use std::cell::Cell;

use iced::advanced::layout::Layout;
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, mouse};
use iced::keyboard::{self, key::Named};
use iced::widget::{Space, container, mouse_area, opaque, stack, text};
use iced::{Border, Center, Element, Event, Fill, Padding, Point, Rectangle, Size, Vector};

use super::button::faded;
use super::icon::{Icon, icon};
use super::scale::{half, len};
use super::text::font;
use super::themes::c;
use super::tokens::{Role, radius, widget_e};
use super::wrap::{Hook, wrap};

/// The menu's narrowest (the spec's 244; Arabic 264) and widest (320); a submenu's narrowest.
pub const MIN_W: f32 = widget_e::MENU_W;
pub const MIN_W_AR: f32 = widget_e::MENU_W_LANG;
pub const MAX_W: f32 = 320.0;
pub const SUB_MIN_W: f32 = 180.0;
/// How far a menu keeps from the window's edges.
pub const MARGIN: f32 = 8.0;
/// A submenu's gap from its parent card.
pub const SUB_GAP: f32 = 4.0;
/// A row's icon, the gap after it, the hint's least gap from the label, the chevron.
const GLYPH: f32 = 16.0;
const GLYPH_GAP: f32 = 10.0;
const HINT_GAP: f32 = 8.0;
const CHEVRON: f32 = 14.0;
const ROW_PAD: f32 = 10.0;

thread_local! {
    /// The pointer in window coordinates, as the window's [`root`] last saw it.
    static POINTER: Cell<Option<Point>> = const { Cell::new(None) };
}

/// The menu opens on the right button's release on Windows, on its press elsewhere (each OS's own
/// way; macOS and Linux then allow press-drag-release).
// ponytail: macOS / Linux press-drag-release (release over a row picks it) is not wired; a row is
// picked by a click. Track the press in `layer` and pick the row under the release.
pub const OPENS_ON_RELEASE: bool = cfg!(windows);

/// What a text field had selected when its menu opened: byte offsets into its value (`start ==
/// end`: the caret, nothing selected).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub start: usize,
    pub end: usize,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }
}

/// The whole window, its pointer remembered for [`area`] (wrap the window's view once).
pub fn root<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    wrap(content, Root)
}

struct Root;

impl<M> Hook<M> for Root {
    fn update(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Event::Mouse(_) = event {
            POINTER.set(cursor.position());
        }
        // (a frame begins: the focus ring knows whether one was drawn in the last)
        if let Event::Window(iced::window::Event::RedrawRequested(now)) = event {
            super::anim::ring::begin(*now);
        }
        // (which renderer this window draws with: fades run on the GPU only)
        super::fade::note_renderer(renderer);
        content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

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
        super::fade::note_renderer(renderer);
        content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
}

/// `content` that opens a menu: `on_open(point, by_key)` (window coordinates) on a right-click
/// over it, or on Shift+F10 / the Menu key while it has the keyboard focus (`by_key`; then at its
/// middle, or for a list `row` 12 px in from its start edge).
pub fn area<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    row: bool,
    on_open: impl Fn(Point, bool) -> M + 'a,
) -> Element<'a, M> {
    wrap(
        content,
        Area {
            row,
            on_open: Box::new(move |p, _, key| on_open(p, key)),
        },
    )
}

/// [`area`] round a text field (a `text_input`, the content itself): `on_open` also gets what the
/// field had selected.
pub fn text_area<'a, M: 'a>(
    input: impl Into<Element<'a, M>>,
    on_open: impl Fn(Point, Selection, bool) -> M + 'a,
) -> Element<'a, M> {
    wrap(
        input,
        Area {
            row: true,
            on_open: Box::new(move |p, sel, key| on_open(p, sel.unwrap_or_default(), key)),
        },
    )
}

type OnOpen<'a, M> = Box<dyn Fn(Point, Option<Selection>, bool) -> M + 'a>;

struct Area<'a, M> {
    row: bool,
    on_open: OnOpen<'a, M>,
}

type Paragraph = <iced::Renderer as iced::advanced::text::Renderer>::Paragraph;
type InputState = iced::widget::text_input::State<Paragraph>;

/// Shift+F10 or the Menu key.
pub fn is_menu_key(key: &keyboard::Key, modifiers: keyboard::Modifiers) -> bool {
    match key.as_ref() {
        keyboard::Key::Named(Named::ContextMenu) => modifiers.is_empty(),
        keyboard::Key::Named(Named::F10) => modifiers == keyboard::Modifiers::SHIFT,
        _ => false,
    }
}

/// The content's keyboard focus (a kit focus stop or a text field), when the area wraps one.
fn focused(tree: &Tree) -> bool {
    if tree.tag == tree::Tag::of::<super::focus::State>() {
        return tree.state.downcast_ref::<super::focus::State>().focused();
    }
    if tree.tag == tree::Tag::of::<InputState>() {
        return tree.state.downcast_ref::<InputState>().is_focused();
    }
    false
}

/// A text field's selection, as byte offsets into its value.
fn selection(tree: &Tree) -> Option<Selection> {
    use iced::advanced::widget::operation::TextInput as _;
    use iced::widget::text_input::{Value, cursor};
    if tree.tag != tree::Tag::of::<InputState>() {
        return None;
    }
    let state = tree.state.downcast_ref::<InputState>();
    // (an empty field reports its placeholder: nothing is selected there)
    let value = Value::new(state.text());
    let bytes = |i: usize| value.until(i).to_string().len();
    Some(match state.cursor().state(&value) {
        cursor::State::Index(i) => Selection {
            start: bytes(i),
            end: bytes(i),
        },
        cursor::State::Selection { start, end } => Selection {
            start: bytes(start.min(end)),
            end: bytes(start.max(end)),
        },
    })
}

thread_local! {
    /// The modifiers held (macOS's Ctrl+click).
    static MODIFIERS: Cell<keyboard::Modifiers> = const { Cell::new(keyboard::Modifiers::empty()) };
}

impl<M> Hook<M> for Area<'_, M> {
    fn update(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        // (a nested area, or a control inside, has its say first)
        content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if shell.is_event_captured() {
            return;
        }
        let bounds = layout.bounds();
        // this subtree's offset from the window (a scroll area moves it): what the root saw
        // minus what we see
        let offset = match (POINTER.get(), cursor.position()) {
            (Some(window), Some(here)) => window - here,
            _ => Vector::ZERO,
        };
        let over = cursor.is_over(bounds);
        let at_pointer = || cursor.position().map(|p| p + offset);
        let by_key = matches!(event, Event::Keyboard(_));
        let open = match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                MODIFIERS.set(*m);
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
                if over && !OPENS_ON_RELEASE =>
            {
                at_pointer()
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right))
                if over && OPENS_ON_RELEASE =>
            {
                at_pointer()
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if over && cfg!(target_os = "macos") && MODIFIERS.get().control() =>
            {
                at_pointer()
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                if is_menu_key(key, *modifiers) && focused(tree) =>
            {
                let x = match (self.row, super::dir::rtl()) {
                    (false, _) => bounds.center_x(),
                    (true, false) => bounds.x + 12.0,
                    (true, true) => bounds.x + bounds.width - 12.0,
                };
                Some(Point::new(x, bounds.center_y()) + offset)
            }
            _ => None,
        };
        if let Some(at) = open {
            shell.publish((self.on_open)(at, selection(tree), by_key));
            shell.capture_event();
        }
    }
}

/// A key the open menu acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Home,
    End,
    /// Enter or Space.
    Activate,
    /// → (← in RTL): open the submenu.
    Into,
    /// ← (→ in RTL): close the submenu.
    Out,
    /// A letter: type-to-select.
    Letter(char),
}

/// The menu key `event` is (mirrored in RTL), if it is one. Esc is not: the host's Esc closes
/// the menu first (one Esc closes one thing).
pub fn key(event: &Event, rtl: bool) -> Option<Key> {
    let Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        modifiers,
        text: typed,
        ..
    }) = event
    else {
        return None;
    };
    let (into, out) = match rtl {
        true => (Named::ArrowLeft, Named::ArrowRight),
        false => (Named::ArrowRight, Named::ArrowLeft),
    };
    match key.as_ref() {
        keyboard::Key::Named(Named::ArrowUp) => Some(Key::Up),
        keyboard::Key::Named(Named::ArrowDown) => Some(Key::Down),
        keyboard::Key::Named(Named::Home) => Some(Key::Home),
        keyboard::Key::Named(Named::End) => Some(Key::End),
        keyboard::Key::Named(Named::Enter | Named::Space) => Some(Key::Activate),
        keyboard::Key::Named(n) if n == into => Some(Key::Into),
        keyboard::Key::Named(n) if n == out => Some(Key::Out),
        _ if modifiers.command() || modifiers.alt() => None,
        _ => typed
            .as_deref()
            .and_then(|t| t.chars().next())
            .filter(|c| c.is_alphanumeric())
            .map(Key::Letter),
    }
}

/// The open menu over the window: each of `cards` with its top-left corner at its point (window
/// coordinates, from [`place`]). A press outside the cards (either button) sends `dismiss` and is
/// taken, as is every key but Esc while the menu is open; the menu's keys go to `on_key`.
// (its motion, motion.md: 140 ms fade + 0.98 scale in, 100 ms fade out, is the app's `fade`
// scope round it; a dismissed menu fades out as a [`ghost`])
pub fn layer<'a, M: Clone + 'a>(
    cards: Vec<(Element<'a, M>, Point)>,
    dismiss: M,
    on_key: impl Fn(Key) -> M + 'a,
) -> Element<'a, M> {
    let mut layers: Vec<Element<'a, M>> = Vec::with_capacity(cards.len());
    for (card, at) in cards {
        layers.push(
            container(opaque(card))
                .padding(Padding {
                    top: at.y.max(0.0),
                    left: at.x.max(0.0),
                    ..Padding::ZERO
                })
                .into(),
        );
    }
    // (over the app's own surfaces the layer captures what lies behind once, for the cards'
    // glass; over media the stage's picture is behind already)
    super::glass::snapshot(wrap(
        stack(layers).width(Fill).height(Fill),
        Outside {
            dismiss,
            on_key: Box::new(on_key),
        },
    ))
}

/// A dismissed menu's `cards` as it fades out (`motion::CLOSE`): drawn where [`layer`] drew
/// them, taking no event (the page under it is live again at once).
pub fn ghost<'a, M: 'a>(cards: Vec<(Element<'a, M>, Point)>) -> Element<'a, M> {
    let layers: Vec<Element<'a, M>> = cards
        .into_iter()
        .map(|(card, at)| {
            container(card)
                .padding(Padding {
                    top: at.y.max(0.0),
                    left: at.x.max(0.0),
                    ..Padding::ZERO
                })
                .into()
        })
        .collect();
    // (the same tree as `layer`'s: the snapshot it took stays its backdrop)
    super::glass::snapshot(wrap(stack(layers).width(Fill).height(Fill), Inert))
}

/// `content` drawn and nothing else: no event, no hover, no pointer, no keyboard focus. For a
/// copy that only fades out (a closed dialog) over a page that is live again at once.
pub fn inert<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    wrap(content, Inert)
}

/// Takes no event, shows no hover and no pointer of its own (the page under it is live).
struct Inert;

impl<M> Hook<M> for Inert {
    fn operates(&self) -> bool {
        false
    }

    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        content.as_widget().draw(
            tree,
            renderer,
            theme,
            style,
            layout,
            mouse::Cursor::Unavailable,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        _: &Element<'_, M>,
        _: &Tree,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
        _: &iced::Renderer,
    ) -> mouse::Interaction {
        mouse::Interaction::None
    }

    fn update(
        &mut self,
        _: &mut Element<'_, M>,
        _: &mut Tree,
        _: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &iced::Renderer,
        _: &mut dyn Clipboard,
        _: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
    }
}

/// What the open menu does with what falls outside its cards.
struct Outside<'a, M> {
    dismiss: M,
    on_key: Box<dyn Fn(Key) -> M + 'a>,
}

/// What a mouse event outside an open menu does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Out {
    /// Closes the menu and is taken (a click outside does nothing else).
    Close,
    /// Closes the menu and goes on to the page: a right-click there opens its own menu in the
    /// old one's place (two menus never stack, the new target wins).
    CloseAndPass,
    /// Taken, nothing else (the wheel: the page does not scroll or zoom under a menu).
    Take,
    Pass,
}

fn outside(event: &Event) -> Out {
    use mouse::{Button, Event as E};
    match event {
        Event::Mouse(E::ButtonPressed(Button::Right)) if !OPENS_ON_RELEASE => Out::CloseAndPass,
        Event::Mouse(E::ButtonReleased(Button::Right)) if OPENS_ON_RELEASE => Out::CloseAndPass,
        // (Windows: the press goes on to the page; the menu turns on the release)
        Event::Mouse(E::ButtonPressed(Button::Right)) => Out::Pass,
        Event::Mouse(E::ButtonPressed(_)) => Out::Close,
        Event::Mouse(E::WheelScrolled { .. }) => Out::Take,
        Event::Touch(iced::touch::Event::FingerPressed { .. }) => Out::Close,
        _ => Out::Pass,
    }
}

impl<M: Clone> Hook<M> for Outside<'_, M> {
    fn update(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) = event {
            if !matches!(key.as_ref(), keyboard::Key::Named(Named::Escape)) {
                if let Some(k) = self::key(event, super::dir::rtl()) {
                    shell.publish((self.on_key)(k));
                }
                // (the page under the menu gets no keys while it is open)
                shell.capture_event();
            }
            return;
        }
        // the cards first (they are opaque: what lands on them stays there)
        content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if shell.is_event_captured() {
            return;
        }
        // (`opaque` takes presses over a card but not every release: on Windows, where the menu
        // turns on the release, a right release on the card itself must not close it; CI run
        // 47894603393)
        let over_card = layout
            .children()
            .filter_map(|padded| padded.children().next())
            .any(|card| cursor.is_over(card.bounds()));
        if over_card {
            if matches!(event, Event::Mouse(_)) {
                shell.capture_event();
            }
            return;
        }
        match outside(event) {
            Out::Close => {
                shell.publish(self.dismiss.clone());
                shell.capture_event();
            }
            Out::CloseAndPass => shell.publish(self.dismiss.clone()),
            Out::Take => shell.capture_event(),
            Out::Pass => {}
        }
    }
}

/// One menu row.
pub struct Row<'a, M> {
    pub icon: Icon,
    pub label: &'a str,
    /// The shortcut (Latin, left to right even in Arabic).
    pub hint: Option<&'a str>,
    /// It opens a submenu: a chevron at its end instead of a hint.
    pub submenu: bool,
    /// A toggle that is on: an accent check in the icon's place.
    pub checked: bool,
    /// The keyboard's row (or an open submenu's parent): the `accent_soft` shade.
    pub focused: bool,
    /// `None`: dimmed (it exists but does not apply now), no press.
    pub on_press: Option<M>,
    /// The pointer came onto the row (a submenu opens, another closes).
    pub on_enter: Option<M>,
}

/// A row's height (`MENU_ITEM_H`), as the design's `.mr`.
pub fn row_height() -> f32 {
    len(widget_e::MENU_ITEM_H)
}

/// A menu row: icon 16 (sub ink; the check in accent for a toggle that is on), 10 px, the label
/// (`MENU`), the hint (`MENU_HINT`, at least 8 px after the label) or a chevron (mirrored in RTL),
/// 34 px tall, 10 px in, radius 10. Hot: `hover`; keyboard: `accent_soft`; dimmed: 38 %. Plain
/// ink always (no red, even for the destructive group).
pub fn row<'a, M: Clone + 'a>(r: Row<'a, M>) -> Element<'a, M> {
    use iced::widget::button;
    let live = r.on_press.is_some();
    let ink = move |colour: iced::Color| if live { colour } else { faded(colour, 0.38) };
    let rtl = super::dir::rtl();
    let lead: Element<'a, M> = match r.checked {
        true => icon(Icon::Check, GLYPH).color(ink(c().accent)).into(),
        false => icon(r.icon, GLYPH).color(ink(c().text_sub)).into(),
    };
    let lead = container(lead).width(len(GLYPH)).center_x(len(GLYPH));
    let (role, small) = (Role::MENU, Role::MENU_HINT);
    let label = text(r.label)
        .size(super::text::size(role))
        .font(font(role))
        .color(ink(c().text))
        .wrapping(iced::widget::text::Wrapping::None);
    let end: Option<Element<'a, M>> = match (r.submenu, r.hint) {
        (true, _) => Some(
            icon(
                match rtl {
                    true => Icon::ChevronLeft,
                    false => Icon::ChevronRight,
                },
                CHEVRON,
            )
            .color(ink(c().text_muted))
            .into(),
        ),
        (false, Some(h)) => Some(
            container(
                text(h)
                    .size(super::text::size(small))
                    .font(font(small))
                    .color(ink(c().text_muted)),
            )
            .padding(super::dir::pad(Padding {
                left: HINT_GAP,
                ..Padding::ZERO
            }))
            .into(),
        ),
        (false, None) => None,
    };
    let content = crate::dir_row![]
        .push(lead)
        .push(Space::new().width(len(GLYPH_GAP)))
        .push(label)
        .push(Space::new().width(Fill))
        .push(end)
        .width(Fill)
        .align_y(Center);
    let corner = half(radius::TRACK);
    let focused = r.focused;
    let b = button(container(content).center_y(Fill))
        .width(Fill)
        .height(row_height())
        .padding([0.0, len(ROW_PAD)])
        .on_press_maybe(r.on_press) // mouse only: the menu's keys are the host's (`Key`)
        .style(move |_, status| {
            let hot = live && matches!(status, button::Status::Hovered | button::Status::Pressed);
            let fill = match () {
                _ if focused => Some(c().accent_soft),
                _ if hot => Some(c().hover),
                _ => None,
            };
            button::Style {
                background: fill.map(Into::into),
                text_color: c().text,
                border: Border::default().rounded(corner),
                ..button::Style::default()
            }
        });
    match r.on_enter {
        Some(m) => mouse_area(b).on_enter(m).into(),
        None => b.into(),
    }
}

/// A menu's separator (the floating menu's hairline: 5 px above and below, 6 px in).
pub fn separator<'a, M: 'a>() -> Element<'a, M> {
    super::option_list::floating_separator()
}

/// How a menu is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// Over media (the Viewer, the Player): the chrome's Liquid Glass ([`super::chrome::menu`]),
    /// its flat face where the renderer cannot draw glass.
    Glass,
    /// Over the app's own surfaces (library, sidebar, settings): the floating card, on Liquid
    /// Glass over a snapshot of the window under it (`glass::snapshot`, owner 2026-12-12) where
    /// the renderer can draw glass, else the flat card.
    Flat,
}

/// `items` on a card `width` wide and `height` tall ([`height`]), scrolling past `max_height`.
pub fn card<'a, M: 'a>(
    face: Face,
    width: f32,
    (height, max_height): (f32, f32),
    items: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    match (face, height > max_height) {
        (Face::Glass, false) => super::chrome::menu(width, items),
        (Face::Glass, true) => super::chrome::menu_scrolling(width, max_height, items),
        (Face::Flat, false) => super::glass::frosted(
            half(radius::DROPDOWN),
            super::option_list::floating_menu_width(width, items),
        ),
        (Face::Flat, true) => super::glass::frosted(
            half(radius::DROPDOWN),
            super::option_list::floating_menu_scrolling(width, max_height, items),
        ),
    }
}

/// A menu's height: `rows` rows and `separators` hairlines, its padding included.
pub fn height(rows: usize, separators: usize) -> f32 {
    super::option_list::floating_menu_height(rows, separators)
}

/// A menu's width for its rows' `(label, hint, submenu)`: content-fit between `min` and
/// [`MAX_W`].
pub fn width<'s>(
    rows: impl IntoIterator<Item = (&'s str, Option<&'s str>, bool)>,
    min: f32,
) -> f32 {
    let (role, small) = (Role::MENU, Role::MENU_HINT);
    let widest = rows
        .into_iter()
        .map(|(label, hint, submenu)| {
            let end = match (submenu, hint) {
                (true, _) => CHEVRON + HINT_GAP,
                (false, Some(h)) => {
                    HINT_GAP
                        + super::text::width(h, super::text::size(small), font(small))
                        + HINT_GAP
                }
                (false, None) => 0.0,
            };
            GLYPH + GLYPH_GAP + super::text::width(label, super::text::size(role), font(role)) + end
        })
        .fold(0.0f32, f32::max);
    let chrome = 2.0 * (ROW_PAD + widget_e::MENU_PAD);
    (widest + chrome).ceil().clamp(len(min), len(MAX_W))
}

/// Where a `menu` opened at `at` goes in a window `room` big: its top-start corner at `at`
/// (top-right in RTL, growing toward the inside); past the end edge it flips to the start side,
/// past the bottom it flips upward; clamped `MARGIN` inside only when neither way fits. The
/// point returned is its top-left corner.
pub fn place(at: Point, menu: Size, room: Size, rtl: bool) -> Point {
    let fits = |lo: f32, hi: f32, max: f32| lo >= MARGIN && hi <= max - MARGIN;
    let clamp = |v: f32, size: f32, max: f32| {
        v.min(max - size - MARGIN)
            .max(MARGIN.min(max - size).max(0.0))
    };
    let (forward, back) = match rtl {
        true => (at.x - menu.width, at.x),
        false => (at.x, at.x - menu.width),
    };
    let x = match () {
        _ if fits(forward, forward + menu.width, room.width) => forward,
        _ if fits(back, back + menu.width, room.width) => back,
        _ => clamp(forward, menu.width, room.width),
    };
    let y = match () {
        _ if fits(at.y, at.y + menu.height, room.height) => at.y,
        _ if fits(at.y - menu.height, at.y, room.height) => at.y - menu.height,
        _ => clamp(at.y, menu.height, room.height),
    };
    Point::new(x, y)
}

/// Where a submenu of `menu` goes beside its `parent` card, its first row level with the parent
/// row at `row_y` (window coordinates): on the end side, `SUB_GAP` away, flipped to the start
/// side when it does not fit; moved up when it would pass the bottom.
pub fn place_sub(parent: Rectangle, row_y: f32, menu: Size, room: Size, rtl: bool) -> Point {
    let pad = len(widget_e::MENU_PAD);
    let end = parent.x + parent.width + SUB_GAP;
    let start = parent.x - SUB_GAP - menu.width;
    let (forward, back) = match rtl {
        true => (start, end),
        false => (end, start),
    };
    let ok = |x: f32| x >= MARGIN && x + menu.width <= room.width - MARGIN;
    let x = match () {
        _ if ok(forward) => forward,
        _ if ok(back) => back,
        _ => forward.min(room.width - menu.width - MARGIN).max(MARGIN),
    };
    let y = (row_y - pad)
        .min(room.height - menu.height - MARGIN)
        .max(MARGIN.min(room.height - menu.height).max(0.0));
    Point::new(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Size = Size::new(1000.0, 700.0);

    /// AC-FADE-5 (review): a dismissed menu fading out takes no click (it reaches the page under
    /// it at once) and shows no pointer of its own, where the live menu takes both.
    #[test]
    fn ac_fade_5_a_fading_out_menu_lets_the_page_have_the_pointer() {
        use iced::advanced::clipboard;
        use iced_runtime::user_interface::{Cache, UserInterface};
        #[derive(Debug, Clone, PartialEq)]
        enum M {
            Page,
            Row,
            Dismiss,
        }
        let mut r = crate::testing::shot::renderer();
        let card = || -> Vec<(Element<'static, M>, Point)> {
            let rows = vec![row(Row {
                icon: Icon::Check,
                label: "Open",
                hint: None,
                submenu: false,
                checked: false,
                focused: false,
                on_press: Some(M::Row),
                on_enter: None,
            })];
            vec![(
                card(Face::Flat, 200.0, (60.0, 400.0), rows),
                Point::new(100.0, 100.0),
            )]
        };
        let page = || -> Element<'static, M> {
            mouse_area(Space::new().width(Fill).height(Fill))
                .on_press(M::Page) // mouse only: a test's page under the menu
                .interaction(mouse::Interaction::Crosshair)
                .into()
        };
        let over_row = mouse::Cursor::Available(Point::new(150.0, 120.0));
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let run = |view: Element<'static, M>, r: &mut iced::Renderer| {
            let mut ui = UserInterface::build(view, ROOM, Cache::default(), r);
            let mut out = Vec::new();
            let (state, _) = ui.update(
                &[press.clone(), release.clone()],
                over_row,
                r,
                &mut clipboard::Null,
                &mut out,
            );
            let pointer = match state {
                iced_runtime::user_interface::State::Updated {
                    mouse_interaction, ..
                } => mouse_interaction,
                iced_runtime::user_interface::State::Outdated => mouse::Interaction::None,
            };
            (out, pointer)
        };
        // the live menu: its row is pressed, the page gets nothing
        let live = stack![page(), layer(card(), M::Dismiss, |_| M::Dismiss)].into();
        let (out, _) = run(live, &mut r);
        assert!(out.contains(&M::Row) && !out.contains(&M::Page), "{out:?}");
        // the ghost: the page is pressed and its pointer shows
        let ghosted = stack![page(), ghost(card())].into();
        let (out, pointer) = run(ghosted, &mut r);
        assert_eq!(out, vec![M::Page]);
        assert_eq!(pointer, mouse::Interaction::Crosshair);
    }
    const MENU: Size = Size::new(250.0, 300.0);

    #[test]
    fn ac_ctx_5_a_menu_opens_from_the_pointer_toward_the_inside() {
        assert_eq!(
            place(Point::new(100.0, 100.0), MENU, ROOM, false),
            Point::new(100.0, 100.0)
        );
        // RTL: its top-right corner at the pointer, growing left
        assert_eq!(
            place(Point::new(500.0, 100.0), MENU, ROOM, true),
            Point::new(250.0, 100.0)
        );
    }

    #[test]
    fn ac_ctx_5_at_the_edges_it_flips_and_never_squashes() {
        // the end edge: flipped to the start side of the pointer
        assert_eq!(
            place(Point::new(900.0, 100.0), MENU, ROOM, false),
            Point::new(650.0, 100.0)
        );
        // the bottom: flipped upward
        assert_eq!(
            place(Point::new(100.0, 600.0), MENU, ROOM, false),
            Point::new(100.0, 300.0)
        );
        // RTL near the left edge: flipped to grow right
        assert_eq!(
            place(Point::new(100.0, 100.0), MENU, ROOM, true),
            Point::new(100.0, 100.0)
        );
        // neither way fits: clamped 8 px inside
        let tall = Size::new(250.0, 680.0);
        let p = place(Point::new(100.0, 350.0), tall, ROOM, false);
        assert_eq!(p.y, 12.0);
        assert!(p.y >= MARGIN - 0.01 && p.y + tall.height <= ROOM.height - MARGIN + 0.01);
    }

    #[test]
    fn ac_ctx_5_a_submenu_opens_on_the_end_side_and_flips() {
        let parent = Rectangle::new(Point::new(100.0, 100.0), Size::new(250.0, 300.0));
        let sub = Size::new(180.0, 200.0);
        let p = place_sub(parent, 160.0, sub, ROOM, false);
        assert_eq!(p.x, 354.0);
        let p = place_sub(parent, 160.0, sub, ROOM, true);
        assert_eq!(
            p.x, 354.0,
            "RTL: the start side does not fit, it flips to the end"
        );
        let right = Rectangle::new(Point::new(700.0, 100.0), Size::new(250.0, 300.0));
        assert_eq!(
            place_sub(right, 160.0, sub, ROOM, false).x,
            700.0 - 4.0 - 180.0
        );
    }

    #[derive(Debug, Clone, PartialEq)]
    enum T {
        Open(Point),
        Dismiss,
        Scrolled,
        Picked,
    }

    /// A page with a menu area under an open menu whose card is at (10, 10), 100 x 100.
    fn page_with_menu() -> Element<'static, T> {
        let page = area(
            mouse_area(Space::new().width(Fill).height(Fill)).on_scroll(|_| T::Scrolled),
            false,
            |p, _| T::Open(p),
        );
        let card = mouse_area(Space::new().width(100.0).height(100.0)).on_release(T::Picked);
        root(stack![
            page,
            layer(
                vec![(card.into(), Point::new(10.0, 10.0))],
                T::Dismiss,
                |_| { T::Picked }
            )
        ])
    }

    const WINDOW: Size = Size::new(400.0, 300.0);

    fn mouse(e: mouse::Event) -> Event {
        Event::Mouse(e)
    }

    /// AC-CTX-3 (review): a second right-click outside the open menu closes it AND reaches the
    /// page, which opens its own menu at the pointer (the new target replaces the old menu).
    #[test]
    fn ac_ctx_3_a_right_click_outside_the_menu_replaces_it() {
        use crate::testing::shot;
        use mouse::{Button, Event as E};
        let at = Point::new(300.0, 200.0);
        let got = shot::events(
            page_with_menu(),
            WINDOW,
            at,
            &[
                mouse(E::ButtonPressed(Button::Right)),
                mouse(E::ButtonReleased(Button::Right)),
            ],
        );
        assert_eq!(got, [T::Dismiss, T::Open(at)]);
        // a left click outside only closes it
        let got = shot::events(
            page_with_menu(),
            WINDOW,
            at,
            &[
                mouse(E::ButtonPressed(Button::Left)),
                mouse(E::ButtonReleased(Button::Left)),
            ],
        );
        assert_eq!(got, [T::Dismiss]);
        // on the card: nothing reaches the page, the menu stays
        let got = shot::events(
            page_with_menu(),
            WINDOW,
            Point::new(50.0, 50.0),
            &[
                mouse(E::ButtonPressed(Button::Right)),
                mouse(E::ButtonReleased(Button::Right)),
            ],
        );
        assert!(
            !got.iter().any(|m| matches!(m, T::Open(_) | T::Dismiss)),
            "{got:?}"
        );
    }

    /// AC-CTX-3 (review): the wheel does not reach the page under an open menu (the Viewer's
    /// photo zoomed under it).
    #[test]
    fn ac_ctx_3_the_wheel_stays_off_the_page_while_a_menu_is_open() {
        use crate::testing::shot;
        let wheel = mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
        });
        let got = shot::events(page_with_menu(), WINDOW, Point::new(300.0, 200.0), &[wheel]);
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn ac_ctx_5_menu_keys_mirror_in_rtl_and_esc_is_the_hosts() {
        let press = |named: Named| {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(named),
                modified_key: keyboard::Key::Named(named),
                physical_key: keyboard::key::Physical::Unidentified(
                    keyboard::key::NativeCode::Unidentified,
                ),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::empty(),
                text: None,
                repeat: false,
            })
        };
        assert_eq!(key(&press(Named::ArrowRight), false), Some(Key::Into));
        assert_eq!(key(&press(Named::ArrowRight), true), Some(Key::Out));
        assert_eq!(key(&press(Named::ArrowLeft), true), Some(Key::Into));
        assert_eq!(key(&press(Named::Enter), false), Some(Key::Activate));
        assert_eq!(key(&press(Named::Escape), false), None);
        assert!(is_menu_key(
            &keyboard::Key::Named(Named::F10),
            keyboard::Modifiers::SHIFT
        ));
        assert!(is_menu_key(
            &keyboard::Key::Named(Named::ContextMenu),
            keyboard::Modifiers::empty()
        ));
        assert!(!is_menu_key(
            &keyboard::Key::Named(Named::F10),
            keyboard::Modifiers::empty()
        ));
    }
}
