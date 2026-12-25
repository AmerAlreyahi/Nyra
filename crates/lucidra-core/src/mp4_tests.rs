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
fn mp4(ms: u32, w: u32, h: u32, moov_last: bool) -> Vec<u8> {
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

/// A film in pieces: `moov` with `mvex`, a track with `samples` entries of its own and `ms` as its
/// length, two pieces, and the table at the end (`table`: 0 none, else its version + 1).
fn in_pieces(ms: u32, samples: u32, sidx: bool, table: u8) -> (Vec<u8>, Vec<u64>) {
    let mut mvhd = vec![0u8; 100];
    mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd[16..20].copy_from_slice(&ms.to_be_bytes());
    let mut stts = vec![0u8; 8];
    stts[4..].copy_from_slice(&samples.to_be_bytes());
    let deep = [b"stts", b"stbl", b"minf", b"mdia", b"trak"]
        .iter()
        .fold(stts, |body, kind| boxed(kind, &body));
    let moov = [boxed(b"mvhd", &mvhd), deep, boxed(b"mvex", &[])].concat();
    let mut f = [boxed(b"ftyp", b"mp42\0\0\0\0isom"), boxed(b"moov", &moov)].concat();
    if sidx {
        f.extend(boxed(b"sidx", &[0u8; 24]));
    }
    let mut at = Vec::new();
    for _ in 0..2 {
        at.push(f.len() as u64);
        f.extend(boxed(b"moof", &[1u8; 40]));
        f.extend(boxed(b"mdat", &[2u8; 300]));
    }
    if table > 0 {
        let mut tfra = vec![table - 1, 0, 0, 0];
        for n in [1u32, 0, 2] {
            tfra.extend(n.to_be_bytes());
        }
        for a in &at {
            match table {
                1 => tfra.extend([0u32.to_be_bytes(), (*a as u32).to_be_bytes()].concat()),
                _ => tfra.extend([0u64.to_be_bytes(), a.to_be_bytes()].concat()),
            }
            tfra.extend([1u8; 3]);
        }
        let mut body = boxed(b"tfra", &tfra);
        let size = body.len() as u32 + 8 + 16;
        body.extend(boxed(b"mfro", &[[0u8; 4], size.to_be_bytes()].concat()));
        f.extend(boxed(b"mfra", &body));
    }
    (f, at)
}

fn read(f: &[u8]) -> Option<Pieces> {
    pieces(&mut Cursor::new(f), f.len() as u64)
}

#[test]
fn a_film_in_pieces_is_known_with_its_length_and_places() {
    for table in [1, 2] {
        let (f, at) = in_pieces(7_488, 0, false, table);
        assert_eq!(
            read(&f),
            Some(Pieces {
                length: Some(7.488),
                at
            })
        );
    }
    // no table at the end (the recorder crashed): still in pieces, the places unknown
    let (f, _) = in_pieces(7_488, 0, false, 0);
    assert_eq!(read(&f).unwrap().at, Vec::<u64>::new());
    // no length, or one of the samples in `moov` alone: not taken for the film's
    assert_eq!(read(&in_pieces(0, 0, false, 1).0).unwrap().length, None);
    assert_eq!(read(&in_pieces(2_000, 3, false, 1).0).unwrap().length, None);
}

#[test]
fn a_film_in_one_part_or_with_its_table_in_front_is_left_alone() {
    assert_eq!(read(&in_pieces(7_488, 0, true, 1).0), None);
    assert_eq!(read(&mp4(61_500, 1280, 720, false)), None);
    assert_eq!(read(&mp4(61_500, 1280, 720, true)), None);
    assert_eq!(read(b"not a film at all, just words"), None);
}

/// Cut anywhere, or any byte of it wrong: an answer or none, never a panic, places inside the file.
#[test]
fn broken_pieces_never_panic() {
    let (f, _) = in_pieces(7_488, 0, false, 2);
    for n in 0..f.len() {
        let _ = read(&f[..n]);
        for v in [0, 0x7f, 0xff] {
            let mut g = f.clone();
            g[n] = v;
            if let Some(p) = read(&g) {
                assert!(p.at.iter().all(|a| *a < g.len() as u64));
            }
        }
    }
}
