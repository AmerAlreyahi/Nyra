// SPDX-License-Identifier: GPL-3.0-or-later
//! Hands the film to the TV: a small web server that is only there while something is cast. It gives out the few
//! things put into it ([`Door::put`]) at addresses nobody can guess, to the one TV they are for, and only to read.
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A film made in pieces while it plays.
pub const HLS: &str = "application/x-mpegurl";
const TS: &str = "video/mp2t";
/// The TV has a few lines open at once, never many.
const LINES: usize = 32;
const QUIET: Duration = Duration::from_secs(60);
/// A piece that isn't made by now won't be.
const MADE: Duration = Duration::from_secs(25);
/// Pieces kept behind the one the TV asks for (it goes back a little without a new start).
pub const BEHIND: u32 = 75;

/// A film being made: pieces `s0.ts`, `s1.ts`, … appear in `folder`, whole from the moment they are there.
#[derive(Debug)]
pub struct Made {
    pub folder: PathBuf,
    /// How long a piece is, and the whole, in seconds.
    pub piece: f64,
    pub length: f64,
    /// The newest piece asked for; the maker stays near it (it is in the folder's [`WANTED`] too).
    wanted: AtomicU32,
    /// Nothing more comes: the maker ended, well or badly.
    over: AtomicBool,
}

/// The file in the folder that tells the maker how far the TV is.
pub const WANTED: &str = "wanted";

impl Made {
    pub fn new(folder: PathBuf, piece: f64, length: f64) -> Made {
        Made {
            folder,
            piece,
            length: length.max(0.1),
            wanted: AtomicU32::new(0),
            over: AtomicBool::new(false),
        }
    }

    pub fn end(&self) {
        self.over.store(true, Ordering::Relaxed);
    }

    pub fn wanted(&self) -> u32 {
        self.wanted.load(Ordering::Relaxed)
    }

    /// How far it is made, in seconds from its start.
    pub fn until(&self) -> f64 {
        let mut n = self.wanted();
        while self.at(n).exists() {
            n += 1;
        }
        (f64::from(n) * self.piece).min(self.length)
    }

    fn at(&self, n: u32) -> PathBuf {
        self.folder.join(format!("s{n}.ts"))
    }

    /// (a last one of next to nothing may never be made)
    fn pieces(&self) -> u32 {
        ((self.length - 0.25) / self.piece).ceil().max(1.0) as u32
    }

    /// The whole film's list, written before its pieces are made.
    fn list(&self) -> String {
        let mut text = format!(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{}\n#EXT-X-MEDIA-SEQUENCE:0\n\
             #EXT-X-PLAYLIST-TYPE:VOD\n",
            self.piece.ceil() as u32
        );
        for n in 0..self.pieces() {
            let long = (self.length - f64::from(n) * self.piece).min(self.piece);
            text += &format!("#EXTINF:{long:.4},\ns{n}.ts\n");
        }
        text + "#EXT-X-ENDLIST\n"
    }

