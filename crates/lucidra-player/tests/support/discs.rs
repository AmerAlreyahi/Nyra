// SPDX-License-Identifier: GPL-3.0-or-later
//! Discs made for the tests, never committed: the small files of a DVD and of a Blu-ray, written byte by byte,
//! and the image of a DVD. Shared by the unit tests (`src/disc_tests.rs`) and `tests/discs.rs`.
#![allow(dead_code)]
use std::path::Path;

const SECTOR: usize = 2048;

fn put(b: &mut [u8], at: usize, what: &[u8]) {
    b[at..at + what.len()].copy_from_slice(what);
}

/// Seconds as a DVD writes them (25 frames a second).
fn bcd(secs: u32) -> [u8; 4] {
    let two = |n: u32| ((n / 10) << 4 | (n % 10)) as u8;
    [two(secs / 3600), two(secs / 60 % 60), two(secs % 60), 0x40]
}

/// The `.IFO` files of a DVD with these sets of titles (each title's length, s), by name.
pub fn dvd(sets: &[&[u32]]) -> Vec<(String, Vec<u8>)> {
    let count: usize = sets.iter().map(|s| s.len()).sum();
    let mut main = vec![0; SECTOR * 2];
    put(&mut main, 0, b"DVDVIDEO-VMG");
    put(&mut main, 0xC4, &1u32.to_be_bytes());
    put(&mut main, SECTOR, &(count as u16).to_be_bytes());
    let mut row = SECTOR + 8;
    let mut out = Vec::new();
    for (set, titles) in sets.iter().enumerate() {
        let mut b = vec![0; SECTOR * 3];
        put(&mut b, 0, b"DVDVIDEO-VTS");
        put(&mut b, 0xC8, &1u32.to_be_bytes());
        put(&mut b, 0xCC, &2u32.to_be_bytes());
        let n = titles.len();
        let (parts, chains) = (SECTOR, SECTOR * 2);
        put(&mut b, parts, &(n as u16).to_be_bytes());
        put(&mut b, parts + 4, &((8 + n * 12 - 1) as u32).to_be_bytes());
        put(&mut b, chains, &(n as u16).to_be_bytes());
        for (t, secs) in titles.iter().enumerate() {
            put(&mut main, row + 2, &2u16.to_be_bytes());
            put(&mut main, row + 6, &[set as u8 + 1, t as u8 + 1]);
            row += 12;
            // two chapters, both in the title's own chain
            let at = 8 + n * 4 + t * 8;
            put(&mut b, parts + 8 + t * 4, &(at as u32).to_be_bytes());
            for chapter in 0..2u16 {
                let place = parts + at + usize::from(chapter) * 4;
                put(&mut b, place, &(t as u16 + 1).to_be_bytes());
                put(&mut b, place + 2, &(chapter + 1).to_be_bytes());
            }
            let chain = 8 + n * 8 + t * 16;
            put(
                &mut b,
                chains + 8 + t * 8 + 4,
                &(chain as u32).to_be_bytes(),
            );
            put(&mut b, chains + chain + 4, &bcd(*secs));
        }
        out.push((format!("VTS_{:02}_0.IFO", set + 1), b));
    }
    out.insert(0, ("VIDEO_TS.IFO".into(), main));
    out
}

/// Writes `files` into the folder `at`.
pub fn write(at: &Path, files: &[(String, Vec<u8>)]) {
    std::fs::create_dir_all(at).unwrap();
    for (name, bytes) in files {
        std::fs::write(at.join(name), bytes).unwrap();
    }
}

/// The image of a disc called `label` with `files` in its folder `folder` (ISO 9660).
pub fn iso(label: &str, folder: &str, files: &[(String, Vec<u8>)]) -> Vec<u8> {
    fn row(name: &[u8], at: usize, len: usize, folder: bool) -> Vec<u8> {
        let mut r = vec![0; 33 + name.len() + usize::from(name.len().is_multiple_of(2))];
        r[0] = r.len() as u8;
        put(&mut r, 2, &(at as u32).to_le_bytes());
        put(&mut r, 6, &(at as u32).to_be_bytes());
        put(&mut r, 10, &(len as u32).to_le_bytes());
        put(&mut r, 14, &(len as u32).to_be_bytes());
        r[25] = if folder { 2 } else { 0 };
        r[32] = name.len() as u8;
        put(&mut r, 33, name);
        r
    }
    let (root, inner) = (18, 19);
    let mut out = vec![0; SECTOR * 20];
    let mut rows = [
        row(&[0], inner, SECTOR, true),
        row(&[1], root, SECTOR, true),
    ]
    .concat();
    for (name, bytes) in files {
        let at = out.len() / SECTOR;
        rows.extend(row(format!("{name};1").as_bytes(), at, bytes.len(), false));
        out.extend(bytes);
        out.resize(out.len().next_multiple_of(SECTOR), 0);
    }
    put(&mut out, inner * SECTOR, &rows);
    let top = [
        row(&[0], root, SECTOR, true),
        row(&[1], root, SECTOR, true),
        row(folder.as_bytes(), inner, SECTOR, true),
    ]
    .concat();
    put(&mut out, root * SECTOR, &top);
    put(&mut out, 16 * SECTOR, b"\x01CD001\x01");
    put(
        &mut out,
        16 * SECTOR + 40,
        format!("{label:<32}").as_bytes(),
    );
    put(&mut out, 16 * SECTOR + 156, &row(&[0], root, SECTOR, true));
    put(&mut out, 17 * SECTOR, b"\xffCD001\x01");
    out
}

