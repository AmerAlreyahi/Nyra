// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/song-covers.md: a song's library thumbnail is its embedded cover, else its folder's
//! picture (AC-SC-1, AC-SC-2), else nothing, once (AC-SC-3); one directory read per folder
//! (AC-SC-4); hostile covers and folders (AC-SC-5).
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{Tag, TagType};
use lucidra_core::folder_art;
use lucidra_library::kind::Kind;
use lucidra_library::thumbs::{self, Made};
use lucidra_media::image::Ticket;
use lucidra_media::image::testing::{encode, solid_jpeg};

/// Tests that count directory reads share one counter: one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-song-covers-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A silent 16-bit mono WAV, `n` samples.
fn wav(path: &Path, n: u32) {
    let data = n * 2;
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend([1, 0, 1, 0]);
    b.extend(44_100u32.to_le_bytes());
    b.extend(88_200u32.to_le_bytes());
    b.extend([2, 0, 16, 0]);
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    b.extend(vec![0u8; data as usize]);
    std::fs::write(path, b).unwrap();
}

/// A song with a picture inside it.
fn song_with_cover(path: &Path, rgb: [u8; 3]) {
    let px: Vec<u8> = (0..64 * 64)
        .flat_map(|_| [rgb[0], rgb[1], rgb[2], 255])
        .collect();
    song_with_picture(
        path,
        encode(&px, 64, 64, image::ImageFormat::Png),
        MimeType::Png,
    );
}

/// A song with `bytes` as its front cover, whatever they are.
fn song_with_picture(path: &Path, bytes: Vec<u8>, mime: MimeType) {
    wav(path, 4410);
    let mut file = lofty::read_from_path(path).unwrap();
    let mut tag = Tag::new(TagType::Id3v2);
    tag.push_picture(Picture::new_unchecked(
        PictureType::CoverFront,
        Some(mime),
        None,
        bytes,
    ));
    file.insert_tag(tag);
    file.save_to_path(path, WriteOptions::default()).unwrap();
}

fn make(cache: &Path, id: u8, song: &Path) -> Made {
    thumbs::load_or_make(
        cache,
        &[id; 32],
        song,
        Kind::Audio,
        &Ticket::new(),
        |_| {},
        &lucidra_library::frames::none,
    )
}

fn colour(m: &Made) -> Option<[u8; 3]> {
    match m {
        Made::Picture(p) => Some([p.pixels[0], p.pixels[1], p.pixels[2]]),
        _ => None,
    }
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 6)
}

/// AC-SC-1: the embedded cover is the song's thumbnail, and it is cached (the second ask reads
/// the cache, not the song).
#[test]
fn ac_sc_1_an_embedded_cover_is_the_songs_thumbnail_and_is_cached() {
    let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let d = temp("embedded");
    let song = d.join("a.wav");
    song_with_cover(&song, [200, 40, 40]);
    let cache = d.join("cache");
    let first = make(&cache, 1, &song);
    assert!(
        near(colour(&first).expect("a picture"), [200, 40, 40]),
        "{first:?}"
    );
    assert!(thumbs::file(&cache, &[1; 32]).exists());
    std::fs::remove_file(&song).unwrap();
    assert!(matches!(make(&cache, 1, &song), Made::Picture(_)));
    let _ = std::fs::remove_dir_all(&d);
}

