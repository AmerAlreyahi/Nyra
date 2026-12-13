// SPDX-License-Identifier: GPL-3.0-or-later
//! Out-of-process camera RAW decoder (`lucidra-raw`, ADR 0017, amending ADR 0005).
//!
//! All `rawler` execution (viewer open, full develop, EXIF metadata, and library thumbnails for
//! `Format::Raw`) runs inside a single lazily spawned, long-lived child process (`lucidra
//! --raw-helper`). Hostile RAW files that trigger OOM, infinite IFD loops, allocation aborts, or
//! SIGSEGV inside `rawler` kill only the helper; the main process stays alive, returns
//! `Error::Damaged`, and lazily spawns a fresh helper on the next RAW request.
//!
//! Protocol: length-prefixed binary frames over stdin/stdout (`[u32 le_len][payload]`). Payloads
//! ≤ 4 MiB travel inline; larger pixel buffers (> 4 MiB, e.g. 24 MP = 96 MB RGBA8) are written by
//! the helper to a parent-owned temp file unlinked via a `Drop` guard (3.0× faster than a pipe on
//! 24 MP, zero leaked files even on SIGKILL).
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use super::decode::{self, Error, Header, Rgba};
use super::format::Format;
use super::meta::Meta;
use super::orient::Orientation;
use super::pool::Ticket;
use super::raw;

/// Pixel buffers up to this size travel inline in the stdout frame; larger ones use the
/// parent-owned temp file (measured 3.0× faster for 24 MP RGBA8 in ADR 0017).
const INLINE_PIXEL_LIMIT: usize = 4 << 20;
/// Maximum stdout/stdin frame size (16 MiB — pixel payloads > 4 MiB use the temp file).
const MAX_FRAME: usize = 16 << 20;
/// Maximum temp-file pixel payload the parent will read back (8192 × 8192 × 4 = 256 MiB).
const MAX_TEMP_PIXELS: u64 = 268_435_456;
/// Default OS memory cap on the helper process (2 GiB; overridable via `LUCIDRA_RAW_MEM_LIMIT_MB`).
const DEFAULT_MEM_LIMIT_MB: u64 = 2048;
/// Default wall-clock timeout for preview / open / thumbnail requests (5 s).
const DEFAULT_OPEN_TIMEOUT: Duration = Duration::from_secs(5);
/// Default wall-clock timeout for full RAW develop requests (15 s).
const DEFAULT_FULL_TIMEOUT: Duration = Duration::from_secs(15);

const OP_OPEN: u8 = 1;
const OP_FULL: u8 = 2;

const FLAG_ALLOW_DEVELOP: u8 = 1 << 0;
const FLAG_THUMB_ONLY: u8 = 1 << 1;

const STATUS_OK: u8 = 0;
const STATUS_ERR: u8 = 1;

const PIXEL_NONE: u8 = 0;
const PIXEL_INLINE: u8 = 1;
const PIXEL_TEMP_FILE: u8 = 2;

const STAGE_SCREEN: u8 = 1;
const STAGE_FULL: u8 = 2;

/// What [`open`] returns from the helper in a single round-trip.
#[derive(Debug)]
pub struct OpenReply {
    pub header: Header,
    pub meta: Meta,
    /// `None` when a neighbour RAW has no ≥ 640 px embedded preview (AC-RAW-5).
    pub pixels: Option<OpenPixels>,
}

#[derive(Debug)]
pub enum OpenPixels {
    Screen(Rgba),
    Full(Rgba),
}

// --- Configuration & global lazy client ---

struct ExecSpec {
    exe: PathBuf,
    args: Vec<String>,
}

static EXEC_OVERRIDE: Mutex<Option<ExecSpec>> = Mutex::new(None);
static HELPER: Mutex<Option<Client>> = Mutex::new(None);
static NEXT_REQ: AtomicU64 = AtomicU64::new(1);

