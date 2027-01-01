// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/settings-v02.md AC-SET2-3: Open files in, and Ask before moving to Trash.
use super::*;
use lucidra_core::settings_v02::OpenIn;
use lucidra_library::{Catalog, Dir, Item, Kind, db::Root};
use lucidra_platform::instance::Item as Launch;
use std::path::PathBuf;

/// A library holding `/pics/gamma/a.jpg` (folder 3 of 4).
fn library() -> Catalog {
    let dir = |parent: Option<u32>, name: &str, children: Vec<u32>, items: Vec<u32>| Dir {
        root: 0,
        parent,
        name: std::ffi::OsString::from(name),
        children,
        total: items.len() as u32,
        items,
        bytes: 0,
    };
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: PathBuf::from("/pics"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![
            dir(None, "", vec![1, 2], vec![]),
            dir(Some(0), "alpha", vec![], vec![]),
            dir(Some(0), "gamma", vec![], vec![0]),
        ],
        ..Catalog::default()
    };
    cat.items.push(Item {
        id: [1; 32],
        kind: Kind::Image,
        dir: 2,
        name: std::ffi::OsString::from("a.jpg").into_boxed_os_str(),
        size: 1,
        width: 100,
        height: 100,
        date: 20_400 * 86_400,
        modified: 20_400 * 86_400,
        duration_ms: 0,
        favorite: false,
        file: 0,
    });
    cat.timeline.push(0);
    cat
}

fn launch(path: &str) -> Vec<Launch> {
    vec![Launch {
        path: PathBuf::from(path),
        folder: false,
    }]
}

#[test]
fn ac_set2_3_open_in_viewer_is_as_today() {
    let mut s = State::new(Settings::default());
    s.library.show(library());
    let _ = s.forwarded(launch("/pics/gamma/a.jpg"));
    assert!(s.viewer.shown, "the default opens the Viewer");
    assert_eq!(s.route(), Route::Timeline);
}

#[test]
fn ac_set2_3_open_in_library_shows_the_folder_of_a_file_the_library_holds() {
    let mut settings = Settings::default();
    settings.general.open_in = OpenIn::Library;
    let mut s = State::new(settings);
    s.library.show(library());
    let _ = s.forwarded(launch("/pics/gamma/a.jpg"));
    assert!(!s.viewer.shown);
    assert_eq!(s.route(), Route::Folders);
    assert_eq!(
        s.library.folder,
        Some(2),
        "the file's folder is the one shown"
    );
}

#[test]
fn ac_set2_3_a_file_outside_the_library_opens_in_the_viewer() {
    let mut settings = Settings::default();
    settings.general.open_in = OpenIn::Library;
    let mut s = State::new(settings);
    s.library.show(library());
    let _ = s.forwarded(launch("/elsewhere/b.jpg"));
    assert!(s.viewer.shown);
    assert_ne!(s.route(), Route::Folders);
    // (so does one the catalog has not loaded for yet, a cold start)
    let mut cold = State::new(Settings {
        general: lucidra_core::settings::General {
            open_in: OpenIn::Library,
            ..Default::default()
        },
        ..Settings::default()
    });
    let _ = cold.forwarded(launch("/pics/gamma/a.jpg"));
    assert!(cold.viewer.shown);
}

/// AC-SET2-3: with Ask before moving to Trash on, Del opens the confirm card and moves nothing;
/// Cancel and Esc close it; "Don't ask again" turns the setting off and the next Del goes
/// straight through; off, Del goes straight through.
#[test]
fn ac_set2_3_ask_before_moving_to_trash() {
    use crate::prefs::Msg as P;
    let mut s = State::new(Settings::default());
    let _ = s
        .viewer
        .open(PathBuf::from("/pics/gamma/a.jpg"), Size::new(1280.0, 800.0));
    assert!(s.viewer.can_trash());
    assert!(s.settings.general.ask_trash);
    let _ = s.update(Message::Viewer(viewer::Msg::Key(viewer::Key::Trash)));
    assert!(s.prefs.trash.is_some(), "the card asks first");
    assert!(s.viewer.can_trash(), "nothing moved yet");
    let _ = s.update(Message::Escape);
    assert!(s.prefs.trash.is_none());
    let _ = s.update(Message::Viewer(viewer::Msg::Key(viewer::Key::Trash)));
    let _ = s.update(Message::Prefs(P::TrashCancel));
    assert!(s.prefs.trash.is_none() && s.settings.general.ask_trash);
    // Move to Trash with the tick: the setting turns off
    let _ = s.update(Message::Viewer(viewer::Msg::Key(viewer::Key::Trash)));
    let _ = s.update(Message::Prefs(P::TrashTick(true)));
    let _ = s.update(Message::Prefs(P::TrashConfirm));
    assert!(s.prefs.trash.is_none() && !s.settings.general.ask_trash);
    assert!(!s.viewer.can_trash(), "the move started");
}
