// SPDX-License-Identifier: GPL-3.0-or-later
//! OS media keys and now-playing panel integration (`docs/specs/media-keys.md`, AC-MK-1..6).
//!
//! - **Linux:** native event-driven MPRIS 2 over `zbus` (`mpris.rs`, zero polling).
//! - **Windows & macOS:** `souvlaki` (SMTC / MPNowPlayingInfoCenter) on a dedicated worker thread.
//!
//! All OS and temp-file calls run on the worker thread so nothing ever blocks the UI thread.
//! When Linux has no D-Bus session bus (headless / container), registration silently disables
//! itself once without retries until the setting is toggled.

pub mod metadata;
#[doc(hidden)]
#[cfg(target_os = "linux")]
pub mod mpris;

#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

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
    /// Stops the backend and waits up to `deadline` for clean teardown (used at app exit only;
    /// normal `unregister` + drop never blocks the UI thread).
    fn shutdown_bounded(&mut self, _deadline: Duration) {
        self.unregister();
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

/// Live OS media-controls handle backed by a worker thread.
///
/// All OS and temp-file calls run on the worker thread; every method here only queues a channel
/// message and returns immediately (AC-MK-3).
pub struct OsMedia {
    tx: mpsc::Sender<Cmd>,
    worker: Option<JoinHandle<()>>,
    alive: Arc<AtomicBool>,
    done: Arc<(Mutex<bool>, Condvar)>,
}

impl OsMedia {
    /// Spawns the worker thread. `hwnd` is the Win32 window handle on Windows (`None` elsewhere);
    /// `on_event` is invoked whenever an OS media key or panel control is triggered.
    pub fn start(
        hwnd: Option<isize>,
        on_event: impl Fn(Event) + Send + Sync + 'static,
    ) -> Option<Self> {
        #[cfg(target_os = "windows")]
        let _ = hwnd?;
        let (tx, rx) = mpsc::channel();
        let on_event: Arc<dyn Fn(Event) + Send + Sync> = Arc::new(on_event);
        let alive = Arc::new(AtomicBool::new(true));
        let done = Arc::new((Mutex::new(false), Condvar::new()));
        let flag = alive.clone();
        let done_worker = done.clone();
        let worker = std::thread::Builder::new()
            .name("lucidra-os-media".into())
            .spawn(move || {
                #[cfg(any(target_os = "windows", target_os = "macos"))]
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    souvlaki_worker(hwnd, rx, on_event);
                }));
                #[cfg(target_os = "linux")]
                {
                    let _ = hwnd;
                    linux_worker(rx, on_event);
                }
                #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
                {
                    let _ = (hwnd, rx, on_event);
                }
                flag.store(false, Ordering::Release);
                let (lock, cv) = &*done_worker;
                *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
                cv.notify_all();
            })
            .ok()?;
        Some(Self {
            tx,
            worker: Some(worker),
            alive,
            done,
        })
    }

    /// Stops the worker thread and waits up to 2 s for it to unregister cleanly (tests).
    pub fn shutdown(mut self) {
        self.shutdown_bounded(Duration::from_secs(2));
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

    fn shutdown_bounded(&mut self, deadline: Duration) {
        let _ = self.tx.send(Cmd::Shutdown);
        let (lock, cv) = &*self.done;
        let end = Instant::now() + deadline;
        let mut finished = lock.lock().unwrap_or_else(|e| e.into_inner());
        while !*finished {
            let Some(rem) = end.checked_duration_since(Instant::now()) else {
                break;
            };
            let (guard, timeout) = cv
                .wait_timeout(finished, rem)
                .unwrap_or_else(|e| e.into_inner());
            finished = guard;
            if timeout.timed_out() {
                break;
            }
        }
        if *finished && let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}

impl Drop for OsMedia {
    fn drop(&mut self) {
        // Send Shutdown and detach without joining so dropping on the UI thread never blocks
        // (review2_mk_8). App exit calls `shutdown_bounded` explicitly with a short deadline.
        let _ = self.tx.send(Cmd::Shutdown);
    }
}

/// Probes whether the current environment can register a real OS media session, publish metadata
/// and playback, receive a control callback (Linux MPRIS round-trip), and unregister cleanly.
pub fn probe_registration(hwnd: Option<isize>) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let _ = hwnd;
        let (tx, rx) = mpsc::channel();
        let mut session = mpris::Session::connect(Arc::new(move |ev| {
            let _ = tx.send(ev);
        }))?;
        let name = session.bus_name().to_string();
        session.update(
            &Metadata {
                title: "Lucidra Smoke".into(),
                artist: Some("Lucidra".into()),
                album: None,
                duration: Some(Duration::from_secs(60)),
                cover_key: None,
                ..Default::default()
            },
            None,
            Playback::Paused(Duration::from_secs(5)),
        )?;
        // Round-trip over the real D-Bus session bus: call PlayPause and verify the callback fires.
        let client = zbus::blocking::Connection::session()
            .map_err(|e| format!("D-Bus client connect failed: {e}"))?;
        let proxy = zbus::blocking::Proxy::new(
            &client,
            name.as_str(),
            "/org/mpris/MediaPlayer2",
            "org.mpris.MediaPlayer2.Player",
        )
        .map_err(|e| format!("MPRIS proxy failed: {e}"))?;
        proxy
            .call_method("PlayPause", &())
            .map_err(|e| format!("MPRIS PlayPause call failed: {e}"))?;
        let got = rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "MPRIS PlayPause callback did not arrive".to_string())?;
        if got != Event::Toggle {
            return Err(format!("expected Event::Toggle, got {got:?}"));
        }
        drop(session);
        Ok(())
    }
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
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
        #[cfg(target_os = "macos")]
        clear_macos_now_playing();
        Ok(())
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = hwnd;
        Err("unsupported OS".into())
    }
}

