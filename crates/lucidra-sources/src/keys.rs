// SPDX-License-Identifier: GPL-3.0-or-later
//! The servers' keys, in the system's keyring and nowhere else (AC-IMM-3). Blocking: never on the window's
//! thread (the system may ask its user to unlock it).
const SERVICE: &str = "Nyra";

/// The keyring could not do it (its words; never the key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoKeyring(pub String);

fn entry(base: &str) -> Result<keyring::Entry, NoKeyring> {
    keyring::Entry::new(SERVICE, base).map_err(|e| NoKeyring(e.to_string()))
}

pub fn save(base: &str, key: &str) -> Result<(), NoKeyring> {
    (entry(base)?.set_password(key)).map_err(|e| NoKeyring(e.to_string()))
}

pub fn load(base: &str) -> Result<String, NoKeyring> {
    (entry(base)?.get_password()).map_err(|e| NoKeyring(e.to_string()))
}

/// Gone, or was never there.
pub fn forget(base: &str) {
    if let Ok(entry) = entry(base) {
        let _ = entry.delete_credential();
    }
}
