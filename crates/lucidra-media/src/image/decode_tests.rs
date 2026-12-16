// SPDX-License-Identifier: GPL-3.0-or-later
use super::super::testing::{self, AVIF_8X6, JXL_8X6, LEFT, RIGHT, halves, mean, near, quarters};
use super::*;
use image::ImageFormat as F;

fn src(bytes: Vec<u8>) -> Source {
    let format = Format::sniff(&bytes).expect("a known signature");
    Source::new(bytes, format)
}

/// Decodes `bytes` whole and checks size, the two halves' colours and the alpha.
fn check(bytes: Vec<u8>, w: u32, h: u32, tolerance: u8, alpha: bool) {
    let s = src(bytes);
    let head = header(&s).unwrap();
    assert_eq!((head.width, head.height), (w, h), "{:?}", s.format);
    let px = full(&s, &head).unwrap();
    assert_eq!((px.width, px.height), (w, h));
    let left = mean(&px.pixels, w, (0, 0, w / 2, h / 2));
    let right = mean(&px.pixels, w, (w / 2, 0, w / 2, h / 2));
    assert!(near(left, LEFT, tolerance), "{:?} left {left:?}", s.format);
    assert!(
        near(right, RIGHT, tolerance),
        "{:?} right {right:?}",
        s.format
    );
    assert_eq!(has_alpha(&px), alpha, "{:?} alpha", s.format);
}

#[test]
fn ac_view_9_every_raster_format_decodes() {
    let (w, h) = (16, 12);
    let opaque = halves(w, h, false);
    let clear = halves(w, h, true);
    check(testing::encode(&opaque, w, h, F::Jpeg), w, h, 12, false);
    check(testing::encode(&clear, w, h, F::Png), w, h, 0, true);
    check(testing::encode(&opaque, w, h, F::Gif), w, h, 8, false);
    check(testing::encode(&clear, w, h, F::WebP), w, h, 0, true);
    check(testing::encode(&opaque, w, h, F::Bmp), w, h, 0, false);
    check(testing::encode(&clear, w, h, F::Tiff), w, h, 0, true);
    check(testing::encode(&clear, w, h, F::Ico), w, h, 0, true);
    check(testing::encode(&clear, w, h, F::Qoi), w, h, 0, true);
}

#[test]
fn ac_view_9_tga_decodes_by_its_extension() {
    // TGA has no signature: the extension names it
    let (w, h) = (16, 12);
    let bytes = testing::encode(&halves(w, h, false), w, h, F::Tga);
    assert_eq!(Format::sniff(&bytes), None);
    let s = Source::new(bytes, Format::Tga);
    let head = header(&s).unwrap();
    let px = full(&s, &head).unwrap();
    assert!(near(mean(&px.pixels, w, (0, 0, 8, 6)), LEFT, 0));
}

#[test]
fn ac_view_9_jpeg_xl_decodes() {
    check(JXL_8X6.to_vec(), 8, 6, 2, false);
}

#[cfg(feature = "avif")]
#[test]
fn ac_view_9_avif_decodes() {
    check(AVIF_8X6.to_vec(), 8, 6, 24, false);
}

#[test]
fn ac_view_9_avif_is_named_even_without_its_decoder() {
    assert_eq!(Format::sniff(&AVIF_8X6), Some(Format::Avif));
}

#[test]
fn ac_view_9_svg_draws_at_the_size_asked() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
        <rect width="20" height="20" fill="#c86432"/>
        <rect x="20" width="20" height="20" fill="#3264c8" fill-opacity="0.5"/></svg>"##;
    let s = src(svg.to_vec());
    let head = header(&s).unwrap();
    assert_eq!((head.width, head.height), (40, 20));
    let px = screen(&s, &head, (80, 80)).unwrap();
    // never enlarged past its own size for the screen level
    assert_eq!((px.width, px.height), (40, 20));
    assert!(near(mean(&px.pixels, 40, (2, 2, 10, 10)), LEFT, 2));
    assert!(has_alpha(&px), "the half-transparent half");
    let big = full(&s, &head).unwrap();
    assert_eq!(big.width, 4096, "vector: drawn large for zoom");
}

