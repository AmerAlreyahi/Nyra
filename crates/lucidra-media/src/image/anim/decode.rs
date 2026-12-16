// SPDX-License-Identifier: GPL-3.0-or-later
//! Streaming animation decoder for GIF, WebP and APNG (`docs/specs/animated.md`, AC-AN-1, AC-AN-3,
//! AC-AN-4). Decodes one frame at a time without loading all frames into memory, honours the
//! existing decode size budget (`MAX_ALLOC`) and cancels cleanly via [`Ticket`].
use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use image::codecs::gif::GifDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder, ImageDecoder, Limits};

use super::timing::{LoopCount, from_image_delay};
use crate::image::budget;
use crate::image::decode::{self, Error, MAX_ALLOC, MAX_SIDE, Rgba, SharedSource, Source};
use crate::image::format::Format;
use crate::image::pool::Ticket;

/// Shared byte buffer that implements `AsRef<[u8]>` so `Cursor<SharedBytes>` is `'static`.
#[derive(Clone)]
struct SharedBytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for SharedBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Summary of an animated image, probed from its container headers without decoding pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimInfo {
    pub width: u32,
    pub height: u32,
    /// Total frame count when known from the container header (APNG `acTL`, or GIF scan when small).
    /// `None` when the container does not store a frame count up front (streamed to find out).
    pub frame_count: Option<usize>,
    pub loop_count: LoopCount,
    pub format: Format,
}

/// One decoded animation frame in upright RGBA8.
#[derive(Debug, Clone)]
pub struct AnimFrame {
    /// Zero-based frame index within the current pass.
    pub index: usize,
    pub rgba: Rgba,
    /// Normalised display delay (`< 20 ms` already clamped to `100 ms`).
    pub delay: Duration,
}

impl AnimFrame {
    pub fn bytes(&self) -> usize {
        self.rgba.pixels.len()
    }
}

/// Outcome of requesting the next frame from [`AnimDecoder`].
#[derive(Debug)]
pub enum FrameStep {
    /// Next decoded frame.
    Frame(AnimFrame),
    /// Clean end of the animation stream (all frames decoded for this pass).
    Done,
    /// Stream ended prematurely after at least one valid frame (AC-AN-4: hold last good frame).
    Truncated,
    /// Mid-way decode failure (AC-AN-4: hold last good frame + quiet note).
    Error(Error),
    /// Decoding was cancelled via [`Ticket`].
    Cancelled,
}

/// Fast check: returns `true` only for multi-frame GIF, WebP or APNG files.
/// Still GIF, WebP and PNG files return `false` (AC-AN-1).
pub fn is_animated(src: &Source) -> bool {
    matches!(probe_info(&src.bytes, src.format), Ok(Some(_)))
}

/// Probes `bytes` of `format` for animation metadata without decoding any pixels.
/// Returns `Ok(None)` for still images (including 1-frame GIF/WebP/PNG), `Err(Error::TooLarge)`
/// when the canvas exceeds `MAX_ALLOC`, and `Ok(Some(AnimInfo))` for animated GIF/WebP/APNG.
pub fn probe_info(bytes: &[u8], format: Format) -> Result<Option<AnimInfo>, Error> {
    match format {
        Format::Gif => probe_gif(bytes),
        Format::WebP => probe_webp(bytes),
        Format::Png => probe_apng(bytes),
        _ => Ok(None),
    }
}

fn check_canvas_budget(w: u32, h: u32) -> Result<(), Error> {
    if w == 0 || h == 0 {
        return Err(Error::Damaged("zero size".into()));
    }
    if w > MAX_SIDE || h > MAX_SIDE || u64::from(w) * u64::from(h) * 4 > MAX_ALLOC {
        return Err(Error::TooLarge);
    }
    Ok(())
}

