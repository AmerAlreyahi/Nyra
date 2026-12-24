// SPDX-License-Identifier: GPL-3.0-or-later
//! The servers connected now, and their items as files: whatever opens a file by its path asks [`local`]
//! first (ADR 0031 §3).
use std::borrow::Cow;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, Instant};

use lucidra_core::remote::{self, Remote, Source};

use crate::immich::{Fault, Immich, Size};
use crate::subsonic::Subsonic;

/// How long a server that did not answer is left alone: a page full of tiles asks once, not once each.
const REST: Duration = Duration::from_secs(10);
/// How long a server that answered is taken to be there.
const THERE: Duration = Duration::from_secs(30);
/// The side covers are asked for in (px): the player's largest; tiles are made from it.
const COVER: u32 = 1000;

/// A connected server, by what it has.
#[derive(Debug)]
pub enum Client {
    Photos(Immich),
    Music(Subsonic),
}

impl Client {
    pub fn base(&self) -> &str {
        match self {
            Client::Photos(c) => c.base(),
            Client::Music(c) => c.base(),
        }
    }

    pub fn photos(&self) -> Option<&Immich> {
        match self {
            Client::Photos(c) => Some(c),
            Client::Music(_) => None,
        }
    }

    pub fn music(&self) -> Option<&Subsonic> {
        match self {
            Client::Music(c) => Some(c),
            Client::Photos(_) => None,
        }
    }
}

struct Open {
    server: Arc<Client>,
    /// It did not answer then.
    down: RwLock<Option<Instant>>,
    /// It was asked whether it is there, and said yes, then.
    there: RwLock<Option<Instant>>,
    /// Still connected. Read-locked while something of the server's is put in its place on this computer,
    /// written once by [`disconnect`]: what comes after it is not kept.
    open: RwLock<bool>,
}

static OPEN: RwLock<Option<HashMap<Source, Arc<Open>>>> = RwLock::new(None);
/// Where fetched files are kept.
static CACHE: OnceLock<PathBuf> = OnceLock::new();

/// The app's cache folder, once, before the first server.
pub fn keep_in(cache: &Path) {
    let _ = CACHE.set(cache.join("remote"));
}

pub fn connect(source: Source, server: Arc<Client>) {
    let mut open = OPEN.write().unwrap_or_else(|e| e.into_inner());
    let entry = Open {
        server,
        down: RwLock::new(None),
        there: RwLock::new(None),
        open: RwLock::new(true),
    };
    open.get_or_insert_default().insert(source, Arc::new(entry));
}

/// The server is let go: when this returns, nothing of it is written here any more.
pub fn disconnect(source: &Source) {
    let gone = {
        let mut open = OPEN.write().unwrap_or_else(|e| e.into_inner());
        open.as_mut().and_then(|all| all.remove(source))
    };
    if let Some(o) = gone {
        *o.open.write().unwrap_or_else(|e| e.into_inner()) = false;
    }
}

/// Runs `put` (a file moved to its place) while the server is connected; `None`: it is not any more.
pub fn keep<T>(source: &Source, put: impl FnOnce() -> T) -> Option<T> {
    let o = of(source)?;
    let open = o.open.read().unwrap_or_else(|e| e.into_inner());
    open.then(put)
}

fn of(source: &Source) -> Option<Arc<Open>> {
    let open = OPEN.read().unwrap_or_else(|e| e.into_inner());
    open.as_ref()?.get(source).cloned()
}

/// The connected server `source`.
pub fn server(source: &Source) -> Option<Arc<Client>> {
    of(source).map(|o| o.server.clone())
}

