// SPDX-License-Identifier: GPL-3.0-or-later
//! `nyra-update.json` (ADR 0026 §3): the version and, per `<channel>-<os>-<arch>`, the asset's file
//! name, size and SHA-256. It is signed as a whole; a manifest is parsed only after it verified.
use std::collections::BTreeMap;

use serde::Deserialize;

use crate::error::Error;

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub version: String,
    /// The release page (opened only when the user asks).
    #[serde(default)]
    pub notes: String,
    pub assets: BTreeMap<String, Asset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    /// Lower-case hex SHA-256 of the file.
    pub sha256: String,
}

impl Asset {
    /// A plain file name (no path parts: it is joined to a folder) and a well-formed digest.
    fn sane(&self) -> bool {
        let n = &self.name;
        !n.is_empty()
            && n != "."
            && n != ".."
            && !n.contains(['/', '\\', ':', '\0'])
            && self.size > 0
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
    }
}

/// Largest manifest accepted (it is ~1 KB).
pub const MAX_BYTES: u64 = 64 * 1024;

pub fn parse(bytes: &[u8]) -> Result<Manifest, Error> {
    let m: Manifest = serde_json::from_slice(bytes).map_err(|e| Error::Manifest(e.to_string()))?;
    match m.assets.values().all(Asset::sane) {
        true => Ok(m),
        false => Err(Error::Refused("asset-name")),
    }
}
