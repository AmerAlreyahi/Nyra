// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/dropdown.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! A dropdown: the design's language selector (`.oc-input`, as wide as a
//! settings row's control column; the value and "▾", the edge `accent` under
//! the cursor and while open) and its menu (`.oc-dropdown-menu`: the
//! `dropdown` material, a `rim` edge, radius 14), built from kit parts: one
//! `option_list::option` row per choice in the one `scroll` area (its
//! scrollbar is every other one's). It opens below (above when there is no
//! room); a pick, a click outside or Esc closes it. `combo`: the same with a
//! search field at the top of the menu (typing filters, Enter picks) and an
//! action at its foot that leaves it open (the Model row). `open` opens a
//! combo from code (its search field's id): an error card's "Choose another model".
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use iced::keyboard::{self, key::Named};
use iced::widget::{Space, column, container, text};
use iced::{Border, Center, Element, Event, Fill, Length, Point, Rectangle, Size, Vector};

use super::option_list::option;
use super::scroll::scroll;
use super::text::{MONO, font};
use super::themes::c;
use super::tokens::{Role, radius, size};

/// The opener's line and room: 12 px text on a 1.3 line, 7x11 px round it
/// (32 px with the edge, as `.oc-input`).
const LINE: f32 = 1.3;
const PAD: [f32; 2] = [7.0, 11.0];
/// The menu: 4 px in, rows 30 px, at most this tall (then it scrolls), and
/// its gap under the opener.
const MENU_PAD: f32 = 4.0;
const ROW_H: f32 = 30.0;
const MENU_MAX: f32 = 280.0;
const MENU_GAP: f32 = 4.0;

pub fn dropdown<'a, Message: Clone + 'a, T: ToString + PartialEq + Clone + 'a>(
    options: &'a [T],
    chosen: Option<T>,
    placeholder: &str,
    on_pick: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    let shown = chosen.as_ref().map(ToString::to_string);
    let at = options.iter().position(|o| chosen.as_ref() == Some(o));
    let picks = options.iter().map(|o| on_pick(o.clone())).collect();
    let rows = options.iter().map(|o| {
        let active = chosen.as_ref() == Some(o);
        option(
            o.to_string(),
            None,
            active,
            (INNER, ROW_H),
            on_pick(o.clone()),
        )
    });
    let menu = super::option_list::frame(scroll(column(rows)).height(Length::Shrink))
        .padding(MENU_PAD)
        .width(size::CONTROL_COLUMN)
        .max_height(MENU_MAX);
    Element::new(Dropdown {
        opener: opener(shown, placeholder, false),
        menu: menu.into(),
        on_open: None,
        foot: false,
        id: None,
        picks,
        at,
        rtl: super::dir::rtl(),
        menu_width: None,
    })
}

/// A menu button (the design's "···"): an elevated square with the ellipsis
/// that opens a menu of `rows` (label, whether it removes, what it sends),
/// `width` wide, hanging from the button's end edge; a removing row is in
/// the danger colour and sits after a hairline. A press closes the menu.
pub fn menu_button<'a, Message: Clone + 'a>(
    rows: Vec<(String, bool, Message)>,
    width: f32,
) -> Element<'a, Message> {
    use super::icon::{Icon, icon};
    let opener = container(icon(Icon::More, size::ICON_SMALL).color(c().text)).padding([7.0, 14.0]);
    menu(opener, rows, width)
}

