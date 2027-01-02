// SPDX-License-Identifier: GPL-3.0-or-later
//! Conversions in a helper process of their own (`nyra --convert-helper`), as the frame grabs are (ADR 0018): the
//! film keeps playing, a crash in an encoder costs the job and nothing else, and a cancel always works.
//!
//! [`save`] is the app's side and [`serve`] the child's. One job at a time. A request is `[id u64][0][job]`, the
//! share done comes back as part frames (one f64 each), then `[id][STATUS_OK][result u8]`. A film made for a TV
//! ([`make`]) has a helper of its own, so a copy being saved goes on beside it; [`look`] (`[id][1][path]`) asks that
//! one what a film is made of.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use lucidra_core::helper::client::{Failure, Hub, Request, Spec};
use lucidra_core::helper::guard::random_u64;
use lucidra_core::helper::server as shared;
use lucidra_core::helper::wire::{self, Decoder, Encoder, STATUS_OK, part_frame, write_frame};

use super::pieces::Rate;
use super::{About, Fail, Job, Kind, Sound, Subs, probe, run};

/// Bumped whenever the frames change.
const PROTOCOL: u32 = 2;
/// A 4K film made smaller keeps dozens of large pictures in memory.
const MEM_LIMIT: u64 = 16 << 30;
const IDLE_EXIT: Duration = Duration::from_secs(5);
const MAX_FRAME: usize = 1 << 17;
/// No job runs longer: a day (a job that stands still ends much earlier, by `super::STALL`).
const LONGEST: Duration = Duration::from_secs(24 * 3600);

static HUB: Hub = Hub::new();
/// The one for a TV.
static TV: Hub = Hub::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static EXEC: Mutex<Option<(PathBuf, Vec<String>)>> = Mutex::new(None);
/// The unfinished file of the running job: removed when the app closes under it.
static PART: Mutex<Option<PathBuf>> = Mutex::new(None);

static SPEC: Spec = Spec {
    name: "convert",
    command,
    env: || {
        crate::mpv::grab::child::ENV
            .iter()
            .filter_map(|n| Some((OsString::from(n), std::env::var_os(n)?)))
            .collect()
    },
    hello,
    mem_limit: || MEM_LIMIT,
    idle_exit: || IDLE_EXIT,
    max_frame: MAX_FRAME,
    prepare: || {},
};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn command() -> std::io::Result<(PathBuf, Vec<String>)> {
    if let Some(spec) = lock(&EXEC).as_ref() {
        return Ok(spec.clone());
    }
    Ok((std::env::current_exe()?, vec!["--convert-helper".into()]))
}

/// Starts the helper from `exe args` from now on (the tests).
pub fn set_executable(exe: PathBuf, args: Vec<String>) {
    *lock(&EXEC) = Some((exe, args));
}

/// Stops the running job, and removes what it had written (the app at exit).
pub fn shutdown() {
    HUB.stop();
    TV.stop();
    if let Some(part) = lock(&PART).take() {
        let _ = std::fs::remove_file(part);
    }
}

/// Does `job` in the helper and gives the file made: `name` with the kind's ending in `folder` (made when missing),
/// numbered when that is taken; `job.out` is not looked at. Blocking: a job's thread only.
pub fn save(
    mut job: Job,
    folder: &Path,
    name: &str,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f64),
) -> Result<PathBuf, Fail> {
    std::fs::create_dir_all(folder).map_err(|_| Fail::Disk)?;
    let end = job.kind.extension();
    // (a name of its own until it is whole: half a film never looks like one)
    job.out = folder.join(format!(".nyra-{:016x}.{end}", random_u64()));
    *lock(&PART) = Some(job.out.clone());
    let made = ask(&HUB, &job, cancelled, progress).and_then(|()| {
        let place = free(folder, name, end).ok_or(Fail::Disk)?;
        std::fs::rename(&job.out, &place).map_err(|_| Fail::Disk)?;
        Ok(place)
    });
    if made.is_err() {
        // (a helper that died could not tidy up itself)
        let _ = std::fs::remove_file(&job.out);
    }
    lock(&PART).take();
    made
}

fn free(folder: &Path, name: &str, end: &str) -> Option<PathBuf> {
    (1..1000)
        .map(|n| match n {
            1 => folder.join(format!("{name}.{end}")),
            n => folder.join(format!("{name} ({n}).{end}")),
        })
        .find(|p| !p.exists())
}

