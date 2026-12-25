// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! Rows the pages share: choosers, preview cards, choice rows.

use super::*;
use iced::widget::column;

/// The outlined choice every picker uses: the accent outline round the chosen one, a soft fill
/// under the cursor.
pub(super) fn chooser<'a>(
    content: impl Into<Element<'a, Message>>,
    padding: Padding,
    radius: f32,
    chosen: bool,
    on_press: Message,
) -> Element<'a, Message> {
    focus::press(
        button(content)
            .width(Fill)
            .padding(padding)
            .style(move |_, status| {
                let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
                // (OLED has no outline: the chosen one is a faint white fill, AC-OLED-4 / -5)
                let oled = themes::oled();
                button::Style {
                    background: match (chosen, hot) {
                        (true, _) if oled => Some(themes::selected().into()),
                        (false, true) => Some(c().hover.into()),
                        _ => None,
                    },
                    border: Border::default().rounded(radius).width(1.5).color(
                        match chosen && !oled {
                            true => c().accent,
                            false => Color::TRANSPARENT,
                        },
                    ),
                    ..button::Style::default()
                }
            }),
        radius,
        Some(on_press),
    )
    .into()
}

/// A preview card (`.op`): the tiny window, then its name (and a quiet line), the check.
pub(super) fn preview_card<'a>(
    preview: Element<'a, Message>,
    name: &'a str,
    desc: Option<&'a str>,
    chosen: bool,
    on_press: Message,
) -> Element<'a, Message> {
    // the name, then the check at the end of the same line; a quiet line goes UNDER them (four mode
    // cards in a row are narrow: beside the name it squeezed the check into an oval and, in Arabic,
    // wrapped out of the card), room kept for two lines so every card of a row is as tall
    let mut head: Vec<Element<'a, Message>> = vec![text::text(OPTION, name).into()];
    head.push(Space::new().width(Fill).into());
    if chosen {
        head.push(check());
    }
    let head = container(dir::row(head).spacing(6).align_y(Center)).height(24);
    let label = match desc {
        Some(desc) => container(column![head, lines(sub(DESC, desc))].spacing(2))
            .height(PREVIEW_LABEL_H_WITH_LINE)
            .padding(Padding {
                top: 2.0,
                right: 6.0,
                bottom: 4.0,
                left: 6.0,
            }),
        None => container(head.height(28).align_y(Center)).padding(Padding {
            top: 0.0,
            right: 6.0,
            bottom: 4.0,
            left: 6.0,
        }),
    };
    chooser(
        column![preview, label].spacing(6),
        Padding {
            top: 4.0,
            right: 4.0,
            bottom: 0.0,
            left: 4.0,
        },
        14.0,
        chosen,
        on_press,
    )
}

/// A choice row (`.lr`): its name, a quiet second name, the check.
pub(super) fn choice_row<'a>(
    name: &'a str,
    second: Option<&'a str>,
    chosen: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let mut parts: Vec<Element<'a, Message>> = vec![text::own(CHOICE, name).into()];
    if let Some(second) = second {
        parts.push(sub(DESC, second).into());
    }
    parts.push(Space::new().width(Fill).into());
    if chosen {
        parts.push(check());
    }
    chooser(
        container(dir::row(parts).spacing(10).align_y(Center))
            .height(40)
            .align_y(Center),
        Padding::from([0.0, 12.0]),
        12.0,
        chosen,
        on_press,
    )
}

/// `p` % as the interface size rows write it (Auto's 90–150 in 5 % steps: static text).
pub(super) fn percent_label(p: u32) -> &'static str {
    const LABELS: [&str; 13] = [
        "90%", "95%", "100%", "105%", "110%", "115%", "120%", "125%", "130%", "135%", "140%",
        "145%", "150%",
    ];
    let i = (p.clamp(90, 150) - 90) / 5;
    LABELS[i as usize]
}

/// Choice rows two to a line.
pub(super) fn pairs<'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut out = column![].spacing(8);
    let mut rows = rows.into_iter().peekable();
    while rows.peek().is_some() {
        let mut line: Vec<Element<'a, Message>> = rows.by_ref().take(2).collect();
        if line.len() < 2 {
            line.push(Space::new().width(Fill).into());
        }
        out = out.push(dir::row(line).spacing(16));
    }
    out.into()
}

thread_local! {
    /// The window being drawn is narrow (set by the dialog before its page is built).
    static NARROW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Under this window width a row's control column (300 px) leaves its words too little.
const NARROW_UNDER: f32 = 900.0;

/// The dialog is about to be built for a window this wide.
pub(super) fn window_is(width: f32) {
    NARROW.set(width < NARROW_UNDER);
}

/// One setting row (title + description on the start side, control on the end side; in a narrow window a
/// wide control under them: 2026-12-24, "Resume playback" had no name left at 720 px).
pub(super) fn setting_row<'a>(
    name: &'a str,
    desc: impl iced::widget::text::IntoFragment<'a>,
    control: Element<'a, Message>,
    spot: Spot,
    mark: Option<(Spot, f32)>,
) -> Element<'a, Message> {
    // (a control that leaves the words no room stands under them; a switch never does)
    let small = matches!(control.as_widget().size().width, iced::Length::Fixed(w) if w < 100.0);
    let words = column![text::text(CHOICE, name), lines(sub(DESC, desc))]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start());
    let row: Element<'a, Message> = match NARROW.get() && !small {
        true => column![words, control]
            .spacing(8)
            .width(Fill)
            .align_x(dir::start())
            .into(),
        false => dir::row([words.into(), control])
            .spacing(16)
            .align_y(Center)
            .into(),
    };
    markable(row, marked_by(mark, spot))
}

/// A section's head: its name, level with the rows' text.
pub(super) fn heading<'a>(words: &'a str) -> Element<'a, Message> {
    container(text::text(H2, words))
        .width(Fill)
        .align_x(dir::start())
        .padding(MARK_PAD)
        .into()
}

/// An on / off setting's control: the kit's switch at the row's end.
pub(super) fn switch<'a>(
    name: &'a str,
    on: bool,
    s: &'static Strings,
    pick: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    container(segmented::boolean(name, [s.off, s.on], on, pick))
        .width(56)
        .into()
}

/// A control in the row's control column.
pub(super) fn control<'a>(control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(control)
        .width(lucidra_kit::tokens::size::CONTROL_COLUMN)
        .into()
}

/// `page`'s sections as the boards draw them: the heading, then each row in the order of the
/// page's list (`settings_order`), built by `row`; `after` adds what follows a row without being
/// a row of its own (the update status).
pub(super) fn sections<'a>(
    page: &'static [crate::settings_order::Sect],
    s: &'static Strings,
    row: impl Fn(Spot) -> Element<'a, Message>,
) -> Vec<Element<'a, Message>> {
    page.iter()
        .map(|sect| {
            let rows = sect.rows.iter().map(|spot| row(*spot));
            column(std::iter::once(heading((sect.head)(s))).chain(rows))
                .spacing(4)
                .into()
        })
        .collect()
}