/// `menu_button` with a words opener (the Steps sidebar's "Add step"): `glyph` and
/// `label`, as wide as its room, opening the same menu of `rows`.
pub fn menu_labelled<'a, Message: Clone + 'a>(
    glyph: char,
    label: &'a str,
    rows: Vec<(String, bool, Message)>,
    width: f32,
) -> Element<'a, Message> {
    let line = crate::dir_row![
        text(glyph)
            .font(super::icon::FONT)
            .size(size::ICON_SMALL)
            .color(c().text),
        super::text::text(Role::CONTROL, label),
        Space::new().width(Fill),
        super::icon::icon(super::icon::Icon::ChevronDown, size::ICON_SMALL).color(c().text_sub),
    ]
    .spacing(8.0)
    .align_y(Center);
    // the row fills the opener from its start edge (right in Arabic), a caret at the end
    let opener = container(line)
        .padding([7.0, 14.0])
        .width(Fill)
        .align_x(super::dir::start());
    menu(opener, rows, width)
}

fn menu<'a, Message: Clone + 'a>(
    opener: container::Container<'a, Message>,
    rows: Vec<(String, bool, Message)>,
    width: f32,
) -> Element<'a, Message> {
    let width = width.max(menu_fit(&rows));
    let inner = width - 2.0 * MENU_PAD - 2.0;
    let mut list = column![];
    for (label, removes, message) in rows {
        if removes {
            list = list.push(container(super::divider::divider()).padding([4.0, PAD[1]]));
        }
        let tint = removes.then_some(super::tokens::fixed::DANGER);
        list = list.push(super::option_list::tinted(
            label,
            None,
            false,
            (inner, ROW_H),
            tint,
            message,
        ));
    }
    let menu = super::option_list::frame(list)
        .padding(MENU_PAD)
        .width(width);
    let opener = opener.style(|_| container::Style {
        background: Some(c().elevated.into()),
        border: Border::default()
            .rounded(radius::TRACK)
            .width(1)
            .color(c().elevated_border),
        ..container::Style::default()
    });
    Element::new(Dropdown {
        opener: opener.into(),
        menu: menu.into(),
        on_open: None,
        foot: false,
        id: None,
        picks: Vec::new(),
        at: None,
        rtl: super::dir::rtl(),
        menu_width: Some(width),
    })
}

/// The room a menu needs so no row's label is cut: the longest label, a row's own
/// padding (10 px each side), the menu's padding and edge (a mixed Arabic + Latin
/// label cut in the middle reads as garbage, so it is never cut).
fn menu_fit<Message>(rows: &[(String, bool, Message)]) -> f32 {
    let role = Role::CONTROL;
    let longest = (rows.iter())
        .map(|(l, ..)| super::text::width(l, super::text::size(role), font(role)))
        .fold(0.0, f32::max);
    longest.ceil() + 2.0 * 10.0 + 2.0 * MENU_PAD + 2.0 + 2.0
}

/// The rows' width (the scroller beside them, 2 px apart).
const INNER: f32 = size::CONTROL_COLUMN - 2.0 * MENU_PAD - super::scroll::WIDTH - 2.0;

/// A `combo` row: its label, its tag (a quiet `badge`), whether it is the
/// current choice, and what a press sends.
pub type Row<'a, Message> = (String, Option<String>, bool, Message);

/// A `combo`'s search field: its widget id (the caller focuses it on
/// `on_open`), hint, text, and what typing and Enter send.
pub struct Search<'a, Message> {
    pub id: &'static str,
    pub hint: &'a str,
    pub query: &'a str,
    pub on_query: Box<dyn Fn(String) -> Message + 'a>,
    pub on_submit: Message,
}

