// SPDX-License-Identifier: GPL-3.0-or-later
//! Asset identity (PLAN.md §6.1, ADR 0013 §3): `quick_id = blake3(size ‖ first 64 KiB ‖ middle
//! 64 KiB ‖ last 64 KiB)`; a file of at most 192 KiB is hashed whole (`size ‖ bytes`). The size is
//! hashed as 8 bytes little-endian. The first chunk is the one the indexer already read for the
//! probe (one read serves both). 64 KiB, not PLAN's 1 MiB (owner, 2026-12-12): a 6 MB photo costs
//! 192 KiB of reads instead of 3 MiB; the id is provisional by design (`full_hash` later splits
//! the rare collision). Catalogs made with 1 MiB chunks are re-keyed by migration 3 (`db.rs`).
use std::io::{self, Read, Seek, SeekFrom};

/// One chunk (64 KiB; was 1 MiB until catalog migration 3).
pub const CHUNK: u64 = 64 << 10;

/// A 32-byte asset id.
pub type Id = [u8; 32];

/// The id of a text (a link's picture is kept under it).
pub fn of_text(text: &str) -> Id {
    *blake3::hash(text.as_bytes()).as_bytes()
}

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
#[path = "ident_tests.rs"]
mod tests;
