// SPDX-License-Identifier: GPL-3.0-or-later
use std::io::Cursor;

use super::*;

/// A part: its id, then its size in eight bytes, then what is in it.
fn part(id: &[u8], body: &[u8]) -> Vec<u8> {
    let mut size = (body.len() as u64).to_be_bytes();
    size[0] = 1;
    [id, &size, body].concat()
}

fn mkv(seconds: f64) -> Vec<u8> {
    let info = [
        part(&[0x2A, 0xD7, 0xB1], &1_000_000u32.to_be_bytes()),
        part(&[0x44, 0x89], &(seconds * 1000.0).to_be_bytes()),
    ];
    let video = [
        part(&[0xB0], &1920u16.to_be_bytes()),
        part(&[0xBA], &1080u16.to_be_bytes()),
    ];
    let sound = part(&[0xAE], &part(&[0xD7], &[1]));
    let tracks = [sound, part(&[0xAE], &part(&[0xE0], &video.concat()))];
    let segment = [
        part(&[0xEC], &[0; 300]),
        part(&[0x15, 0x49, 0xA9, 0x66], &info.concat()),
        part(&[0x16, 0x54, 0xAE, 0x6B], &tracks.concat()),
        part(&[0x1F, 0x43, 0xB6, 0x75], &[7; 64]),
    ];
    let head = part(&[0x1A, 0x45, 0xDF, 0xA3], b"webm");
    [head, part(&[0x18, 0x53, 0x80, 0x67], &segment.concat())].concat()
}

fn avi() -> Vec<u8> {
    let mut b = vec![0u8; 80];
    b[..4].copy_from_slice(b"RIFF");
    b[8..16].copy_from_slice(b"AVI LIST");
    b[20..28].copy_from_slice(b"hdrlavih");
    for (at, n) in [(32, 40_000u32), (48, 150_000), (64, 640), (68, 480)] {
        b[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }
    b
}

fn read(b: &[u8]) -> Option<Video> {
    probe(&mut Cursor::new(b), b.len() as u64)
}

#[test]
fn ac_fm_1_the_length_of_mkv_and_avi() {
    let got = read(&mkv(6720.5)).unwrap();
    assert_eq!(
        (got.duration_ms, got.size),
        (Some(6_720_500), Some((1920, 1080)))
    );
    // (a stream's segment does not say its size)
    let mut b = mkv(60.0);
    let at = b
        .windows(4)
        .position(|w| w == [0x18, 0x53, 0x80, 0x67])
        .unwrap()
        + 4;
    b[at..at + 8].copy_from_slice(&[1, 255, 255, 255, 255, 255, 255, 255]);
    assert_eq!(read(&b).unwrap().duration_ms, Some(60_000));
    let got = read(&avi()).unwrap();
    assert_eq!(
        (got.duration_ms, got.size),
        (Some(6_000_000), Some((640, 480)))
    );
    assert_eq!(read(b"\0\0\0\x18ftypmp42......"), None);
}

/// Cut anywhere, or with any byte wrong, a file is read to an end: no panic, no endless walk, no length out of reach.
#[test]
fn ac_fm_1_a_damaged_file_is_read_to_an_end() {
    for whole in [mkv(60.0), avi()] {
        for n in 0..whole.len() {
            let _ = read(&whole[..n]);
            for wrong in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut b = whole.clone();
                b[n] = wrong;
                if let Some(Video {
                    duration_ms: Some(ms),
                    ..
                }) = read(&b)
                {
                    assert!(ms < 32_000_000_000);
                }
            }
        }
    }
    for bad in [f64::NAN, f64::INFINITY, -5.0, 0.0] {
        assert_eq!(read(&mkv(bad)).unwrap().duration_ms, None);
    }
}
