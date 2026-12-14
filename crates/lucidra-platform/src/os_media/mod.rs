// SPDX-License-Identifier: GPL-3.0-or-later
//! OS media keys and now-playing panel integration (`docs/specs/media-keys.md`, AC-MK-1..6).
//!
//! Wraps `souvlaki` (SMTC on Windows, MPNowPlayingInfoCenter on macOS, MPRIS over `zbus` on Linux)
//! on a dedicated worker thread so nothing ever blocks the UI thread. When Linux has no D-Bus
//! session bus (headless / container), registration silently disables itself without errors.

pub mod metadata;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

pub use self::metadata::{Cover, CoverFile, Metadata, POSITION_EVERY, Playback, Push, Throttle};

/// Events arriving from the OS media keys or now-playing panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    /// Seek to an absolute position (seconds).
    SeekTo(f64),
    /// Seek relative to the current position (signed seconds).
    SeekBy(f64),
}

/// Abstract OS media-controls backend (real [`OsMedia`] in the app, recording fake in tests).
pub trait Backend: Send {
    /// Registers the OS session if not already active, and updates metadata / cover / playback.
    fn update(&mut self, meta: Metadata, cover: Option<Cover>, playback: Playback);
    /// Unregisters the OS session and removes any temporary cover file (AC-MK-1, AC-MK-5).
    fn unregister(&mut self);
    /// Whether the backend's worker is still alive (false after a panic or fatal exit so the
    /// controller can drop and restart it on the next sync).
    fn is_alive(&self) -> bool {
        true
    }
}

enum Cmd {
    Update {
        meta: Metadata,
        cover: Option<Cover>,
        playback: Playback,
    },
    Unregister,
    Shutdown,
}

/// Live OS media-controls handle backed by a worker thread running `souvlaki::MediaControls`.
///
/// All `souvlaki` and temp-file calls run on the worker thread; every method here only queues a
/// channel message and returns immediately (AC-MK-3).
pub struct OsMedia {
    tx: mpsc::Sender<Cmd>,
    worker: Option<JoinHandle<()>>,
    alive: Arc<AtomicBool>,
}

impl OsMedia {
    /// Spawns the worker thread. `hwnd` is the Win32 window handle on Windows (`None` elsewhere);
    /// `on_event` is invoked from `souvlaki`'s callback thread whenever an OS media key or panel
    /// control is triggered.
    pub fn start(
        hwnd: Option<isize>,
        on_event: impl Fn(Event) + Send + Sync + 'static,
    ) -> Option<Self> {
        #[cfg(target_os = "windows")]
        if hwnd.is_none() {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        let on_event: Arc<dyn Fn(Event) + Send + Sync> = Arc::new(on_event);
        let alive = Arc::new(AtomicBool::new(true));
        let flag = alive.clone();
        let worker = std::thread::Builder::new()
            .name("lucidra-os-media".into())
            .spawn(move || {
                let _ = catch_unwind(AssertUnwindSafe(|| worker_loop(hwnd, rx, on_event)));
                flag.store(false, Ordering::Release);
            })
            .ok()?;
        Some(Self {
            tx,
            worker: Some(worker),
            alive,
        })
    }

    /// Stops the worker thread and waits for it to unregister cleanly (tests, app exit).
    pub fn shutdown(mut self) {
        let _ = self.tx.send(Cmd::Shutdown);
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}

impl Backend for OsMedia {
    fn update(&mut self, meta: Metadata, cover: Option<Cover>, playback: Playback) {
        let _ = self.tx.send(Cmd::Update {
            meta,
            cover,
            playback,
        });
    }

    fn unregister(&mut self) {
        let _ = self.tx.send(Cmd::Unregister);
    }

    fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }
}

impl Drop for OsMedia {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Shutdown);
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}

/// Probes whether the current environment can register a real `souvlaki::MediaControls` session
/// (used by the real-backend smoke test; on Linux requires a D-Bus session bus).
pub fn probe_registration(hwnd: Option<isize>) -> Result<(), String> {
    let mut controls = make_controls(hwnd)?;
    controls
        .attach(|_| {})
        .map_err(|e| format!("attach failed: {e:?}"))?;
    controls
        .set_metadata(souvlaki::MediaMetadata {
            title: Some("Lucidra Smoke"),
            ..Default::default()
        })
        .map_err(|e| format!("set_metadata failed: {e:?}"))?;
    controls
        .set_playback(souvlaki::MediaPlayback::Playing {
            progress: Some(souvlaki::MediaPosition(Duration::from_secs(1))),
        })
        .map_err(|e| format!("set_playback failed: {e:?}"))?;
    let _ = controls.set_playback(souvlaki::MediaPlayback::Stopped);
    let _ = controls.detach();
    Ok(())
}

