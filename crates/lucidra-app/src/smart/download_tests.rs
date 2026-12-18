// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TAG-7b / guard `ac_tag_guard_pinned_models`: the download against a local test server (the
//! real `ureq` client, plain HTTP on 127.0.0.1) and fixture files: resume, the pinned hash, a
//! flipped byte, a 404, a cut connection, a cancel.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use super::*;
use crate::smart::net::Http;

fn body() -> Vec<u8> {
    (0..300_000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect()
}

fn model(bytes: &[u8]) -> &'static Model {
    let hex: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Box::leak(Box::new(Model {
        file: "fixture.onnx",
        bytes: bytes.len() as u64,
        sha256: Box::leak(hex.into_boxed_str()),
    }))
}

/// How the server behaves for one connection.
#[derive(Clone, Copy)]
enum Mode {
    Normal,
    /// Sends only this many body bytes, then closes.
    CutAfter(usize),
    NotFound,
}

/// A server that answers each request by the next mode in `script` (then `Normal`), understands
/// `Range: bytes=N-` (206 with `Content-Range`), and counts requests.
type Served = (String, Arc<AtomicUsize>, Arc<Mutex<Vec<Option<u64>>>>);

fn serve(data: Vec<u8>, script: Vec<Mode>) -> Served {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/fixture.onnx", listener.local_addr().unwrap());
    let hits = Arc::new(AtomicUsize::new(0));
    let ranges = Arc::new(Mutex::new(Vec::new()));
    let (h, r) = (hits.clone(), ranges.clone());
    std::thread::spawn(move || {
        for (n, conn) in listener.incoming().enumerate() {
            let Ok(mut c) = conn else { continue };
            let mut head = Vec::new();
            let mut b = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && c.read(&mut b).is_ok_and(|n| n == 1) {
                head.push(b[0]);
            }
            h.fetch_add(1, Ordering::SeqCst);
            let text = String::from_utf8_lossy(&head).to_lowercase();
            let from = text
                .lines()
                .find_map(|l| l.strip_prefix("range: bytes="))
                .and_then(|v| v.trim_end_matches('-').parse::<u64>().ok());
            r.lock().unwrap().push(from);
            let mode = script.get(n).copied().unwrap_or(Mode::Normal);
            if matches!(mode, Mode::NotFound) {
                let _ = c.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                continue;
            }
            let start = from.unwrap_or(0) as usize;
            let rest = &data[start.min(data.len())..];
            let head = match from {
                Some(_) => format!(
                    "HTTP/1.1 206 Partial Content\\r\\nContent-Range: bytes {start}-{}/{}\\r\\nContent-Length: {}\\r\\nConnection: close\\r\\n\\r\\n",
                    data.len() - 1,
                    data.len(),
                    rest.len()
                )
                .replace("\\r\\n", "\r\n"),
                None => format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    rest.len()
                ),
            };
            let _ = c.write_all(head.as_bytes());
            let send = match mode {
                Mode::CutAfter(n) => &rest[..n.min(rest.len())],
                _ => rest,
            };
            let _ = c.write_all(send);
        }
    });
    (url, hits, ranges)
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nyra-dl-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

fn run(
    url: &str,
    m: &Model,
    d: &Path,
    cancel: &AtomicBool,
    got: &AtomicUsize,
) -> Result<PathBuf, Error> {
    fetch(&Job {
        net: &Http::insecure(),
        url,
        model: m,
        dir: d,
        cancel,
        wait: &|| {},
        progress: &|n| got.store(n as usize, Ordering::SeqCst),
    })
}

/// AC-TAG-7b: it downloads to `.part`, checks the pinned hash and renames only then.
#[test]
fn ac_tag_7_b_a_good_download_is_renamed_after_its_hash_matches() {
    let data = body();
    let m = model(&data);
    let (url, hits, _) = serve(data.clone(), vec![]);
    let d = dir("good");
    let got = AtomicUsize::new(0);
    let out = run(&url, m, &d, &AtomicBool::new(false), &got).unwrap();
    assert_eq!(out, d.join("fixture.onnx"));
    assert_eq!(fs::read(&out).unwrap(), data);
    assert!(!d.join("fixture.onnx.part").exists());
    assert_eq!(got.load(Ordering::SeqCst), data.len());
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

/// AC-TAG-7b: resumable. A connection that drops keeps its part; the next try asks for the rest
/// with `Range` and the whole file's hash still matches.
#[test]
fn ac_tag_7_b_a_cut_download_resumes_with_range() {
    let data = body();
    let m = model(&data);
    let (url, _, ranges) = serve(data.clone(), vec![Mode::CutAfter(100_000)]);
    let d = dir("resume");
    let got = AtomicUsize::new(0);
    assert_eq!(
        run(&url, m, &d, &AtomicBool::new(false), &got),
        Err(Error::Truncated)
    );
    let part = fs::metadata(d.join("fixture.onnx.part")).unwrap().len();
    assert!(part > 0 && part < data.len() as u64, "{part}");
    let out = run(&url, m, &d, &AtomicBool::new(false), &got).unwrap();
    assert_eq!(fs::read(out).unwrap(), data);
    assert_eq!(ranges.lock().unwrap().last().copied().flatten(), Some(part));
}

/// AC-TAG-7b / guard 4: one flipped byte, a 404, or a long file leaves nothing in the folder but
/// no model: the part is deleted and nothing is loaded.
#[test]
fn ac_tag_guard_pinned_models_a_flipped_byte_ends_with_no_file() {
    let data = body();
    let m = model(&data);
    let mut bad = data.clone();
    bad[1234] ^= 1;
    let (url, _, _) = serve(bad, vec![]);
    let d = dir("flip");
    let got = AtomicUsize::new(0);
    assert_eq!(
        run(&url, m, &d, &AtomicBool::new(false), &got),
        Err(Error::Hash)
    );
    assert!(!d.join("fixture.onnx").exists());
    assert!(!d.join("fixture.onnx.part").exists());

    let (url, _, _) = serve(data.clone(), vec![Mode::NotFound]);
    assert_eq!(
        run(&url, m, &dir("404"), &AtomicBool::new(false), &got),
        Err(Error::Http(404))
    );

    let mut long = data.clone();
    long.push(0);
    let (url, _, _) = serve(long, vec![]);
    let d = dir("long");
    assert_eq!(
        run(&url, m, &d, &AtomicBool::new(false), &got),
        Err(Error::Size)
    );
    assert!(!d.join("fixture.onnx.part").exists());
}

/// AC-TAG-7b: a cancel (Stop, the switch off) ends it; nothing is renamed.
#[test]
fn ac_tag_7_b_cancel_stops_the_download() {
    let data = body();
    let m = model(&data);
    let (url, _, _) = serve(data, vec![]);
    let d = dir("cancel");
    let cancel = AtomicBool::new(true);
    assert_eq!(
        run(&url, m, &d, &cancel, &AtomicUsize::new(0)),
        Err(Error::Cancelled)
    );
    assert!(!d.join("fixture.onnx").exists());
}
