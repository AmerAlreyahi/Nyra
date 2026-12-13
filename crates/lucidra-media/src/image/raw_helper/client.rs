// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's side: the lazily spawned helper child and the requests sent to it.
use std::io::BufReader;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use super::codec::*;
use super::guard::TempGuard;
#[cfg(windows)]
use super::guard::WinJob;
#[cfg(windows)]
use super::mem_limit_bytes;
use super::{
    DEFAULT_FULL_TIMEOUT, DEFAULT_OPEN_TIMEOUT, OpenPixels, OpenReply, request_timeout,
    resolve_command,
};
use crate::image::decode::Error;
use crate::image::decode::Rgba;
use crate::image::pool::Ticket;

static HELPER: Mutex<Option<Client>> = Mutex::new(None);
static NEXT_REQ: AtomicU64 = AtomicU64::new(1);

/// Stops and reaps the running helper process, if any.
pub fn shutdown() {
    let old = HELPER.lock().unwrap_or_else(|e| e.into_inner()).take();
    drop(old);
}

/// PID of the currently running helper process (`None` before the first RAW or after a crash).
pub fn helper_pid() -> Option<u32> {
    HELPER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|c| c.child.id())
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
