// SPDX-License-Identifier: GPL-3.0-or-later
//! Cut a part of the film, or convert it (docs/specs/cut-convert.md): X swaps the controls for the cutting bar
//! (the film's pictures, two ends to drag), "Save a copy" says how, and the copy is written by a helper process
//! while the film plays on. The film's own file is only read.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use iced::Task;
use iced::futures::channel::mpsc;
use iced::widget::image::Handle;
use lucidra_core::settings::Settings;
use lucidra_kit::scrubber::timecode;
use lucidra_kit::trim::Touch;
use lucidra_player::mpv::convert::{self, Fail, Job, Kind, Subs, child};
use lucidra_player::video::{Range, TrackKind};

use super::{Effects, Menu, Msg, Video, tune};

/// The time fields' id (one is typed in at a time).
pub const FIELD: &str = "video-cut-time";
/// The part a fresh cut starts with, and the shortest one (s).
const FIRST: f64 = 30.0;
const SHORTEST: f64 = 0.5;
/// The pictures show about this many times the part, and never less than this much of the film (s).
const ROUND: f64 = 3.0;
const CLOSEST: f64 = 10.0;
/// Steps a smaller picture is offered at (its lines, as TVs count them).
const STEPS: [u32; 9] = [4320, 2160, 1440, 1080, 720, 576, 480, 360, 240];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Start,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Video,
    Sound,
    Gif,
}

#[derive(Debug, Clone)]
pub enum Cut {
    /// X, the menu's row: the bar comes, or goes.
    Toggle,
    Close,
    /// "A part" (`false`) or "Whole video".
    Whole(bool),
    /// The pictures and the line under them.
    Touch(Touch),
    /// This end at the place on screen (I, O).
    Here(End),
    /// An end's time as a field: pressed, typed in, kept, left.
    Type(End),
    Typed(String),
    Keep,
    Leave,
    /// "Save a copy"'s page and its row.
    Tab(Tab),
    Pick(usize),
    Subs(bool),
    /// "Change": the dialog, and the folder picked in it.
    Folder,
    Picked(Option<PathBuf>),
    Weighed(PathBuf, u64),
    Save,
    /// The saving of this number: how far (%), and its end.
    Progress(u64, u8),
    Done(u64, Result<PathBuf, Fail>),
    Stop,
}

/// What is being cut.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub from: f64,
    pub to: f64,
    pub whole: bool,
    /// The stretch the pictures show.
    pub window: (f64, f64),
    /// An end's time being typed.
    pub typing: Option<(End, String)>,
    /// The film file's size (0: not known yet).
    pub bytes: u64,
}

/// The copy being written.
#[derive(Debug, Clone)]
pub struct Saving {
    id: u64,
    pub percent: u8,
    sound: bool,
    picture: Option<Handle>,
    stop: Arc<AtomicBool>,
}

/// Who writes the copy: the helper process, a stand-in in the tests.
pub type Maker =
    fn(&Job, &Path, &str, &dyn Fn() -> bool, &mut dyn FnMut(f64)) -> Result<PathBuf, Fail>;

fn by_helper(
    job: &Job,
    folder: &Path,
    name: &str,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f64),
) -> Result<PathBuf, Fail> {
    child::save(job.clone(), folder, name, cancelled, progress)
}

/// What is cut in the film that plays, and what stays from film to film: the copy on its way, the last choices.
pub struct Cutting {
    pub open: Option<Part>,
    pub saving: Option<Saving>,
    pub tab: Tab,
    /// The row chosen on each page of "Save a copy".
    pub chosen: [usize; 3],
    /// Subtitles in the picture.
    pub subs: bool,
    pub maker: Maker,
}

impl Default for Cutting {
    fn default() -> Self {
        Cutting {
            open: None,
            saving: None,
            tab: Tab::default(),
            chosen: [0; 3],
            subs: false,
            maker: by_helper,
        }
    }
}

impl Cutting {
    /// Another film: its part goes, a copy on its way and the choices stay.
    pub(super) fn next(&mut self) -> Cutting {
        Cutting {
            open: None,
            ..std::mem::take(self)
        }
    }
}

/// A row of "Save a copy".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    pub kind: Kind,
    /// The picture's lines as TVs count them (2160 is 4K; 0: none).
    pub lines: u32,
    /// About how big the copy gets (`None`: not known).
    pub bytes: Option<f64>,
}