/// Dimensions a `w × h` animation frame will have after downscaling to `room` device pixels
/// (matching `decode::halve_to` used by the still screen level, review item 3).
pub fn screen_frame_size(w: u32, h: u32, room: (u32, u32)) -> (u32, u32) {
    let (mw, mh) = decode::fit_size(w, h, room);
    let (mut cw, mut ch) = (w.max(1), h.max(1));
    while (cw / 2 >= mw.max(1) && ch / 2 >= mh.max(1)) || cw.max(ch) / 2 >= MAX_SIDE {
        cw = (cw / 2).max(1);
        ch = (ch / 2).max(1);
    }
    if cw.max(ch) > MAX_SIDE {
        return decode::fit_size(cw, ch, (MAX_SIDE, MAX_SIDE));
    }
    (cw, ch)
}

fn image_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    limits
}

/// Scans GIF block structure without decoding LZW pixels: detects whether there are ≥ 2 image
/// descriptors and reads any NETSCAPE2.0 / ANIMEXTS1.0 loop count.
fn probe_gif(bytes: &[u8]) -> Result<Option<AnimInfo>, Error> {
    if bytes.len() < 13 || (!bytes.starts_with(b"GIF87a") && !bytes.starts_with(b"GIF89a")) {
        return Err(Error::Damaged("invalid GIF header".into()));
    }
    let width = u32::from(u16::from_le_bytes([bytes[6], bytes[7]]));
    let height = u32::from(u16::from_le_bytes([bytes[8], bytes[9]]));
    check_canvas_budget(width, height)?;

    let packed = bytes[10];
    let mut pos = 13usize;
    if packed & 0x80 != 0 {
        let gct_len = 3usize << ((packed & 0x07) + 1);
        pos = pos.saturating_add(gct_len);
    }

    let mut frames = 0usize;
    let mut loop_count = LoopCount::Infinite;
    let mut saw_netscape = false;

    while pos < bytes.len() {
        match bytes[pos] {
            0x3B => break, // Trailer
            0x2C => {
                // Image Descriptor: 1 byte separator + 9 bytes fields
                if pos + 10 > bytes.len() {
                    break;
                }
                frames += 1;
                if frames >= 2 && saw_netscape {
                    // We already know it's animated and have its loop count; no need to scan 10k
                    // frames synchronously on open (AC-AN-4).
                    return Ok(Some(AnimInfo {
                        width,
                        height,
                        frame_count: None,
                        loop_count,
                        format: Format::Gif,
                    }));
                }
                let img_packed = bytes[pos + 9];
                pos += 10;
                if img_packed & 0x80 != 0 {
                    let lct_len = 3usize << ((img_packed & 0x07) + 1);
                    pos = pos.saturating_add(lct_len);
                }
                // LZW minimum code size byte
                if pos >= bytes.len() {
                    break;
                }
                pos += 1;
                pos = skip_gif_subblocks(bytes, pos);
            }
            0x21 => {
                // Extension block
                if pos + 2 > bytes.len() {
                    break;
                }
                let label = bytes[pos + 1];
                pos += 2;
                if label == 0xFF
                    && pos + 12 <= bytes.len()
                    && bytes[pos] == 11
                    && (&bytes[pos + 1..pos + 12] == b"NETSCAPE2.0"
                        || &bytes[pos + 1..pos + 12] == b"ANIMEXTS1.0")
                {
                    let sub_at = pos + 12;
                    if sub_at + 4 <= bytes.len() && bytes[sub_at] == 3 && bytes[sub_at + 1] == 1 {
                        let n = u16::from_le_bytes([bytes[sub_at + 2], bytes[sub_at + 3]]);
                        // GIF NETSCAPE repeat N means N additional repeats after the first play,
                        // i.e. N + 1 total plays (matching browsers, review item 13).
                        loop_count = match n {
                            0 => LoopCount::Infinite,
                            k => LoopCount::Finite(u32::from(k) + 1),
                        };
                        saw_netscape = true;
                        if frames >= 2 {
                            return Ok(Some(AnimInfo {
                                width,
                                height,
                                frame_count: None,
                                loop_count,
                                format: Format::Gif,
                            }));
                        }
                    }
                }
                pos = skip_gif_subblocks(bytes, pos);
            }
            _ => {
                // Unknown padding or garbage byte: advance by 1 so we never loop forever.
                pos += 1;
            }
        }
    }

    if frames < 2 {
        return Ok(None);
    }
    Ok(Some(AnimInfo {
        width,
        height,
        frame_count: Some(frames),
        loop_count,
        format: Format::Gif,
    }))
}