/// Overrides the helper executable and arguments (used by integration tests to point to
/// `CARGO_BIN_EXE_lucidra-raw` or `CARGO_BIN_EXE_lucidra --raw-helper`). Also stops any running
/// helper so the next request spawns the new executable.
pub fn set_executable(exe: PathBuf, args: Vec<String>) {
    *EXEC_OVERRIDE.lock().unwrap_or_else(|e| e.into_inner()) = Some(ExecSpec { exe, args });
    shutdown();
}

/// Stops and reaps the running helper process, if any.
pub fn shutdown() {
    let old = HELPER.lock().unwrap_or_else(|e| e.into_inner()).take();
    drop(old);
}

/// True when RAW decoding should route through the `lucidra-raw` helper process.
/// Always `true` in the shipped binary and integration tests; inside `lucidra-media --lib` unit
/// tests (where `current_exe()` is the test runner), `true` once `set_executable` or
/// `LUCIDRA_RAW_HELPER` is set.
pub fn use_helper() -> bool {
    #[cfg(not(test))]
    {
        true
    }
    #[cfg(test)]
    {
        EXEC_OVERRIDE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
            || std::env::var_os("LUCIDRA_RAW_HELPER").is_some_and(|v| !v.is_empty())
    }
}

/// PID of the currently running helper process (`None` before the first RAW or after a crash).
pub fn helper_pid() -> Option<u32> {
    HELPER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|c| c.child.id())
}

fn resolve_command() -> Result<(PathBuf, Vec<String>), Error> {
    if let Some(spec) = EXEC_OVERRIDE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        return Ok((spec.exe.clone(), spec.args.clone()));
    }
    if let Ok(env_exe) = std::env::var("LUCIDRA_RAW_HELPER")
        && !env_exe.is_empty()
    {
        return Ok((PathBuf::from(env_exe), Vec::new()));
    }
    let exe = std::env::current_exe().map_err(|e| Error::Io(e.to_string()))?;
    Ok((exe, vec!["--raw-helper".into()]))
}

fn mem_limit_bytes() -> u64 {
    let mb = std::env::var("LUCIDRA_RAW_MEM_LIMIT_MB")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .map(|v| v.clamp(64, 16_384))
        .unwrap_or(DEFAULT_MEM_LIMIT_MB);
    mb * 1024 * 1024
}

