// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn ac_audio_1_audio_is_known_by_its_extension() {
    for ok in [
        "a.mp3",
        "b.FLAC",
        "c.ogg",
        "d.opus",
        "e.m4a",
        "f.aac",
        "g.wav",
        "سهر.mp3",
    ] {
        assert!(is_audio(Path::new(ok)), "{ok}");
    }
    for no in ["a.jpg", "b", "c.mp4", ".mp3x", "notes.txt"] {
        assert!(!is_audio(Path::new(no)), "{no}");
    }
}

#[test]
fn ac_audio_6_replaygain_values_parse_and_junk_does_not() {
    assert_eq!(parse_gain("-6.20 dB"), Some(-6.2));
    assert_eq!(parse_gain("+1.5dB"), Some(1.5));
    assert_eq!(parse_gain(" -0.3 "), Some(-0.3));
    for junk in ["", "garbage", "+999 dB", "-inf dB", "nan", "NaN dB"] {
        assert_eq!(parse_gain(junk), None, "{junk:?}");
    }
}

#[test]
fn ac_audio_5_a_file_that_is_not_audio_gives_empty_tags_and_its_name() {
    let dir = std::env::temp_dir().join(format!("lucidra-tags-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let junk = dir.join("Not really.mp3");
    std::fs::write(&junk, b"\0\0\0 not audio at all").unwrap();
    let t = read(&junk, None);
    assert_eq!(t.title, None);
    assert_eq!(t.title_or(&junk), "Not really");
    assert_eq!(t.art, None);
    let _ = std::fs::remove_dir_all(&dir);
}
