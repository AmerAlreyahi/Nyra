// SPDX-License-Identifier: GPL-3.0-or-later
//! The card's indexing section (I2, with Details = I1's rows): title and estimate, the share
//! large at the end, one bar, a chip per stage, the organised count, and the controls of the run
//! (AC-ACT-3). The states (paused, Saver, stopped, done) are the boards' `indexing-*`.
use iced::widget::{Space, column, container};
use iced::{Border, Center, Element, Fill};
use lucidra_kit::button::{self as kbutton, Kind};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, fixed, radius};
use lucidra_kit::{dir, text};

use super::bars;
use super::words::{fmt, percent, section};
use crate::activity::notices::What;
use crate::activity::{Indexing, Msg, Run, Stage, StageKind, StageState};
use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::view::library::group;

fn act(m: Msg) -> Message {
    Message::Activity(m)
}

fn stage_name(k: StageKind, s: &Strings) -> &'static str {
    match k {
        StageKind::Files => s.act_stage_files,
        StageKind::Thumbnails => s.act_stage_thumbs,
        StageKind::Categories => s.act_stage_categories,
        StageKind::Faces => s.act_stage_faces,
        StageKind::Sidecars => s.act_stage_sidecars,
    }
}

/// How a chip is tinted.
#[derive(Clone, Copy)]
enum Tone {
    Done,
    Active,
    Quiet,
    Stopped,
}

/// A stage chip: a chip, not a tile (AC-ACT-7b): a pill of tint with its words.
fn chip<'a>(label: String, tone: Tone, check: bool) -> Element<'a, Message> {
    let ink = match tone {
        Tone::Done => fixed::SUCCESS,
        Tone::Active => c().accent,
        Tone::Quiet => c().text_sub,
        Tone::Stopped => fixed::DANGER,
    };
    let mut parts: Vec<Element<'a, Message>> = Vec::new();
    if check {
        parts.push(icon::icon(Icon::Check, 12.0).color(ink).into());
    }
    parts.push(text::own(Role::META, label).color(ink).into());
    container(dir::row(parts).spacing(5).align_y(Center))
        .padding([4.0, 10.0])
        .style(move |_| container::Style {
            background: Some(
                match tone {
                    Tone::Quiet => c().hover,
                    _ => iced::Color { a: 0.14, ..ink },
                }
                .into(),
            ),
            border: Border::default().rounded(radius::FULL),
            ..container::Style::default()
        })
        .into()
}

fn stage_chip<'a>(st: &Stage, s: &'static Strings) -> Element<'a, Message> {
    let name = stage_name(st.kind, s);
    match st.state {
        StageState::Done => chip(name.to_string(), Tone::Done, true),
        StageState::Stopped => chip(format!("{name} · {}", s.act_stopped), Tone::Stopped, false),
        StageState::Waiting => chip(format!("{name} · {}", s.act_waiting), Tone::Quiet, false),
        StageState::Working => chip(
            format!(
                "{name} {}",
                super::words::ltr(format!("{}%", percent(st.share)))
            ),
            Tone::Active,
            false,
        ),
    }
}

/// A banner box on a tint (Saver, stopped, done).
fn banner<'a>(ink: iced::Color, words: String) -> Element<'a, Message> {
    container(text::own(Role::NOTE, words).color(c().text).width(Fill))
        .padding(12.0)
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(iced::Color { a: 0.2, ..ink }.into()),
            border: Border::default().rounded(radius::CARD),
            ..container::Style::default()
        })
        .into()
}

/// A labelled button: an optional glyph, then the words; `primary` is the bold one.
pub(super) fn action<'a>(
    glyph: Option<Icon>,
    label: &'a str,
    kind: Kind,
    m: Msg,
    primary: bool,
) -> Element<'a, Message> {
    let word = match primary {
        true => text::text(Role::CTA, label),
        false => text::text(Role::CONTROL, label),
    };
    let mut parts: Vec<Element<'a, Message>> = Vec::new();
    if let Some(g) = glyph {
        parts.push(icon::icon(g, 14.0).into());
    }
    parts.push(word.into());
    let content = dir::row(parts).spacing(7).align_y(Center);
    let content = container(content).padding([5.0, 10.0]);
    kbutton::button(content, kind, Some(act(m)))
}

/// Details open: one row per stage (name, done / total, a 4 px bar).
fn rows<'a>(i: &Indexing, s: &'static Strings) -> Element<'a, Message> {
    let mut col = column![].spacing(10).width(Fill).align_x(dir::start());
    for st in &i.stages {
        let figures = match st.state {
            StageState::Done => st.total.to_string(),
            _ => format!("{} / {}", st.done, st.total),
        };
        col = col.push(
            column![
                dir::row([
                    text::text(Role::ROW_TITLE, stage_name(st.kind, s))
                        .color(c().text)
                        .into(),
                    Space::new().width(Fill).into(),
                    text::own(Role::META, super::words::ltr(figures))
                        .color(c().text_sub)
                        .into(),
                ])
                .align_y(Center),
                bars::bar(st.share, Fill, 4.0),
            ]
            .spacing(5),
        );
    }
    col.into()
}

