// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::io::Cursor;

fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

/// A tiny MP4 skeleton: ftyp, (mdat), moov with mvhd (`ms` at timescale 1000) and a video
/// tkhd of `w × h`; `moov_last` puts moov after mdat (a file that was not "fast started").
pub(crate) fn mp4(ms: u32, w: u32, h: u32, moov_last: bool) -> Vec<u8> {
    let mut mvhd = vec![0u8; 100];
    mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd[16..20].copy_from_slice(&ms.to_be_bytes());
    let mut tkhd = vec![0u8; 84];
    tkhd[76..80].copy_from_slice(&(w << 16).to_be_bytes());
    tkhd[80..84].copy_from_slice(&(h << 16).to_be_bytes());
    let trak = boxed(b"trak", &boxed(b"tkhd", &tkhd));
    let moov = boxed(b"moov", &[boxed(b"mvhd", &mvhd), trak].concat());
    let ftyp = boxed(b"ftyp", b"isom\0\0\0\0isom");
    let mdat = boxed(b"mdat", &[0u8; 64]);
    match moov_last {
        false => [ftyp, moov, mdat].concat(),
        true => [ftyp, mdat, moov].concat(),
    }
}

fn run(bytes: &[u8]) -> Option<Video> {
    probe(&mut Cursor::new(bytes), bytes.len() as u64)
}

#[test]
fn ac_lib_3_mp4_duration_and_size_wherever_moov_is() {
    for last in [false, true] {
        let v = run(&mp4(42_000, 1920, 1080, last)).expect("parses");
        assert_eq!(v.duration_ms, Some(42_000));
        assert_eq!(v.size, Some((1920, 1080)));
    }
}

#[test]
fn review_a_rotated_phone_video_is_portrait() {
    for (b, c) in [(0x0001_0000u32, 0xFFFF_0000u32), (0xFFFF_0000, 0x0001_0000)] {
        let mut bytes = mp4(1000, 1920, 1080, false);
        // the tkhd body: after the box headers; its matrix at 40..76 (version 0)
        let at = bytes.windows(4).position(|w| w == b"tkhd").unwrap() + 4;
        let m = at + 40;
        bytes[m..m + 4].copy_from_slice(&0u32.to_be_bytes());
        bytes[m + 4..m + 8].copy_from_slice(&b.to_be_bytes());
        bytes[m + 12..m + 16].copy_from_slice(&c.to_be_bytes());
        bytes[m + 16..m + 20].copy_from_slice(&0u32.to_be_bytes());
        assert_eq!(run(&bytes).unwrap().size, Some((1080, 1920)));
    }
    // the identity matrix (and the all-zero one of old writers): as stored
    assert_eq!(
        run(&mp4(1000, 1920, 1080, false)).unwrap().size,
        Some((1920, 1080))
    );
}

#[test]
fn ac_lib_3_truncated_or_junk_video_never_panics() {
    let full = mp4(1000, 640, 360, true);
    for cut in 0..full.len() {
        let _ = run(&full[..cut]);
    }
    assert_eq!(run(b"not a video at all, just text"), None);
    // a box claiming more than the file
    let mut bad = full.clone();
    bad[3] = 0xFF;
    let _ = run(&bad);
    // random bytes
    let mut x = 12345u32;
    let junk: Vec<u8> = (0..4096)
        .map(|_| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (x >> 16) as u8
        })
        .collect();
    let _ = run(&junk);
}