/// The lines a `w` × `h` picture counts as: a wide film's are those of the 16:9 screen it fills.
fn lines(w: u32, h: u32) -> u32 {
    let (short, long) = (w.min(h), w.max(h));
    let all = short.max(long * 9 / 16);
    let near = STEPS.iter().copied().find(|s| all.abs_diff(*s) * 12 <= *s);
    near.unwrap_or(all)
}

/// The stretch of a film of `d` s the pictures show round a part.
fn window(from: f64, to: f64, d: f64) -> (f64, f64) {
    let wide = ((to - from) * ROUND).max(CLOSEST).min(d);
    let start = (f64::midpoint(from, to) - wide / 2.0).clamp(0.0, d - wide);
    (start, start + wide)
}

impl Part {
    fn new(from: f64, to: f64, d: f64) -> Part {
        Part {
            from,
            to,
            whole: false,
            window: window(from, to, d),
            typing: None,
            bytes: 0,
        }
    }

    /// Puts an end at `at`; the part keeps its shortest length inside the film of `d` s. With `push` the other end
    /// gives way (a time typed or taken past it keeps the part's length), else the end stops before it.
    fn put(&mut self, end: End, at: f64, d: f64, push: bool) {
        let least = SHORTEST.min(d);
        let long = self.to - self.from;
        match end {
            End::Start => {
                let at = at.clamp(0.0, d - least);
                if at > self.to - least && push {
                    self.to = (at + long).min(d);
                }
                self.from = at.min(self.to - least);
            }
            End::Stop => {
                let at = at.clamp(least, d);
                if at < self.from + least && push {
                    self.from = (at - long).max(0.0);
                }
                self.to = at.max(self.from + least);
            }
        }
    }
}

impl Video {
    pub fn cutting(&self) -> bool {
        self.cut.open.is_some()
    }

    /// An end's time is being typed.
    pub fn cut_typing(&self) -> bool {
        self.cut.open.as_ref().is_some_and(|p| p.typing.is_some())
    }

    /// From and to (s) of what is kept.
    pub fn kept(&self) -> Option<(f64, f64)> {
        let (p, d) = (self.cut.open.as_ref()?, self.duration?);
        Some(match p.whole {
            true => (0.0, d),
            false => (p.from, p.to),
        })
    }

    /// The pages "Save a copy" has for this film.
    pub fn cut_tabs(&self) -> Vec<Tab> {
        let has = |kind| self.tracks_of(kind).next().is_some();
        [
            (Tab::Video, has(TrackKind::Video)),
            (Tab::Sound, has(TrackKind::Audio)),
            (Tab::Gif, has(TrackKind::Video)),
        ]
        .into_iter()
        .filter_map(|(tab, on)| on.then_some(tab))
        .collect()
    }

    /// The page that shows: the last one used, if this film has it.
    pub fn cut_tab(&self) -> Tab {
        let tabs = self.cut_tabs();
        match tabs.contains(&self.cut.tab) {
            true => self.cut.tab,
            false => tabs.first().copied().unwrap_or_default(),
        }
    }

    /// The rows of a page, with their sizes.
    pub fn cut_choices(&self, tab: Tab) -> Vec<Choice> {
        let (from, to) = self.kept().unwrap_or_default();
        let secs = to - from;
        let none = |kind, rate: Option<f64>| Choice {
            kind,
            lines: 0,
            bytes: rate.map(|r| r * secs / 8.0),
        };
        match tab {
            Tab::Sound => vec![
                none(Kind::Mp3, Some(convert::SOUND_RATE)),
                none(Kind::M4a, Some(convert::M4A_RATE)),
            ],
            Tab::Gif => [(480, 12), (320, 10)]
                .map(|(width, fps)| none(Kind::Gif { width, fps }, None))
                .into(),
            Tab::Video => {
                let (w, h) = self.frames.as_ref().map(|f| f.display()).unwrap_or((0, 0));
                let (short, all) = (w.min(h).max(1), lines(w, h));
                let file = self.cut.open.as_ref().map_or(0, |p| p.bytes) as f64;
                let share = secs / self.duration.filter(|d| *d > 0.0).unwrap_or(secs.max(1.0));
                let same = (file > 0.0).then_some(file * share);
                let mut rows = vec![Choice {
                    kind: Kind::Same,
                    lines: all,
                    bytes: same,
                }];
                let first = all.min(1080);
                let then = [720, 480].into_iter().find(|n| *n < first);
                for shown in std::iter::once(first).chain(then) {
                    // (the picture's own short side: a 2.4:1 film at 720p is 533 px high)
                    let side =
                        (u64::from(short) * u64::from(shown)).div_ceil(u64::from(all.max(1)));
                    let side = (side as u32).min(short);
                    let rate = convert::bit_rate(side) + convert::SOUND_RATE;
                    let made = rate * secs / 8.0;
                    rows.push(Choice {
                        kind: Kind::Video { side },
                        lines: shown,
                        bytes: Some(same.map_or(made, |same| made.min(same))),
                    });
                }
                rows
            }
        }
    }

