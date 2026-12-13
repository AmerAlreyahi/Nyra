// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn ac_view_1_extensions_are_case_insensitive() {
    assert_eq!(
        Format::of_path(Path::new("a/IMG_1.JPG")),
        Some(Format::Jpeg)
    );
    assert_eq!(Format::of_path(Path::new("x.Jpeg")), Some(Format::Jpeg));
    assert_eq!(Format::of_path(Path::new("logo.svg")), Some(Format::Svg));
    assert_eq!(Format::of_path(Path::new("song.mp3")), None);
    assert_eq!(Format::of_path(Path::new("noext")), None);
    assert!(is_image(Path::new("صورة.png")), "Arabic names");
    assert!(!is_image(Path::new("a.txt")));
    assert_eq!(is_image(Path::new("a.avif")), cfg!(feature = "avif"));
}

#[test]
fn ac_view_1_every_supported_extension_is_listed_once() {
    let all = extensions();
    for (i, e) in all.iter().enumerate() {
        assert!(!all[..i].contains(e), "{e} twice");
        assert_eq!(e.to_ascii_lowercase(), *e);
    }
    assert!(all.contains(&"jpg") && all.contains(&"jxl") && all.contains(&"svg"));
}

#[test]
fn ac_view_1_content_wins_over_the_extension() {
    assert_eq!(Format::sniff(b"\x89PNG\r\n\x1a\n...."), Some(Format::Png));
    assert_eq!(Format::sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(Format::Jpeg));
    assert_eq!(Format::sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some(Format::WebP));
    assert_eq!(
        Format::sniff(b"<?xml version=\"1.0\"?>\n<svg xmlns=\"\"/>"),
        Some(Format::Svg)
    );
    assert_eq!(Format::sniff(b"\0\0\0\x1cftypavif"), Some(Format::Avif));
    assert_eq!(Format::sniff(b""), None);
    assert_eq!(Format::sniff(b"hello"), None);
}

#[test]
fn ac_raw_1_extensions_and_signatures_are_recognised() {
    for ext in ["cr2", "cr3", "nef", "arw", "dng", "raf", "orf", "rw2"] {
        let p = Path::new("photo").with_extension(ext);
        assert_eq!(Format::of_path(&p), Some(Format::Raw), "{ext}");
        assert!(is_image(&p), "{ext}");
        let upper = Path::new("photo").with_extension(ext.to_ascii_uppercase());
        assert_eq!(Format::of_path(&upper), Some(Format::Raw), "{ext} upper");
    }
    // Container signatures
    assert_eq!(
        Format::sniff(b"II*\0\x10\0\0\0CR\x02\0"),
        Some(Format::Raw),
        "CR2"
    );
    assert_eq!(
        Format::sniff(b"\0\0\0\x18ftypcrx \0\0\0\x01"),
        Some(Format::Raw),
        "CR3"
    );
    assert_eq!(
        Format::sniff(b"FUJIFILMCCD-RAW 0201"),
        Some(Format::Raw),
        "RAF"
    );
    assert_eq!(Format::sniff(b"IIRO\x08\0\0\0"), Some(Format::Raw), "ORF");
    assert_eq!(Format::sniff(b"IIU\0\x08\0\0\0"), Some(Format::Raw), "RW2");
    // TIFF-based RAWs (DNG, NEF, ARW) resolve to Raw via detect(), while real TIFF stays Tiff,
    // and a misnamed PNG with .nef extension still resolves to Png.
    assert_eq!(
        Format::detect(b"II*\0\x08\0\0\0", Path::new("shot.dng")),
        Some(Format::Raw)
    );
    assert_eq!(
        Format::detect(b"MM\0*\0\0\0\x08", Path::new("DSC_0192.NEF")),
        Some(Format::Raw)
    );
    assert_eq!(
        Format::detect(b"II*\0\x08\0\0\0", Path::new("scan.tiff")),
        Some(Format::Tiff)
    );
    assert_eq!(
        Format::detect(b"\x89PNG\r\n\x1a\n....", Path::new("misnamed.nef")),
        Some(Format::Png)
    );
}

#[test]
fn brk_10_dng_sniffed_by_content_regardless_of_extension() {
    let dng_bytes = crate::image::testing::dng(
        32,
        24,
        |_, _| [30_000, 30_000, 30_000],
        None,
        Some(1),
        &[],
        &[],
        &[],
    );
    assert_eq!(Format::sniff(&dng_bytes), Some(Format::Raw));
    for name in ["renamed.jpg", "renamed.png", "renamed.tif", "no_extension"] {
        assert_eq!(
            Format::detect(&dng_bytes, Path::new(name)),
            Some(Format::Raw),
            "{name} must sniff as Format::Raw via DNGVersion tag"
        );
    }
    // Regular TIFF (no 0xC612 DNGVersion tag) still sniffs as Format::Tiff
    let tiff = crate::image::testing::encode(
        &crate::image::testing::halves(8, 6, false),
        8,
        6,
        image::ImageFormat::Tiff,
    );
    assert_eq!(Format::sniff(&tiff), Some(Format::Tiff));
}
