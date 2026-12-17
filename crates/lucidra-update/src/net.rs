// SPDX-License-Identifier: GPL-3.0-or-later
//! The one door to the network. [`Net`] is what the updater needs (a GET, optionally from a byte
//! offset); [`Http`] is `ureq`; tests count calls on a stand-in (AC-UPD-3, AC-UPD-4).
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use crate::error::Error;

/// One answer: the status, the `Content-Range` header (resume), and the body to read.
pub struct Reply {
    pub status: u16,
    pub content_range: Option<String>,
    pub body: Box<dyn Read + Send>,
}

pub trait Net: Send + Sync {
    /// `GET url`, with `Range: bytes=<from>-` when `from` is given. Any HTTP status is a reply;
    /// only a failure to talk to the server is an error.
    fn get(&self, url: &str, from: Option<u64>) -> Result<Reply, Error>;
}

/// `ureq` with Nyra's fixed headers (`User-Agent: Nyra`, nothing else of ours) and timeouts.
pub struct Http(ureq::Agent);

impl Http {
    /// The release client: HTTPS only.
    pub fn new() -> Http {
        Http::build(true)
    }

    /// For the local test servers (tests and the `update-e2e` job only).
    #[cfg(any(test, feature = "update-e2e"))]
    pub fn insecure() -> Http {
        Http::build(false)
    }

    // ponytail: ring has no post-quantum key exchange (rustls marks its provider deprecated for
    // that); GitHub does not need one. Revisit with the TLS stack upgrade.
    #[allow(deprecated)]
    fn build(https_only: bool) -> Http {
        let agent = ureq::Agent::config_builder()
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .unversioned_rustls_crypto_provider(Arc::new(
                        rustls::crypto::ring::default_provider(),
                    ))
                    .build(),
            )
            .user_agent(crate::USER_AGENT)
            .https_only(https_only)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_recv_body(Some(Duration::from_secs(60)))
            .build()
            .into();
        Http(agent)
    }
}

impl Default for Http {
    fn default() -> Http {
        Http::new()
    }
}

impl Net for Http {
    fn get(&self, url: &str, from: Option<u64>) -> Result<Reply, Error> {
        let mut req = self.0.get(url);
        if let Some(n) = from {
            req = req.header("Range", format!("bytes={n}-"));
        }
        let resp = req.call().map_err(|e| Error::Offline(e.to_string()))?;
        Ok(Reply {
            status: resp.status().as_u16(),
            content_range: resp
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned),
            body: Box::new(resp.into_body().into_reader()),
        })
    }
}

/// Reads at most `limit` bytes of `r` (a longer body is refused, not truncated).
pub fn read_limited(mut r: impl Read, limit: u64) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    r.by_ref()
        .take(limit + 1)
        .read_to_end(&mut out)
        .map_err(|e| Error::Offline(e.to_string()))?;
    match out.len() as u64 > limit {
        true => Err(Error::Refused("too-large")),
        false => Ok(out),
    }
}
