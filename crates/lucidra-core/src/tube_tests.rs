// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

const V: &str = "DEu5EJ18wP8";

fn is(link: &str, video: Option<&str>, list: Option<&str>, at: Option<u32>) {
    let want = Page {
        video: video.map(Into::into),
        list: list.map(Into::into),
        at,
    };
    assert_eq!(page(link), Some(want), "{link}");
}

/// AC-YT-1, AC-YT-2, AC-YT-3: every way YouTube writes a video or a playlist.
#[test]
fn ac_yt_1_links_people_paste() {
    is(
        "https://youtu.be/DEu5EJ18wP8?si=Kq3hhl1M6kyAJEc8",
        Some(V),
        None,
        None,
    );
    is(
        "https://www.youtube.com/watch?v=DEu5EJ18wP8&t=1m30s",
        Some(V),
        None,
        Some(90),
    );
    is("https://youtu.be/DEu5EJ18wP8?t=75", Some(V), None, Some(75));
    is(
        "https://m.YouTube.com/watch?app=x&v=DEu5EJ18wP8#t=5",
        Some(V),
        None,
        Some(5),
    );
    is(
        "https://youtube.com/shorts/DEu5EJ18wP8",
        Some(V),
        None,
        None,
    );
    is(
        "https://www.youtube.com/live/DEu5EJ18wP8?si=x",
        Some(V),
        None,
        None,
    );
    is(
        "https://www.youtube-nocookie.com/embed/DEu5EJ18wP8?start=9",
        Some(V),
        None,
        Some(9),
    );
    is(
        "https://music.youtube.com/watch?v=DEu5EJ18wP8&list=PLab",
        Some(V),
        Some("PLab"),
        None,
    );
    is(
        "https://www.youtube.com/playlist?list=PLab-_9&si=x",
        None,
        Some("PLab-_9"),
        None,
    );
    // (a mix's link names no video: it is in the mix's own id)
    let mix = "https://youtube.com/playlist?list=RDDEu5EJ18wP8&playnext=1&si=x";
    is(mix, Some(V), Some("RDDEu5EJ18wP8"), None);
}

/// AC-YT-1: who shared a link is not in the address Nyra keeps.
#[test]
fn ac_yt_1_the_address_kept_is_plain() {
    let p = page("https://youtu.be/DEu5EJ18wP8?si=secret&t=4").unwrap();
    assert_eq!(p.address(), "https://www.youtube.com/watch?v=DEu5EJ18wP8");
    assert_eq!(page(&p.address()).unwrap().video.as_deref(), Some(V));
    let l = page("https://www.youtube.com/playlist?list=PLab&si=secret").unwrap();
    assert_eq!(l.address(), "https://www.youtube.com/playlist?list=PLab");
    assert_eq!(page(&l.address()), Some(l));
}

/// AC-YT-6, AC-YT-8: a page with neither, and what only looks like an id, are not taken.
#[test]
fn ac_yt_6_other_pages_and_strange_ids() {
    for link in [
        "https://www.youtube.com/",
        "https://www.youtube.com/@name",
        "https://www.youtube.com/results?search_query=x",
        "https://www.youtube.com/watch?v=short",
        "https://www.youtube.com/watch?v=--exec=rm%20-",
        "https://youtu.be/DEu5EJ18w%38",
        "https://www.youtube.com/playlist?list=a;b",
        "https://notyoutube.com/watch?v=DEu5EJ18wP8",
        "https://youtube.com@a.org/watch?v=DEu5EJ18wP8",
        "https://youtube.com.a.org/watch?v=DEu5EJ18wP8",
    ] {
        assert_eq!(page(link), None, "{link}");
    }
    is(
        "https://youtu.be/DEu5EJ18wP8?t=99999999999h",
        Some(V),
        None,
        None,
    );
}
