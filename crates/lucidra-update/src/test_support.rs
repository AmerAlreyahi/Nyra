// SPDX-License-Identifier: GPL-3.0-or-later
//! Test helpers: throw-away minisign keys (clearly TEST keys, made fresh in every test), a signed
//! release laid out like GitHub's, and a tiny local HTTP server that counts what it is asked.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use crate::channel::Channel;
use crate::verify::hex;

/// A TEST key pair (never the real keys; the secret half only lives in this process).
pub struct TestKey {
    pk: minisign::PublicKey,
    sk: minisign::SecretKey,
}

impl TestKey {
    pub fn new() -> TestKey {
        let kp = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        TestKey {
            pk: kp.pk,
            sk: kp.sk,
        }
    }

    /// The public half as the updater takes it.
    pub fn public(&self) -> minisign_verify::PublicKey {
        minisign_verify::PublicKey::from_base64(&self.pk.to_base64()).unwrap()
    }

    /// The text of the `.minisig` for `data`.
    pub fn sign(&self, data: &[u8]) -> String {
        minisign::sign(
            Some(&self.pk),
            &self.sk,
            std::io::Cursor::new(data),
            Some("test"),
            None,
        )
        .unwrap()
        .to_string()
    }
}

pub fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nyra-upd-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// What the server answers for a path.
#[derive(Clone, Default)]
pub struct Route {
    pub body: Vec<u8>,
    /// Answer a `Range` request with the whole body and `200` (a server without range support).
    pub ignore_range: bool,
    /// Answer a `Range` request with `416`.
    pub range_416: bool,
    /// Send only this many bytes of the first full answer, then drop the connection.
    pub cut_once_at: Option<usize>,
}

pub struct Server {
    pub base: String,
    routes: Arc<Mutex<HashMap<String, Route>>>,
    pub hits: Arc<AtomicUsize>,
    /// The `Range` headers seen, in order.
    pub ranges: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    addr: String,
}

impl Server {
    pub fn start() -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let s = Server {
            base: format!("http://{addr}"),
            routes: Arc::default(),
            hits: Arc::default(),
            ranges: Arc::default(),
            stop: Arc::default(),
            addr,
        };
        let (routes, hits, ranges, stop) = (
            s.routes.clone(),
            s.hits.clone(),
            s.ranges.clone(),
            s.stop.clone(),
        );
        std::thread::spawn(move || {
            for conn in l.incoming() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(c) = conn else { continue };
                let (routes, hits, ranges) = (routes.clone(), hits.clone(), ranges.clone());
                std::thread::spawn(move || serve(c, &routes, &hits, &ranges));
            }
        });
        s
    }

    pub fn put(&self, path: &str, route: Route) {
        self.routes.lock().unwrap().insert(path.into(), route);
    }

    pub fn put_body(&self, path: &str, body: &[u8]) {
        self.put(
            path,
            Route {
                body: body.to_vec(),
                ..Route::default()
            },
        );
    }

    pub fn requests(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }

    /// `releases` for a feed on this server.
    pub fn releases(&self) -> String {
        format!("{}/releases", self.base)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(&self.addr);
    }
}

fn serve(
    mut c: TcpStream,
    routes: &Mutex<HashMap<String, Route>>,
    hits: &AtomicUsize,
    ranges: &Mutex<Vec<String>>,
) {
    let mut buf = Vec::new();
    let mut b = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        if c.read(&mut b).unwrap_or(0) == 0 {
            return;
        }
        buf.push(b[0]);
    }
    hits.fetch_add(1, Ordering::SeqCst);
    let head = String::from_utf8_lossy(&buf).to_string();
    let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
    let range = head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case("range")
            .then(|| v.trim().to_string())
    });
    if let Some(r) = &range {
        ranges.lock().unwrap().push(r.clone());
    }
    let Some(route) = routes
        .lock()
        .unwrap()
        .get(&path.trim_start_matches("/releases").to_string())
        .cloned()
    else {
        let _ = c
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let from = range
        .as_deref()
        .and_then(|r| r.strip_prefix("bytes="))
        .and_then(|r| r.trim_end_matches('-').parse::<usize>().ok());
    let total = route.body.len();
    let reply = match from {
        Some(_) if route.range_416 => {
            b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_vec()
        }
        Some(n) if !route.ignore_range && n < total => {
            let mut r = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {n}-{}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                total - 1,
                total - n
            )
            .into_bytes();
            r.extend_from_slice(&route.body[n..]);
            r
        }
        _ => {
            let mut r =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n")
                    .into_bytes();
            r.extend_from_slice(&route.body);
            if let Some(cut) = route.cut_once_at {
                // (cut the first full answer short; later requests get the whole file)
                if let Some(r) = routes
                    .lock()
                    .unwrap()
                    .get_mut(&path.trim_start_matches("/releases").to_string())
                {
                    r.cut_once_at = None;
                }
                r.truncate(r.len() - total + cut);
            }
            r
        }
    };
    let _ = c.write_all(&reply);
}

/// A signed release of `version` for `channel` on `server` (feed and asset), like GitHub's layout.
/// Returns the asset's name.
pub fn publish(
    server: &Server,
    key: &TestKey,
    version: &str,
    channel: Channel,
    payload: &[u8],
) -> String {
    let name = format!("nyra-{}.bin", channel.word());
    let manifest = format!(
        r#"{{"version":"{version}","notes":"https://example.invalid/{version}","assets":{{"{}":{{"name":"{name}","size":{},"sha256":"{}"}}}}}}"#,
        channel.asset_key(),
        payload.len(),
        hex(&Sha256::digest(payload))
    );
    server.put_body("/latest/download/nyra-update.json", manifest.as_bytes());
    server.put_body(
        "/latest/download/nyra-update.json.minisig",
        key.sign(manifest.as_bytes()).as_bytes(),
    );
    let path = format!("/download/v{version}/{name}");
    server.put_body(&path, payload);
    server.put_body(&format!("{path}.minisig"), key.sign(payload).as_bytes());
    name
}
