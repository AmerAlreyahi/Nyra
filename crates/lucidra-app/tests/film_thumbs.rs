// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VT-2 / AC-VT-3: a film's thumbnail through the app's real path: the library's cache and the
//! headless libmpv grab, joined by `film_frames::source`.
//!
//! Runs where libmpv loads; elsewhere it prints a visible `SKIP` line, unless
//! `LUCIDRA_REQUIRE_MPV=1` (CI), where a missing libmpv fails it.
// (the player's test film writer, shared rather than copied)
#[path = "../../lucidra-player/tests/support/mod.rs"]
mod support;

use lucidra_app::film_frames;
use lucidra_library::Kind;
use lucidra_library::thumbs::{self, Made};
use lucidra_media::image::Ticket;

#[test]
fn ac_vt_2_a_film_gets_a_cached_frame_thumbnail_through_the_real_grab() {
    // (the helper process loads libmpv, the app and this test never do: it must start from here)
    lucidra_player::mpv::grab::child::set_executable(
        std::path::PathBuf::from(env!("CARGO_BIN_EXE_lucidra")),
        vec!["--grab-helper".into()],
    );
    let dir = support::temp_dir("film-thumbs");
    let cache = dir.join("cache");
    let film = dir.join("film.y4m");
    // a 12 s film of 16:9 frames, bright enough to be kept at 10 %
    support::y4m_luma(&film, 160, 90, 5, 12.0, |f, x, _| (80 + f + x / 4) as u8);
    let id = [4u8; 32];
    let ticket = Ticket::new();
    let made = thumbs::load_or_make(
        &cache,
        &id,
        &film,
        Kind::Video,
        &ticket,
        |_| {},
        &*film_frames::source(&ticket),
    );
    let Made::Picture(px) = made else {
        // no libmpv for the helper: the visible skip (a failure under LUCIDRA_REQUIRE_MPV=1)
        if std::env::var_os("LUCIDRA_REQUIRE_MPV").is_none_or(|v| v != "1")
            && matches!(made, Made::None)
        {
            eprintln!("SKIP film thumbnail test (no libmpv here)");
            return;
        }
        panic!("no frame: {made:?}")
    };
    assert_eq!((px.width, px.height), (160, 90));
    assert!(thumbs::file(&cache, &id).exists());
    let left = std::fs::read_dir(thumbs::scratch(&cache)).map_or(0, |d| {
        d.flatten()
            .flat_map(|dir| {
                std::fs::read_dir(dir.path())
                    .into_iter()
                    .flatten()
                    .flatten()
            })
            .count()
    });
    assert_eq!(left, 0, "no frame file left behind");
    // asked again (the next session): the cache answers, the film is not opened
    std::fs::remove_file(&film).unwrap();
    let again = thumbs::load_or_make(
        &cache,
        &id,
        &film,
        Kind::Video,
        &ticket,
        |_| {},
        &*film_frames::source(&ticket),
    );
    assert!(matches!(again, Made::Picture(_)));
    let _ = std::fs::remove_dir_all(&dir);
}