fn request_timeout(default: Duration) -> Duration {
    std::env::var("LUCIDRA_RAW_TIMEOUT_MS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&ms| ms > 0)
        .map(Duration::from_millis)
        .unwrap_or(default)
}

// --- Public client entry points ---

/// Opens a RAW file through the helper process: returns header, EXIF metadata, and embedded
/// preview (or direct develop when `allow_develop` is true and no ≥ 640 px preview exists).
pub fn open(
    path: &Path,
    room: (u32, u32),
    allow_develop: bool,
    ticket: &Ticket,
) -> Result<OpenReply, Error> {
    if ticket.cancelled() {
        return Err(Error::Io("cancelled".into()));
    }
    let req_id = NEXT_REQ.fetch_add(1, Ordering::Relaxed);
    let temp = TempGuard::new(req_id);
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(OP_OPEN);
    enc.path(path);
    enc.u32(room.0);
    enc.u32(room.1);
    enc.u8(if allow_develop { FLAG_ALLOW_DEVELOP } else { 0 });
    enc.path(&temp.0);
    let timeout = request_timeout(if allow_develop {
        DEFAULT_FULL_TIMEOUT
    } else {
        DEFAULT_OPEN_TIMEOUT
    });
    let resp = send_request(req_id, &enc.buf, &temp.0, timeout, ticket)?;
    let header = resp
        .header
        .ok_or_else(|| Error::Damaged("missing RAW header".into()))?;
    let meta = resp.meta.unwrap_or_default();
    let pixels = resp.pixels.map(|(stage, rgba)| match stage {
        STAGE_FULL => OpenPixels::Full(rgba),
        _ => OpenPixels::Screen(rgba),
    });
    Ok(OpenReply {
        header,
        meta,
        pixels,
    })
}

/// Extracts a library thumbnail for a RAW file through the helper process (embedded preview only,
/// never full develop; returns `Error::Unsupported` when no usable preview exists).
pub fn thumb(path: &Path, side: u32, ticket: &Ticket) -> Result<Rgba, Error> {
    if ticket.cancelled() {
        return Err(Error::Io("cancelled".into()));
    }
    let req_id = NEXT_REQ.fetch_add(1, Ordering::Relaxed);
    let temp = TempGuard::new(req_id);
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(OP_OPEN);
    enc.path(path);
    enc.u32(side);
    enc.u32(side);
    enc.u8(FLAG_THUMB_ONLY);
    enc.path(&temp.0);
    let timeout = request_timeout(DEFAULT_OPEN_TIMEOUT);
    let resp = send_request(req_id, &enc.buf, &temp.0, timeout, ticket)?;
    resp.pixels
        .map(|(_, rgba)| rgba)
        .ok_or_else(|| Error::Unsupported("raw".into()))
}

/// Runs a full (or half-size for ≥ 45 MP) RAW develop through the helper process.
pub fn full(path: &Path, ticket: &Ticket) -> Result<Rgba, Error> {
    if ticket.cancelled() {
        return Err(Error::Io("cancelled".into()));
    }
    let req_id = NEXT_REQ.fetch_add(1, Ordering::Relaxed);
    let temp = TempGuard::new(req_id);
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(OP_FULL);
    enc.path(path);
    enc.path(&temp.0);
    let timeout = request_timeout(DEFAULT_FULL_TIMEOUT);
    let resp = send_request(req_id, &enc.buf, &temp.0, timeout, ticket)?;
    resp.pixels
        .map(|(_, rgba)| rgba)
        .ok_or_else(|| Error::Damaged("RAW develop produced no image".into()))
}

/// Parent-owned temp file path that is ALWAYS unlinked on drop (even on crash, OOM, or timeout).
struct TempGuard(PathBuf);

impl TempGuard {
    fn new(req_id: u64) -> Self {
        let name = format!("lucidra-raw-{}-{req_id}.rgba", std::process::id());
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

// --- Client process ownership ---

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<Result<Vec<u8>, Error>>,
    #[cfg(windows)]
    _job: Option<WinJob>,
}

impl Client {
    fn spawn() -> Result<Client, Error> {
        let (exe, args) = resolve_command()?;
        let mut cmd = Command::new(&exe);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .map_err(|e| Error::Io(format!("spawning RAW helper: {e}")))?;

        #[cfg(windows)]
        let _job = WinJob::assign(&child, mem_limit_bytes());

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| Error::Io("RAW helper stdin missing".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| Error::Io("RAW helper stdout missing".into()))?;

        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("lucidra-raw-read".into())
            .spawn(move || {
                let mut r = BufReader::new(stdout);
                loop {
                    match read_frame(&mut r) {
                        Ok(Some(frame)) => {
                            if tx.send(Ok(frame)).is_err() {
                                break;
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            let _ = tx.send(Err(e));
                            break;
                        }
                    }
                }
            });

        Ok(Client {
            child,
            stdin: Some(stdin),
            rx,
            #[cfg(windows)]
            _job,
        })
    }

    fn send(&mut self, payload: &[u8]) -> Result<(), Error> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| Error::Damaged("RAW helper closed".into()))?;
        write_frame(stdin, payload).map_err(|_| Error::Damaged("RAW helper exited".into()))
    }

    fn kill_and_reap(&mut self) {
        // Close stdin first, then force-kill and wait so no zombie remains.
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Graceful EOF first: helper exits cleanly on stdin close.
        self.stdin.take();
        let deadline = Instant::now() + Duration::from_millis(200);
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                _ => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    return;
                }
            }
        }
    }
}

