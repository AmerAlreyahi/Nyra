// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VIEW-1: the installers offer "Open with Lucidra" for exactly the image types the shipped
//! Viewer opens (`lucidra_media::image::format`; AVIF is not in the shipped builds yet), so the OS
//! never offers Lucidra for a file it cannot show, and no supported type is missing.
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
    let open_with = values(&iss, "OpenWithProgids", "Classes\\.", "\\OpenWithProgids");
    assert_eq!(supported, shipped());
    assert_eq!(open_with, shipped());
    // only the Open with list: Lucidra never makes itself a type's default (no `.ext` default
    // value written)
    assert!(!iss.contains("Software\\Classes\\.jpg\"; ValueType"));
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
    assert_eq!(types, shipped());
}

#[test]
fn ac_view_1_the_desktop_file_takes_a_file_and_names_the_types() {
    let desktop = read("packaging/linux/lucidra.desktop");
    assert!(desktop.contains("Exec=lucidra %f"));
    let line = desktop
        .lines()
        .find(|l| l.starts_with("MimeType="))
        .expect("MimeType");
    for f in Format::ALL.into_iter().filter(|f| *f != Format::Avif) {
        assert!(line.contains(&format!("{};", f.mime())), "{:?}", f);
    }
}