#[cfg(target_os = "linux")]
fn linux_worker(rx: mpsc::Receiver<Cmd>, on_event: Arc<dyn Fn(Event) + Send + Sync>) {
    const MAX_RETRIES: u8 = 3;
    let mut session: Option<mpris::Session> = None;
    let mut unavailable = false;
    let mut retries: u8 = 0;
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
                if session.is_none() {
                    match mpris::Session::connect(on_event.clone()) {
                        Ok(s) => session = Some(s),
                        Err(_) => {
                            // No D-Bus session bus: silently stay off without retrying (AC-MK-5).
                            unavailable = true;
                            continue;
                        }
                    }
                }
                if let Some(s) = &mut session {
                    let cover_url = cover_file.resolve(cover.as_ref());
                    match s.update(&meta, cover_url.as_deref(), playback) {
                        Ok(()) => retries = 0,
                        Err(_) => {
                            // Bus dropped or emit failed: drop the dead session and allow a
                            // bounded reconnect on the next sync (never a tight retry loop).
                            session = None;
                            retries = retries.saturating_add(1);
                            if retries >= MAX_RETRIES {
                                unavailable = true;
                            }
                        }
                    }
                }
            }
            Cmd::Unregister => {
                session = None;
                retries = 0;
                cover_file.clear();
            }
            Cmd::Shutdown => {
                drop(session.take());
                cover_file.clear();
                break;
            }
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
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

#[cfg(any(target_os = "windows", target_os = "macos"))]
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

