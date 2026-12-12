// SPDX-License-Identifier: GPL-3.0-or-later
//! The Viewer's image formats (AC-VIEW-1, AC-VIEW-9): by extension (what the folder listing, the
//! dialog and the OS file associations use) and by content (what decodes: a `.jpg` that is a PNG
//! still opens).
use std::path::Path;

/// An image format the Viewer knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Jpeg,
    Png,
    Gif,
    WebP,
    Bmp,
    Tiff,
    Ico,
    Tga,
    Qoi,
    Avif,
    Jxl,
    Svg,
    Raw,
}

impl Format {
    pub const ALL: [Format; 13] = [
        Format::Jpeg,
        Format::Png,
        Format::Gif,
        Format::WebP,
        Format::Bmp,
        Format::Tiff,
        Format::Ico,
        Format::Tga,
        Format::Qoi,
        Format::Avif,
        Format::Jxl,
        Format::Svg,
        Format::Raw,
    ];

    /// The file extensions of the format (lower case, without the dot).
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Format::Jpeg => &["jpg", "jpeg", "jpe", "jfif"],
            Format::Png => &["png", "apng"],
            Format::Gif => &["gif"],
            Format::WebP => &["webp"],
            Format::Bmp => &["bmp", "dib"],
            Format::Tiff => &["tif", "tiff"],
            Format::Ico => &["ico"],
            Format::Tga => &["tga"],
            Format::Qoi => &["qoi"],
            Format::Avif => &["avif"],
            Format::Jxl => &["jxl"],
            Format::Svg => &["svg"],
            Format::Raw => &[
                "cr2", "cr3", "nef", "arw", "dng", "raf", "orf", "rw2", "pef", "srw",
            ],
        }
    }

    /// The primary MIME type of the format.
    pub fn mime(self) -> &'static str {
        self.mimes()[0]
    }

    /// Every MIME type of the format (the Linux `.desktop` file lists all of them so file
    /// managers offer "Open with Lucidra" for every camera RAW vendor).
    pub fn mimes(self) -> &'static [&'static str] {
        match self {
            Format::Jpeg => &["image/jpeg"],
            Format::Png => &["image/png"],
            Format::Gif => &["image/gif"],
            Format::WebP => &["image/webp"],
            Format::Bmp => &["image/bmp"],
            Format::Tiff => &["image/tiff"],
            Format::Ico => &["image/vnd.microsoft.icon"],
            Format::Tga => &["image/x-tga"],
            Format::Qoi => &["image/qoi"],
            Format::Avif => &["image/avif"],
            Format::Jxl => &["image/jxl"],
            Format::Svg => &["image/svg+xml"],
            Format::Raw => &[
                "image/x-canon-cr2",
                "image/x-canon-cr3",
                "image/x-nikon-nef",
                "image/x-sony-arw",
                "image/x-adobe-dng",
                "image/x-fuji-raf",
                "image/x-olympus-orf",
                "image/x-panasonic-rw2",
                "image/x-pentax-pef",
                "image/x-samsung-srw",
                "image/x-dcraw",
            ],
        }
    }

    /// This build decodes it (AVIF needs the `avif` feature).
    pub fn supported(self) -> bool {
        cfg!(feature = "avif") || self != Format::Avif
    }

    /// May carry transparency (the checker stage is chosen only for these, and only when a
    /// pixel is not opaque).
    pub fn may_have_alpha(self) -> bool {
        !matches!(self, Format::Jpeg | Format::Raw)
    }

    /// The format of `path` by its extension (case-insensitive), supported or not.
    pub fn of_path(path: &Path) -> Option<Format> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Format::ALL
            .into_iter()
            .find(|f| f.extensions().contains(&ext.as_str()))
    }

    /// The format of `bytes` by its signature. `None`: no known signature (SVG is text: it is
    /// recognised by `<svg` near the start, after an optional XML prologue).
    pub fn sniff(bytes: &[u8]) -> Option<Format> {
        let starts = |sig: &[u8]| bytes.starts_with(sig);
        if starts(&[0xFF, 0xD8, 0xFF]) {
            Some(Format::Jpeg)
        } else if starts(b"\x89PNG\r\n\x1a\n") {
            Some(Format::Png)
        } else if starts(b"GIF87a") || starts(b"GIF89a") {
            Some(Format::Gif)
        } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            Some(Format::WebP)
        } else if starts(b"BM") && bytes.len() >= 14 {
            Some(Format::Bmp)
        } else if bytes.len() >= 12
            && (starts(b"II*\0") || starts(b"MM\0*"))
            && &bytes[8..10] == b"CR"
        {
            Some(Format::Raw)
        } else if starts(b"II*\0") || starts(b"MM\0*") {
            Some(Format::Tiff)
        } else if starts(b"IIRO")
            || starts(b"IIRS")
            || starts(b"IIU\0")
            || starts(b"FUJIFILMCCD-RAW ")
        {
            Some(Format::Raw)
        } else if starts(&[0, 0, 1, 0]) {
            Some(Format::Ico)
        } else if starts(b"qoif") {
            Some(Format::Qoi)
        } else if bytes.len() >= 12
            && &bytes[4..8] == b"ftyp"
            && (&bytes[8..12] == b"avif" || &bytes[8..12] == b"avis")
        {
            Some(Format::Avif)
        } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && &bytes[8..12] == b"crx " {
            Some(Format::Raw)
        } else if starts(&[0xFF, 0x0A]) || starts(b"\0\0\0\x0cJXL \r\n\x87\n") {
            Some(Format::Jxl)
        } else if is_svg(bytes) {
            Some(Format::Svg)
        } else {
            None
        }
    }

    /// The format of `bytes` at `path`: content wins over the extension, except that TIFF-based
    /// camera RAWs (DNG, NEF, ARW, PEF, SRW) share the standard TIFF header and are recognised as
    /// [`Format::Raw`] when the extension names a RAW type.
    // ponytail: a DNG renamed `.tif` is detected as Format::Tiff (fails cleanly in `image`'s TIFF
    // decoder) rather than sniffing TIFF tag 0xC612 (`DNGVersion`); sniff IFD0 if that ever matters.
    pub fn detect(bytes: &[u8], path: &Path) -> Option<Format> {
        let by_ext = Format::of_path(path);
        match Format::sniff(bytes) {
            Some(Format::Tiff) if by_ext == Some(Format::Raw) => Some(Format::Raw),
            Some(f) => Some(f),
            None => by_ext,
        }
    }
}

/// `<svg` in the first 4 KB of a text file (after `<?xml …?>`, comments, a doctype).
fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    head.windows(4).any(|w| w == b"<svg")
}

/// `path` has the extension of a format this build decodes.
pub fn is_image(path: &Path) -> bool {
    Format::of_path(path).is_some_and(Format::supported)
}

/// Every extension this build opens (the open dialog's filter, the OS file associations).
pub fn extensions() -> Vec<&'static str> {
    Format::ALL
        .into_iter()
        .filter(|f| f.supported())
        .flat_map(|f| f.extensions().iter().copied())
        .collect()
}

#[cfg(test)]
mod tests {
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
}