/// A dropdown with a search: the opener shows `value` (mono: a value that is
/// code) or `placeholder`; the menu holds the search field, an optional
/// muted `note` line, the `rows` (filtered by the caller) and an optional
/// `foot` action (no message = a muted status line) whose press keeps the
/// menu open. `on_open` is sent when the menu opens.
pub fn combo<'a, Message: Clone + 'a>(
    value: Option<&str>,
    placeholder: &str,
    search: Search<'a, Message>,
    note: Option<String>,
    rows: Vec<Row<'a, Message>>,
    foot: Option<(String, Option<Message>)>,
    on_open: Message,
) -> Element<'a, Message> {
    let field = super::field::search(search.hint, search.query)
        .id(search.id)
        .on_input(search.on_query)
        .on_submit(search.on_submit)
        .width(Fill);
    let line = |s: String, h: f32| {
        container(super::text::muted(Role::NOTE, s))
            .padding([0.0, PAD[1]])
            .center_y(h)
            .width(Fill)
            .align_x(super::dir::start())
    };
    let room = COMBO_MAX
        - SEARCH_H
        - MENU_GAP
        - NOTE_H * f32::from(note.is_some())
        - ROW_H
        - FOOT_RULE
        - 1.0;
    let rows_h = (rows.len() as f32 * ROW_H).min(room);
    let rows = (rows.into_iter()).map(|(label, badge, active, message)| {
        option(label, badge, active, (INNER, ROW_H), message)
    });
    let mut menu = column![field]
        .push(Space::new().height(MENU_GAP))
        .push(note.map(|n| line(n, NOTE_H)))
        .push(scroll(column(rows)).height(rows_h));
    if let Some((label, message)) = foot {
        let rule = container(super::divider::divider()).padding([FOOT_RULE / 2.0, PAD[1]]);
        menu = menu.push(rule).push(match message {
            Some(m) => option(label, None, false, (INNER, ROW_H), m),
            None => line(label, ROW_H).into(),
        });
    }
    let menu = super::option_list::frame(menu)
        .padding(MENU_PAD)
        .width(size::CONTROL_COLUMN);
    Element::new(Dropdown {
        opener: opener(value.map(str::to_string), placeholder, true),
        menu: menu.into(),
        on_open: Some(on_open),
        foot: true,
        id: Some(widget::Id::new(search.id)),
        picks: Vec::new(),
        at: None,
        rtl: super::dir::rtl(),
        menu_width: None,
    })
}

/// A `combo`'s tallest menu, its search field and its note line.
const COMBO_MAX: f32 = 360.0;
const SEARCH_H: f32 = 32.0;
const NOTE_H: f32 = 24.0;
/// The room of the hairline over the foot (1 px in it).
const FOOT_RULE: f32 = 8.0;

/// The opener: the value (`text`; mono for code) or the placeholder
/// (`text_muted`), and "▾".
fn opener<'a, Message: 'a>(
    shown: Option<String>,
    placeholder: &str,
    mono: bool,
) -> Element<'a, Message> {
    let role = Role::NOTE;
    let face = match mono {
        true => super::text::mono(iced::font::Weight::Normal),
        false => font(role),
    };
    let full = shown.clone().unwrap_or_else(|| placeholder.to_string());
    // one line that stops before the arrow: cut in the middle, whole in a tooltip
    let room = size::CONTROL_COLUMN
        - 2.0 * PAD[1]
        - 2.0
        - super::text::width("▾", super::text::size(role), MONO)
        - 4.0;
    let line = super::text::cut_middle(&full, super::text::size(role), face, room);
    let cut = line != full;
    let value = text(line)
        .size(super::text::size(role))
        .font(face)
        .line_height(LINE)
        .wrapping(text::Wrapping::None)
        .color(match shown {
            Some(_) => c().text,
            None => c().text_muted,
        });
    let handle = super::icon::glyph(super::icon::Icon::ChevronDown.glyph(), size::ICON_SMALL)
        .color(c().text_sub);
    let value: Element<'a, Message> = match cut {
        true => super::tooltip::cut(value, full),
        false => value.into(),
    };
    // right to left: the value at the right, ▾ at the left
    let value = container(value)
        .width(Fill)
        .align_x(super::dir::start())
        .clip(true);
    container(crate::dir_row![value, handle].align_y(Center))
        .padding(PAD)
        .width(size::CONTROL_COLUMN)
        .style(|_| container::Style {
            background: Some(c().widget.into()),
            border: Border::default()
                .rounded(radius::TRACK)
                .width(1)
                .color(c().rim),
            ..container::Style::default()
        })
        .into()
}

