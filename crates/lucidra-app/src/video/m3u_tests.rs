// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-PF-10: relative and whole paths, VLC's own `file://` form, links, Arabic names, an old code page;
/// what Nyra cannot play is left out.
#[test]
fn ac_pf_10_a_playlist_is_read_as_vlc_writes_it() {
    let dir = Path::new("/films");
    let text = "\u{feff}#EXTM3U\r\n#EXTINF:10,A\r\na.mkv\r\n\r\nsub/فيلم.mp4\r\n/x/b.mkv\r\n\
                file:///y/c%20d.mkv\r\nhttps://a.org/live.m3u8\r\nnotes.txt\r\nftp://a.org/a.mkv\r\nsong.mp3\r\n";
    let got = parse(text.as_bytes(), dir);
    let want = [
        "/films/a.mkv",
        "/films/sub/فيلم.mp4",
        "/x/b.mkv",
        "/y/c d.mkv",
        "https://a.org/live.m3u8",
        "/films/song.mp3",
    ];
    assert_eq!(got, want.map(PathBuf::from));
    assert_eq!(
        parse(b"caf\xe9.mkv", dir),
        [PathBuf::from("/films/café.mkv")]
    );
    assert_eq!(
        entry("file:///C:/f/a.mkv", dir),
        Some(PathBuf::from("C:/f/a.mkv"))
    );
    assert!(parse(b"\x00\xff\xfe%zz%", dir).is_empty());
}

/// AC-PF-9: a playlist never makes Windows sign in to a computer it names, in any way of writing it; on a
/// share of the user's own its films play.
#[test]
fn ac_pf_9_a_playlist_names_no_other_computer() {
    let evil = "\\\\evil\\s\\a.mkv\n//evil/s/a.mkv\n\\/evil\\s/a.mkv\nfile:////evil/s/a.mkv\n\
                file://%5C%5Cevil%5Cs%5Ca.mkv\n\\\\?\\UNC\\evil\\s\\a.mkv\n\\\\.\\pipe\\a.mkv\n\\??\\UNC\\evil\\s\\a.mkv\n\
                file:///%3F%3F/UNC/evil/s/a.mkv\nfile://%5C%3F%3F%5CUNC%5Cevil%5Cs%5Ca.mkv\n///evil/s/a.mkv\n";
    for dir in ["/films", "C:\\films", "//nas/films"] {
        assert_eq!(
            parse(evil.as_bytes(), Path::new(dir)),
            Vec::<PathBuf>::new(),
            "{dir}"
        );
    }
    // (a letter of two bytes before the colon: not a drive, and no crash)
    assert!(parse("file://é:a\nfile://\nfile:///".as_bytes(), Path::new("/f")).is_empty());
    // (a playlist opened by one of Windows' inner names trusts nothing of the kind)
    let inner = br"\\?\UNC\evil\s\a.mkv";
    assert!(parse(inner, Path::new("//?/C:/films")).is_empty());
    let nas = Path::new("//nas/films/old");
    assert_eq!(
        parse(b"a.mkv\n//NAS/films/b.mkv\n//nas/other/c.mkv", nas).len(),
        2
    );
}

/// AC-PF-10: what is saved is read back the same, and a film beside the list by its name alone.
#[test]
fn ac_pf_10_a_saved_playlist_reads_back() {
    let dir = Path::new("/films");
    let films = [
        PathBuf::from("/films/a.mkv"),
        PathBuf::from("/other/b.mkv"),
        PathBuf::from("https://a.org/live.m3u8"),
    ];
    let text = write(films.iter().map(|p| (p.as_path(), Some(61.6))), dir);
    assert!(text.contains("#EXTINF:62,a\na.mkv\n"), "{text}");
    assert_eq!(parse(text.as_bytes(), dir), films);
}
