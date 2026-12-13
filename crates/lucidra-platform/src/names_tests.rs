// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

const WIN: Rules = Rules::WINDOWS;
const NIX: Rules = Rules::UNIX;

#[test]
fn ac_tr_3_plain_names_pass_everywhere() {
    for n in [
        "a.jpg",
        "IMG_2042.HEIC",
        "no extension",
        ".hidden",
        "a b.c.d",
        "con-sole.txt",
        "COM10.txt",
        "nul_",
    ] {
        assert_eq!(check(n, WIN), Ok(()), "{n}");
        assert_eq!(check(n, NIX), Ok(()), "{n}");
    }
}

#[test]
fn ac_tr_3_empty_and_dot_names_are_refused() {
    for n in ["", " ", "   ", "\t"] {
        assert_eq!(check(n, NIX), Err(Refusal::Empty), "{n:?}");
    }
    assert_eq!(check(".", NIX), Err(Refusal::Dots));
    assert_eq!(check("..", WIN), Err(Refusal::Dots));
}

#[test]
fn ac_tr_3_slash_nul_and_control_characters_are_refused_on_every_os() {
    for (n, c) in [
        ("a/b.jpg", '/'),
        ("a\0b", '\0'),
        ("a\nb.jpg", '\n'),
        ("a\u{7f}b", '\u{7f}'),
    ] {
        assert_eq!(check(n, NIX), Err(Refusal::Forbidden(c)), "{n:?}");
        assert_eq!(check(n, WIN), Err(Refusal::Forbidden(c)), "{n:?}");
    }
}

#[test]
fn ac_tr_3_windows_forbidden_characters_are_refused_only_under_windows_rules() {
    for c in ['\\', ':', '*', '?', '"', '<', '>', '|'] {
        let n = format!("a{c}b.jpg");
        assert_eq!(check(&n, WIN), Err(Refusal::Forbidden(c)), "{n}");
        // (a legal name on Linux and macOS, the colon on macOS aside)
        assert_eq!(check(&n, NIX), Ok(()), "{n}");
    }
}

#[test]
fn ac_tr_3_windows_trailing_dot_or_space_and_reserved_names() {
    for n in ["a.", "a ", "photo.jpg.", "photo.jpg "] {
        assert_eq!(check(n, WIN), Err(Refusal::Trailing), "{n:?}");
        assert_eq!(check(n, NIX), Ok(()), "{n:?}");
    }
    for n in [
        "CON",
        "con",
        "Prn.txt",
        "AUX.tar.gz",
        "NUL",
        "COM1",
        "com9.jpg",
        "LPT3",
        "lpt1.png",
        "COM¹",
        "CONIN$",
        "con .txt",
    ] {
        assert_eq!(check(n, WIN), Err(Refusal::Reserved), "{n}");
        assert_eq!(check(n, NIX), Ok(()), "{n}");
    }
}

#[test]
fn ac_tr_3_names_over_255_bytes_are_refused_counting_bytes_not_characters() {
    assert_eq!(check(&"a".repeat(255), NIX), Ok(()));
    assert_eq!(check(&"a".repeat(256), NIX), Err(Refusal::TooLong));
    // 128 Arabic letters are 256 bytes in UTF-8
    assert_eq!(check(&"ب".repeat(127), NIX), Ok(()));
    assert_eq!(check(&"ب".repeat(128), NIX), Err(Refusal::TooLong));
    // 64 emoji are 256 bytes
    assert_eq!(check(&"📷".repeat(63), WIN), Ok(()));
    assert_eq!(check(&"📷".repeat(64), WIN), Err(Refusal::TooLong));
}

#[test]
fn ac_tr_5_arabic_emoji_and_plain_rtl_marks_are_ordinary_letters() {
    for n in [
        "صورة العائلة.jpg",
        "📷 رحلة 2026.heic",
        "a\u{200F}b.jpg",
        "a\u{200E}b.jpg",
        "\u{061C}x.png",
        "عيد 🎉.mp4",
    ] {
        assert_eq!(check(n, WIN), Ok(()), "{n}");
        assert_eq!(check(n, NIX), Ok(()), "{n}");
    }
}

#[test]
fn ac_tr_5_bidi_overrides_that_fake_an_extension_are_refused() {
    for c in ['\u{202E}', '\u{202D}', '\u{202A}', '\u{2066}', '\u{2069}'] {
        let n = format!("photo{c}gpj.exe");
        assert_eq!(check(&n, NIX), Err(Refusal::Forbidden(c)), "{c:?}");
    }
}
