// SPDX-License-Identifier: GPL-3.0-or-later
//! The open right-click menu over the window (`crate::context`; kit `context_menu`): its card by
//! the pointer, flipped at the edges, its submenu beside its row. Over media (the Viewer, the
//! Player) it is drawn inside the media view (on the chrome's glass, which needs the picture
//! under it); elsewhere at the window's top (the flat card).
use iced::{Element, Point, Rectangle, Size, Vector};
use lucidra_core::sorting::SortPage;
use lucidra_kit::context_menu::{self as kit, Face};
use lucidra_kit::fade::Shift;
use lucidra_kit::option_list;
use lucidra_kit::scale::len;
use lucidra_kit::tokens::widget_e;

use crate::activity::notices::What;
use crate::activity::upd::Act;
use crate::app::{Message, State};
use crate::context::{Menu, Msg, card_size, sub_rows, vocab};
use crate::i18n::Strings;

fn cm(m: Msg) -> Message {
    Message::Ctx(m)
}

/// The open menu's layer when it is drawn on `face` (`None`: no menu, or it belongs to the
/// other face's layer).
pub fn layer<'a>(
    state: &'a State,
    face: Face,
    s: &'static Strings,
) -> Option<Element<'a, Message>> {
    // the open menu, or the one fading out after a dismissal (drawn only)
    let (menu, live) = match (&state.ctx, &state.fades.leaving) {
        (Some(m), _) => (m, true),
        (None, Some(m)) => (m, false),
        (None, None) => return None,
    };
    if menu.place.face() != face || menu.rows.is_empty() {
        return None;
    }
    // (140 ms in, growing 0.98 -> 1 from where it opened; 100 ms out, opacity only)
    let (alpha, shift) = state.fades.menu_look(menu.at);
    let build = move || -> Element<'a, Message> {
        crate::fades::layer(alpha, shift, || {
            let cards = cards(menu, state, face, s);
            match live {
                true => kit::layer(cards, cm(Msg::Close), |k| cm(Msg::Key(k))),
                false => kit::ghost(cards),
            }
        })
        .unwrap_or_else(|| iced::widget::Space::new().into())
    };
    Some(match face {
        // (the Player's chrome is always dark, design §9.4)
        Face::Glass if matches!(menu.place, crate::context::Place::VideoStage) => {
            lucidra_kit::media::chrome_dark(build)
        }
        _ => build(),
    })
}

/// The menu's rows' (label, hint, submenu).
fn labels<'a>(menu: &'a Menu, s: &'static Strings) -> Vec<(&'a str, Option<&'a str>, bool)> {
    menu.rows
        .iter()
        .map(|r| {
            let v = vocab(r.action, s);
            (menu.label(r.action, s), menu.hint(r.action, s), v.submenu)
        })
        .collect()
}

/// The menu's top-left corner and size (window coordinates), as [`layer`] draws it.
pub fn placed(menu: &Menu, state: &State, s: &'static Strings) -> Rectangle {
    let rtl = state.rtl();
    let breaks = menu.breaks().iter().filter(|b| **b).count();
    let min = if rtl { kit::MIN_W_AR } else { kit::MIN_W };
    let size = match menu.place {
        crate::context::Place::Sort(_) => Size::new(
            len(super::sort::menu_width(menu, s)),
            kit::height(menu.rows.len(), breaks),
        ),
        _ => card_size(&labels(menu, s), breaks, min),
    };
    // (a line under a row's words: how a server is)
    let notes = menu.rows.iter().filter_map(|r| menu.note(r.action));
    let (n, wide) = notes.fold((0, 0.0f32), |(n, w), (_, words)| {
        (n + 1, w.max(kit::note_width(words)))
    });
    let size = Size::new(
        size.width.max(wide),
        size.height + n as f32 * kit::note_height(),
    );
    let room = state.window_size;
    let size = Size::new(size.width, size.height.min(room.height - 2.0 * kit::MARGIN));
    // (a button's menu ends where the button ends, at the page's end)
    let at_end = matches!(
        menu.place,
        crate::context::Place::OpenButton | crate::context::Place::Sort(SortPage::Folders)
    );
    let from = match (at_end, rtl) {
        (false, _) => menu.at,
        (true, false) => Point::new(menu.at.x - size.width, menu.at.y),
        (true, true) => Point::new(menu.at.x + size.width, menu.at.y),
    };
    let mut at = kit::place(from, size, room, rtl);
    if matches!(menu.place, crate::context::Place::Sort(_)) {
        // (under its button: near the window's edge it slides along, it does not turn over)
        let start = if rtl { from.x - size.width } else { from.x };
        let most = room.width - size.width - kit::MARGIN;
        at.x = start.min(most).max(kit::MARGIN);
    }
    Rectangle::new(at, size)
}

