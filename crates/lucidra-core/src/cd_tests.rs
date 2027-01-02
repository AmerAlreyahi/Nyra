// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn track(number: u8, start: u32, audio: bool) -> Track {
    Track {
        number,
        start,
        audio,
    }
}

/// AC-CD-1: the songs of a disc and their lengths come from its table.
#[test]
fn ac_cd_1_the_songs_of_a_disc() {
    let toc = Toc::of(
        vec![
            track(1, 0, true),
            track(2, 7500, true),
            track(3, 22_575, true),
        ],
        30_075,
    )
    .unwrap();
    let songs: Vec<_> = toc.songs().map(|s| (s.number, s.start, s.secs())).collect();
    assert_eq!(songs, [(1, 0, 100.0), (2, 7500, 201.0), (3, 22_575, 100.0)]);
    assert_eq!(toc.secs(), 401.0);
    assert_eq!(toc.song(4), None);
}

/// AC-CD-1: an enhanced disc's files are no song, and its last song ends where the songs do.
#[test]
fn ac_cd_1_files_on_a_disc_are_no_songs() {
    let toc = Toc::of(
        vec![
            track(1, 0, true),
            track(2, 7500, true),
            track(3, 40_000, false),
        ],
        90_000,
    )
    .unwrap();
    assert_eq!((toc.tracks.len(), toc.end), (2, 28_600));
    // (an old game's disc: the files first)
    let game = Toc::of(vec![track(1, 0, false), track(2, 7500, true)], 9000).unwrap();
    assert_eq!(game.songs().map(|s| s.number).collect::<Vec<_>>(), [2]);
}

#[test]
fn ac_cd_1_a_table_of_nonsense_is_no_disc() {
    for (tracks, end) in [
        (vec![], 100),
        (vec![track(1, 0, false)], 100),
        (vec![track(1, 0, true)], 0),
        (vec![track(1, 50, true), track(2, 10, true)], 100),
        (vec![track(1, 0, true), track(5, 10, true)], 100),
        (vec![track(1, 0, true), track(2, 500, false)], 600),
        (vec![track(255, 0, true), track(0, 10, true)], 100),
    ] {
        assert_eq!(Toc::of(tracks.clone(), end), None, "{tracks:?}");
    }
}

#[test]
fn ac_cd_2_a_path_says_its_disc_and_song() {
    let at = path("I5l9cCSFccLKFEKS.7wqSZAorPU-", 7);
    assert_eq!(parse(&at), Some(("I5l9cCSFccLKFEKS.7wqSZAorPU-", 7)));
    assert!(is_cd(&at) && !crate::remote::is_remote(&at) && crate::is_given(&at));
    for other in [
        "cdda:",
        "cdda:/x",
        "cdda:/x/y",
        "cdda:/x/1/2",
        "/cdda:/x/01",
    ] {
        assert_eq!(parse(Path::new(other)), None, "{other}");
    }
}

/// CD-Text packs of one kind, as a drive gives them.
fn packs(kind: u8, parts: &[&[u8]]) -> Vec<u8> {
    let text: Vec<u8> = parts
        .iter()
        .flat_map(|p| p.iter().copied().chain([0]))
        .collect();
    let mut out = Vec::new();
    for (i, piece) in text.chunks(12).enumerate() {
        // (the song a pack begins in)
        let begins = text[..i * 12].iter().filter(|b| **b == 0).count() as u8;
        let mut pack = [0; PACK];
        pack[..4].copy_from_slice(&[kind, begins, i as u8, 0]);
        pack[4..4 + piece.len()].copy_from_slice(piece);
        out.extend_from_slice(&pack);
    }
    out
}

/// AC-CD-5: the names a disc carries itself.
#[test]
fn ac_cd_5_the_names_on_the_disc() {
    let mut text = packs(0x80, &[b"Shoreline", b"Salt and light", b"Caf\xe9", b"\t"]);
    text.extend(packs(0x81, &[b"Mira Sol", b"Mira Sol", b"", b"Amal"]));
    // (another language's, and a pack of something else)
    let mut other = packs(0x80, &[b"Ufer"]);
    other[3] = 0x10;
    text.extend(other);
    text.extend(packs(0x86, &[b"CAT-001"]));
    let names = cd_text(&text).unwrap();
    let name = |title: &str, artist: &str| Name {
        title: title.into(),
        artist: artist.into(),
    };
    assert_eq!(names.disc, name("Shoreline", "Mira Sol"));
    assert_eq!(
        names.songs.into_iter().collect::<Vec<_>>(),
        [
            (1, name("Salt and light", "Mira Sol")),
            (2, name("Café", "")),
            (3, name("Café", "Amal"))
        ]
    );
}

#[test]
fn ac_cd_5_text_that_says_nothing_is_none() {
    assert_eq!(cd_text(&[]), None);
    assert_eq!(cd_text(&packs(0x80, &[b"", b"", b""])), None);
    assert_eq!(cd_text(&packs(0x81, &[b"Only who"])), None);
    assert_eq!(cd_text(&[0xff; 180]), None);
    // (letters this does not know)
    let mut japanese = packs(0x80, &[b"\x83\x41"]);
    japanese.extend(packs(0x8F, &[&[0x80, 1, 2]]));
    assert_eq!(cd_text(&japanese), None);
}

/// AC-CD-7: what was found is there the next time, and a broken file is put aside.
#[test]
fn ac_cd_7_found_names_are_kept() {
    let dir = std::env::temp_dir().join(format!("nyra-cds-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cds.toml");
    let names = cd_text(&packs(0x80, &[b"Shoreline", b"Salt and light"])).unwrap();
    let mut all = Found::load(&file);
    all.set("one", names.clone());
    all.set("two", Names::default());
    all.set("one", names.clone());
    all.save(&file).unwrap();
    let back = Found::load(&file);
    assert_eq!(
        (back.of("one"), back.of("two"), back.of("x")),
        (Some(names), None, None)
    );
    assert_eq!(back.disc.len(), 2);
    std::fs::write(&file, "disc = 4").unwrap();
    assert_eq!(Found::load(&file), Found::default());
    assert!(dir.join("cds.toml.corrupt").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
