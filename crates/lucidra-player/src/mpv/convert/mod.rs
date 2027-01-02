// SPDX-License-Identifier: GPL-3.0-or-later
//! Saves a part of a film, or all of it, as a new file (docs/specs/cut-convert.md): the same picture in a Matroska
//! file, a smaller MP4, its sound alone, or a GIF. The film is only read.
//!
//! This is the ENGINE: it runs in the process that calls it, so only the helper process ([`child`],
//! `nyra --convert-helper`) and the tests call [`run`]. The app calls [`child::save`], the same contract through that
//! process, so a long conversion neither blocks the app nor takes it down.
pub mod child;
pub mod pieces;
mod probe;

use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::grab::session::{Ev, Session};
use super::{cstring, library, path_c};
use probe::probe;

pub use child::serve;
pub use probe::{About, Sound};

/// No step forward for this long: the film or the disk does not answer any more.
const STALL: Duration = Duration::from_secs(90);
/// How often a wait looks at the cancel flag and the place reached.
const SLICE: f64 = 0.2;
/// A GIF's longest part: past it the file is larger than the film it came from.
pub const GIF_MAX: f64 = 30.0;

/// What comes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The film's own picture and sound, moved and not made again: it starts at the key picture before.
    Same,
    /// H.264 and AAC in an MP4, no larger than this on its shorter side.
    Video {
        side: u32,
    },
    Mp3,
    M4a,
    /// This wide, at this many pictures a second.
    Gif {
        width: u32,
        fps: u32,
    },
    /// H.264 and AAC in pieces for a TV, made while it plays there ([`pieces`]); `out` is the list in their folder.
    Tv {
        rate: pieces::Rate,
    },
}

impl Kind {
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Same => "mkv",
            Kind::Video { .. } => "mp4",
            Kind::Mp3 => "mp3",
            Kind::M4a => "m4a",
            Kind::Gif { .. } => "gif",
            Kind::Tv { .. } => "m3u8",
        }
    }

    pub fn sound_only(self) -> bool {
        matches!(self, Kind::Mp3 | Kind::M4a)
    }
}

/// The subtitles drawn into the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Subs {
    /// The film's own, by mpv's number; or a file beside it.
    pub track: Option<i64>,
    pub file: Option<PathBuf>,
    pub delay: f64,
    pub scale: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub film: PathBuf,
    /// The file to write (it must not be there yet).
    pub out: PathBuf,
    /// The part, in seconds (`None`: from the start, to the end).
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub kind: Kind,
    /// The sound: the film's own track by mpv's number, or a file beside it (neither: no sound).
    pub sound: Option<i64>,
    pub sound_file: Option<PathBuf>,
    /// Against the picture, in seconds.
    pub sound_delay: f64,
    pub subs: Option<Subs>,
    /// Clockwise quarters on top of the film's own flag (not for [`Kind::Same`]).
    pub turns: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    NoLibrary,
    /// The film is gone or can't be read.
    NotAFile,
    /// This libmpv can't make such a file (no encoder for it).
    NoEncoder,
    /// The folder can't be written to, or the disk is full.
    Disk,
    /// Anything else: a broken film, a stopped helper.
    Failed,
    Cancelled,
}

/// The encoder for each of them, the best first, with its options; `{b}` is the bit rate.
const H264: &[(&str, &str)] = &[
    ("libx264", "preset=fast,crf=21"),
    ("h264_videotoolbox", "b={b}"),
    ("h264_mf", "b={b}"),
    ("libopenh264", "b={b}"),
];

/// The same for a TV: fast before small, and never more than a home's wireless network carries.
const TV: &[(&str, &str)] = &[
    (
        "libx264",
        "preset=veryfast,crf=20,profile=high,level=4.1,maxrate=12000000,bufsize=16000000",
    ),
    ("h264_videotoolbox", "b=8000000,realtime=1"),
    ("h264_mf", "b=8000000"),
    ("libopenh264", "b=8000000"),
];
/// The largest picture every TV takes.
const TV_SIDE: u32 = 1080;

/// About how many bits a second a picture of `side` px takes (the estimate shown, and what an encoder that can't
/// aim at a quality is told).
pub fn bit_rate(side: u32) -> f64 {
    // (6 Mbit/s at 1080p, 2.9 at 720p: as the pixels, less than evenly)
    6.0e6 * (f64::from(side) / 1080.0).powf(1.8)
}

