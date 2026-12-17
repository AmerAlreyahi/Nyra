// SPDX-License-Identifier: GPL-3.0-or-later
//! Step 2: Folders (the found folders with their counts, Add folder; the empty and loading states).
use iced::widget::{Space, button, column, container};
use iced::{Border, Center, Element, Fill};
use lucidra_kit::button::Kind;
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{button as kit_button, dir, focus, text};

use super::{Message, g, heading, note, raised};
use crate::app::State;
use crate::i18n::{self, Strings};
use crate::onboarding::Msg;
use crate::onboarding::count::{Count, Kind as Counted};
use crate::onboarding::model::{Guide, Row};

/// 2,914 with the comma between thousands (digits stay Latin, as the boards).
fn grouped(n: u32) -> String {
    let digits: Vec<char> = n.to_string().chars().collect();
    let groups: Vec<String> = digits
        .rchunks(3)
        .rev()
        .map(|g| g.iter().collect())
        .collect();
    groups.join(",")
}

/// "2,914 photos", "100,000+ photos"; nothing while it is not known.
fn count_words(row: &Row, s: &'static Strings) -> Option<String> {
    let Count::Known { n, capped } = row.count else {
        return None;
    };
    let n = format!("{}{}", grouped(n), if capped { "+" } else { "" });
    let template = match row.kind {
        Counted::Photos => s.ob_n_photos,
        Counted::Videos => s.ob_n_videos,
        Counted::Songs => s.ob_n_songs,
        Counted::Items => s.ob_n_items,
    };
    Some(i18n::fmt(template, &[&n]))
}

fn name(row: &Row, s: &'static Strings) -> String {
    use lucidra_core::folders::Standard;
    match row.standard {
        Some(Standard::Pictures) => s.f_pictures.into(),
        Some(Standard::Videos) => s.f_videos.into(),
        Some(Standard::Music) => s.f_music.into(),
        None => row
            .path
            .file_name()
            .map_or_else(|| row.shown.clone(), |n| n.to_string_lossy().into_owned()),
    }
}

fn glyph(kind: Counted) -> Icon {
    match kind {
        Counted::Photos => Icon::Picture,
        Counted::Videos => Icon::Film,
        Counted::Songs => Icon::Music,
        Counted::Items => Icon::Folder,
    }
}

/// One folder row: its tick, glyph, name and path, and the count at the end.
fn row<'a>(row: &'a Row, s: &'static Strings) -> Element<'a, Message> {
    let unreadable = row.count == Count::Unreadable;
    let words = column![
        container(text::own(Role::CHOICE_TITLE, name(row, s)))
            .width(Fill)
            .align_x(dir::start()),
        // (a path stays left-to-right whatever the language)
        container(if unreadable {
            text::error(Role::CHOICE_DESC, s.ob_cant_read)
        } else {
            text::own(Role::CHOICE_DESC, row.shown.as_str()).color(c().text_muted)
        })
        .width(Fill)
        .align_x(dir::start()),
    ]
    .spacing(2)
    .width(Fill);
    let tick = crate::view::found::tick_box(row.ticked && !unreadable);
    let count: Element<'a, Message> = match count_words(row, s) {
        Some(words) => text::sub(Role::CHOICE_DESC, words).into(),
        None => Space::new().into(),
    };
    let content = raised(
        dir::row([
            tick,
            icon::icon(glyph(row.kind), 18.0).color(c().text_sub).into(),
            words.into(),
            count,
        ])
        .spacing(14)
        .align_y(Center),
    );
    // (a locked row, a folder the library has, takes no press: it is managed in Settings)
    match row.locked || unreadable {
        true => content,
        false => focus::press(
            button(content)
                .padding(0)
                .style(|_, _| button::Style::default()),
            14.0,
            Some(g(Msg::Toggle(row.path.clone()))),
        )
        .into(),
    }
}

/// A row-shaped placeholder while the detection runs (D3: three skeleton rows).
fn skeleton<'a>() -> Element<'a, Message> {
    container(Space::new().width(Fill).height(52))
        .style(|_| container::Style {
            background: Some(lucidra_kit::themes::raised().into()),
            border: Border::default().rounded(14),
            ..container::Style::default()
        })
        .into()
}

fn add_folder<'a>(s: &'static Strings) -> Element<'a, Message> {
    kit_button::labelled(
        Icon::Folder.glyph(),
        s.ob_f_add,
        kit_button::labelled_width(s.ob_f_add),
        Kind::Elevated,
        false,
        Some(g(Msg::AddFolder)),
    )
}

pub(super) fn view<'a>(
    _state: &'a State,
    guide: &'a Guide,
    s: &'static Strings,
) -> Element<'a, Message> {
    let reopened_only_locked = guide.rows.iter().all(|r| r.locked) && !guide.rows.is_empty();
    if !guide.detecting && guide.rows.is_empty() {
        return column![
            heading(s.ob_f_title, s.ob_f_none_body),
            container(text::text(Role::CHOICE_TITLE, s.ob_f_none))
                .center_x(Fill)
                .padding([18.0, 0.0]),
            container(add_folder(s)).center_x(Fill),
            note(Icon::Info, s.ob_f_none_hint),
        ]
        .spacing(14)
        .into();
    }
    let list: Vec<Element<'a, Message>> = match guide.detecting {
        true => (0..3).map(|_| skeleton()).collect(),
        false => guide.rows.iter().map(|r| row(r, s)).collect(),
    };
    let hint = match reopened_only_locked || guide.rows.iter().any(|r| r.locked) {
        true => s.ob_f_locked,
        false => s.ob_f_hint,
    };
    column![
        heading(s.ob_f_title, s.ob_f_body),
        column(list).spacing(8),
        dir::row([
            add_folder(s),
            Space::new().width(Fill).into(),
            note(Icon::Info, hint),
        ])
        .align_y(Center),
    ]
    .spacing(14)
    .into()
}
