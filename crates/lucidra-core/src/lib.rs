// SPDX-License-Identifier: GPL-3.0-or-later
//! lucidra-core: domain types, IDs, config, paths, errors, events (PLAN.md §3).

/// The application's name as shown to users.
pub const APP_NAME: &str = "Lucidra";

#[cfg(test)]
mod tests {
    #[test]
    fn name() {
        assert_eq!(super::APP_NAME, "Lucidra");
    }
}