/// A playlist of a Blu-ray: each piece's clip, and from and to (45,000 a second).
pub fn playlist(pieces: &[(&str, u32, u32)]) -> Vec<u8> {
    let mut items = Vec::new();
    for (clip, from, to) in pieces {
        // one H.264 picture track
        let mut item = [clip.as_bytes(), b"M2TS\x00\x01\x00"].concat();
        item.extend(from.to_be_bytes());
        item.extend(to.to_be_bytes());
        item.extend([0; 12]);
        item.extend([0, 30, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        item.extend([9, 1, 0x10, 0x11, 0, 0, 0, 0, 0, 0, 5, 0x1b, 0x61, 0, 0, 0]);
        items.extend((item.len() as u16).to_be_bytes());
        items.extend(item);
    }
    let list = [
        &[0, 0][..],
        &(pieces.len() as u16).to_be_bytes(),
        &[0, 0],
        &items,
    ]
    .concat();
    let info = [&14u32.to_be_bytes()[..], &[0, 1], &[0; 12]].concat();
    let start = 40 + info.len() as u32;
    let mark = [
        &[0, 1, 0, 1, 0, 0][..],
        &pieces[0].1.to_be_bytes(),
        &[0xff, 0xff, 0, 0, 0, 0],
    ]
    .concat();
    [
        b"MPLS0200",
        &start.to_be_bytes()[..],
        &(start + 4 + list.len() as u32).to_be_bytes(),
        &[0; 24],
        &info,
        &(list.len() as u32).to_be_bytes(),
        &list,
        &(mark.len() as u32).to_be_bytes(),
        &mark,
    ]
    .concat()
}

/// What a Blu-ray says of one clip that is a single H.264 track (pid 0x1011) in `packets` packets.
pub fn clip(from: u32, to: u32, packets: u32) -> Vec<u8> {
    let part = |b: Vec<u8>| [&(b.len() as u32).to_be_bytes()[..], &b].concat();
    let info = part(
        [
            &[0, 0, 1, 1, 0, 0, 0, 0][..],
            &6_000_000u32.to_be_bytes(),
            &packets.to_be_bytes(),
            &[0; 128],
            &[0, 30, 0x80],
            b"HDMV",
            &[0; 25],
        ]
        .concat(),
    );
    let sequence = part(
        [
            &[0, 1, 0, 0, 0, 0, 1, 0, 0x10, 0x01, 0, 0, 0, 0][..],
            &from.to_be_bytes(),
            &to.to_be_bytes(),
        ]
        .concat(),
    );
    let program = part(
        [
            0, 1, 0, 0, 0, 0, 1, 0, 1, 0, 0x10, 0x11, 5, 0x1b, 0x61, 0, 0, 0,
        ]
        .to_vec(),
    );
    // one place to seek to: its start
    let counts: u64 = 1 << 34 | 1 << 18 | 1;
    let places = part(
        [
            &[0, 1, 0, 1, 0x10, 0x11][..],
            &counts.to_be_bytes()[2..],
            &14u32.to_be_bytes(),
            &12u32.to_be_bytes(),
            &(from >> 18 & 0x3fff).to_be_bytes(),
            &[0; 4],
            &((from >> 8 & 0x7ff) << 17).to_be_bytes(),
        ]
        .concat(),
    );
    let mut at = 40 + info.len() as u32;
    let mut out = b"HDMV0200".to_vec();
    for len in [sequence.len(), program.len(), places.len(), 0] {
        out.extend(at.to_be_bytes());
        at += len as u32;
    }
    out.extend([0; 16]);
    [out, info, sequence, program, places, vec![0; 4]].concat()
}
