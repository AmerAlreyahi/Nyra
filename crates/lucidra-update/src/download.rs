// SPDX-License-Identifier: GPL-3.0-or-later
//! The background download (ADR 0026 §6): `<updates>/<version>/<name>.part`, a 64 KiB buffer,
//! resume with `Range` (only a `206` whose `Content-Range` starts where we stopped is appended;
//! `200` and `416` restart from 0), renamed to its final name only after SHA-256 and the signature
//! check. A file that fails either check is deleted.
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use minisign_verify::PublicKey;

use crate::error::Error;
use crate::feed::Offer;
use crate::net::{Net, read_limited};
use crate::verify;

/// What the caller watches and says while a download runs (the shell's progress and Pause).
pub struct Hooks<'a> {
    /// The offer found, before its download starts.
    pub on_offer: &'a dyn Fn(&Offer),
    /// `(received, total)` bytes: at most every 1 % and every 250 ms, whichever is rarer, and
    /// once at the start (the resumed `.part`) and at the end.
    pub on_bytes: &'a dyn Fn(u64, u64),
    /// Set to stop: the `.part` stays for the `Range` resume ([`Error::Cancelled`]).
    pub cancel: &'a AtomicBool,
}

static NEVER: AtomicBool = AtomicBool::new(false);

impl Hooks<'static> {
    /// No watcher, no cancel.
    pub fn none() -> Hooks<'static> {
        Hooks {
            on_offer: &|_| {},
            on_bytes: &|_, _| {},
            cancel: &NEVER,
        }
    }
}

/// Where `offer`'s file is staged.
pub fn staged_path(updates: &Path, offer: &Offer) -> PathBuf {
    updates.join(&offer.version).join(&offer.asset.name)
}

/// The saved signature beside a staged file (checked again right before apply).
pub fn sig_path(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(".minisig");
    PathBuf::from(s)
}

/// Downloads (or resumes) `offer` into `updates`, verifies it, and returns its final path. Older
/// staged versions are deleted.
pub fn fetch(
    net: &dyn Net,
    updates: &Path,
    offer: &Offer,
    keys: &[PublicKey],
    hooks: &Hooks,
) -> Result<PathBuf, Error> {
    let dest = staged_path(updates, offer);
    let sig = signature(net, offer)?;
    if dest.is_file() && verify::file(keys, &dest, &offer.asset.sha256, &sig).is_ok() {
        return Ok(dest);
    }
    let dir = dest.parent().ok_or(Error::NotWritable)?;
    fs::create_dir_all(dir)?;
    prune_others(updates, &offer.version);
    let part = dest.with_file_name(format!("{}.part", offer.asset.name));
    (hooks.on_offer)(offer);
    receive(net, &offer.url, &part, offer.asset.size, hooks)?;
    if let Err(e) = verify::file(keys, &part, &offer.asset.sha256, &sig) {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    fs::write(sig_path(&dest), &sig)?;
    fs::rename(&part, &dest)?;
    Ok(dest)
}

fn signature(net: &dyn Net, offer: &Offer) -> Result<String, Error> {
    let reply = net.get(&offer.sig_url(), None)?;
    match reply.status {
        200 => String::from_utf8(read_limited(reply.body, 4096)?)
            .map_err(|_| Error::Refused("signature-format")),
        s => Err(Error::Http(s)),
    }
}

/// Appends to `part` until it is `size` bytes (a short body keeps the `.part` for the next try).
fn receive(net: &dyn Net, url: &str, part: &Path, size: u64, hooks: &Hooks) -> Result<(), Error> {
    let mut have = fs::metadata(part).map_or(0, |m| m.len());
    if have > size {
        let _ = fs::remove_file(part);
        have = 0;
    }
    // (at most one restart: a 416 after a stale `.part`)
    for _ in 0..2 {
        if have == size {
            return Ok(());
        }
        let reply = net.get(url, (have > 0).then_some(have))?;
        let append = match (reply.status, have) {
            (200, _) => false,
            (206, n) if starts_at(reply.content_range.as_deref(), n) => true,
            (416, n) if n > 0 => {
                let _ = fs::remove_file(part);
                have = 0;
                continue;
            }
            (s, _) => return Err(Error::Http(s)),
        };
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(part)?;
        let mut body = reply.body;
        let mut buf = vec![0u8; 64 * 1024];
        let mut got = if append { have } else { 0 };
        let mut said = Said::new(got, size);
        (hooks.on_bytes)(got, size);
        loop {
            if hooks.cancel.load(Ordering::Relaxed) {
                f.flush()?;
                return Err(Error::Cancelled);
            }
            let n = match body.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                // (the connection dropped: what arrived stays for the next resume)
                Err(_) => return Err(Error::Truncated),
            };
            got += n as u64;
            if got > size {
                drop(f);
                let _ = fs::remove_file(part);
                return Err(Error::Refused("size"));
            }
            f.write_all(&buf[..n])?;
            if said.due(got) {
                (hooks.on_bytes)(got, size);
            }
        }
        f.flush()?;
        (hooks.on_bytes)(got, size);
        return match got == size {
            true => Ok(()),
            false => Err(Error::Truncated),
        };
    }
    Err(Error::Truncated)
}

/// When progress is worth saying: 1 % further and 250 ms later than the last time.
struct Said {
    at: Instant,
    got: u64,
    step: u64,
}

impl Said {
    fn new(got: u64, size: u64) -> Said {
        Said {
            at: Instant::now(),
            got,
            step: (size / 100).max(1),
        }
    }

    fn due(&mut self, got: u64) -> bool {
        let due = got - self.got >= self.step && self.at.elapsed() >= Duration::from_millis(250);
        if due {
            (self.at, self.got) = (Instant::now(), got);
        }
        due
    }
}

/// `Content-Range: bytes <from>-<last>/<total>` starts at `from` (the model download uses it too).
pub fn starts_at(range: Option<&str>, from: u64) -> bool {
    range
        .and_then(|r| r.strip_prefix("bytes "))
        .and_then(|r| r.split(['-', '/']).next())
        .and_then(|n| n.trim().parse::<u64>().ok())
        == Some(from)
}

/// Deletes every staged version folder but `keep` (one version is kept).
fn prune_others(updates: &Path, keep: &str) {
    let Ok(rd) = fs::read_dir(updates) else {
        return;
    };
    for e in rd.flatten() {
        if e.path().is_dir() && e.file_name() != keep {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

/// Deletes everything staged (the switch was turned off; a staged file that no longer verifies).
pub fn discard(updates: &Path) {
    prune_others(updates, "");
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;
