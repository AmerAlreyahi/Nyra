// SPDX-License-Identifier: GPL-3.0-or-later
//! Player review 2: letter shortcuts on every keyboard layout.
use iced::event::Status;
use iced::keyboard::key::{Code, Physical};
use iced::keyboard::{self, Key, Modifiers};
use iced::window;

use crate::video::Key as V;
use crate::viewer::Key as P;

/// A press: what the layout makes of the key (`typed`), and which key it is (`code`).
pub(crate) fn press(typed: &str, code: Code, modifiers: Modifiers) -> iced::Event {
    let key = Key::Character(typed.into());
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers,
        text: Some(typed.into()),
        repeat: false,
    })
}

fn video(e: iced::Event) -> Option<V> {
    match crate::video::on_event(e, Status::Ignored, window::Id::unique()) {
        Some(crate::video::Msg::Key(k)) => Some(k),
        _ => None,
    }
}

fn viewer(e: iced::Event) -> Option<P> {
    match crate::viewer::on_event(e, Status::Ignored, window::Id::unique()) {
        Some(crate::viewer::Msg::Key(k)) => Some(k),
        _ => None,
    }
}

#[test]
fn review_the_players_letters_work_on_an_arabic_layout() {
    let none = Modifiers::empty();
    for (typed, code, want) in [
        ("ب", Code::KeyF, V::Fullscreen),
        ("ة", Code::KeyM, V::Mute),
        ("ن", Code::KeyK, V::PlayPause),
        ("ت", Code::KeyJ, V::Jump { forward: false }),
        ("م", Code::KeyL, V::Jump { forward: true }),
        ("ؤ", Code::KeyC, V::SubtitleMenu),
        ("ر", Code::KeyV, V::NextSubtitle),
        ("ش", Code::KeyA, V::AudioMenu),
        ("ى", Code::KeyN, V::Step { forward: true }),
        ("لا", Code::KeyB, V::AbLoop),
    ] {
        assert_eq!(video(press(typed, code, none)), Some(want), "{typed}");
    }
    // AZERTY and Dvorak: the printed letter, not the place
    assert_eq!(video(press("a", Code::KeyQ, none)), Some(V::AudioMenu));
    assert_eq!(video(press("m", Code::Semicolon, none)), Some(V::Mute));
    assert_eq!(video(press("k", Code::KeyV, none)), Some(V::PlayPause));
    assert_eq!(video(press("t", Code::KeyK, none)), None);
}

#[test]
fn review_the_viewers_letters_work_on_an_arabic_layout() {
    let none = Modifiers::empty();
    for (typed, code, mods, want) in [
        ("ق", Code::KeyR, none, P::RotateCw),
        ("ق", Code::KeyR, Modifiers::SHIFT, P::RotateCcw),
        ("ه", Code::KeyI, none, P::Info),
        ("ب", Code::KeyF, none, P::Fullscreen),
        ("ئ", Code::KeyZ, Modifiers::COMMAND, P::Undo),
        ("ي", Code::KeyD, Modifiers::COMMAND, P::Favourite),
    ] {
        assert_eq!(viewer(press(typed, code, mods)), Some(want), "{typed}");
    }
}

/// A key a text field took is the field's alone, and it gets what was typed.
#[test]
fn review_a_letter_a_field_took_is_no_shortcut() {
    let e = press("ب", Code::KeyF, Modifiers::empty());
    let id = window::Id::unique;
    assert!(crate::video::on_event(e.clone(), Status::Captured, id()).is_none());
    assert!(crate::viewer::on_event(e, Status::Captured, id()).is_none());
}

/// The guard: a shortcut's letter is read in one place (`keys.rs`), which knows the layouts.
#[test]
fn review_no_letter_is_matched_outside_the_helper() {
    fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                // (the kit's test driver makes key events)
                if name != "testing" {
                    walk(&path, found);
                }
                continue;
            }
            if name == "keys.rs" && dir.ends_with("lucidra-app/src")
                || name.ends_with("tests.rs")
                || !name.ends_with(".rs")
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for (n, line) in text.lines().enumerate() {
                if line.contains("Key::Character") || line.contains("K::Character") {
                    found.push(format!("{}:{}: {}", path.display(), n + 1, line.trim()));
                }
            }
        }
    }
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let mut found = Vec::new();
    walk(&crates.join("lucidra-app/src"), &mut found);
    walk(&crates.join("lucidra-kit/src"), &mut found);
    assert!(
        found.is_empty(),
        "read a shortcut's letter with `crate::keys::latin`: {found:#?}"
    );
}
