// SPDX-License-Identifier: GPL-3.0-or-later
//! Downloads a model once, after the user's consent (ADR 0022 §9, AC-TAG-7b): to
//! `<models>/<name>.part`, resumable (`Range`: only a `206` that starts where we stopped is
//! appended; `200` and `416` start again), SHA-256 checked while it streams, renamed only when
//! size and hash match. A wrong hash, a short or a long file deletes the part and loads nothing.
//! It waits at the shared gate between chunks (Saver, Pause) and stops when cancelled.
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use lucidra_tag::models::Model;
use sha2::{Digest, Sha256};

use super::net::Net;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No answer from the server (its words).
    Offline(String),
    /// The server said no (404, 5xx).
    Http(u16),
    /// The connection ended early; the part is kept for the next try.
    Truncated,
    /// Longer than it should be, or the wrong size: deleted.
    Size,
    /// The hash is not the pinned one: deleted.
    Hash,
    Cancelled,
    Io(String),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Io(e.to_string())
    }
}

/// What a download is given.
pub struct Job<'a> {
    pub net: &'a dyn Net,
    pub url: &'a str,
    pub model: &'a Model,
    pub dir: &'a Path,
    pub cancel: &'a AtomicBool,
    /// Called between chunks: blocks while Saver mode or a Pause holds the work.
    pub wait: &'a dyn Fn(),
    /// Bytes received so far (the status row's "12 of 32 MB").
    pub progress: &'a dyn Fn(u64),
}

/// Downloads (or resumes) the model and returns its final path.
pub fn fetch(j: &Job) -> Result<PathBuf, Error> {
    let m = j.model;
    fs::create_dir_all(j.dir)?;
    let dest = j.dir.join(m.file);
    let part = j.dir.join(format!("{}.part", m.file));
    let mut have = fs::metadata(&part).map_or(0, |x| x.len());
    if have > m.bytes {
        let _ = fs::remove_file(&part);
        have = 0;
    }
    // (at most one restart: a 416 after a stale part)
    for _ in 0..2 {
        let reply = j
            .net
            .get(j.url, (have > 0).then_some(have))
            .map_err(Error::Offline)?;
        let append = match (reply.status, have) {
            (200, _) => false,
            (206, n) if starts_at(reply.content_range.as_deref(), n) => true,
            (416, n) if n > 0 => {
                let _ = fs::remove_file(&part);
                have = 0;
                continue;
            }
            (s, _) => return Err(Error::Http(s)),
        };
        let mut hasher = Sha256::new();
        if append {
            // (the bytes already on disk count in the hash too)
            let mut old = fs::File::open(&part)?;
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let n = old.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
        }
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(&part)?;
        let mut body = reply.body;
        let mut buf = vec![0u8; 64 * 1024];
        let mut got = if append { have } else { 0 };
        loop {
            (j.wait)();
            if j.cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let n = match body.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                // (the connection dropped: what arrived stays for the next resume)
                Err(_) => return Err(Error::Truncated),
            };
            got += n as u64;
            if got > m.bytes {
                drop(f);
                let _ = fs::remove_file(&part);
                return Err(Error::Size);
            }
            hasher.update(&buf[..n]);
            f.write_all(&buf[..n])?;
            (j.progress)(got);
        }
        f.flush()?;
        drop(f);
        if got < m.bytes {
            return Err(Error::Truncated);
        }
        let digest: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if digest != m.sha256 {
            let _ = fs::remove_file(&part);
            return Err(Error::Hash);
        }
        fs::rename(&part, &dest)?;
        return Ok(dest);
    }
    Err(Error::Truncated)
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;

// ponytail: the same check as the updater's `download::starts_at`, kept here: the updater crate
// depends on no other crate, and the app's one-model guard keeps it out of the model download.
/// `Content-Range: bytes <from>-<last>/<total>` starts at `from`.
fn starts_at(range: Option<&str>, from: u64) -> bool {
    range
        .and_then(|r| r.strip_prefix("bytes "))
        .and_then(|r| r.split(['-', '/']).next())
        .and_then(|n| n.trim().parse::<u64>().ok())
        == Some(from)
}