fn skip_gif_subblocks(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() {
        let len = usize::from(bytes[pos]);
        pos += 1;
        if len == 0 {
            break;
        }
        pos = pos.saturating_add(len);
    }
    pos
}

/// Probes WebP for the `ANIM` flag via `WebPDecoder::has_animation()` and reads the `ANIM` chunk's
/// loop count.
fn probe_webp(bytes: &[u8]) -> Result<Option<AnimInfo>, Error> {
    let mut dec = WebPDecoder::new(Cursor::new(bytes)).map_err(decode::image_error)?;
    dec.set_limits(image_limits())
        .map_err(decode::image_error)?;
    let (width, height) = dec.dimensions();
    check_canvas_budget(width, height)?;
    if !dec.has_animation() {
        return Ok(None);
    }
    let (loop_count, anmf_count) = scan_webp_anim_chunks(bytes);
    if anmf_count < 2 {
        return Ok(None);
    }
    Ok(Some(AnimInfo {
        width,
        height,
        frame_count: Some(anmf_count),
        loop_count,
        format: Format::WebP,
    }))
}

fn scan_webp_anim_chunks(bytes: &[u8]) -> (LoopCount, usize) {
    let mut loop_count = LoopCount::Infinite;
    let mut frames = 0usize;
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return (loop_count, frames);
    }
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let fourcc = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let payload = pos + 8;
        if fourcc == b"ANIM" && payload + 6 <= bytes.len() && size >= 6 {
            let n = u16::from_le_bytes([bytes[payload + 4], bytes[payload + 5]]);
            loop_count = match n {
                0 => LoopCount::Infinite,
                k => LoopCount::Finite(u32::from(k)),
            };
        } else if fourcc == b"ANMF" {
            frames += 1;
        }
        // RIFF chunks are padded to even byte boundaries.
        let padded = size.saturating_add(size & 1);
        pos = payload.saturating_add(padded);
    }
    (loop_count, frames)
}

/// Probes PNG for an `acTL` chunk (APNG) with `num_frames >= 2`.
fn probe_apng(bytes: &[u8]) -> Result<Option<AnimInfo>, Error> {
    let mut dec =
        PngDecoder::with_limits(Cursor::new(bytes), image_limits()).map_err(decode::image_error)?;
    let (width, height) = dec.dimensions();
    check_canvas_budget(width, height)?;
    if !dec.is_apng().map_err(decode::image_error)? {
        return Ok(None);
    }
    let (num_frames, loop_count) = scan_apng_actl(bytes);
    if num_frames < 2 {
        return Ok(None);
    }
    // Make sure the APNG decoder itself can open under limits.
    let _ = dec.set_limits(image_limits());
    Ok(Some(AnimInfo {
        width,
        height,
        frame_count: Some(num_frames),
        loop_count,
        format: Format::Png,
    }))
}

