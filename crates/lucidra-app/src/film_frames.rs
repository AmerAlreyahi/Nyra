// SPDX-License-Identifier: GPL-3.0-or-later
//! The library's source of film frames (AC-VT-3): the headless libmpv grab of `lucidra-player`,
//! done by a helper process (`lucidra --grab-helper`, ADR 0018) so libmpv stays out of the app,
//! asked from a thumbnail pool thread, stopped when the tile's ticket is cancelled. `lucidra-library`
//! cannot depend on the player (PLAN.md §3), so the app joins them here.
use lucidra_library::frames::SourceFn;
use lucidra_media::image::Ticket;
use lucidra_player::mpv::grab;

/// A `lucidra_library::frames::Source` for the job of `ticket`. A film that gives no frame
/// (no libmpv, a bad file, a timeout) simply gives none: its tile keeps the placeholder.
pub fn source(ticket: &Ticket) -> Box<SourceFn> {
    let ticket = ticket.clone();
    Box::new(move |film, scratch, accept| {
        grab::child::frames(film, scratch, &|| ticket.cancelled(), accept) == Err(grab::Fail::Stuck)
    })
}
