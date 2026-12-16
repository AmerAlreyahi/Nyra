// SPDX-License-Identifier: GPL-3.0-or-later
//! Played history, the clock, the seed and the queue summary.

use super::*;

/// `t` as Recently played keeps it, played at `at` (s since 1970, UTC). `None`: its path is
/// not UTF-8 text.
// ponytail: a non-UTF-8 Linux file name is not remembered (as the queue's); store bytes once the
// music library's catalog keeps what was played.
pub(super) fn played(t: &Track, at: i64) -> Option<settings::Played> {
    let art = t.tags.as_ref().and_then(|g| g.art.as_ref());
    Some(settings::Played {
        path: t.path.to_str()?.to_string(),
        title: t.title.clone(),
        artist: t.artist().map(String::from),
        at,
        cover: art.and_then(|a| a.source().to_str()).map(String::from),
        embedded: matches!(art, Some(Art::Embedded(_))),
        cover_key: t.art_key().map(String::from),
    })
}

/// Now, in seconds since 1970 (UTC).
pub(super) fn now_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// A shuffle seed from the clock.
pub(super) fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

/// `Album · N tracks · M min` (the queue card's header; the album is the current track's,
/// left out when unknown).
pub fn summary(q: &Queue<Track>, s: &crate::i18n::Strings) -> String {
    let n = q.len();
    let secs: f64 = q.items().iter().filter_map(Track::seconds).sum();
    let mins = (secs / 60.0) as u64; // whole minutes, as the design counts
    let (hours_minutes, minutes) = (s.hours_minutes, s.minutes);
    let length = match mins >= 60 {
        true => hours_minutes
            .replacen("{}", &(mins / 60).to_string(), 1)
            .replacen("{}", &(mins % 60).to_string(), 1),
        false => minutes.replacen("{}", &mins.to_string(), 1),
    };
    let tracks = match n {
        1 => s.tracks_one,
        _ => s.tracks_many,
    };
    let count = tracks.replacen("{}", &n.to_string(), 1);
    match q.current_item().and_then(Track::album) {
        Some(album) => format!("{album} · {count} · {length}"),
        None => format!("{count} · {length}"),
    }
}