#[test]
fn ac_view_9_gif_shows_its_first_frame() {
    use image::codecs::gif::GifEncoder;
    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new(&mut out);
        let frame = |rgb: [u8; 3]| {
            let px: Vec<u8> = (0..64)
                .flat_map(|_| [rgb[0], rgb[1], rgb[2], 255])
                .collect();
            image::Frame::new(image::RgbaImage::from_raw(8, 8, px).unwrap())
        };
        enc.encode_frames([frame([255, 0, 0]), frame([0, 0, 255])])
            .unwrap();
    }
    let s = src(out);
    let head = header(&s).unwrap();
    let px = full(&s, &head).unwrap();
    assert!(near(mean(&px.pixels, 8, (0, 0, 8, 8)), [255, 0, 0], 4));
}

#[test]
fn ac_view_4_the_header_comes_without_decoding() {
    let bytes = testing::encode(&halves(64, 32, false), 64, 32, F::Jpeg);
    let s = src(bytes);
    let h = header(&s).unwrap();
    assert_eq!((h.width, h.height, h.format), (64, 32, Format::Jpeg));
    assert_eq!(h.file_bytes, s.bytes.len() as u64);
}

#[test]
fn ac_view_4_dct_scaling_picks_the_smallest_cover() {
    // 6000 × 4000 into a 2160 × 1440 fit: 3/8 gives 2250 × 1500
    assert_eq!(dct_eighths(6000, 4000, Some((2160, 1440))), 3);
    // a small stage: 1/8
    assert_eq!(dct_eighths(6000, 4000, Some((300, 200))), 1);
    // the image is smaller than the stage: whole
    assert_eq!(dct_eighths(800, 600, Some((800, 600))), 8);
    // full level: whole when it fits MAX_SIDE, else the largest that does
    assert_eq!(dct_eighths(6000, 4000, None), 8);
    assert_eq!(dct_eighths(12000, 8000, None), 5);
}

#[test]
fn ac_view_4_the_screen_level_covers_the_stage_and_no_more() {
    let (w, h) = (640, 480);
    let bytes = testing::encode(&halves(w, h, false), w, h, F::Png);
    let s = src(bytes);
    let head = header(&s).unwrap();
    // a 100 × 100 stage: the fit is 100 × 75; halved while ≥ that: 160 × 120
    let px = screen(&s, &head, (100, 100)).unwrap();
    assert_eq!((px.width, px.height), (160, 120));
    let jpeg = src(testing::encode(&halves(w, h, false), w, h, F::Jpeg));
    let head = header(&jpeg).unwrap();
    let px = screen(&jpeg, &head, (100, 100)).unwrap();
    assert!(
        px.width >= 100 && px.height >= 75,
        "{}×{}",
        px.width,
        px.height
    );
    assert!(px.width <= 200, "DCT-scaled, not whole: {}", px.width);
}

#[test]
fn ac_view_4_halving_keeps_the_colours_and_respects_max_side() {
    let img = Rgba {
        width: 9,
        height: 4,
        pixels: halves(9, 4, false),
    };
    let small = halve_to(img, None, 4);
    assert_eq!((small.width, small.height), (4, 2));
    assert!(near(mean(&small.pixels, 4, (0, 0, 1, 1)), LEFT, 0));
}

#[test]
fn ac_view_4_the_embedded_preview_is_found_and_turned() {
    let main = testing::encode(&quarters(64, 48), 64, 48, F::Jpeg);
    let thumb = testing::encode(&quarters(16, 12), 16, 12, F::Jpeg);
    // stored as is, shown turned a quarter clockwise (6)
    let jpeg = testing::jpeg_with_exif(&main, &[], &[], &[], Some(6), Some(&thumb));
    let s = src(jpeg);
    let head = header(&s).unwrap();
    assert_eq!((head.width, head.height), (48, 64));
    let p = preview(&s, &head).expect("the IFD1 thumbnail");
    assert_eq!((p.width, p.height), (12, 16));
    // the stored top-left (red) is shown top-right
    assert!(near(mean(&p.pixels, 12, (7, 1, 4, 5)), [255, 0, 0], 40));
    // no EXIF: no preview
    let plain = src(main);
    assert!(preview(&plain, &header(&plain).unwrap()).is_none());
}

