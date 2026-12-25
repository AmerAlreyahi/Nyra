// SPDX-License-Identifier: GPL-3.0-or-later
//! mpv reads a page's file, or a server's, through the app (stream_cb.h): the bytes come from a [`Pieces`],
//! fetched ahead by a thread of the stream's own, so that a stop never waits for the net. mpv is told no
//! address and no key, and the app's own client looks at the server's certificate (ADR 0033 §5).
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{Client, cstring, ffi};
use crate::video::Pieces;

/// The kind of address mpv is given ("nyra://3"): only what [`offer`] handed out is behind one.
const PROTOCOL: &CStr = c"nyra";
const BLOCK: usize = 128 << 10;
/// Blocks fetched ahead (mpv keeps its own 48 MB; this only spans the gap between two pieces).
const AHEAD: usize = 16;

type Block = std::io::Result<Vec<u8>>;

/// Files offered and not taken back, at most (the song that plays, the next, one asked for meanwhile).
const KEPT: usize = 8;

/// The files the app reads for one mpv. It must outlive mpv's handle.
#[derive(Default)]
pub(super) struct Feeds {
    /// mpv takes them.
    on: AtomicBool,
    list: Mutex<List>,
}

#[derive(Default)]
struct List {
    last: u64,
    offered: Vec<(u64, Arc<dyn Pieces>)>,
}

/// One open file.
struct Stream {
    from: Arc<dyn Pieces>,
    stopped: AtomicBool,
    at: Mutex<Place>,
}

#[derive(Default)]
struct Place {
    pos: u64,
    blocks: Option<Receiver<Block>>,
    /// What is left of the last block, from `used`.
    block: Vec<u8>,
    used: usize,
}

impl Feeds {
    /// Lets mpv ask for "nyra://" files. Without the call (a very old libmpv) none are offered.
    ///
    /// # Safety
    /// `self` stays where it is until mpv's handle is destroyed.
    pub(super) unsafe fn install(&self, mpv: &Client) {
        let add = mpv.lib.video.as_ref().and_then(|v| v.stream_cb_add_ro);
        // (before 1.106 mpv's struct has no `cancel_fn`)
        if let Some(add) = add.filter(|_| mpv.lib.api >= (1, 106)) {
            let me = std::ptr::from_ref(self) as *mut c_void;
            // SAFETY: a live handle; `me` outlives it (the caller's word).
            let r = unsafe { add(mpv.handle, PROTOCOL.as_ptr(), me, open) };
            self.on.store(r >= 0, Ordering::Relaxed);
        }
    }

    /// The address mpv opens `file` by; the ones offered before are taken back when `alone`.
    pub(super) fn offer(&self, file: &Arc<dyn Pieces>, alone: bool) -> Option<CString> {
        if !self.on.load(Ordering::Relaxed) {
            return None;
        }
        let mut list = self.list.lock().unwrap_or_else(|e| e.into_inner());
        if alone {
            list.offered.clear();
        } else if list.offered.len() == KEPT {
            list.offered.remove(0);
        }
        list.last += 1;
        let id = list.last;
        list.offered.push((id, file.clone()));
        Some(cstring(&format!("nyra://{id}")))
    }
}

unsafe extern "C" fn open(
    feeds: *mut c_void,
    uri: *mut c_char,
    info: *mut ffi::mpv_stream_cb_info,
) -> c_int {
    // SAFETY: `feeds` is `install`'s; mpv gives a string and a struct to fill, both valid for this call.
    let (feeds, uri, info) = unsafe {
        let feeds = &*(feeds as *const Feeds);
        (feeds, CStr::from_ptr(uri), &mut *info)
    };
    let id = uri
        .to_str()
        .ok()
        .and_then(|u| u.strip_prefix("nyra://")?.parse::<u64>().ok());
    let list = feeds.list.lock().unwrap_or_else(|e| e.into_inner());
    let Some((_, from)) = list.offered.iter().find(|(n, _)| Some(*n) == id) else {
        return ffi::ERROR_LOADING_FAILED;
    };
    let stream = Box::new(Stream {
        from: from.clone(),
        stopped: AtomicBool::new(false),
        at: Mutex::default(),
    });
    info.cookie = Box::into_raw(stream).cast();
    info.read_fn = Some(read);
    info.seek_fn = Some(seek);
    info.size_fn = Some(size);
    info.close_fn = Some(close);
    info.cancel_fn = Some(cancel);
    0
}