/// The sound's bits a second.
pub const SOUND_RATE: f64 = 192_000.0;
pub const M4A_RATE: f64 = 128_000.0;

/// Does `job`, telling `progress` the share done (0 to 1) now and then. Blocking. What is left of a job that failed
/// or was cancelled is removed.
pub fn run(
    job: &Job,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f64),
) -> Result<(), Fail> {
    if library().is_err() {
        return Err(Fail::NoLibrary);
    }
    if !std::fs::metadata(&job.film).is_ok_and(|m| m.is_file() && m.len() > 0) {
        return Err(Fail::NotAFile);
    }
    if matches!(job.kind, Kind::Tv { .. }) {
        return encode(job, cancelled, progress);
    }
    // (made here first: a folder that can't be written to says so, and never over a file that is there)
    if let Err(e) = std::fs::File::create_new(&job.out) {
        log(&format!("{}: {e}", job.out.display()));
        return Err(Fail::Disk);
    }
    let result = match job.kind {
        Kind::Same => copy(job, cancelled, progress),
        _ => encode(job, cancelled, progress),
    }
    .and_then(|()| match cancelled() {
        true => Err(Fail::Cancelled),
        false => whole(job),
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&job.out);
    }
    result
}

fn log(why: &str) {
    eprintln!("nyra: convert: {why}");
}

/// The file made can be opened and is as long as it should be: an encoder that gave up half way is found here.
fn whole(job: &Job) -> Result<(), Fail> {
    let made = probe(&job.out).ok_or_else(|| {
        log("the file made can't be opened");
        disk_full(&job.out)
    })?;
    if matches!(job.kind, Kind::Gif { .. }) {
        return Ok(());
    }
    let Some(film) = probe(&job.film) else {
        return Ok(());
    };
    let want = job.to.unwrap_or(film.length).min(film.length) - job.from.unwrap_or(0.0);
    // (a track may end before the film does; a copy starts earlier and is longer)
    match made.length >= want * 0.9 - 2.0 {
        true => Ok(()),
        false => {
            log(&format!("{} s of {want} s", made.length));
            Err(disk_full(&job.out))
        }
    }
}

/// Why a file came out short: the disk, when it has next to nothing left.
fn disk_full(out: &Path) -> Fail {
    // (a megabyte more tells it on every system without asking each in its own way)
    let test = out.with_extension("nyra-space");
    let full = std::fs::write(&test, vec![1u8; 1 << 20]).is_err();
    let _ = std::fs::remove_file(&test);
    match full {
        true => Fail::Disk,
        false => Fail::Failed,
    }
}

fn track(id: Option<i64>) -> CString {
    id.map_or(c"no".into(), |n| cstring(&n.to_string()))
}

type Options = Vec<(&'static CStr, CString)>;

/// Waits for the film to open (its tracks are known then).
fn opened(s: &Session, cancelled: &dyn Fn() -> bool) -> Result<(), Fail> {
    let end = Instant::now() + STALL;
    while Instant::now() < end {
        if cancelled() {
            return Err(Fail::Cancelled);
        }
        match s.wait(SLICE) {
            Ev::FileLoaded => return Ok(()),
            Ev::EndFile { .. } | Ev::Shutdown => return Err(Fail::Failed),
            _ => {}
        }
    }
    Err(Fail::Failed)
}

/// The same picture and sound in a new file: the film is read into mpv's cache and written out from it, nothing is
/// decoded or made again.
fn copy(
    job: &Job,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f64),
) -> Result<(), Fail> {
    let folder = job.out.parent().unwrap_or(Path::new("."));
    let mut options: Options = vec![
        (c"aid", track(job.sound)),
        (c"sid", track(job.subs.as_ref().and_then(|s| s.track))),
        (c"cache", c"yes".into()),
        // (a 4K film's minutes are gigabytes: they wait on the disk the copy goes to)
        (c"cache-on-disk", c"yes".into()),
        (c"cache-dir", path_c(folder)),
        (c"demuxer-cache-dir", path_c(folder)),
        (c"demuxer-max-bytes", c"1TiB".into()),
        (c"demuxer-max-back-bytes", c"1TiB".into()),
        (c"demuxer-readahead-secs", c"1000000".into()),
        (c"cache-secs", c"1000000".into()),
        (c"hr-seek", c"no".into()),
    ];
    if let Some(from) = job.from {
        options.push((c"start", cstring(&format!("{from:.3}"))));
    }
    let mut s = Session::with(&options).map_err(|_| Fail::NoLibrary)?;
    let result = copy_with(&mut s, job, cancelled, progress);
    s.finish();
    result
}