#[test]
fn ac_view_6_jpegs_with_every_orientation_tag_decode_upright() {
    // What the camera stored for an upright 32 × 16 "quarters" picture under each tag, built
    // by turning it the opposite way; decoding must give the upright picture back.
    let upright = quarters(32, 16);
    for tag in 1..=8u16 {
        let inverse = match tag {
            6 => 8,
            8 => 6,
            t => t, // 1–5 and 7 are their own inverses
        };
        let (stored, sw, sh) = Orientation::new(u32::from(inverse)).apply(upright.clone(), 32, 16);
        let jpeg = testing::encode(&stored, sw, sh, F::Jpeg);
        let jpeg = testing::jpeg_with_exif(&jpeg, &[], &[], &[], Some(tag), None);
        let s = src(jpeg);
        let head = header(&s).unwrap();
        assert_eq!((head.width, head.height), (32, 16), "tag {tag}");
        let px = full(&s, &head).unwrap();
        assert_eq!((px.width, px.height), (32, 16), "tag {tag}");
        let at = |x, y| mean(&px.pixels, 32, (x, y, 4, 4));
        assert!(
            near(at(4, 2), [255, 0, 0], 40),
            "tag {tag}: top-left {:?}",
            at(4, 2)
        );
        assert!(near(at(22, 2), [0, 255, 0], 40), "tag {tag}: top-right");
        assert!(near(at(4, 10), [0, 0, 255], 40), "tag {tag}: bottom-left");
        assert!(
            near(at(22, 10), [255, 255, 255], 40),
            "tag {tag}: bottom-right"
        );
    }
}

