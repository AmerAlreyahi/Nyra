// SPDX-License-Identifier: GPL-3.0-or-later
//! `LUCIDRA_TRACE_OPEN=1`: prints, on stderr, the milliseconds from the moment a photo is asked
//! for to each step on its way to the screen (the cover drawn, the header, each level decoded,
//! uploaded and first drawn, the glass pipeline made). Off unless the variable is set; nothing is
//! written anywhere but the terminal and nothing leaves the machine (docs/perf.md "First open").
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static ON: OnceLock<bool> = OnceLock::new();
static T0: Mutex<Option<Instant>> = Mutex::new(None);
/// The handle id last drawn by the Viewer's stage, and the glass pipelines seen made.
static DRAWN: AtomicU64 = AtomicU64::new(0);
static PIPELINES: AtomicU64 = AtomicU64::new(0);
/// Uploads asked for and finished (the frame lines say how many since the last frame).
static SENT: AtomicU64 = AtomicU64::new(0);
static BACK: AtomicU64 = AtomicU64::new(0);
static LAST_FRAME: Mutex<Option<Instant>> = Mutex::new(None);
static SEEN: Mutex<(u64, u64)> = Mutex::new((0, 0));

pub fn on() -> bool {
    *ON.get_or_init(|| std::env::var_os("LUCIDRA_TRACE_OPEN").is_some_and(|v| v != "0"))
}

/// A photo is being asked for: the clock restarts here.
pub fn start(what: &str) {
    if on() {
        *T0.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        DRAWN.store(0, Ordering::Relaxed);
        *LAST_FRAME.lock().unwrap_or_else(|e| e.into_inner()) = None;
        eprintln!("open-trace    +0.0 ms  {what}");
    }
}

pub fn mark(what: impl std::fmt::Display) {
    if on() {
        let t0 = *T0.lock().unwrap_or_else(|e| e.into_inner());
        let ms = t0.map_or(f64::NAN, |t| t.elapsed().as_secs_f64() * 1e3);
        eprintln!("open-trace {ms:>7.1} ms  {what}");
    }
}

/// The Viewer's stage drew the picture `id` (`mark`s the first frame of each picture), and the
/// glass pipeline, if one was made since the last look.
pub fn drawn(id: impl std::hash::Hash, what: &str) {
    if !on() {
        return;
    }
    use std::hash::Hasher;
    let mut h = std::hash::DefaultHasher::new();
    id.hash(&mut h);
    let id = h.finish();
    pipeline("in the frame the photo appeared");
    if DRAWN.swap(id, Ordering::Relaxed) != id {
        mark(format_args!("first frame with {what}"));
    }
}

/// Says so (once) if the glass pipeline was made since the last look: `when` is where it was seen.
pub fn pipeline(when: &str) {
    if !on() {
        return;
    }
    let made = lucidra_kit::glass::STATS.pipelines.load(Ordering::Relaxed);
    if PIPELINES.swap(made, Ordering::Relaxed) != made {
        let us = lucidra_kit::glass::STATS
            .pipeline_us
            .load(Ordering::Relaxed);
        match when {
            "idle" => eprintln!(
                "open-trace  glass pipeline made while idle (the warm-up), took {:.1} ms",
                us as f64 / 1e3
            ),
            _ => mark(format_args!(
                "glass pipeline made {when}, took {:.1} ms",
                us as f64 / 1e3
            )),
        }
    }
}

/// A line about the idle warm-up (it has no photo to count from).
pub fn warm(what: &str) {
    if on() {
        eprintln!("open-trace  warm-up: {what}");
    }
}

/// A level was sent to the GPU (counted for the frame lines).
pub fn sent() {
    if on() {
        SENT.fetch_add(1, Ordering::Relaxed);
    }
}

/// A level came back from the GPU.
pub fn back() {
    if on() {
        BACK.fetch_add(1, Ordering::Relaxed);
    }
}

/// One frame of the open grow (AC-OL-7): the gap since the last one, how late the frame message
/// was handled after the screen asked for it (`at` is the redraw's time), and the uploads sent
/// and back since the last line. A stutter shows as a gap of 30 ms or more lined up with uploads.
pub fn frame(at: Instant) {
    if !on() {
        return;
    }
    let now = Instant::now();
    let gap = LAST_FRAME
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace(now)
        .map(|last| now.duration_since(last).as_secs_f64() * 1e3);
    let (sent, back) = (SENT.load(Ordering::Relaxed), BACK.load(Ordering::Relaxed));
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let (ds, db) = (sent - seen.0, back - seen.1);
    *seen = (sent, back);
    mark(format_args!(
        "frame gap {} ms, handled {:.1} ms after its time, uploads sent {ds} back {db}",
        gap.map_or("-".into(), |g| format!("{g:.1}")),
        now.saturating_duration_since(at).as_secs_f64() * 1e3,
    ));
}