fn copy_with(
    s: &mut Session,
    job: &Job,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f64),
) -> Result<(), Fail> {
    s.load(&path_c(&job.film));
    opened(s, cancelled)?;
    let length = s.duration().ok_or(Fail::Failed)?;
    let from = job.from.unwrap_or(0.0);
    let to = job.to.unwrap_or(length).min(length);
    // read: until the part's end is in the cache, or the film's
    let mut moved = (Instant::now(), 0.0);
    loop {
        if cancelled() {
            return Err(Fail::Cancelled);
        }
        let _ = s.wait(SLICE);
        let at = s.client().get_double(c"demuxer-cache-time").unwrap_or(0.0);
        progress(0.6 * ((at - from) / (to - from).max(0.1)).clamp(0.0, 1.0));
        let done = s
            .client()
            .get_string(c"demuxer-cache-idle")
            .is_some_and(|v| v.as_bytes() == b"yes");
        if at > to + 1.0 || (done && at > 0.0) {
            break;
        }
        if at > moved.1 {
            moved = (Instant::now(), at);
        }
        if moved.0.elapsed() > STALL {
            return Err(Fail::Failed);
        }
    }
    // written out (up to the film's own end means past it: nothing after it is cut off, and with no end at all
    // mpv would go on waiting for more)
    let first = cstring(&format!("{from:.3}"));
    let last = job.to.filter(|t| *t < length - 0.05);
    let last = cstring(&format!("{:.3}", last.unwrap_or(length + 3600.0)));
    let asked = s.ask(&[c"dump-cache", &first, &last, &path_c(&job.out)]);
    let mut moved = (Instant::now(), 0);
    loop {
        if cancelled() {
            return Err(Fail::Cancelled);
        }
        match s.wait(SLICE) {
            Ev::Reply { id, error } if id == asked => {
                return match error < 0 {
                    true => Err(Fail::Failed),
                    false => Ok(()),
                };
            }
            Ev::Shutdown => return Err(Fail::Failed),
            _ => {}
        }
        let size = std::fs::metadata(&job.out).map_or(0, |m| m.len());
        let all = std::fs::metadata(&job.film).map_or(1, |m| m.len()) as f64;
        let part = all * ((to - from) / length).clamp(0.001, 1.0);
        progress(0.6 + 0.39 * (size as f64 / part).clamp(0.0, 1.0));
        if size > moved.1 {
            moved = (Instant::now(), size);
        }
        if moved.0.elapsed() > STALL {
            return Err(Fail::Failed);
        }
    }
}

/// A new file made from the part, played once through mpv's own encoding mode.
fn encode(
    job: &Job,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f64),
) -> Result<(), Fail> {
    let film = probe(&job.film).ok_or(Fail::Failed)?;
    let options = encode_options(job, &film)?;
    let first = encode_with(job, &options, &film, cancelled, progress);
    // (the filter that turns HDR into the usual colours is not in every FFmpeg: without it the picture is paler,
    // and still there)
    if first == Err(Fail::Failed) && film.hdr && !job.kind.sound_only() {
        log("again without tone mapping");
        let plain = About { hdr: false, ..film };
        let options = encode_options(job, &plain)?;
        return encode_with(job, &options, &plain, cancelled, progress);
    }
    first
}

