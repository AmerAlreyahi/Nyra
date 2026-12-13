// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SC-4: the cost of finding and making the covers of 10,000 songs in 500 album folders, one
//! thread (the app runs three): directory reads (one per folder), time per song when the cover
//! has to be made, and when it is read back from the thumbnail cache. Release build:
//! `cargo test --release -p lucidra-library --test song_covers_perf -- --ignored --nocapture`.
use std::time::Instant;

use lucidra_core::folder_art;
use lucidra_library::kind::Kind;
use lucidra_library::thumbs::{self, Made};
use lucidra_media::image::Ticket;
use lucidra_media::image::testing::solid_jpeg;

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_sc_4_ten_thousand_songs_in_five_hundred_folders() {
    let root =
        std::env::temp_dir().join(format!("lucidra-song-covers-perf-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cache = root.join("cache");
    let cover = solid_jpeg(600, 600, [40, 90, 160]);
    let mut songs = Vec::new();
    for a in 0..500 {
        let dir = root.join(format!("album {a}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Folder.jpg"), &cover).unwrap();
        for t in 0..20 {
            let song = dir.join(format!("{t:02}.flac"));
            std::fs::write(&song, b"fLaC no tags here").unwrap();
            songs.push(song);
        }
    }
    let run = |label: &str| {
        let reads = folder_art::shared().reads();
        let t = Instant::now();
        for (i, song) in songs.iter().enumerate() {
            let mut id = [3u8; 32];
            id[..8].copy_from_slice(&(i as u64).to_le_bytes());
            let m = thumbs::load_or_make(
                &cache,
                &id,
                song,
                Kind::Audio,
                &Ticket::new(),
                |_| {},
                &lucidra_library::frames::none,
            );
            assert!(matches!(m, Made::Picture(_)));
        }
        let ms = t.elapsed().as_secs_f64() * 1e3;
        eprintln!(
            "{label}: {} songs, {ms:.0} ms ({:.3} ms a song), {} directory reads",
            songs.len(),
            ms / songs.len() as f64,
            folder_art::shared().reads() - reads
        );
    };
    run("covers made (embedded probe, folder art, decode, write)");
    run("covers read back from the thumbnail cache");
    let _ = std::fs::remove_dir_all(&root);
}
