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

/// The tests' keyring: theirs alone, never the computer's.
#[cfg(any(test, feature = "testing"))]
static PRETEND: std::sync::Mutex<Option<std::collections::HashMap<String, String>>> =
    std::sync::Mutex::new(None);

/// From here on, and for this process, keys are kept in memory.
#[cfg(any(test, feature = "testing"))]
pub fn pretend() {
    PRETEND.lock().unwrap().get_or_insert_default();
}

#[cfg(any(test, feature = "testing"))]
fn pretending<T>(f: impl FnOnce(&mut std::collections::HashMap<String, String>) -> T) -> Option<T> {
    PRETEND.lock().unwrap().as_mut().map(f)
}

pub fn save(base: &str, key: &str) -> Result<(), NoKeyring> {
    #[cfg(any(test, feature = "testing"))]
    if pretending(|k| k.insert(base.into(), key.into())).is_some() {
        return Ok(());
    }
    (entry(base)?.set_password(key)).map_err(|e| NoKeyring(e.to_string()))
}

pub fn load(base: &str) -> Result<String, NoKeyring> {
    #[cfg(any(test, feature = "testing"))]
    if let Some(k) = pretending(|k| k.get(base).cloned()) {
        return k.ok_or_else(|| NoKeyring("none".into()));
    }
    (entry(base)?.get_password()).map_err(|e| NoKeyring(e.to_string()))
}

/// `Ok`: it is gone, or was never there. Anything else is told: a key the user thinks is removed must be.
pub fn forget(base: &str) -> Result<(), NoKeyring> {
    #[cfg(any(test, feature = "testing"))]
    if pretending(|k| k.remove(base)).is_some() {
        return Ok(());
    }
    match entry(base)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(NoKeyring(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    /// Against this computer's own keyring, by hand (`--ignored`): a key goes in, comes out and is gone.
    #[test]
    #[ignore = "writes to the system's keyring"]
    fn ac_imm_3_the_systems_keyring_keeps_and_forgets_a_key() {
        let at = "https://nyra.test 0123456789";
        super::save(at, "a-key").unwrap();
        assert_eq!(super::load(at).as_deref(), Ok("a-key"));
        super::save(at, "another").unwrap();
        assert_eq!(super::load(at).as_deref(), Ok("another"));
        super::forget(at).unwrap();
        assert!(super::load(at).is_err());
        super::forget(at).unwrap();
    }
}