fn make_controls(hwnd: Option<isize>) -> Result<souvlaki::MediaControls, String> {
    #[cfg(target_os = "windows")]
    let raw_hwnd = Some(hwnd.ok_or_else(|| "missing HWND".to_string())? as *mut std::ffi::c_void);
    #[cfg(not(target_os = "windows"))]
    let raw_hwnd = {
        let _ = hwnd;
        None
    };
    let config = souvlaki::PlatformConfig {
        dbus_name: "lucidra",
        display_name: "Lucidra",
        hwnd: raw_hwnd,
    };
    catch_unwind(AssertUnwindSafe(|| souvlaki::MediaControls::new(config)))
        .map_err(|_| "souvlaki::MediaControls::new panicked".to_string())?
        .map_err(|e| format!("{e:?}"))
}

fn map_event(ev: souvlaki::MediaControlEvent) -> Option<Event> {
    use souvlaki::{MediaControlEvent as E, SeekDirection};
    match ev {
        E::Play => Some(Event::Play),
        E::Pause => Some(Event::Pause),
        E::Toggle => Some(Event::Toggle),
        E::Next => Some(Event::Next),
        E::Previous => Some(Event::Previous),
        E::Stop => Some(Event::Stop),
        E::SetPosition(pos) => Some(Event::SeekTo(pos.0.as_secs_f64())),
        E::SeekBy(dir, dur) => {
            let secs = dur.as_secs_f64();
            Some(Event::SeekBy(match dir {
                SeekDirection::Forward => secs,
                SeekDirection::Backward => -secs,
            }))
        }
        E::Seek(dir) => Some(Event::SeekBy(match dir {
            SeekDirection::Forward => 5.0,
            SeekDirection::Backward => -5.0,
        })),
        E::OpenUri(_) | E::Raise | E::Quit | _ => None,
    }
}

fn worker_loop(
    hwnd: Option<isize>,
    rx: mpsc::Receiver<Cmd>,
    on_event: std::sync::Arc<dyn Fn(Event) + Send + Sync>,
) {
    let mut controls: Option<souvlaki::MediaControls> = None;
    let mut unavailable = false;
    let mut cover_file = CoverFile::default();

    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Update {
                meta,
                cover,
                playback,
            } => {
                if unavailable {
                    continue;
                }
                if controls.is_none() {
                    match make_controls(hwnd) {
                        Ok(mut c) => {
                            let cb = on_event.clone();
                            if c.attach(move |ev| {
                                if let Some(mapped) = map_event(ev) {
                                    cb(mapped);
                                }
                            })
                            .is_ok()
                            {
                                controls = Some(c);
                            } else {
                                unavailable = true;
                                continue;
                            }
                        }
                        Err(_) => {
                            // Linux without D-Bus session bus, or unsupported headless env:
                            // silently stay off (AC-MK-5).
                            unavailable = true;
                            continue;
                        }
                    }
                }
                if let Some(c) = &mut controls {
                    let cover_url = cover_file.resolve(cover.as_ref());
                    let md = souvlaki::MediaMetadata {
                        title: Some(&meta.title),
                        artist: meta.artist.as_deref(),
                        album: meta.album.as_deref(),
                        duration: meta.duration,
                        cover_url: cover_url.as_deref(),
                    };
                    // If setting metadata with cover art fails (e.g. Windows SMTC rejecting a
                    // cover path), retry without cover_url so title/artist/duration still show.
                    if c.set_metadata(md).is_err() && cover_url.is_some() {
                        let _ = c.set_metadata(souvlaki::MediaMetadata {
                            title: Some(&meta.title),
                            artist: meta.artist.as_deref(),
                            album: meta.album.as_deref(),
                            duration: meta.duration,
                            cover_url: None,
                        });
                    }
                    let pb = match playback {
                        Playback::Playing(pos) => souvlaki::MediaPlayback::Playing {
                            progress: Some(souvlaki::MediaPosition(pos)),
                        },
                        Playback::Paused(pos) => souvlaki::MediaPlayback::Paused {
                            progress: Some(souvlaki::MediaPosition(pos)),
                        },
                        Playback::Stopped => souvlaki::MediaPlayback::Stopped,
                    };
                    let _ = c.set_playback(pb);
                }
            }
            Cmd::Unregister => {
                if let Some(mut c) = controls.take() {
                    let _ = c.set_playback(souvlaki::MediaPlayback::Stopped);
                    let _ = c.detach();
                }
                cover_file.clear();
            }
            Cmd::Shutdown => {
                if let Some(mut c) = controls.take() {
                    let _ = c.set_playback(souvlaki::MediaPlayback::Stopped);
                    let _ = c.detach();
                }
                cover_file.clear();
                break;
            }
        }
    }
}
