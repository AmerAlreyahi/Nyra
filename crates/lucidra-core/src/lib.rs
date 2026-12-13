// SPDX-License-Identifier: GPL-3.0-or-later
//! lucidra-core: domain types, IDs, config, paths, errors, events (PLAN.md §3).

pub mod folders;
pub mod paths;
pub mod placement;
pub mod scale;
pub mod settings;
mod settings_oled;

/// The application's name as shown to users.
pub const APP_NAME: &str = "Lucidra";

#[cfg(test)]
mod tests {
    #[test]
    fn name() {
        assert_eq!(super::APP_NAME, "Lucidra");
    }
}
