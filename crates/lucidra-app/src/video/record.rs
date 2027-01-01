// SPDX-License-Identifier: GPL-3.0-or-later
//! Recording a live link (docs/specs/record-live.md): what comes in goes into a file as it is, from the picture on
//! screen until the user stops it, the link ends or the Player closes. Nothing is ever asked: what came is kept.

use super::*;
use lucidra_core::tube;
use lucidra_media::image::thumb;

/// The recording's small picture: this far in (s), past a first picture that is often black.
const PICTURE_AT: f64 = 1.0;

/// What the record button, its key and its jobs send.
#[derive(Debug, Clone)]
pub enum Rec {
    /// The button, Ctrl+R: start, or stop.
    Toggle,
    /// Where the link's recording goes (`None`: no folder to write to).
    At(PathBuf, Option<PathBuf>),
    /// How much is in the file now.
    Weigh(PathBuf, u64),
    /// It is over, and there is something in its file, or not.
    Kept(Kept),
}

/// A recording that ended.
#[derive(Debug, Clone)]
pub struct Kept {
    path: PathBuf,
    /// How long it is (s); `cut`: nobody stopped it.
    secs: u32,
    cut: bool,
    empty: bool,
    picture: Option<Handle>,
}

/// The recording under way.
#[derive(Debug, Clone)]
pub struct Taping {
    pub path: PathBuf,
    /// Where in the link it began (s).
    from: f64,
    pub bytes: u64,
    /// The user ended it: its last part is being written.
    asked: bool,
}

/// What the Player knows of recording the film it shows.
#[derive(Debug, Default)]
pub struct Recorder {
    /// The film is a live link: it has no end yet.
    pub live: bool,
    /// A place for the file is looked for.
    starting: bool,
    now: Option<Taping>,
}

impl Recorder {
    /// The recording under way, unless the user just ended it.
    pub fn now(&self) -> Option<&Taping> {
        self.now.as_ref().filter(|t| !t.asked)
    }
}

impl Video {
    /// It is live, and Nyra may keep it (never a page's video).
    pub fn recordable(&self) -> bool {
        let page = |p: &PathBuf| tube::of(p).is_some();
        self.rec.live && self.playable() && !self.ended && !self.path.as_ref().is_none_or(page)
    }

    /// How long the recording is so far (s): all that came since it began, shown already or not.
    pub fn recorded_secs(&self) -> f64 {
        let from = self.rec.now.as_ref().map_or(0.0, |t| t.from);
        (self.duration.unwrap_or(from) - from).max(0.0)
    }

    pub(super) fn record(&mut self, msg: Rec, fx: &mut Effects, settings: &Settings) -> Task<Msg> {
        match msg {
            Rec::Toggle => {
                self.menu = None;
                if let (Some(t), Some(e)) = (&mut self.rec.now, &self.engine) {
                    t.asked = true;
                    e.record_stop();
                    return Task::none();
                }
                let Some(link) = self.path.clone().filter(|_| self.recordable()) else {
                    return Task::none();
                };
                if std::mem::replace(&mut self.rec.starting, true) {
                    return Task::none();
                }
                let (folder, ending) = self.record_place(settings);
                let name = tune::file_name(&self.title());
                return Task::perform(
                    crate::jobs::blocking("lucidra-video-job", move || {
                        free(&folder?, &name, ending)
                    }),
                    move |to| Msg::Rec(Rec::At(link.clone(), to.flatten())),
                );
            }
            Rec::At(link, to) => {
                // (another film meanwhile: that one was not asked for)
                if self.path.as_ref() != Some(&link) {
                    return Task::none();
                }
                self.rec.starting = false;
                let Some(to) = to else {
                    self.not_recorded(fx);
                    return Task::none();
                };
                if let Some(e) = self.engine.as_ref().filter(|_| self.recordable()) {
                    e.record(&to);
                    self.rec.now = Some(Taping {
                        path: to,
                        from: self.position_now(),
                        bytes: 0,
                        asked: false,
                    });
                }
            }
            Rec::Weigh(path, bytes) => {
                if let Some(t) = self.rec.now.as_mut().filter(|t| t.path == path) {
                    t.bytes = bytes;
                }
            }
            Rec::Kept(kept) if kept.empty => self.not_recorded(fx),
            Rec::Kept(kept) => {
                let wrote = tune::Wrote::Recording {
                    secs: kept.secs,
                    cut: kept.cut,
                };
                if !self.covers() {
                    fx.wrote = Some(Ok((wrote, kept.path)));
                    return Task::none();
                }
                self.marks.note = None;
                self.saved = Some(Saved::new(wrote, kept.path, kept.picture));
            }
        }
        Task::none()
    }

    fn not_recorded(&mut self, fx: &mut Effects) {
        let words = crate::i18n::s().rl_failed;
        match self.covers() {
            true => self.say(words.to_string()),
            false => fx.wrote = Some(Err(words)),
        }
    }

