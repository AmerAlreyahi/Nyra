// Pattern ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/app_language. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The shell's words, one table per language (PLAN.md §5.3: all strings through one module).
//!
//! A language is a [`Strings`] value (`en.rs`, `ar.rs`): a struct with one field per string, so a
//! missing string does not compile. Adding a language is adding one file with its table and one
//! entry in [`LANGUAGES`]; the tests then hold it to the same rules as the others (every string
//! filled, the same `{}` values). A lookup is a field read (no hashing, no file, no network).
//!
//! The language is per UI thread, like the kit's theme (goldens draw English and Arabic side by
//! side): `set` it, read it with `s()`. Arabic text gets its right-to-left base from the kit
//! (`kit::text` adds the mark in a right-to-left view), so the tables carry no bidi controls.
mod ar;
mod en;

use std::cell::Cell;

macro_rules! strings {
    ($($key:ident),* $(,)?) => {
        /// Every string of the shell in one language.
        #[derive(Debug)]
        pub struct Strings {
            $(pub $key: &'static str,)*
        }

        impl Strings {
            /// Every (key, string) pair, in declaration order (the tests).
            pub fn all(&self) -> Vec<(&'static str, &'static str)> {
                vec![$((stringify!($key), self.$key)),*]
            }
        }
    };
}

strings! {
    // window and top bar
    back, forward, search_label, search_placeholder,
    // the window buttons' tooltips (ADR 0009)
    minimise, maximise, restore, close_window,
    // sidebar
    g_library, g_smart, g_media, g_organise,
    timeline, folders, albums, favorites, smart_albums, ultrawide, four_k, new_smart_album,
    music, videos, duplicates, wallpapers, storage, trash, settings,
    collapse_sidebar, expand_sidebar, storage_meter, storage_unknown,
    // pages not built yet: an honest heading and line each (polish 2026-12-07)
    soon_albums, soon_albums_d, soon_favorites, soon_favorites_d, soon_smart, soon_smart_d,
    soon_videos, soon_videos_d, soon_duplicates, soon_duplicates_d, soon_wallpapers,
    soon_wallpapers_d, soon_storage, soon_storage_d, soon_trash, soon_trash_d,
    // settings modal
    close, settings_general, settings_appearance, settings_library, settings_sources,
    settings_viewer, settings_player, settings_shortcuts, settings_network, settings_about,
    page_general, page_appearance, page_library, page_sources, page_viewer, page_player,
    page_shortcuts, page_network, page_about, arrives_later,
    grp_app, grp_library, grp_playback, grp_system,
    // settings search
    settings_search, search_clear, search_keys, search_results, search_none,
    results_one, results_two, results_few, results_many,
    kw_mode, kw_theme, kw_language, kw_motion, kw_density, kw_server, kw_transparency, kw_glass, kw_interface_size,
    // appearance
    mode, mode_d, mode_light, mode_light_d, mode_dark, mode_dark_d, mode_oled, mode_oled_d,
    mode_auto, mode_auto_d, colour_theme, colour_theme_oled, colour_theme_d, when_light, when_dark, themes_n,
    sec_language, app_language, app_language_d, lang_english, lang_arabic,
    sec_motion, reduce_motion, reduce_motion_d, off, on,
    sec_layout, density, density_d, comfortable, compact,
    reduce_transparency, reduce_transparency_d, glass, glass_d, glass_tinted, glass_liquid,
    glass_smoked, interface_size, interface_size_d, size_auto,
    // theme names (kit theme ids)
    th_sapphire, th_titanium, th_amethyst, th_emerald, th_rose,
    th_graphite, th_daylight, th_sandstone,
    // sources page
    sec_servers, not_connected, connect, sources_note,
    // shortcut sheet
    shortcuts_title, shortcuts_sub, k_back, k_forward, k_sidebar, k_search, k_settings,
    k_sheet, k_close,
    // the audio player (docs/specs/audio-player.md)
    sec_audio, wf_bits, wf_khz, wf_gapless, wf_rg_track, wf_rg_album,
    dialog_files, dialog_folder, dialog_filter, hours_minutes, minutes, tracks_one, tracks_many, w_shuffle,
    w_previous, w_play, w_pause, w_next, w_repeat, w_mute, w_favourite, up_next,
    w_more, w_queue, unknown_artist, recently_played, recent_empty, recent_empty_d, open_music,
    clear_queue, err_audio, err_missing_hint, err_start_hint, err_unplayable, err_unplayable_hint, show_details,
    hide_details, try_again, gapless, gapless_d, replaygain, replaygain_d,
    rg_track, rg_album, default_volume, default_volume_d, skip_interval, skip_interval_d, secs_5, secs_10,
    kw_gapless, kw_replaygain, kw_volume, kw_skip, k_play, k_seek, k_track, k_volume,
    k_mute, k_shuffle, k_repeat, k_open, k_open_folder, k_queue, k_queue_edit,
    // the image viewer (docs/specs/image-viewer.md)
    v_back, v_previous, v_next, v_zoom_out, v_zoom, v_zoom_in, v_rotate, v_flip, v_info, v_compare, v_slideshow, v_trash, v_fit, v_fill, sec_file, v_taken, v_size, v_path, v_copy_path, sec_camera, v_camera, v_lens, v_exposure, v_focal, sec_location, v_coordinates, v_months, v_open_photo, v_open_photo_d, v_open_file, v_go_library, v_cant_open, v_damaged, v_missing, v_denied, v_too_large, v_empty, v_unsupported, v_unsupported_d, v_show_folder, dialog_open, dialog_images, dialog_media, k_v_browse, k_v_ends, k_v_zoom, k_v_fit, k_v_rotate, k_v_info, k_v_zen, k_v_fullscreen,
    // the video player (docs/specs/video-player.md)
    p_back_10, p_forward_10, p_subtitles, p_audio_track, p_speed, p_pip, p_fullscreen, p_exit_fullscreen, p_load_file, p_delay, p_size, p_track, p_resume_from, p_resume, p_start_over, p_resuming, p_cant_play, p_cant_play_hint, p_missing_hint, p_start_hint, p_retry, p_load_subtitle, p_subtitle_files, dialog_videos, hwdec, hwdec_d, hwdec_auto, kw_hwdec, sec_video, p_player, p_sec_playback, p_sec_sound, k_p_play, k_p_seek5, k_p_seek1, k_p_jump, k_p_frame, k_p_speed, k_p_normal, k_p_ends, k_p_volume, k_p_sub_menu, k_p_sub_next, k_p_audio, k_p_sheet,
    // the library (docs/specs/library-1.md)
    l_all_media, l_photos, l_justified, l_square, l_today, l_yesterday, l_weekdays, l_months,
    l_items_one, l_items_two, l_items_few, l_items_many,
    l_empty_title, l_empty_body, l_add_folder, l_open_file, l_drop_hint, l_indexing,
    l_add_folder_btn, l_offline, l_online, l_date_taken, l_year_rail,
    sec_library_folders, l_rescan, l_remove, l_status_ok, l_status_offline, l_status_indexing,
    l_status_queued, l_status_new, l_no_folders, sec_scanning, skip_hidden, skip_hidden_d,
    sec_lib_storage, thumb_cache, thumb_cache_d, l_clear, gb_n, kw_library_folders, kw_skip_hidden,
    kw_thumb_cache, r_not_folder, r_duplicate, r_nested, r_failed, l_catalog_replaced,
    l_catalog_failed, l_write_failed, l_in_use, dialog_add_folder, l_video_tile, l_photo_tile, l_audio_tile, u_gb, u_mb, u_kb, u_b,
    // media folders, the Music and Videos pages (docs/specs/media-folders.md)
    f_add_these, f_add_this, f_add_other, f_pictures, f_videos, f_music, f_note, v_empty_title, v_empty_body, mu_empty_title, mu_empty_body, mu_songs, mu_all_songs,
    // the floating player (docs/specs/floating-player.md)
    fp_expand, fp_collapse, fp_info, fp_file, fp_folder, fp_length, fp_format, fp_stop, fp_stopped, fp_resume,
    // UX fixes batch 1 (docs/specs/ux-fixes-1.md)
    v_wrap_first, v_wrap_last, v_lock_zoom, loop_ends, loop_ends_d, kw_loop_ends,
    // UX fixes batch 1 (docs/specs/ux-fixes-1.md)
    v_volume_n, v_muted,
    // UX fixes batch 1 (docs/specs/ux-fixes-1.md)
    m_copied,
    // UX fixes batch 1 (docs/specs/ux-fixes-1.md)
    k_v_space, k_v_mouse,
    // right-click menus (docs/specs/context-menus-1.md; the vocabulary of flow 7 §1.2)
    m_open, m_play, m_pause, m_previous, m_next, m_play_next, m_add_to_queue, m_speed, m_audio, m_subtitles, m_actual_size, m_fit, m_full_screen, m_show_folder, m_open_with, m_open_file, m_now_playing, m_info, m_hide_controls, m_remove_queue, m_rescan, m_remove_folder, m_add_folder, m_cut, m_copy, m_copy_image, m_paste, m_select_all, m_remove_title, m_remove_body, m_remove, m_cancel, m_err_no_launcher, m_err_no_app, m_err_open, m_err_folder, m_err_copy, m_dismiss,
}

/// A UI language: its code (settings file), its name in itself (the language list), its
/// direction and its table.
#[derive(Debug)]
pub struct Language {
    pub code: &'static str,
    pub endonym: &'static str,
    pub rtl: bool,
    pub strings: &'static Strings,
}

/// The shell's languages, in the order Settings lists them. Only fully translated ones are
/// listed (`every_language_has_every_string`).
const LANGUAGES_N: usize = 2;

pub static LANGUAGES: [Language; LANGUAGES_N] = [
    Language {
        code: "en",
        endonym: "English",
        rtl: false,
        strings: &en::EN,
    },
    Language {
        code: "ar",
        endonym: "العربية",
        rtl: true,
        strings: &ar::AR,
    },
];

/// A language as an index into [`LANGUAGES`] (the language list's option: the kit dropdown
/// wants `Clone + PartialEq + Display`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lang(usize);

/// Every language, as the language list shows them.
pub static CHOICES: [Lang; LANGUAGES_N] = {
    let mut all = [Lang(0); LANGUAGES_N];
    let mut i = 0;
    while i < LANGUAGES_N {
        all[i] = Lang(i);
        i += 1;
    }
    all
};

impl Lang {
    pub const EN: Lang = Lang(0);

    /// The language of a code ("ar", "ar-SA"); English for one the shell does not have.
    pub fn of(code: &str) -> Lang {
        let base = code.split(['-', '_']).next().unwrap_or_default();
        (LANGUAGES.iter())
            .position(|l| l.code.eq_ignore_ascii_case(base))
            .map_or(Lang::EN, Lang)
    }

    pub fn language(self) -> &'static Language {
        &LANGUAGES[self.0]
    }

    pub fn code(self) -> &'static str {
        self.language().code
    }

    pub fn rtl(self) -> bool {
        self.language().rtl
    }
}

