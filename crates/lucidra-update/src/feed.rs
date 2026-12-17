// SPDX-License-Identifier: GPL-3.0-or-later
//! The check (ADR 0026 §3-4): fetch `nyra-update.json` and its signature, verify, compare.
use minisign_verify::PublicKey;

use crate::channel::Channel;
use crate::error::Error;
use crate::manifest::{self, Asset, Manifest};
use crate::net::{Net, read_limited};
use crate::{verify, version};

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// Nothing newer than the running version.
    UpToDate,
    /// A newer, verified release with an asset for this channel.
    Newer(Offer),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
    pub notes: String,
    pub asset: Asset,
    /// Where the asset and its `.minisig` are.
    pub url: String,
}

impl Offer {
    pub fn sig_url(&self) -> String {
        format!("{}.minisig", self.url)
    }
}

/// Fetches and checks the feed at `releases` (the releases page URL, no trailing slash).
pub fn check(
    net: &dyn Net,
    releases: &str,
    running: &str,
    channel: Channel,
    keys: &[PublicKey],
) -> Result<Found, Error> {
    let url = format!("{releases}/latest/download/nyra-update.json");
    let body = fetch(net, &url, manifest::MAX_BYTES)?;
    let sig = fetch(net, &format!("{url}.minisig"), 4096)?;
    let sig = String::from_utf8(sig).map_err(|_| Error::Refused("signature-format"))?;
    verify::bytes(keys, &body, &sig)?;
    let m: Manifest = manifest::parse(&body)?;
    if version::release(&m.version).is_none() {
        return Err(Error::Refused("version-format"));
    }
    if !version::is_newer(running, &m.version) {
        return Ok(Found::UpToDate);
    }
    let asset = m
        .assets
        .get(&channel.asset_key())
        .ok_or(Error::Refused("no-asset"))?
        .clone();
    Ok(Found::Newer(Offer {
        url: format!("{releases}/download/v{}/{}", m.version, asset.name),
        version: m.version,
        notes: m.notes,
        asset,
    }))
}

fn fetch(net: &dyn Net, url: &str, limit: u64) -> Result<Vec<u8>, Error> {
    let reply = net.get(url, None)?;
    match reply.status {
        200 => read_limited(reply.body, limit),
        s => Err(Error::Http(s)),
    }
}

#[cfg(test)]
#[path = "feed_tests.rs"]
mod tests;