fn send_request(
    req_id: u64,
    payload: &[u8],
    temp_path: &Path,
    timeout: Duration,
    ticket: &Ticket,
) -> Result<DecodedResponse, Error> {
    let mut guard = HELPER.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(Client::spawn()?);
    }
    let client = guard.as_mut().expect("spawned above");
    if client.send(payload).is_err() {
        // Helper died while idle; respawn once and retry.
        if let Some(mut old) = guard.take() {
            old.kill_and_reap();
        }
        *guard = Some(Client::spawn()?);
        let client = guard.as_mut().expect("respawned");
        client.send(payload)?;
    }
    let started = Instant::now();
    let frame = loop {
        if ticket.cancelled() {
            if let Some(mut c) = guard.take() {
                c.kill_and_reap();
            }
            return Err(Error::Io("cancelled".into()));
        }
        let elapsed = started.elapsed();
        if elapsed >= timeout {
            if let Some(mut c) = guard.take() {
                c.kill_and_reap();
            }
            return Err(Error::Damaged("RAW decode timed out".into()));
        }
        let wait = (timeout - elapsed).min(Duration::from_millis(50));
        let recv = guard.as_ref().expect("alive").rx.recv_timeout(wait);
        match recv {
            Ok(Ok(frame)) => break frame,
            Ok(Err(_)) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                // Helper crashed (SIGSEGV, OOM abort, etc.): kill/reap, report friendly Damaged,
                // and leave HELPER = None so the next RAW request spawns a fresh helper.
                if let Some(mut c) = guard.take() {
                    c.kill_and_reap();
                }
                return Err(Error::Damaged("corrupt or unsupported RAW file".into()));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
        }
    };
    decode_response(req_id, &frame, temp_path)
}

// --- Helper server loop (`lucidra --raw-helper`) ---

/// Runs the `lucidra-raw` helper loop on stdin/stdout until stdin closes, then exits 0.
/// Never returns.
pub fn serve() -> ! {
    install_process_guards();
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    while let Ok(Some(req_buf)) = read_frame(&mut reader) {
        let resp_buf = handle_request(&req_buf);
        if write_frame(&mut writer, &resp_buf).is_err() {
            break;
        }
    }
    std::process::exit(0);
}

fn handle_request(buf: &[u8]) -> Vec<u8> {
    let mut dec = Decoder::new(buf);
    let Some(req_id) = dec.u64() else {
        return encode_err(0, &Error::Damaged("malformed helper request".into()));
    };
    let Some(op) = dec.u8() else {
        return encode_err(req_id, &Error::Damaged("malformed helper op".into()));
    };
    let result = match op {
        OP_OPEN => handle_open(&mut dec),
        OP_FULL => handle_full(&mut dec),
        _ => Err(Error::Damaged("unknown helper op".into())),
    };
    match result {
        Ok(ok) => encode_ok(req_id, &ok),
        Err(e) => encode_err(req_id, &e),
    }
}

struct ServerOk {
    header: Option<Header>,
    meta: Option<Meta>,
    pixels: Option<(u8, Rgba, PathBuf)>,
}

fn handle_open(dec: &mut Decoder<'_>) -> Result<ServerOk, Error> {
    let path = dec
        .path()
        .ok_or_else(|| Error::Damaged("missing path".into()))?;
    let room_w = dec
        .u32()
        .ok_or_else(|| Error::Damaged("missing room_w".into()))?;
    let room_h = dec
        .u32()
        .ok_or_else(|| Error::Damaged("missing room_h".into()))?;
    let flags = dec
        .u8()
        .ok_or_else(|| Error::Damaged("missing flags".into()))?;
    let temp_path = dec
        .path()
        .ok_or_else(|| Error::Damaged("missing temp_path".into()))?;
    let allow_develop = (flags & FLAG_ALLOW_DEVELOP) != 0;
    let thumb_only = (flags & FLAG_THUMB_ONLY) != 0;

    let src = decode::read(&path)?;
    if src.format != Format::Raw {
        return Err(Error::Damaged("not a RAW file".into()));
    }
    let header = raw::header(&src)?;
    if thumb_only {
        let Some(prev) = raw::preview(&src, &header, (room_w, room_h))? else {
            return Err(Error::Unsupported("raw".into()));
        };
        let fitted = decode::halve_to(prev, None, room_w.max(1));
        return Ok(ServerOk {
            header: Some(header),
            meta: None,
            pixels: Some((STAGE_SCREEN, fitted, temp_path)),
        });
    }
    let meta = raw::meta(&src).unwrap_or_default();
    let pixels = match raw::preview(&src, &header, (room_w, room_h)) {
        Ok(Some(px)) => Some((STAGE_SCREEN, px, temp_path)),
        Ok(None) | Err(_) if allow_develop => {
            let dev = raw::develop(&src, &header)?;
            Some((STAGE_FULL, dev, temp_path))
        }
        Ok(None) | Err(_) => None,
    };
    Ok(ServerOk {
        header: Some(header),
        meta: Some(meta),
        pixels,
    })
}