/// Makes a film for a TV in the folder of `job.out`, which must be there; the caller removes it. Blocking until the
/// film's end, or `cancelled`.
pub fn make(job: &Job, cancelled: &dyn Fn() -> bool) -> Result<(), Fail> {
    ask(&TV, job, cancelled, &mut |_| {})
}

/// What `film` is made of; `None` when it does not play. Blocking.
pub fn look(film: &Path, cancelled: &dyn Fn() -> bool) -> Option<About> {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let mut e = Encoder::new();
    e.u64(id);
    e.u8(1);
    e.path(film);
    let req = Request {
        id,
        priority: 0,
        payload: &e.buf,
        timeout: Duration::from_secs(60),
        cancelled,
        retire: None,
    };
    let frame = TV.call(&SPEC, &req, None).ok()?;
    seen(id, &frame)
}

fn ask(
    hub: &Hub,
    job: &Job,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f64),
) -> Result<(), Fail> {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let payload = request(id, job);
    let req = Request {
        id,
        priority: 0,
        payload: &payload,
        timeout: LONGEST,
        cancelled,
        retire: None,
    };
    let mut part = |bytes: &[u8]| {
        if let Ok(b) = <[u8; 8]>::try_from(bytes) {
            progress(f64::from_le_bytes(b).clamp(0.0, 1.0));
        }
        true
    };
    match hub.call(&SPEC, &req, Some(&mut part)) {
        Ok(frame) => outcome(id, &frame).unwrap_or(Err(Fail::Failed)),
        Err(Failure::Cancelled | Failure::Stopped) => Err(Fail::Cancelled),
        Err(Failure::Timeout | Failure::Dead | Failure::Unavailable(_)) => Err(Fail::Failed),
    }
}

/// Runs the convert helper loop on stdin/stdout until stdin closes. Never returns.
pub fn serve() -> ! {
    // before any thread: as the grab helper does
    crate::mpv::use_c_numeric_locale();
    crate::limit_heap_arenas();
    step_back();
    let spec = shared::Spec {
        hello,
        mem_limit: || MEM_LIMIT,
        idle_exit: || IDLE_EXIT,
        max_frame: MAX_FRAME,
        self_deadline_ms: LONGEST.as_millis() as u64,
        on_exit: || {},
    };
    shared::serve(&spec, |buf, w| {
        if let Some((id, film)) = parse_look(buf) {
            return told(id, probe(&film));
        }
        let Some((id, job)) = parse(buf) else {
            return reply(0, Err(Fail::Failed));
        };
        let mut told = -1.0;
        let result = run(&job, &|| shared::cancelled(id), &mut |share| {
            // (half a percent is all the chip can show)
            if share - told >= 0.005 {
                told = share;
                let _ = write_frame(w, &part_frame(id, &share.to_le_bytes()));
            }
        });
        reply(id, result)
    })
}

