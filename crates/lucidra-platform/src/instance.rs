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
//!   Bounded: at most [`MAX_PATHS`] paths of [`MAX_PATH_BYTES`] each. The running instance
//!   answers `OK` from its listener thread (never the UI thread), so a busy window does not hold
//!   the second process; it waits at most the caller's timeout, then starts on its own (the
//!   library's lock then says the catalog is in use, ADR 0013).
//!
//! The key (`Endpoint::for_data_dir`) is a hash of the library's data folder: a test or perf run
//! with its own `LUCIDRA_DATA_DIR` never talks to the user's Lucidra.
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The message's first bytes (its version: a newer format gets a new magic).
pub const MAGIC: &[u8; 8] = b"LUCIDRA1";
/// The answer of the running instance once it has the paths.
pub const ACK: &[u8; 2] = b"OK";
/// Paths per message (more are dropped by the sender).
pub const MAX_PATHS: usize = 4096;
/// Bytes per path (Windows: UTF-16 bytes).
pub const MAX_PATH_BYTES: usize = 64 * 1024;
/// How long the running instance waits for a connected sender's message.
#[cfg(unix)]
const READ_TIMEOUT: Duration = Duration::from_secs(2);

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
    #[cfg(unix)]
    listener: std::os::unix::net::UnixListener,
    #[cfg(unix)]
    socket: PathBuf,
    #[cfg(windows)]
    first: std::sync::Mutex<Option<std::os::windows::io::OwnedHandle>>,
    #[cfg(windows)]
    pipe: String,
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
/// instance never holds this process past `timeout`; the thread ends with the process).
fn forward(at: &Endpoint, items: &[Item], timeout: Duration) -> io::Result<()> {
    let message = encode(items);
    let (to, from) = mpsc::channel();
    let at = at.clone();
    let deadline = Instant::now() + timeout;
    std::thread::Builder::new()
        .name("lucidra-forward".into())
        .spawn(move || {
            let _ = to.send(send(&at, &message, deadline));
        })?;
    match from.recv_timeout(timeout) {
        Ok(r) => r,
        Err(_) => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the running Lucidra did not answer",
        )),
    }
}

/// The message for `items` (the sender caps them at [`MAX_PATHS`]; a path over
/// [`MAX_PATH_BYTES`] is left out).
pub fn encode(items: &[Item]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    let kept: Vec<(Vec<u8>, bool)> = items
        .iter()
        .map(|i| (path_bytes(&i.path), i.folder))
        .filter(|(b, _)| b.len() <= MAX_PATH_BYTES)
        .take(MAX_PATHS)
        .collect();
    out.extend_from_slice(&(kept.len() as u32).to_le_bytes());
    for (b, folder) in kept {
        out.push(u8::from(folder));
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(&b);
    }
    out
}

/// Reads one message from `r` (bounded: a count or a length over the caps, a wrong magic, a
/// path that is not the platform's encoding or a short read is an error, never a panic).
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
    for _ in 0..n {
        let mut flag = [0u8; 1];
        r.read_exact(&mut flag)?;
        let len = read_u32(r)? as usize;
        if len > MAX_PATH_BYTES {
            return Err(bad("path too long"));
        }
        let mut b = vec![0u8; len];
        r.read_exact(&mut b)?;
        let path = path_from(b).ok_or_else(|| bad("not a path"))?;
        out.push(Item {
            path,
            folder: flag[0] == 1,
        });
    }
    Ok(out)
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

