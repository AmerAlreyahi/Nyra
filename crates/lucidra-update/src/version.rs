// SPDX-License-Identifier: GPL-3.0-or-later
//! Version compare (`MAJOR.MINOR.PATCH`). A version the feed offers must be a plain release
//! (no `-pre`, no `+build`) and strictly greater than the running one: never a downgrade.

/// `"1.2.3"` as numbers; `None` for anything else (pre-releases included).
pub fn release(v: &str) -> Option<[u64; 3]> {
    let mut it = v.split('.');
    let mut n = [0u64; 3];
    for slot in &mut n {
        let part = it.next()?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    it.next().is_none().then_some(n)
}

/// The running version's numbers; a pre-release or build suffix of our own is ignored.
pub fn running(v: &str) -> Option<[u64; 3]> {
    release(v.split(['-', '+']).next()?)
}

/// `offered` is a plain release strictly newer than `running`.
pub fn is_newer(running_v: &str, offered: &str) -> bool {
    match (running(running_v), release(offered)) {
        (Some(r), Some(o)) => o > r,
        _ => false,
    }
}

#[cfg(test)]
#[path = "version_tests.rs"]
mod tests;
