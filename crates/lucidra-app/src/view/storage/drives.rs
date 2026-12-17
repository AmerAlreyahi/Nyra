// SPDX-License-Identifier: GPL-3.0-or-later
//! "Where your library lives": one row per drive (AC-ACT-6e/f): a bare folder glyph, the label
//! in bold and the folders' names, their bytes, and under it the free space; a disconnected
//! drive is dimmed, says so in amber and has no free-space line.
use iced::widget::{Space, column};
use iced::{Center, Element, Fill};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, fixed};
use lucidra_kit::{dir, text};
use lucidra_platform::disk::Label;

use crate::app::Message;
use crate::i18n::Strings;
use crate::storage::Drive;
use crate::view::activity::words::{fmt_raw, ltr};
use crate::view::library::bytes;

/// The label in the card: "C:", a share, a mount's name, "System drive".
fn label(l: &Label, s: &Strings) -> String {
    match l {
        Label::Letter(x) | Label::Share(x) | Label::Mount(x) => x.clone(),
        Label::System => s.sto_system.to_string(),
    }
}

pub fn row<'a>(d: &Drive, s: &'static Strings) -> Element<'a, Message> {
    let off = d.offline.is_some();
    let ink = |strong: bool| match (off, strong) {
        (true, _) => c().text_muted,
        (false, true) => c().text,
        (false, false) => c().text_sub,
    };
    let names = d.names.join(", ");
    let line = dir::row([
        text::own(Role::ROW_TITLE, ltr(label(&d.label, s)))
            .color(ink(true))
            .into(),
        text::own(Role::ROW_DESC, format!(" {names} · {}", bytes(d.bytes, s)))
            .color(ink(false))
            .into(),
    ]);
    let mut lines = column![line].spacing(2).width(Fill).align_x(dir::start());
    match (&d.offline, d.space) {
        (Some(_), _) => {}
        (None, Some(sp)) => {
            lines = lines.push(
                text::own(
                    Role::META,
                    fmt_raw(s.sto_free, &[&bytes(sp.free, s), &bytes(sp.total, s)]),
                )
                .color(c().text_muted),
            );
        }
        // (not read yet: a dash, never a spinner)
        (None, None) => lines = lines.push(text::own(Role::META, "—").color(c().text_muted)),
    }
    let mut parts: Vec<Element<'a, Message>> = vec![
        icon::icon(Icon::Folder, 16.0).color(ink(false)).into(),
        lines.into(),
    ];
    if off {
        parts.push(
            text::text(Role::META_STRONG, s.sto_off)
                .color(fixed::WARN)
                .into(),
        );
    }
    dir::row(parts).spacing(10).align_y(Center).into()
}

/// The amber note under the list for a disconnected drive.
pub fn note<'a>(d: &Drive, s: &'static Strings) -> Option<Element<'a, Message>> {
    let photos = d.offline?;
    let name = label(&d.label, s);
    let name = name.trim_end_matches(':').to_string();
    Some(
        dir::row([
            Space::new().width(26).into(),
            text::own(Role::META, fmt_note(s, &name, photos))
                .color(fixed::WARN)
                .width(Fill)
                .into(),
        ])
        .into(),
    )
}

fn fmt_note(s: &Strings, name: &str, photos: u64) -> String {
    crate::view::activity::words::fmt(
        s.sto_off_note,
        &[&name, &crate::view::library::group(photos)],
    )
}
