// SPDX-License-Identifier: GPL-3.0-or-later
//! What every server's client does the same way: how a request goes out, and how a file comes in.
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

// ponytail: ring has no post-quantum key exchange (rustls marks its provider deprecated for that), as in
// lucidra-update. A server with a certificate of its own making is refused: offer to trust it when asked.
#[allow(deprecated)]
pub(crate) fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent("Nyra")
        .http_status_as_error(false)
        // (a redirect could take the key to another host)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .max_idle_connections_per_host(8)
        .build()
        .into()
}

/// Writes `body` to `to`, whole or not at all, no more than `most` bytes; `stop` ends it between two chunks.
pub(crate) fn save(
    mut body: impl Read,
    to: &Path,
    most: u64,
    stop: &dyn Fn() -> bool,
) -> io::Result<()> {
    let part = to.with_extension(format!("part{:?}", std::thread::current().id()));
    let done = (|| {
        let mut file = own_file(&part)?;
        let (mut chunk, mut got) = (vec![0; 128 << 10], 0);
        loop {
            if stop() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let n = body.read(&mut chunk)?;
            got += n as u64;
            match n {
                0 => break,
                _ if got > most => return Err(io::ErrorKind::FileTooLarge.into()),
                n => file.write_all(&chunk[..n])?,
            }
        }
        drop(file);
        std::fs::rename(&part, to)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// A new file only this user can read.
fn own_file(at: &Path) -> io::Result<std::fs::File> {
    let mut how = std::fs::OpenOptions::new();
    how.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    how.open(at)
}