fn scan_apng_actl(bytes: &[u8]) -> (usize, LoopCount) {
    if bytes.len() < 8 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return (0, LoopCount::Infinite);
    }
    let mut pos = 8usize;
    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let payload = pos + 8;
        if kind == b"acTL" && len >= 8 && payload + 8 <= bytes.len() {
            let num_frames = u32::from_be_bytes([
                bytes[payload],
                bytes[payload + 1],
                bytes[payload + 2],
                bytes[payload + 3],
            ]) as usize;
            let num_plays = u32::from_be_bytes([
                bytes[payload + 4],
                bytes[payload + 5],
                bytes[payload + 6],
                bytes[payload + 7],
            ]);
            let loop_count = match num_plays {
                0 => LoopCount::Infinite,
                k => LoopCount::Finite(k),
            };
            return (num_frames, loop_count);
        }
        if kind == b"IDAT" || kind == b"IEND" {
            // acTL must appear before IDAT per the APNG specification.
            break;
        }
        pos = payload.saturating_add(len).saturating_add(4);
    }
    (0, LoopCount::Infinite)
}

enum DecoderCmd {
    Next {
        room: Option<(u32, u32)>,
        ticket: Ticket,
        reply: mpsc::SyncSender<FrameStep>,
    },
    Rewind {
        reply: mpsc::SyncSender<Result<(), Error>>,
    },
}

/// Total frames decoded by `AnimDecoder` (for tests asserting 0 extra frames on rename/resize).
#[cfg(any(test, feature = "testing"))]
pub static ANIM_FRAMES_DECODED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Streaming, cancellable, size-budgeted frame decoder for animated GIF, WebP and APNG.
///
/// `image::Frames<'static>` is `!Send` (its internal `Box<dyn Iterator>` omits `+ Send`), so the
/// decoder keeps `Frames` confined to one sleeping worker thread (`mpsc::Receiver::recv`, zero
/// polling, exits immediately on drop). That makes `AnimDecoder` safely `Send` with zero `unsafe`
/// (review item 11).
pub struct AnimDecoder {
    info: AnimInfo,
    next_index: Arc<std::sync::atomic::AtomicUsize>,
    tx: mpsc::SyncSender<DecoderCmd>,
    #[cfg(test)]
    converter_lookups: Arc<std::sync::atomic::AtomicUsize>,
}

impl AnimDecoder {
    /// Opens an animated image from disk using the existing size-budgeted reader.
    pub fn open(path: &Path) -> Result<Option<AnimDecoder>, Error> {
        let src = decode::read(path)?;
        Self::from_shared(src.into_shared())
    }

    /// Opens an animated image from an already-read [`Source`].
    /// Returns `Ok(None)` for still images.
    pub fn from_source(src: &Source) -> Result<Option<AnimDecoder>, Error> {
        Self::from_bytes(src.bytes.clone(), src.format)
    }

    /// Opens an animated image from a [`SharedSource`] without re-reading disk, keeping its
    /// decode-budget reservation alive while the decoder runs (review item 15).
    pub fn from_shared(shared: SharedSource) -> Result<Option<AnimDecoder>, Error> {
        let Some(info) = probe_info(&shared.bytes, shared.format)? else {
            return Ok(None);
        };
        let bytes = shared.bytes.clone();
        let format = shared.format;
        Self::spawn(bytes, format, info, Some(shared), &budget::MEMORY)
    }

    /// Opens an animated image from shared bytes and a detected [`Format`].
    /// Returns `Ok(None)` for still images.
    pub fn from_bytes(bytes: Arc<Vec<u8>>, format: Format) -> Result<Option<AnimDecoder>, Error> {
        let Some(info) = probe_info(&bytes, format)? else {
            return Ok(None);
        };
        Self::spawn(bytes, format, info, None, &budget::MEMORY)
    }

    /// Opens an animated image using a caller-provided [`budget::Budget`] (tests: avoids blocking
    /// the global `MEMORY` budget while other media tests run in parallel, round-4 item 7).
    #[cfg(test)]
    pub(crate) fn from_bytes_with_budget(
        bytes: Arc<Vec<u8>>,
        format: Format,
        budget: &'static budget::Budget,
    ) -> Result<Option<AnimDecoder>, Error> {
        let Some(info) = probe_info(&bytes, format)? else {
            return Ok(None);
        };
        Self::spawn(bytes, format, info, None, budget)
    }

