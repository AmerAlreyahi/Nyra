// SPDX-License-Identifier: GPL-3.0-or-later
//! The friendly lines of Del, F2 and Undo, in the language of the moment (EN + AR tables in
//! `i18n`): a refused name says what is wrong with it, a failure says what to do.
use lucidra_platform::fileop::Failure;
use lucidra_platform::names::Refusal;

use super::{Line, Op};
use crate::i18n::{self, Strings};

/// Why a rename or an operation changed nothing, as a sentence.
pub fn failure(f: &Failure, s: &Strings) -> String {
    match f {
        Failure::Name(r) => refusal(*r, s),
        Failure::Missing => s.f_missing.into(),
        Failure::Exists => s.f_exists.into(),
        Failure::Denied => s.f_denied.into(),
        Failure::InUse => s.f_in_use.into(),
        Failure::NoTrash => s.f_no_trash.into(),
        Failure::NoRestore => s.f_no_restore.into(),
        Failure::Unsupported => s.f_wp_unsupported.into(),
        Failure::UnsafePath => s.f_wp_path.into(),
        Failure::Failed(_) => s.f_failed.into(),
    }
}

fn refusal(r: Refusal, s: &Strings) -> String {
    match r {
        Refusal::Empty => s.n_empty.into(),
        Refusal::Dots => s.n_dots.into(),
        Refusal::TooLong => s.n_long.into(),
        Refusal::Reserved => s.n_reserved.into(),
        Refusal::Trailing => s.n_trailing.into(),
        // (a control or bidi character is invisible: it is named, not printed)
        Refusal::Forbidden(c) if c.is_control() || ('\u{200E}'..='\u{2069}').contains(&c) => {
            s.n_hidden.into()
        }
        Refusal::Forbidden(c) => i18n::fmt(s.n_forbidden, &[&c]),
    }
}

/// The words of the note over the toolbar (without its Undo).
pub fn line(line: &Line, s: &Strings) -> String {
    match line {
        Line::Undo { renamed: true, .. } => s.v_renamed.into(),
        Line::Undo { count: 1, .. } | Line::Undo { count: 0, .. } => s.v_trashed.into(),
        Line::Undo { count, .. } => i18n::fmt(s.v_trashed_n, &[count]),
        Line::Wallpaper { .. } => s.v_wallpaper.into(),
        // (a desktop Lucidra does not know says so alone: nothing went wrong)
        Line::Failed(Op::Wallpaper, Failure::Unsupported) => s.f_wp_unsupported.into(),
        Line::Failed(Op::Wallpaper, Failure::UnsafePath) => s.f_wp_path.into(),
        // (this kind of photo: nothing went wrong, the line says where it is turned)
        Line::Failed(Op::Turn, Failure::Unsupported) => s.f_turn_kind.into(),
        Line::Failed(op, why) => {
            let head = match op {
                Op::Trash => s.f_trash_failed,
                Op::Restore => s.f_undo_failed,
                Op::Wallpaper => s.f_wallpaper_failed,
                Op::Turn => s.f_turn_failed,
            };
            format!("{head} {}", failure(why, s))
        }
    }
}