    /// The row chosen on the page that shows.
    pub fn cut_choice(&self) -> (usize, Choice) {
        let tab = self.cut_tab();
        let rows = self.cut_choices(tab);
        let i = self.cut.chosen[tab as usize].min(rows.len() - 1);
        (i, rows[i])
    }

    /// The film's range of light, said on its "Same quality" row.
    pub fn light(&self) -> Range {
        self.frames.as_ref().map(|f| f.range()).unwrap_or_default()
    }

    /// The part is too long for the GIF chosen.
    pub fn gif_too_long(&self) -> bool {
        let long = self
            .kept()
            .is_some_and(|(a, z)| z - a > convert::GIF_MAX + 0.05);
        self.cut_tab() == Tab::Gif && long
    }

    /// The film has subtitles that can be drawn into the copy.
    pub fn cut_subs(&self) -> bool {
        let drawn = matches!(
            self.cut_choice().1.kind,
            Kind::Video { .. } | Kind::Gif { .. }
        );
        drawn && self.tracks_of(TrackKind::Subtitle).next().is_some()
    }

    /// How many pictures the strip has room for, and where each is taken.
    pub fn strip(&self) -> Vec<f32> {
        let (Some(p), Some(d)) = (&self.cut.open, self.duration) else {
            return Vec::new();
        };
        let (w, h) = self.frames.as_ref().map(|f| f.display()).unwrap_or((16, 9));
        let aspect = (w.max(1) as f32 / h.max(1) as f32).clamp(0.5, 2.6);
        let wide = crate::view::video_cut::strip_width(self.viewport.width);
        let n = (wide / (lucidra_kit::tokens::trim::STRIP_H * aspect)).round();
        let n = n.clamp(4.0, 24.0) as u32;
        let (a, z) = match p.whole {
            true => (0.0, d),
            false => p.window,
        };
        (0..n)
            .map(|i| (a + (z - a) * (f64::from(i) + 0.5) / f64::from(n)) as f32)
            .collect()
    }

