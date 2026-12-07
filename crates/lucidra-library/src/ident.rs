// SPDX-License-Identifier: GPL-3.0-or-later
//! Asset identity (PLAN.md §6.1, ADR 0013 §3): `quick_id = blake3(size ‖ first 1 MiB ‖ middle 1
//! MiB ‖ last 1 MiB)`; a file of at most 3 MiB is hashed whole (`size ‖ bytes`). The size is
//! hashed as 8 bytes little-endian. The first chunk is the one the indexer already read for the
//! probe (one read serves both).
use std::io::{self, Read, Seek, SeekFrom};

/// One chunk.
pub const CHUNK: u64 = 1 << 20;

/// A 32-byte asset id.
pub type Id = [u8; 32];

/// The quick id of a file of `size` bytes whose first `min(size, CHUNK)` bytes are `first`; the
/// rest is read from `file` (positioned anywhere). A file that is shorter than `size` says now
/// (it changed while being read) is an error: the caller skips it this scan.
pub fn quick_id<F: Read + Seek>(
    file: &mut F,
    size: u64,
    first: &[u8],
    buf: &mut Vec<u8>,
) -> io::Result<Id> {
    let mut h = blake3::Hasher::new();
    h.update(&size.to_le_bytes());
    if first.len() as u64 != size.min(CHUNK) {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "short first chunk",
        ));
    }
    h.update(first);
    if size <= 3 * CHUNK {
        // the bytes after the first chunk, whole
        let rest = size - first.len() as u64;
        if rest > 0 {
            read_at(file, first.len() as u64, rest, buf)?;
            h.update(buf);
        }
    } else {
        read_at(file, size / 2 - CHUNK / 2, CHUNK, buf)?;
        h.update(buf);
        read_at(file, size - CHUNK, CHUNK, buf)?;
        h.update(buf);
    }
    Ok(*h.finalize().as_bytes())
}

/// Reads exactly `len` bytes at `at` into `buf` (reused: no allocation once it has grown).
fn read_at<F: Read + Seek>(file: &mut F, at: u64, len: u64, buf: &mut Vec<u8>) -> io::Result<()> {
    file.seek(SeekFrom::Start(at))?;
    buf.clear();
    let got = file.by_ref().take(len).read_to_end(buf)?;
    if got as u64 != len {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "file shrank"));
    }
    Ok(())
}

/// `id` as 64 lower-case hex digits (the `assets.id` column, cache file names).
pub fn hex(id: &Id) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(64);
    for b in id {
        s.push(DIGITS[usize::from(b >> 4)] as char);
        s.push(DIGITS[usize::from(b & 15)] as char);
    }
    s
}

/// The id of 64 hex digits (`None`: not an id).
pub fn parse(s: &str) -> Option<Id> {
    let b = s.as_bytes();
    if b.len() != 64 {
        return None;
    }
    let nib = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let mut id = [0u8; 32];
    for (i, out) in id.iter_mut().enumerate() {
        *out = nib(b[2 * i])? << 4 | nib(b[2 * i + 1])?;
    }
    Some(id)
}

#[cfg(test)]
mod tests {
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
}
