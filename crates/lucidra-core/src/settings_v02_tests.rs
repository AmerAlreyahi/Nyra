// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::settings::{Found, load};

fn read(text: &str) -> Settings {
    let dir = std::env::temp_dir().join(format!(
        "nyra-set2-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.toml");
    std::fs::write(&path, text).unwrap();
    let (s, found) = load(&path);
    assert_eq!(found, Found::File);
    let _ = std::fs::remove_dir_all(&dir);
    s
}

/// AC-SET2-2: an old file with `background_music = false` quits; `true` or absent keeps in tray.
#[test]
fn ac_set2_2_close_migrates_from_background_music() {
    assert_eq!(
        read("[player]\nbackground_music = false\n").general.close(),
        Close::Quit
    );
    assert_eq!(
        read("[player]\nbackground_music = true\n").general.close(),
        Close::Tray
    );
    assert_eq!(read("").general.close(), Close::Tray);
    // a stored choice wins over the legacy field
    let s = read("[player]\nbackground_music = false\n[general]\nclose = \"tray\"\n");
    assert_eq!(s.general.close(), Close::Tray);
}

/// AC-SET2-2: the next save has `close` and no `background_music`.
#[test]
fn ac_set2_2_save_writes_close_not_background_music() {
    let s = read("[player]\nbackground_music = false\n");
    let text = toml::to_string_pretty(&s).unwrap();
    assert!(text.contains("close = \"quit\""), "{text}");
    assert!(!text.contains("background_music"), "{text}");
}

/// AC-SET2-1: junk reads as the default, new keys have their defaults.
#[test]
fn ac_set2_1_new_fields_default_and_read_junk_as_default() {
    let s = read("");
    assert!(!s.general.open_at_login && s.general.ask_trash && s.video.keep_awake);
    assert_eq!(s.general.open_in, OpenIn::Viewer);
    assert_eq!(s.video.resume_mode, ResumeMode::Ask);
    let s = read(
        "[general]\nopen_in = 7\nask_trash = \"x\"\nopen_at_login = 3\n[video]\nresume_mode = []\nkeep_awake = 1\n",
    );
    assert_eq!(s.general.open_in, OpenIn::Viewer);
    assert!(s.general.ask_trash && !s.general.open_at_login);
    assert_eq!(s.video.resume_mode, ResumeMode::Ask);
    assert!(s.video.keep_awake);
}

/// AC-SET2-5: a reset keeps state and data, resets every choice (the language stays).
#[test]
fn ac_set2_5_reset_keeps_state_and_resets_choices() {
    let mut s = Settings::default();
    s.appearance.language = "ar".into();
    s.appearance.auto_percent = 120;
    s.appearance.mode = crate::settings::ThemeMode::Oled;
    s.appearance.reduce_motion = true;
    s.general.open_at_login = true;
    s.general.close = Close::Quit;
    s.general.open_in = OpenIn::Library;
    s.general.ask_trash = false;
    s.general.update_check = false;
    s.general.start_last = false;
    s.general.recent_searches = vec!["cats".into()];
    s.player.gapless = false;
    s.player.volume = 10;
    s.player.queue = vec!["a.mp3".into()];
    s.player.muted = true;
    s.viewer.lock_zoom = true;
    s.video.resume_mode = ResumeMode::Never;
    s.video.keep_awake = false;
    s.video.sub_lang = "fra".into();
    s.video.speed = 2.0;
    s.video.remember("film.mkv", Some(30.0));
    s.library.thumb_cache_gb = 16;
    s.window.width = 900.0;
    s.last_route = "music".into();
    s.reset();
    assert_eq!(s.appearance.language, "ar");
    assert_eq!(s.appearance.auto_percent, 120);
    assert_eq!(s.appearance.mode, Settings::default().appearance.mode);
    assert!(!s.appearance.reduce_motion);
    assert!(!s.general.open_at_login && s.general.ask_trash && s.general.start_last);
    assert!(s.general.update_check);
    assert_eq!(s.general.close(), Close::Tray);
    assert_eq!(s.general.open_in, OpenIn::Viewer);
    assert_eq!(s.general.recent_searches, vec!["cats".to_string()]);
    assert!(s.player.gapless);
    assert_eq!(s.player.volume, 80);
    assert_eq!(s.player.queue, vec!["a.mp3".to_string()]);
    assert!(s.player.muted);
    assert!(!s.viewer.lock_zoom);
    assert_eq!(s.video.resume_mode, ResumeMode::Ask);
    assert!(s.video.keep_awake && s.video.sub_lang.is_empty());
    assert_eq!(s.video.speed, 2.0);
    assert_eq!(s.video.resume_at("film.mkv"), Some(30.0));
    assert_eq!(s.library.thumb_cache_gb, 4);
    assert_eq!(s.window.width, 900.0);
    assert_eq!(s.last_route, "music");
}

/// AC-SET2-5 guard: `reset` names every field of every settings struct with no `..`, so a new
/// field does not compile until it is classified. (The compile-time check is the destructure;
/// this fails if someone adds a `..` to it.)
#[test]
fn ac_set2_5_reset_classifies_every_field() {
    let src = include_str!("settings_v02.rs");
    let body = src.split("pub fn reset").nth(1).unwrap();
    let body = body.split("#[cfg(test)]").next().unwrap();
    assert!(
        !body.contains(".."),
        "reset must name every field (no `..`)"
    );
}

/// AC-SET2-2 guard: nothing but the migration (and the reset's classification) reads the legacy
/// field, anywhere in the workspace.
#[test]
fn ac_set2_2_background_music_is_legacy() {
    fn walk(dir: &std::path::Path, hits: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_none_or(|n| n != "target") {
                    walk(&p, hits);
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                let name = p.file_name().unwrap().to_string_lossy().to_string();
                if matches!(
                    name.as_str(),
                    "settings.rs"
                        | "settings_tests.rs"
                        | "settings_v02.rs"
                        | "settings_v02_tests.rs"
                ) {
                    continue;
                }
                if std::fs::read_to_string(&p)
                    .unwrap()
                    .contains("background_music")
                {
                    hits.push(p.display().to_string());
                }
            }
        }
    }
    let mut hits = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."),
        &mut hits,
    );
    assert!(hits.is_empty(), "background_music is legacy: {hits:?}");
}
