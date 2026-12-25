// SPDX-License-Identifier: GPL-3.0-or-later
//! The links the user opened (`[[video.links]]`, docs/specs/links.md): on this computer only, and only while Settings ›
//! Player › Remember links is on.
use serde::{Deserialize, Deserializer, Serialize};

use crate::settings::Video;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Opened {
    pub address: String,
    pub title: String,
    /// How long it is (s); 0: it is live, or did not say.
    pub secs: u32,
    /// The day it was last opened (days since 1970-01-01).
    pub day: i64,
    /// The user keeps it: it does not make room for newer ones.
    pub kept: bool,
}

impl Video {
    /// The most links remembered besides those kept, and the most kept.
    pub const MAX_LINKS: usize = 24;
    pub const MAX_KEPT: usize = 200;

    /// A link plays: it is the first of the list. One with a name or a password in it is never written down.
    pub fn opened(&mut self, link: Opened) {
        if !self.keep_links || has_secret(&link.address) {
            return;
        }
        let kept = self
            .links
            .iter()
            .any(|l| l.address == link.address && l.kept);
        self.links.retain(|l| l.address != link.address);
        self.links.insert(0, Opened { kept, ..link });
        self.trim_links();
    }

    fn trim_links(&mut self) {
        let (mut kept, mut others) = (0, 0);
        self.links.retain(|l| {
            let (n, most) = match l.kept {
                true => (&mut kept, Self::MAX_KEPT),
                false => (&mut others, Self::MAX_LINKS),
            };
            *n += 1;
            *n <= most
        });
    }
}

/// The address is no address, or lets in whoever has it: a name and a password, a key, a signature.
fn has_secret(address: &str) -> bool {
    let rest = address.split_once("://").map_or("", |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || host.contains('@') {
        return true;
    }
    let (path, asked) = rest.split_at(rest.find(['?', '#']).unwrap_or(rest.len()));
    let secret = |part: &str| {
        let name = part
            .split('=')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        // (whole short names; the long ones wherever they stand: "access_token", "x-amz-signature")
        [
            "key", "sig", "pw", "pwd", "pass", "user", "auth", "hash", "sid", "jwt", "code",
        ]
        .contains(&&*name)
            || [
                "token",
                "secret",
                "passw",
                "signature",
                "credential",
                "username",
                "api_key",
                "apikey",
                "session",
                "policy",
                "hdnts",
            ]
            .iter()
            .any(|s| name.contains(s))
    };
    if !crate::tube::is_youtube(address) && asked.split(['?', '#', '&', ';']).any(secret) {
        return true;
    }
    // (television by subscription: ".../name/password/1234.ts")
    let parts: Vec<&str> = path.split('/').skip(1).collect();
    let number = |p: &str| {
        let stem = p.split('.').next().unwrap_or_default();
        !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit())
    };
    matches!(parts[..], [_, _, last] | [_, _, _, last] if number(last))
}

/// Entries that do not read are left out, and one bad entry never costs the file.
pub(crate) fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Opened>, D::Error> {
    let all = toml::Value::deserialize(d)?;
    let all = all.as_array().cloned().unwrap_or_default().into_iter();
    let mut links: Vec<Opened> = all.filter_map(|v| v.try_into().ok()).collect();
    links.retain(|l| !l.address.is_empty());
    Ok(links)
}

#[cfg(test)]
#[path = "settings_links_tests.rs"]
mod tests;
