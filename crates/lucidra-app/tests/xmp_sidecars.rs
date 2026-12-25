// SPDX-License-Identifier: GPL-3.0-or-later
//! XMP sidecars UI, confirm card, guards, and goldens (`docs/specs/tagging.md` AC-TAG-13, Guard 7).
mod common;

use std::path::Path;
use std::time::Duration;

use lucidra_app::app::{Message, Modal, SettingsPage, State};
use lucidra_app::i18n;
use lucidra_core::settings::Settings;
use lucidra_kit::testing::shot;
use lucidra_library::Event;

use common::goldens::{self, SIZE};

fn settings_state() -> State {
    common::gpu();
    let mut settings = Settings::default();
    settings.window.maximized = true;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    s.build_id = "0000000";
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::SettingsPage(SettingsPage::Library));
    let _ = s.update(Message::Library(lucidra_app::library::Msg::In(
        lucidra_app::library::Inbox::Event(Event::TaggedPhotos(42)),
    )));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    s
}

#[test]
fn ac_tag_13_xmp_switch_is_off_by_default_and_confirms_before_turning_on() {
    let mut s = settings_state();
    assert!(!s.settings.smart.xmp, "off by default");

    // Turning on opens the confirm card without flipping the setting yet
    let _ = s.update(Message::ToggleXmp(true));
    assert_eq!(s.modal, Modal::ConfirmXmp(Some(SettingsPage::Library)));
    assert!(!s.settings.smart.xmp);

    // Check copy in confirm card
    let texts = shot::texts(lucidra_app::view::view(&s));
    let str_tbl = i18n::s();
    assert!(texts.iter().any(|t| t.contains(str_tbl.xmp_confirm_t)));
    assert!(texts.iter().any(|t| t.contains(str_tbl.xmp_confirm_a)));
    assert!(texts.iter().any(|t| t.contains("42 photos")));

    // Cancel returns to Settings › Library and leaves switch off
    let _ = s.update(Message::CloseModal);
    assert_eq!(s.modal, Modal::Settings(SettingsPage::Library));
    assert!(!s.settings.smart.xmp);

    // Esc also cancels
    let _ = s.update(Message::ToggleXmp(true));
    let _ = s.update(Message::Escape);
    assert_eq!(s.modal, Modal::Settings(SettingsPage::Library));
    assert!(!s.settings.smart.xmp);

    // Confirming flips smart.xmp on and returns to Settings › Library
    let _ = s.update(Message::ToggleXmp(true));
    let _ = s.update(Message::ConfirmXmp);
    assert_eq!(s.modal, Modal::Settings(SettingsPage::Library));
    assert!(s.settings.smart.xmp);

    // Turning off needs no confirm
    let _ = s.update(Message::ToggleXmp(false));
    assert_eq!(s.modal, Modal::Settings(SettingsPage::Library));
    assert!(!s.settings.smart.xmp);
}

#[test]
fn ac_tag_13_xmp_notice_and_sidecar_stage_render() {
    let mut s = settings_state();
    let _ = s.update(Message::CloseModal);
    let _ = s.update(Message::Library(lucidra_app::library::Msg::In(
        lucidra_app::library::Inbox::Event(Event::SidecarProgress { done: 5, total: 10 }),
    )));
    let _ = s.update(Message::Library(lucidra_app::library::Msg::In(
        lucidra_app::library::Inbox::Event(Event::SidecarFailed {
            root: 1,
            count: 3,
            details: vec!["a.jpg.xmp: read-only".into()],
        }),
    )));
    // (the pass is a stage of the Activity card; the failure is a toast and a history entry)
    let _ = s.update(Message::Activity(lucidra_app::activity::Msg::Toggle(
        lucidra_app::activity::Card::Activity,
    )));
    let _ = s.update(Message::Activity(lucidra_app::activity::Msg::Details));
    let texts = shot::texts(lucidra_app::view::view(&s));
    assert!(
        texts.iter().any(|t| t.contains("Sidecars")),
        "the card has a Sidecars stage: {texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| t.contains("sidecars couldn't be written")),
        "{texts:?}"
    );
}

#[test]
fn ac_tag_13_golden_confirm_xmp() {
    goldens::check(
        "xmp-sidecars",
        "shell-settings-library-smart",
        "confirm-xmp",
        settings_state,
        |s| {
            let _ = s.update(Message::ToggleXmp(true));
            let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
        },
    );
}

/// Guard 7: no `rusqlite` or `fs::` in `src/view/` or update code.
#[test]
fn ac_tag_guard_7_no_ui_thread_disk_or_sqlite() {
    let view_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/view");
    fn scan(dir: &Path) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() {
                scan(&p);
                continue;
            }
            if p.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let name = p.file_name().unwrap().to_string_lossy();
            if name.ends_with("_tests.rs") || name == "tests.rs" {
                continue;
            }
            let src = std::fs::read_to_string(&p).unwrap();
            assert!(
                !src.contains("rusqlite"),
                "{}: rusqlite in view",
                p.display()
            );
            assert!(
                !src.contains("std::fs::")
                    && !src.contains("fs::read")
                    && !src.contains("fs::write"),
                "{}: fs:: in view",
                p.display()
            );
        }
    }
    scan(&view_dir);
    let upd =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app/update.rs"))
            .unwrap();
    assert!(!upd.contains("rusqlite"));
    assert!(!upd.contains("std::fs::"));
}
