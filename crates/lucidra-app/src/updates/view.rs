// SPDX-License-Identifier: GPL-3.0-or-later
//! The updater's toast, at the window's bottom centre like the other notes (kit `toast`): one
//! line and Dismiss. It waits while a film covers the window or a slideshow runs, and shows when
//! they end (the view is a pure function of the state).
use iced::Element;
use lucidra_kit::toast::{self, Tone};

use super::Notice;
use crate::app::{Message, State};
use crate::i18n::{self, Strings};

/// Whether something is on screen that a notice must not interrupt.
fn quiet(state: &State) -> bool {
    state.video.covers() || state.viewer.slideshow.active
}

pub fn notice<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    let n = state.updates.notice.as_ref().filter(|_| !quiet(state))?;
    let line = match n {
        Notice::Ready(v) => i18n::fmt(s.upd_ready, &[v]),
        Notice::Updated(v) => i18n::fmt(s.upd_done, &[v]),
    };
    let toast = toast::with_action(
        line,
        Tone::Neutral,
        lucidra_kit::tokens::radius::FULL,
        s.m_dismiss,
        Message::Updates(super::Msg::Dismiss),
    );
    Some(crate::view::context::note_at_bottom(state, toast))
}