struct Dropdown<'a, Message> {
    opener: Element<'a, Message>,
    menu: Element<'a, Message>,
    /// Sent as the menu opens (a combo focuses its search field).
    on_open: Option<Message>,
    /// The menu's last part is an action that leaves it open.
    foot: bool,
    /// A combo's id (its search field's): `open` finds it by it.
    id: Option<widget::Id>,
    /// What each choice sends and the chosen one's index: the arrows step
    /// along them while the menu is closed (a combo has none).
    picks: Vec<Message>,
    at: Option<usize>,
    rtl: bool,
    /// A menu wider than its opener (a menu button's): its width; it hangs
    /// from the opener's end edge.
    menu_width: Option<f32>,
}

/// Opens the combo whose search field is `id` (its `on_open` is not sent:
/// the caller focuses the search itself).
pub fn open<T: Send + 'static>(id: &'static str) -> iced::Task<T> {
    iced::advanced::widget::operate(open_op(id))
}

/// `open`'s operation.
pub fn open_op<T>(id: &'static str) -> impl widget::Operation<T> {
    struct Open(widget::Id);
    impl<T> widget::Operation<T> for Open {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation<T>)) {
            operate(self);
        }
        fn custom(&mut self, id: Option<&widget::Id>, _: Rectangle, state: &mut dyn std::any::Any) {
            if let (true, Some(state)) = (id == Some(&self.0), state.downcast_mut::<State>()) {
                state.open = true;
            }
        }
    }
    Open(widget::Id::new(id))
}

/// Open or not, and its keyboard focus (`kit::focus`: the dropdown is one
/// stop; Enter / Space open it, the arrows pick the next / last choice).
#[derive(Default)]
struct State {
    open: bool,
    /// When the menu opened and the time of the last frame (the menu grows and fades in: `MENU`).
    opened: Option<std::time::Instant>,
    now: std::cell::Cell<Option<std::time::Instant>>,
    focus: super::focus::State,
    /// Opened by the keyboard: the menu focuses its choice once laid out.
    keyed: bool,
}

impl widget::operation::Focusable for State {
    fn is_focused(&self) -> bool {
        self.focus.focused()
    }
    fn focus(&mut self) {
        widget::operation::Focusable::focus(&mut self.focus);
    }
    /// Kept while open: the combo's search field takes the focus then, and
    /// Esc / a pick come back to the dropdown.
    fn unfocus(&mut self) {
        if !self.open {
            widget::operation::Focusable::unfocus(&mut self.focus);
        }
    }
}

