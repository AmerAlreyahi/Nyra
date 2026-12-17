// SPDX-License-Identifier: GPL-3.0-or-later
//! The sidebar footer's Storage row: "Storage · 412 GB library" over a 3 px bar; in the rail a
//! bare layers glyph with the same words as its tooltip.
use lucidra_kit::icon::Icon;
use lucidra_kit::sidebar::Meter;

use crate::activity::{Card, Msg};
use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::view::activity::words::fmt_raw;
use crate::view::library::bytes;

/// The library's weight as the row says it ("412 GB library").
pub fn figure(state: &State, s: &'static Strings) -> String {
    let total = state
        .library
        .catalog
        .as_ref()
        .map_or(0, |c| c.sizes.total());
    fmt_raw(s.sto_row, &[&bytes(total, s)])
}

pub fn meter<'a>(state: &'a State, s: &'static Strings) -> Meter<'a, Message> {
    let total = state
        .library
        .catalog
        .as_ref()
        .map_or(0, |c| c.sizes.total());
    let figure = figure(state, s);
    Meter {
        icon: Icon::Layers,
        label: s.storage,
        share: state.storage.share(total),
        open: state.card == Some(Card::Storage),
        on_press: Message::Activity(Msg::Toggle(Card::Storage)),
        id: Card::Storage.opener(),
        tip: format!("{} · {figure}", s.storage),
        figure,
    }
}