    /// Waits for piece `n`; the ones far behind it go.
    fn piece(&self, n: u32, stop: &AtomicBool) -> Option<PathBuf> {
        let before = self.wanted.fetch_max(n, Ordering::Relaxed);
        if n > before || !self.folder.join(WANTED).exists() {
            let _ = std::fs::write(self.folder.join(WANTED), n.to_string());
            for old in before.saturating_sub(BEHIND)..n.saturating_sub(BEHIND) {
                let _ = std::fs::remove_file(self.at(old));
            }
        }
        let at = self.at(n);
        let end = Instant::now() + MADE;
        while !at.exists() {
            let over = self.over.load(Ordering::Relaxed) && !at.exists();
            if over || stop.load(Ordering::Relaxed) || Instant::now() > end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Some(at)
    }
}

/// Something to hand out.
#[derive(Debug, Clone)]
pub enum Item {
    /// A file as it is, and its kind.
    File(PathBuf, &'static str),
    Bytes(Arc<[u8]>, &'static str),
    Made(Arc<Made>),
}

struct Inside {
    only: IpAddr,
    items: Mutex<HashMap<String, Item>>,
    stop: AtomicBool,
    /// Something was fetched: the TV reaches this computer.
    reached: AtomicBool,
    lines: AtomicUsize,
}

/// Open until it is dropped.
pub struct Door {
    inside: Arc<Inside>,
    at: SocketAddr,
}

impl Door {
    /// On this computer's address `here`, for the TV at `only`.
    pub fn open(here: IpAddr, only: IpAddr) -> std::io::Result<Door> {
        let door = TcpListener::bind((here, 0))?;
        let at = door.local_addr()?;
        let inside = Arc::new(Inside {
            only: super::plain(only),
            items: Mutex::default(),
            stop: AtomicBool::new(false),
            reached: AtomicBool::new(false),
            lines: AtomicUsize::new(0),
        });
        let for_lines = inside.clone();
        std::thread::Builder::new()
            .name("cast-door".into())
            .spawn(move || {
                for line in door.incoming() {
                    if for_lines.stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let Ok(line) = line else {
                        std::thread::sleep(Duration::from_millis(50));
                        continue;
                    };
                    let known = (line.peer_addr())
                        .is_ok_and(|from| super::plain(from.ip()) == for_lines.only);
                    if !known || for_lines.lines.load(Ordering::Relaxed) >= LINES {
                        continue;
                    }
                    for_lines.lines.fetch_add(1, Ordering::Relaxed);
                    let inside = for_lines.clone();
                    let answering = std::thread::Builder::new().name("cast-give".into());
                    let started = answering.spawn(move || {
                        let _ = line.set_read_timeout(Some(QUIET));
                        let _ = line.set_write_timeout(Some(QUIET));
                        let mut from = BufReader::new(&line);
                        while let Ok(true) = answer(&inside, &mut from, &line) {}
                        inside.lines.fetch_sub(1, Ordering::Relaxed);
                    });
                    if started.is_err() {
                        for_lines.lines.fetch_sub(1, Ordering::Relaxed);
                    }
                }
            })?;
        Ok(Door { inside, at })
    }

    /// Puts something there and gives its address. `name` is its last part ("film.mp4").
    pub fn put(&self, item: Item, name: &str) -> String {
        let word = word();
        self.inside
            .items
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(word.clone(), item);
        format!("http://{}/{word}/{name}", self.at)
    }

    /// Takes back everything given out.
    pub fn clear(&self) {
        let mut items = self.inside.items.lock().unwrap_or_else(|e| e.into_inner());
        items.clear();
        self.inside.reached.store(false, Ordering::Relaxed);
    }

    /// The TV has fetched something since the last [`Door::clear`].
    pub fn reached(&self) -> bool {
        self.inside.reached.load(Ordering::Relaxed)
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.inside.stop.store(true, Ordering::Relaxed);
        self.clear();
        // (wakes the one who waits at the door)
        let _ = TcpStream::connect_timeout(&self.at, Duration::from_millis(200));
    }
}

/// 128 bits nobody can guess.
fn word() -> String {
    use ring::rand::SecureRandom;
    let mut bytes = [0; 16];
    // (the system's own source: it fails on no system this runs on)
    if ring::rand::SystemRandom::new().fill(&mut bytes).is_err() {
        bytes = std::array::from_fn(|i| std::process::id().to_ne_bytes()[i % 4]);
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What is asked for of a thing `long` bytes long: the first byte and one past the last, or nothing for a range
/// that isn't there.
fn part(range: Option<&str>, long: u64) -> Option<Result<(u64, u64), ()>> {
    // (more than one range at once: the whole is a fair answer)
    let (from, to) = (range?.strip_prefix("bytes=")?)
        .split_once('-')
        .filter(|(_, to)| !to.contains(','))?;
    let (from, to) = (from.trim(), to.trim());
    let range = match (from.parse::<u64>(), to.parse::<u64>()) {
        (Ok(from), Ok(to)) if from <= to => (from, to.saturating_add(1).min(long)),
        (Ok(from), Err(_)) if to.is_empty() => (from, long),
        (Err(_), Ok(last)) if from.is_empty() => (long.saturating_sub(last), long),
        _ => return None,
    };
    Some(match range.0 < range.1 {
        true => Ok(range),
        false => Err(()),
    })
}

enum What {
    File(File, u64),
    Bytes(Arc<[u8]>),
}

/// One request; `Ok(true)`: the line stays for the next.
fn answer(inside: &Inside, from: &mut impl BufRead, mut line: &TcpStream) -> std::io::Result<bool> {
    let mut first = String::new();
    if from.by_ref().take(4096).read_line(&mut first)? == 0 {
        return Ok(false);
    }
    let mut words = first.split_whitespace();
    let method = words.next().unwrap_or_default().to_string();
    let at = words.next().unwrap_or_default().to_string();
    let (mut range, mut stay) = (None, first.contains("HTTP/1.1"));
    for n in 0.. {
        let mut head = String::new();
        let got = from.by_ref().take(8192).read_line(&mut head)?;
        if got == 0 || n > 100 {
            return Ok(false);
        }
        let Some((name, value)) = head.trim_end().split_once(':') else {
            break;
        };
        match name.to_ascii_lowercase().as_str() {
            "range" => range = Some(value.trim().to_ascii_lowercase()),
            "connection" => stay &= !value.trim().eq_ignore_ascii_case("close"),
            _ => {}
        }
    }
    // (the TV's player is a web page of Google's: it may read this only when told so)
    const FREE: &str = "Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, HEAD, OPTIONS\r\n\
         Access-Control-Allow-Headers: Range, Content-Type, Accept-Encoding\r\n\
         Access-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges\r\n";
    let empty = |mut line: &TcpStream, status: &str, more: &str| {
        write!(
            line,
            "HTTP/1.1 {status}\r\n{FREE}{more}Content-Length: 0\r\n\r\n"
        )
    };
    if method == "OPTIONS" {
        empty(line, "204 No Content", "")?;
        return Ok(stay);
    }
    if method != "GET" && method != "HEAD" {
        empty(
            line,
            "405 Method Not Allowed",
            "Allow: GET, HEAD, OPTIONS\r\n",
        )?;
        return Ok(false);
    }
    let Some((what, kind)) = find(inside, &at) else {
        empty(line, "404 Not Found", "")?;
        return Ok(stay);
    };
    inside.reached.store(true, Ordering::Relaxed);
    let long = match &what {
        What::File(_, long) => *long,
        What::Bytes(b) => b.len() as u64,
    };
    let (status, (start, end), more) = match part(range.as_deref(), long) {
        None => ("200 OK", (0, long), String::new()),
        Some(Ok((a, b))) => (
            "206 Partial Content",
            (a, b),
            format!("Content-Range: bytes {a}-{}/{long}\r\n", b - 1),
        ),
        Some(Err(())) => {
            let more = format!("Content-Range: bytes */{long}\r\n");
            empty(line, "416 Range Not Satisfiable", &more)?;
            return Ok(stay);
        }
    };
    write!(
        line,
        "HTTP/1.1 {status}\r\n{FREE}{more}Accept-Ranges: bytes\r\nContent-Type: {kind}\r\n\
         Cache-Control: no-store\r\nContent-Length: {}\r\n\r\n",
        end - start
    )?;
    if method == "HEAD" {
        return Ok(stay);
    }
    match what {
        What::Bytes(b) => line.write_all(&b[start as usize..end as usize])?,
        What::File(mut file, _) => {
            file.seek(SeekFrom::Start(start))?;
            let mut left = end - start;
            let mut buf = vec![0; 256 * 1024];
            while left > 0 {
                if inside.stop.load(Ordering::Relaxed) {
                    return Ok(false);
                }
                let most = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
                let n = file.read(&mut buf[..most])?;
                if n == 0 {
                    return Ok(false);
                }
                line.write_all(&buf[..n])?;
                left -= n as u64;
            }
        }
    }
    Ok(stay)
}

/// What is at an address. Only what was put there: no part of the address is ever a path on the disk.
fn find(inside: &Inside, at: &str) -> Option<(What, &'static str)> {
    let at = at.split('?').next()?;
    let (word, name) = at.strip_prefix('/')?.split_once('/')?;
    let item = {
        let items = inside.items.lock().unwrap_or_else(|e| e.into_inner());
        items.get(word)?.clone()
    };
    let whole = |path: &Path| {
        let file = File::open(path).ok()?;
        let long = file.metadata().ok().filter(|m| m.is_file())?.len();
        Some(What::File(file, long))
    };
    match item {
        Item::File(path, kind) => Some((whole(&path)?, kind)),
        Item::Bytes(bytes, kind) => Some((What::Bytes(bytes), kind)),
        Item::Made(made) => match name.strip_prefix('s').and_then(|n| n.strip_suffix(".ts")) {
            Some(n) => {
                let n = n.parse().ok()?;
                // (one that is not in the list would be waited for in vain)
                let path = (n < made.pieces()).then(|| made.piece(n, &inside.stop))??;
                Some((whole(&path)?, TS))
            }
            None if name.contains('/') => None,
            None => Some((What::Bytes(made.list().into_bytes().into()), HLS)),
        },
    }
}

#[cfg(test)]
#[path = "serve_tests.rs"]
mod tests;