fn encode_options(job: &Job, film: &About) -> Result<Options, Fail> {
    let mut o: Options = vec![
        (c"o", path_c(&job.out)),
        (c"pause", c"no".into()),
        // (waits for the one film and ends after it: with "no" it could end before the film was handed over)
        (c"idle", c"once".into()),
        (c"keep-open", c"no".into()),
        (c"hr-seek", c"yes".into()),
        (c"vd-lavc-threads", c"0".into()),
        (c"demuxer-max-bytes", c"64MiB".into()),
        (c"aid", track(job.sound)),
        (c"audio-delay", cstring(&format!("{:.3}", job.sound_delay))),
    ];
    if let Some(from) = job.from {
        o.push((c"start", cstring(&format!("{from:.3}"))));
    }
    if let Some(to) = job.to {
        o.push((c"end", cstring(&format!("{to:.3}"))));
    }
    if matches!(job.kind, Kind::Gif { .. }) {
        o.push((c"aid", c"no".into()));
    }
    let sound = |o: &mut Options, codec: &CStr, rate: f64| {
        o.push((c"oac", codec.into()));
        o.push((c"oacopts", cstring(&format!("b={rate:.0}"))));
        // (two channels: what phones and TVs all play)
        o.push((c"audio-channels", c"stereo".into()));
    };
    match job.kind {
        Kind::Same => return Err(Fail::Failed),
        Kind::Mp3 => {
            need(film, "libmp3lame")?;
            o.push((c"vid", c"no".into()));
            o.push((c"of", c"mp3".into()));
            sound(&mut o, c"libmp3lame", SOUND_RATE);
        }
        Kind::M4a => {
            need(film, "aac")?;
            o.push((c"vid", c"no".into()));
            o.push((c"of", c"ipod".into()));
            sound(&mut o, c"aac", M4A_RATE);
        }
        Kind::Video { side } => {
            let (codec, opts) = H264
                .iter()
                .find(|(name, _)| film.encodes(name))
                .ok_or(Fail::NoEncoder)?;
            need(film, "aac")?;
            o.push((c"of", c"mp4".into()));
            // (its index first: it plays while it is still being copied)
            o.push((c"ofopts", c"movflags=+faststart".into()));
            o.push((c"ovc", cstring(codec)));
            let rate = format!("{:.0}", bit_rate(side.min(film.side())));
            o.push((c"ovcopts", cstring(&opts.replace("{b}", &rate))));
            o.push((c"vf", cstring(&picture(job, film))));
            sound(&mut o, c"aac", SOUND_RATE);
        }
        Kind::Tv { rate } => {
            let (codec, opts) = TV
                .iter()
                .find(|(name, _)| film.encodes(name))
                .ok_or(Fail::NoEncoder)?;
            need(film, "aac")?;
            o.push((c"of", c"hls".into()));
            // (cut at every key picture: the pieces are as long as the app says they are)
            let piece = rate.piece() - 0.5;
            o.push((
                c"ofopts",
                cstring(&format!(
                    "hls_time={piece:.3},hls_list_size=0,hls_flags=temp_file"
                )),
            ));
            o.push((c"ovc", cstring(codec)));
            let g = rate.frames();
            o.push((
                c"ovcopts",
                cstring(&format!("{opts},g={g},keyint_min={g},sc_threshold=0")),
            ));
            o.push((c"vf", cstring(&picture(job, film))));
            sound(&mut o, c"aac", SOUND_RATE);
        }
        Kind::Gif { .. } => {
            need(film, "gif")?;
            o.push((c"of", c"gif".into()));
            o.push((c"ovc", c"gif".into()));
            o.push((c"vf", cstring(&picture(job, film))));
        }
    }
    if let (Some(subs), false) = (&job.subs, job.kind.sound_only()) {
        o.push((c"sid", track(subs.track)));
        o.push((c"sub-delay", cstring(&format!("{:.3}", subs.delay))));
        o.push((c"sub-scale", cstring(&format!("{:.3}", subs.scale))));
    }
    if !job.turns.is_multiple_of(4) {
        let by = u32::from(job.turns % 4) * 90;
        o.push((c"video-rotate", cstring(&by.to_string())));
    }
    Ok(o)
}

fn need(film: &About, encoder: &str) -> Result<(), Fail> {
    match film.encodes(encoder) {
        true => Ok(()),
        false => {
            log(&format!("this libmpv has no {encoder}"));
            Err(Fail::NoEncoder)
        }
    }
}