fn handle_full(dec: &mut Decoder<'_>) -> Result<ServerOk, Error> {
    let path = dec
        .path()
        .ok_or_else(|| Error::Damaged("missing path".into()))?;
    let temp_path = dec
        .path()
        .ok_or_else(|| Error::Damaged("missing temp_path".into()))?;
    let src = decode::read(&path)?;
    if src.format != Format::Raw {
        return Err(Error::Damaged("not a RAW file".into()));
    }
    let header = raw::header(&src)?;
    let dev = raw::develop(&src, &header)?;
    Ok(ServerOk {
        header: Some(header),
        meta: None,
        pixels: Some((STAGE_FULL, dev, temp_path)),
    })
}

// --- OS process guards (memory cap + parent-death kill) ---

fn install_process_guards() {
    #[cfg(target_os = "linux")]
    unsafe {
        // Die immediately if parent exits or is killed (no orphaned helper).
        let _ = libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        let limit = mem_limit_bytes();
        let rlim = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        let _ = libc::setrlimit(libc::RLIMIT_AS, &rlim);
    }
    #[cfg(target_os = "macos")]
    unsafe {
        // Best-effort data segment cap (modern macOS ignores RLIMIT_AS).
        let limit = mem_limit_bytes();
        let rlim = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        let _ = libc::setrlimit(libc::RLIMIT_DATA, &rlim);
    }
}

#[cfg(windows)]
struct WinJob(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for WinJob {}

#[cfg(windows)]
impl WinJob {
    fn assign(child: &Child, mem_limit: u64) -> Option<WinJob> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
            info.ProcessMemoryLimit = mem_limit as usize;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                windows_sys::Win32::Foundation::CloseHandle(job);
                return None;
            }
            let proc_handle = child.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
            if AssignProcessToJobObject(job, proc_handle) == 0 {
                windows_sys::Win32::Foundation::CloseHandle(job);
                return None;
            }
            Some(WinJob(job))
        }
    }
}

#[cfg(windows)]
impl Drop for WinJob {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

// --- Framing & binary codec ---

fn write_frame(w: &mut impl Write, payload: &[u8]) -> std::io::Result<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "frame too large"))?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(payload)?;
    w.flush()
}

fn read_frame(r: &mut impl Read) -> Result<Option<Vec<u8>>, Error> {
    let mut len_buf = [0u8; 4];
    match r.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(Error::Io(e.to_string())),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME {
        return Err(Error::Damaged("helper frame exceeds limit".into()));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)
        .map_err(|_| Error::Damaged("truncated helper frame".into()))?;
    Ok(Some(buf))
}

struct Encoder {
    buf: Vec<u8>,
}

impl Encoder {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(256),
        }
    }
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.buf.extend_from_slice(b);
    }
    fn opt_str(&mut self, s: Option<&str>) {
        match s {
            Some(v) => {
                self.u8(1);
                self.bytes(v.as_bytes());
            }
            None => self.u8(0),
        }
    }
    fn opt_f64(&mut self, v: Option<f64>) {
        match v {
            Some(x) => {
                self.u8(1);
                self.f64(x);
            }
            None => self.u8(0),
        }
    }
    fn opt_u32(&mut self, v: Option<u32>) {
        match v {
            Some(x) => {
                self.u8(1);
                self.u32(x);
            }
            None => self.u8(0),
        }
    }
    fn path(&mut self, p: &Path) {
        let raw = path_to_bytes(p);
        self.bytes(&raw);
    }
}