    pub(super) fn cut(&mut self, msg: Cut, settings: &mut Settings, fx: &mut Effects) -> Task<Msg> {
        // (the time as it is typed, when something else is used)
        if matches!(
            msg,
            Cut::Whole(_) | Cut::Touch(Touch::At(_) | Touch::Far(_)) | Cut::Here(_) | Cut::Type(_)
        ) {
            self.type_kept();
        }
        let d = self.duration.unwrap_or(0.0);
        match msg {
            Cut::Toggle if self.cutting() => self.cut.open = None,
            // (its picture is not here to cut by)
            Cut::Toggle if self.cast.active() => {}
            Cut::Toggle => return self.cut_open(),
            Cut::Close => self.cut.open = None,
            Cut::Whole(whole) => {
                if let Some(p) = &mut self.cut.open {
                    p.whole = whole;
                }
            }
            Cut::Touch(Touch::End(last, at)) => {
                let end = if last { End::Stop } else { End::Start };
                let Some(p) = &mut self.cut.open else {
                    return Task::none();
                };
                let was = (p.from, p.to);
                p.put(end, f64::from(at), d, false);
                if was != (p.from, p.to) {
                    let at = if last { p.to } else { p.from };
                    self.look_at(at);
                }
            }
            Cut::Touch(Touch::Let) => self.reframe(),
            Cut::Touch(Touch::At(at)) => self.look_at(f64::from(at)),
            Cut::Touch(Touch::Far(at)) => {
                let at = f64::from(at);
                self.look_at(at);
                if let Some(p) = &mut self.cut.open {
                    let wide = p.window.1 - p.window.0;
                    let start = (at - wide / 2.0).clamp(0.0, (d - wide).max(0.0));
                    p.window = (start, start + wide);
                }
            }
            Cut::Here(end) => {
                let now = self.position_now();
                if let Some(p) = &mut self.cut.open {
                    p.whole = false;
                    p.put(end, now, d, true);
                }
                self.reframe();
            }
            Cut::Type(end) => {
                let Some(p) = &mut self.cut.open else {
                    return Task::none();
                };
                let at = if end == End::Start { p.from } else { p.to };
                p.typing = Some((end, timecode(at as f32, d as f32)));
                return Task::batch([
                    iced::widget::operation::focus(FIELD),
                    iced::widget::operation::select_all(FIELD),
                ]);
            }
            Cut::Typed(text) => {
                if let Some((_, typed)) = self.cut.open.as_mut().and_then(|p| p.typing.as_mut()) {
                    *typed = super::goto::figures(&text);
                }
            }
            Cut::Keep => self.type_kept(),
            Cut::Leave => {
                if let Some(p) = &mut self.cut.open {
                    p.typing = None;
                }
            }
            Cut::Tab(tab) => self.cut.tab = tab,
            Cut::Pick(i) => self.cut.chosen[self.cut_tab() as usize] = i,
            Cut::Subs(on) => self.cut.subs = on,
            Cut::Folder => {
                let at = folder(settings);
                return Task::perform(pick(at), |p| Msg::Cut(Cut::Picked(p)));
            }
            Cut::Picked(Some(dir)) => {
                // (the usual place again: kept as such)
                settings.video.clips = match usual().as_ref() == Some(&dir) {
                    true => PathBuf::new(),
                    false => dir,
                };
                fx.save = true;
            }
            Cut::Picked(None) => {}
            Cut::Weighed(film, bytes) => {
                if self.path.as_ref() == Some(&film)
                    && let Some(p) = &mut self.cut.open
                {
                    p.bytes = bytes;
                }
            }
            Cut::Save => return self.cut_save(settings),
            Cut::Progress(id, percent) => {
                if let Some(s) = self.cut.saving.as_mut().filter(|s| s.id == id) {
                    s.percent = percent;
                }
            }
            Cut::Done(id, made) => self.cut_done(id, made, fx),
            Cut::Stop => {
                // (the thread ends by itself and removes what it wrote; its `Done` finds nothing)
                if let Some(s) = self.cut.saving.take() {
                    s.stop.store(true, Ordering::Relaxed);
                }
            }
        }
        Task::none()
    }

    fn cut_open(&mut self) -> Task<Msg> {
        let Some(d) = self.duration.filter(|d| *d >= SHORTEST) else {
            return Task::none();
        };
        if !self.covers() || !self.playable() {
            return Task::none();
        }
        let Some(film) = self.local().map(Path::to_path_buf) else {
            self.say(crate::i18n::s().cv_local.to_string());
            return Task::none();
        };
        if self.cut_tabs().is_empty() {
            return Task::none();
        }
        // (the loop's part, when one is set: it was just listened out)
        let (from, to) = match (self.abloop.a, self.abloop.b) {
            (Some(a), Some(b)) if b > a => (a, b),
            _ => {
                let long = FIRST.min(d);
                let from = self.position_now().clamp(0.0, d - long);
                (from, from + long)
            }
        };
        self.menu = None;
        self.goto = None;
        self.hover = None;
        self.resume = None;
        self.next_card = None;
        self.cut.open = Some(Part::new(from, to, d));
        self.show_chrome();
        let weighed = film.clone();
        Task::perform(
            crate::jobs::blocking("lucidra-video-job", move || {
                std::fs::metadata(&film).map_or(0, |m| m.len())
            }),
            move |bytes| Msg::Cut(Cut::Weighed(weighed.clone(), bytes.unwrap_or(0))),
        )
    }

    /// The film stands still at `at`.
    fn look_at(&mut self, at: f64) {
        if self.playing()
            && let Some(e) = &self.engine
        {
            e.set_paused(true);
            self.paused = true;
        }
        self.seek_to(at, true);
    }

    /// The pictures round the part again.
    fn reframe(&mut self) {
        let Some(d) = self.duration else {
            return;
        };
        if let Some(p) = self.cut.open.as_mut().filter(|p| !p.whole) {
            p.window = window(p.from, p.to, d);
        }
    }

