// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::image::format::Format;
use crate::image::heic::{Failure, check_size};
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

fn fixture_bytes() -> Vec<u8> {
    fixture()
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

fn clap(wn: u32, wd: u32, hn: u32, hd: u32) -> Vec<u8> {
    let body: Vec<u8> = [wn, wd, hn, hd, 0, 1, 0, 1]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect();
    boxed(b"clap", &body)
}

#[test]
fn ac_hc_6_a_crop_outside_the_image_or_not_whole_is_refused() {
    // inside and whole: used
    let i = info(&heif(b"heic", 64, 64, &[clap(64, 1, 48, 1)])).unwrap();
    assert_eq!((i.width, i.height), (64, 48));
    // bigger than ispe, a zero or fractional size, a zero denominator: no size at all
    for c in [
        clap(65, 1, 48, 1),
        clap(64, 1, 4_000_000, 1),
        clap(0, 1, 48, 1),
        clap(64, 1, 0, 1),
        clap(65, 2, 48, 1),
        clap(64, 0, 48, 1),
    ] {
        assert!(info(&heif(b"heic", 64, 64, &[c])).is_none());
    }
}

#[test]
fn ac_hc_6_the_decoders_real_size_must_match_the_container_and_fit() {
    let i = info(&heif(b"heic", 4000, 3000, &[boxed(b"irot", &[1])]));
    // shown 3000 × 4000; a decoder that turned (3000 × 4000) or did not (4000 × 3000) agrees
    assert_eq!(check_size(3000, 4000, i), Ok(()));
    assert_eq!(check_size(4000, 3000, i), Ok(()));
    // another size is a parser differential: refused as too large, whatever it is
    assert_eq!(check_size(40_000, 30_000, i), Err(Failure::TooLarge));
    assert_eq!(check_size(3001, 4000, i), Err(Failure::TooLarge));
    // with no container size only the byte cap holds
    assert_eq!(check_size(100, 100, None), Ok(()));
    assert_eq!(check_size(30_000, 30_000, None), Err(Failure::TooLarge));
    assert_eq!(
        check_size(0, 5, None),
        Err(Failure::Damaged("no pixels".into()))
    );
}

#[test]
fn ac_hc_1_the_thumbnail_item_is_found_and_sized_from_the_container() {
    let fixture = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/quadrants-thmb.heic"),
    )
    .unwrap();
    let i = info(&fixture).expect("a readable container");
    assert_eq!((i.width, i.height), (128, 96));
    assert_eq!(i.thumb, Some((32, 24)));
    // the plain fixture has none
    assert_eq!(info(&fixture_bytes()).unwrap().thumb, None);
}

#[test]
fn ac_hc_6_hostile_thumbnail_references_are_not_followed() {
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/quadrants-thmb.heic"),
    )
    .unwrap();
    // every prefix and a byte-wise garbling of the whole file: never a panic
    for n in 0..bytes.len() {
        let _ = info(&bytes[..n]);
    }
    for at in 0..bytes.len().min(600) {
        let mut b = bytes.clone();
        b[at] ^= 0xFF;
        let _ = info(&b);
    }
}

fn fixture_named(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

/// Two items (1 the image, 2 its `thmb` thumbnail) of the sizes given, no turn.
fn with_thumbnail(main: (u32, u32), thumb: (u32, u32)) -> Vec<u8> {
    let ispe = |(w, h): (u32, u32)| full(b"ispe", &[w.to_be_bytes(), h.to_be_bytes()].concat());
    let ipco = boxed(b"ipco", &[ispe(main), ispe(thumb)].concat());
    // item 1 → property 1, item 2 → property 2
    let ipma = full(b"ipma", &[0, 0, 0, 2, 0, 1, 1, 0x81, 0, 2, 1, 0x82]);
    let iprp = boxed(b"iprp", &[ipco, ipma].concat());
    let pitm = full(b"pitm", &[0, 1]);
    // iref v0: `thmb` from item 2, one reference, to item 1
    let iref = full(b"iref", &boxed(b"thmb", &[0, 2, 0, 1, 0, 1]));
    let meta = full(b"meta", &[pitm, iprp, iref].concat());
    let ftyp = boxed(b"ftyp", &[&b"heic"[..], &[0u8; 4], &b"mif1"[..]].concat());
    [ftyp, meta].concat()
}

#[test]
fn ac_hc_1_a_thumbnail_is_taken_only_when_it_turns_like_the_image() {
    // irot on both items: the thumbnail is the image's own, turned the same
    let both = info(&fixture_named("quadrants-thmb-irot-both.heic")).unwrap();
    assert_eq!((both.width, both.height), (96, 128));
    assert_eq!(both.thumb, Some((32, 24)));
    // irot on the image only: the OS would show the thumbnail a quarter turn off
    let main = info(&fixture_named("quadrants-thmb-irot-main.heic")).unwrap();
    assert_eq!((main.width, main.height), (96, 128));
    assert_eq!(main.thumb, None);
}

#[test]
fn ac_hc_6_a_thumbnail_larger_than_the_image_is_refused() {
    assert_eq!(
        info(&with_thumbnail((100, 100), (50, 40))).unwrap().thumb,
        Some((50, 40))
    );
    assert_eq!(
        info(&with_thumbnail((100, 100), (101, 100))).unwrap().thumb,
        None
    );
    assert_eq!(
        info(&with_thumbnail((100, 100), (200, 200))).unwrap().thumb,
        None
    );
    // the same area is not larger (a turned shape)
    assert_eq!(
        info(&with_thumbnail((100, 50), (50, 100))).unwrap().thumb,
        Some((50, 100))
    );
}