struct Decoder<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Decoder<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let s = self.buf.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn f64(&mut self) -> Option<f64> {
        Some(f64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.u32()? as usize;
        self.take(len)
    }
    fn opt_str(&mut self) -> Option<Option<String>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(String::from_utf8_lossy(self.bytes()?).into_owned())),
            _ => None,
        }
    }
    fn opt_f64(&mut self) -> Option<Option<f64>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(self.f64()?)),
            _ => None,
        }
    }
    fn opt_u32(&mut self) -> Option<Option<u32>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(self.u32()?)),
            _ => None,
        }
    }
    fn path(&mut self) -> Option<PathBuf> {
        bytes_to_path(self.bytes()?)
    }
}

#[cfg(unix)]
fn path_to_bytes(p: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().to_vec()
}

#[cfg(unix)]
fn bytes_to_path(b: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Some(PathBuf::from(OsString::from(std::ffi::OsStr::from_bytes(
        b,
    ))))
}

#[cfg(windows)]
fn path_to_bytes(p: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str()
        .encode_wide()
        .flat_map(|w| w.to_le_bytes())
        .collect()
}

#[cfg(windows)]
fn bytes_to_path(b: &[u8]) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    if !b.len().is_multiple_of(2) {
        return None;
    }
    let wide: Vec<u16> = b
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    Some(PathBuf::from(OsString::from_wide(&wide)))
}

fn encode_ok(req_id: u64, ok: &ServerOk) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(STATUS_OK);
    match ok.header {
        Some(h) => {
            enc.u8(1);
            enc.u32(h.width);
            enc.u32(h.height);
            enc.u8(h.orientation.tag());
            enc.u64(h.file_bytes);
        }
        None => enc.u8(0),
    }
    match &ok.meta {
        Some(m) => {
            enc.u8(1);
            enc.opt_str(m.taken.as_deref());
            enc.opt_str(m.camera.as_deref());
            enc.opt_str(m.lens.as_deref());
            enc.opt_f64(m.f_number);
            enc.opt_f64(m.exposure);
            enc.opt_u32(m.iso);
            enc.opt_f64(m.focal_mm);
            match m.gps {
                Some((lat, lon)) => {
                    enc.u8(1);
                    enc.f64(lat);
                    enc.f64(lon);
                }
                None => enc.u8(0),
            }
        }
        None => enc.u8(0),
    }
    match &ok.pixels {
        None => enc.u8(PIXEL_NONE),
        Some((stage, rgba, temp_path)) => {
            if rgba.pixels.len() <= INLINE_PIXEL_LIMIT {
                enc.u8(PIXEL_INLINE);
                enc.u8(*stage);
                enc.u32(rgba.width);
                enc.u32(rgba.height);
                enc.bytes(&rgba.pixels);
            } else {
                match File::create(temp_path).and_then(|mut f| f.write_all(&rgba.pixels)) {
                    Ok(()) => {
                        enc.u8(PIXEL_TEMP_FILE);
                        enc.u8(*stage);
                        enc.u32(rgba.width);
                        enc.u32(rgba.height);
                        enc.u64(rgba.pixels.len() as u64);
                    }
                    Err(e) => return encode_err(req_id, &Error::Io(e.to_string())),
                }
            }
        }
    }
    enc.buf
}

fn encode_err(req_id: u64, err: &Error) -> Vec<u8> {
    let (code, msg): (u8, &str) = match err {
        Error::Missing => (0, ""),
        Error::Denied => (1, ""),
        Error::Io(s) => (2, s),
        Error::Empty => (3, ""),
        Error::Unsupported(s) => (4, s),
        Error::Damaged(s) => (5, s),
        Error::TooLarge => (6, ""),
        Error::Crashed => (7, ""),
    };
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(STATUS_ERR);
    enc.u8(code);
    enc.bytes(msg.as_bytes());
    enc.buf
}

struct DecodedResponse {
    header: Option<Header>,
    meta: Option<Meta>,
    pixels: Option<(u8, Rgba)>,
}