    fn spawn(
        bytes: Arc<Vec<u8>>,
        format: Format,
        info: AnimInfo,
        keep: Option<SharedSource>,
        budget: &'static budget::Budget,
    ) -> Result<Option<AnimDecoder>, Error> {
        let (tx, rx) = mpsc::sync_channel::<DecoderCmd>(1);
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), Error>>(1);
        let next_index = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let next_for_thread = next_index.clone();
        #[cfg(test)]
        let converter_lookups = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        #[cfg(test)]
        let lookups_for_thread = converter_lookups.clone();
        std::thread::Builder::new()
            .name("lucidra-anim-dec".into())
            .spawn(move || {
                // Keep `_keep` alive for the full lifetime of the decoder thread so the
                // file-byte reservation is held while the bytes are in use.
                let _keep = keep;
                run_decoder_thread(
                    bytes,
                    format,
                    info,
                    budget,
                    next_for_thread,
                    rx,
                    init_tx,
                    #[cfg(test)]
                    lookups_for_thread,
                );
            })
            .map_err(|e| Error::Io(e.to_string()))?;
        init_rx.recv().unwrap_or(Err(Error::Crashed))?;
        Ok(Some(AnimDecoder {
            info,
            next_index,
            tx,
            #[cfg(test)]
            converter_lookups,
        }))
    }

    /// Number of `colour::converter` cache lookups made by this decoder (tests: must be 1 per
    /// decoder, not 1 per frame, round-4 item 5).
    #[cfg(test)]
    pub(crate) fn converter_lookups(&self) -> usize {
        self.converter_lookups
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Metadata probed from the file's headers.
    pub fn info(&self) -> AnimInfo {
        self.info
    }

    /// Next frame index that will be yielded (single source of truth shared with the worker).
    pub fn next_index(&self) -> usize {
        self.next_index.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Resets the decoder to frame 0 without re-reading disk.
    pub fn rewind(&mut self) -> Result<(), Error> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.tx
            .send(DecoderCmd::Rewind { reply: reply_tx })
            .map_err(|_| Error::Crashed)?;
        reply_rx.recv().unwrap_or(Err(Error::Crashed))
    }

    /// Decodes the next frame at full canvas resolution, stopping if `ticket` is cancelled.
    pub fn next_frame(&mut self, ticket: &Ticket) -> FrameStep {
        self.next_frame_for(None, ticket)
    }

    /// Decodes the next frame, downscaling the composited frame to fit `room` device pixels when
    /// `room` is `Some` (matching the still pipeline's screen level, review item 3).
    pub fn next_frame_for(&mut self, room: Option<(u32, u32)>, ticket: &Ticket) -> FrameStep {
        if ticket.cancelled() {
            return FrameStep::Cancelled;
        }
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        if self
            .tx
            .send(DecoderCmd::Next {
                room,
                ticket: ticket.clone(),
                reply: reply_tx,
            })
            .is_err()
        {
            return FrameStep::Error(Error::Crashed);
        }
        loop {
            if ticket.cancelled() {
                return FrameStep::Cancelled;
            }
            match reply_rx.recv_timeout(std::time::Duration::from_millis(25)) {
                Ok(step) => return step,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return FrameStep::Error(Error::Crashed);
                }
            }
        }
    }
}

