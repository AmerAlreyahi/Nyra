// SPDX-License-Identifier: GPL-3.0-or-later
//! One Lucidra per user and library (ADR 0015, owner option A): a second launch hands its paths to
//! the running one and exits before it makes a window.
//!
//! - Who runs: an exclusive lock on a small file (`File::try_lock`, the OS releases it when the
//!   process dies, so a crash leaves nothing stale). Of two launches racing, exactly one gets it.
//! - The channel, local only, never a network listener:
//!   - Unix: a Unix domain socket next to the lock in a per-user folder (`$XDG_RUNTIME_DIR`, else
//!     Lucidra's cache folder; made `0700`), the socket `0600`;
//!   - Windows: a named pipe `\\.\pipe\lucidra-<key>` whose DACL lets only this user (and SYSTEM)
//!     in, remote clients refused, and `FILE_FLAG_FIRST_PIPE_INSTANCE` (a pipe someone else made
//!     first under that name is never served on).
//! - The message: `LUCIDRA1`, a count, then per path a folder flag and its bytes (Unix: the OS's
//!   bytes; Windows: UTF-16), so names with spaces, Arabic or non-UTF-8 bytes go across whole.
//!   Bounded: at most [`MAX_PATHS`] paths of [`MAX_PATH_BYTES`] each and [`MAX_MESSAGE_BYTES`] in
//!   all, absolute, one [`SERVE_DEADLINE`] for the whole exchange. The running instance
//!   answers `OK` (and opens the paths once the sender's one-byte [`COMMIT`] follows: a launch
//!   that gave up never sends it, so its paths open once, in its own window) from its listener
//!   threads (never the UI thread), so a busy window does not hold
//!   the second process; it waits at most the caller's timeout, then starts on its own (the
//!   library's lock then says the catalog is in use, ADR 0013).
//!
//! ponytail: macOS Finder's "open documents" Apple event goes to the running app, not through
//! this channel (winit under iced 0.14 does not hand it over), so those opens are dropped; handle
//! `application:openURLs:` once winit exposes it. Wayland: no `XDG_ACTIVATION_TOKEN` is
//! forwarded, so the compositor may only flag the window; send the token in the message
//! (`LUCIDRA2`) if raising fails in practice.
//!
//! The key (`Endpoint::for_data_dir`) is a hash of the library's data folder: a test or perf run
//! with its own `LUCIDRA_DATA_DIR` never talks to the user's Lucidra.
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// The message's first bytes (its version: a newer format gets a new magic).
pub const MAGIC: &[u8; 8] = b"LUCIDRA1";
/// The answer of the running instance once it has the paths.
pub const ACK: &[u8; 2] = b"OK";
/// Paths per message (more are dropped by the sender).
pub const MAX_PATHS: usize = 4096;
/// Bytes per path (Windows: UTF-16 bytes).
pub const MAX_PATH_BYTES: usize = 64 * 1024;
/// Bytes per message in all (a sender's whole batch; the sender leaves out what does not fit).
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
/// The sender's last byte: "I am still here, open these" (see [`forward`]).
pub const COMMIT: u8 = b'C';
/// How long the running instance gives one sender for the whole exchange (message, answer,
/// commit; not per read). Below the launch's own wait (the app asserts it), so an idle peer
/// never makes a launch that is still waiting give up.
pub const SERVE_DEADLINE: Duration = Duration::from_millis(500);
/// Senders served at once (each on a thread of its own, so a slow one holds no one up).
const MAX_SENDERS: usize = 8;

/// A path a launch was given, and whether it named a folder (the launching process stats it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    pub folder: bool,
}

/// Where the instances of one library meet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// The lock file (held by the running instance for its whole life).
    pub lock: PathBuf,
    /// Unix: the socket.
    #[cfg(unix)]
    pub socket: PathBuf,
    /// Windows: the pipe's name.
    #[cfg(windows)]
    pub pipe: String,
}

impl Endpoint {
    /// The endpoint for the library in `data` (its data folder), in the per-user folder `dir`
    /// (Unix: the runtime folder; Windows: where the lock file goes). Unix keeps the lock and the
    /// socket in a folder of their own, `dir/instance` (made `0700`, its owner checked: `dir` may
    /// be the thumbnail cache, which already exists as `0755`). An error when a socket path
    /// would be too long for the OS (then each launch runs on its own; the caller says so).
    // ponytail: a socket path over ~100 bytes (a very long home) turns single instance off; fall
    // back to a short per-user folder under /tmp (made 0700, its owner checked) if that is seen.
    pub fn new(dir: &Path, data: &Path) -> io::Result<Endpoint> {
        // the library, not its spelling: `lib`, `lib/`, `./lib` and a link to it share one key
        // (break B5)
        // made first: a first-ever launch would otherwise key on the spelled path and every
        // later one on the canonical form (`\\?\C:\…` on Windows), two keys (re-review)
        let _ = std::fs::create_dir_all(data);
        let data = std::fs::canonicalize(data)
            .or_else(|_| std::path::absolute(data))
            .unwrap_or_else(|_| data.to_path_buf());
        // ponytail: the folder still depends on the environment (`XDG_RUNTIME_DIR` set or not,
        // `su -`, cron), so two launches of one library from different environments are two
        // instances (the library lock then says "in use"); key the lock by the data folder if seen.
        let key = format!("lucidra-{:016x}", fnv(data.as_os_str().as_encoded_bytes()));
        #[cfg(unix)]
        {
            let dir = dir.join("instance");
            let socket = dir.join(format!("{key}.sock"));
            // (sun_path: 104 bytes on macOS, 108 on Linux, with its NUL)
            if socket.as_os_str().len() >= 100 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "the socket path is too long ({} bytes, at most 99): {}",
                        socket.as_os_str().len(),
                        socket.display()
                    ),
                ));
            }
            Ok(Endpoint {
                lock: dir.join(format!("{key}.lock")),
                socket,
            })
        }
        #[cfg(windows)]
        {
            Ok(Endpoint {
                lock: dir.join(format!("{key}.lock")),
                pipe: format!(r"\\.\pipe\{key}"),
            })
        }
    }
}