fn cards<'a>(
    menu: &'a Menu,
    state: &'a State,
    face: Face,
    s: &'static Strings,
) -> Vec<(Element<'a, Message>, Point)> {
    let rtl = state.rtl();
    let room = state.window_size;
    let max_h = room.height - 2.0 * kit::MARGIN;
    let at = placed(menu, state, s);
    let breaks = menu.breaks();
    if matches!(menu.place, crate::context::Place::Sort(_)) {
        return vec![(super::sort::card(menu, at.height, s), at.position())];
    }
    // (the submenu fades by its own opacity, 120 ms in and 80 ms out, on top of the menu's)
    let look = state.fades.sub_look(menu.sub);
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    // the parent row's top (window y), for the submenu
    let mut y = at.y + len(widget_e::MENU_PAD);
    let mut sub_y = None;
    for (i, (r, brk)) in menu.rows.iter().zip(&breaks).enumerate() {
        if *brk {
            items.push(kit::separator());
            y += len(widget_e::MENU_SEP_H);
        }
        let v = vocab(r.action, s);
        let open_sub = look.is_some_and(|(sub, _)| sub.parent == i);
        if open_sub {
            sub_y = Some(y);
        }
        items.push(kit::row(kit::Row {
            icon: v.icon,
            label: menu.label(r.action, s),
            hint: if v.submenu {
                None
            } else {
                menu.hint(r.action, s)
            },
            note: menu.note(r.action),
            submenu: v.submenu,
            checked: r.checked,
            focused: menu.focus == Some(i) || open_sub,
            on_press: r.enabled.then(|| cm(Msg::Pick(i))),
            on_enter: Some(cm(Msg::Hover(i))),
        }));
        y += kit::row_height();
    }
    let notes = menu.rows.iter().filter(|r| menu.note(r.action).is_some());
    let height = kit::height(menu.rows.len(), breaks.iter().filter(|b| **b).count())
        + notes.count() as f32 * kit::note_height();
    let mut cards = vec![(
        kit::card(face, at.width, (height, max_h), items),
        at.position(),
    )];
    if let (Some((sub, alpha)), Some(row_y)) = (look, sub_y) {
        let rows = sub_rows(sub.sub, state, s);
        let width = kit::width(
            rows.iter().map(|(l, _, _)| (*l, None, false)),
            kit::SUB_MIN_W,
        );
        let size = Size::new(width, kit::height(rows.len(), 0).min(max_h));
        let p = kit::place_sub(at, row_y, size, room, rtl);
        // (built inside the fade scope: its text colours are chosen then; a card at full opacity
        // is the card itself, no wrapper at rest)
        // (it comes in from its parent: a few px toward it, whichever side it opened on)
        let from_parent = state.fades.sub_slide() * if p.x >= at.x { -1.0 } else { 1.0 };
        let card = crate::fades::layer(alpha, Shift::by(Vector::new(from_parent, 0.0)), || {
            let items = rows
                .into_iter()
                .enumerate()
                .map(|(k, (label, current, choice))| {
                    option_list::floating_item(
                        label,
                        false,
                        None,
                        sub.focus == Some(k),
                        current,
                        cm(Msg::Choose(choice)),
                    )
                })
                .collect();
            kit::card(face, width, (size.height, max_h), items)
        })
        .unwrap_or_else(|| iced::widget::Space::new().into());
        // (a submenu only fading out, its menu still open: it takes no click)
        let card = match menu.sub.is_none() {
            true => lucidra_kit::context_menu::inert(card),
            false => card,
        };
        cards.push((card, p));
    }
    cards
}

/// The bottom padding of a note at the window's bottom centre: clear of the Viewer's toolbar tray
/// (AC-UXF-7 review: it sat on the capsules), 24 px elsewhere.
fn note_bottom(state: &State) -> f32 {
    match state.viewer.shown {
        true => 96.0,
        false => 24.0,
    }
}

/// `note` at the window's bottom centre, over everything (the one place the notes sit: Copied, a
/// failed launch, the updater's toast).
pub(crate) fn note_at_bottom<'a>(
    state: &State,
    note: Element<'a, Message>,
) -> Element<'a, Message> {
    iced::widget::container(note)
        .width(iced::Fill)
        .height(iced::Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Bottom)
        .padding(
            iced::Padding::ZERO
                .bottom(note_bottom(state))
                .top(24)
                .left(24)
                .right(24),
        )
        .into()
}

fn act(a: Act) -> Message {
    Message::Activity(crate::activity::Msg::Update(a))
}

/// The "Copied" note at the window's bottom centre, for a moment (AC-UXF-7); it rises in and
/// fades out as a copy (AC-ML-5).
pub fn copied<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    use lucidra_kit::toast::{self, Tone};
    Some(crate::notes::drawn(
        &state.notes.copied,
        state.toast_wanted().then_some(()),
        state.now,
        |_| {
            // (the notice's own words; while it fades out it is gone: the plain "Copied")
            let notice = state.activity.notices.toast_notice();
            let words = match notice {
                Some(n) => crate::view::activity::words::title(n, s),
                None => s.m_copied.to_string(),
            };
            let radius = lucidra_kit::tokens::radius::FULL;
            // (R2: "Nyra 0.2.0 is ready · Restart now · Later", AC-ACT-4c)
            let toast = match notice.map(|n| &n.what) {
                Some(What::UpdateReady { .. }) => toast::with_actions(
                    words,
                    Tone::Neutral,
                    radius,
                    vec![
                        (s.act_restart_now, act(Act::Restart)),
                        (s.act_later, act(Act::Later)),
                    ],
                ),
                _ => toast::toast(words, Tone::Ok, radius),
            };
            note_at_bottom(state, toast)
        },
    ))
}

/// A menu's launch that failed (Open with, Show in folder), in words with Dismiss, at the
/// window's bottom centre.
pub fn failure<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    use lucidra_kit::toast::{self, Tone};
    let failed = state.ctx_failed?;
    let line = toast::with_action(
        failed.words(s),
        Tone::Error,
        lucidra_kit::tokens::radius::FULL,
        s.m_dismiss,
        cm(Msg::DismissFailure),
    );
    Some(note_at_bottom(state, line))
}
