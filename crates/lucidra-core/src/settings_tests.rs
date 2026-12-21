// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lucidra-settings-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn changed() -> Settings {
    let mut s = Settings::default();
    s.appearance.mode = ThemeMode::Light;
    s.appearance.light_theme = "sandstone".into();
    s.appearance.language = "ar".into();
    s.appearance.reduce_motion = true;
    s.appearance.density = Density::Compact;
    s.window = Window {
        width: 1500.0,
        height: 900.0,
        x: Some(-1200),
        y: Some(40),
        maximized: true,
    };
    s.sidebar.collapsed = true;
    s.sidebar.closed_groups = vec!["organise".into()];
    s.last_route = "music".into();
    s
}

/// AC-GS-1: the glass style is saved as `[appearance] glass`, round-trips, and a missing or
/// unknown value is unset (the theme's default: Tinted). AC-GS-9: Midnight's default is Smoked;
/// a choice wins on every theme.
#[test]
fn ac_gs_1_glass_style_round_trips_and_unknown_is_tinted() {
    let dir = temp("glass");
    let path = dir.join("settings.toml");
    assert_eq!(Settings::default().appearance.glass, None);
    for (style, word) in [
        (GlassStyle::Tinted, "tinted"),
        (GlassStyle::Liquid, "liquid"),
        (GlassStyle::Smoked, "smoked"),
    ] {
        let mut s = Settings::default();
        s.appearance.glass = Some(style);
        save(&path, &s).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(&format!("glass = \"{word}\"")), "{text}");
        assert_eq!(load(&path).0.appearance.glass, Some(style));
    }
    save(&path, &Settings::default()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("glass"), "never chosen: not written\n{text}");
    for junk in ["glass = \"frosty\"", "glass = 3", ""] {
        std::fs::write(&path, format!("[appearance]\n{junk}\n")).unwrap();
        let a = load(&path).0.appearance;
        assert_eq!(a.glass, None, "{junk}");
        assert_eq!(a.glass_style("sapphire"), GlassStyle::Tinted, "{junk}");
    }
}

/// AC-GS-9 / AC-OLED-6: with no choice the OLED look renders Smoked and every other theme
/// Tinted; a choice wins.
#[test]
fn ac_gs_9_oled_defaults_to_smoked_and_a_choice_wins() {
    let mut a = Appearance::default();
    for theme in ["sapphire", "daylight", "graphite", "unknown"] {
        assert_eq!(a.glass_style(theme), GlassStyle::Tinted, "{theme}");
    }
    assert_eq!(a.glass_style("oled"), GlassStyle::Smoked);
    for choice in [GlassStyle::Tinted, GlassStyle::Liquid, GlassStyle::Smoked] {
        a.glass = Some(choice);
        for theme in ["oled", "sapphire"] {
            assert_eq!(a.glass_style(theme), choice, "{theme}");
        }
    }
}

#[test]
fn ac_video_9_resume_positions_round_trip_newest_first_and_capped() {
    let mut v = Video::default();
    for i in 0..Video::MAX_RESUME + 5 {
        v.remember(&format!("/f/{i}.mkv"), Some(100.0 + i as f64));
    }
    assert_eq!(v.resume.len(), Video::MAX_RESUME);
    assert_eq!(v.resume[0].path, "/f/104.mkv", "newest first");
    assert_eq!(v.resume_at("/f/0.mkv"), None, "the oldest went first");
    v.remember("/f/50.mkv", Some(7.0));
    assert_eq!(v.resume[0].path, "/f/50.mkv");
    assert_eq!(v.resume_at("/f/50.mkv"), Some(7.0));
    v.remember("/f/50.mkv", None);
    assert_eq!(v.resume_at("/f/50.mkv"), None);
    v.remember("/f/nan.mkv", Some(f64::NAN));
    assert_eq!(v.resume_at("/f/nan.mkv"), None);
    let dir = temp("resume");
    let path = dir.join("settings.toml");
    let s = Settings {
        video: v.clone(),
        ..Settings::default()
    };
    save(&path, &s).unwrap();
    assert_eq!(load(&path).0.video, v);
    // junk entries are dropped, the rest kept; hwdec junk reads as on
    std::fs::write(
        &path,
        "[player]\nhwdec = 3\n[video]\nresume = [{ path = \"/a.mkv\", at = 12.5 }, 7, { at = 1 }]\n",
    )
    .unwrap();
    let (s, _) = load(&path);
    assert!(s.player.hwdec);
    assert_eq!(s.video.resume_at("/a.mkv"), Some(12.5));
    assert_eq!(s.video.resume.len(), 1);
}

