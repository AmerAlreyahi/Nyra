// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SC-5 for the one cover reader: regular files only, a 24 MB cap, a FIFO is refused and not
//! waited on, a tagged song gives its picture.
use std::path::{Path, PathBuf};

use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{Tag, TagType};

use crate::cover_bytes::{MAX_BYTES, embedded, file};

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-cover-bytes-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn wav(path: &Path) {
    let data = 200u32;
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

#[test]
fn ac_sc_5_a_picture_file_is_read_whole_and_only_if_it_is_a_regular_file_under_the_cap() {
    let d = temp("file");
    std::fs::write(d.join("cover.jpg"), b"pixels").unwrap();
    assert_eq!(file(&d.join("cover.jpg")).as_deref(), Some(&b"pixels"[..]));
    // a folder, a missing file
    std::fs::create_dir(d.join("folder.jpg")).unwrap();
    assert_eq!(file(&d.join("folder.jpg")), None);
    assert_eq!(file(&d.join("gone.jpg")), None);
    // past the cap (a sparse file: no disk, no read)
    let big = std::fs::File::create(d.join("big.jpg")).unwrap();
    big.set_len(MAX_BYTES + 1).unwrap();
    assert_eq!(file(&d.join("big.jpg")), None);
    let _ = std::fs::remove_dir_all(&d);
}

/// A FIFO named like a cover or like a song would block a blocking `open` for good.
#[cfg(unix)]
#[test]
fn ac_sc_5_a_fifo_is_refused_not_waited_on() {
    let d = temp("fifo");
    let fifo = d.join("cover.jpg");
    let made = std::process::Command::new("mkfifo").arg(&fifo).status();
    if !made.is_ok_and(|s| s.success()) {
        return;
    }
    let song = d.join("song.mp3");
    std::process::Command::new("mkfifo")
        .arg(&song)
        .status()
        .unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let (a, b) = (fifo.clone(), song.clone());
    std::thread::spawn(move || {
        let _ = tx.send((file(&a), embedded(&b)));
    });
    let got = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the reader blocked opening a FIFO");
    assert_eq!(got, (None, None));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn ac_sc_1_the_picture_inside_a_tagged_song_is_read_and_none_without() {
    let d = temp("embedded");
    let song = d.join("a.wav");
    wav(&song);
    assert_eq!(embedded(&song), None, "no tag");
    let mut f = lofty::read_from_path(&song).unwrap();
    let mut tag = Tag::new(TagType::Id3v2);
    tag.push_picture(Picture::new_unchecked(
        PictureType::Other,
        Some(MimeType::Png),
        None,
        b"first".to_vec(),
    ));
    tag.push_picture(Picture::new_unchecked(
        PictureType::CoverFront,
        Some(MimeType::Png),
        None,
        b"front".to_vec(),
    ));
    f.insert_tag(tag);
    f.save_to_path(&song, WriteOptions::default()).unwrap();
    assert_eq!(embedded(&song).as_deref(), Some(&b"front"[..]));
    assert_eq!(embedded(&d.join("gone.wav")), None);
    let _ = std::fs::remove_dir_all(&d);
}