/// The film on screen and the rest of the computer go first.
fn step_back() {
    #[cfg(unix)]
    // SAFETY: changes only this process's own scheduling.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
    #[cfg(windows)]
    // SAFETY: a pseudo handle to this process, which needs no closing.
    unsafe {
        use windows::Win32::System::Threading::{
            BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, SetPriorityClass,
        };
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
}

fn hello() -> Vec<u8> {
    wire::hello_frame(
        PROTOCOL,
        env!("CARGO_PKG_VERSION"),
        lucidra_build_id::BUILD_ID,
    )
}

/// An optional value as a list of none or one.
fn maybe<T>(enc: &mut Encoder, value: Option<T>, put: impl FnOnce(&mut Encoder, T)) {
    enc.u8(value.is_some().into());
    if let Some(v) = value {
        put(enc, v);
    }
}

fn there<T>(dec: &mut Decoder, get: impl FnOnce(&mut Decoder) -> Option<T>) -> Option<Option<T>> {
    match dec.u8()? {
        0 => Some(None),
        1 => get(dec).map(Some),
        _ => None,
    }
}

fn request(id: u64, job: &Job) -> Vec<u8> {
    let mut e = Encoder::new();
    e.u64(id);
    e.u8(0);
    e.path(&job.film);
    e.path(&job.out);
    e.opt_f64(job.from);
    e.opt_f64(job.to);
    let (kind, a, b) = match job.kind {
        Kind::Same => (0, 0, 0),
        Kind::Video { side } => (1, side, 0),
        Kind::Mp3 => (2, 0, 0),
        Kind::M4a => (3, 0, 0),
        Kind::Gif { width, fps } => (4, width, fps),
        Kind::Tv { rate } => (5, rate.n, rate.d),
    };
    e.u8(kind);
    e.u32(a);
    e.u32(b);
    maybe(&mut e, job.sound, |e, n| e.u64(n as u64));
    maybe(&mut e, job.sound_file.as_deref(), Encoder::path);
    e.f64(job.sound_delay);
    maybe(&mut e, job.subs.as_ref(), |e, s| {
        maybe(e, s.track, |e, n| e.u64(n as u64));
        maybe(e, s.file.as_deref(), Encoder::path);
        e.f64(s.delay);
        e.f64(s.scale);
    });
    e.u8(job.turns);
    e.buf
}

/// `None` for anything that is not a well-formed job.
fn parse(buf: &[u8]) -> Option<(u64, Job)> {
    let d = &mut Decoder::new(buf);
    let time = |t: Option<f64>| t.is_none_or(|t| t.is_finite() && t >= 0.0);
    let id = d.u64()?;
    (d.u8()? == 0).then_some(())?;
    let film = d.path()?;
    let out = d.path()?;
    let from = d.opt_f64()?;
    let to = d.opt_f64()?;
    let (kind, a, b) = (d.u8()?, d.u32()?, d.u32()?);
    let kind = match kind {
        0 => Kind::Same,
        1 if (16..=8192).contains(&a) => Kind::Video { side: a },
        2 => Kind::Mp3,
        3 => Kind::M4a,
        4 if (16..=4096).contains(&a) && (1..=60).contains(&b) => Kind::Gif { width: a, fps: b },
        5 if b > 0 && (1.0..=60.0).contains(&(f64::from(a) / f64::from(b))) => Kind::Tv {
            rate: Rate { n: a, d: b },
        },
        _ => return None,
    };
    let job = Job {
        film,
        out,
        from,
        to,
        kind,
        sound: there(d, |d| d.u64().map(|n| n as i64))?,
        sound_file: there(d, |d| d.path())?,
        sound_delay: d.f64().filter(|v| v.is_finite())?,
        subs: there(d, |d| {
            Some(Subs {
                track: there(d, |d| d.u64().map(|n| n as i64))?,
                file: there(d, |d| d.path())?,
                delay: d.f64().filter(|v| v.is_finite())?,
                scale: d.f64().filter(|v| v.is_finite())?,
            })
        })?,
        turns: d.u8()?,
    };
    let order = from.zip(to).is_none_or(|(a, b)| a < b);
    (time(from) && time(to) && order).then_some((id, job))
}

fn parse_look(buf: &[u8]) -> Option<(u64, PathBuf)> {
    let d = &mut Decoder::new(buf);
    let id = d.u64()?;
    (d.u8()? == 1).then_some(())?;
    Some((id, d.path()?))
}

fn told(id: u64, about: Option<About>) -> Vec<u8> {
    let mut e = Encoder::new();
    e.u64(id);
    e.u8(STATUS_OK);
    maybe(&mut e, about, |e, a| {
        e.f64(a.length);
        e.u64(a.width as u64);
        e.u64(a.height as u64);
        e.f64(a.fps);
        for flag in [a.hdr, a.turned, a.stretched] {
            e.u8(flag.into());
        }
        for text in [&a.container, &a.codec, &a.pixels] {
            e.opt_str(Some(text));
        }
        e.u32(a.sounds.len() as u32);
        for s in &a.sounds {
            e.u64(s.id as u64);
            e.opt_str(Some(&s.codec));
            e.u8(s.first.into());
        }
    });
    e.buf
}

fn seen(id: u64, frame: &[u8]) -> Option<About> {
    let d = &mut Decoder::new(frame);
    (d.u64()? == id && d.u8()? == STATUS_OK).then_some(())?;
    there(d, |d| {
        let (length, width, height, fps) = (d.f64()?, d.u64()? as i64, d.u64()? as i64, d.f64()?);
        let (hdr, turned, stretched) = (d.u8()? == 1, d.u8()? == 1, d.u8()? == 1);
        let text = |d: &mut Decoder| d.opt_str()?;
        Some(About {
            length,
            width,
            height,
            hdr,
            encoders: String::new(),
            container: text(d)?,
            codec: text(d)?,
            pixels: text(d)?,
            fps,
            turned,
            stretched,
            sounds: (0..d.u32()?.min(256))
                .map(|_| {
                    Some(Sound {
                        id: d.u64()? as i64,
                        codec: text(d)?,
                        first: d.u8()? == 1,
                    })
                })
                .collect::<Option<_>>()?,
        })
    })?
}

fn reply(id: u64, result: Result<(), Fail>) -> Vec<u8> {
    let mut e = Encoder::new();
    e.u64(id);
    e.u8(STATUS_OK);
    e.u8(match result {
        Ok(()) => 0,
        Err(Fail::NoLibrary) => 1,
        Err(Fail::NotAFile) => 2,
        Err(Fail::NoEncoder) => 3,
        Err(Fail::Disk) => 4,
        Err(Fail::Failed) => 5,
        Err(Fail::Cancelled) => 6,
    });
    e.buf
}

fn outcome(id: u64, frame: &[u8]) -> Option<Result<(), Fail>> {
    let mut d = Decoder::new(frame);
    (d.u64()? == id && d.u8()? == STATUS_OK).then_some(())?;
    Some(match d.u8()? {
        0 => Ok(()),
        1 => Err(Fail::NoLibrary),
        2 => Err(Fail::NotAFile),
        3 => Err(Fail::NoEncoder),
        4 => Err(Fail::Disk),
        5 => Err(Fail::Failed),
        6 => Err(Fail::Cancelled),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(kind: Kind) -> Job {
        Job {
            film: "/films/a b.mkv".into(),
            out: "/out/x.mp4".into(),
            from: Some(1.5),
            to: Some(9.0),
            kind,
            sound: Some(2),
            sound_file: None,
            sound_delay: -0.25,
            subs: Some(Subs {
                track: None,
                file: Some("/films/a.srt".into()),
                delay: 0.5,
                scale: 1.2,
            }),
            turns: 3,
        }
    }

    /// AC-CV-9: a job crosses to the helper whole, and nothing that is not one is taken.
    #[test]
    fn ac_cv_9_a_job_crosses_whole() {
        for kind in [
            Kind::Same,
            Kind::Video { side: 1080 },
            Kind::Mp3,
            Kind::M4a,
            Kind::Gif {
                width: 480,
                fps: 12,
            },
            Kind::Tv {
                rate: Rate { n: 24000, d: 1001 },
            },
        ] {
            let sent = request(7, &job(kind));
            assert_eq!(parse(&sent), Some((7, job(kind))));
            for cut in 0..sent.len() {
                assert_eq!(parse(&sent[..cut]), None, "{cut}");
            }
        }
        let back = Job {
            from: Some(9.0),
            to: Some(1.0),
            ..job(Kind::Mp3)
        };
        assert_eq!(parse(&request(1, &back)), None, "ends before it starts");
        let nan = Job {
            from: Some(f64::NAN),
            ..job(Kind::Mp3)
        };
        assert_eq!(parse(&request(1, &nan)), None);
        for r in [
            Ok(()),
            Err(Fail::Disk),
            Err(Fail::NoEncoder),
            Err(Fail::Cancelled),
        ] {
            assert_eq!(outcome(3, &reply(3, r)), Some(r));
        }
        assert_eq!(outcome(4, &reply(3, Ok(()))), None);
    }

    #[test]
    fn ac_cast_5_what_a_film_is_made_of_crosses_whole() {
        let about = About {
            length: 61.5,
            width: 1920,
            height: 1080,
            hdr: false,
            encoders: String::new(),
            container: "matroska,webm".into(),
            codec: "h264".into(),
            pixels: "yuv420p".into(),
            fps: 23.976,
            turned: true,
            stretched: false,
            sounds: vec![Sound {
                id: 2,
                codec: "aac".into(),
                first: true,
            }],
        };
        let frame = told(9, Some(about.clone()));
        assert_eq!(seen(9, &frame), Some(about));
        assert_eq!(seen(8, &frame), None);
        assert_eq!(seen(9, &told(9, None)), None);
        for cut in 0..frame.len() {
            assert_eq!(seen(9, &frame[..cut]), None, "{cut}");
        }
        assert_eq!(parse(&frame), None);
    }
}
