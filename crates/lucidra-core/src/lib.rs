// SPDX-License-Identifier: GPL-3.0-or-later
//! lucidra-core: domain types, IDs, config, paths, errors, events (PLAN.md §3).

pub mod cover_bytes;
#[cfg(test)]
mod cover_bytes_tests;
pub mod folder_art;
#[cfg(test)]
mod folder_art_tests;
pub mod folders;
pub mod helper;
pub mod paths;
pub mod placement;
pub mod scale;
pub mod settings;
mod settings_oled;
mod settings_recover;
#[cfg(test)]
mod settings_recover_tests;
pub mod zoom;
#[cfg(test)]
mod zoom_tests;

/// The application's name as shown to users.
pub const APP_NAME: &str = "Lucidra";

#[cfg(test)]
mod tests {
    #[test]
    fn name() {
        assert_eq!(super::APP_NAME, "Lucidra");
    }
}
