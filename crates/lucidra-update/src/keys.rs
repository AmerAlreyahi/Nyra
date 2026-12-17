// SPDX-License-Identifier: GPL-3.0-or-later
//! The public keys every update must be signed with (ADR 0026 §4): the active one and a spare
//! (so a leaked or lost key can be rotated by a release signed with the other).
use minisign_verify::PublicKey;

/// ponytail: PLACEHOLDER keys. Two throw-away pairs whose secret halves were deleted, so today
/// nothing can verify against them and nothing can install. The owner generates the two real pairs
/// (`minisign -G`, ADR 0026 "Owner actions" 1) and the real PUBLIC keys replace these two lines.
pub const PUBLIC_KEYS: [&str; 2] = [
    "RWRLqVzR4oTzUwty+LwZ0PCqqUJ4ZT7+gazDAzNUiituvgEUEIpLuba8",
    "RWTDNs83W1q8buwQjKpRRI3xW0diT+Ggmufa1u2CGA/L4zpNvgvMd/AQ",
];

/// The built-in keys, parsed.
pub fn builtin() -> Vec<PublicKey> {
    PUBLIC_KEYS
        .iter()
        .filter_map(|k| PublicKey::from_base64(k).ok())
        .collect()
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