/// # Safety
/// `cookie` is a [`Stream`] that [`close`] has not taken yet (mpv's rule for these calls).
unsafe fn stream<'a>(cookie: *mut c_void) -> &'a Stream {
    // SAFETY: forwarded.
    unsafe { &*(cookie as *const Stream) }
}

unsafe extern "C" fn read(cookie: *mut c_void, buf: *mut c_char, n: u64) -> i64 {
    // SAFETY: mpv's cookie, and a buffer of `n` bytes that is ours for this call.
    let (s, to) = unsafe {
        let n = usize::try_from(n).unwrap_or(0).min(BLOCK);
        std::ptr::write_bytes(buf, 0, n);
        (
            stream(cookie),
            std::slice::from_raw_parts_mut(buf.cast::<u8>(), n),
        )
    };
    s.read(to).map_or(-1, |n| n as i64)
}

unsafe extern "C" fn seek(cookie: *mut c_void, to: i64) -> i64 {
    // SAFETY: mpv's cookie.
    let s = unsafe { stream(cookie) };
    let Some(pos) = u64::try_from(to).ok().filter(|p| *p <= s.from.size()) else {
        return ffi::ERROR_GENERIC.into();
    };
    let mut at = s.at.lock().unwrap_or_else(|e| e.into_inner());
    if at.pos != pos {
        // (the fetcher ends at its next block: nobody takes it)
        *at = Place {
            pos,
            ..Place::default()
        };
    }
    to
}

unsafe extern "C" fn size(cookie: *mut c_void) -> i64 {
    // SAFETY: mpv's cookie.
    unsafe { stream(cookie) }.from.size() as i64
}

unsafe extern "C" fn cancel(cookie: *mut c_void) {
    // SAFETY: mpv's cookie; this one call may come while another runs, and touches an atomic alone.
    unsafe { stream(cookie) }
        .stopped
        .store(true, Ordering::Relaxed);
}

unsafe extern "C" fn close(cookie: *mut c_void) {
    // SAFETY: from `Box::into_raw` in `open`; mpv makes no call after this one.
    drop(unsafe { Box::from_raw(cookie.cast::<Stream>()) });
}

impl Stream {
    /// The next bytes, 0 at the end; `None`: they could not be had.
    fn read(&self, to: &mut [u8]) -> Option<usize> {
        let mut at = self.at.lock().unwrap_or_else(|e| e.into_inner());
        if at.pos >= self.from.size() || to.is_empty() {
            return Some(0);
        }
        while at.used == at.block.len() {
            if self.stopped.load(Ordering::Relaxed) {
                return None;
            }
            if at.blocks.is_none() {
                at.blocks = Some(fetch(self.from.clone(), at.pos)?);
            }
            match at.blocks.as_ref()?.recv_timeout(Duration::from_millis(20)) {
                Ok(Ok(block)) => (at.block, at.used) = (block, 0),
                Err(RecvTimeoutError::Timeout) => {}
                // (a later read tries again from here)
                Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => {
                    at.blocks = None;
                    return None;
                }
            }
        }
        let left = &at.block[at.used..];
        let n = left.len().min(to.len());
        to[..n].copy_from_slice(&left[..n]);
        at.used += n;
        at.pos += n as u64;
        Some(n)
    }
}

/// Reads `from` on from `pos` until nobody takes the blocks any more.
fn fetch(from: Arc<dyn Pieces>, pos: u64) -> Option<Receiver<Block>> {
    let (to, blocks) = sync_channel(AHEAD);
    let started = std::thread::Builder::new()
        .name("lucidra-video-feed".into())
        .spawn(move || send_all(from.read_from(pos), &to));
    started.ok().map(|_| blocks)
}

fn send_all(mut from: impl Read, to: &SyncSender<Block>) {
    loop {
        let mut block = vec![0; BLOCK];
        let got = from.read(&mut block);
        let end = !matches!(got, Ok(n) if n > 0);
        let sent = to.send(got.map(|n| {
            block.truncate(n);
            block
        }));
        if end || sent.is_err() {
            return;
        }
    }
}
