// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/icc.md AC-CM-1, -2, -4, -5. Profiles are made by `moxcms` itself (its built-in
//! Display P3 and Adobe RGB (1998) definitions, encoded to ICC v4 bytes): no third-party profile
//! file is shipped, so there is no profile licence to note. Expected colours come from a separate
//! f64 reference (published matrices), not from moxcms.
use moxcms::ColorProfile;

use super::*;

pub(crate) fn p3() -> Vec<u8> {
    ColorProfile::new_display_p3().encode().unwrap()
}
pub(crate) fn adobe() -> Vec<u8> {
    ColorProfile::new_adobe_rgb().encode().unwrap()
}
pub(crate) fn srgb() -> Vec<u8> {
    ColorProfile::new_srgb().encode().unwrap()
}

type M = [[f64; 3]; 3];
const P3_TO_XYZ: M = [
    [0.4865709, 0.2656677, 0.1982173],
    [0.2289746, 0.6917385, 0.0792869],
    [0.0, 0.0451134, 1.0439444],
];
const ADOBE_TO_XYZ: M = [
    [0.5767309, 0.1855540, 0.1881852],
    [0.2973769, 0.6273491, 0.0752741],
    [0.0270343, 0.0706872, 0.9911085],
];
const XYZ_TO_SRGB: M = [
    [3.2404542, -1.5371385, -0.4985314],
    [-0.9692660, 1.8760108, 0.0415560],
    [0.0556434, -0.2040259, 1.0572252],
];