    /// The time typed becomes the end's.
    pub(super) fn type_kept(&mut self) {
        let Some(p) = &mut self.cut.open else {
            return;
        };
        let Some((end, typed)) = p.typing.take() else {
            return;
        };
        let (Some(at), Some(d)) = (super::goto::parse(&typed), self.duration) else {
            return;
        };
        let now = if end == End::Start { p.from } else { p.to };
        // (left as it was: the part of a second the field does not show stays)
        if at == now.floor() {
            return;
        }
        p.put(end, at, d, true);
        let at = if end == End::Start { p.from } else { p.to };
        self.look_at(at);
        self.reframe();
    }

    fn cut_save(&mut self, settings: &Settings) -> Task<Msg> {
        let (Some(film), Some((from, to)), Some(p)) = (
            self.local().map(Path::to_path_buf),
            self.kept(),
            &self.cut.open,
        ) else {
            return Task::none();
        };
        if self.cut.saving.is_some() || self.gif_too_long() {
            return Task::none();
        }
        let Some(folder) = folder(settings) else {
            self.say(crate::i18n::s().cv_disk.to_string());
            return Task::none();
        };
        let name = match p.whole {
            true => tune::file_name(&self.title()),
            false => {
                let end = tune::clock(to);
                format!("{}-{end}", tune::picture_name(&self.title(), from))
            }
        };
        let kind = self.cut_choice().1.kind;
        let (from, to) = match p.whole {
            true => (None, None),
            false => (Some(from), Some(to)),
        };
        let heard = self.tracks_of(TrackKind::Audio).find(|t| t.selected);
        let heard = heard.or_else(|| self.tracks_of(TrackKind::Audio).next());
        let subs = (self.cut.subs && self.cut_subs()).then(|| {
            let shown = self.tracks_of(TrackKind::Subtitle).find(|t| t.selected);
            let track = shown.or_else(|| {
                let id = self.preferred_subtitle(settings);
                let of = |t: &&lucidra_player::video::Track| id.is_none_or(|id| t.id == id);
                self.tracks_of(TrackKind::Subtitle).find(of)
            });
            Subs {
                track: track.filter(|t| t.file.is_none()).map(|t| t.id),
                file: track.and_then(|t| t.file.clone()),
                delay: self.sub_delay,
                scale: self.sub_scale,
            }
        });
        let job = Job {
            film,
            out: PathBuf::new(),
            from,
            to,
            kind,
            sound: heard.filter(|t| t.file.is_none()).map(|t| t.id),
            sound_file: heard.and_then(|t| t.file.clone()),
            sound_delay: self.sound_delay(),
            subs,
            turns: self.turn,
        };
        static IDS: AtomicU64 = AtomicU64::new(1);
        let id = IDS.fetch_add(1, Ordering::Relaxed);
        let stop = Arc::new(AtomicBool::new(false));
        let at = (from.unwrap_or(0.0) + 0.5) as f32;
        self.cut.saving = Some(Saving {
            id,
            percent: 0,
            sound: kind.sound_only(),
            picture: self.seek_thumb(at).map(|p| p.0),
            stop: stop.clone(),
        });
        self.cut.open = None;
        self.menu = None;
        let told = write(self.cut.maker, job, folder, name, id, stop);
        Task::run(told, Msg::Cut)
    }

    fn cut_done(&mut self, id: u64, made: Result<PathBuf, Fail>, fx: &mut Effects) {
        let Some(saving) = self.cut.saving.take_if(|s| s.id == id) else {
            return; // stopped
        };
        let s = crate::i18n::s();
        match made {
            Ok(path) => {
                let wrote = match saving.sound {
                    true => tune::Wrote::Sound,
                    false => tune::Wrote::Clip,
                };
                if !self.covers() {
                    fx.wrote = Some(Ok((wrote, path)));
                    return;
                }
                self.marks.note = None;
                self.saved = Some(tune::Saved::new(wrote, path, saving.picture));
            }
            Err(Fail::Cancelled) => {}
            Err(e) => {
                let words = match e {
                    Fail::Disk => s.cv_disk,
                    _ => s.cv_failed,
                };
                match self.covers() {
                    true => self.say(words.to_string()),
                    false => fx.wrote = Some(Err(words)),
                }
            }
        }
    }

    /// Goldens: the cutting bar over this part, the pictures `aspect` wide.
    #[doc(hidden)]
    pub fn test_cut(&mut self, from: f64, to: f64, sheet: Option<(Tab, usize)>, bytes: u64) {
        let d = self.duration.unwrap_or(1.0);
        let mut part = Part::new(from, to, d);
        part.bytes = bytes;
        if let Some((tab, row)) = sheet {
            self.menu = Some(Menu::Copy);
            self.cut.tab = tab;
            self.cut.chosen[tab as usize] = row;
        }
        self.cut.open = Some(part);
    }

