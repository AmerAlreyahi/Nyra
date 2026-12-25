// SPDX-License-Identifier: GPL-3.0-or-later
//! Owner 2026-12-23: "make it fully changed, even using different app will see it changed".
use super::*;
use crate::image::testing::{ExifEntry, animated_apng, encode, jpeg_of, jpeg_with_exif, quarters};

const W: u32 = 48;
const H: u32 = 32;

/// What an app shows of a file: the pixels, turned as its orientation says.
fn seen(file: &[u8], path: &Path) -> (Vec<u8>, u32, u32) {
    let px = image::load_from_memory(file).expect("decodes").to_rgba8();
    let o = probe(file, path).expect("reads").orientation;
    let (w, h) = px.dimensions();
    Orientation::new(o.into()).apply(px.into_raw(), w, h)
}

/// `seen` a quarter turn (or more) clockwise.
fn turn((px, w, h): (Vec<u8>, u32, u32), quarters: u8) -> (Vec<u8>, u32, u32) {
    Orientation::UPRIGHT.turned(quarters).apply(px, w, h)
}

fn jpeg_file(orientation: Option<u16>, ifd0: &[ExifEntry]) -> Vec<u8> {
    let plain = jpeg_of(&quarters(W, H), W, H);
    let mut entries = ifd0.to_vec();
    entries.extend(orientation.map(|o| ExifEntry::Short(0x0112, o)));
    match entries.is_empty() {
        true => plain,
        false => jpeg_with_exif(&plain, &entries, &[], &[], None, None),
    }
}

/// Every way up a camera writes, and none, turned by one, two and three quarters: seen exactly
/// turned, with the picture's own bytes untouched (nothing is compressed again).
#[test]
fn owner_2026_12_23_a_jpeg_is_turned_without_loss() {
    let path = Path::new("a.jpg");
    for o in [
        None,
        Some(1),
        Some(2),
        Some(3),
        Some(4),
        Some(5),
        Some(6),
        Some(7),
        Some(8),
    ] {
        let file = jpeg_file(
            o,
            &[
                ExifEntry::Ascii(0x010f, "Camera"),
                ExifEntry::Ascii(0x0132, "2024:05:06 07:08:09"),
            ],
        );
        for q in 1..4 {
            let new = turned(&file, path, q).expect("turned");
            assert_eq!(seen(&new, path), turn(seen(&file, path), q), "{o:?} by {q}");
            let tables = |f: &[u8]| f.windows(2).position(|w| w == [0xff, 0xdb]).unwrap();
            assert!(
                new[tables(&new)..] == file[tables(&file)..],
                "the same picture bytes"
            );
            assert_eq!(
                probe(&new, path).unwrap().taken,
                probe(&file, path).unwrap().taken
            );
        }
    }
    // no EXIF at all (a downloaded picture)
    let plain = jpeg_file(None, &[]);
    let new = turned(&plain, path, 1).expect("turned");
    assert_eq!(seen(&new, path), turn(seen(&plain, path), 1));
    // four turns are the file it was (its orientation was there to change)
    let start = jpeg_file(Some(1), &[]);
    let round = (0..4).fold(start.clone(), |f, _| turned(&f, path, 1).unwrap());
    assert_eq!(round, start);
}

/// The XMP copy of the orientation follows, and what comes after the picture (a second picture, a
/// phone's gain map) stays.
#[test]
fn owner_2026_12_23_a_jpegs_other_parts_stay() {
    let path = Path::new("a.jpg");
    let base = jpeg_file(Some(1), &[]);
    let packet = [
        XMP,
        b"<rdf:Description tiff:Orientation=\"1\" xmp:Rating=\"5\"/>",
    ]
    .concat();
    let mut file = base[..2].to_vec();
    push_segment(&mut file, 0xe1, &packet).unwrap();
    file.extend_from_slice(&base[2..]);
    file.extend_from_slice(b"second picture");
    let new = turned(&file, path, 1).expect("turned");
    let has = |w: &[u8]| new.windows(w.len()).any(|x| x == w);
    assert!(has(b"tiff:Orientation=\"6\" xmp:Rating=\"5\"") && new.ends_with(b"second picture"));
    assert_eq!(new.len(), file.len());
}

