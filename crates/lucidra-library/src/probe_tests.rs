// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// A tiny MP4: `moov` last, its length in ms and one video track's size.
fn mp4(ms: u32, w: u32, h: u32) -> Vec<u8> {
    let boxed = |kind: &[u8; 4], body: &[u8]| {
        [&((body.len() + 8) as u32).to_be_bytes()[..], kind, body].concat()
    };
    let mut mvhd = vec![0u8; 100];
    mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd[16..20].copy_from_slice(&ms.to_be_bytes());
    let mut tkhd = vec![0u8; 84];
    tkhd[76..80].copy_from_slice(&(w << 16).to_be_bytes());
    tkhd[80..84].copy_from_slice(&(h << 16).to_be_bytes());
    let trak = boxed(b"trak", &boxed(b"tkhd", &tkhd));
    [
        boxed(b"ftyp", b"isom\0\0\0\0isom"),
        boxed(b"mdat", &[0u8; 64]),
        boxed(b"moov", &[boxed(b"mvhd", &mvhd), trak].concat()),
    ]
    .concat()
}

fn found(path: &Path, kind: Kind) -> Found {
    let meta = std::fs::metadata(path).unwrap();
    Found {
        path: path.to_path_buf(),
        rel: path.file_name().unwrap().into(),
        kind,
        size: meta.len(),
        mtime: 7,
    }
}

#[cfg(unix)]
#[test]
fn review_a_fifo_swapped_in_after_the_walk_is_refused_not_waited_on() {
    let dir = std::env::temp_dir().join(format!("lucidra-probe-fifo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("swapped.jpg");
    // the walk saw a file here; it is a FIFO by the time the worker opens it
    let status = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let f = Found {
        path: path.clone(),
        rel: "swapped.jpg".into(),
        kind: Kind::Image,
        size: 1000,
        mtime: 7,
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(facts(&f, &mut Buffers::default()).is_err());
    });
    let refused = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the worker blocked opening a FIFO");
    assert!(refused);
    assert_eq!(audio_cover(&path), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_lib_3_image_and_video_facts() {
    let dir = std::env::temp_dir().join(format!("lucidra-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let img = dir.join("p.jpg");
    std::fs::write(
        &img,
        lucidra_media::image::testing::solid_jpeg(30, 20, [1, 2, 3]),
    )
    .unwrap();
    let f = facts(&found(&img, Kind::Image), &mut Buffers::default()).unwrap();
    assert_eq!(
        (f.kind, f.width, f.height),
        (Kind::Image, Some(30), Some(20))
    );
    assert_eq!((f.ext.as_str(), f.modified_at), ("jpg", 7));
    let vid = dir.join("v.MP4");
    std::fs::write(&vid, mp4(61_500, 1280, 720)).unwrap();
    let f = facts(&found(&vid, Kind::Video), &mut Buffers::default()).unwrap();
    assert_eq!(
        (f.duration_ms, f.width, f.ext.as_str()),
        (Some(61_500), Some(1280), "mp4")
    );
    // a text file named .png is not media; a vanished file is an IO skip
    let txt = dir.join("fake.png");
    std::fs::write(&txt, b"just some words, long enough to tell").unwrap();
    assert!(matches!(
        facts(&found(&txt, Kind::Image), &mut Buffers::default()),
        Err(Skip::NotMedia)
    ));
    let gone = Found {
        path: dir.join("gone.jpg"),
        ..found(&img, Kind::Image)
    };
    assert!(matches!(
        facts(&gone, &mut Buffers::default()),
        Err(Skip::Io(_))
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Owner 2026-12-12 (64 KiB chunks): a camera JPEG whose EXIF and other segments push the
/// frame header past the first chunk still gets its size and date (the probe reads on), and
/// its id is the 64 KiB quick id.
#[test]
fn owner_2026_12_12_an_image_header_past_the_first_chunk_is_still_read() {
    use lucidra_media::image::testing::{ExifEntry, jpeg_with_exif, solid_jpeg};
    let dir = std::env::temp_dir().join(format!("lucidra-probe-far-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exif = jpeg_with_exif(
        &solid_jpeg(40, 30, [5, 6, 7]),
        &[ExifEntry::Ascii(0x010F, "Cam")],
        &[ExifEntry::Ascii(0x9003, "2026:12:06 14:30:00")],
        &[],
        None,
        None,
    );
    // SOI, APP1 (EXIF), then two 40 KB APP2 segments, then the rest (SOF …)
    let app1_end = 4 + usize::from(u16::from_be_bytes([exif[4], exif[5]]));
    let mut bytes = exif[..app1_end].to_vec();
    for _ in 0..2 {
        bytes.extend_from_slice(&[0xFF, 0xE2]);
        bytes.extend_from_slice(&40_002u16.to_be_bytes());
        bytes.resize(bytes.len() + 40_000, 0x55);
    }
    bytes.extend_from_slice(&exif[app1_end..]);
    assert!(bytes.len() as u64 > CHUNK);
    let img = dir.join("far.jpg");
    std::fs::write(&img, &bytes).unwrap();
    let f = facts(&found(&img, Kind::Image), &mut Buffers::default()).unwrap();
    assert_eq!(
        (f.width, f.height),
        (Some(40), Some(30)),
        "the header was read"
    );
    assert!(f.taken_at.is_some(), "the date was read");
    let c = CHUNK as usize;
    let mut h = blake3::Hasher::new();
    h.update(&(bytes.len() as u64).to_le_bytes());
    h.update(&bytes); // ≤ 3 chunks: hashed whole
    assert!(bytes.len() <= 3 * c);
    assert_eq!(f.id, *h.finalize().as_bytes());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_lib_3_a_0_byte_and_a_truncated_file_are_handled() {
    let dir = std::env::temp_dir().join(format!("lucidra-probe0-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let empty = dir.join("empty.jpg");
    std::fs::write(&empty, b"").unwrap();
    // 0 bytes: kept as an image by name (too short to tell), no size
    let f = facts(&found(&empty, Kind::Image), &mut Buffers::default()).unwrap();
    assert_eq!((f.size, f.width), (0, None));
    let cut = dir.join("cut.jpg");
    let full = lucidra_media::image::testing::solid_jpeg(64, 64, [9, 9, 9]);
    std::fs::write(&cut, &full[..full.len() / 3]).unwrap();
    assert!(facts(&found(&cut, Kind::Image), &mut Buffers::default()).is_ok());
    let song = dir.join("broken.flac");
    std::fs::write(&song, b"fLaC but not really").unwrap();
    let f = facts(&found(&song, Kind::Audio), &mut Buffers::default()).unwrap();
    assert_eq!((f.kind, f.duration_ms), (Kind::Audio, None));
    let _ = std::fs::remove_dir_all(&dir);
}
