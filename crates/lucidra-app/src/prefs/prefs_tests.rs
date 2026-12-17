// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/settings-v02.md AC-SET2-2, -3, -5, -6: what the messages do.
use super::*;
use crate::app::{Message, State};
use lucidra_core::settings::Settings;

/// An OS entry that always works (the real one is never touched by a test).
fn record(_: bool) -> std::io::Result<()> {
    Ok(())
}

fn state() -> State {
    State::new(Settings::default())
}

/// AC-SET2-2: the switch is the setting; the OS entry follows on a worker; one the OS refused
/// leaves the switch saying what is true.
#[test]
fn ac_set2_2_login_switch_writes_the_setting_and_reverts_on_failure() {
    let mut s = state();
    s.prefs.autostart = Some(record);
    let _ = s.update(Message::Prefs(Msg::OpenAtLogin(true)));
    assert!(s.settings.general.open_at_login);
    // (the worker's answer arrives as a message)
    let _ = s.update(Message::Prefs(Msg::LoginDone(true, true)));
    assert!(s.settings.general.open_at_login);
    let _ = s.update(Message::Prefs(Msg::LoginDone(true, false)));
    assert!(
        !s.settings.general.open_at_login,
        "the entry was not written"
    );
    // a goldens/tests state never touches the OS: no effect, only the setting
    let mut quiet = state();
    let _ = quiet.update(Message::Prefs(Msg::OpenAtLogin(true)));
    assert!(quiet.settings.general.open_at_login);
}

/// AC-SET2-2: Reset turns the login entry off when it was on.
#[test]
fn ac_set2_2_reset_removes_the_login_entry() {
    let mut s = state();
    s.prefs.autostart = Some(record);
    s.settings.general.open_at_login = true;
    let _ = s.update(Message::Prefs(Msg::ResetConfirm));
    assert!(!s.settings.general.open_at_login);
}

/// AC-SET2-3: the choices are stored.
#[test]
fn ac_set2_3_open_in_and_ask_trash_are_stored() {
    use lucidra_core::settings_v02::OpenIn;
    let mut s = state();
    assert!(s.settings.general.ask_trash);
    let _ = s.update(Message::Prefs(Msg::AskTrash(false)));
    let _ = s.update(Message::Prefs(Msg::OpenIn(OpenIn::Library)));
    assert!(!s.settings.general.ask_trash);
    assert_eq!(s.settings.general.open_in, OpenIn::Library);
}

/// AC-SET2-6: the Viewer's rows write the settings the Viewer reads, and Opening size reaches
/// the Viewer at once.
#[test]
fn ac_set2_6_viewer_rows_write_their_settings() {
    use lucidra_core::settings::ViewerZoom;
    let mut s = state();
    let _ = s.update(Message::Prefs(Msg::KeepZoom(true)));
    assert!(s.settings.viewer.lock_zoom);
    let _ = s.update(Message::Prefs(Msg::OpeningSize(ViewerZoom::Fill)));
    assert_eq!(s.settings.viewer.zoom_mode, ViewerZoom::Fill);
    assert_eq!(s.viewer.default_mode, ViewerZoom::Fill.into());
}

/// AC-SET2-6: the language dropdowns list Automatic / Original, the app's 10 languages by their
/// own names, and a stored code of the player's that is none of them, selected.
#[test]
fn ac_set2_6_language_lists() {
    use langs::{LangPick, Track, chosen, options};
    let sub = options(Track::Subtitle, "");
    assert_eq!(sub.len(), 11);
    assert!(matches!(sub[0], LangPick::Auto));
    assert!(matches!(options(Track::Audio, "")[0], LangPick::Original));
    let names: Vec<String> = sub[1..].iter().map(ToString::to_string).collect();
    assert_eq!(names[0], "English");
    assert!(names.contains(&"Deutsch".to_string()) && names.contains(&"العربية".to_string()));
    // chosen by any code form
    assert_eq!(chosen(&sub, "").unwrap(), LangPick::Auto);
    assert_eq!(chosen(&sub, "ger").unwrap().stored(), "deu");
    // `jpn`, picked in the player, is one more entry and is the selected one
    let with = options(Track::Subtitle, "jpn");
    assert_eq!(with.len(), 12);
    assert_eq!(chosen(&with, "jpn").unwrap().to_string(), "日本語");
    // a code nobody knows still shows (as itself)
    assert_eq!(
        chosen(&options(Track::Audio, "xyz"), "xyz")
            .unwrap()
            .to_string(),
        "xyz"
    );
    // a pick stores the 639-2/T code
    assert_eq!(chosen(&sub, "de").unwrap().stored(), "deu");
}

/// AC-SET2-6: a pick made in the player (written to the settings) shows in the dropdown's list.
#[test]
fn ac_set2_6_a_player_pick_reaches_the_list() {
    let mut s = state();
    s.settings.video.sub_lang = "jpn".into();
    let _ = s.update(Message::Prefs(Msg::KeepAwake(true)));
    assert_eq!(s.prefs.langs.sub.len(), 12);
}
