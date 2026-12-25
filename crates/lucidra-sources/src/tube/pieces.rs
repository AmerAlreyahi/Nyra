// SPDX-License-Identifier: GPL-3.0-or-later
//! A film's file read piece by piece: YouTube gives a request for the whole of it little more than its playing
//! speed (0.4–0.9 MB/s, 2026-12-25), one for up to 10 MB all there is (2–10 MB/s).
use std::io::{self, Read};
use std::time::Duration;

const PIECE: u64 = 10 << 20;
/// How often in a row a piece may fail before the film does.
const TRIES: u32 = 4;

#[derive(Clone)]
pub struct File {
    url: String,
    agent: String,
    pub size: u64,
    web: ureq::Agent,
}

impl std::fmt::Debug for File {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "File({} bytes)", self.size)
    }
}

/// Two of the same address are the same.
impl PartialEq for File {
    fn eq(&self, other: &File) -> bool {
        self.url == other.url
    }
}

impl File {
    /// The file at `url`; `None` when the address does not say how long it is (a live stream's list).
    pub(super) fn at(url: &str, agent: &str) -> Option<File> {
        let (_, asked) = url.split_once('?')?;
        let size = asked.split('&').find_map(|p| p.strip_prefix("clen="))?;
        Some(File {
            size: size.parse().ok().filter(|n| *n > 0)?,
            url: url.into(),
            agent: agent.into(),
            web: crate::web::agent(),
        })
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

    fn piece(&self, at: u64) -> io::Result<Box<dyn Read + Send>> {
        let last = (at + PIECE).min(self.size) - 1;
        let r = (self.web.get(&self.url))
            .config()
            .max_redirects(5)
            .build()
            .header("User-Agent", &self.agent)
            .header("Range", format!("bytes={at}-{last}"))
            .call()
            .map_err(io::Error::other)?;
        match r.status().as_u16() {
            206 => Ok(Box::new(r.into_body().into_reader())),
            // (not this file, not any more: asking again changes nothing)
            n @ 400..500 => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("answered {n}"),
            )),
            n => Err(io::Error::other(format!("answered {n}"))),
        }
    }
}

struct Body {
    file: File,
    at: u64,
    /// The rest of the piece that is read.
    piece: Option<Box<dyn Read + Send>>,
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