fn mul(m: &M, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}
fn srgb_decode(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
fn srgb_encode(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// What `rgb` (0-255) of a profile with `to_xyz` and a TRC of `decode` is in sRGB (0-255).
fn reference(rgb: [u8; 3], to_xyz: &M, decode: impl Fn(f64) -> f64) -> [u8; 3] {
    let lin = rgb.map(|c| decode(f64::from(c) / 255.0));
    mul(&XYZ_TO_SRGB, mul(to_xyz, lin)).map(|c| (srgb_encode(c) * 255.0).round() as u8)
}

fn lab(rgb: [u8; 3]) -> [f64; 3] {
    let lin = rgb.map(|c| srgb_decode(f64::from(c) / 255.0));
    let xyz = mul(
        &[
            [0.4124564, 0.3575761, 0.1804375],
            [0.2126729, 0.7151522, 0.0721750],
            [0.0193339, 0.1191920, 0.9503041],
        ],
        lin,
    );
    let white = [0.95047, 1.0, 1.08883];
    let f = |t: f64| {
        if t > 216.0 / 24389.0 {
            t.cbrt()
        } else {
            (24389.0 / 27.0 * t + 16.0) / 116.0
        }
    };
    let (x, y, z) = (f(xyz[0] / white[0]), f(xyz[1]), f(xyz[2] / white[2]));
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}
/// CIE76 ΔE between two sRGB colours.
fn delta_e(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (a, b) = (lab(a), lab(b));
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn image(colours: &[[u8; 3]]) -> Rgba {
    Rgba {
        width: colours.len() as u32,
        height: 1,
        pixels: colours
            .iter()
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
    }
}
fn rgb_of(img: &Rgba, i: usize) -> [u8; 3] {
    let p = &img.pixels[i * 4..];
    [p[0], p[1], p[2]]
}

const SAMPLES: [[u8; 3]; 8] = [
    [200, 60, 40],
    [40, 180, 90],
    [70, 90, 210],
    [230, 200, 30],
    [128, 128, 128],
    [250, 250, 250],
    [20, 20, 20],
    [180, 120, 160],
];

#[test]
fn ac_cm_1_5_display_p3_lands_within_de_2_of_the_reference() {
    let mut img = image(&SAMPLES);
    assert!(to_srgb(&mut img, &p3()));
    for (i, c) in SAMPLES.iter().enumerate() {
        let want = reference(*c, &P3_TO_XYZ, srgb_decode);
        let got = rgb_of(&img, i);
        assert!(
            delta_e(got, want) < 2.0,
            "{c:?}: got {got:?}, want {want:?}"
        );
        assert!(i == 4 || i == 5 || i == 6 || got != *c, "{c:?} must move");
    }
}

#[test]
fn ac_cm_1_5_adobe_rgb_lands_within_de_2_of_the_reference() {
    let mut img = image(&SAMPLES);
    assert!(to_srgb(&mut img, &adobe()));
    for (i, c) in SAMPLES.iter().enumerate() {
        let want = reference(*c, &ADOBE_TO_XYZ, |v| v.powf(563.0 / 256.0));
        let got = rgb_of(&img, i);
        assert!(
            delta_e(got, want) < 2.0,
            "{c:?}: got {got:?}, want {want:?}"
        );
    }
}

#[test]
fn ac_cm_1_alpha_is_kept_and_a_srgb_or_missing_profile_is_not_touched() {
    let mut img = image(&SAMPLES);
    img.pixels[3] = 77;
    assert!(to_srgb(&mut img, &p3()));
    assert_eq!(img.pixels[3], 77);
    for icc in [srgb(), Vec::new()] {
        let mut img = image(&SAMPLES);
        let before = img.clone();
        assert!(!to_srgb(&mut img, &icc));
        assert_eq!(img, before);
    }
}

#[test]
fn ac_cm_1_a_big_image_converts_across_the_chunks_exactly_like_a_small_one() {
    // 100,000 px: six chunks and a ragged tail
    let colours: Vec<[u8; 3]> = (0..100_000u32)
        .map(|i| [(i % 251) as u8, (i % 241) as u8, (i % 239) as u8])
        .collect();
    let mut big = image(&colours);
    assert!(to_srgb(&mut big, &p3()));
    for i in [0usize, 1, 16_383, 16_384, 16_385, 50_000, 99_999] {
        let mut one = image(&[colours[i]]);
        to_srgb(&mut one, &p3());
        assert_eq!(rgb_of(&big, i), rgb_of(&one, 0), "pixel {i}");
    }
}

#[test]
fn ac_cm_2_a_folder_with_one_profile_builds_one_transform() {
    let mut cache = cache::Cache::default();
    let icc = p3();
    for _ in 0..50 {
        assert!(cache.get(&icc).is_some());
    }
    assert_eq!(cache.builds, 1);
    // a second profile is a second build; both stay cached
    assert!(cache.get(&adobe()).is_some());
    assert!(cache.get(&icc).is_some());
    assert_eq!(cache.builds, 2);
}

#[test]
fn ac_cm_2_the_cache_keeps_a_few_and_drops_the_least_recently_used() {
    let mut cache = cache::Cache::default();
    // distinct profiles: pad the description-free tail of a v4 profile with different bytes
    // (one encode: moxcms stamps the current time into a profile, so two encodes a second apart differ)
    let base = p3();
    let make = |n: u8| {
        let mut icc = base.clone();
        icc.extend([n; 4]);
        icc
    };
    for n in 0..cache::SLOTS as u8 {
        cache.get(&make(n));
    }
    cache.get(&make(0)); // 0 is now the newest
    cache.get(&make(100)); // evicts 1, the oldest
    let builds = cache.builds;
    cache.get(&make(0));
    assert_eq!(cache.builds, builds, "0 stayed");
    cache.get(&make(1));
    assert_eq!(cache.builds, builds + 1, "1 was dropped");
}

#[test]
fn ac_cm_2_an_unusable_profile_is_remembered_and_not_parsed_again() {
    let mut cache = cache::Cache::default();
    for _ in 0..5 {
        assert!(cache.get(b"not a profile at all").is_none());
    }
    assert_eq!(cache.builds, 1);
}

/// A JPEG-shaped byte string: SOI, the given APP2 payloads (each after the ICC signature), SOS.
fn jpeg_with(parts: &[(u8, u8, &[u8])]) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0];
    for (seq, count, data) in parts {
        let len = (2 + 14 + data.len()) as u16;
        out.extend([0xFF, 0xE2]);
        out.extend(len.to_be_bytes());
        out.extend(b"ICC_PROFILE\0");
        out.extend([*seq, *count]);
        out.extend(*data);
    }
    out.extend([0xFF, 0xDA, 0, 2, 1, 2, 3]);
    out
}

#[test]
fn ac_cm_1_a_jpeg_profile_is_found_whole_or_in_parts_in_any_order() {
    let icc = p3();
    assert_eq!(
        profile::from_jpeg(&jpeg_with(&[(1, 1, &icc)])),
        Some(icc.clone())
    );
    let (a, rest) = icc.split_at(100);
    let (b, c) = rest.split_at(200);
    let split = jpeg_with(&[(3, 3, c), (1, 3, a), (2, 3, b)]);
    assert_eq!(profile::from_jpeg(&split), Some(icc));
}

#[test]
fn ac_cm_4_a_broken_jpeg_profile_chain_is_no_profile() {
    let icc = p3();
    for broken in [
        jpeg_with(&[(1, 2, &icc)]),                  // part 2 missing
        jpeg_with(&[(1, 2, &icc), (1, 2, &icc)]),    // part 1 twice
        jpeg_with(&[(1, 2, &icc), (2, 3, &icc)]),    // disagreeing counts
        jpeg_with(&[(0, 0, &icc)]),                  // zero parts
        jpeg_with(&[(1, 1, &[])]),                   // empty
        vec![0xFF, 0xD8, 0xFF, 0xE2, 0xFF],          // cut in a header
        vec![0xFF, 0xD8, 0xFF, 0xE2, 0xFF, 0xFF, 1], // length past the end
        Vec::new(),
    ] {
        assert_eq!(profile::from_jpeg(&broken), None);
    }
    // more parts than it announced: refused at the first extra one, however many follow
    let many: Vec<(u8, u8, &[u8])> = (0..200).map(|_| (1, 1, &icc[..])).collect();
    assert_eq!(profile::from_jpeg(&jpeg_with(&many)), None);
    // over the limit: 70 parts of 64 KB
    let big = vec![7u8; 65_000];
    let parts: Vec<(u8, u8, &[u8])> = (1..=70).map(|i| (i, 70, &big[..])).collect();
    assert_eq!(profile::from_jpeg(&jpeg_with(&parts)), None);
}

fn with_header(icc: &mut [u8], at: usize, bytes: &[u8]) {
    icc[at..at + bytes.len()].copy_from_slice(bytes);
}

#[test]
fn ac_cm_4_unsupported_profiles_leave_the_pixels_alone() {
    let mut cases: Vec<(&str, Vec<u8>)> = Vec::new();
    for (name, at, bytes) in [
        ("CMYK", 16, &b"CMYK"[..]),
        ("Lab", 16, b"Lab "),
        ("grey", 16, b"GRAY"),
        ("named colour", 12, b"nmcl"),
        ("abstract", 12, b"abst"),
        ("device link", 12, b"link"),
        ("v5 iccMAX", 8, &[5, 0, 0, 0]),
    ] {
        let mut icc = p3();
        with_header(&mut icc, at, bytes);
        cases.push((name, icc));
    }
    cases.push(("garbage", vec![0x55; 4000]));
    cases.push(("over 4 MB", vec![0; profile::MAX_BYTES + 1]));
    cases.push(("one byte", vec![1]));
    for (name, icc) in cases {
        let mut img = image(&SAMPLES);
        let before = img.clone();
        assert!(!to_srgb(&mut img, &icc), "{name}");
        assert_eq!(img, before, "{name}");
    }
}

#[test]
fn ac_cm_4_a_truncated_profile_never_panics_and_never_half_converts() {
    let icc = p3();
    for len in (0..icc.len()).step_by(7) {
        let mut img = image(&SAMPLES);
        let before = img.clone();
        if !to_srgb(&mut img, &icc[..len]) {
            assert_eq!(img, before, "cut at {len}");
        }
    }
}

/// A small deterministic mutator (xorshift): bit flips, byte sets, cuts, splices and tag-table
/// edits of real profiles. `LUCIDRA_FUZZ_ITERS=2000000` runs it long (session note).
#[test]
fn ac_cm_4_5_fuzzed_profiles_never_panic_or_hang() {
    let iters: u64 = std::env::var("LUCIDRA_FUZZ_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let seeds = [p3(), adobe(), srgb()];
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let probe = image(&SAMPLES);
    let started = std::time::Instant::now();
    for _ in 0..iters {
        let mut icc = seeds[(next() % 3) as usize].clone();
        for _ in 0..=next() % 6 {
            let at = (next() as usize) % icc.len();
            match next() % 5 {
                0 => icc[at] ^= 1 << (next() % 8),
                1 => icc[at] = next() as u8,
                2 => icc.truncate(at.max(1)),
                3 => icc
                    .splice(at..at, (0..next() % 64).map(|_| next() as u8))
                    .for_each(drop),
                // the header and tag table are where the sizes and offsets live
                _ => {
                    let at = (next() as usize) % icc.len().min(256);
                    icc[at] = 0xFF;
                }
            }
        }
        let mut img = probe.clone();
        let converted = to_srgb(&mut img, &icc);
        assert!(converted || img == probe, "a refusal must leave the pixels");
    }
    // no mutation of a 500-byte profile may take seconds (a hang would fail here, not pass)
    assert!(started.elapsed().as_millis() < 60_000 + iters as u128 * 20);
}

#[test]
fn ac_cm_3_a_multi_megapixel_image_converts_on_threads_exactly_like_one_pixel() {
    let n = 4_100_000usize;
    let mut big = Rgba {
        width: 4100,
        height: 1000,
        pixels: (0..n * 4).map(|i| (i * 13 % 253) as u8).collect(),
    };
    let src = big.clone();
    assert!(to_srgb(&mut big, &p3()));
    for i in [0usize, 1_025_000, 1_025_001, 2_050_000, 4_099_999] {
        let mut one = image(&[[
            src.pixels[i * 4],
            src.pixels[i * 4 + 1],
            src.pixels[i * 4 + 2],
        ]]);
        to_srgb(&mut one, &p3());
        assert_eq!(rgb_of(&big, i), rgb_of(&one, 0), "pixel {i}");
        assert_eq!(big.pixels[i * 4 + 3], src.pixels[i * 4 + 3]);
    }
}

/// sRGB primaries with a tone curve that is sRGB except under 6 % (a profile the five mid-range
/// probes alone would call sRGB).
fn srgb_but_for_the_darks(darks: f64) -> Vec<u8> {
    use moxcms::ToneReprCurve;
    let mut p = ColorProfile::new_srgb();
    let lut: Vec<u16> = (0..16384)
        .map(|i| {
            let x = f64::from(i) / 16383.0;
            let lin = srgb_decode(x);
            ((if x < 0.06 { lin * darks } else { lin }) * 65535.0).round() as u16
        })
        .collect();
    p.red_trc = Some(ToneReprCurve::Lut(lut.clone()));
    p.green_trc = Some(ToneReprCurve::Lut(lut.clone()));
    p.blue_trc = Some(ToneReprCurve::Lut(lut));
    p.cicp = None;
    p.encode().unwrap()
}

#[test]
fn ac_cm_1_a_profile_that_differs_only_in_the_darks_is_not_taken_for_srgb() {
    // control: the same curve without the dark change is sRGB, the five mid probes see nothing
    assert!(!to_srgb(&mut image(&SAMPLES), &srgb_but_for_the_darks(1.0)));
    let mut img = image(&[[10, 10, 10], [250, 250, 250]]);
    assert!(to_srgb(&mut img, &srgb_but_for_the_darks(0.5)));
    assert!(rgb_of(&img, 0)[0] < 15, "{:?}", rgb_of(&img, 0));
}

#[test]
fn ac_cm_2_a_hash_collision_never_gives_one_profile_the_others_transform() {
    let mut cache = cache::Cache::with_hash(|_| (1, 1));
    let (a, b) = (p3(), adobe());
    let (ta, tb) = (cache.get(&a).unwrap(), cache.get(&b).unwrap());
    assert_eq!(cache.builds, 2);
    assert!(!std::sync::Arc::ptr_eq(&ta, &tb));
}

#[test]
fn ac_cm_3_the_thread_split_never_makes_a_fifth_part() {
    for px in [
        4_000_000usize,
        4_000_001,
        4_000_002,
        4_000_003,
        4_000_005,
        5_999_999,
        24_000_000,
    ] {
        let part = transform::part_bytes(px * 4);
        assert_eq!(part % 4, 0);
        assert!(
            (px * 4).div_ceil(part) <= transform::PARALLEL_WAYS,
            "{px} px"
        );
    }
}

#[test]
#[ignore = "writes tests/fixtures/display-p3.icc, the profile the HEIC fixture embeds"]
fn write_display_p3_profile() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/display-p3.icc");
    std::fs::write(path, p3()).unwrap();
}