/// The user asked again (Sync, Try again): the next request goes out at once.
pub fn wake(source: &Source) {
    if let Some(o) = of(source) {
        *o.down.write().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Whether the music server is there and still knows its user: asked at most twice a minute, before a song. (The
/// player takes long to find that out, and does it again for each song.)
pub fn ready(source: &Source) -> Result<(), Fault> {
    let o = of(source).ok_or_else(|| Fault::Unreachable("not connected".into()))?;
    let there = *o.there.read().unwrap_or_else(|e| e.into_inner());
    if there.is_some_and(|t| t.elapsed() < THERE) {
        return Ok(());
    }
    let answer = o.server.music().ok_or(Fault::Gone)?.ping();
    *o.there.write().unwrap_or_else(|e| e.into_inner()) = answer.is_ok().then(Instant::now);
    answer
}

/// Fetches item `at` to `to`, unless its server is resting.
pub fn fetch(at: &Remote, size: Size, to: &Path, stop: &dyn Fn() -> bool) -> Result<(), Fault> {
    get(&at.source, to, stop, &|server, part| {
        let server = server.photos().ok_or(Fault::Gone)?;
        server.fetch(&at.item, size, part, stop)
    })
}

/// The picture a music server calls `word`, as a file here (fetched when it is not there yet). Songs of an
/// album share one.
pub fn cover(source: &Source, word: &str, stop: &dyn Fn() -> bool) -> Result<PathBuf, Fault> {
    let lost = |e: io::Error| Fault::Unreachable(e.to_string());
    let name = format!("c{}", &blake3::hash(word.as_bytes()).to_hex()[..32]);
    let cache = CACHE.get().ok_or(Fault::Gone)?;
    let to = cache.join(remote::hex(source)).join(name);
    if !to.is_file() {
        room(&to).map_err(lost)?;
        get(source, &to, stop, &|server, part| {
            let server = server.music().ok_or(Fault::Gone)?;
            server.cover(word, COVER, part, stop)
        })?;
    }
    Ok(to)
}

/// Fetches something of `source` to `to` with `ask`, unless the server is resting.
fn get(
    source: &Source,
    to: &Path,
    stop: &dyn Fn() -> bool,
    ask: &dyn Fn(&Client, &Path) -> Result<(), Fault>,
) -> Result<(), Fault> {
    let Some(o) = of(source) else {
        return Err(Fault::Unreachable("not connected".into()));
    };
    let down = *o.down.read().unwrap_or_else(|e| e.into_inner());
    if down.is_some_and(|t| t.elapsed() < REST) {
        return Err(Fault::Unreachable("resting".into()));
    }
    let part = to.with_extension(format!("got{:?}", std::thread::current().id()));
    let mut got = ask(&o.server, &part);
    if got.is_ok() {
        let kept = keep(source, || std::fs::rename(&part, to));
        got = match kept {
            Some(Ok(())) => Ok(()),
            _ => Err(Fault::Unreachable("not connected".into())),
        };
        if got.is_err() {
            let _ = std::fs::remove_file(&part);
            return got;
        }
    }
    let silent = matches!(got, Err(Fault::Unreachable(_))) && !stop();
    if silent || down.is_some() {
        *o.down.write().unwrap_or_else(|e| e.into_inner()) = silent.then(Instant::now);
    }
    got
}

/// The file to open for `path`: itself, or a server item's copy here (fetched when it is not there yet).
/// Blocking: a worker thread's.
pub fn local<'a>(path: &'a Path, size: Size, stop: &dyn Fn() -> bool) -> io::Result<Cow<'a, Path>> {
    if !remote::is_remote(path) {
        return Ok(Cow::Borrowed(path));
    }
    let at = remote::parse(path).ok_or(io::ErrorKind::NotFound)?;
    let to = kept(&at, size, path).ok_or(io::ErrorKind::NotFound)?;
    if !to.is_file() {
        room(&to)?;
        fetch(&at, size, &to, stop).map_err(error)?;
    }
    Ok(Cow::Owned(to))
}

/// Makes the folder of `to`.
fn room(to: &Path) -> io::Result<()> {
    let mut dirs = std::fs::DirBuilder::new();
    dirs.recursive(true);
    // (somebody's photos: nobody else's on this computer)
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut dirs, 0o700);
    dirs.create(to.parent().ok_or(io::ErrorKind::NotFound)?)
}

fn error(f: Fault) -> io::Error {
    let kind = match f {
        Fault::Gone => io::ErrorKind::NotFound,
        Fault::WrongKey | Fault::NotAllowed => io::ErrorKind::PermissionDenied,
        _ => io::ErrorKind::NotConnected,
    };
    io::Error::new(kind, format!("{f:?}"))
}

/// Where the copy of `at` is kept (its own file ending for the original: decoders go by it).
fn kept(at: &Remote, size: Size, path: &Path) -> Option<PathBuf> {
    let name = remote::hex(&at.item);
    let name = match size {
        Size::Thumb => format!("{name}-t.webp"),
        Size::Preview => format!("{name}-p.jpg"),
        Size::Original => {
            let end = path.extension().and_then(|e| e.to_str()).unwrap_or("bin");
            let end: String = end
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .take(8)
                .collect();
            format!("{name}.{end}")
        }
    };
    Some(CACHE.get()?.join(remote::hex(&at.source)).join(name))
}

