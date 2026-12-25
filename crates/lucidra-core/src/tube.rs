// SPDX-License-Identifier: GPL-3.0-or-later
//! YouTube's links (docs/specs/youtube.md): which video or playlist one means, and the plain address Nyra keeps
//! for it (nothing of who shared it stays in it).
use std::path::Path;

use crate::film::link_host;

/// What a YouTube link leads to: a video, a playlist, or a video in one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    pub video: Option<String>,
    pub list: Option<String>,
    /// Where the link says to start (s).
    pub at: Option<u32>,
}

impl Page {
    /// The address the Player opens: the video's, else the playlist's.
    pub fn address(&self) -> String {
        match (&self.video, &self.list) {
            (Some(v), _) => video(v),
            (None, Some(l)) => format!("https://www.youtube.com/playlist?list={l}"),
            (None, None) => String::new(),
        }
    }
}

/// The plain address of the video `id`.
pub fn video(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// The link is on YouTube, whatever it leads to.
pub fn is_youtube(link: &str) -> bool {
    let host = link_host(link).to_ascii_lowercase();
    let host = host.split(':').next().unwrap_or_default();
    ["youtube.com", "youtu.be", "youtube-nocookie.com"]
        .iter()
        .any(|site| {
            host.strip_suffix(site)
                .is_some_and(|h| h.is_empty() || h.ends_with('.'))
        })
}

/// An id as YouTube makes them: it becomes a part of an address and of a command, so nothing else passes.
fn id(s: &str, len: std::ops::RangeInclusive<usize>) -> Option<String> {
    let plain = |c: u8| c.is_ascii_alphanumeric() || c == b'-' || c == b'_';
    (len.contains(&s.len()) && s.bytes().all(plain)).then(|| s.to_string())
}

fn video_id(s: &str) -> Option<String> {
    id(s, 11..=11)
}

/// "90", "90s", "1h2m3s".
fn seconds(t: &str) -> Option<u32> {
    let (mut all, mut n) = (0u32, None::<u32>);
    for c in t.chars() {
        let unit = match c {
            '0'..='9' => {
                let digit = c as u32 - '0' as u32;
                n = Some(n.unwrap_or(0).checked_mul(10)?.checked_add(digit)?);
                continue;
            }
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        all = all.checked_add(n.take()?.checked_mul(unit)?)?;
    }
    all.checked_add(n.unwrap_or(0))
}

/// What `link` leads to; `None`: not YouTube's, or a page of it with neither (a channel, a search).
pub fn page(link: &str) -> Option<Page> {
    if !is_youtube(link) {
        return None;
    }
    let (_, rest) = link.split_once("://")?;
    let (rest, tail) = rest.split_once('#').unwrap_or((rest, ""));
    let (place, asked) = rest.split_once('?').unwrap_or((rest, ""));
    let mut parts = place.split('/').skip(1).filter(|p| !p.is_empty());
    let asks = |name: &str| {
        (asked.split('&').chain(tail.split('&')))
            .filter_map(|p| p.split_once('='))
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v)
    };
    let host = link_host(link).to_ascii_lowercase();
    let short = host
        .split(':')
        .next()
        .is_some_and(|h| h.ends_with("youtu.be"));
    let first = parts.next().unwrap_or_default();
    let of_list = || asks("list").and_then(|l| id(l, 2..=80));
    let (video, list) = match first {
        _ if short => (video_id(first), of_list()),
        "watch" => (asks("v").and_then(video_id), of_list()),
        "playlist" => (None, of_list()),
        "shorts" | "live" | "embed" | "v" => (parts.next().and_then(video_id), of_list()),
        _ => (None, None),
    };
    // a mix is a list only beside its video, whose id is in its own
    let video = video.or_else(|| video_id(list.as_deref()?.strip_prefix("RD")?));
    (video.is_some() || list.is_some()).then(|| Page {
        video,
        list,
        at: asks("t").or_else(|| asks("start")).and_then(seconds),
    })
}

/// [`page`] of a path the Player holds.
pub fn of(path: &Path) -> Option<Page> {
    page(path.to_str()?)
}

#[cfg(test)]
#[path = "tube_tests.rs"]
mod tests;
