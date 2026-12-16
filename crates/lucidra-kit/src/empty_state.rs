// SPDX-License-Identifier: GPL-3.0-or-later
//! What a view shows when it has nothing to show (`docs/design/components/empty_state.md`, polish
//! 2026-12-07): a 72 px glyph tile (radius 20, the soft accent tint, a 32 px `accent` glyph), a
//! 22 / 600 heading, one or two 14 px lines saying why, ONE primary action (the accent button, 36
//! high) and at most one quiet one, and the primary's shortcut as keycaps. Centred, at most 440
//! wide; `placed` sets its centre at 40 % of the view's height. The order of the buttons mirrors in RTL (primary at the right); the
//! block is centred, so nothing else moves. The small variant (`small`) sits inside a panel.
use iced::widget::{Space, button, column, container};
use iced::{Border, Center, Element, Fill, Length};

use super::icon::{self, Icon};
use super::scale::{half, len};
use super::themes::{self, c};
use super::tokens::{Role, size, viewer as v};
use super::{dir, focus, keycap, text};

/// What the empty state says and offers.
pub struct EmptyState<'a, M> {
    pub glyph: Icon,
    pub headline: &'a str,
    pub body: &'a str,
    /// The one next action (its label and what it sends).
    pub primary: Option<(&'a str, M)>,
    /// At most one quiet action beside it.
    pub secondary: Option<(&'a str, M)>,
    /// The primary's shortcut, one keycap per key (`["Ctrl", "O"]`).
    pub keys: &'a [&'a str],
}