/// Sends metadata (with optional cover URL). When `clear_when_none` is true (Windows SMTC, where
/// `souvlaki` only calls `SetThumbnail` if a URL is given), a missing cover (`None`) is replaced
/// with `blank_url` (a private 1x1 transparent PNG in the `0o700` cover folder) so the previous
/// track's thumbnail does not linger on films or artless songs (review4_mk_3). If sending with a
/// cover returns `Err`, retries with `blank_url`, falling back to `None` only if that also fails.
#[cfg(any(target_os = "windows", target_os = "macos", test))]
fn push_metadata_with_fallback(
    meta: &Metadata,
    cover_url: Option<&str>,
    blank_url: Option<&str>,
    clear_when_none: bool,
    mut send: impl FnMut(&Metadata, Option<&str>) -> Result<(), ()>,
) -> Result<(), ()> {
    let initial = cover_url.or(clear_when_none.then_some(blank_url).flatten());
    if send(meta, initial).is_ok() {
        return Ok(());
    }
    if initial.is_some() {
        if initial != blank_url
            && let Some(blank) = blank_url
            && send(meta, Some(blank)).is_ok()
        {
            return Ok(());
        }
        return send(meta, None);
    }
    Err(())
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn souvlaki_worker(
    hwnd: Option<isize>,
    rx: mpsc::Receiver<Cmd>,
    on_event: Arc<dyn Fn(Event) + Send + Sync>,
) {
    let mut controls: Option<souvlaki::MediaControls> = None;
    let mut cover_file = CoverFile::default();

    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Update {
                meta,
                cover,
                playback,
            } => {
                if controls.is_none() {
                    match make_controls(hwnd) {
                        Ok(mut c) => {
                            let cb = on_event.clone();
                            let ok = match catch_unwind(AssertUnwindSafe(|| {
                                c.attach(move |ev| {
                                    if let Some(mapped) = map_event(ev) {
                                        cb(mapped);
                                    }
                                })
                            })) {
                                Ok(Ok(())) => true,
                                Ok(Err(e)) => {
                                    eprintln!("lucidra: media keys could not attach: {e:?}");
                                    false
                                }
                                Err(_) => {
                                    eprintln!("lucidra: media keys could not attach (panic)");
                                    false
                                }
                            };
                            if ok {
                                controls = Some(c);
                            } else {
                                // Exit worker so `is_alive()` turns false and the controller can
                                // restart once on a subsequent sync (review2_mk_6).
                                cover_file.clear();
                                break;
                            }
                        }
                        Err(why) => {
                            eprintln!("lucidra: media keys unavailable: {why}");
                            cover_file.clear();
                            break;
                        }
                    }
                }
                if let Some(c) = &mut controls {
                    let cover_url = cover_file.resolve(cover.as_ref());
                    let blank_url = metadata::blank_cover_url();
                    let send_res = catch_unwind(AssertUnwindSafe(|| {
                        push_metadata_with_fallback(
                            &meta,
                            cover_url.as_deref(),
                            blank_url.as_deref(),
                            cfg!(target_os = "windows"),
                            |m, url| {
                                let md = souvlaki::MediaMetadata {
                                    title: (!m.title.is_empty()).then_some(m.title.as_str()),
                                    artist: m.artist.as_deref(),
                                    album: m.album.as_deref(),
                                    duration: m.duration,
                                    cover_url: url,
                                };
                                c.set_metadata(md).map_err(|_| ())
                            },
                        )
                    }));
                    if send_res.is_err() {
                        drop(controls.take());
                        cover_file.clear();
                        break;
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
                    if catch_unwind(AssertUnwindSafe(|| c.set_playback(pb))).is_err() {
                        drop(controls.take());
                        cover_file.clear();
                        break;
                    }
                }
            }
            Cmd::Unregister => {
                if let Some(mut c) = controls.take() {
                    let _ = catch_unwind(AssertUnwindSafe(|| {
                        let _ = c.set_playback(souvlaki::MediaPlayback::Stopped);
                        let _ = c.detach();
                    }));
                    #[cfg(target_os = "macos")]
                    clear_macos_now_playing();
                }
                cover_file.clear();
            }
            Cmd::Shutdown => {
                if let Some(mut c) = controls.take() {
                    let _ = catch_unwind(AssertUnwindSafe(|| {
                        let _ = c.set_playback(souvlaki::MediaPlayback::Stopped);
                        let _ = c.detach();
                    }));
                    #[cfg(target_os = "macos")]
                    clear_macos_now_playing();
                }
                cover_file.clear();
                break;
            }
        }
    }
}