impl std::fmt::Display for Lang {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.language().endonym)
    }
}

thread_local! {
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::EN) };
}

/// Speak `lang` on this thread from now on.
pub fn set(lang: Lang) {
    CURRENT.set(lang);
}

/// The language this thread speaks.
pub fn current() -> Lang {
    CURRENT.get()
}

/// The strings of the current language.
pub fn s() -> &'static Strings {
    current().language().strings
}

/// `template` with each `{}` replaced by the next of `args`.
pub fn fmt(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(template.len() + 8);
    let mut args = args.iter();
    let mut parts = template.split("{}");
    out.push_str(parts.next().unwrap_or_default());
    for part in parts {
        if let Some(a) = args.next() {
            out.push_str(&a.to_string());
        }
        out.push_str(part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIDI: [char; 11] = [
        '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}',
        '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
    ];

    /// Every listed language has every string (none empty, none left in English where English
    /// has words), with the same `{}` values, and no bidi control of its own.
    #[test]
    fn every_language_has_every_string() {
        let en = LANGUAGES[0].strings.all();
        for lang in &LANGUAGES {
            let all = lang.strings.all();
            assert_eq!(all.len(), en.len());
            for ((key, s), (_, e)) in all.iter().zip(&en) {
                assert!(!s.trim().is_empty(), "{}: {key} is empty", lang.code);
                assert_eq!(
                    s.matches("{}").count(),
                    e.matches("{}").count(),
                    "{}: {key} has other values than English",
                    lang.code
                );
                assert!(
                    !s.contains(BIDI),
                    "{}: {key} holds a bidi control",
                    lang.code
                );
                // ("OLED" is the mode's name in Latin letters in every language)
                if lang.rtl && *key != "mode_oled" {
                    assert!(
                        s.chars().any(lucidra_kit::dir::rtl_letter),
                        "{}: {key} is not translated: {s:?}",
                        lang.code
                    );
                }
            }
        }
    }

    /// Every string is used by the shell (a dead string is deleted, not kept).
    #[test]
    fn every_string_is_used() {
        let mut src = String::new();
        for dir in ["src", "src/view"] {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "rs") {
                    src.push_str(&std::fs::read_to_string(&p).unwrap());
                }
            }
        }
        let unused: Vec<_> = (LANGUAGES[0].strings.all().into_iter())
            .map(|(k, _)| k)
            .filter(|k| !src.contains(&format!("s.{k}")) && !src.contains(&format!("s().{k}")))
            .collect();
        assert!(unused.is_empty(), "unused strings: {unused:?}");
    }

    #[test]
    fn codes_pick_a_language_and_unknown_ones_fall_back_to_english() {
        assert_eq!(Lang::of("ar").code(), "ar");
        assert_eq!(Lang::of("ar-SA").code(), "ar");
        assert_eq!(Lang::of("EN_gb").code(), "en");
        assert_eq!(Lang::of("xx").code(), "en");
        assert_eq!(Lang::of("").code(), "en");
        assert!(Lang::of("ar").rtl());
        set(Lang::of("ar"));
        assert_eq!(s().settings, "الإعدادات");
        set(Lang::EN);
        assert_eq!(s().settings, "Settings");
        assert_eq!(fmt("{} themes", &[&9]), "9 themes");
        assert_eq!(Lang::of("ar").to_string(), "العربية");
    }
}
