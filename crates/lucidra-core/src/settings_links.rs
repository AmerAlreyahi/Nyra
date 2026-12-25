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

/// The address is no address, or may let in whoever has it: a name and a password, a key, a signature. Not sure is a
/// yes: what is asked for in it has to be known as harmless, by its name and its size.
fn has_secret(address: &str) -> bool {
    const HARMLESS: [&str; 14] = [
        "t", "start", "end", "quality", "q", "res", "bitrate", "format", "lang", "hl", "v", "list",
        "channel", "autoplay",
    ];
    let rest = address.split_once("://").map_or("", |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || host.contains('@') {
        return true;
    }
    if crate::tube::is_youtube(address) {
        return false;
    }
    let (path, asked) = rest.split_at(rest.find(['?', '#']).unwrap_or(rest.len()));
    let harmless = |part: &str| {
        let (name, value) = part.split_once('=').unwrap_or((part, ""));
        HARMLESS.contains(&&*name.to_ascii_lowercase()) && value.len() <= 16
    };
    let mut asked = asked.split(['?', '#', '&', ';']).filter(|p| !p.is_empty());
    let parts: Vec<&str> = path.split('/').skip(1).filter(|p| !p.is_empty()).collect();
    // (a key in the path: a long run of letters and figures, or "name=value")
    let key = |p: &str| {
        let run = p
            .split(|c: char| !c.is_ascii_alphanumeric())
            .max_by_key(|r| r.len())
            .unwrap_or_default();
        let both =
            run.bytes().any(|b| b.is_ascii_digit()) && run.bytes().any(|b| b.is_ascii_alphabetic());
        p.contains(['=', ';', '%']) || (run.len() >= 16 && both) || run.len() >= 32
    };
    // (television by subscription: ".../name/password/1234.ts", "/live/name/password/...")
    let number = |p: &str| {
        let stem = p.split('.').next().unwrap_or_default();
        !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit())
    };
    // (a day's folder is no name and password: "/2024/05/01.mp4")
    let between =
        |p: &str, from: u32, to: u32| p.parse().is_ok_and(|n: u32| (from..=to).contains(&n));
    let month = |y: &str, m: &str| between(y, 1900, 2100) && between(m, 1, 12);
    let dated = match parts[..] {
        [y, m, _] => month(y, m),
        [y, m, d, _] => month(y, m) && between(d, 1, 31),
        _ => false,
    };
    let numbered = !dated && parts.iter().skip(2).any(|p| number(p));
    let kind =
        |p: &&&str| ["live", "movie", "series", "timeshift"].contains(&&*p.to_ascii_lowercase());
    let subscribed = (parts.iter())
        .position(|p| kind(&p))
        .is_some_and(|i| parts.len() - i > 2);
    asked.any(|p| !harmless(p)) || parts.iter().any(|p| key(p)) || numbered || subscribed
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
