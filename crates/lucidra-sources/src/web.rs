// SPDX-License-Identifier: GPL-3.0-or-later
//! What every server's client does the same way: how a request goes out, and how a file comes in.
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ureq::config::ConfigBuilder;
use ureq::typestate::AgentScope;
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{Connector, TcpConnector};

use crate::cert::{Pinned, Print};
use crate::immich::Fault;

// ponytail: ring has no post-quantum key exchange (rustls marks its provider deprecated for that), as in
// lucidra-update.
#[allow(deprecated)]
pub(crate) fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    config().tls_config(tls).build().into()
}

/// The same, to a server that shows the certificate the user trusted (`None`: one the web's authorities know).
pub(crate) fn agent_for(trusted: Option<Print>) -> ureq::Agent {
    match trusted {
        None => agent(),
        Some(p) => agent_with(Pinned::new(Some(p), Arc::default())),
    }
}

pub(crate) fn agent_with(tls: Pinned) -> ureq::Agent {
    let line = ().chain(TcpConnector::default()).chain(tls);
    ureq::Agent::with_parts(config().build(), line, DefaultResolver::default())
}

/// Why a request had no answer: the server's certificate, or no answer at all. `at`: the server's address.
pub(crate) fn lost(e: &ureq::Error, at: &str, trusted: bool) -> Fault {
    let untrusted = crate::cert::is_untrusted(e);
    match untrusted.then(|| crate::cert::shown(at)).flatten() {
        Some(print) => Fault::Certificate {
            print,
            changed: trusted,
        },
        // (ureq's words may have the address in them)
        None => Fault::Unreachable(e.to_string().replace(at, "")),
    }
}

/// How long `bytes` may take on a slow line.
pub(crate) fn patience(bytes: u64) -> Duration {
    Duration::from_secs(60 + bytes / 50_000)
}

fn config() -> ConfigBuilder<AgentScope> {
    ureq::Agent::config_builder()
        .user_agent("Nyra")
        .http_status_as_error(false)
        // (a redirect could take the key to another host)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .max_idle_connections_per_host(8)
}

/// Why a file did not come: the server's line, or the file's own trouble (here, or there).
pub(crate) fn unsaved(e: io::Error) -> Fault {
    use io::ErrorKind as K;
    match e.kind() {
        K::PermissionDenied
        | K::NotFound
        | K::StorageFull
        | K::ReadOnlyFilesystem
        | K::FileTooLarge => Fault::Gone,
        _ => Fault::Unreachable(e.to_string()),
    }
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
