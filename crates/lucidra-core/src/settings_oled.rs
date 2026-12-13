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
#[path = "settings_oled_tests.rs"]
mod tests;
