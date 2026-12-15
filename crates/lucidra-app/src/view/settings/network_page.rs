// SPDX-License-Identifier: GPL-3.0-or-later
//! The Network & privacy page (canvas `SettingsModal-Privacy`): the banner, the table of what
//! leaves the computer (the real list, `crate::network::FEATURES`), and what is kept here.

use super::*;
use crate::network::FEATURES;
use iced::widget::column;
use lucidra_kit::tokens::fixed;

/// The table's columns: feature, what leaves, where it goes, the state.
const COLS: [u16; 3] = [3, 5, 4];
const STATE_W: f32 = 64.0;

/// One line of the table: the three words columns and the state at the end.
fn table_row<'a>(
    cells: [Element<'a, Message>; 3],
    state: Element<'a, Message>,
) -> Element<'a, Message> {
    let [a, b, d] = cells;
    let cell = |e: Element<'a, Message>, i: usize| {
        container(e)
            .width(iced::Length::FillPortion(COLS[i]))
            .align_x(dir::start())
    };
    dir::row([
        cell(a, 0).into(),
        cell(b, 1).into(),
        cell(d, 2).into(),
        container(state).width(STATE_W).align_x(dir::end()).into(),
    ])
    .spacing(12)
    .align_y(Center)
    .into()
}

/// The banner: "No account. No telemetry." (accent tint, the board's `.banner`).
fn banner<'a>(s: &'static Strings) -> Element<'a, Message> {
    let tile = container(icon::icon(Icon::Shield, 20.0).color(c().accent))
        .center(40)
        .style(|_| container::Style {
            background: Some(c().accent_soft.into()),
            border: Border::default().rounded(12),
            ..container::Style::default()
        });
    container(
        dir::row([
            tile.into(),
            column![
                text::text(H2, s.net_banner_t),
                lines(sub(DESC, s.net_banner_d))
            ]
            .spacing(3)
            .width(Fill)
            .align_x(dir::start())
            .into(),
        ])
        .spacing(14)
        .align_y(Center),
    )
    .padding([16, 18])
    .width(Fill)
    .style(|_| container::Style {
        background: Some(c().accent_soft.into()),
        border: Border::default().rounded(14).width(1).color(Color {
            a: 0.28,
            ..c().accent
        }),
        ..container::Style::default()
    })
    .into()
}

/// Network & privacy (AC-SET-5, AC-SET-6).
pub(super) fn network<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let head = |words: &'static str| sub(SMALL, words).into();
    let mut table = column![
        table_row(
            [head(s.col_feature), head(s.sec_leaves), head(s.col_where)],
            sub(SMALL, s.on).into(),
        ),
        hairline(),
    ]
    .spacing(8);
    for f in &FEATURES {
        let on = (f.on)(&state.settings);
        table = table.push(table_row(
            [
                text::text(OPTION, (f.name)(s)).into(),
                lines(sub(DESC, (f.what)(s))),
                lines(sub(DESC, (f.whither)(s))),
            ],
            // ponytail: shown, not switched; the first feature brings its switch message
            sub(SMALL, [s.off, s.on][usize::from(on)]).into(),
        ));
    }
    // (what runs on this computer is always listed last: it is the only row while the list is empty)
    table = table.push(table_row(
        [
            text::text(OPTION, s.net_local_name).into(),
            lines(sub(DESC, s.net_nothing)),
            lines(sub(DESC, s.net_here)),
        ],
        text::text(SMALL, s.net_local).color(fixed::SUCCESS).into(),
    ));
    let mut leaves = column![heading(s.sec_leaves)].spacing(4);
    if FEATURES.is_empty() {
        leaves = leaves.push(container(lines(sub(DESC, s.net_none))).padding(MARK_PAD));
    }
    leaves = leaves.push(container(table).padding(MARK_PAD));

    let lib = &state.library;
    let used = lib
        .cache_used
        .map_or_else(|| "…".to_string(), |n| crate::view::library::bytes(n, s));
    let clear = |msg: Message| {
        container(setting_row::action(s.l_clear, Kind::Elevated, Some(msg))).width(90)
    };
    let thumbs = setting_row(
        s.kept_thumbs,
        // (the words own their `{}`: the size is the cache's)
        i18n::fmt(s.kept_thumbs_d, &[&used]),
        clear(Message::Library(crate::library::Msg::ClearCache)).into(),
        // (the Library page's hit marks this size row there; here it is not a hit)
        Spot::Page,
        mark,
    );
    let resume = setting_row(
        s.resume_positions,
        i18n::fmt(s.resume_positions_d, &[&state.settings.video.resume.len()]),
        clear(Message::ClearResume).into(),
        Spot::Resume,
        mark,
    );
    vec![
        banner(s),
        leaves.into(),
        column![heading(s.sec_kept), thumbs, resume]
            .spacing(4)
            .into(),
    ]
}
