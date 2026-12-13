// SPDX-License-Identifier: GPL-3.0-or-later
//! The library's source of film frames (AC-VT-3): the headless libmpv grab of `lucidra-player`,
//! on a thumbnail pool thread, stopped when the tile's ticket is cancelled. `lucidra-library`
//! cannot depend on the player (PLAN.md §3), so the app joins them here.
use lucidra_library::frames::SourceFn;
use lucidra_media::image::Ticket;
use lucidra_player::mpv::grab;

/// A `lucidra_library::frames::Source` for the job of `ticket`. A film that gives no frame
/// (no libmpv, a bad file, a timeout) simply gives none: its tile keeps the placeholder.
pub fn source(ticket: &Ticket) -> Box<SourceFn> {
    let ticket = ticket.clone();
    Box::new(move |film, scratch, accept| {
        let _ = grab::frames(film, scratch, &|| ticket.cancelled(), accept);
    })
}

/// Follows Settings › Player › Hardware decoding (for the handles made from now on).
pub fn set_hwdec(on: bool) {
    grab::set_hwdec(on);
}