/// The block, centred in its own width (at most 420).
pub fn empty_state<'a, M: Clone + 'a>(e: EmptyState<'a, M>) -> Element<'a, M> {
    let [to_headline, to_body, to_buttons, between] = v::EMPTY_GAPS;
    let tile = container(icon::icon(e.glyph, v::EMPTY_GLYPH).color(c().accent))
        .center(len(v::EMPTY_TILE))
        .style(|_| {
            container::Style::default()
                .background(themes::selected())
                .border(Border::default().rounded(half(v::EMPTY_TILE_RADIUS)))
        });
    // each line shrink-wrapped and centred by its container: on stock iced an RTL line with an
    // alignment of its own is placed twice, and a mixed Arabic / Latin line can be laid out
    // wider than its room (PORTING.md, known gaps), so the body is broken into lines here
    let headline = container(text::text(Role::EMPTY_HEAD, e.headline)).center_x(Fill);
    // (line 1.5: the 14 px lines 21 apart)
    let body = column(
        lines(e.body, len(v::EMPTY_MAX_W - 20.0))
            .into_iter()
            .map(|l| {
                container(text::sub(Role::EMPTY_BODY, l).line_height(1.5))
                    .center_x(Fill)
                    .into()
            }),
    )
    .width(Fill);
    let mut block = column![
        tile,
        Space::new().height(len(to_headline)),
        headline,
        Space::new().height(len(to_body)),
        body,
    ]
    .align_x(Center)
    .width(Length::Fill)
    .max_width(len(v::EMPTY_MAX_W));
    let mut actions = Vec::new();
    if let Some((label, msg)) = e.primary {
        actions.push(primary(label, msg));
    }
    if let Some((label, msg)) = e.secondary {
        actions.push(quiet(label, msg));
    }
    if !actions.is_empty() {
        block = block.push(Space::new().height(len(to_buttons)));
        block = block.push(dir::row(actions).spacing(len(between)).align_y(Center));
    }
    if !e.keys.is_empty() {
        block = block.push(Space::new().height(len(10.0)));
        block = block.push(keys(e.keys));
    }
    block.into()
}

/// `s` broken at spaces into lines at most `room` px wide in `NOTE` (a word longer than the
/// room keeps its own line).
fn lines(s: &str, room: f32) -> Vec<String> {
    let (px, font) = (text::size(Role::EMPTY_BODY), text::font(Role::EMPTY_BODY));
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let next = match line.is_empty() {
            true => word.to_string(),
            false => format!("{line} {word}"),
        };
        if !line.is_empty() && text::width(&next, px, font) > room {
            out.push(std::mem::replace(&mut line, word.to_string()));
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

/// `block` centred across its room with its centre at 40 % of the height (spec: optically a
/// little above centre).
// ponytail: no radial accent glow behind the block (proposal §3.5): the CPU renderer has no
// radial gradient; add it with the GPU-only background pass (or a pre-rendered texture).
pub fn placed<'a, M: 'a>(block: impl Into<Element<'a, M>>) -> Element<'a, M> {
    column![
        Space::new().height(Length::FillPortion(2)),
        container(block).center_x(Fill),
        Space::new().height(Length::FillPortion(3)),
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// The accent button: 36 high, its label's width and 18 px each side, radius 10, the label in
/// `themes::on(accent)`.
pub fn primary<'a, M: Clone + 'a>(label: &'a str, msg: M) -> Element<'a, M> {
    let px = text::size(Role::CTA);
    let font = text::font(Role::CTA);
    let w = (text::width(label, px, font) + 2.0 * len(v::EMPTY_BUTTON_PAD))
        .ceil()
        .max(len(96.0));
    let corner = half(v::EMPTY_BUTTON_RADIUS);
    let b = button(
        container(
            iced::widget::text(label)
                .size(px)
                .font(font)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .center(Fill),
    )
    .width(w)
    .height(len(v::EMPTY_BUTTON_H))
    .padding(0)
    .style(move |_, status| {
        let fill = c().accent;
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(
                match hot {
                    true => super::colour::mix(fill, iced::Color::WHITE, 0.10),
                    false => fill,
                }
                .into(),
            ),
            text_color: themes::on(fill),
            border: Border::default()
                .rounded(corner)
                .width(if status == button::Status::Pressed {
                    2
                } else {
                    0
                })
                .color(c().bg),
            ..button::Style::default()
        }
    });
    focus::press(b, corner, Some(msg))
        .on_fill(c().accent)
        .into()
}

/// The quiet second action: text that acts, as tall as the primary.
pub fn quiet<'a, M: Clone + 'a>(label: &'a str, msg: M) -> Element<'a, M> {
    let px = text::size(Role::CTA);
    let corner = half(v::EMPTY_BUTTON_RADIUS);
    let b = button(
        container(
            iced::widget::text(label)
                .size(px)
                .font(text::font(Role::CONTROL))
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .center_y(Fill),
    )
    .height(len(v::EMPTY_BUTTON_H))
    .padding([0.0, len(16.0)])
    .style(move |_, status| {
        super::icon_button::quiet_style(false, false, corner, c().text_sub, status)
    });
    focus::press(b, corner, Some(msg)).into()
}

/// The shortcut as keycaps (`Ctrl` `O`), Latin and in this order in both directions.
fn keys<'a, M: 'a>(keys: &[&str]) -> Element<'a, M> {
    let caps = keys.iter().map(|k| {
        let w = (text::width(k, text::size(Role::KEYCAP), text::font(Role::KEYCAP)) + len(14.0))
            .ceil()
            .max(len(size::KEYCAP_H));
        container(keycap::keycap(k.to_string())).width(w).into()
    });
    iced::widget::Row::with_children(caps)
        .spacing(len(4.0))
        .align_y(Center)
        .into()
}

/// The small variant inside a panel (no tags yet): a 20 px glyph, a `NOTE` line, a quiet
/// action.
pub fn small<'a, M: Clone + 'a>(
    glyph: Icon,
    line: &'a str,
    action: Option<(&'a str, M)>,
) -> Element<'a, M> {
    let mut items: Vec<Element<'a, M>> = vec![
        icon::icon(glyph, 20.0).color(c().text_sub).into(),
        text::sub(Role::NOTE, line).into(),
    ];
    items.push(Space::new().width(Fill).into());
    if let Some((label, msg)) = action {
        items.push(quiet(label, msg));
    }
    dir::row(items)
        .spacing(len(10.0))
        .align_y(Center)
        .width(Fill)
        .into()
}
