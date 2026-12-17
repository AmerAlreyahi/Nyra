// SPDX-License-Identifier: GPL-3.0-or-later
//! Minisign checks (ADR 0026 §4): the manifest and every file must verify against a built-in key.
//! Only the pre-hashed (`ED`) signatures `minisign -S` makes are accepted.
use std::io::Read;
use std::path::Path;

use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};

use crate::error::Error;

/// `body` was signed by one of `keys` (`sig` is the text of its `.minisig`).
pub fn bytes(keys: &[PublicKey], body: &[u8], sig: &str) -> Result<(), Error> {
    let sig = Signature::decode(sig).map_err(|_| Error::Refused("signature-format"))?;
    match keys.iter().any(|k| k.verify(body, &sig, false).is_ok()) {
        true => Ok(()),
        false => Err(Error::Refused("signature")),
    }
}

/// The file at `path` has SHA-256 `sha256` (hex) and was signed by one of `keys`: one streamed
/// pass in 64 KiB chunks, nothing kept in memory.
pub fn file(keys: &[PublicKey], path: &Path, sha256: &str, sig: &str) -> Result<(), Error> {
    let sig = Signature::decode(sig).map_err(|_| Error::Refused("signature-format"))?;
    let mut stream = keys
        .iter()
        .find_map(|k| k.verify_stream(&sig).ok())
        .ok_or(Error::Refused("signature"))?;
    let mut hash = Sha256::new();
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        stream.update(&buf[..n]);
    }
    if !hex(&hash.finalize()).eq_ignore_ascii_case(sha256) {
        return Err(Error::Refused("sha256"));
    }
    stream.finalize().map_err(|_| Error::Refused("signature"))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
#[path = "verify_tests.rs"]
mod tests;