#[test]
fn ac_view_10_bad_files_are_errors_not_panics() {
    let dir = std::env::temp_dir().join(format!("lucidra-decode-bad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let empty = dir.join("empty.jpg");
    std::fs::write(&empty, b"").unwrap();
    assert_eq!(read(&empty).err(), Some(Error::Empty));
    assert_eq!(read(&dir.join("gone.jpg")).err(), Some(Error::Missing));
    let junk = dir.join("notes.xyz");
    std::fs::write(&junk, b"hello").unwrap();
    assert_eq!(read(&junk).err(), Some(Error::Unsupported("xyz".into())));
    // truncated JPEGs and PNGs: the header may read, the pixels must not panic
    let jpeg = testing::encode(&halves(64, 64, false), 64, 64, F::Jpeg);
    let png = testing::encode(&halves(64, 64, false), 64, 64, F::Png);
    for bytes in [
        jpeg[..jpeg.len() / 3].to_vec(),
        png[..png.len() / 2].to_vec(),
        jpeg[..20].to_vec(),
    ] {
        let s = src(bytes);
        if let Ok(h) = header(&s) {
            let _ = full(&s, &h);
            let _ = screen(&s, &h, (10, 10));
        }
    }
    // a JPEG name on junk bytes: the extension is tried and the decoder refuses
    let fake = dir.join("fake.jpg");
    std::fs::write(&fake, b"not a jpeg at all").unwrap();
    let s = read(&fake).unwrap();
    assert!(header(&s).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_view_4_fit_size_never_enlarges() {
    assert_eq!(fit_size(6000, 4000, (2560, 1440)), (2160, 1440));
    assert_eq!(fit_size(100, 50, (2560, 1440)), (100, 50));
    assert_eq!(fit_size(1, 100_000, (10, 10)), (1, 10));
}

// ---- review and breaker findings (docs/reviews/2026-12-06-image-viewer.md) ----

fn temp(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lucidra-decode-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs `f` on a thread with the default 2 MiB stack (what the pool had when the breaker
/// crashed it) and waits at most 20 s.
fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (to, from) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || to.send(f()).unwrap())
        .unwrap();
    from.recv_timeout(std::time::Duration::from_secs(20))
        .expect("finished in time")
}

#[cfg(unix)]
#[test]
fn b1_fifo_is_refused_without_blocking() {
    let dir = temp("fifo");
    let fifo = dir.join("pipe.jpg");
    if !std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .is_ok_and(|s| s.success())
    {
        eprintln!("SKIP: no mkfifo here");
        return;
    }
    let p = fifo.clone();
    let r = on_small_stack(move || read(&p).err());
    assert_eq!(r, Some(Error::Io("not a regular file".into())));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn b1_a_device_is_refused_unread() {
    let r = on_small_stack(|| read(Path::new("/dev/zero")).err());
    assert_eq!(r, Some(Error::Io("not a regular file".into())));
}

#[test]
fn b1_a_file_over_the_cap_is_refused_before_it_is_read() {
    let dir = temp("huge");
    let big = dir.join("huge.jpg");
    // (sparse: no disk is used)
    std::fs::File::create(&big)
        .unwrap()
        .set_len(MAX_FILE_BYTES + 1)
        .unwrap();
    let started = std::time::Instant::now();
    assert_eq!(read(&big).err(), Some(Error::TooLarge));
    assert!(started.elapsed().as_millis() < 500, "not read");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn b2_a_gzip_svg_is_refused_not_inflated() {
    // gzip's magic and a deflate stream: usvg would inflate it with no limit
    let gz = vec![
        0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3, 0x4b, 0x4c, 0x04, 0, 0, 0, 0, 0,
    ];
    let s = Source::new(gz, Format::Svg);
    assert_eq!(header(&s).err(), Some(Error::Unsupported("svgz".into())));
}

#[test]
fn b2_an_svg_image_reads_no_file_from_the_disk() {
    let dir = temp("href");
    let red = dir.join("red.png");
    let png = testing::encode(&[255, 0, 0, 255].repeat(16), 4, 4, F::Png);
    std::fs::write(&red, &png).unwrap();
    let options = resvg::usvg::Options::default();
    let href = red.to_string_lossy();
    // usvg's own resolver reads the path (and `/dev/zero` until memory runs out)
    let default = resvg::usvg::ImageHrefResolver::default();
    assert!((default.resolve_string)(&href, &options).is_some());
    let ours = image_resolver();
    assert!((ours.resolve_string)(&href, &options).is_none());
    // a raster in a data: URL still draws; one decoding past the cap does not
    let data = std::sync::Arc::new(png);
    assert!((ours.resolve_data)("image/png", data, &options).is_some());
    let bomb = std::sync::Arc::new(claim(
        testing::encode(&halves(16, 16, false), 16, 16, F::Jpeg),
        8_000,
        8_000,
    ));
    assert!((ours.resolve_data)("image/jpeg", bomb, &options).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

fn nested(depth: usize) -> Vec<u8> {
    let mut svg = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">"#);
    svg.push_str(&"<g>".repeat(depth));
    svg.push_str(r#"<rect width="8" height="8" fill="red"/>"#);
    svg.push_str(&"</g>".repeat(depth));
    svg.push_str("</svg>");
    svg.into_bytes()
}

#[test]
fn breaker1_a_deep_svg_is_an_error_not_a_stack_overflow() {
    for depth in [4_000, 30_000] {
        let r = on_small_stack(move || header(&src(nested(depth))).err());
        assert_eq!(r, Some(Error::TooLarge), "depth {depth}");
    }
    // the deepest allowed still draws on a 2 MiB stack
    let ok = on_small_stack(|| {
        let s = src(nested(MAX_SVG_DEPTH - 2));
        let head = header(&s)?;
        screen(&s, &head, (8, 8))
    });
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn breaker1_the_scan_sees_through_comments_cdata_and_quotes() {
    let svg = br#"<?xml version="1.0"?><!-- <g><g> --><svg a="x>y" b='<'><![CDATA[<g>]]><g/><g></g></svg>"#;
    assert_eq!(
        svg_scan(svg).unwrap(),
        SvgScan {
            depth: 2,
            text: false
        }
    );
    let entity = br#"<!DOCTYPE svg [<!ENTITY e "<g>&e;</g>">]><svg>&e;</svg>"#;
    assert!(svg_scan(entity).is_err(), "entities with markup");
    let plain = br#"<!DOCTYPE svg [<!ENTITY ns "http://www.w3.org/2000/svg">]><svg/>"#;
    assert!(svg_scan(plain).is_ok(), "Illustrator's namespace entities");
}

#[test]
fn nit_svg_text_with_a_namespace_prefix_is_seen() {
    let svg =
        br#"<svg:svg xmlns:svg="http://www.w3.org/2000/svg"><svg:text>hi</svg:text></svg:svg>"#;
    assert!(svg_scan(svg).unwrap().text);
    assert!(!svg_scan(b"<svg><textPath/></svg>").unwrap().text);
}

#[test]
fn breaker9_an_absurd_svg_size_is_clamped() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4000000000 2000000000"/>"#;
    let head = header(&src(svg.to_vec())).unwrap();
    assert_eq!((head.width, head.height), (65_535, 32_768));
}

#[test]
fn breaker4_an_image_whose_rgba_copy_passes_the_limit_is_refused() {
    // a 1 × 1 PNG whose header claims 18000 × 18000: refused from the header, at once
    let png = testing::encode(&[1, 2, 3, 255], 1, 1, F::Png);
    let mut big = png.clone();
    // IHDR's width and height (big-endian) right after the signature and the chunk head
    big[16..20].copy_from_slice(&18_000u32.to_be_bytes());
    big[20..24].copy_from_slice(&18_000u32.to_be_bytes());
    // (the chunk's CRC-32 over its type and data)
    let crc = big[12..29].iter().fold(!0u32, |mut c, &byte| {
        c ^= u32::from(byte);
        for _ in 0..8 {
            c = if c & 1 == 1 {
                (c >> 1) ^ 0xedb8_8320
            } else {
                c >> 1
            };
        }
        c
    });
    big[29..33].copy_from_slice(&(!crc).to_be_bytes());
    let started = std::time::Instant::now();
    assert_eq!(decode_image(&big, Format::Png).err(), Some(Error::TooLarge));
    assert!(started.elapsed().as_millis() < 100);
    assert!(decode_image(&png, Format::Png).is_ok());
}

#[test]
fn s2_a_jpeg_xl_bomb_is_refused_by_its_header() {
    // f32 planes: 12000² would hold ~4.6 GB; 24 MP (a camera) still decodes
    assert!(jxl_too_large(12_000, 12_000));
    assert!(!jxl_too_large(6_000, 4_000));
}

#[test]
fn breaker4_halving_never_goes_below_max_side() {
    // 200 → 100 (still ≥ 80) → resampled to 80, not halved to 50
    let img = Rgba {
        width: 200,
        height: 100,
        pixels: halves(200, 100, false),
    };
    let out = halve_to(img, None, 80);
    assert_eq!((out.width, out.height), (80, 40));
    assert!(near(mean(&out.pixels, 80, (2, 2, 30, 30)), LEFT, 2));
    // a side of 1 halves too (1 × 65535 gave a 1 × 65535 level)
    let tall = Rgba {
        width: 1,
        height: 300,
        pixels: [9, 9, 9, 255].repeat(300),
    };
    let out = halve_to(tall, None, 80);
    assert_eq!((out.width, out.height), (1, 80));
    assert!(
        out.pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [9, 9, 9, 255])
    );
}

#[test]
fn breaker4_the_full_level_size_is_known_from_the_header() {
    let h = |format, width, height| Header {
        format,
        width,
        height,
        orientation: Orientation::UPRIGHT,
        file_bytes: 1,
    };
    assert_eq!(full_long_side(&h(Format::Png, 20_000, 10_000)), MAX_SIDE);
    assert_eq!(full_long_side(&h(Format::Png, 640, 480)), 640);
    #[cfg(feature = "turbo")]
    assert_eq!(full_long_side(&h(Format::Jpeg, 12_000, 8_000)), 7_500);
}

#[cfg(feature = "turbo")]
#[test]
fn breaker5_a_truncated_jpeg_is_decoded_dct_scaled() {
    let (w, h) = (640, 480);
    let whole = testing::encode(&halves(w, h, false), w, h, F::Jpeg);
    let cut = &whole[..whole.len() * 2 / 3];
    let px = turbo(cut, Some((100, 75))).expect("a warning, not a failure");
    assert_eq!((px.width, px.height), (160, 120), "1/4 scale");
    // the rows it had are the picture
    assert!(near(mean(&px.pixels, 160, (4, 4, 30, 20)), LEFT, 12));
}

/// `jpeg` with its SOF0 size patched to `w × h` (what a crafted file claims).
fn claim(mut jpeg: Vec<u8>, w: u16, h: u16) -> Vec<u8> {
    let at = jpeg
        .windows(2)
        .position(|m| m == [0xff, 0xc0])
        .expect("baseline SOF0");
    jpeg[at + 5..at + 7].copy_from_slice(&h.to_be_bytes());
    jpeg[at + 7..at + 9].copy_from_slice(&w.to_be_bytes());
    jpeg
}

#[test]
fn breaker6_an_exif_thumbnail_claiming_a_huge_size_is_not_decoded() {
    let main = testing::encode(&quarters(64, 48), 64, 48, F::Jpeg);
    let thumb = testing::encode(&quarters(16, 12), 16, 12, F::Jpeg);
    for (w, h) in [(18_000, 13_500), (16, 9)] {
        let jpeg = testing::jpeg_with_exif(
            &main,
            &[],
            &[],
            &[],
            None,
            Some(&claim(thumb.clone(), w, h)),
        );
        let s = src(jpeg);
        let head = header(&s).unwrap();
        let started = std::time::Instant::now();
        assert!(preview(&s, &head).is_none(), "{w} × {h}");
        assert!(
            started.elapsed().as_millis() < 100,
            "refused before decoding"
        );
    }
}
