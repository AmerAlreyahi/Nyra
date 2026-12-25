// SPDX-License-Identifier: GPL-3.0-or-later
//! A film's file read piece by piece: YouTube gives a request for the whole of it little more than its playing
//! speed (0.4–0.9 MB/s, 2026-12-25), one for up to 10 MB all there is (2–10 MB/s). A server's films and large
//! files come the same way: a line that breaks costs a piece, not the file.
use std::io::{self, Read};
use std::sync::Arc;
use std::time::Duration;

pub(crate) const PIECE: u64 = 10 << 20;
/// How often in a row a piece may fail before the film does.
const TRIES: u32 = 4;

type Piece = Box<dyn Read + Send>;
/// Asks for the bytes from one number to another, both in.
type Ask = dyn Fn(u64, u64) -> io::Result<Piece> + Send + Sync;

#[derive(Clone)]
pub struct File {
    /// Whose it is: two of the same name are the same.
    name: String,
    pub size: u64,
    ask: Arc<Ask>,
}

impl std::fmt::Debug for File {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "File({} bytes)", self.size)
    }
}

impl PartialEq for File {
    fn eq(&self, other: &File) -> bool {
        self.name == other.name
    }
}

impl File {
    /// The file at `url`; `None` when the address does not say how long it is (a live stream's list).
    pub(super) fn at(url: &str, agent: &str) -> Option<File> {
        let (_, asked) = url.split_once('?')?;
        let size = asked.split('&').find_map(|p| p.strip_prefix("clen="))?;
        let size = size.parse().ok().filter(|n| *n > 0)?;
        let (at, agent, web) = (url.to_string(), agent.to_string(), crate::web::agent());
        let ask = move |from, to| {
            let r = (web.get(&at))
                .config()
                .max_redirects(5)
                .build()
                .header("User-Agent", &agent)
                .header("Range", format!("bytes={from}-{to}"))
                .call()
                .map_err(io::Error::other)?;
            answered(r)
        };
        Some(File::of(url, size, ask))
    }

    /// A file of `size` bytes that `ask` reads a part of ([`answered`] tells what came of asking).
    pub(crate) fn of(
        name: &str,
        size: u64,
        ask: impl Fn(u64, u64) -> io::Result<Piece> + Send + Sync + 'static,
    ) -> File {
        File {
            name: name.into(),
            size,
            ask: Arc::new(ask),
        }
    }

    /// Its bytes from `at` on. Reading blocks.
    pub fn read_from(&self, at: u64) -> impl Read + Send + 'static {
        Body {
            file: self.clone(),
            at,
            piece: None,
            tries: 0,
        }
    }

    fn piece(&self, at: u64) -> io::Result<Piece> {
        (self.ask)(at, (at + PIECE).min(self.size) - 1)
    }
}

/// The part of a file in the answer `r`.
pub(crate) fn answered(r: ureq::http::Response<ureq::Body>) -> io::Result<Piece> {
    match r.status().as_u16() {
        206 => Ok(Box::new(r.into_body().into_reader())),
        // (not this file, not any more: asking again changes nothing)
        n @ (200 | 400..500) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("answered {n}"),
        )),
        n => Err(io::Error::other(format!("answered {n}"))),
    }
}

struct Body {
    file: File,
    at: u64,
    /// The rest of the piece that is read.
    piece: Option<Piece>,
    tries: u32,
}

impl Read for Body {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        while self.at < self.file.size && !to.is_empty() {
            let got = match &mut self.piece {
                Some(p) => p.read(to),
                None => match self.file.piece(self.at) {
                    Ok(p) => {
                        self.piece = Some(p);
                        continue;
                    }
                    Err(e) => Err(e),
                },
            };
            match got {
                Ok(n) if n > 0 => {
                    self.at += n as u64;
                    self.tries = 0;
                    return Ok(n);
                }
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Err(e),
                // the piece's end; or the line broke (a paused film's does): on from here with a new one
                end => {
                    let broke = end.err();
                    self.piece = None;
                    let whole = self.at.is_multiple_of(PIECE) || self.at == self.file.size;
                    if broke.is_none() && whole {
                        continue;
                    }
                    self.tries += 1;
                    if self.tries >= TRIES {
                        return Err(broke.unwrap_or_else(|| io::ErrorKind::UnexpectedEof.into()));
                    }
                    std::thread::sleep(Duration::from_millis(150) * self.tries);
                }
            }
        }
        Ok(0)
    }
}

#[cfg(test)]
#[path = "pieces_tests.rs"]
mod tests;
