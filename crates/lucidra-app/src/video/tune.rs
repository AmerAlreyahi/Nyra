// SPDX-License-Identifier: GPL-3.0-or-later
//! What the Player's menus change over a film (docs/specs/player-features.md): the picture, the sound,
//! the subtitles' style, fine speed, a picture saved.

use super::*;
use lucidra_core::film::{Equaliser, Look, Preset, Shape, Speakers, SubStyle};
use lucidra_core::settings_v02::SubSize;
use lucidra_media::image::{Rgba, thumb};

/// One press of fine speed's − or +.
const FINE_SPEED: f64 = 0.05;
/// The saved picture on its note (px, its long side).
pub(super) const SAVED_SIDE: u32 = 160;

/// A picture setting (−100..=100).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Knob {
    Brightness,
    Contrast,
    Colour,
    Gamma,
}

#[derive(Debug, Clone)]
pub enum Tune {
    Knob(Knob, i8),
    Shape(Shape),
    PlainLook,
    Smooth(bool),
    /// The sound later (`true`) or earlier by a step.
    SoundDelay(bool),
    Equaliser(bool),
    Preset(Preset),
    Band(usize, i8),
    /// Where the sound plays (mpv's name; empty: the system's choice).
    Output(String),
    /// Which sides play (until Nyra closes), and one volume for quiet and loud.
    Speakers(Speakers),
    Even(bool),
    /// The picture a quarter turn, clockwise or back: this film's.
    Turn(bool),
    Second(Option<i64>),
    Style(SubStyle),
    PlainStyle,
    /// The speed up (`true`) or down by a small step; the menu stays.
    FineSpeed(bool),
    SavePicture,
    /// A name nothing has was found for it (`None`: there is nowhere to put it).
    PictureAt(Option<PathBuf>),
    PictureSaved(Option<(PathBuf, Option<Rgba>)>),
    /// The note's Show, and whether the system could.
    ShowPicture,
    PictureShown(bool),
}

/// What the engine is told of all this; `sync` tells it what changed.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Tuned {
    pub look: Look,
    pub smooth: bool,
    pub equaliser: Equaliser,
    pub delay: f64,
    pub output: String,
    pub speakers: Speakers,
    pub even: bool,
    pub style: SubStyle,
}

impl Default for Tuned {
    /// An engine as it is made.
    fn default() -> Self {
        Tuned {
            look: Look::default(),
            smooth: true,
            equaliser: Equaliser::default(),
            delay: 0.0,
            output: String::new(),
            speakers: Speakers::Auto,
            even: false,
            style: SubStyle::default(),
        }
    }
}

impl Tuned {
    /// How `options` make an engine.
    pub fn made(options: &VideoOptions) -> Tuned {
        Tuned {
            smooth: options.smooth,
            output: options.audio_device.clone(),
            ..Tuned::default()
        }
    }

    /// The settings' part, for every film.
    pub fn follow(&mut self, s: &Settings) {
        self.smooth = s.video.smooth;
        self.equaliser = s.video.equaliser;
        self.style = s.video.sub_style;
        self.even = s.video.even;
        if self.output != s.video.audio_device {
            self.output.clone_from(&s.video.audio_device);
        }
    }

    fn tell(&self, before: &Tuned, e: &dyn VideoEngine) {
        if (self.look, self.smooth) != (before.look, before.smooth) {
            e.set_look(&self.look, self.smooth);
        }
        let curve = |t: &Tuned| t.equaliser.on.then(|| t.equaliser.gains());
        if curve(self) != curve(before) {
            e.set_equaliser(curve(self));
        }
        if self.delay != before.delay {
            e.set_audio_delay(self.delay);
        }
        if self.output != before.output {
            e.set_audio_device(&self.output);
        }
        if self.speakers != before.speakers {
            e.set_speakers(self.speakers);
        }
        if self.even != before.even {
            e.set_even_sound(self.even);
        }
        if self.style != before.style {
            e.set_subtitle_style(&self.style);
        }
    }
}

/// What was written from the film.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrote {
    Picture,
    Clip,
    Sound,
    /// A live link's recording, this long (s); `cut`: the link ended it, not the user.
    Recording {
        secs: u32,
        cut: bool,
    },
}

/// A file just written from the film, on its note for a moment.
#[derive(Debug, Clone)]
pub struct Saved {
    pub what: Wrote,
    pub path: PathBuf,
    pub picture: Option<Handle>,
    since: Instant,
}

impl Saved {
    pub(super) fn new(what: Wrote, path: PathBuf, picture: Option<Handle>) -> Saved {
        Saved {
            what,
            path,
            picture,
            since: Instant::now(),
        }
    }
}