/// Serves one connection: reads the message, hands it on, answers `OK`.
fn serve_one(
    conn: &mut (impl Read + Write),
    deliver: &mut impl FnMut(Vec<Item>),
) -> io::Result<()> {
    let items = decode(conn)?;
    deliver(items);
    conn.write_all(ACK)?;
    conn.flush()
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
    use std::io::{self, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;
    use std::time::Instant;

    use super::{Endpoint, File, Item, Primary};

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
            listener,
            socket: at.socket.clone(),
        })
    }

    pub(super) fn send(at: &Endpoint, message: &[u8], deadline: Instant) -> io::Result<()> {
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
        conn.write_all(message)?;
        conn.flush()?;
        super::read_ack(&mut conn)
    }

    impl Primary {
        /// Serves the endpoint on a thread of its own until the process ends: each message's
        /// paths go to `deliver` (from that thread), then the sender gets its `OK`. One sender at
        /// a time, each given [`super::READ_TIMEOUT`] to send.
        pub fn serve(&self, mut deliver: impl FnMut(Vec<Item>) + Send + 'static) -> io::Result<()> {
            let listener = self.listener.try_clone()?;
            std::thread::Builder::new()
                .name("lucidra-instance".into())
                .spawn(move || {
                    for conn in listener.incoming() {
                        let Ok(mut conn) = conn else { continue };
                        let _ = conn.set_read_timeout(Some(super::READ_TIMEOUT));
                        let _ = conn.set_write_timeout(Some(super::READ_TIMEOUT));
                        let _ = super::serve_one(&mut conn, &mut deliver);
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
    use std::io::{self, Write};
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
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
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
        PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
        PIPE_WAIT,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

    use super::{Endpoint, File, Item, Primary};

    const ERROR_PIPE_BUSY: i32 = 231;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// This user's SID as text (`S-1-5-21-…`).
    fn user_sid() -> io::Result<String> {
        // SAFETY: a token handle we open and close; a buffer sized by the first call; the SID
        // string is freed with LocalFree.
        unsafe {
            let mut token: HANDLE = 0;
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut len = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
            let mut buf = vec![0u8; len as usize];
            let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
            CloseHandle(token);
            if ok == 0 {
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

    /// A pipe instance only this user (and SYSTEM) can open, never from another machine.
    fn instance(name: &str, first: bool) -> io::Result<OwnedHandle> {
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
            first: std::sync::Mutex::new(Some(first)),
            pipe: at.pipe.clone(),
        })
    }

    pub(super) fn send(at: &Endpoint, message: &[u8], deadline: Instant) -> io::Result<()> {
        // (std opens a pipe as a file; busy or not made yet: try again until the deadline)
        let mut conn = loop {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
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
        // the running instance may bring its window to the front (this process was started by
        // the user, so it may hand that right on)
        {
            use std::os::windows::io::AsRawHandle;
            let mut pid = 0u32;
            // SAFETY: the pipe handle is open for the call; pid is a plain out value.
            unsafe {
                if GetNamedPipeServerProcessId(conn.as_raw_handle() as _, &mut pid) != 0 {
                    AllowSetForegroundWindow(pid);
                }
            }
        }
        conn.write_all(message)?;
        conn.flush()?;
        super::read_ack(&mut conn)
    }

    impl Primary {
        /// Serves the pipe on a thread of its own until the process ends: each message's paths go
        /// to `deliver` (from that thread), then the sender gets its `OK`. One sender at a time.
        // ponytail: blocking pipe reads (no overlapped IO): a same-user process that connects and
        // never writes stalls the listener (later launches then time out and start on their own);
        // use overlapped reads with a timeout if that is ever seen.
        pub fn serve(&self, mut deliver: impl FnMut(Vec<Item>) + Send + 'static) -> io::Result<()> {
            let mut next = self.first.lock().unwrap_or_else(|e| e.into_inner()).take();
            let name = self.pipe.clone();
            std::thread::Builder::new()
                .name("lucidra-instance".into())
                .spawn(move || {
                    loop {
                        let pipe = match next.take() {
                            Some(p) => p,
                            None => match instance(&name, false) {
                                Ok(p) => p,
                                Err(_) => return,
                            },
                        };
                        use std::os::windows::io::AsRawHandle;
                        let h = pipe.as_raw_handle() as HANDLE;
                        // SAFETY: an open pipe instance we own; blocking connect.
                        let connected = unsafe {
                            ConnectNamedPipe(h, std::ptr::null_mut()) != 0
                                || GetLastError() == ERROR_PIPE_CONNECTED
                        };
                        if !connected {
                            continue;
                        }
                        let mut conn = File::from(pipe);
                        let _ = super::serve_one(&mut conn, &mut deliver);
                        // SAFETY: the same open handle (closed when `conn` drops below).
                        unsafe { DisconnectNamedPipe(conn_handle(&conn)) };
                    }
                })?;
            Ok(())
        }
    }

    fn conn_handle(f: &File) -> HANDLE {
        use std::os::windows::io::AsRawHandle;
        f.as_raw_handle() as HANDLE
    }
}

use os::{listen, send};

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lci-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn items() -> Vec<Item> {
        vec![
            Item {
                path: PathBuf::from("/home/a/My Photos/رحلة وادي رم.jpg"),
                folder: false,
            },
            Item {
                path: PathBuf::from("/home/a/Music folder"),
                folder: true,
            },
        ]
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
