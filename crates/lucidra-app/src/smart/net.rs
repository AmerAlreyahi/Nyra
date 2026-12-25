// SPDX-License-Identifier: GPL-3.0-or-later
//! The model download's one door to the network (ADR 0022 §9): a GET, optionally from a byte
//! offset. [`Http`] is `ureq` with `User-Agent: Nyra` and nothing else of ours; tests use a local
//! server and count calls on a stand-in.
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

/// One answer: the status, the `Content-Range` header (resume) and the body.
pub struct Reply {
    pub status: u16,
    pub content_range: Option<String>,
    pub body: Box<dyn Read + Send>,
}

pub trait Net: Send + Sync {
    /// `GET url`, with `Range: bytes=<from>-` when `from` is given. Any HTTP status is a reply;
    /// only a failure to talk to the server is an error (its words).
    fn get(&self, url: &str, from: Option<u64>) -> Result<Reply, String>;
}

pub struct Http(ureq::Agent);

impl Http {
    /// HTTPS only: the release client.
    pub fn new() -> Http {
        Http::build(true)
    }

    /// For the local test server.
    pub fn insecure() -> Http {
        Http::build(false)
    }

    // ponytail: ring has no post-quantum key exchange; GitHub does not need one. Revisit with the
    // TLS stack upgrade (the updater's client has the same note).
    #[allow(deprecated)]
    fn build(https_only: bool) -> Http {
        Http(
            ureq::Agent::config_builder()
                .tls_config(
                    ureq::tls::TlsConfig::builder()
                        .unversioned_rustls_crypto_provider(Arc::new(
                            rustls::crypto::ring::default_provider(),
                        ))
                        .build(),
                )
                .user_agent("Nyra")
                .https_only(https_only)
                .http_status_as_error(false)
                .timeout_connect(Some(Duration::from_secs(15)))
                .timeout_recv_response(Some(Duration::from_secs(30)))
                .timeout_recv_body(Some(Duration::from_secs(60)))
                .build()
                .into(),
        )
    }
}

impl Default for Http {
    fn default() -> Http {
        Http::new()
    }
}

impl Net for Http {
    fn get(&self, url: &str, from: Option<u64>) -> Result<Reply, String> {
        let mut req = self.0.get(url);
        if let Some(n) = from {
            req = req.header("Range", format!("bytes={n}-"));
        }
        let resp = req.call().map_err(|e| e.to_string())?;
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