/// FNV-1a, 64 bits (a stable key from a path; not a secret).
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// What [`claim`] found.
#[derive(Debug)]
pub enum Claim {
    /// This process is the running instance: serve the endpoint ([`Primary::serve`]).
    Primary(Primary),
    /// Another instance has the paths: exit now.
    Forwarded,
    /// Neither (no lock, no answer in time, an OS error): start normally. Why, for stderr.
    Alone(io::Error),
}

/// The running instance's side: the lock (held while it lives) and the listening endpoint.
pub struct Primary {
    _lock: File,
    closing: Arc<AtomicBool>,
    #[cfg(unix)]
    listener: std::os::unix::net::UnixListener,
    #[cfg(unix)]
    socket: PathBuf,
    #[cfg(windows)]
    first: std::sync::Mutex<Option<std::os::windows::io::OwnedHandle>>,
    #[cfg(windows)]
    pipe: String,
}

impl Primary {
    /// The window is closing: from now on no sender is answered and nothing more is delivered
    /// (a launch in that window starts on its own instead of being told `OK` and lost, break
    /// B10). The lock and the endpoint go when the process ends.
    pub fn stop(&self) {
        self.closing.store(true, Ordering::Release);
    }

    fn shared(&self, deliver: impl FnMut(Vec<Item>) + Send + 'static) -> Arc<Shared> {
        Arc::new(Shared {
            closing: self.closing.clone(),
            senders: AtomicUsize::new(0),
            deliver: Mutex::new(Box::new(deliver)),
        })
    }
}

impl std::fmt::Debug for Primary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Primary")
    }
}

/// Becomes the running instance at `at`, or hands `items` to the one that runs (waiting at most
/// `timeout` for its answer). Cheap when nothing runs: a folder, a lock, a bind (~0.1 ms).
pub fn claim(at: &Endpoint, items: &[Item], timeout: Duration) -> Claim {
    let lock = match open_lock(&at.lock) {
        Ok(f) => f,
        Err(e) => return Claim::Alone(e),
    };
    match lock.try_lock() {
        Ok(()) => match listen(at, lock) {
            Ok(p) => Claim::Primary(p),
            Err(e) => Claim::Alone(e),
        },
        Err(std::fs::TryLockError::WouldBlock) => match forward(at, items, timeout) {
            Ok(()) => Claim::Forwarded,
            Err(e) => Claim::Alone(e),
        },
        Err(std::fs::TryLockError::Error(e)) => Claim::Alone(e),
    }
}

fn open_lock(path: &Path) -> io::Result<File> {
    if let Some(dir) = path.parent() {
        let mut b = std::fs::DirBuilder::new();
        b.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        b.create(dir)?;
        #[cfg(unix)]
        os::secure_dir(dir)?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
}

/// Sends `items` to the running instance and waits for its `OK` (in a helper thread: a stuck
/// instance never holds this process past `timeout`; the thread ends with the process). The
/// instance opens the paths only when it gets the last [`COMMIT`] byte, which this process
/// sends only while it still waits: a launch that gave up (and starts on its own) is never also
/// opened by the running one (break B3, the double open).
fn forward(at: &Endpoint, items: &[Item], timeout: Duration) -> io::Result<()> {
    #[derive(PartialEq)]
    enum Gate {
        Waiting,
        Committed,
        GaveUp,
    }
    let message = encode(items);
    let (to, from) = mpsc::channel();
    let gate = Arc::new(Mutex::new(Gate::Waiting));
    let at = at.clone();
    let deadline = Instant::now() + timeout;
    let theirs = gate.clone();
    std::thread::Builder::new()
        .name("lucidra-forward".into())
        .spawn(move || {
            let commit = || {
                let mut g = theirs.lock().unwrap_or_else(|e| e.into_inner());
                match *g {
                    Gate::GaveUp => false,
                    _ => {
                        *g = Gate::Committed;
                        true
                    }
                }
            };
            let _ = to.send(send(&at, &message, deadline, &commit));
        })?;
    match from.recv_timeout(timeout) {
        Ok(r) => r,
        Err(_) => {
            // (the commit byte is already on its way: the running one will open the paths)
            let mut g = gate.lock().unwrap_or_else(|e| e.into_inner());
            match *g {
                Gate::Committed => Ok(()),
                _ => {
                    *g = Gate::GaveUp;
                    Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "the running Lucidra did not answer",
                    ))
                }
            }
        }
    }
}

/// The sender's side of one connection: the message, the `OK`, then (if `commit` still says so)
/// the commit byte.
fn send_on(
    conn: &mut (impl Read + Write),
    message: &[u8],
    commit: &dyn Fn() -> bool,
) -> io::Result<()> {
    conn.write_all(message)?;
    conn.flush()?;
    read_ack(conn)?;
    if !commit() {
        return Err(io::Error::new(io::ErrorKind::TimedOut, "gave up"));
    }
    conn.write_all(&[COMMIT])?;
    conn.flush()
}

/// The message for `items` (the sender caps them at [`MAX_PATHS`] and [`MAX_MESSAGE_BYTES`]; a
/// path over [`MAX_PATH_BYTES`] is left out).
pub fn encode(items: &[Item]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&[0; 4]);
    let mut n = 0u32;
    for item in items.iter().take(MAX_PATHS) {
        let b = path_bytes(&item.path);
        if b.len() > MAX_PATH_BYTES || out.len() + 5 + b.len() > MAX_MESSAGE_BYTES {
            continue;
        }
        out.push(u8::from(item.folder));
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(&b);
        n += 1;
    }
    out[MAGIC.len()..MAGIC.len() + 4].copy_from_slice(&n.to_le_bytes());
    out
}