/// The section for the run `i`.
pub fn section_view<'a>(
    state: &'a State,
    s: &'static Strings,
    i: &'a Indexing,
) -> Element<'a, Message> {
    let (title, sub) = section(i, s);
    let share = state.index_share.get(0, state.now).clamp(0.0, 1.0);
    let share = match i.run {
        // (a run the model made without a glide's history: the model's own share)
        Run::Done { .. } | Run::Failed { .. } | Run::SaverPaused => i.share,
        _ => share.max(0.0),
    };
    let grey = matches!(i.run, Run::Paused);
    let mut words: Vec<Element<'a, Message>> =
        vec![text::text(Role::CARD_HEADING, title).color(c().text).into()];
    if !sub.is_empty() {
        words.push(text::own(Role::META, sub).color(c().text_sub).into());
    }
    let head = dir::row([
        column(words).spacing(2).align_x(dir::start()).into(),
        Space::new().width(Fill).into(),
        text::own(
            Role {
                size: 24.0,
                weight: iced::font::Weight::Semibold,
                mono: false,
            },
            super::words::ltr(format!("{} %", percent(share))),
        )
        .color(match grey {
            true => c().text_sub,
            false => c().accent,
        })
        .into(),
    ])
    .align_y(Center);
    let (done, total) = i.organised();
    let details = state.activity.details;
    // (a sidecar-only run has no photos to count)
    let counted = match total {
        0 => String::new(),
        _ => fmt(s.act_organised, &[&group(done), &group(total)]),
    };
    let organised = dir::row([
        text::own(Role::META, counted).color(c().text_sub).into(),
        Space::new().width(Fill).into(),
        kbutton::button(
            text::text(
                Role::META_STRONG,
                match details {
                    true => s.act_less,
                    false => s.act_details,
                },
            )
            .color(c().accent),
            Kind::Quiet,
            Some(act(Msg::Details)),
        ),
    ])
    .align_y(Center);
    // (a chip row that wraps: the stopped chips carry words; in Arabic the order is reversed by hand)
    let chips = iced::widget::row(dir::order(
        i.stages.iter().map(|st| stage_chip(st, s)).collect(),
    ))
    .spacing(8)
    .wrap()
    .vertical_spacing(8)
    .align_x(dir::start());
    let mut col = column![head, bars::bar(share, Fill, 6.0)]
        .spacing(10)
        .width(Fill)
        .align_x(dir::start());
    // (the notice words under the bar for the states that have one)
    match i.run {
        Run::SaverPaused => col = col.push(banner(fixed::WARN, s.act_saver_banner.to_string())),
        Run::Failed { .. } => {
            let done = state
                .activity
                .notices
                .iter()
                .find_map(|n| match n.what {
                    What::IndexingStopped { done } => Some(done),
                    _ => None,
                })
                .unwrap_or(0);
            col = col.push(banner(
                fixed::DANGER,
                fmt(s.act_write_banner, &[&group(done)]),
            ));
        }
        Run::Done { .. } => col = col.push(banner(fixed::SUCCESS, s.act_done_banner.to_string())),
        _ => {}
    }
    col = col.push(chips).push(organised);
    if details {
        col = col.push(rows(i, s));
    }
    let buttons = match i.run {
        Run::Running => vec![
            action(
                Some(Icon::Pause),
                s.act_pause,
                Kind::Elevated,
                Msg::Pause,
                true,
            ),
            action(
                Some(Icon::Square),
                s.act_stop,
                Kind::Quiet,
                Msg::Stop,
                false,
            ),
        ],
        Run::Paused => vec![
            action(
                Some(Icon::Play),
                s.act_resume,
                Kind::Elevated,
                Msg::Resume,
                true,
            ),
            action(
                Some(Icon::Square),
                s.act_stop,
                Kind::Quiet,
                Msg::Stop,
                false,
            ),
        ],
        Run::SaverPaused => vec![
            action(None, s.act_run_anyway, Kind::Elevated, Msg::RunAnyway, true),
            action(
                Some(Icon::Square),
                s.act_stop,
                Kind::Quiet,
                Msg::Stop,
                false,
            ),
        ],
        Run::Failed { .. } => vec![
            action(
                Some(Icon::Refresh),
                s.act_try_again,
                Kind::Elevated,
                Msg::TryAgain,
                true,
            ),
            action(None, s.act_details, Kind::Quiet, Msg::Details, false),
            action(
                Some(Icon::Square),
                s.act_stop,
                Kind::Quiet,
                Msg::Stop,
                false,
            ),
        ],
        Run::Done { .. } => vec![
            action(None, s.act_index_again, Kind::Elevated, Msg::TryAgain, true),
            action(None, s.act_close, Kind::Quiet, Msg::CloseDone, false),
        ],
    };
    col = col.push(dir::row(buttons).spacing(10).align_y(Center));
    col.into()
}
