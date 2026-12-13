// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VIEW-1 / AC-VIDEO-1: the installers offer "Open with Lucidra" for exactly the image types the
//! shipped Viewer opens (`lucidra_media::image::format`; AVIF is not in the shipped builds yet) and
//! the video types the Player opens (`lucidra_player::video::EXTENSIONS`), so the OS never offers
//! Lucidra for a file it cannot show, and no supported type is missing.
use std::collections::BTreeSet;
use std::path::PathBuf;

use lucidra_media::image::Format;

fn read(rel: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(rel)).unwrap()
}

/// The extensions the shipped builds open.
fn shipped() -> BTreeSet<String> {
    Format::ALL
        .into_iter()
        .filter(|f| *f != Format::Avif)
        .flat_map(|f| f.extensions().iter().map(|e| e.to_string()))
        .collect()
}

/// The video extensions the Player opens.
fn videos() -> BTreeSet<String> {
    lucidra_player::video::EXTENSIONS
        .iter()
        .map(|e| e.to_string())
        .collect()
}

fn both() -> BTreeSet<String> {
    shipped().union(&videos()).cloned().collect()
}

/// Every `<quote>…<end>` value after `marker` on the lines that hold `marker`.
fn values(text: &str, marker: &str, start: &str, end: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|l| l.contains(marker))
        .filter_map(|l| {
            let rest = &l[l.find(start)? + start.len()..];
            Some(rest[..rest.find(end)?].to_string())
        })
        .collect()
}

#[test]
fn ac_view_1_inno_setup_lists_every_image_type() {
    let iss = read("packaging/windows/lucidra.iss");
    let supported = values(&iss, "SupportedTypes", "ValueName: \".", "\"");
    let image = values(
        &iss,
        "ValueName: \"Lucidra.Image\"",
        "Classes\\.",
        "\\OpenWithProgids",
    );
    let video = values(
        &iss,
        "ValueName: \"Lucidra.Video\"",
        "Classes\\.",
        "\\OpenWithProgids",
    );
    assert_eq!(supported, both());
    assert_eq!(image, shipped());
    assert_eq!(video, videos());
    // only the Open with list: Lucidra never makes itself a type's default (no `.ext` default
    // value written)
    assert!(!iss.contains("Software\\Classes\\.jpg\"; ValueType"));
}

/// Review: no video type is taken over either — every line that names a video extension's own
/// key only adds Lucidra to its Open with list.
#[test]
fn ac_video_1_inno_setup_never_makes_lucidra_a_video_default() {
    let iss = read("packaging/windows/lucidra.iss");
    for ext in videos() {
        let key = format!("Software\\Classes\\.{ext}");
        for line in iss
            .lines()
            .filter(|l| l.contains(&format!("{key}\\")) || l.contains(&format!("{key}\"")))
        {
            assert!(
                line.contains(&format!("{key}\\OpenWithProgids\""))
                    && line.contains("uninsdeletevalue"),
                "{ext}: {line}"
            );
        }
    }
}

#[test]
fn ac_view_1_msix_lists_every_image_type() {
    let manifest = read("packaging/msix/AppxManifest.xml");
    let types = values(
        &manifest,
        "<uap:FileType>",
        "<uap:FileType>.",
        "</uap:FileType>",
    );
    assert_eq!(types, both());
}

#[test]
fn ac_view_1_the_desktop_file_takes_a_file_and_names_the_types() {
    let desktop = read("packaging/linux/lucidra.desktop");
    assert!(desktop.contains("Exec=lucidra %F"));
    let line = desktop
        .lines()
        .find(|l| l.starts_with("MimeType="))
        .expect("MimeType");
    for f in Format::ALL.into_iter().filter(|f| *f != Format::Avif) {
        for mime in f.mimes() {
            assert!(line.contains(&format!("{mime};")), "{:?}: {mime}", f);
        }
    }
    for e in lucidra_player::video::EXTENSIONS {
        let mime = lucidra_player::video::mime(e);
        assert!(line.contains(&format!("{mime};")), "{e}");
    }
    // review nit: listed under video players too, not only image viewers
    let cats = desktop
        .lines()
        .find(|l| l.starts_with("Categories="))
        .expect("Categories");
    for c in ["Graphics;", "Viewer;", "AudioVideo;", "Video;", "Player;"] {
        assert!(cats.contains(c), "{c} in {cats}");
    }
}

/// AC-RAW-8: the installers register all camera RAW extensions (at least CR2, CR3, NEF, ARW, DNG,
/// RAF, ORF, RW2) for Open with in Inno Setup, MSIX, and `.desktop`.
#[test]
fn ac_raw_8_installers_register_camera_raw_extensions() {
    let required = ["cr2", "cr3", "nef", "arw", "dng", "raf", "orf", "rw2"];
    let iss = read("packaging/windows/lucidra.iss");
    let manifest = read("packaging/msix/AppxManifest.xml");
    let desktop = read("packaging/linux/lucidra.desktop");
    for ext in required {
        assert!(
            Format::Raw.extensions().contains(&ext),
            "{ext} missing from Format::Raw"
        );
        assert!(
            iss.contains(&format!("ValueName: \".{ext}\"")),
            "{ext} missing from Inno SupportedTypes"
        );
        assert!(
            iss.contains(&format!("Software\\Classes\\.{ext}\\OpenWithProgids")),
            "{ext} missing from Inno OpenWithProgids"
        );
        assert!(
            manifest.contains(&format!("<uap:FileType>.{ext}</uap:FileType>")),
            "{ext} missing from MSIX manifest"
        );
    }
    for mime in Format::Raw.mimes() {
        assert!(
            desktop.contains(&format!("{mime};")),
            "{mime} missing from lucidra.desktop"
        );
    }
}
