// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::io::Write;
use std::sync::{Arc, Mutex};

/// Serves `film` by the piece; `spoil(n)` says how many bytes the n-th answer really has (`None`: refused).
fn serve(
    film: Vec<u8>,
    spoil: impl Fn(usize) -> Option<usize> + Send + 'static,
) -> (String, Arc<Mutex<Vec<String>>>) {
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!(
        "http://{}/v?clen={}&x=1",
        door.local_addr().unwrap(),
        film.len()
    );
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    std::thread::spawn(move || {
        for (n, mut s) in door.incoming().flatten().enumerate() {
            let mut buf = [0; 4096];
            let got = s.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..got]).to_lowercase();
            let range = head.split("range: bytes=").nth(1).unwrap_or("0-0");
            let range = range.lines().next().unwrap().to_string();
            let (a, b) = range.split_once('-').unwrap();
            let part = &film[a.parse().unwrap()..=b.parse().unwrap()];
            seen.lock().unwrap().push(range.clone());
            let _ = match spoil(n) {
                None => write!(
                    s,
                    "HTTP/1.1 403 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                ),
                Some(most) => write!(
                    s,
                    "HTTP/1.1 206 Part\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    part.len()
                )
                .and_then(|()| s.write_all(&part[..most.min(part.len())])),
            };
        }
    });
    (at, asked)
}

fn film(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i / 7 + i / 1000) as u8).collect()
}

/// The whole film, whatever its pieces and a line that breaks; from the middle too; never the whole at once.
#[test]
fn ac_yt_4_the_file_piece_by_piece() {
    let whole = film((PIECE * 2 + 12_345) as usize);
    let (at, asked) = serve(whole.clone(), |n| {
        Some(if n == 1 { 700_000 } else { usize::MAX })
    });
    let f = File::at(&at, "UA").unwrap();
    assert_eq!(f.size, whole.len() as u64);
    let mut got = Vec::new();
    f.read_from(0).read_to_end(&mut got).unwrap();
    assert!(got == whole, "{} of {}", got.len(), whole.len());
    let spans = std::mem::take(&mut *asked.lock().unwrap());
    assert_eq!(spans[0], format!("0-{}", PIECE - 1));
    assert_eq!(spans[1], format!("{PIECE}-{}", 2 * PIECE - 1));
    assert_eq!(
        spans[2],
        format!(
            "{}-{}",
            PIECE + 700_000,
            whole.len().min((2 * PIECE + 700_000) as usize) - 1
        )
    );
    let from = whole.len() - 5;
    let mut got = Vec::new();
    f.read_from(from as u64).read_to_end(&mut got).unwrap();
    assert_eq!(got, whole[from..]);
    got.clear();
    f.read_from(whole.len() as u64)
        .read_to_end(&mut got)
        .unwrap();
    assert!(got.is_empty());
}

/// A refusal ends it at once, a line that only breaks after a few tries: never without an end.
#[test]
fn ac_yt_4_a_file_that_is_refused() {
    let (at, asked) = serve(film(1000), |_| None);
    let f = File::at(&at, "UA").unwrap();
    assert!(f.read_from(0).read(&mut [0; 10]).is_err());
    assert_eq!(asked.lock().unwrap().len(), 1);
    let (at, asked) = serve(film(1000), |_| Some(0));
    let f = File::at(&at, "UA").unwrap();
    assert!(f.read_from(0).read(&mut [0; 10]).is_err());
    assert_eq!(asked.lock().unwrap().len(), TRIES as usize);
    assert!(File::at("https://a.googlevideo.com/x.m3u8", "UA").is_none());
    assert!(File::at("https://a.googlevideo.com/x?clen=0", "UA").is_none());
}
