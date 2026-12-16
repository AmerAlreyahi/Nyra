// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::io::Cursor;

fn id_of(bytes: &[u8]) -> Id {
    let first = &bytes[..bytes.len().min(CHUNK as usize)];
    quick_id(
        &mut Cursor::new(bytes),
        bytes.len() as u64,
        first,
        &mut Vec::new(),
    )
    .unwrap()
}

#[test]
fn ac_lib_4_small_files_hash_whole_with_their_size() {
    let a = id_of(b"hello");
    let mut h = blake3::Hasher::new();
    h.update(&5u64.to_le_bytes());
    h.update(b"hello");
    assert_eq!(a, *h.finalize().as_bytes());
    assert_ne!(id_of(b"hello"), id_of(b"hellp"));
    assert_eq!(id_of(b""), id_of(b""));
}

#[test]
fn ac_lib_4_big_files_hash_three_chunks_only() {
    let n = (5 * CHUNK) as usize;
    let mut a: Vec<u8> = (0..n).map(|i| (i % 251) as u8).collect();
    let base = id_of(&a);
    // a byte between the chunks does not count (by design: the full hash is later)
    a[(CHUNK + 10) as usize] ^= 1;
    assert_eq!(id_of(&a), base);
    // the middle, the last chunk and the size do
    a[n / 2] ^= 1;
    assert_ne!(id_of(&a), base);
    a[n / 2] ^= 1;
    a[n - 1] ^= 1;
    assert_ne!(id_of(&a), base);
    a[n - 1] ^= 1;
    a.push(0);
    assert_ne!(id_of(&a), base);
}

/// Owner 2026-12-12: chunks of 64 KiB, three of them (192 KiB read for any big file).
#[test]
fn owner_2026_12_12_quick_id_reads_three_chunks_of_64_kib() {
    assert_eq!(CHUNK, 64 * 1024);
    // a 6 MB "photo": the id is blake3(size ‖ first 64 KiB ‖ middle 64 KiB ‖ last 64 KiB)
    let n = 6_000_000usize;
    let a: Vec<u8> = (0..n).map(|i| (i % 251) as u8 ^ (i >> 16) as u8).collect();
    let c = CHUNK as usize;
    let mut h = blake3::Hasher::new();
    h.update(&(n as u64).to_le_bytes());
    h.update(&a[..c]);
    h.update(&a[n / 2 - c / 2..n / 2 + c / 2]);
    h.update(&a[n - c..]);
    assert_eq!(id_of(&a), *h.finalize().as_bytes());
    // and only those bytes are read: a reader that counts them
    struct Counting<'a>(Cursor<&'a [u8]>, u64);
    impl Read for Counting<'_> {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            let k = self.0.read(b)?;
            self.1 += k as u64;
            Ok(k)
        }
    }
    impl Seek for Counting<'_> {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.0.seek(to)
        }
    }
    let mut r = Counting(Cursor::new(&a), 0);
    quick_id(&mut r, n as u64, &a[..c], &mut Vec::new()).unwrap();
    assert_eq!(
        r.1,
        2 * CHUNK,
        "the middle and the last chunk, nothing else"
    );
    // a file of 3 chunks or less is hashed whole
    let small = &a[..3 * c];
    let mut h = blake3::Hasher::new();
    h.update(&(small.len() as u64).to_le_bytes());
    h.update(small);
    assert_eq!(id_of(small), *h.finalize().as_bytes());
}

#[test]
fn ac_lib_4_a_file_that_shrank_is_an_error() {
    let bytes = [1u8; 100];
    let r = quick_id(
        &mut Cursor::new(&bytes[..50]),
        100,
        &bytes[..50],
        &mut Vec::new(),
    );
    assert!(r.is_err());
}

#[test]
fn hex_round_trips() {
    let id = id_of(b"x");
    assert_eq!(parse(&hex(&id)), Some(id));
    assert_eq!(parse("zz"), None);
}
