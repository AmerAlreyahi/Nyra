//! The OLED mode's settings migration (AC-OLED-3, spec `docs/specs/oled-mode.md`).

use crate::settings::{Appearance, ThemeMode};

impl Appearance {
    /// A file from before the OLED mode (AC-OLED-3): the pitch-black `midnight` dark theme was the
    /// user's pick of pure black, so with mode Dark or Auto it becomes mode OLED; the dark theme
    /// falls back to Sapphire, for when they switch back to Dark. Under mode Light it is only
    /// the unused dark pick: Sapphire too. Other ids are left as they are (the app falls back
    /// for an unknown one).
    pub(crate) fn migrate_oled(&mut self) {
        // (the removed Obsidian was read as Midnight: pure black; case and spaces do not matter)
        let pure_black =
            |id: &str| matches!(id.trim().to_lowercase().as_str(), "midnight" | "obsidian");
        if pure_black(&self.dark_theme) {
            self.dark_theme = "sapphire".into();
            if matches!(self.mode, ThemeMode::Auto | ThemeMode::Dark) {
                self.mode = ThemeMode::Oled;
            }
        }
        if pure_black(&self.light_theme) {
            self.light_theme = "daylight".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::settings::{Appearance, Settings, ThemeMode, load, save};

    fn temp(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "lucidra-oled-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ))
    }

    /// Loads `text` as a settings file (through `load`, where the migration runs).
    fn loaded(tag: &str, text: &str) -> Appearance {
        let dir = temp(tag);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.toml");
        std::fs::write(&path, text).unwrap();
        let a = load(&path).0.appearance;
        let _ = std::fs::remove_dir_all(dir);
        a
    }

    /// AC-OLED-3: `mode = "system"` loads as Auto (and is written back as `auto`); the four modes
    /// round-trip; an unknown mode falls back to Auto alone.
    #[test]
    fn ac_oled_3_system_loads_as_auto_and_modes_round_trip() {
        let a = loaded(
            "oled-auto",
            "[appearance]\nmode = \"system\"\ndark_theme = \"emerald\"\n",
        );
        assert_eq!(a.mode, ThemeMode::Auto);
        assert_eq!(a.dark_theme, "emerald");
        for (mode, word) in [
            (ThemeMode::Auto, "auto"),
            (ThemeMode::Light, "light"),
            (ThemeMode::Dark, "dark"),
            (ThemeMode::Oled, "oled"),
        ] {
            let mut s = Settings::default();
            s.appearance.mode = mode;
            let text = toml::to_string(&s).unwrap();
            assert!(text.contains(&format!("mode = \"{word}\"")), "{text}");
            assert_eq!(
                toml::from_str::<Settings>(&text).unwrap().appearance.mode,
                mode
            );
        }
        let a = loaded(
            "oled-junk",
            "[appearance]\nmode = \"neon\"\nlight_theme = \"sandstone\"\n",
        );
        assert_eq!(
            (a.mode, a.light_theme.as_str()),
            (ThemeMode::Auto, "sandstone")
        );
    }

    /// AC-OLED-3: a saved `dark_theme = "midnight"` with mode Dark or System loads as mode OLED,
    /// and the dark theme falls back to Sapphire for when they switch back to Dark.
    #[test]
    fn ac_oled_3_midnight_with_dark_or_system_becomes_the_oled_mode() {
        for mode in ["dark", "system", "auto"] {
            let a = loaded(
                "oled-mig",
                &format!(
                    "[appearance]\nmode = \"{mode}\"\ndark_theme = \"midnight\"\nlight_theme = \"sandstone\"\n"
                ),
            );
            assert_eq!(a.mode, ThemeMode::Oled, "{mode}");
            assert_eq!(a.dark_theme, "sapphire", "{mode}");
            assert_eq!(a.light_theme, "sandstone", "{mode}: untouched");
        }
        // no mode written at all: the default is Auto, so it migrates too
        let a = loaded(
            "oled-mig-default",
            "[appearance]\ndark_theme = \"midnight\"\n",
        );
        assert_eq!(
            (a.mode, a.dark_theme.as_str()),
            (ThemeMode::Oled, "sapphire")
        );
        // the removed Obsidian was read as Midnight: pure black stays pure black
        let a = loaded(
            "oled-mig-obsidian",
            "[appearance]\nmode = \"dark\"\ndark_theme = \"obsidian\"\n",
        );
        assert_eq!(a.mode, ThemeMode::Oled);
    }

    /// AC-OLED-3: under mode Light the dark pick is unused, so no mode changes, but it still falls
    /// back to Sapphire; a Midnight in the light slot (it was never light) falls back to Daylight.
    #[test]
    fn ac_oled_3_midnight_under_light_keeps_light_and_falls_back() {
        let a = loaded(
            "oled-mig-light",
            "[appearance]\nmode = \"light\"\ndark_theme = \"midnight\"\nlight_theme = \"midnight\"\n",
        );
        assert_eq!(a.mode, ThemeMode::Light);
        assert_eq!(
            (a.dark_theme.as_str(), a.light_theme.as_str()),
            ("sapphire", "daylight")
        );
    }

    /// Review B9: `Midnight`, `MIDNIGHT` and ` midnight ` migrate like `midnight`.
    #[test]
    fn b9_midnight_matches_without_case_or_spaces() {
        for id in ["Midnight", "MIDNIGHT", " midnight ", "obsidian", "Obsidian"] {
            let a = loaded(
                "oled-b9",
                &format!("[appearance]\nmode = \"dark\"\ndark_theme = \"{id}\"\n"),
            );
            assert_eq!(
                (a.mode, a.dark_theme.as_str()),
                (ThemeMode::Oled, "sapphire"),
                "{id:?}"
            );
        }
    }

    /// Review B8: a junk theme id of any length is not kept (and so not written back on every
    /// save); a real id is.
    #[test]
    fn b8_an_over_long_theme_id_reads_as_empty() {
        let junk = "x".repeat(5_000);
        let a = loaded(
            "oled-b8",
            &format!("[appearance]\ndark_theme = \"{junk}\"\nlight_theme = \"sandstone\"\n"),
        );
        assert_eq!(a.dark_theme, "");
        assert_eq!(a.light_theme, "sandstone");
    }

    /// AC-OLED-3: the other values keep today's fallbacks: an unknown dark theme stays as it is
    /// (the app falls back to Sapphire), mode Oled with a dark theme of its own is left alone, and
    /// the migrated file is written back without Midnight.
    #[test]
    fn ac_oled_3_other_values_keep_their_fallbacks_and_the_file_is_rewritten() {
        let a = loaded(
            "oled-keep",
            "[appearance]\nmode = \"dark\"\ndark_theme = \"neon\"\n",
        );
        assert_eq!((a.mode, a.dark_theme.as_str()), (ThemeMode::Dark, "neon"));
        let a = loaded(
            "oled-keep2",
            "[appearance]\nmode = \"oled\"\ndark_theme = \"rose\"\n",
        );
        assert_eq!((a.mode, a.dark_theme.as_str()), (ThemeMode::Oled, "rose"));
        let dir = temp("oled-rewrite");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.toml");
        std::fs::write(
            &path,
            "[appearance]\nmode = \"system\"\ndark_theme = \"midnight\"\n",
        )
        .unwrap();
        let (s, _) = load(&path);
        save(&path, &s).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("mode = \"oled\"") && !text.contains("midnight"),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
