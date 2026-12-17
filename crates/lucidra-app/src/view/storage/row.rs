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
pub fn figure(total: u64, s: &'static Strings) -> String {
    fmt_raw(s.sto_row, &[&bytes(total, s)])
}

/// The row; none while there is nothing to weigh (no catalog yet, or an empty library: a new
/// user's window stays clean).
pub fn meter<'a>(state: &'a State, s: &'static Strings) -> Option<Meter<'a, Message>> {
    let cat = state
        .library
        .catalog
        .as_ref()
        .filter(|c| !c.items.is_empty())?;
    let total = cat.sizes.total();
    let figure = figure(total, s);
    Some(Meter {
        icon: Icon::Layers,
        label: s.storage,
        share: state.storage.share(total),
        open: state.card == Some(Card::Storage),
        on_press: Message::Activity(Msg::Toggle(Card::Storage)),
        id: Card::Storage.opener(),
        tip: format!("{} · {figure}", s.storage),
        figure,
    })
}