/// `v` a step of `by` on, on the step's grid, within ±`max` (no drift from adding).
pub(super) fn stepped(v: f64, by: f64, max: f64) -> f64 {
    let steps = (1.0 / by.abs()).round();
    (((v + by) * steps).round() / steps).clamp(-max, max)
}

/// The volume a key or a notch makes of `now`: it stops at 100 % once on its way past it.
pub(super) fn louder(now: u8, by: i32) -> u8 {
    let to = (i32::from(now) + by).clamp(0, i32::from(Player::FILM_VOLUME)) as u8;
    match now < 100 && to > 100 {
        true => 100,
        false => to,
    }
}

impl Video {
    pub(super) fn sync_tune(&mut self) {
        if let Some(e) = &self.engine
            && self.tune != self.tune_sent
        {
            self.tune.tell(&self.tune_sent, e.as_ref());
            self.tune_sent.clone_from(&self.tune);
        }
    }

    /// The picture's settings (for the menu).
    pub fn look(&self) -> Look {
        self.tune.look
    }

    /// The sound's delay (s).
    pub fn sound_delay(&self) -> f64 {
        self.tune.delay
    }

    /// The sides the sound plays on.
    pub fn speakers(&self) -> Speakers {
        self.tune.speakers
    }

    /// The second subtitle's name, when there is one.
    pub fn second_label(&self) -> Option<&str> {
        let i = (self.tracks.iter())
            .position(|t| t.kind == TrackKind::Subtitle && Some(t.id) == self.second)?;
        self.labels.get(i).map(String::as_str)
    }

    /// The sound output's name for people: empty while it is the system's, or not (yet) known.
    pub fn output_label(&self, name: &str) -> &str {
        let found = self.outputs.iter().find(|(n, _)| n == name);
        found.map_or("", |(_, words)| words.as_str())
    }

    pub(super) fn tuned(
        &mut self,
        msg: Tune,
        settings: &mut Settings,
        fx: &mut Effects,
    ) -> Task<Msg> {
        let saves = !matches!(
            msg,
            Tune::Knob(..)
                | Tune::Shape(_)
                | Tune::PlainLook
                | Tune::SoundDelay(_)
                | Tune::Speakers(_)
                | Tune::Turn(_)
                | Tune::Second(_)
                | Tune::SavePicture
                | Tune::PictureAt(_)
                | Tune::PictureSaved(_)
                | Tune::ShowPicture
                | Tune::PictureShown(_)
        );
        let v = &mut settings.video;
        let look = &mut self.tune.look;
        match msg {
            Tune::Knob(k, to) => {
                let to = to.clamp(-100, 100);
                match k {
                    Knob::Brightness => look.brightness = to,
                    Knob::Contrast => look.contrast = to,
                    Knob::Colour => look.colour = to,
                    Knob::Gamma => look.gamma = to,
                }
            }
            Tune::Shape(shape) => look.shape = shape,
            Tune::PlainLook => {
                *look = Look {
                    shape: look.shape,
                    ..Look::default()
                }
            }
            Tune::Smooth(on) => v.smooth = on,
            Tune::SoundDelay(later) => {
                let by = if later {
                    SUB_DELAY_STEP
                } else {
                    -SUB_DELAY_STEP
                };
                self.tune.delay = stepped(self.tune.delay, by, SUB_DELAY_MAX);
            }
            Tune::Equaliser(on) => v.equaliser.on = on,
            Tune::Preset(p) => {
                v.equaliser.preset = p;
                v.equaliser.on = true;
            }
            Tune::Band(i, gain) => v.equaliser.set_band(i, gain),
            Tune::Output(name) => v.audio_device = name,
            Tune::Speakers(to) => self.tune.speakers = to,
            Tune::Even(on) => v.even = on,
            Tune::Turn(clockwise) => {
                let by = if clockwise { 1 } else { 3 };
                self.turn = (self.turn + by) % 4;
                if let Some(f) = &self.frames {
                    f.turn(self.turn);
                }
                self.seek.turn(by);
            }
            Tune::Second(id) => {
                self.menu = Some(Menu::Subtitles);
                self.set_second(id);
            }
            Tune::Style(style) => v.sub_style = style,
            Tune::PlainStyle => {
                v.sub_style = SubStyle::default();
                v.sub_size = SubSize::default();
                self.sub_scale = v.sub_size.scale();
            }
            Tune::FineSpeed(up) => {
                let by = if up { FINE_SPEED } else { -FINE_SPEED };
                let to = stepped(self.speed, by, SPEED_MAX).max(SPEED_MIN);
                self.speed = to;
                v.speed = to;
                if let Some(e) = &self.engine {
                    e.set_speed(to);
                }
            }
            Tune::SavePicture if self.playable() && !self.cast.active() => {
                self.menu = None;
                let name = picture_name(&self.title(), self.position_now());
                return Task::perform(
                    crate::jobs::blocking("lucidra-video-job", move || free_place(&name)),
                    |at| Msg::Tune(Tune::PictureAt(at.flatten())),
                );
            }
            Tune::SavePicture => {}
            Tune::PictureAt(Some(at)) => {
                if let Some(e) = &self.engine {
                    e.save_picture(&at);
                }
            }
            Tune::PictureAt(None) | Tune::PictureSaved(None) => {
                self.say(crate::i18n::s().p_picture_failed.to_string());
            }
            Tune::PictureSaved(Some((path, small))) => {
                let picture =
                    small.map(|p| lucidra_kit::upload::handle(p.width, p.height, p.pixels));
                self.marks.note = None;
                self.saved = Some(Saved::new(Wrote::Picture, path, picture));
            }
            Tune::ShowPicture => {
                if let Some(saved) = self.saved.take() {
                    return Task::perform(
                        crate::jobs::blocking("lucidra-reveal", move || {
                            lucidra_platform::reveal::show_in_folder(&saved.path).is_ok()
                        }),
                        |ok| Msg::Tune(Tune::PictureShown(ok == Some(true))),
                    );
                }
            }
            Tune::PictureShown(true) => {}
            Tune::PictureShown(false) => self.say(crate::i18n::s().m_err_folder.to_string()),
        }
        fx.save |= saves;
        self.tune.follow(settings);
        Task::none()
    }