// ponytail: one sequential decoder: 1080p above ~30 fps drops frames (realistic 13–19 ms/frame
// decode shows 247/250 at 25 fps with 4 stalls and 400/500 at 50 fps with 32 stalls); decode ahead
// on a second thread when that matters.
#[allow(clippy::too_many_arguments)]
fn run_decoder_thread(
    bytes: Arc<Vec<u8>>,
    format: Format,
    info: AnimInfo,
    budget: &'static budget::Budget,
    next_index: Arc<std::sync::atomic::AtomicUsize>,
    rx: mpsc::Receiver<DecoderCmd>,
    init_tx: mpsc::SyncSender<Result<(), Error>>,
    #[cfg(test)] converter_lookups: Arc<std::sync::atomic::AtomicUsize>,
) {
    let (mut frames, icc) = match make_frames(bytes.clone(), format) {
        Ok(pair) => {
            let _ = init_tx.send(Ok(()));
            pair
        }
        Err(e) => {
            let _ = init_tx.send(Err(e));
            return;
        }
    };
    // Look up the colour converter once per decoder (round-3 item 7) instead of hashing/locking
    // `colour::cache::global` on every frame.
    let converter = icc.as_deref().and_then(|icc| {
        #[cfg(test)]
        converter_lookups.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::colour::converter(icc)
    });
    let truncated_container = is_truncated_container(&bytes, format);
    let canvas_bytes = u64::from(info.width) * u64::from(info.height) * 4;
    let mut decoded_any = false;
    // If a ticket cancels right after `frames.next()`, stash the raw frame here so the next
    // request consumes it without losing or shifting frame indices (round-5 item 1).
    let mut stashed: Option<image::Frame> = None;
    while let Ok(cmd) = rx.recv() {
        match cmd {
            DecoderCmd::Rewind { reply } => {
                let res = make_frames(bytes.clone(), format).map(|(f, _)| {
                    frames = f;
                    stashed = None;
                    next_index.store(0, std::sync::atomic::Ordering::Release);
                });
                let _ = reply.send(res);
            }
            DecoderCmd::Next {
                room,
                ticket,
                reply,
            } => {
                // ponytail: `image`'s GIF/APNG/WebP decoders allocate their own persistent internal
                // compositing/disposal canvas buffers (measured ~596 MB peak RSS / ~283 MB steady
                // on an 8192² GIF) outside `budget::MEMORY`; we reserve `canvas_bytes` per frame
                // while decoding so concurrent huge decodes serialize, and wake every ~25 ms to
                // honour `ticket` cancellation (round-2 item 1, round-3 item 8). Switch to custom
                // compositing if strict accounting of `image`'s internal canvas is ever needed.
                let Some(_work) = budget.reserve_cancellable(canvas_bytes, || ticket.cancelled())
                else {
                    let _ = reply.send(FrameStep::Cancelled);
                    continue;
                };
                let step = decode_one(
                    &mut frames,
                    &mut stashed,
                    converter.as_deref(),
                    &next_index,
                    &mut decoded_any,
                    truncated_container,
                    room,
                    &ticket,
                );
                drop(_work);
                let _ = reply.send(step);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn decode_one(
    frames: &mut image::Frames<'static>,
    stashed: &mut Option<image::Frame>,
    converter: Option<&crate::colour::transform::Converter>,
    next_index: &std::sync::atomic::AtomicUsize,
    decoded_any: &mut bool,
    truncated_container: bool,
    room: Option<(u32, u32)>,
    ticket: &Ticket,
) -> FrameStep {
    if ticket.cancelled() {
        return FrameStep::Cancelled;
    }
    let next = match stashed.take() {
        Some(f) => Some(Ok(f)),
        None => frames.next(),
    };
    match next {
        None => FrameStep::Done,
        Some(Ok(frame)) => {
            if ticket.cancelled() {
                // Never drop a frame already pulled from `frames.next()` (round-5 item 1).
                *stashed = Some(frame);
                return FrameStep::Cancelled;
            }
            let delay = from_image_delay(frame.delay());
            let buf = frame.into_buffer();
            let (width, height) = (buf.width(), buf.height());
            let mut rgba = Rgba {
                width,
                height,
                pixels: buf.into_raw(),
            };
            if let Some(room) = room {
                let fit = decode::fit_size(width, height, room);
                rgba = decode::halve_to(rgba, Some(fit), MAX_SIDE);
            }
            if let Some(conv) = converter {
                conv.apply(&mut rgba.pixels);
            }
            let index = next_index.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            *decoded_any = true;
            #[cfg(any(test, feature = "testing"))]
            ANIM_FRAMES_DECODED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            FrameStep::Frame(AnimFrame { index, rgba, delay })
        }
        Some(Err(e)) => {
            if *decoded_any && (has_unexpected_eof(&e) || truncated_container) {
                FrameStep::Truncated
            } else {
                FrameStep::Error(decode::image_error(e))
            }
        }
    }
}

fn make_frames(
    bytes: Arc<Vec<u8>>,
    format: Format,
) -> Result<(image::Frames<'static>, Option<Vec<u8>>), Error> {
    let cursor = Cursor::new(SharedBytes(bytes));
    let limits = image_limits();
    match format {
        Format::Gif => {
            let mut dec = GifDecoder::new(cursor).map_err(decode::image_error)?;
            dec.set_limits(limits).map_err(decode::image_error)?;
            Ok((dec.into_frames(), None))
        }
        Format::WebP => {
            let mut dec = WebPDecoder::new(cursor).map_err(decode::image_error)?;
            dec.set_limits(limits).map_err(decode::image_error)?;
            let icc = dec.icc_profile().ok().flatten();
            Ok((dec.into_frames(), icc))
        }
        Format::Png => {
            let mut dec = PngDecoder::with_limits(cursor, limits).map_err(decode::image_error)?;
            let icc = dec.icc_profile().ok().flatten();
            let apng = dec.apng().map_err(decode::image_error)?;
            Ok((apng.into_frames(), icc))
        }
        other => Err(Error::Unsupported(other.extensions()[0].into())),
    }
}

/// Walks the `std::error::Error::source` chain for an `io::ErrorKind::UnexpectedEof` (no string
/// matching, review item 12).
fn has_unexpected_eof(e: &(dyn std::error::Error + 'static)) -> bool {
    let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(err) = cur {
        if let Some(io) = err.downcast_ref::<std::io::Error>()
            && io.kind() == std::io::ErrorKind::UnexpectedEof
        {
            return true;
        }
        cur = err.source();
    }
    false
}

/// Structural container truncation check (no error-string matching, review item 12):
/// - WebP: RIFF declared payload length extends past `bytes.len()`, or an `ANMF` chunk is cut off.
/// - PNG/APNG: missing `IEND` chunk or a chunk whose length extends past `bytes.len()`.
/// - GIF: missing trailing `0x3B` trailer byte.
fn is_truncated_container(bytes: &[u8], format: Format) -> bool {
    match format {
        Format::WebP => {
            if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
                return true;
            }
            let riff_len = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
            if riff_len.saturating_add(8) > bytes.len() {
                return true;
            }
            let mut pos = 12usize;
            while pos + 8 <= bytes.len() {
                let size = u32::from_le_bytes([
                    bytes[pos + 4],
                    bytes[pos + 5],
                    bytes[pos + 6],
                    bytes[pos + 7],
                ]) as usize;
                let end = pos.saturating_add(8).saturating_add(size);
                if end > bytes.len() {
                    return true;
                }
                pos = end.saturating_add(size & 1);
            }
            false
        }
        Format::Png => {
            if bytes.len() < 8 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
                return true;
            }
            let mut pos = 8usize;
            while pos + 12 <= bytes.len() {
                let len = u32::from_be_bytes([
                    bytes[pos],
                    bytes[pos + 1],
                    bytes[pos + 2],
                    bytes[pos + 3],
                ]) as usize;
                let kind = &bytes[pos + 4..pos + 8];
                let end = pos.saturating_add(12).saturating_add(len);
                if end > bytes.len() {
                    return true;
                }
                if kind == b"IEND" {
                    return false;
                }
                pos = end;
            }
            true
        }
        Format::Gif => bytes.last() != Some(&0x3B),
        _ => false,
    }
}

#[cfg(test)]
#[path = "decode_tests.rs"]
mod tests;