/// The filters between the film's picture and the encoder.
fn picture(job: &Job, film: &About) -> String {
    let mut steps = Vec::new();
    if job.subs.is_some() {
        steps.push("sub".to_owned());
    }
    let mut graph = Vec::new();
    if film.hdr {
        graph.push(
            "zscale=t=linear:npl=203,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,\
             zscale=t=bt709:m=bt709:r=tv"
                .to_owned(),
        );
    }
    // (pixels that are not square are made so: a GIF and some players know no others)
    match job.kind {
        Kind::Gif { width, fps } => graph.push(format!(
            "fps={fps},scale=w='trunc(min({width}\\,iw*sar)/2)*2':h=-2:flags=lanczos,setsar=1,split[a][b];\
             [a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle"
        )),
        Kind::Video { side } => {
            let by = format!("min(1\\,{side}/min(iw*sar\\,ih))");
            graph.push(format!(
                "scale=w='trunc(iw*sar*{by}/2)*2':h='trunc(ih*{by}/2)*2',setsar=1,format=yuv420p"
            ));
        }
        // (inside 1920 x 1080 whichever way it stands: that is the TV's picture)
        Kind::Tv { rate } => {
            let by = format!(
                "min(1\\,min({}/(iw*sar)\\,{TV_SIDE}/ih))",
                TV_SIDE * 16 / 9
            );
            graph.push(format!(
                "fps={}/{},scale=w='trunc(iw*sar*{by}/2)*2':h='trunc(ih*{by}/2)*2',setsar=1,\
                 format=yuv420p",
                rate.n, rate.d
            ));
        }
        _ => {}
    }
    steps.push(format!("lavfi=[{}]", graph.join(",")));
    steps.join(",")
}

fn encode_with(
    job: &Job,
    options: &Options,
    film: &About,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f64),
) -> Result<(), Fail> {
    // (files beside the film are added once it is open, so it opens paused)
    let beside = [
        job.sound_file.as_deref().map(|f| (c"audio-add", f)),
        (job.subs.as_ref())
            .filter(|_| !job.kind.sound_only())
            .and_then(|s| s.file.as_deref())
            .map(|f| (c"sub-add", f)),
    ];
    let waits = beside.iter().any(Option::is_some);
    let mut options = options.clone();
    if waits {
        options.push((c"pause", c"yes".into()));
    }
    let mut s = Session::with(&options).map_err(|_| Fail::NoEncoder)?;
    s.load(&path_c(&job.film));
    let result = (|| {
        opened(&s, cancelled)?;
        for (command, file) in beside.into_iter().flatten() {
            let asked = s.ask(&[command, &path_c(file), c"select"]);
            replied(&s, asked, cancelled)?;
        }
        if waits {
            s.client().set_flag(c"pause", false);
        }
        let from = job.from.unwrap_or(0.0);
        let to = job.to.unwrap_or(film.length).min(film.length);
        let mut moved = (Instant::now(), 0.0);
        let mut ahead = matches!(job.kind, Kind::Tv { .. }).then(pieces::Ahead::default);
        loop {
            if cancelled() {
                return Err(Fail::Cancelled);
            }
            if let (Some(ahead), Some(folder)) = (&mut ahead, job.out.parent()) {
                if let Some(wait) = ahead.change(folder) {
                    s.client().set_flag(c"pause", wait);
                }
                if ahead.waits() {
                    moved.0 = Instant::now();
                }
            }
            match s.wait(SLICE) {
                Ev::EndFile { error: true } => return Err(Fail::Failed),
                Ev::EndFile { error: false } | Ev::Shutdown => return Ok(()),
                _ => {}
            }
            let at = s.client().get_double(c"time-pos").unwrap_or(0.0);
            progress(0.99 * ((at - from) / (to - from).max(0.1)).clamp(0.0, 1.0));
            if at > moved.1 {
                moved = (Instant::now(), at);
            }
            if moved.0.elapsed() > STALL {
                return Err(Fail::Failed);
            }
        }
    })();
    // (the file's end is written now)
    s.finish();
    result
}

fn replied(s: &Session, asked: u64, cancelled: &dyn Fn() -> bool) -> Result<(), Fail> {
    let end = Instant::now() + STALL;
    while Instant::now() < end && !cancelled() {
        match s.wait(SLICE) {
            Ev::Reply { id, error } if id == asked => {
                return match error < 0 {
                    true => Err(Fail::Failed),
                    false => Ok(()),
                };
            }
            Ev::EndFile { .. } | Ev::Shutdown => return Err(Fail::Failed),
            _ => {}
        }
    }
    match cancelled() {
        true => Err(Fail::Cancelled),
        false => Err(Fail::Failed),
    }
}