fn decode_response(
    expected_id: u64,
    buf: &[u8],
    temp_path: &Path,
) -> Result<DecodedResponse, Error> {
    let mut dec = Decoder::new(buf);
    let bad = || Error::Damaged("corrupt helper response".into());
    let req_id = dec.u64().ok_or_else(bad)?;
    if req_id != expected_id {
        return Err(bad());
    }
    let status = dec.u8().ok_or_else(bad)?;
    if status == STATUS_ERR {
        let code = dec.u8().ok_or_else(bad)?;
        let msg = String::from_utf8_lossy(dec.bytes().ok_or_else(bad)?).into_owned();
        return Err(match code {
            0 => Error::Missing,
            1 => Error::Denied,
            2 => Error::Io(msg),
            3 => Error::Empty,
            4 => Error::Unsupported(msg),
            5 => Error::Damaged(msg),
            6 => Error::TooLarge,
            _ => Error::Damaged(msg),
        });
    }
    if status != STATUS_OK {
        return Err(bad());
    }
    let header = match dec.u8().ok_or_else(bad)? {
        0 => None,
        1 => Some(Header {
            format: Format::Raw,
            width: dec.u32().ok_or_else(bad)?,
            height: dec.u32().ok_or_else(bad)?,
            orientation: Orientation::new(u32::from(dec.u8().ok_or_else(bad)?)),
            file_bytes: dec.u64().ok_or_else(bad)?,
        }),
        _ => return Err(bad()),
    };
    let meta = match dec.u8().ok_or_else(bad)? {
        0 => None,
        1 => Some(Meta {
            taken: dec.opt_str().ok_or_else(bad)?,
            camera: dec.opt_str().ok_or_else(bad)?,
            lens: dec.opt_str().ok_or_else(bad)?,
            f_number: dec.opt_f64().ok_or_else(bad)?,
            exposure: dec.opt_f64().ok_or_else(bad)?,
            iso: dec.opt_u32().ok_or_else(bad)?,
            focal_mm: dec.opt_f64().ok_or_else(bad)?,
            gps: match dec.u8().ok_or_else(bad)? {
                0 => None,
                1 => Some((dec.f64().ok_or_else(bad)?, dec.f64().ok_or_else(bad)?)),
                _ => return Err(bad()),
            },
        }),
        _ => return Err(bad()),
    };
    let pixels = match dec.u8().ok_or_else(bad)? {
        PIXEL_NONE => None,
        PIXEL_INLINE => {
            let stage = dec.u8().ok_or_else(bad)?;
            let width = dec.u32().ok_or_else(bad)?;
            let height = dec.u32().ok_or_else(bad)?;
            let px = dec.bytes().ok_or_else(bad)?.to_vec();
            let expected = (width as usize)
                .checked_mul(height as usize)
                .and_then(|n| n.checked_mul(4))
                .ok_or_else(bad)?;
            if px.len() != expected {
                return Err(bad());
            }
            Some((
                stage,
                Rgba {
                    width,
                    height,
                    pixels: px,
                },
            ))
        }
        PIXEL_TEMP_FILE => {
            let stage = dec.u8().ok_or_else(bad)?;
            let width = dec.u32().ok_or_else(bad)?;
            let height = dec.u32().ok_or_else(bad)?;
            let len = dec.u64().ok_or_else(bad)?;
            let expected = u64::from(width)
                .checked_mul(u64::from(height))
                .and_then(|n| n.checked_mul(4))
                .ok_or_else(bad)?;
            if len != expected || len > MAX_TEMP_PIXELS {
                return Err(Error::TooLarge);
            }
            let f = File::open(temp_path).map_err(|e| Error::Io(e.to_string()))?;
            let mut px = Vec::with_capacity(len as usize);
            f.take(len + 1)
                .read_to_end(&mut px)
                .map_err(|e| Error::Io(e.to_string()))?;
            if px.len() as u64 != len {
                return Err(bad());
            }
            Some((
                stage,
                Rgba {
                    width,
                    height,
                    pixels: px,
                },
            ))
        }
        _ => return Err(bad()),
    };
    Ok(DecodedResponse {
        header,
        meta,
        pixels,
    })
}