/// Owner 2026-12-12 (Music page = Recently played): the list keeps the newest first, moves a
/// song played again to the top, is capped, round-trips, and drops junk entries.
#[test]
fn owner_2026_12_12_recently_played_round_trips_newest_first_and_capped() {
    let mut p = Player::default();
    let song = |i: usize| Played {
        path: format!("/m/{i}.flac"),
        title: format!("Song {i}"),
        artist: i.is_multiple_of(2).then(|| "Artist".to_string()),
        at: 1_000 + i as i64,
        cover: i.is_multiple_of(3).then(|| format!("/m/{i}.flac")),
        embedded: i.is_multiple_of(3),
        cover_key: i.is_multiple_of(3).then(|| format!("/m\u{0}Album {i}")),
    };
    for i in 0..Player::MAX_RECENT + 5 {
        p.played(song(i));
    }
    assert_eq!(p.recent.len(), Player::MAX_RECENT);
    assert_eq!(p.recent[0].path, "/m/54.flac", "newest first");
    assert!(
        p.recent.iter().all(|r| r.path != "/m/0.flac"),
        "the oldest went"
    );
    p.played(song(30));
    assert_eq!(p.recent[0].path, "/m/30.flac", "played again: on top");
    assert_eq!(p.recent.len(), Player::MAX_RECENT, "not twice");
    let dir = temp("recent");
    let path = dir.join("settings.toml");
    let s = Settings {
        player: p.clone(),
        ..Settings::default()
    };
    save(&path, &s).unwrap();
    assert_eq!(load(&path).0.player.recent, p.recent);
    std::fs::write(
        &path,
        "[player]\nrecent = [{ path = \"/a.flac\", title = \"A\", at = 5 }, 7, { title = \"no path\" }, { path = \"\" }]\n",
    )
    .unwrap();
    let (s, _) = load(&path);
    assert_eq!(s.player.recent.len(), 1);
    assert_eq!(
        (s.player.recent[0].title.as_str(), s.player.recent[0].at),
        ("A", 5)
    );
    std::fs::write(&path, "[player]\nrecent = \"junk\"\n").unwrap();
    assert!(load(&path).0.player.recent.is_empty());
}

