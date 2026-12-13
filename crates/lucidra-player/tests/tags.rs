// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-AUDIO-5: tags and cover art from generated, tagged WAV files (no committed media).
mod support;

use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::{Tag, TagType};
use lucidra_player::tags::{self, Art};

/// A 1 × 1 PNG (the smallest real image).
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn tag_file(path: &std::path::Path, title: &str, artist: &str, album: &str, picture: bool) {
    let mut file = lofty::read_from_path(path).unwrap();
    let mut tag = Tag::new(TagType::Id3v2);
    tag.set_title(title.into());
    tag.set_artist(artist.into());
    tag.set_album(album.into());
    tag.set_track(3);
    if picture {
        tag.push_picture(Picture::new_unchecked(
            PictureType::CoverFront,
            Some(MimeType::Png),
            None,
            PNG.to_vec(),
        ));
    }
    file.insert_tag(tag);
    file.save_to_path(path, WriteOptions::default()).unwrap();
}

#[test]
fn ac_audio_5_tags_and_embedded_cover_are_read() {
    let dir = support::temp_dir("tags-embedded");
    // an Arabic file name, an Arabic title
    let path = dir.join("سهر الليالي.wav");
    support::wav_tone(&path, 1.0, 440.0);
    tag_file(&path, "سهر الليالي", "فرقة الطريق", "مدن", true);
    let t = tags::read(&path, None);
    assert_eq!(t.title.as_deref(), Some("سهر الليالي"));
    assert_eq!(t.artist.as_deref(), Some("فرقة الطريق"));
    assert_eq!(t.album.as_deref(), Some("مدن"));
    assert_eq!(t.track, Some(3));
    assert_eq!(t.sample_rate, Some(44_100));
    assert_eq!(t.bit_depth, Some(16));
    let secs = t.seconds.expect("a length");
    assert!((secs - 1.0).abs() < 0.05, "{secs}");
    assert_eq!(t.art, Some(Art::Embedded(path.clone())));
    assert_eq!(tags::cover(t.art.as_ref().unwrap()).as_deref(), Some(PNG));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_audio_5_folder_cover_when_nothing_is_embedded_and_names_when_no_tags() {
    let dir = support::temp_dir("tags-folder");
    let plain = dir.join("02 Night Market.wav");
    support::wav_tone(&plain, 0.5, 330.0);
    // no cover yet
    assert_eq!(tags::folder_cover(&dir), None);
    std::fs::write(dir.join("Front.PNG"), PNG).unwrap();
    std::fs::write(dir.join("cover.jpg"), b"jpeg").unwrap();
    std::fs::write(dir.join("covers.jpg"), b"not this").unwrap();
    // `cover` wins over `front`, any case
    let found = tags::folder_cover(&dir).unwrap();
    assert_eq!(found, dir.join("cover.jpg"));
    let t = tags::read(&plain, Some(&found));
    assert_eq!(t.title, None);
    assert_eq!(t.title_or(&plain), "02 Night Market");
    assert_eq!(t.art, Some(Art::Folder(found.clone())));
    assert_eq!(
        tags::cover(t.art.as_ref().unwrap()).as_deref(),
        Some(&b"jpeg"[..])
    );
    // an embedded picture wins over the folder's
    tag_file(
        &plain,
        "Night Market",
        "The Northern Line",
        "Lanterns",
        true,
    );
    let t = tags::read(&plain, Some(&found));
    assert_eq!(t.art, Some(Art::Embedded(plain.clone())));
    let _ = std::fs::remove_dir_all(&dir);
}

/// More formats, where ffmpeg exists (CI's Linux runners install it; elsewhere a skip line).
#[test]
fn ac_audio_5_tags_of_mp3_flac_ogg_opus_m4a_via_ffmpeg() {
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("SKIP ac_audio_5_tags_of_mp3_flac_ogg_opus_m4a_via_ffmpeg: no ffmpeg on PATH");
        return;
    }
    let dir = support::temp_dir("tags-ffmpeg");
    for ext in ["mp3", "flac", "ogg", "opus", "m4a"] {
        let path = dir.join(format!("tone.{ext}"));
        let ok = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=f=440:d=1"])
            .args([
                "-metadata",
                "title=Glass Harbour",
                "-metadata",
                "artist=Nadia",
            ])
            .args(["-metadata", "album=Coastlines"])
            // name the codec: an ffmpeg without libvorbis (Homebrew on the macOS runner) puts
            // FLAC or Opus into `.ogg`, which is not what this case tests
            .args(match ext {
                "ogg" => &["-c:a", "libvorbis"][..],
                "opus" => &["-c:a", "libopus"][..],
                _ => &[][..],
            })
            .arg(&path)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            eprintln!("SKIP {ext}: this ffmpeg cannot encode it");
            continue;
        }
        let t = tags::read(&path, None);
        assert_eq!(t.title.as_deref(), Some("Glass Harbour"), "{ext}");
        assert_eq!(t.artist.as_deref(), Some("Nadia"), "{ext}");
        assert_eq!(t.album.as_deref(), Some("Coastlines"), "{ext}");
        let secs = t.seconds.unwrap_or(0.0);
        assert!((0.9..1.2).contains(&secs), "{ext}: {secs}");
        // the format line's codec name (AC-AUDIO-6)
        let codec = match ext {
            "mp3" => "MP3",
            "flac" => "FLAC",
            "ogg" => "Vorbis",
            "opus" => "Opus",
            _ => "AAC",
        };
        assert_eq!(t.codec, Some(codec), "{ext}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-SC-5 (review): a FIFO named `cover.jpg`, or named like a song, never hangs the player's
/// cover read (it was a blocking `fs::read` / `Probe::open`).
#[cfg(unix)]
#[test]
fn ac_sc_5_a_fifo_cover_or_song_does_not_block_the_player() {
    let dir = support::temp_dir("tags-fifo");
    let (cover, song) = (dir.join("cover.jpg"), dir.join("song.mp3"));
    for f in [&cover, &song] {
        if !std::process::Command::new("mkfifo")
            .arg(f)
            .status()
            .is_ok_and(|s| s.success())
        {
            return;
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let a = tags::cover(&Art::Folder(cover));
        let b = tags::cover(&Art::Embedded(song));
        let _ = tx.send((a, b));
    });
    let got = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the player's cover read blocked on a FIFO");
    assert_eq!(got, (None, None));
    let _ = std::fs::remove_dir_all(&dir);
}
