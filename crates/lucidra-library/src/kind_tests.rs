// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn ac_lib_3_kinds_by_extension_any_case() {
    assert_eq!(by_extension(Path::new("a/IMG_1.JPG")), Some(Kind::Image));
    assert_eq!(by_extension(Path::new("a/clip.MkV")), Some(Kind::Video));
    assert_eq!(by_extension(Path::new("a/song.flac")), Some(Kind::Audio));
    assert_eq!(by_extension(Path::new("a/notes.txt")), None);
    assert_eq!(by_extension(Path::new("a/noext")), None);
}

#[test]
fn ac_lib_3_content_decides_for_images() {
    let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let p = Path::new("x.mp4");
    assert_eq!(confirm(Kind::Video, &jpeg, p), Some(Kind::Image));
    let text = b"this is not a picture at all, just words";
    assert_eq!(confirm(Kind::Image, text, Path::new("x.png")), None);
    assert_eq!(
        confirm(Kind::Image, text, Path::new("x.tga")),
        Some(Kind::Image)
    );
    assert_eq!(
        confirm(Kind::Audio, text, Path::new("x.mp3")),
        Some(Kind::Audio)
    );
}
