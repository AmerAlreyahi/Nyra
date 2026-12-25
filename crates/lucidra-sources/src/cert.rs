// SPDX-License-Identifier: GPL-3.0-or-later
//! A server with a certificate of its own making (AC-SVC-4): refused until the user trusts it, known by its
//! SHA-256 from then on, that one and no other.
use std::sync::{Arc, Mutex};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use sha2::{Digest, Sha256};
use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout, Transport,
    TransportAdapter,
};

/// A certificate's SHA-256.
pub type Print = [u8; 32];

/// `9F:2C:…`, as browsers and `openssl x509 -fingerprint -sha256` write it.
pub fn words(p: &Print) -> String {
    let two: Vec<String> = p.iter().map(|b| format!("{b:02X}")).collect();
    two.join(":")
}

/// The other way round, with or without the colons.
pub fn parse(text: &str) -> Option<Print> {
    let hex: Vec<char> = text.chars().filter(|c| *c != ':').collect();
    let (pairs, rest) = hex.as_chunks::<2>();
    let byte = |p: &[char; 2]| Some((p[0].to_digit(16)? * 16 + p[1].to_digit(16)?) as u8);
    let all: Option<Vec<u8>> = pairs.iter().map(byte).collect();
    all.filter(|_| rest.is_empty())?.try_into().ok()
}

/// Takes the certificate `only` and no other; notes the one it was shown.
#[derive(Debug)]
struct Pin {
    only: Option<Print>,
    seen: Arc<Mutex<Option<Print>>>,
    ring: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        shown: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let print: Print = Sha256::digest(shown.as_ref()).into();
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(print);
        match self.only == Some(print) {
            true => Ok(ServerCertVerified::assertion()),
            false => Err(rustls::CertificateError::ApplicationVerificationFailure.into()),
        }
    }

    // (that whoever shows it has its key too)
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let known = &self.ring.signature_verification_algorithms;
        verify_tls12_signature(message, cert, dss, known)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let known = &self.ring.signature_verification_algorithms;
        verify_tls13_signature(message, cert, dss, known)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        (self.ring.signature_verification_algorithms).supported_schemes()
    }
}

/// ureq's own TLS, with [`Pin`] in the place of the web's authorities (ureq takes no verifier).
#[derive(Debug)]
pub(crate) struct Pinned(Arc<ClientConfig>);

impl Pinned {
    /// Takes `only`; what a server shows is put in `seen`.
    pub(crate) fn new(only: Option<Print>, seen: Arc<Mutex<Option<Print>>>) -> Pinned {
        #[allow(deprecated)] // (as in `web::agent`)
        let ring = Arc::new(rustls::crypto::ring::default_provider());
        let pin = Pin {
            only,
            seen,
            ring: ring.clone(),
        };
        let config = ClientConfig::builder_with_provider(ring)
            .with_safe_default_protocol_versions()
            .expect("ring has the default versions")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(pin))
            .with_no_client_auth();
        Pinned(Arc::new(config))
    }
}

impl<In: Transport> Connector<In> for Pinned {
    type Out = Either<In, Tls>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        let Some(line) = chained else { return Ok(None) };
        if !details.needs_tls() {
            return Ok(Some(Either::A(line)));
        }
        let host = details.uri.host().unwrap_or_default();
        let host = host.trim_start_matches('[').trim_end_matches(']');
        let name = ServerName::try_from(host.to_string())
            .map_err(|_| ureq::Error::Tls("not a name of a server"))?;
        let mut conn = ClientConnection::new(self.0.clone(), name)?;
        let mut sock = TransportAdapter::new(line.boxed(), details.current_time.clone());
        sock.set_timeout(details.timeout);
        conn.complete_io(&mut sock)?;
        let config = &details.config;
        Ok(Some(Either::B(Tls {
            buffers: LazyBuffers::new(config.input_buffer_size(), config.output_buffer_size()),
            stream: StreamOwned { conn, sock },
        })))
    }
}

pub(crate) struct Tls {
    buffers: LazyBuffers,
    stream: StreamOwned<ClientConnection, TransportAdapter>,
}

impl std::fmt::Debug for Tls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tls")
    }
}

impl Transport for Tls {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        std::io::Write::write_all(&mut self.stream, &self.buffers.output()[..amount])?;
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        let got = std::io::Read::read(&mut self.stream, self.buffers.input_append_buf())?;
        self.buffers.input_appended(got);
        Ok(got > 0)
    }

    fn is_open(&mut self) -> bool {
        self.stream.get_mut().get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}

/// Whether `e` is that the server's certificate is not one to trust.
pub(crate) fn is_untrusted(e: &ureq::Error) -> bool {
    let bad = |e: &rustls::Error| matches!(e, rustls::Error::InvalidCertificate(_));
    match e {
        ureq::Error::Rustls(e) => bad(e),
        ureq::Error::Io(e) => (e.get_ref())
            .and_then(|e| e.downcast_ref::<rustls::Error>())
            .is_some_and(bad),
        _ => false,
    }
}

/// The certificate the server at `base` shows. Nothing is sent to it: the line ends there.
pub(crate) fn shown(base: &str) -> Option<Print> {
    let seen = Arc::new(Mutex::new(None));
    let _ = crate::web::agent_with(Pinned::new(None, seen.clone()))
        .get(base)
        .call();
    *seen.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
#[path = "cert_tests.rs"]
mod tests;
