// SPDX-License-Identifier: GPL-3.0-or-later
//! The short git hash this build was made from (`unknown` outside a checkout), in every helper
//! process's hello (`lucidra_core::helper`), so an app never talks to a helper left over from another
//! build.

/// See the crate docs.
pub const BUILD_ID: &str = env!("LUCIDRA_BUILD_ID");

#[cfg(test)]
mod tests {
    #[test]
    fn the_hash_is_stamped() {
        assert!(!super::BUILD_ID.is_empty());
    }
}