impl<'a, Message: Clone + 'a> Widget<Message, iced::Theme, iced::Renderer>
    for Dropdown<'a, Message>
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.opener), Tree::new(&self.menu)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.opener, &self.menu]);
    }

    fn size(&self) -> Size<Length> {
        self.opener.as_widget().size()
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        let state = tree.state.downcast_mut::<State>();
        operation.focusable(None, layout.bounds(), state);
        operation.custom(self.id.as_ref(), layout.bounds(), state);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        (self.opener.as_widget_mut()).layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        (self.opener.as_widget()).draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        let state = tree.state.downcast_ref::<State>();
        if state.focus.focused() {
            super::focus::shade(renderer, layout.bounds(), radius::TRACK, None);
        }
        if state.open || cursor.is_over(layout.bounds()) {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    border: Border::default()
                        .rounded(radius::TRACK)
                        .width(1)
                        .color(c().accent),
                    ..renderer::Quad::default()
                },
                iced::Color::TRANSPARENT,
            );
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        state.focus.on_mouse(event, shell);
        if let (true, Event::Window(iced::window::Event::RedrawRequested(_))) =
            (state.focus.focused(), event)
        {
            super::anim::ring::frame(layout.bounds(), radius::TRACK, shell);
        }
        if state.focus.focused() && !shell.is_event_captured() {
            use super::focus::{Key, Step};
            let sent = match super::focus::key(event, self.rtl, false) {
                Some(Key::Press) if !state.open => {
                    state.open = true;
                    state.keyed = true;
                    self.on_open.clone()
                }
                Some(Key::Step(s)) if !state.open => {
                    let to = match (s, self.at) {
                        (Step::On, Some(i)) => Some(i + 1),
                        (Step::Back, Some(i)) => i.checked_sub(1),
                        (_, None) => Some(0),
                    };
                    to.and_then(|i| self.picks.get(i).cloned())
                }
                _ => return,
            };
            super::focus::lead(true);
            if let Some(m) = sent {
                shell.publish(m);
            }
            shell.capture_event();
            shell.request_redraw();
            return;
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(layout.bounds()) =>
            {
                state.open = !state.open;
                if let (true, Some(m)) = (state.open, &self.on_open) {
                    shell.publish(m.clone());
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => shell.request_redraw(),
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        match cursor.is_over(layout.bounds()) {
            true => mouse::Interaction::Pointer,
            false => mouse::Interaction::None,
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _renderer: &iced::Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let Tree {
            state, children, ..
        } = tree;
        let state = state.downcast_mut::<State>();
        if !state.open {
            state.opened = None;
            return None;
        }
        let opened = *state.opened.get_or_insert_with(std::time::Instant::now);
        let opener = layout.bounds() + translation;
        Some(overlay::Element::new(Box::new(Menu {
            opened,
            now: &state.now,
            rtl: self.rtl,
            keyed: std::mem::take(&mut state.keyed).then_some(self.at.unwrap_or(0)),
            open: &mut state.open,
            tree: &mut children[1],
            menu: &mut self.menu,
            opener,
            foot: self.foot,
            wide: self.menu_width.map(|w| (w, self.rtl)),
        })))
    }
}

/// The open menu, over everything.
struct Menu<'a, 'b, Message> {
    /// When it opened, and where the last frame's time is kept (what `draw` reads).
    opened: std::time::Instant,
    now: &'b std::cell::Cell<Option<std::time::Instant>>,
    rtl: bool,
    /// Opened by the keyboard: focus this choice once laid out (not a combo:
    /// its search field takes the focus).
    keyed: Option<usize>,
    open: &'b mut bool,
    tree: &'b mut Tree,
    menu: &'b mut Element<'a, Message>,
    /// The opener's place in the window.
    opener: Rectangle,
    foot: bool,
    /// A menu button's menu: its width and the direction it hangs.
    wide: Option<(f32, bool)>,
}

impl<Message> overlay::Overlay<Message, iced::Theme, iced::Renderer> for Menu<'_, '_, Message> {
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        // (a combo sizes its own rows: its whole menu, edge and padding in)
        let max = match self.foot {
            true => COMBO_MAX + 2.0 * MENU_PAD + 2.0,
            false => MENU_MAX,
        };
        let width = self.wide.map_or(self.opener.width, |(w, _)| w);
        let limits = layout::Limits::new(Size::ZERO, Size::new(width.min(bounds.width), max));
        let node = (self.menu.as_widget_mut()).layout(self.tree, renderer, &limits);
        let h = node.size().height;
        let below = self.opener.y + self.opener.height + MENU_GAP;
        // below the opener; above it when the window has no room below
        let y = match below + h > bounds.height && self.opener.y - MENU_GAP - h >= 0.0 {
            true => self.opener.y - MENU_GAP - h,
            false => below,
        };
        // a wide menu hangs from the opener's end edge (left edge in right-to-left)
        let x = match self.wide {
            Some((w, false)) => (self.opener.x + self.opener.width - w).max(0.0),
            _ => self.opener.x,
        };
        // (never past the window's edge, the label's room first)
        let x = x.min(bounds.width - node.size().width).max(0.0);
        let node = node.move_to(Point::new(x, y));
        if let (Some(at), false) = (self.keyed.take(), self.foot) {
            let mut nth = super::focus::nth(at);
            (self.menu.as_widget_mut()).operate(self.tree, Layout::new(&node), renderer, &mut nth);
        }
        node
    }

    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        use iced::advanced::Renderer as _;
        let bounds = layout.bounds();
        let draw = |r: &mut iced::Renderer| {
            (self.menu.as_widget()).draw(self.tree, r, theme, style, layout, cursor, &bounds)
        };
        // the menu grows from the corner nearest its opener and fades in (`MENU`; none on the CPU renderer)
        let shown = super::motion::Shown::opening(super::motion::WIDGET, self.opened);
        let at = self.now.get().unwrap_or(self.opened);
        let (scale, _, dy) = shown.pose(at, super::motion::MENU_ENTER);
        super::fade::note_renderer(renderer);
        if super::fade::cpu() || (scale == 1.0 && dy == 0.0 && shown.alpha(at) >= 1.0) {
            return draw(renderer);
        }
        let above = bounds.y < self.opener.y;
        let from = Point::new(
            if self.rtl {
                bounds.x + bounds.width
            } else {
                bounds.x
            },
            if above {
                bounds.y + bounds.height
            } else {
                bounds.y
            },
        );
        super::fade::scoped(shown.alpha(at), || {
            renderer.with_transformation(
                iced::Transformation::translate(from.x, from.y + dy)
                    * iced::Transformation::scale(scale)
                    * iced::Transformation::translate(-from.x, -from.y),
                draw,
            )
        });
    }

    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        (self.menu.as_widget_mut()).operate(self.tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let inside = cursor.is_over(layout.bounds());
        if let Event::Window(iced::window::Event::RedrawRequested(now)) = event {
            self.now.set(Some(*now));
            let shown = super::motion::Shown::opening(super::motion::WIDGET, self.opened);
            if !super::fade::cpu() && shown.moving(*now) {
                shell.request_redraw_at(*now + super::motion::FRAME);
            }
        }
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(Named::Escape),
                ..
            }) => {
                *self.open = false;
                shell.capture_event();
                shell.request_redraw();
                return;
            }
            // Tab: closed, and the window's walk goes on from the dropdown
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(Named::Tab),
                ..
            }) => {
                *self.open = false;
                shell.request_redraw();
                return;
            }
            // up / down walk the choices (and a combo's search field)
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key @ (Named::ArrowUp | Named::ArrowDown)),
                ..
            }) => {
                super::focus::walk(
                    self.menu,
                    self.tree,
                    layout,
                    renderer,
                    *key == Named::ArrowUp,
                );
                super::focus::lead(true);
                shell.capture_event();
                shell.request_redraw();
                return;
            }
            // outside: closes (on the opener: only closes, it doesn't reopen)
            Event::Mouse(mouse::Event::ButtonPressed(_)) if !inside => {
                *self.open = false;
                shell.request_redraw();
                if cursor.is_over(self.opener) {
                    shell.capture_event();
                }
                return;
            }
            _ => {}
        }
        let bounds = layout.bounds();
        (self.menu.as_widget_mut()).update(
            self.tree, event, layout, cursor, renderer, clipboard, shell, &bounds,
        );
        // a row picked (not the foot's action) or Enter in the search: closed
        let on_foot = self.foot
            && (layout.children().next())
                .and_then(|parts| parts.children().last())
                .is_some_and(|f| cursor.is_over(f.bounds()));
        let released = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
        ) && inside
            && !on_foot;
        let entered = matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(Named::Enter),
                ..
            })
        );
        if (released || entered) && shell.is_event_captured() {
            *self.open = false;
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        (self.menu.as_widget()).mouse_interaction(self.tree, layout, cursor, &bounds, renderer)
    }
}

#[cfg(test)]
#[path = "dropdown_tests.rs"]
mod tests;