/// Clears `MPNowPlayingInfoCenter.defaultCenter.nowPlayingInfo = nil` on macOS so no stale track
/// metadata remains in Control Center after unregistering (`souvlaki::detach` only removes command
/// handlers). Unverified at runtime here (cross-compiled only; verify on macOS).
#[cfg(target_os = "macos")]
fn clear_macos_now_playing() {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(cls) = AnyClass::get(c"MPNowPlayingInfoCenter") {
            // SAFETY: `defaultCenter` returns the singleton `MPNowPlayingInfoCenter` (or nil),
            // and `setNowPlayingInfo:` accepts a nullable `NSDictionary *`.
            unsafe {
                let center: *mut AnyObject = msg_send![cls, defaultCenter];
                if !center.is_null() {
                    let nil: *mut AnyObject = std::ptr::null_mut();
                    let _: () = msg_send![center, setNowPlayingInfo: nil];
                }
            }
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review2_mk_7_and_review3_mk_3_fallback_replaces_failed_cover_with_blank_png_url() {
        let meta = Metadata {
            title: "Glass Harbour".into(),
            artist: Some("A. Composer".into()),
            album: Some("Tides".into()),
            duration: Some(Duration::from_secs(180)),
            cover_key: Some("k1".into()),
            ..Default::default()
        };
        let blank = metadata::blank_cover_url().expect("blank 1x1 PNG URL");
        assert!(blank.starts_with("file://") && blank.ends_with(".png"));
        let path_str = blank.strip_prefix("file://").unwrap();
        let bytes = std::fs::read(path_str).expect("blank PNG file exists");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let bad_url = "file://C:\\bad\\cover.jpg";
        let mut applied_url: Option<String> = Some("file://previous/thumb.jpg".into());
        let res =
            push_metadata_with_fallback(&meta, Some(bad_url), Some(&blank), true, |_m, url| {
                if url == Some(bad_url) {
                    return Err(());
                }
                // Mirrors souvlaki on Windows: SetThumbnail is only called when cover_url is Some.
                if let Some(u) = url {
                    applied_url = Some(u.to_string());
                }
                Ok(())
            });
        assert!(res.is_ok());
        assert_eq!(
            applied_url.as_deref(),
            Some(blank.as_str()),
            "fallback must replace the previous thumbnail with the 1x1 transparent PNG URL"
        );
    }

    #[test]
    fn review4_mk_3_no_cover_sends_blank_png_url_when_clearing_on_windows() {
        let meta = Metadata {
            title: "Film Without Art".into(),
            artist: None,
            album: None,
            duration: Some(Duration::from_secs(600)),
            cover_key: None,
            ..Default::default()
        };
        let blank = metadata::blank_cover_url().expect("blank 1x1 PNG URL");
        let mut applied_url: Option<String> = Some("file://previous/song-cover.jpg".into());
        let res = push_metadata_with_fallback(&meta, None, Some(&blank), true, |_m, url| {
            if let Some(u) = url {
                applied_url = Some(u.to_string());
            }
            Ok(())
        });
        assert!(res.is_ok());
        assert_eq!(
            applied_url.as_deref(),
            Some(blank.as_str()),
            "on Windows, cover_url=None must send the 1x1 transparent PNG URL to clear old art"
        );
    }

    #[test]
    fn review2_mk_8_drop_detaches_without_blocking_and_shutdown_respects_deadline() {
        // Dropping OsMedia detaches without joining on the caller's thread.
        #[cfg(not(target_os = "windows"))]
        {
            let media = OsMedia::start(None, |_| {}).expect("worker starts");
            let t0 = Instant::now();
            drop(media);
            assert!(
                t0.elapsed() < Duration::from_millis(50),
                "Drop must detach immediately without blocking"
            );

            let mut media2 = OsMedia::start(None, |_| {}).expect("worker starts");
            media2.shutdown_bounded(Duration::from_millis(250));
            assert!(!media2.is_alive());
        }
    }
}
