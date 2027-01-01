// SPDX-License-Identifier: GPL-3.0-or-later
//! The sort button of the Timeline, the Videos page and the folders, and its menu
//! (docs/specs/sorting.md): "Size · Largest first ▾". The menu is the app's own
//! (`context::Place::Sort`), on clearer glass than the others (owner 2027-01-01).
use iced::widget::{button, container};
use iced::{Center, Element, Fill};
use lucidra_core::sorting::{Sort, SortKey, SortPage};
use lucidra_kit::icon::{Icon, icon};
use lucidra_kit::tokens::{Role, radius};
use lucidra_kit::{dir, focus, glass, option_list, scale, text};

use super::origin::{CHIP_H, style};
use crate::app::{Message, State};
use crate::context::{Menu, Msg, Place};
use crate::i18n::Strings;

/// The button's id (its menu opens under it).
pub const CHIP: &str = "sort-chip";
/// The menu's width as drawn; longer words widen it.
const MENU_W: f32 = 228.0;

/// What a key is called.
pub fn key_words(key: SortKey, s: &'static Strings) -> &'static str {
    match key {
        SortKey::Taken => s.l_date_taken,
        SortKey::Modified => s.l_date_modified,
        SortKey::Name => s.so_name,
        SortKey::Length => s.so_length,
        SortKey::Size => s.so_size,
        SortKey::Dimensions => s.so_dims,
        SortKey::Quality => s.so_quality,
        SortKey::Type => s.so_type,
        SortKey::Folder => s.so_folder,
    }
}

/// Which way, in the key's own words.
pub fn way_words(key: SortKey, desc: bool, s: &'static Strings) -> &'static str {
    let (down, up) = match key {
        SortKey::Taken | SortKey::Modified => (s.so_newest, s.so_oldest),
        SortKey::Name | SortKey::Type | SortKey::Folder => (s.so_za, s.so_az),
        SortKey::Size | SortKey::Dimensions => (s.so_largest, s.so_smallest),
        SortKey::Quality => (s.so_best, s.so_lowest),
        SortKey::Length => (s.so_longest, s.so_shortest),
    };
    if desc { down } else { up }
}

/// The button without its words: both signs, the gaps around the words, and its ends.
const AROUND: f32 = 2.0 * 14.0 + 2.0 * 7.0 + 2.0 * 12.0;

/// How narrow the button gets: its signs alone.
pub fn least() -> f32 {
    scale::len(AROUND)
}

/// What the button says in `room`: the key and the way; the key alone; or nothing but its signs.
fn chip_words(now: Sort, s: &'static Strings, room: f32) -> Option<String> {
    let key = key_words(now.key, s);
    let both = format!("{key} · {}", way_words(now.key, now.desc, s));
    let (size, font) = (text::size(Role::CONTROL), text::font(Role::CONTROL));
    [both, key.to_string()]
        .into_iter()
        .find(|words| text::width(words, size, font) + least() <= room)
}

/// The button: what the page is sorted by, and which way, as far as `room` has place for it.
pub fn chip<'a>(
    state: &'a State,
    s: &'static Strings,
    page: SortPage,
    room: f32,
) -> Element<'a, Message> {
    let now = state.library.sort(page);
    let open = (state.ctx.as_ref()).is_some_and(|m| m.place == Place::Sort(page));
    let words = chip_words(now, s, room).map(|w| {
        text::own(Role::CONTROL, w)
            .wrapping(iced::widget::text::Wrapping::None)
            .into()
    });
    let arrow = if open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    let signs = [icon(Icon::ArrowUpDown, 14.0), icon(arrow, 14.0)];
    let [sign, arrow] = signs.map(Element::from);
    let label = dir::row([Some(sign), words, Some(arrow)].into_iter().flatten())
        .spacing(7)
        .align_y(Center);
    let b = button(container(label).center_y(Fill).padding([0.0, 12.0]))
        .height(CHIP_H)
        .padding(0)
        .style(move |_, status| style(open, open, status));
    let b = focus::press(b, scale::half(radius::FULL), Some(Message::SortMenu(page)));
    container(b).id(CHIP).into()
}

/// The open menu's width: as drawn, wider when a language's words need it.
pub fn menu_width(menu: &Menu, s: &'static Strings) -> f32 {
    let words = menu.rows.iter().map(|r| menu.label(r.action, s));
    option_list::floating_width(words, MENU_W)
}

/// The open menu: the keys, a hairline, the two ways, in `height`.
pub fn card<'a>(menu: &'a Menu, height: f32, s: &'static Strings) -> Element<'a, Message> {
    let width = menu_width(menu, s);
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    for (i, (r, brk)) in menu.rows.iter().zip(menu.breaks()).enumerate() {
        if brk {
            items.push(option_list::floating_separator());
        }
        items.push(option_list::floating_item(
            menu.label(r.action, s),
            false,
            None,
            menu.focus == Some(i),
            r.checked,
            Message::Ctx(Msg::Pick(i)),
        ));
    }
    let full = option_list::floating_menu_height(
        menu.rows.len(),
        menu.breaks().iter().filter(|b| **b).count(),
    );
    glass::frosted_clear(
        scale::half(radius::DROPDOWN),
        // (a window too low for it scrolls it)
        match full > height {
            true => option_list::floating_menu_scrolling(width, height, items),
            false => option_list::floating_menu_width(width, items),
        },
    )
}