    /// Goldens: a copy is on its way.
    #[doc(hidden)]
    pub fn test_saving(&mut self, percent: u8) {
        self.cut.saving = Some(Saving {
            id: 0,
            percent,
            sound: false,
            picture: None,
            stop: Arc::default(),
        });
    }
}

/// Videos › Nyra.
fn usual() -> Option<PathBuf> {
    Some(lucidra_core::paths::videos_dir()?.join("Nyra"))
}

/// Where copies go.
pub fn folder(settings: &Settings) -> Option<PathBuf> {
    let chosen = &settings.video.clips;
    match chosen.as_os_str().is_empty() {
        true => usual(),
        false => Some(chosen.clone()),
    }
}

/// A folder in two words: "Videos › Nyra", or the last two names of another one's path.
pub fn place_words(dir: &Path) -> String {
    if usual().as_deref() == Some(dir) {
        return format!("{} › Nyra", crate::i18n::s().f_videos);
    }
    if lucidra_core::paths::music_dir().is_some_and(|m| m.join("Nyra") == dir) {
        return format!("{} › Nyra", crate::i18n::s().f_music);
    }
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    match (dir.parent().and_then(name), name(dir)) {
        (Some(parent), Some(own)) => format!("{parent} › {own}"),
        (None, Some(own)) => own,
        _ => dir.display().to_string(),
    }
}

async fn pick(at: Option<PathBuf>) -> Option<PathBuf> {
    let mut ask = rfd::AsyncFileDialog::new().set_title(crate::i18n::s().cv_copy);
    // (the nearest one that exists: Videos › Nyra is made at the first save)
    if let Some(at) = at
        .as_deref()
        .and_then(|d| d.ancestors().find(|d| d.is_dir()))
    {
        ask = ask.set_directory(at);
    }
    ask.pick_folder().await.map(|h| h.path().to_path_buf())
}

/// One copy is written at a time: one just stopped ends before the next starts.
static ONE: Mutex<()> = Mutex::new(());

fn write(
    maker: Maker,
    job: Job,
    folder: PathBuf,
    name: String,
    id: u64,
    stop: Arc<AtomicBool>,
) -> mpsc::UnboundedReceiver<Cut> {
    let (tx, rx) = mpsc::unbounded();
    let ended = tx.clone();
    let started = std::thread::Builder::new()
        .name("lucidra-convert".into())
        .spawn(move || {
            let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
            let stopped = || stop.load(Ordering::Relaxed);
            let mut last = 0;
            let mut tell = |share: f64| {
                let percent = (share * 100.0).clamp(0.0, 99.0) as u8;
                if percent > last {
                    last = percent;
                    let _ = tx.unbounded_send(Cut::Progress(id, percent));
                }
            };
            let made = match stopped() {
                true => Err(Fail::Cancelled),
                false => maker(&job, &folder, &name, &stopped, &mut tell),
            };
            let _ = tx.unbounded_send(Cut::Done(id, made));
        });
    if started.is_err() {
        let _ = ended.unbounded_send(Cut::Done(id, Err(Fail::Failed)));
    }
    rx
}

/// The length of a part in words: "8.4 s", "1 min 24 s", "1 h 12 min".
pub fn long(secs: f64) -> String {
    use crate::i18n::fmt;
    let s = crate::i18n::s();
    if secs < 59.95 {
        return fmt(s.cv_seconds, &[&format!("{secs:.1}")]);
    }
    let t = secs.round() as u64;
    match t / 3600 {
        0 => fmt(s.cv_min_s, &[&(t / 60), &(t % 60)]),
        h => fmt(s.hours_minutes, &[&h, &(t / 60 % 60)]),
    }
}

/// "190 MB", "1.3 MB", "2.4 GB".
pub fn weight(bytes: f64) -> String {
    let mb = bytes / 1e6;
    match mb {
        // (2 MB, not 2.0 MB)
        ..9.95 => format!("{:.1} MB", mb.max(0.1)).replace(".0 ", " "),
        ..999.5 => format!("{mb:.0} MB"),
        _ => format!("{:.1} GB", mb / 1000.0).replace(".0 ", " "),
    }
}

#[cfg(test)]
#[path = "cut_tests.rs"]
mod tests;