/// PNG: the same colours seen turned, transparency, 16 bits and small palettes included, and the
/// file's other chunks as they were.
#[test]
fn owner_2026_12_23_a_png_is_turned_without_loss() {
    let path = Path::new("a.png");
    let mut rgba = quarters(W, H);
    rgba[3] = 7; // a see-through corner
    let file = encode(&rgba, W, H, image::ImageFormat::Png);
    for q in 1..4 {
        let new = turned(&file, path, q).expect("turned");
        assert_eq!(seen(&new, path), turn(seen(&file, path), q), "by {q}");
    }
    // 1, 2 and 4 bits a pixel with an odd width, and 16 bits a colour
    for (color, depth, samples) in [
        (::png::ColorType::Indexed, ::png::BitDepth::One, 1),
        (::png::ColorType::Indexed, ::png::BitDepth::Two, 1),
        (::png::ColorType::Grayscale, ::png::BitDepth::Four, 1),
        (::png::ColorType::Rgb, ::png::BitDepth::Sixteen, 3),
    ] {
        let (w, h) = (13usize, 7usize);
        let line = (w * samples * depth as usize).div_ceil(8);
        // (the unused bits at a line's end are not picture)
        let spare = line * 8 - w * samples * depth as usize;
        let data: Vec<u8> = (0..line * h)
            .map(|i| {
                let v = (i * 73 + 41) as u8;
                if i % line == line - 1 {
                    v >> spare << spare
                } else {
                    v
                }
            })
            .collect();
        let mut file = Vec::new();
        let mut e = ::png::Encoder::new(&mut file, w as u32, h as u32);
        e.set_color(color);
        e.set_depth(depth);
        if color == ::png::ColorType::Indexed {
            e.set_palette(vec![0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255]);
        }
        e.add_text_chunk("Title".into(), "Kept".into()).unwrap();
        let mut writer = e.write_header().unwrap();
        writer.write_image_data(&data).unwrap();
        writer.finish().unwrap();
        for q in 1..4 {
            let new = turned(&file, path, q).expect("turned");
            assert_eq!(
                seen(&new, path),
                turn(seen(&file, path), q),
                "{color:?} {depth:?} by {q}"
            );
            assert!(new.windows(10).any(|x| x == b"Title\0Kept"));
        }
        let round = (0..4).fold(file.clone(), |f, _| turned(&f, path, 1).unwrap());
        assert_eq!(seen(&round, path), seen(&file, path));
    }
}

/// HEIC (iPhone): one byte changes for each turn property, and the container says the new size.
#[test]
fn owner_2026_12_23_a_heic_says_its_new_way_up() {
    let boxed = |kind: &[u8; 4], body: &[u8]| {
        [&((body.len() + 8) as u32).to_be_bytes()[..], kind, body].concat()
    };
    let heif = |props: &[Vec<u8>]| {
        let ispe = boxed(
            b"ispe",
            &[[0; 4], 40u32.to_be_bytes(), 30u32.to_be_bytes()].concat(),
        );
        let ipco = boxed(b"ipco", &[&[ispe][..], props].concat().concat());
        let n = props.len() as u8 + 1;
        let mut assoc = vec![0, 0, 0, 0, 0, 0, 0, 1, 0, 1, n];
        assoc.extend((1..=n).map(|i| 0x80 | i));
        let iprp = boxed(b"iprp", &[ipco, boxed(b"ipma", &assoc)].concat());
        let pitm = boxed(b"pitm", &[0, 0, 0, 0, 0, 1]);
        let meta = boxed(b"meta", &[&[0; 4][..], &pitm, &iprp].concat());
        [
            boxed(b"ftyp", b"heic\0\0\0\0mif1"),
            meta,
            boxed(b"mdat", &[9; 64]),
        ]
        .concat()
    };
    let irot = |a: u8| boxed(b"irot", &[a]);
    for a in 0..4 {
        let file = heif(&[irot(a)]);
        let was = sniff::info(&file).unwrap();
        for q in 1..4 {
            let new = heic(&file, q).expect("turned");
            let now = sniff::info(&new).unwrap();
            let want = Orientation::new(was.exif_orientation.into()).turned(q);
            assert_eq!(now.exif_orientation, u16::from(want.tag()));
            let changed = file.iter().zip(&new).filter(|(a, b)| a != b).count();
            assert_eq!((changed, new.len()), (1, file.len()));
        }
    }
    // no turn property, a mirror, or two that differ: left alone
    for props in [
        vec![],
        vec![irot(0), boxed(b"imir", &[0])],
        vec![irot(0), irot(1)],
    ] {
        assert_eq!(heic(&heif(&props), 1), Err(Refused::Unsupported));
    }
}

/// Kinds that cannot be turned without loss, and files cut or broken anywhere: refused, no panic.
#[test]
fn owner_2026_12_23_what_cannot_be_turned_is_refused() {
    let moving = animated_apng(8, 8, &[([255, 0, 0], 5), ([0, 255, 0], 5)], 0);
    assert_eq!(
        turned(&moving, Path::new("a.png"), 1),
        Err(Refused::Unsupported)
    );
    let gif = encode(&quarters(W, H), W, H, image::ImageFormat::Gif);
    assert_eq!(
        turned(&gif, Path::new("a.gif"), 1),
        Err(Refused::Unsupported)
    );
    let jpg = jpeg_file(Some(6), &[ExifEntry::Ascii(0x010f, "Camera")]);
    let png = encode(&quarters(W, H), W, H, image::ImageFormat::Png);
    for (file, name) in [(jpg, "a.jpg"), (png, "a.png")] {
        for cut in 0..file.len().min(700) {
            let _ = turned(&file[..cut], Path::new(name), 1);
            let mut bad = file.clone();
            bad[cut] ^= 0xff;
            let _ = turned(&bad, Path::new(name), 1);
        }
    }
}
