// SPDX-License-Identifier: GPL-3.0-or-later
//! Playing a DVD or a Blu-ray (docs/specs/discs.md): which address mpv is given for it, and the disc's own menu.
//! Nothing here is newer than mpv 0.34, but the menu: an mpv that has none says so, and the app shows no button.

use super::*;
use crate::disc::{Disc, Key, Kind, Pick};
use crate::video::{LOCKED, NO_DISCS};

/// Observation ids.
pub(super) const MENU: u64 = 12;
pub(super) const EDITION: u64 = 13;

/// A disc is about to open (event thread, mpv waits): its own part `pick`. What it is goes to the app first.
pub(super) fn on_load(
    core: &Core,
    api: &ffi::VideoApi,
    disc: Disc,
    pick: Pick,
    on_event: &dyn Fn(VideoEvent),
) -> Result<(), &'static str> {
    let has = |list: &CStr, what: &str| {
        core.get_string(list)
            .is_some_and(|l| l.to_string_lossy().contains(what))
    };
    let (kind, device) = match disc.kind {
        Kind::Dvd => ("dvd", c"file-local-options/dvd-device"),
        Kind::BluRay => ("bd", c"file-local-options/bluray-device"),
    };
    let known = core
        .get_string(c"protocol-list")
        .is_none_or(|l| l.to_string_lossy().split(',').any(|p| p == kind));
    let (root, address) = (path_c(&disc.root), cstring(&disc.address(pick)));
    let disc_is_shut = disc.kind == Kind::Dvd && disc.locked && !unlocks();
    on_event(VideoEvent::Disc {
        menu: known && has(c"command-list", "discnav"),
        disc,
        pick,
    });
    if !known {
        return Err(NO_DISCS);
    }
    if disc_is_shut {
        return Err(LOCKED);
    }
    quick::set(core, api, device, &root);
    quick::set(core, api, c"stream-open-filename", &address);
    Ok(())
}

/// Whether the player library here can read a DVD whose films are scrambled. On Linux that is a library of its own,
/// which many systems leave out: the film would be a picture of noise. Elsewhere mpv comes with what it has.
fn unlocks() -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    // SAFETY: the very library libdvdread loads itself, by the same name; loading it runs nothing of ours.
    unsafe { libloading::Library::new("libdvdcss.so.2") }.is_ok()
}

impl Core {
    /// What was pressed or pointed at in the disc's own menu.
    pub(super) fn disc_key(&self, key: Key) {
        let at = |v: f32| cstring(&format!("{:.4}", v.clamp(0.0, 1.0)));
        let what = match key {
            Key::Menu => c"menu",
            Key::Up => c"up",
            Key::Down => c"down",
            Key::Left => c"left",
            Key::Right => c"right",
            Key::Select => c"select",
            Key::Back => c"prev",
            Key::Point(x, y) => {
                return self.command(&[c"discnav", c"mouse-move", &at(x), &at(y)]);
            }
            Key::Press(x, y) => {
                return self.command(&[c"discnav", c"mouse-click", &at(x), &at(y)]);
            }
        };
        self.command(&[c"discnav", what]);
    }
}