    /// The picture on screen, into `to`; `false`: nothing plays that has one.
    pub fn picture_to(&self, to: &std::path::Path) -> bool {
        let shows = self.loaded && self.tracks.iter().any(|t| t.kind == TrackKind::Video);
        let engine = self.engine.as_ref().filter(|_| shows);
        engine.map(|e| e.save_picture(to)).is_some()
    }

    /// The second subtitle (never the first one's track: mpv shows a track once).
    pub(super) fn set_second(&mut self, id: Option<i64>) {
        if id != self.second {
            self.second = id;
            if let Some(e) = &self.engine {
                e.set_second_subtitle(id);
            }
        }
    }

    /// The engine wrote the picture: turned as the film is shown, and made small for the note.
    pub(super) fn picture_saved(&mut self, r: Result<(PathBuf, u8), String>) -> Task<Msg> {
        let Ok((path, turns)) = r else {
            return Task::done(Msg::Tune(Tune::PictureSaved(None)));
        };
        Task::perform(
            crate::jobs::blocking("lucidra-video-job", move || {
                let mut png = std::fs::read(&path).ok()?;
                if turns != 0 {
                    png = lucidra_media::image::turn::turned(&png, &path, turns).ok()?;
                    std::fs::write(&path, &png).ok()?;
                }
                Some((path, thumb::from_bytes_fit(png, SAVED_SIDE).ok()))
            }),
            |made| Msg::Tune(Tune::PictureSaved(made.flatten())),
        )
    }

    pub(super) fn saved_beat(&mut self, now: Instant) {
        let over =
            |s: &Saved| now.saturating_duration_since(s.since) >= lucidra_kit::motion::TOAST_FOR;
        if self.saved.as_ref().is_some_and(over) {
            self.saved = None;
        }
    }

    /// Goldens: a picture was saved just now.
    #[doc(hidden)]
    pub fn test_saved(&mut self, picture: Handle) {
        let path = "/home/me/Pictures/Nyra/a.png".into();
        self.saved = Some(Saved::new(Wrote::Picture, path, Some(picture)));
    }
}

/// "The Coast Road 0-41-07": the film's name, as every system allows it in a file's name, and the time.
pub(super) fn picture_name(title: &str, at: f64) -> String {
    format!("{} {}", file_name(title), clock(at))
        .trim_start()
        .to_string()
}

/// "0-41-07".
pub(super) fn clock(at: f64) -> String {
    let t = at.max(0.0) as u64;
    format!("{}-{:02}-{:02}", t / 3600, t / 60 % 60, t % 60)
}

/// A film's name as every system allows it in a file's name.
pub(super) fn file_name(title: &str) -> String {
    let title: String = title
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .take(100)
        .collect();
    title.trim_matches([' ', '.']).to_string()
}

/// `name`.png in Pictures › Nyra (made when missing), numbered when that is taken.
fn free_place(name: &str) -> Option<PathBuf> {
    let dir = lucidra_core::paths::pictures_dir()?.join("Nyra");
    std::fs::create_dir_all(&dir).ok()?;
    free_in(&dir, name)
}

pub(super) fn free_in(dir: &Path, name: &str) -> Option<PathBuf> {
    (1..1000)
        .map(|n| match n {
            1 => dir.join(format!("{name}.png")),
            n => dir.join(format!("{name} ({n}).png")),
        })
        .find(|p| !p.exists())
}

#[cfg(test)]
#[path = "tune_tests.rs"]
mod tests;