/// AC-SC-2: no embedded cover: the folder's `cover.jpg`; an embedded one wins over it.
#[test]
fn ac_sc_2_a_song_without_a_cover_uses_its_folders_picture() {
    let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let d = temp("folder");
    let cache = d.join("cache");
    let (plain, tagged) = (d.join("plain.wav"), d.join("tagged.wav"));
    wav(&plain, 4410);
    song_with_cover(&tagged, [10, 200, 10]);
    std::fs::write(d.join("Cover.JPG"), solid_jpeg(400, 400, [30, 30, 220])).unwrap();
    let got = make(&cache, 2, &plain);
    assert!(
        near(colour(&got).expect("folder art"), [30, 30, 220]),
        "{got:?}"
    );
    // the embedded picture wins
    let got = make(&cache, 3, &tagged);
    assert!(near(colour(&got).unwrap(), [10, 200, 10]), "{got:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// AC-SC-3: neither: nothing, final (not asked again in the session), nothing cached.
#[test]
fn ac_sc_3_no_cover_anywhere_is_none_and_writes_nothing() {
    let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let d = temp("none");
    let song = d.join("a.wav");
    wav(&song, 4410);
    let cache = d.join("cache");
    for _ in 0..3 {
        assert!(matches!(make(&cache, 4, &song), Made::None));
    }
    assert!(!thumbs::file(&cache, &[4; 32]).exists());
    let _ = std::fs::remove_dir_all(&d);
}

/// AC-SC-4: 300 songs of one album: one directory read (and 20 albums: 20).
#[test]
fn ac_sc_4_many_songs_of_a_folder_cost_one_directory_read() {
    let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let d = temp("reads");
    let cache = d.join("cache");
    let album = d.join("album");
    std::fs::create_dir_all(&album).unwrap();
    std::fs::write(album.join("folder.jpg"), solid_jpeg(100, 100, [1, 2, 3])).unwrap();
    let songs: Vec<PathBuf> = (0..300u32)
        .map(|i| {
            let song = album.join(format!("{i}.wav"));
            wav(&song, 8);
            song
        })
        .collect();
    let before = folder_art::shared().reads();
    for (i, song) in songs.iter().enumerate() {
        let i = i as u32;
        let mut id = [0u8; 32];
        id[..4].copy_from_slice(&i.to_le_bytes());
        id[31] = 77;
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
    assert_eq!(folder_art::shared().reads() - before, 1);
    let _ = std::fs::remove_dir_all(&d);
}

/// AC-SC-5: a damaged `cover.jpg`, a 50 MP one, a folder that is a symlink loop, a cover that is
/// a directory, an Arabic folder: a picture or none, never a panic or a wait.
#[test]
fn ac_sc_5_hostile_covers_and_folders_show_the_placeholder() {
    let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let d = temp("hostile").join("ألبوم الليل");
    std::fs::create_dir_all(&d).unwrap();
    let cache = d.join("cache");
    let song = d.join("غناء.wav");
    wav(&song, 8);
    // damaged
    std::fs::write(d.join("cover.jpg"), b"\xFF\xD8\xFF\xE0 this is not a jpeg").unwrap();
    assert!(matches!(make(&cache, 10, &song), Made::None));
    // 50 MP (7071 x 7071): past the cover size limit
    // (a JPEG whose header says 7071 x 7071: what a real 50 MP scan's header says, without the
    // seconds it takes to make one)
    let mut huge = solid_jpeg(16, 16, [8, 8, 8]);
    let sof = huge.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    huge[sof + 5..sof + 7].copy_from_slice(&7071u16.to_be_bytes());
    huge[sof + 7..sof + 9].copy_from_slice(&7071u16.to_be_bytes());
    std::fs::write(d.join("cover.jpg"), huge).unwrap();
    let t = std::time::Instant::now();
    assert!(matches!(make(&cache, 11, &song), Made::None));
    assert!(
        t.elapsed().as_secs() < 5,
        "a refused cover costs a header read"
    );
    // a folder named cover.jpg
    std::fs::remove_file(d.join("cover.jpg")).unwrap();
    std::fs::create_dir(d.join("cover.jpg")).unwrap();
    assert!(matches!(make(&cache, 12, &song), Made::None));
    // a symlink loop named cover.png
    #[cfg(unix)]
    {
        let looped = d.join("loop");
        std::fs::create_dir(&looped).unwrap();
        let song = looped.join("a.wav");
        wav(&song, 8);
        std::os::unix::fs::symlink(looped.join("cover.png"), looped.join("cover.png")).unwrap();
        assert!(matches!(make(&cache, 13, &song), Made::None));
    }
    // a song that is not there
    assert!(matches!(
        make(&cache, 14, &d.join("gone.mp3")),
        Made::None | Made::Cancelled
    ));
    let _ = std::fs::remove_dir_all(d.parent().unwrap());
}

/// AC-SC-2 (review): an embedded picture that cannot be used (a GIF, a 7071 px header, damaged)
/// falls back to the folder's picture instead of leaving the song bare.
#[test]
fn ac_sc_2_an_unusable_embedded_picture_falls_back_to_the_folders() {
    let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let d = temp("unusable");
    let cache = d.join("cache");
    std::fs::write(d.join("cover.jpg"), solid_jpeg(300, 300, [30, 30, 220])).unwrap();
    let mut huge = solid_jpeg(16, 16, [8, 8, 8]);
    let sof = huge.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    huge[sof + 5..sof + 9].copy_from_slice(&[0x1B, 0x9F, 0x1B, 0x9F]);
    let bad: [(u8, Vec<u8>, MimeType); 3] = [
        (
            20,
            b"GIF89a\x01\x00\x01\x00\x00\x00\x00;".to_vec(),
            MimeType::Gif,
        ),
        (21, huge, MimeType::Jpeg),
        (22, b"\xFF\xD8\xFF\xE0 damaged".to_vec(), MimeType::Jpeg),
    ];
    for (id, bytes, mime) in bad {
        let song = d.join(format!("{id}.wav"));
        song_with_picture(&song, bytes, mime);
        let got = make(&cache, id, &song);
        assert!(
            near(colour(&got).expect("the folder's picture"), [30, 30, 220]),
            "{id}: {got:?}"
        );
    }
    // and with no folder picture the song stays bare
    std::fs::remove_file(d.join("cover.jpg")).unwrap();
    let song = d.join("bare.wav");
    song_with_picture(
        &song,
        b"GIF89a\x01\x00\x01\x00\x00\x00\x00;".to_vec(),
        MimeType::Gif,
    );
    assert!(matches!(make(&cache, 23, &song), Made::None));
    let _ = std::fs::remove_dir_all(&d);
}