/// Drops the copies of an item whose picture changed on the server.
pub fn stale(at: &Remote) {
    let Some(dir) = CACHE.get().map(|c| c.join(remote::hex(&at.source))) else {
        return;
    };
    let name = remote::hex(&at.item);
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if f.file_name().to_string_lossy().starts_with(&name) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

/// Drops every copy of a server's items; an error: some are still there.
pub fn clear(source: &Source) -> io::Result<()> {
    let Some(cache) = CACHE.get() else {
        return Ok(());
    };
    match std::fs::remove_dir_all(cache.join(remote::hex(source))) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Fake;

    #[test]
    fn ac_imm_7_a_picture_is_asked_for_once_and_a_silent_server_left_alone() {
        let dir = std::env::temp_dir().join(format!("nyra-open-{}", std::process::id()));
        keep_in(&dir);
        let s = Fake::new(|a| match a.at.contains("preview") {
            true => (200, b"picture".to_vec()),
            false => (404, vec![]),
        });
        let at = Remote {
            source: [1; 16],
            item: [2; 16],
        };
        let path = remote::root(&at.source).join(remote::rel(2026, 1, &at.item, "a.jpg"));
        let go = || false;
        let here = Path::new("/home/a.jpg");
        assert_eq!(
            local(here, Size::Preview, &go).unwrap(),
            here,
            "a file is itself"
        );
        assert!(
            local(&path, Size::Preview, &go).is_err(),
            "nothing is connected"
        );
        assert_eq!(s.count(), 0);
        connect(
            at.source,
            Arc::new(Client::Photos(Immich::new(&s.base, "k"))),
        );
        for _ in 0..3 {
            let copy = local(&path, Size::Preview, &go).unwrap();
            assert_eq!(std::fs::read(&copy).unwrap(), b"picture");
        }
        assert_eq!(s.count(), 1);
        let gone = local(&path, Size::Original, &go).unwrap_err();
        assert_eq!(gone.kind(), io::ErrorKind::NotFound);
        stale(&at);
        local(&path, Size::Preview, &go).unwrap();
        assert_eq!(s.count(), 3, "a changed picture is asked for again");
        // a server that hangs up: one try, then it rests until the user asks
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", door.local_addr().unwrap());
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = calls.clone();
        std::thread::spawn(move || {
            for caller in door.incoming() {
                seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                drop(caller);
            }
        });
        let n = || calls.load(std::sync::atomic::Ordering::Relaxed);
        connect(at.source, Arc::new(Client::Photos(Immich::new(&base, "k"))));
        clear(&at.source).unwrap();
        assert_eq!(
            local(&path, Size::Preview, &go).unwrap_err().kind(),
            io::ErrorKind::NotConnected
        );
        let first = n();
        for _ in 0..20 {
            assert!(local(&path, Size::Preview, &go).is_err());
        }
        assert_eq!(n(), first, "it was asked again and again");
        wake(&at.source);
        let _ = local(&path, Size::Preview, &go);
        assert!(n() > first);
        // disconnected while a picture is on its way: it is not kept
        let slow = Fake::new(|_| {
            std::thread::sleep(Duration::from_millis(300));
            (200, b"late".to_vec())
        });
        connect(
            at.source,
            Arc::new(Client::Photos(Immich::new(&slow.base, "k"))),
        );
        let on_its_way = {
            let path = path.clone();
            std::thread::spawn(move || local(&path, Size::Preview, &|| false).is_ok())
        };
        std::thread::sleep(Duration::from_millis(100));
        disconnect(&at.source);
        clear(&at.source).unwrap();
        assert!(!on_its_way.join().unwrap());
        let left = std::fs::read_dir(dir.join("remote").join(remote::hex(&at.source)));
        assert!(
            left.is_err() || left.unwrap().count() == 0,
            "it stayed behind"
        );
        assert_eq!(keep(&at.source, || ()), None);
        // a music server's covers: one file for the songs that share it, gone with the server
        let songs = Fake::new(|_| (200, b"no picture".to_vec()));
        connect(
            at.source,
            Arc::new(Client::Music(Subsonic::new(&songs.base, "me", "p"))),
        );
        assert!(cover(&at.source, "../al-1", &go).is_err());
        assert!(
            local(&path, Size::Preview, &go).is_err(),
            "it has no photos"
        );
        assert!(!dir.join("al-1").exists());
        let n = songs.count();
        assert_eq!(ready(&at.source), Err(Fault::OtherServer));
        assert_eq!(ready(&at.source), Err(Fault::OtherServer));
        assert_eq!(songs.count(), n + 2, "a no is asked again");
        let yes = Fake::new(|_| (200, br#"{"subsonic-response":{"status":"ok"}}"#.to_vec()));
        connect(
            at.source,
            Arc::new(Client::Music(Subsonic::new(&yes.base, "me", "p"))),
        );
        assert_eq!((ready(&at.source), ready(&at.source)), (Ok(()), Ok(())));
        assert_eq!(yes.count(), 1, "a yes holds for a while");
        disconnect(&at.source);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