    /// The folder and the ending: a film beside the clips; a radio's sound in Music › Nyra, as the file it came as
    /// when that is an MP3.
    fn record_place(&self, settings: &Settings) -> (Option<PathBuf>, &'static str) {
        if self.tracks_of(TrackKind::Video).next().is_some() {
            return (cut::folder(settings), "mkv");
        }
        let mut sound = self.tracks_of(TrackKind::Audio);
        let mp3 = sound.any(|t| t.selected && t.codec.as_deref() == Some("mp3"));
        let folder = lucidra_core::paths::music_dir().map(|d| d.join("Nyra"));
        (folder, if mp3 { "mp3" } else { "mka" })
    }

    /// More of the link came (about once a second): how big the file is by now.
    pub(super) fn weigh(&self) -> Task<Msg> {
        let Some(t) = self.rec.now() else {
            return Task::none();
        };
        let path = t.path.clone();
        Task::perform(
            crate::jobs::blocking("lucidra-video-job", move || {
                let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
                (path, bytes)
            }),
            |r| match r {
                Some((path, bytes)) => Msg::Rec(Rec::Weigh(path, bytes)),
                None => Msg::Rec(Rec::Weigh(PathBuf::new(), 0)),
            },
        )
    }

    /// The link ended or broke: the file gets its last part now, whatever mpv still has to show.
    pub(super) fn record_ends(&self) {
        if let (Some(_), Some(e)) = (&self.rec.now, &self.engine) {
            e.record_stop();
        }
    }

    /// The engine closed the file. What is in it counts, not how it ended.
    pub(super) fn recorded(&mut self, _: Result<(), String>) -> Task<Msg> {
        let secs = self.recorded_secs().round() as u32;
        // (one of an earlier film was told of when that film was left)
        let Some(t) = self.rec.now.take() else {
            return Task::none();
        };
        let films = self.tracks_of(TrackKind::Video).next().is_some();
        let source = self.seek.source;
        let cut = !t.asked;
        Task::perform(
            crate::jobs::blocking("lucidra-video-job", move || {
                let empty = std::fs::metadata(&t.path).map_or(0, |m| m.len()) == 0;
                let picture = (films && !empty).then(|| small(&t.path, source)).flatten();
                Kept {
                    path: t.path,
                    secs,
                    cut,
                    empty,
                    picture,
                }
            }),
            |kept| match kept {
                Some(kept) => Msg::Rec(Rec::Kept(kept)),
                None => Msg::CloseMenu,
            },
        )
    }

    /// The film is left while it is recorded: the engine closes the file by itself; this is what to say of it.
    pub(super) fn record_left(&mut self) -> Option<(tune::Wrote, PathBuf)> {
        let secs = self.recorded_secs().round() as u32;
        let t = self.rec.now.take()?;
        let wrote = tune::Wrote::Recording { secs, cut: false };
        Some((wrote, t.path))
    }

    /// Goldens: a live link, and a recording of it since `from` with this much in it.
    #[doc(hidden)]
    pub fn test_live(&mut self, since: Option<(f64, u64)>) {
        self.rec.live = true;
        self.rec.now = since.map(|(from, bytes)| Taping {
            path: "/home/me/Videos/Nyra/Coast camera.mkv".into(),
            from,
            bytes,
            asked: false,
        });
    }

    /// Goldens: a recording was saved just now, `cut` by its link.
    #[doc(hidden)]
    pub fn test_recorded(&mut self, secs: u32, cut: bool, picture: Handle) {
        let wrote = tune::Wrote::Recording { secs, cut };
        let path = "/home/me/Videos/Nyra/Coast camera.mkv".into();
        self.saved = Some(Saved::new(wrote, path, Some(picture)));
    }
}

/// `name`.`ending` in `folder` (made when missing), numbered when that is taken.
fn free(folder: &Path, name: &str, ending: &str) -> Option<PathBuf> {
    std::fs::create_dir_all(folder).ok()?;
    let name = match name.is_empty() {
        true => "Nyra",
        false => name,
    };
    (1..1000)
        .map(|n| match n {
            1 => folder.join(format!("{name}.{ending}")),
            n => folder.join(format!("{name} ({n}).{ending}")),
        })
        .find(|p| !p.exists())
}

/// A small picture of the recording `film`; none when it has nothing to show there.
fn small(film: &Path, source: seek::FrameFn) -> Option<Handle> {
    let scratch = lucidra_library::thumbs::scratch(&lucidra_core::paths::cache_dir()?);
    let jpeg = source(film, &scratch, PICTURE_AT, &|| false).ok()?;
    let side = tune::SAVED_SIDE;
    (thumb::from_bytes_fit(jpeg, side).ok())
        .map(|p| lucidra_kit::upload::handle(p.width, p.height, p.pixels))
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;
