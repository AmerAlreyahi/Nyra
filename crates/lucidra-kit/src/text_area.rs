// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/text_area.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The AI chat's composer (`ai-chat.js:379-411`): one `.oc-input` box (track,
//! a `rim` edge, radius 16, 10 px in, its parts 8 px apart) holding, top to
//! bottom, an optional line over the field (the attached screen's chip), the
//! message field (13 px, borderless, growing with its text up to `LINES`
//! lines, then scrolling) and its controls row. Enter is `on_enter`;
//! Shift+Enter and Ctrl+Enter break the line. As in the design, focus changes
//! nothing round the box (the caret shows it).
use iced::keyboard::{self, key::Named};
use iced::widget::text_editor::{self, Action, Binding, Content, KeyPress, Status};
use iced::widget::{container, mouse_area, stack};
use iced::{Border, Color, Element, Fill};

use super::themes::{c, control};
use super::tokens::{Role, radius};

/// It grows up to this many lines, then scrolls.
pub const LINES: f32 = 5.0;
const LINE_HEIGHT: f32 = 1.5;
/// The field's text room (`px-1.5`), the box's padding (`p-2.5`) and the gap
/// between its parts (`gap-2`).
const PAD: [f32; 2] = [0.0, 6.0];
const BOX_PAD: f32 = 10.0;
const GAP: f32 = 8.0;

/// Its text's height at most (`LINES` lines), logical px.
pub fn max_height() -> f32 {
    super::text::size(Role::CHAT) * LINE_HEIGHT * LINES
}

/// What a key does in it: Enter (no Shift / Ctrl) = `on_enter`, Shift / Ctrl +
/// Enter = a new line, the rest as any text field.
pub fn binding<M: Clone>(press: KeyPress, on_enter: &M) -> Option<Binding<M>> {
    if !matches!(press.status, Status::Focused { .. }) {
        return None;
    }
    let m = press.modifiers;
    match press.key.as_ref() {
        keyboard::Key::Named(Named::Enter) if !m.shift() && !m.control() => {
            Some(Binding::Custom(on_enter.clone()))
        }
        keyboard::Key::Named(Named::Enter) => Some(Binding::Enter),
        _ => Binding::from_key_press(press),
    }
}

/// The composer with `content` in its field (`id`, `placeholder`; `on_action`
/// edits it): `top` over the field, `controls` under it. A press anywhere in the
/// box that no part takes (its padding, beside the line) is `on_focus`: the caller
/// focuses the field (`operation::focus(id)`), so the whole box is the field.
#[allow(clippy::too_many_arguments)]
pub fn text_area<'a, M: Clone + 'a>(
    id: &'static str,
    placeholder: &'a str,
    content: &'a Content,
    on_action: impl Fn(Action) -> M + 'a,
    on_enter: M,
    top: Option<Element<'a, M>>,
    controls: Element<'a, M>,
    on_focus: M,
) -> Element<'a, M> {
    let field = text_editor::TextEditor::new(content)
        .id(id)
        // (right to left the editor's own placeholder would sit at the left:
        // an overlay below draws it from the start edge)
        .placeholder(if super::dir::rtl() { "" } else { placeholder })
        .on_action(on_action)
        .key_binding(move |press| binding(press, &on_enter))
        .font(super::text::font(Role::CHAT))
        .size(super::text::size(Role::CHAT))
        .line_height(LINE_HEIGHT)
        .padding(PAD)
        .height(iced::Shrink)
        .max_height(max_height())
        .style(|_, _| text_editor::Style {
            background: Color::TRANSPARENT.into(),
            border: Border::default(),
            placeholder: c().text_muted,
            value: c().text,
            selection: c().accent_soft,
        });
    // The field's place in the widget tree never changes, so it keeps the
    // keyboard's focus while typing (W52): the placeholder's layer is pushed
    // only right to left while empty, after the field (a stack keeps its first
    // child's state), and the parts are keyed (the chip over the field comes
    // and goes: the attached screen is sent with the first answer).
    let placeholder = (super::dir::rtl() && content.is_empty()).then(|| {
        container(
            super::text::paragraph(
                super::text::muted(Role::CHAT, placeholder).line_height(LINE_HEIGHT),
            )
            .width(Fill),
        )
        .padding(PAD)
    });
    // An empty line has no glyph to put the caret by, so iced draws it at the
    // left: right to left it is moved to the right edge, where typing starts
    // (once there is text the caret follows it: vendor/iced_graphics `caret_x`).
    // Always wrapped, so the field's place in the tree stays (W52).
    let at_right = super::dir::rtl() && content.is_empty();
    let field = super::wrap::wrap(field, CaretAtRight(at_right));
    let field = stack![field].push(placeholder);
    let parts = iced::widget::keyed::Column::new()
        .push_maybe(0, top)
        .push(1, field)
        .push(2, controls)
        .spacing(GAP)
        .width(Fill);
    let boxed = container(parts)
        .padding(BOX_PAD)
        .width(Fill)
        .style(|_| container::Style {
            background: Some(control().into()),
            border: Border::default()
                .rounded(radius::WINDOW)
                .width(1)
                .color(c().rim),
            ..container::Style::default()
        });
    mouse_area(boxed)
        .on_press(on_focus) // mouse only: a click focuses the editor; Tab reaches it as a field
        .interaction(iced::mouse::Interaction::Text)
        .into()
}

/// true = the field is drawn moved to its right edge (an empty field in a
/// right-to-left view: only its caret shows).
struct CaretAtRight(bool);

impl<M> super::wrap::Hook<M> for CaretAtRight {
    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let draw = |r: &mut iced::Renderer| {
            (content.as_widget()).draw(tree, r, theme, style, layout, cursor, viewport)
        };
        if self.0 {
            // the caret is 1 px wide, at the text's left edge
            let room = layout.bounds().width - 2.0 * PAD[1] - 1.0;
            renderer.with_translation(iced::Vector::new(room.max(0.0), 0.0), draw);
        } else {
            draw(renderer);
        }
    }
}

#[cfg(test)]
#[path = "text_area_tests.rs"]
mod tests;
