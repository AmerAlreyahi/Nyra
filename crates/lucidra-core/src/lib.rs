// SPDX-License-Identifier: GPL-3.0-or-later
//! lucidra-core: domain types, IDs, config, paths, errors, events (PLAN.md §3).

pub mod bookmarks;
pub mod cd;
pub mod cover_bytes;
#[cfg(test)]
mod cover_bytes_tests;
pub mod film;
pub mod film_file;
pub mod folder_art;
#[cfg(test)]
mod folder_art_tests;
pub mod folder_order;
pub mod folders;
pub mod helper;
pub mod loader;
pub mod migrate;
pub mod mp4;
pub mod music_view;
pub mod paths;
pub mod placement;
pub mod remote;
pub mod scale;
pub mod settings;
mod settings_guide;
pub mod settings_links;
mod settings_oled;
mod settings_recover;
#[cfg(test)]
mod settings_recover_tests;
pub mod settings_servers;
pub mod settings_v02;
pub mod sorting;
pub mod track_lang;
pub mod tube;
pub mod zoom;
#[cfg(test)]
mod zoom_tests;

/// The application's name as shown to users.
pub const APP_NAME: &str = "Nyra";

/// Whether the app itself reads what is at `path` for the player: a server's item, a song on a CD.
pub fn is_given(path: &std::path::Path) -> bool {
    remote::is_remote(path) || cd::is_cd(path)
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
