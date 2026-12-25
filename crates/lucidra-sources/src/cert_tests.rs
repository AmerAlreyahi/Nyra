// SPDX-License-Identifier: GPL-3.0-or-later
use std::io::{Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::immich::{Fault, Immich};
use crate::subsonic::Subsonic;

/// (self-signed, for "nyra test", made for these tests and nothing else)
const ONE: (&[u8], &[u8]) = (
    include_bytes!("../tests/own/one.crt.der"),
    include_bytes!("../tests/own/one.key.der"),
);
const TWO: (&[u8], &[u8]) = (
    include_bytes!("../tests/own/two.crt.der"),
    include_bytes!("../tests/own/two.key.der"),
);

/// An Immich behind a certificate of its own; how many requests came through.
fn server(own: (&'static [u8], &'static [u8])) -> (String, Arc<AtomicUsize>) {
    use rustls::pki_types::PrivatePkcs8KeyDer;
    #[allow(deprecated)]
    let ring = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(ring)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![own.0.into()], PrivatePkcs8KeyDer::from(own.1).into())
        .unwrap();
    let config = Arc::new(config);
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("https://{}", door.local_addr().unwrap());
    let heard = Arc::new(AtomicUsize::new(0));
    let count = heard.clone();
    std::thread::spawn(move || {
        for sock in door.incoming().flatten() {
            let (config, count) = (config.clone(), count.clone());
            std::thread::spawn(move || {
                let conn = rustls::ServerConnection::new(config).unwrap();
                let mut line = rustls::StreamOwned::new(conn, sock);
                let mut buf = [0; 4096];
                while let Ok(n @ 1..) = line.read(&mut buf) {
                    count.fetch_add(1, Ordering::Relaxed);
                    let ask = String::from_utf8_lossy(&buf[..n]);
                    let body = match ask.split(' ').nth(1).unwrap() {
                        "/api/server/version" => r#"{"major":4,"minor":0,"patch":1}"#,
                        "/api/users/me" => {
                            r#"{"id":"7a7140ff-fb70-4063-acd2-ed76fbf60109","name":"Amal"}"#
                        }
                        "/api/api-keys/me" => r#"{"permissions":["asset.download"]}"#,
                        _ => r#"{"images":3,"videos":1}"#,
                    };
                    let long = body.len();
                    let _ = write!(
                        line,
                        "HTTP/1.1 200 OK\r\nContent-Length: {long}\r\n\r\n{body}"
                    );
                }
            });
        }
    });
    (base, heard)
}

#[test]
fn ac_svc_4_a_servers_own_certificate_is_refused_until_trusted_and_then_the_only_one() {
    let ((base, heard), print) = (server(ONE), Sha256::digest(ONE.0).into());
    let c = Immich::new(&base, "key");
    let not_known = Fault::Certificate {
        print,
        changed: false,
    };
    assert_eq!(c.check(), Err(not_known.clone()));
    assert_eq!(
        Immich::sign_in(&base, "a@b.c", "pw", None).err(),
        Some(not_known.clone())
    );
    assert_eq!(Subsonic::new(&base, "me", "p").check(), Err(not_known));
    assert_eq!(heard.load(Ordering::Relaxed), 0, "something was sent to it");
    // trusted: it is a server like any other
    let c = Immich::new(&base, "key").trusting(Some(print));
    let found = c.check().unwrap();
    assert_eq!((found.photos, &*found.user), (3, "Amal"));
    assert!(found.rights.download && !found.rights.upload && !found.rights.trash);
    // another in its place is not taken, and nothing said to it
    let (other, heard) = server(TWO);
    let c = Immich::new(&other, "key").trusting(Some(print));
    let new: Print = Sha256::digest(TWO.0).into();
    let changed = Fault::Certificate {
        print: new,
        changed: true,
    };
    assert_eq!(c.check(), Err(changed));
    assert_eq!(heard.load(Ordering::Relaxed), 0);
}

#[test]
fn ac_svc_4_a_print_in_words_and_back() {
    let p: Print = std::array::from_fn(|i| i as u8 * 7);
    assert!(words(&p).starts_with("00:07:0E:"));
    assert_eq!(parse(&words(&p)), Some(p));
    assert_eq!(parse(&words(&p).replace(':', "").to_lowercase()), Some(p));
    for no in ["", "00:07", "zz", &words(&p)[1..]] {
        assert_eq!(parse(no), None, "{no}");
    }
}