/// Reads one message from `r` (bounded: a count or a length over the caps, a wrong magic, a
/// flag other than 0 or 1, a path that is empty, relative, holds a NUL or is not the platform's
/// encoding, or a short read is an error, never a panic).
pub fn decode(r: &mut impl Read) -> io::Result<Vec<Item>> {
    let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
    let mut magic = [0u8; 8];
    r.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(bad("not a Lucidra message"));
    }
    let n = read_u32(r)? as usize;
    if n > MAX_PATHS {
        return Err(bad("too many paths"));
    }
    let mut out = Vec::with_capacity(n);
    let mut total = magic.len() + 4;
    for _ in 0..n {
        let mut flag = [0u8; 1];
        r.read_exact(&mut flag)?;
        let len = read_u32(r)? as usize;
        total += 5 + len;
        if len > MAX_PATH_BYTES || total > MAX_MESSAGE_BYTES {
            return Err(bad("path or message too long"));
        }
        if flag[0] > 1 {
            return Err(bad("not a folder flag"));
        }
        let mut b = vec![0u8; len];
        r.read_exact(&mut b)?;
        let path = path_from(b)
            .filter(|p| usable(p))
            .ok_or_else(|| bad("not a path"))?;
        out.push(Item {
            path,
            folder: flag[0] == 1,
        });
    }
    Ok(out)
}

/// A path worth opening: absolute (senders make them so), no NUL.
fn usable(p: &Path) -> bool {
    !p.as_os_str().is_empty() && p.is_absolute() && !has_nul(p)
}

#[cfg(unix)]
fn has_nul(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().contains(&0)
}

#[cfg(windows)]
fn has_nul(p: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().any(|c| c == 0)
}

fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

#[cfg(unix)]
fn path_bytes(p: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().to_vec()
}

#[cfg(unix)]
fn path_from(b: Vec<u8>) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(b)))
}

#[cfg(windows)]
fn path_bytes(p: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(windows)]
fn path_from(b: Vec<u8>) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    if !b.len().is_multiple_of(2) {
        return None;
    }
    let wide: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    Some(PathBuf::from(std::ffi::OsString::from_wide(&wide)))
}

/// What the serving threads share.
struct Shared {
    /// Set when the window closes: nothing more is answered (break B10).
    closing: Arc<AtomicBool>,
    senders: AtomicUsize,
    deliver: Mutex<Box<dyn FnMut(Vec<Item>) + Send>>,
}

/// A connection that can be given a time limit (the rest of the exchange's budget).
trait Limit {
    fn limit(&self, left: Duration) -> io::Result<()>;
}

/// `S` with one deadline for everything read from or written to it (not per read: a sender that
/// sends a byte at a time is cut off at [`SERVE_DEADLINE`] all the same).
struct Deadline<S> {
    s: S,
    end: Instant,
}

impl<S: Limit> Deadline<S> {
    fn left(&self) -> io::Result<()> {
        match self.end.checked_duration_since(Instant::now()) {
            Some(left) if !left.is_zero() => self.s.limit(left),
            _ => Err(io::ErrorKind::TimedOut.into()),
        }
    }
}

impl<S: Limit + Read> Read for Deadline<S> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.left()?;
        self.s.read(b)
    }
}

impl<S: Limit + Write> Write for Deadline<S> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.left()?;
        self.s.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.s.flush()
    }
}

/// Serves `conn` on a thread of its own, at most [`MAX_SENDERS`] at once (more are dropped
/// unanswered: their launch starts on its own), none once the window is closing.
fn handle<S: Limit + Read + Write + Send + 'static>(shared: &Arc<Shared>, conn: S) {
    if shared.closing.load(Ordering::Acquire) {
        return;
    }
    if shared.senders.fetch_add(1, Ordering::AcqRel) >= MAX_SENDERS {
        shared.senders.fetch_sub(1, Ordering::AcqRel);
        return;
    }
    let shared = shared.clone();
    let counted = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("lucidra-sender".into())
        .spawn(move || {
            let mut conn = Deadline {
                s: conn,
                end: Instant::now() + SERVE_DEADLINE,
            };
            let _ = serve_one(&mut conn, &shared);
            shared.senders.fetch_sub(1, Ordering::AcqRel);
        });
    if spawned.is_err() {
        counted.senders.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Serves one connection: reads the message, answers `OK`, waits for the sender's commit byte,
/// then (only if the window is not closing) hands the paths on.
fn serve_one(conn: &mut (impl Read + Write), shared: &Shared) -> io::Result<()> {
    let closing = || shared.closing.load(Ordering::Acquire);
    let items = decode(conn)?;
    if closing() {
        return Ok(());
    }
    conn.write_all(ACK)?;
    conn.flush()?;
    let mut commit = [0u8; 1];
    conn.read_exact(&mut commit)?;
    if commit[0] != COMMIT || closing() {
        return Ok(());
    }
    let mut deliver = shared.deliver.lock().unwrap_or_else(|e| e.into_inner());
    (*deliver)(items);
    Ok(())
}

/// Reads the running instance's answer.
fn read_ack(conn: &mut impl Read) -> io::Result<()> {
    let mut ack = [0u8; 2];
    conn.read_exact(&mut ack)?;
    match &ack == ACK {
        true => Ok(()),
        false => Err(io::Error::new(io::ErrorKind::InvalidData, "a wrong answer")),
    }
}

#[cfg(unix)]
mod os {
    use std::io;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;
    use std::time::Instant;

    use super::{Arc, Endpoint, File, Item, Primary};

    /// The instance folder must be a real folder (not a link) of this user, and is `0700` whether
    /// or not it existed (`DirBuilder::mode` only applies to a folder it makes).
    pub(super) fn secure_dir(dir: &Path) -> io::Result<()> {
        let meta = std::fs::symlink_metadata(dir)?;
        // SAFETY: geteuid has no arguments and cannot fail.
        owned_by(&meta, unsafe { libc::geteuid() })?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
    }

    /// `meta` is a plain folder (no symlink) owned by `euid`.
    pub(super) fn owned_by(meta: &std::fs::Metadata, euid: u32) -> io::Result<()> {
        use std::os::unix::fs::MetadataExt;
        let deny = |why: &str| {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                why.to_string(),
            ))
        };
        match (meta.file_type().is_dir(), meta.uid() == euid) {
            (false, _) => deny("the instance folder is not a plain folder (a link or a file)"),
            (_, false) => deny("the instance folder belongs to another user"),
            _ => Ok(()),
        }
    }

    pub(super) fn listen(at: &Endpoint, lock: File) -> io::Result<Primary> {
        // we hold the lock: a socket file left there is a crashed instance's (stale)
        match std::fs::remove_file(&at.socket) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let listener = UnixListener::bind(&at.socket)?;
        // (the folder is 0700 already; the socket itself only for this user too)
        std::fs::set_permissions(&at.socket, std::fs::Permissions::from_mode(0o600))?;
        Ok(Primary {
            _lock: lock,
            closing: Arc::default(),
            listener,
            socket: at.socket.clone(),
        })
    }

    impl super::Limit for UnixStream {
        fn limit(&self, left: std::time::Duration) -> io::Result<()> {
            self.set_read_timeout(Some(left))?;
            self.set_write_timeout(Some(left))
        }
    }

    pub(super) fn send(
        at: &Endpoint,
        message: &[u8],
        deadline: Instant,
        commit: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        // the running instance may hold the lock and not be listening yet (it started a moment
        // ago): try again until the deadline
        let mut conn = loop {
            match UnixStream::connect(&at.socket) {
                Ok(c) => break c,
                Err(_) if Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => return Err(e),
            }
        };
        let left = deadline.saturating_duration_since(Instant::now());
        let left = left.max(std::time::Duration::from_millis(1));
        conn.set_write_timeout(Some(left))?;
        conn.set_read_timeout(Some(left))?;
        super::send_on(&mut conn, message, commit)
    }

    impl Primary {
        /// Serves the endpoint on a thread of its own until the process ends: it accepts and
        /// hands each sender to a thread of its own ([`super::handle`]); each message's paths go
        /// to `deliver` (from there) once the sender commits, after its `OK`. Each sender gets
        /// [`super::SERVE_DEADLINE`] for all of it.
        pub fn serve(&self, deliver: impl FnMut(Vec<Item>) + Send + 'static) -> io::Result<()> {
            let listener = self.listener.try_clone()?;
            let shared = self.shared(deliver);
            std::thread::Builder::new()
                .name("lucidra-instance".into())
                .spawn(move || {
                    for conn in listener.incoming() {
                        let Ok(conn) = conn else { continue };
                        super::handle(&shared, conn);
                    }
                })?;
            Ok(())
        }
    }

    impl Drop for Primary {
        fn drop(&mut self) {
            // (before the lock goes: the next instance finds no socket of ours)
            let _ = std::fs::remove_file(&self.socket);
        }
    }
}

