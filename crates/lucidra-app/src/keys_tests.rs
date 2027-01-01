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
        ("ؤ", Code::KeyC, V::Captions),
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
    assert_eq!(video(press("t", Code::KeyK, none)), Some(V::OnTop));
    assert_eq!(video(press("e", Code::KeyK, none)), None);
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

/// A press as iced sends it: `key` without its modifiers, `typed` with them (Shift+`,` is `,` and
/// `<`). The app's keys were once tested with the shifted character alone, and `?` opened nothing.
fn real(key: Key, typed: Key, code: Code, modifiers: Modifiers) -> iced::Event {
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        modified_key: typed,
        physical_key: Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

/// Owner 2026-12-23: "i want to insure we are super well familiar". The Player's keys against the
/// ones people know: YouTube's own help page (support.google.com/youtube/answer/7631406) and VLC's
/// source (`src/libvlc-module.c`), read that day.
#[test]
fn owner_2026_12_23_the_players_keys_are_the_familiar_ones() {
    use iced::keyboard::key::Named;
    let ch = |c: &str| Key::Character(c.into());
    let (none, shift) = (Modifiers::empty(), Modifiers::SHIFT);
    let step = |forward| V::Step { forward };
    for (key, typed, code, mods, want, whose) in [
        (ch("k"), ch("k"), Code::KeyK, none, V::PlayPause, "YouTube"),
        (ch("m"), ch("m"), Code::KeyM, none, V::Mute, "YouTube, VLC"),
        (
            ch("f"),
            ch("f"),
            Code::KeyF,
            none,
            V::Fullscreen,
            "YouTube, VLC",
        ),
        (ch("c"), ch("c"), Code::KeyC, none, V::Captions, "YouTube"),
        (ch("i"), ch("i"), Code::KeyI, none, V::Mini, "YouTube"),
        (ch("v"), ch("v"), Code::KeyV, none, V::NextSubtitle, "VLC"),
        (ch("n"), ch("N"), Code::KeyN, shift, step(true), "YouTube"),
        (ch("p"), ch("P"), Code::KeyP, shift, step(false), "YouTube"),
        (ch("n"), ch("n"), Code::KeyN, none, step(true), "VLC"),
        (ch("p"), ch("p"), Code::KeyP, none, step(false), "VLC"),
        (ch(","), ch("<"), Code::Comma, shift, V::Slower, "YouTube"),
        (ch("."), ch(">"), Code::Period, shift, V::Faster, "YouTube"),
        (ch("["), ch("["), Code::BracketLeft, none, V::Slower, "VLC"),
        (ch("]"), ch("]"), Code::BracketRight, none, V::Faster, "VLC"),
        (
            ch(","),
            ch(","),
            Code::Comma,
            none,
            V::Frame { forward: false },
            "YouTube",
        ),
        (ch("5"), ch("5"), Code::Digit5, none, V::Tenth(5), "YouTube"),
        (ch("0"), ch("0"), Code::Digit0, none, V::Tenth(0), "YouTube"),
        (
            Key::Named(Named::ArrowRight),
            Key::Named(Named::ArrowRight),
            Code::ArrowRight,
            Modifiers::COMMAND,
            V::Chapter { forward: true },
            "YouTube",
        ),
        (
            Key::Named(Named::Enter),
            Key::Named(Named::Enter),
            Code::Enter,
            Modifiers::ALT,
            V::Fullscreen,
            "Windows Media Player",
        ),
    ] {
        let name = format!("{key:?} {mods:?} ({whose})");
        assert_eq!(video(real(key, typed, code, mods)), Some(want), "{name}");
    }
}

/// The Viewer's keys against the Windows Photos app's (its published list).
#[test]
fn owner_2026_12_23_the_viewers_keys_are_the_familiar_ones() {
    use iced::keyboard::key::Named;
    let ch = |c: &str| Key::Character(c.into());
    let named = Key::Named;
    let ctrl = Modifiers::COMMAND;
    for (key, code, mods, want) in [
        (ch("r"), Code::KeyR, ctrl, P::RotateCw),
        (ch("="), Code::Equal, ctrl, P::ZoomIn),
        (ch("-"), Code::Minus, ctrl, P::ZoomOut),
        (ch("0"), Code::Digit0, ctrl, P::Fit),
        (named(Named::Enter), Code::Enter, Modifiers::ALT, P::Info),
        (named(Named::F5), Code::F5, Modifiers::empty(), P::Slideshow),
        (
            named(Named::F11),
            Code::F11,
            Modifiers::empty(),
            P::Fullscreen,
        ),
        (
            named(Named::Delete),
            Code::Delete,
            Modifiers::empty(),
            P::Trash,
        ),
        (
            named(Named::PageDown),
            Code::PageDown,
            Modifiers::empty(),
            P::NextPhoto,
        ),
        (
            named(Named::PageUp),
            Code::PageUp,
            Modifiers::empty(),
            P::PreviousPhoto,
        ),
    ] {
        let name = format!("{key:?} {mods:?}");
        assert_eq!(
            viewer(real(key.clone(), key, code, mods)),
            Some(want),
            "{name}"
        );
    }
}

/// `?` opens the shortcuts as a real keyboard sends it, in English and Arabic.
#[test]
fn owner_2026_12_23_the_question_mark_is_seen() {
    let ch = |c: &str| Key::Character(c.into());
    assert!(super::is_question(&ch("/"), &ch("?")));
    assert!(super::is_question(&ch("ظ"), &ch("؟")));
    assert!(!super::is_question(&ch("/"), &ch("/")));
}
