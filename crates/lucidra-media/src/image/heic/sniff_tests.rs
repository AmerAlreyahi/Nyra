// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::image::format::Format;
use std::path::Path;

fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(kind);
    v.extend_from_slice(body);
    v
}

fn full(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    boxed(kind, &[&[0u8; 4][..], body].concat())
}

/// A HEIF container with one item (id 1): `ispe` w × h, then `extra` properties.
fn heif(brand: &[u8; 4], w: u32, h: u32, extra: &[Vec<u8>]) -> Vec<u8> {
    let ispe = full(b"ispe", &[w.to_be_bytes(), h.to_be_bytes()].concat());
    let mut props = vec![ispe];
    props.extend(extra.iter().cloned());
    let ipco = boxed(b"ipco", &props.concat());
    // item 1 → property 1..=n (all essential)
    let mut assoc = vec![0, 0, 0, 1, 0, 1, props.len() as u8];
    assoc.extend((1..=props.len() as u8).map(|i| 0x80 | i));
    let ipma = full(b"ipma", &assoc);
    let iprp = boxed(b"iprp", &[ipco, ipma].concat());
    let pitm = full(b"pitm", &[0, 1]);
    let meta = full(b"meta", &[pitm, iprp].concat());
    let ftyp = boxed(b"ftyp", &[&brand[..], &[0u8; 4], &b"mif1"[..]].concat());
    [ftyp, meta].concat()
}

fn fixture() -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/quadrants.heic");
    std::fs::read(p).expect("the committed HEIC fixture")
}

#[test]
fn ac_hc_1_brands_make_a_heif_and_avif_is_not_one() {
    for brand in [
        b"heic", b"heix", b"hevc", b"heim", b"heis", b"mif1", b"msf1",
    ] {
        assert!(
            is_heif(&heif(brand, 4, 4, &[])),
            "{}",
            String::from_utf8_lossy(brand)
        );
    }
    // a compatible brand counts too (an unknown major brand, `mif1` after it)
    assert!(is_heif(&heif(b"XXXX", 4, 4, &[])));
    assert!(!is_heif(&heif(b"avif", 4, 4, &[])));
    assert!(!is_heif(b"\0\0\0\x14ftypisom\0\0\0\0isom"));
    assert!(!is_heif(b""));
    assert!(!is_heif(&[0xFF, 0xD8, 0xFF, 0xE0]));
}

#[test]
fn ac_hc_1_the_fixture_is_heic_whatever_its_name() {
    let bytes = fixture();
    for name in ["a.heic", "a.jpg", "a.png", "noext"] {
        assert_eq!(
            Format::detect(&bytes, Path::new(name)),
            Some(Format::Heic),
            "{name}"
        );
    }
    for ext in ["heic", "HEIF", "hif"] {
        let name = format!("x.{ext}");
        assert_eq!(Format::of_path(Path::new(&name)), Some(Format::Heic));
    }
}

#[test]
fn ac_hc_1_the_fixtures_shown_size_comes_from_the_container() {
    // (the encoder pads to 64 × 64 and a `clap` box crops it to 64 × 48)
    let i = info(&fixture()).expect("a readable container");
    assert_eq!((i.width, i.height), (64, 48));
    assert_eq!(i.exif_orientation, 1);
}

#[test]
fn ac_hc_1_a_quarter_turn_swaps_the_shown_size() {
    let irot = |angle: u8| boxed(b"irot", &[angle]);
    let i = info(&heif(b"heic", 4000, 3000, &[irot(3)])).unwrap();
    assert_eq!((i.width, i.height, i.unturned), (3000, 4000, (4000, 3000)));
    assert_eq!(i.exif_orientation, 6);
    let i = info(&heif(b"heic", 4000, 3000, &[irot(1)])).unwrap();
    assert_eq!((i.width, i.height, i.exif_orientation), (3000, 4000, 8));
    let i = info(&heif(b"heic", 4000, 3000, &[irot(2)])).unwrap();
    assert_eq!((i.width, i.height, i.exif_orientation), (4000, 3000, 3));
}

#[test]
fn ac_hc_6_hostile_containers_are_refused_not_followed() {
    let good = heif(b"heic", 8, 8, &[]);
    // every prefix of a good file, and a size that points past the end
    for n in 0..good.len() {
        let _ = info(&good[..n]);
        let _ = is_heif(&good[..n]);
    }
    let mut lies = good.clone();
    lies[0..4].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(info(&lies).is_none());
    // a zero-sized image is no image
    assert!(info(&heif(b"heic", 0, 8, &[])).is_none());
}