#[cfg(windows)]
mod os {
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::time::Instant;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
        PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
        PIPE_WAIT,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

    use super::{Arc, Endpoint, File, Item, Primary};

    const ERROR_PIPE_BUSY: i32 = 231;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The user of `token` as a SID string (`S-1-5-21-…`).
    ///
    /// # Safety
    /// `token` is an open token handle with `TOKEN_QUERY`.
    unsafe fn token_sid(token: HANDLE) -> io::Result<String> {
        // SAFETY: the buffer is sized by the first call and is `u64`s, so a `TOKEN_USER` (whose
        // alignment is a pointer's) can be read from it in place; the SID string is freed with
        // LocalFree.
        unsafe {
            let mut len = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            if GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len) == 0 {
                return Err(io::Error::last_os_error());
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut text: *mut u16 = std::ptr::null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 {
                return Err(io::Error::last_os_error());
            }
            let n = (0..).take_while(|&i| *text.add(i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            LocalFree(text as _);
            Ok(s)
        }
    }

    /// The SID of the user running process `process` (an open handle with query rights).
    fn process_sid(process: HANDLE) -> io::Result<String> {
        // SAFETY: a token handle we open and close.
        unsafe {
            let mut token: HANDLE = 0;
            if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let sid = token_sid(token);
            CloseHandle(token);
            sid
        }
    }

    /// This user's SID as text.
    fn user_sid() -> io::Result<String> {
        // SAFETY: the pseudo handle of this process needs no closing.
        process_sid(unsafe { GetCurrentProcess() })
    }

    /// A pipe instance only this user (and SYSTEM) can open, never from another machine.
    pub(super) fn instance(name: &str, first: bool) -> io::Result<OwnedHandle> {
        let sddl = wide(&format!("D:P(A;;GA;;;{})(A;;GA;;;SY)", user_sid()?));
        let name = wide(name);
        // SAFETY: the descriptor is made by the OS, used for the one call and freed; the name is
        // NUL-terminated; the handle is checked before it is owned.
        unsafe {
            let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let open = PIPE_ACCESS_DUPLEX
                | if first {
                    FILE_FLAG_FIRST_PIPE_INSTANCE
                } else {
                    0
                };
            let h = CreateNamedPipeW(
                name.as_ptr(),
                open,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                4096,
                4096,
                0,
                &sa,
            );
            let err = io::Error::last_os_error();
            LocalFree(sd as _);
            if h == INVALID_HANDLE_VALUE {
                return Err(err);
            }
            Ok(OwnedHandle::from_raw_handle(h as _))
        }
    }

    pub(super) fn listen(at: &Endpoint, lock: File) -> io::Result<Primary> {
        let first = instance(&at.pipe, true)?;
        Ok(Primary {
            _lock: lock,
            closing: Arc::default(),
            first: std::sync::Mutex::new(Some(first)),
            pipe: at.pipe.clone(),
        })
    }

    /// The process serving `pipe` runs as this user (a squatter's pipe is refused before a byte
    /// is written to it).
    fn served_by_me(pipe: &File) -> io::Result<u32> {
        let mut pid = 0u32;
        // SAFETY: the pipe handle is open for the call; pid is a plain out value; the process
        // handle is closed below.
        let theirs = unsafe {
            if GetNamedPipeServerProcessId(pipe.as_raw_handle() as _, &mut pid) == 0 {
                return Err(io::Error::last_os_error());
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process == 0 {
                return Err(io::Error::last_os_error());
            }
            let sid = process_sid(process);
            CloseHandle(process);
            sid?
        };
        match theirs == user_sid()? {
            true => Ok(pid),
            false => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the pipe is served by another user",
            )),
        }
    }

    impl super::Limit for File {
        // ponytail: blocking pipe reads (no overlapped IO), so the deadline is only checked
        // between reads: a same-user process that connects and never writes holds one of the
        // MAX_SENDERS threads until it exits (the listener itself never waits on it); use
        // CancelSynchronousIo after the deadline if that is ever seen.
        fn limit(&self, _: std::time::Duration) -> io::Result<()> {
            Ok(())
        }
    }

    pub(super) fn send(
        at: &Endpoint,
        message: &[u8],
        deadline: Instant,
        commit: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        // (std opens a pipe as a file; busy or not made yet: try again until the deadline.
        // SECURITY_IDENTIFICATION: whoever serves the pipe may learn who we are, never act as us)
        let mut conn = loop {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .security_qos_flags(SECURITY_IDENTIFICATION)
                .open(&at.pipe)
            {
                Ok(c) => break c,
                Err(e)
                    if Instant::now() < deadline
                        && (e.kind() == io::ErrorKind::NotFound
                            || e.raw_os_error() == Some(ERROR_PIPE_BUSY)) =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => return Err(e),
            }
        };
        // only this user's own Lucidra gets the paths, and the right to come to the front (this
        // process was started by the user, so it may hand that right on)
        let pid = served_by_me(&conn)?;
        // SAFETY: a plain call with the server's process id.
        unsafe { AllowSetForegroundWindow(pid) };
        super::send_on(&mut conn, message, commit)
    }

    impl Primary {
        /// Serves the pipe on a thread of its own until the process ends: it accepts and hands
        /// each sender to a thread of its own ([`super::handle`]); each message's paths go to
        /// `deliver` (from there) once the sender commits, after its `OK`.
        ///
        /// A pipe instance of this name always exists: the next one is made before a connected
        /// one is handed off (and a failed connect reuses its instance), so no other user can
        /// take the name between two launches (review blocker, break B2).
        pub fn serve(&self, deliver: impl FnMut(Vec<Item>) + Send + 'static) -> io::Result<()> {
            let mut cur = (self.first.lock().unwrap_or_else(|e| e.into_inner()).take())
                .ok_or_else(|| io::Error::other("the pipe is served already"))?;
            let name = self.pipe.clone();
            let shared = self.shared(deliver);
            std::thread::Builder::new()
                .name("lucidra-instance".into())
                .spawn(move || {
                    loop {
                        let h = cur.as_raw_handle() as HANDLE;
                        // SAFETY: an open pipe instance we own; blocking connect.
                        let connected = unsafe {
                            ConnectNamedPipe(h, std::ptr::null_mut()) != 0
                                || GetLastError() == ERROR_PIPE_CONNECTED
                        };
                        let next = match connected {
                            true => instance(&name, false).ok(),
                            false => None,
                        };
                        match next {
                            Some(next) => {
                                // (the connected one goes to its thread; `next` already exists)
                                let conn = File::from(std::mem::replace(&mut cur, next));
                                super::handle(&shared, conn);
                            }
                            None => {
                                // a failed connect, or no spare instance to make: turn this
                                // client away and keep this instance for the next one
                                // SAFETY: the same open handle.
                                unsafe { DisconnectNamedPipe(h) };
                                std::thread::sleep(std::time::Duration::from_millis(50));
                            }
                        }
                    }
                })?;
            Ok(())
        }
    }

    /// The pipe's DACL as SDDL (for the tests).
    #[cfg(test)]
    pub(super) fn dacl_sddl(pipe: &OwnedHandle) -> String {
        use windows_sys::Win32::Security::Authorization::{
            ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SE_KERNEL_OBJECT,
        };
        use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;
        // SAFETY: an open pipe handle; the descriptor and the text are freed with LocalFree.
        unsafe {
            let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            let rc = GetSecurityInfo(
                pipe.as_raw_handle() as _,
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut sd,
            );
            assert_eq!(rc, 0, "GetSecurityInfo failed");
            let mut text: *mut u16 = std::ptr::null_mut();
            assert_ne!(
                ConvertSecurityDescriptorToStringSecurityDescriptorW(
                    sd,
                    SDDL_REVISION_1,
                    DACL_SECURITY_INFORMATION,
                    &mut text,
                    std::ptr::null_mut(),
                ),
                0
            );
            let n = (0..).take_while(|&i| *text.add(i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            LocalFree(text as _);
            LocalFree(sd as _);
            s
        }
    }

    /// This user's SID (for the tests).
    #[cfg(test)]
    pub(super) fn my_sid() -> String {
        user_sid().unwrap()
    }
}

use os::{listen, send};

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        // /tmp on Unix (canonical: /private/tmp on macOS): macOS's temp_dir (/var/folders/…/T/)
        // makes `instance/lucidra-<key>.sock` longer than sun_path allows
        let root = if cfg!(unix) {
            PathBuf::from("/tmp").canonicalize().unwrap()
        } else {
            std::env::temp_dir()
        };
        let d = root.join(format!("lci-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// An absolute path on this OS (a drive letter is needed on Windows).
    fn abs(p: &str) -> PathBuf {
        PathBuf::from(format!("{}{p}", if cfg!(windows) { "C:" } else { "" }))
    }

    fn items() -> Vec<Item> {
        vec![
            Item {
                path: abs("/home/a/My Photos/رحلة وادي رم.jpg"),
                folder: false,
            },
            Item {
                path: abs("/home/a/Music folder"),
                folder: true,
            },
        ]
    }

    /// A message of `paths` (flag, bytes) for the decode tests, made by hand.
    #[cfg(unix)]
    fn raw(paths: &[(u8, &[u8])]) -> Vec<u8> {
        let mut m = MAGIC.to_vec();
        m.extend_from_slice(&(paths.len() as u32).to_le_bytes());
        for (flag, b) in paths {
            m.push(*flag);
            m.extend_from_slice(&(b.len() as u32).to_le_bytes());
            m.extend_from_slice(b);
        }
        m
    }

    #[test]
    fn ac_si_6_a_message_round_trips_names_with_spaces_and_arabic() {
        let m = encode(&items());
        assert_eq!(decode(&mut &m[..]).unwrap(), items());
        // nothing to open: the count alone (the running window only comes to the front)
        assert!(decode(&mut &encode(&[])[..]).unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn ac_si_6_non_utf8_names_go_across_whole() {
        use std::os::unix::ffi::OsStrExt;
        let odd = Item {
            path: PathBuf::from(std::ffi::OsStr::from_bytes(b"/tmp/\xff\xfe odd.jpg")),
            folder: false,
        };
        let m = encode(std::slice::from_ref(&odd));
        assert_eq!(decode(&mut &m[..]).unwrap(), vec![odd]);
    }

    #[test]
    fn ac_si_7_hostile_messages_are_errors_never_panics() {
        let good = encode(&items());
        // every truncation
        for cut in 0..good.len() {
            assert!(decode(&mut &good[..cut]).is_err(), "cut at {cut}");
        }
        // a wrong magic, a huge count, a huge length
        assert!(decode(&mut &b"NOTLUCID\0\0\0\0"[..]).is_err());
        let mut huge = MAGIC.to_vec();
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&mut &huge[..]).is_err());
        let mut long = MAGIC.to_vec();
        long.extend_from_slice(&1u32.to_le_bytes());
        long.push(0);
        long.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&mut &long[..]).is_err());
        // the sender keeps at most MAX_PATHS
        let many = vec![items()[0].clone(); MAX_PATHS + 10];
        assert_eq!(decode(&mut &encode(&many)[..]).unwrap().len(), MAX_PATHS);
    }

    #[test]
    fn ac_si_1_the_second_launch_forwards_to_the_first_and_the_first_gets_the_paths() {
        let d = dir("fwd");
        let at = Endpoint::new(&d, Path::new("/data/one")).unwrap();
        let Claim::Primary(first) = claim(&at, &[], Duration::from_secs(2)) else {
            panic!("the first launch runs");
        };
        let (to, got) = mpsc::channel();
        first
            .serve(move |items| {
                let _ = to.send(items);
            })
            .unwrap();
        let t = Instant::now();
        assert!(matches!(
            claim(&at, &items(), Duration::from_secs(2)),
            Claim::Forwarded
        ));
        assert!(
            t.elapsed() < Duration::from_millis(500),
            "{:?}",
            t.elapsed()
        );
        assert_eq!(got.recv_timeout(Duration::from_secs(2)).unwrap(), items());
        // another library is another instance
        let other = Endpoint::new(&d, Path::new("/data/two")).unwrap();
        assert!(matches!(
            claim(&other, &[], Duration::from_secs(1)),
            Claim::Primary(_)
        ));
        drop(first);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ac_si_3_after_the_running_one_is_gone_the_next_launch_runs() {
        let d = dir("stale");
        let at = Endpoint::new(&d, Path::new("/data/x")).unwrap();
        let Claim::Primary(first) = claim(&at, &[], Duration::from_secs(1)) else {
            panic!()
        };
        drop(first);
        // a crash leaves the socket file: the lock is free, so it is stale and replaced
        #[cfg(unix)]
        std::fs::write(&at.socket, b"").unwrap();
        assert!(matches!(
            claim(&at, &[], Duration::from_secs(1)),
            Claim::Primary(_)
        ));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ac_si_4_a_running_one_that_does_not_answer_lets_the_launch_start_after_the_timeout() {
        let d = dir("busy");
        let at = Endpoint::new(&d, Path::new("/data/y")).unwrap();
        // the lock is held but nobody serves the endpoint (a hung instance)
        let Claim::Primary(_held) = claim(&at, &[], Duration::from_secs(1)) else {
            panic!()
        };
        let t = Instant::now();
        assert!(matches!(
            claim(&at, &items(), Duration::from_millis(300)),
            Claim::Alone(_)
        ));
        assert!(
            t.elapsed() < Duration::from_millis(1500),
            "{:?}",
            t.elapsed()
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ac_si_2_two_launches_racing_make_exactly_one_running_instance() {
        let d = dir("race");
        let at = Endpoint::new(&d, Path::new("/data/z")).unwrap();
        let claims: Vec<Claim> = std::thread::scope(|s| {
            let hs: Vec<_> = (0..8)
                .map(|_| s.spawn(|| claim(&at, &[], Duration::from_millis(300))))
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let primaries = claims
            .iter()
            .filter(|c| matches!(c, Claim::Primary(_)))
            .count();
        assert_eq!(primaries, 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn ac_si_5_the_socket_and_its_folder_are_this_users_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("perm");
        let at = Endpoint::new(&d, Path::new("/data/p")).unwrap();
        let Claim::Primary(_p) = claim(&at, &[], Duration::from_secs(1)) else {
            panic!()
        };
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&at.socket), 0o600);
        assert_eq!(mode(at.socket.parent().unwrap()), 0o700);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn review_1_an_existing_instance_folder_is_made_0700() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("existing");
        let at = Endpoint::new(&d, Path::new("/data/e")).unwrap();
        let folder = at.socket.parent().unwrap().to_path_buf();
        // the cache folder case: it exists already, with the default mode (and a loose umask)
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        let Claim::Primary(_p) = claim(&at, &[], Duration::from_secs(1)) else {
            panic!("this user's own folder is fine")
        };
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&folder), 0o700);
        assert_eq!(mode(&at.socket), 0o600);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn review_1_a_link_or_another_users_folder_is_refused() {
        let d = dir("link");
        let at = Endpoint::new(&d, Path::new("/data/l")).unwrap();
        let folder = at.socket.parent().unwrap().to_path_buf();
        let target = d.join("elsewhere");
        std::fs::create_dir_all(&target).unwrap();
        std::os::unix::fs::symlink(&target, &folder).unwrap();
        assert!(matches!(
            claim(&at, &[], Duration::from_secs(1)),
            Claim::Alone(e) if e.kind() == io::ErrorKind::PermissionDenied
        ));
        // (nothing was made inside the link's target)
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
        // the owner check, with another user's id
        let meta = std::fs::metadata(&target).unwrap();
        let me = std::os::unix::fs::MetadataExt::uid(&meta);
        assert!(os::owned_by(&meta, me).is_ok());
        assert!(os::owned_by(&meta, me.wrapping_add(1)).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn breaker_b6_a_socket_path_that_is_too_long_is_an_error_to_show() {
        let long = dir(&"x".repeat(120));
        let why = Endpoint::new(&long, Path::new("/data/long")).unwrap_err();
        assert!(why.to_string().contains("too long"), "{why}");
    }

    #[test]
    fn breaker_b5_one_library_is_one_key_however_its_path_is_spelled() {
        let d = dir("key");
        let lib = d.join("lib");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::create_dir_all(d.join("other")).unwrap();
        let key = |p: &Path| Endpoint::new(&d, p).unwrap().lock;
        let plain = key(&lib);
        assert_eq!(plain, key(&d.join("lib").join("")), "a trailing separator");
        assert_eq!(
            plain,
            key(&d.join("other").join("..").join("lib")),
            "a dot-dot"
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&lib, d.join("link")).unwrap();
            assert_eq!(plain, key(&d.join("link")), "a link");
        }
        assert_ne!(plain, key(&d.join("lib2")));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Re-review: a first-ever launch (no data folder yet) and every later one share one key.
    #[test]
    fn rereview_a_first_launch_and_a_later_one_share_the_key() {
        let d = dir("first");
        let fresh = d.join("not-yet");
        let first = Endpoint::new(&d, &fresh).unwrap().lock;
        assert!(fresh.is_dir(), "made before the key");
        assert_eq!(first, Endpoint::new(&d, &fresh).unwrap().lock);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn breaker_b11_flags_empty_nul_and_relative_paths_are_refused() {
        let ok = raw(&[(1, b"/a/b")]);
        assert_eq!(decode(&mut &ok[..]).unwrap().len(), 1);
        for (why, m) in [
            ("flag 7", raw(&[(7, b"/a/b")])),
            ("empty", raw(&[(0, b"")])),
            ("NUL", raw(&[(0, b"/a\0b/c")])),
            ("relative", raw(&[(0, b"rel.png")])),
            ("relative dot", raw(&[(0, b"./x")])),
        ] {
            assert!(decode(&mut &m[..]).is_err(), "{why}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn review_nit_a_message_is_capped_in_all_not_only_per_path() {
        // 20 paths of 60 KiB each pass the per-path cap (64 KiB) and the count cap, but not the
        // total: the receiver never allocates more than MAX_MESSAGE_BYTES for one message
        let big = vec![b'a'; 60 * 1024];
        let mut path = b"/".to_vec();
        path.extend_from_slice(&big);
        let m = raw(&vec![(0u8, &path[..]); 20]);
        assert!(decode(&mut &m[..]).is_err());
        // and the sender leaves out what does not fit
        let many: Vec<Item> = (0..40)
            .map(|i| Item {
                path: PathBuf::from(format!("/{i}{}", "a".repeat(60 * 1024))),
                folder: false,
            })
            .collect();
        let m = encode(&many);
        assert!(m.len() <= MAX_MESSAGE_BYTES);
        assert!(!decode(&mut &m[..]).unwrap().is_empty());
    }

    /// A primary serving into a channel.
    fn serving(d: &Path, data: &str) -> (Endpoint, Primary, mpsc::Receiver<Vec<Item>>) {
        let at = Endpoint::new(d, Path::new(data)).unwrap();
        let Claim::Primary(p) = claim(&at, &[], Duration::from_secs(1)) else {
            panic!("the first launch runs");
        };
        let (to, got) = mpsc::channel();
        p.serve(move |items| {
            let _ = to.send(items);
        })
        .unwrap();
        (at, p, got)
    }

    #[cfg(unix)]
    #[test]
    fn breaker_b3_idle_and_dripping_senders_do_not_keep_a_launch_from_forwarding() {
        use std::os::unix::net::UnixStream;
        let d = dir("idle");
        let (at, p, got) = serving(&d, "/data/idle");
        // five peers that connect and say nothing, one that drips a byte at a time
        let _idle: Vec<_> = (0..5)
            .map(|_| UnixStream::connect(&at.socket).unwrap())
            .collect();
        let mut drip = UnixStream::connect(&at.socket).unwrap();
        let slow = std::thread::spawn(move || {
            for b in MAGIC {
                if drip.write_all(&[*b]).is_err() {
                    return true; // cut off
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            false
        });
        let t = Instant::now();
        let r = claim(&at, &items(), Duration::from_millis(1500));
        assert!(matches!(r, Claim::Forwarded), "{r:?}");
        assert!(
            t.elapsed() < Duration::from_millis(400),
            "{:?}",
            t.elapsed()
        );
        assert_eq!(got.recv_timeout(Duration::from_secs(1)).unwrap(), items());
        // the dripping sender is cut at the whole-message deadline (500 ms), not per byte
        assert!(slow.join().unwrap(), "the drip should have been cut off");
        drop(p);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn breaker_b3_a_sender_that_never_commits_is_not_delivered() {
        use std::os::unix::net::UnixStream;
        let d = dir("nocommit");
        let (at, p, got) = serving(&d, "/data/nocommit");
        let mut c = UnixStream::connect(&at.socket).unwrap();
        c.write_all(&encode(&items())).unwrap();
        let mut ack = [0u8; 2];
        c.read_exact(&mut ack).unwrap();
        assert_eq!(&ack, ACK);
        // a launch that timed out here would now start on its own: it sends no commit byte
        std::thread::sleep(SERVE_DEADLINE + Duration::from_millis(300));
        assert!(got.try_recv().is_err(), "delivered without a commit");
        drop((c, p));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn breaker_b10_after_stop_nothing_is_answered_or_delivered() {
        let d = dir("stop");
        let (at, p, got) = serving(&d, "/data/stop");
        p.stop();
        let t = Instant::now();
        assert!(matches!(
            claim(&at, &items(), Duration::from_millis(1500)),
            Claim::Alone(_)
        ));
        // (refused at once, not after the wait)
        assert!(
            t.elapsed() < Duration::from_millis(1000),
            "{:?}",
            t.elapsed()
        );
        assert!(got.recv_timeout(Duration::from_millis(300)).is_err());
        drop(p);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Windows: is some other process able to take the pipe's name right now? (A second
    /// `CreateNamedPipeW` with `FILE_FLAG_FIRST_PIPE_INSTANCE` fails while any instance lives.)
    #[cfg(windows)]
    fn name_is_taken(at: &Endpoint) -> bool {
        os::instance(&at.pipe, true).is_err()
    }

    #[cfg(windows)]
    #[test]
    fn review_blocker_the_pipe_is_this_users_and_systems_only() {
        let d = dir("dacl");
        let at = Endpoint::new(&d, Path::new("/data/dacl")).unwrap();
        let Claim::Primary(p) = claim(&at, &[], Duration::from_secs(1)) else {
            panic!()
        };
        let first = p.first.lock().unwrap();
        let sddl = os::dacl_sddl(first.as_ref().unwrap());
        // exactly two allow entries (this user, SYSTEM), protected from inheritance
        assert!(sddl.starts_with("D:P"), "{sddl}");
        assert_eq!(sddl.matches("(A;").count(), 2, "{sddl}");
        assert_eq!(sddl.matches("(").count(), 2, "{sddl}");
        // (SDDL writes some well-known accounts as an alias: the built-in Administrator, which
        // CI's runner is, as LA)
        let me = os::my_sid();
        let alias = if me.ends_with("-500") {
            "LA"
        } else {
            me.as_str()
        };
        assert!(
            sddl.contains(&format!(";;;{me})")) || sddl.contains(&format!(";;;{alias})")),
            "{sddl}"
        );
        assert!(sddl.contains(";;;SY)"), "{sddl}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(windows)]
    #[test]
    fn review_blocker_the_first_pipe_instance_flag_keeps_squatters_out() {
        let d = dir("first");
        let at = Endpoint::new(&d, Path::new("/data/first")).unwrap();
        let Claim::Primary(p) = claim(&at, &[], Duration::from_secs(1)) else {
            panic!()
        };
        // (a second launch's `listen`, or a squatter, cannot make a first instance)
        assert!(name_is_taken(&at));
        let (to, got) = mpsc::channel();
        p.serve(move |i| drop(to.send(i))).unwrap();
        assert!(name_is_taken(&at));
        assert!(matches!(
            claim(&at, &items(), Duration::from_secs(2)),
            Claim::Forwarded
        ));
        assert_eq!(got.recv_timeout(Duration::from_secs(2)).unwrap(), items());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(windows)]
    #[test]
    fn breaker_b2_a_pipe_instance_exists_between_every_two_connections() {
        let d = dir("always");
        let at = Endpoint::new(&d, Path::new("/data/always")).unwrap();
        let Claim::Primary(p) = claim(&at, &[], Duration::from_secs(1)) else {
            panic!()
        };
        let (to, got) = mpsc::channel();
        p.serve(move |i| drop(to.send(i))).unwrap();
        for round in 0..20 {
            // a client that connects and goes away, then a real launch; after each the name is
            // still held (the next instance was made before the served one closed)
            drop(
                std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&at.pipe)
                    .unwrap(),
            );
            assert!(name_is_taken(&at), "round {round}: after a client left");
            assert!(matches!(
                claim(&at, &items(), Duration::from_secs(2)),
                Claim::Forwarded
            ));
            assert!(name_is_taken(&at), "round {round}: after a launch");
            assert_eq!(got.recv_timeout(Duration::from_secs(2)).unwrap(), items());
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ac_si_10_the_check_is_cheap_when_nothing_runs() {
        // (release: 0.05 ms Linux, 0.9 ms on the owner's Windows PC, docs/perf.md
        // `PERF instance_check_ms`; a debug build on a CI runner took 146 ms on Windows. What this
        // guards: nothing running never waits for an answer, i.e. stays far below the 1.5 s
        // forward timeout.)
        let d = dir("cheap");
        let at = Endpoint::new(&d, Path::new("/data/cheap")).unwrap();
        let t = Instant::now();
        let first = claim(&at, &[], Duration::from_secs(1));
        assert!(matches!(first, Claim::Primary(_)));
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The child side of the two-process test: a second launch (run only when the parent asks).
    #[test]
    fn si_child_launch() {
        let Some(d) = std::env::var_os("LUCIDRA_SI_CHILD") else {
            return;
        };
        let at = Endpoint::new(Path::new(&d), Path::new("/data/procs")).unwrap();
        match claim(&at, &items(), Duration::from_secs(3)) {
            Claim::Forwarded => {}
            other => panic!("not forwarded: {other:?}"),
        }
    }

    #[test]
    fn ac_si_1_two_processes_the_second_hands_over_and_exits() {
        let d = dir("procs");
        let at = Endpoint::new(&d, Path::new("/data/procs")).unwrap();
        let Claim::Primary(first) = claim(&at, &[], Duration::from_secs(1)) else {
            panic!()
        };
        let (to, got) = mpsc::channel();
        first
            .serve(move |items| {
                let _ = to.send(items);
            })
            .unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "instance::tests::si_child_launch", "--nocapture"])
            .env("LUCIDRA_SI_CHILD", &d)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        // (bounded: the child is killed if it hangs)
        let deadline = Instant::now() + Duration::from_secs(20);
        let status = loop {
            if let Some(st) = child.try_wait().unwrap() {
                break st;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the second process hung");
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(status.success());
        assert_eq!(got.recv_timeout(Duration::from_secs(2)).unwrap(), items());
        drop(first);
        let _ = std::fs::remove_dir_all(&d);
    }
}