#[test]
fn ac_lib_6_library_settings_round_trip_and_junk_falls_back() {
    let dir = temp("library");
    let path = dir.join("settings.toml");
    let mut s = Settings::default();
    assert!(s.library.skip_hidden && s.library.thumb_cache_gb == 4);
    s.library = Library {
        skip_hidden: false,
        thumb_cache_gb: 16,
        layout: GridLayout::Square,
        ..Library::default()
    };
    save(&path, &s).unwrap();
    assert_eq!(load(&path).0.library, s.library);
    assert_eq!(s.library.cache_bytes(), 16 << 30);
    std::fs::write(
        &path,
        "[library]\nthumb_cache_gb = 3\nskip_hidden = \"x\"\nlayout = 7\n",
    )
    .unwrap();
    assert_eq!(load(&path).0.library, Library::default());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn save_then_load_round_trips() {
    let dir = temp("round");
    let path = dir.join("settings.toml");
    let s = changed();
    save(&path, &s).unwrap();
    assert_eq!(load(&path), (s, Found::File));
    // nothing left behind but the file
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(names.len(), 1, "{names:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_missing_dir_or_file_gives_the_defaults_and_save_makes_the_dir() {
    let dir = temp("missing").join("nested/deeper");
    let path = dir.join("settings.toml");
    assert_eq!(load(&path), (Settings::default(), Found::Missing));
    save(&path, &Settings::default()).unwrap();
    assert_eq!(load(&path).1, Found::File);
    let _ = std::fs::remove_dir_all(temp("missing"));
}

#[test]
fn a_corrupt_file_gives_the_defaults_never_a_panic() {
    let dir = temp("corrupt");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.toml");
    for junk in [
        "this is [not toml",
        "\u{0}\u{1}\u{2}",
        "[appearance]\ntheme = = 3",
    ] {
        std::fs::write(&path, junk).unwrap();
        let (s, found) = load(&path);
        assert_eq!(s, Settings::default());
        assert!(matches!(found, Found::Corrupt(_)), "{junk:?}: {found:?}");
    }
    // bytes that are not UTF-8 at all
    std::fs::write(&path, [0xff, 0xfe, 0x00, 0x80]).unwrap();
    assert!(matches!(load(&path).1, Found::Corrupt(_)));
    let _ = std::fs::remove_dir_all(dir);
}

/// AC-TC-2: a saved removed theme loads as its replacement (either mode's slot), is written back
/// under the new name, and an unknown id still loads as itself (the app falls back to the default).
#[test]
fn ac_tc_2_removed_themes_migrate() {
    // (obsidian: pure black, the OLED migration's, see `settings_oled`)
    for (old, new) in [("mica", "sapphire"), ("frost", "daylight")] {
        let text = format!("[appearance]\nlight_theme = \"{old}\"\ndark_theme = \"{old}\"\n");
        let s: Settings = toml::from_str(&text).unwrap();
        assert_eq!(s.appearance.dark_theme, new);
        assert_eq!(s.appearance.light_theme, new);
        let saved = toml::to_string(&s).unwrap();
        assert!(
            saved.contains(new) && !saved.contains(old),
            "{old}: {saved}"
        );
    }
    let s: Settings = toml::from_str("[appearance]\ndark_theme = \"neon\"\n").unwrap();
    assert_eq!(s.appearance.dark_theme, "neon");
}

#[test]
fn a_wrong_value_falls_back_alone() {
    let dir = temp("lenient");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.toml");
    std::fs::write(
        &path,
        "last_route = 7\n[appearance]\nmode = \"neon\"\ndark_theme = \"emerald\"\nlanguage = \"ar\"\nreduce_motion = \"yes\"\n\
         [window]\nwidth = \"wide\"\nheight = 700.0\n[sidebar]\ncollapsed = true\nunknown = 1\n",
    )
    .unwrap();
    let (s, found) = load(&path);
    assert_eq!(found, Found::File);
    assert_eq!(s.appearance.mode, ThemeMode::Auto);
    assert_eq!(s.appearance.dark_theme, "emerald");
    assert_eq!(s.appearance.light_theme, "daylight", "missing: the default");
    assert_eq!(s.appearance.language, "ar");
    assert!(!s.appearance.reduce_motion);
    assert_eq!(s.window.width, 0.0, "wrong type: its own default");
    assert_eq!(
        s.window.size(),
        Window::DEFAULT,
        "an insane size opens at the default"
    );
    assert!(s.sidebar.collapsed);
    assert_eq!(s.last_route, "");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ac_view_8_the_info_panel_is_remembered_and_junk_falls_back() {
    let mut s = Settings::default();
    s.viewer.info = true;
    let text = toml::to_string(&s).unwrap();
    let back: Settings = toml::from_str(&text).unwrap();
    assert_eq!(back.viewer, s.viewer);
    // (an old file's `docked` is ignored: the docked mode is gone, owner 2026-12-07)
    // (AC-UXF-4 / 5: the new switches default as the spec says, and junk reads as the default)
    let d = Settings::default();
    assert!(d.viewer.loop_ends && !d.viewer.lock_zoom);
    assert_eq!((d.video.speed, d.video.subtitles), (1.0, false));
    let j: Settings = toml::from_str(
        "[viewer]\nloop_ends = 3\nlock_zoom = \"x\"\n[video]\nspeed = 99.0\nsub_lang = 4\n",
    )
    .unwrap();
    assert!(j.viewer.loop_ends && !j.viewer.lock_zoom);
    assert_eq!((j.video.speed, j.video.sub_lang.as_str()), (1.0, ""));
    let junk: Settings = toml::from_str("[viewer]\ninfo = \"yes\"\ndocked = true\n").unwrap();
    assert!(!junk.viewer.info);
}

#[test]
fn ac_ss_3_ac_ss_4_slideshow_settings_defaults_round_trip_and_lenient() {
    let d = Settings::default();
    assert_eq!(d.viewer.slideshow_interval, 5);
    assert!(!d.viewer.slideshow_shuffle);
    assert_eq!(d.viewer.slideshow_transition, SlideshowTransition::Fade);
    assert_eq!(
        d.viewer.slideshow_duration(),
        std::time::Duration::from_secs(5)
    );

    let mut s = Settings::default();
    s.viewer.slideshow_interval = 10;
    s.viewer.slideshow_shuffle = true;
    s.viewer.slideshow_transition = SlideshowTransition::None;
    let text = toml::to_string(&s).unwrap();
    let back: Settings = toml::from_str(&text).unwrap();
    assert_eq!(back.viewer, s.viewer);

    // Every valid interval stays; anything else falls back to 5.
    for sec in SLIDESHOW_INTERVALS {
        let parsed: Settings =
            toml::from_str(&format!("[viewer]\nslideshow_interval = {sec}\n")).unwrap();
        assert_eq!(parsed.viewer.slideshow_interval, sec);
    }
    let junk: Settings = toml::from_str(
        "[viewer]\nslideshow_interval = 7\nslideshow_shuffle = \"yes\"\nslideshow_transition = \"wipe\"\n",
    )
    .unwrap();
    assert_eq!(junk.viewer.slideshow_interval, 5);
    assert!(!junk.viewer.slideshow_shuffle);
    assert_eq!(junk.viewer.slideshow_transition, SlideshowTransition::Fade);
}

#[test]
fn ac_fw_3_viewer_zoom_mode_defaults_round_trips_and_lenient() {
    let d = Settings::default();
    assert_eq!(d.viewer.zoom_mode, ViewerZoom::Fit);

    for mode in [ViewerZoom::Fit, ViewerZoom::Fill, ViewerZoom::Actual] {
        let mut s = Settings::default();
        s.viewer.zoom_mode = mode;
        let text = toml::to_string(&s).unwrap();
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.viewer.zoom_mode, mode);
    }

    let junk: Settings = toml::from_str("[viewer]\nzoom_mode = \"stretch\"\n").unwrap();
    assert_eq!(junk.viewer.zoom_mode, ViewerZoom::Fit);
}

#[test]
fn ac_audio_8_the_player_round_trips_and_bad_values_fall_back() {
    let dir = temp("player");
    let path = dir.join("settings.toml");
    let mut s = Settings::default();
    s.player.volume = 35;
    s.player.replaygain = ReplayGain::Track;
    s.player.repeat = Repeat::One;
    s.player.queue = vec!["/music/a.flac".into(), "/موسيقى/ب.mp3".into()];
    s.player.queue_index = Some(1);
    s.player.queue_position = 61.5;
    save(&path, &s).unwrap();
    let (back, _) = load(&path);
    assert_eq!(back.player, s.player);
    assert_eq!(back.player.resume(), Some((1, 61.5)));
    // junk: each value alone falls back
    std::fs::write(
        &path,
        "[player]\nvolume = \"loud\"\nskip_seconds = 7\nqueue_index = 9\nqueue = [\"x\"]\nqueue_position = -3.0\n",
    )
    .unwrap();
    let (back, _) = load(&path);
    assert_eq!(back.player.volume(), 80);
    assert_eq!(back.player.skip(), 5);
    assert_eq!(back.player.resume(), None, "index past the queue");
    let mut p = back.player.clone();
    p.queue_index = Some(0);
    assert_eq!(
        p.resume(),
        Some((0, 0.0)),
        "a negative position starts at 0"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_audio_8_odd_saved_queues_keep_their_place() {
    let dir = temp("player-odd");
    let path = dir.join("settings.toml");
    std::fs::create_dir_all(&dir).unwrap();
    // one entry that is not text: the rest and the index still line up
    std::fs::write(
        &path,
        "[player]\nqueue = [\"/a.flac\", 5, \"/c.flac\"]\nqueue_index = 2\nqueue_position = 1e300\n",
    )
    .unwrap();
    let (s, _) = load(&path);
    assert_eq!(s.player.queue, ["/a.flac", "", "/c.flac"]);
    assert_eq!(
        s.player.resume(),
        Some((2, 0.0)),
        "junk position starts at 0"
    );
    // 5000 entries: the first 2000 kept, an index past them forgotten
    let many = vec!["\"/x.mp3\""; 5000].join(",");
    std::fs::write(
        &path,
        format!("[player]\nqueue = [{many}]\nqueue_index = 4999\n"),
    )
    .unwrap();
    let (s, _) = load(&path);
    assert_eq!(s.player.queue.len(), Player::MAX_QUEUE);
    assert_eq!(s.player.resume(), None);
    // the index on a non-text entry: nothing to resume
    std::fs::write(
        &path,
        "[player]\nqueue = [1, \"/b.mp3\"]\nqueue_index = 0\n",
    )
    .unwrap();
    assert_eq!(load(&path).0.player.resume(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn window_values_are_checked() {
    let mut w = Window::default();
    assert_eq!(w.size(), Window::DEFAULT);
    assert_eq!(w.position(), None);
    w.width = 300.0;
    assert_eq!(w.size(), Window::DEFAULT, "below the minimum");
    w.width = f32::NAN;
    assert_eq!(w.size(), Window::DEFAULT);
    w.width = 2000.0;
    w.height = 1000.0;
    w.x = Some(10);
    assert_eq!(w.size(), (2000.0, 1000.0));
    assert_eq!(w.position(), None, "one coordinate is not a position");
    w.y = Some(20);
    assert_eq!(w.position(), Some((10, 20)));
}

#[test]
fn the_saver_writes_the_last_of_a_burst_and_flushes() {
    let dir = temp("saver");
    let path = dir.join("settings.toml");
    let saver = Saver::spawn(path.clone(), Duration::from_secs(60), false);
    let mut s = Settings::default();
    for i in 0..50 {
        s.window.width = 800.0 + i as f32;
        saver.save(&s);
    }
    assert!(!path.exists(), "debounced: nothing written yet");
    saver.flush(Duration::from_secs(5));
    assert_eq!(load(&path).0.window.width, 849.0);
    // dropping the saver writes what is pending
    s.last_route = "videos".into();
    saver.save(&s);
    drop(saver);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while load(&path).0.last_route != "videos" && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(load(&path).0.last_route, "videos");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_saver_keeps_a_corrupt_file_before_its_first_write() {
    let dir = temp("keep");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.toml");
    std::fs::write(&path, "not [toml").unwrap();
    let saver = Saver::spawn(path.clone(), Duration::from_millis(1), true);
    saver.save(&changed());
    saver.flush(Duration::from_secs(5));
    assert_eq!(
        std::fs::read_to_string(path.with_extension("toml.corrupt")).unwrap(),
        "not [toml"
    );
    assert_eq!(load(&path), (changed(), Found::File));
    drop(saver);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_env_override_names_the_config_dir() {
    // (read only: setting the variable would race other tests)
    if let Some(d) = std::env::var_os(CONFIG_DIR_ENV) {
        assert_eq!(config_dir(), Some(PathBuf::from(d)));
    } else if let Some(d) = config_dir() {
        assert!(d.ends_with("nyra"), "{d:?}");
    }
}

#[test]
fn ac_mk_4_media_keys_defaults_on_and_round_trips() {
    let mut s = Settings::default();
    assert!(s.player.media_keys, "media_keys defaults to on");

    // Old TOML without media_keys still loads as true.
    let old: Settings = toml::from_str("[player]\nhwdec = true\n").unwrap();
    assert!(old.player.media_keys);

    // Explicit false round-trips.
    s.player.media_keys = false;
    let encoded = toml::to_string(&s).unwrap();
    let decoded: Settings = toml::from_str(&encoded).unwrap();
    assert!(!decoded.player.media_keys);
}

/// AC-BG-3 (moved to `general.close` by AC-SET2-2): the legacy flag is read, never written back.
#[test]
fn ac_bg_3_background_music_is_legacy_and_not_written() {
    let s = Settings::default();
    assert!(s.player.background_music);
    assert!(!toml::to_string(&s).unwrap().contains("background_music"));
}

/// AC-NV-2: "Play the next video automatically" is on by default, an old file without it reads
/// as on, off round-trips, and junk reads as on.
#[test]
fn ac_nv_2_autoplay_next_is_on_by_default_and_remembered() {
    let dir = temp("autoplay");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.toml");
    assert!(Settings::default().player.autoplay_next);
    std::fs::write(&path, "[player]\nhwdec = true\n").unwrap();
    assert!(load(&path).0.player.autoplay_next);
    let mut s = Settings::default();
    s.player.autoplay_next = false;
    save(&path, &s).unwrap();
    assert!(!load(&path).0.player.autoplay_next);
    std::fs::write(&path, "[player]\nautoplay_next = 7\n").unwrap();
    assert!(load(&path).0.player.autoplay_next);
}

/// AC-SA2-4: the recent searches are the last eight, newest first, one copy of each, blank ones
/// not kept; they round-trip, an old file has none, and junk in the file is dropped.
#[test]
fn ac_sa2_4_recent_searches_are_eight_newest_first_and_remembered() {
    let mut s = Settings::default();
    assert!(s.general.recent_searches.is_empty());
    for q in ["a", "b", "c", "d", "e", "f", "g", "h", "i", "  ", "c "] {
        s.general.remember_search(q);
    }
    assert_eq!(
        s.general.recent_searches,
        ["c", "i", "h", "g", "f", "e", "d", "b"]
    );
    let back: Settings = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
    assert_eq!(back.general.recent_searches, s.general.recent_searches);
    let old: Settings = toml::from_str("[general]\nstart_last = true\n").unwrap();
    assert!(old.general.recent_searches.is_empty());
    let junk: Settings = toml::from_str("[general]\nrecent_searches = [\"x\", 3, \"\"]\n").unwrap();
    assert_eq!(junk.general.recent_searches, ["x"]);
}

/// AC-UPD-4: the update check is on in a fresh profile and in a file that predates it (owner
/// exception to rule 4, 2026-12-17); only `false` turns it off, junk reads as on.
#[test]
fn ac_upd_4_update_check_defaults_to_on() {
    assert!(Settings::default().general.update_check);
    let old: Settings = toml::from_str("[general]\nstart_last = true\n").unwrap();
    assert!(old.general.update_check);
    let off: Settings = toml::from_str("[general]\nupdate_check = false\n").unwrap();
    assert!(!off.general.update_check);
    let junk: Settings = toml::from_str("[general]\nupdate_check = \"no\"\n").unwrap();
    assert!(junk.general.update_check);
    let back: Settings = toml::from_str(&toml::to_string(&off).unwrap()).unwrap();
    assert!(!back.general.update_check);
}

/// AC-SAVER-1 (the field): `general.saver` defaults to Auto, round-trips as lowercase text, and
/// junk reads as Auto without losing the rest of the file.
#[test]
fn ac_saver_1_saver_mode_defaults_round_trips_and_junk_is_auto() {
    assert_eq!(Settings::default().general.saver, SaverMode::Auto);
    for (mode, text) in [
        (SaverMode::Auto, "auto"),
        (SaverMode::On, "on"),
        (SaverMode::Off, "off"),
    ] {
        let mut s = Settings::default();
        s.general.saver = mode;
        let toml = toml::to_string(&s).unwrap();
        assert!(toml.contains(&format!("saver = \"{text}\"")), "{toml}");
        assert_eq!(
            toml::from_str::<Settings>(&toml).unwrap().general.saver,
            mode
        );
    }
    let junk: Settings =
        toml::from_str("[general]\nsaver = \"sometimes\"\nstart_last = false\n").unwrap();
    assert_eq!(junk.general.saver, SaverMode::Auto);
    assert!(
        !junk.general.start_last,
        "the rest of the file still counts"
    );
    let wrong_type: Settings = toml::from_str("[general]\nsaver = 3\n").unwrap();
    assert_eq!(wrong_type.general.saver, SaverMode::Auto);
}

/// AC-TAG-13: `smart.xmp` is off by default, round-trips, and junk reads as false.
#[test]
fn ac_tag_13_smart_xmp_setting_defaults_off_and_is_lenient() {
    let mut s = Settings::default();
    assert!(!s.smart.xmp);
    s.smart.xmp = true;
    let back: Settings = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
    assert!(back.smart.xmp);
    let junk: Settings = toml::from_str("[smart]\nxmp = \"yes\"\n").unwrap();
    assert!(!junk.smart.xmp);
}

/// AC-PEOPLE-1a: face grouping is off by default, an old file without the key reads it as off,
/// junk reads as off, and a saved "on" round-trips.
#[test]
fn ac_people_1a_face_grouping_is_off_by_default_and_old_files_read_off() {
    assert!(!Settings::default().smart.faces);
    let old: Settings = toml::from_str("[smart]\ncategories = true\n").unwrap();
    assert!(!old.smart.faces);
    let junk: Settings = toml::from_str("[smart]\nfaces = \"yes\"\n").unwrap();
    assert!(!junk.smart.faces);
    let mut on = Settings::default();
    on.smart.faces = true;
    let back: Settings = toml::from_str(&toml::to_string(&on).unwrap()).unwrap();
    assert!(back.smart.faces);
}
