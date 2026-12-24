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

/// `Ok`: it is gone, or was never there. Anything else is told: a key the user thinks is removed must be.
pub fn forget(base: &str) -> Result<(), NoKeyring> {
    match entry(base)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(NoKeyring(e.to_string())),
    }
}
