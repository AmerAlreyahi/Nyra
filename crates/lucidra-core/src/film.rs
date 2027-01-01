// SPDX-License-Identifier: GPL-3.0-or-later
//! What the Player's menus set over a film (docs/specs/player-features.md): the picture, the
//! equaliser, the subtitles' style; and which addresses count as a link.
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The equaliser's bands (Hz), VLC's and Winamp's.
pub const BANDS: [u16; 10] = [60, 170, 310, 600, 1000, 3000, 6000, 12000, 14000, 16000];
/// A band's ends (dB).
pub const GAIN_MAX: i8 = 12;
pub type Gains = [i8; BANDS.len()];

/// Which speakers a film's sound goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Speakers {
    /// As the film has it.
    #[default]
    Auto,
    /// The same sound, both sides mixed, from every speaker.
    Mono,
    /// The left side alone, from every speaker.
    Left,
    /// The right side alone, from every speaker.
    Right,
    /// Left and right changed over.
    Swap,
}

impl Speakers {
    pub const ALL: [Speakers; 5] = [
        Speakers::Auto,
        Speakers::Mono,
        Speakers::Left,
        Speakers::Right,
        Speakers::Swap,
    ];
}

/// The picture's shape, whatever the film says of itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    #[default]
    Auto,
    Wide,
    Old,
    Cinema,
}

impl Shape {
    pub const ALL: [Shape; 4] = [Shape::Auto, Shape::Wide, Shape::Old, Shape::Cinema];

    /// mpv's `video-aspect-override`.
    pub fn ratio(self) -> &'static str {
        match self {
            Shape::Auto => "-1",
            Shape::Wide => "16:9",
            Shape::Old => "4:3",
            Shape::Cinema => "21:9",
        }
    }
}

/// How the film's picture is changed (each −100..=100, 0 as the film has it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    pub brightness: i8,
    pub contrast: i8,
    pub colour: i8,
    pub gamma: i8,
    pub shape: Shape,
}

impl Look {
    /// Brightness, contrast, colour and gamma as the film has them.
    pub fn plain(&self) -> bool {
        (self.brightness, self.contrast, self.colour, self.gamma) == (0, 0, 0, 0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    #[default]
    Flat,
    Bass,
    Voices,
    Film,
    Night,
    Own,
}

impl Preset {
    pub const ALL: [Preset; 6] = [
        Preset::Flat,
        Preset::Bass,
        Preset::Voices,
        Preset::Film,
        Preset::Night,
        Preset::Own,
    ];
}

/// Settings of the equaliser, for every film.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Equaliser {
    pub on: bool,
    pub preset: Preset,
    /// The user's own curve (dB).
    pub own: Gains,
}

impl Equaliser {
    /// The curve chosen (dB, within ±[`GAIN_MAX`] whatever the settings file says).
    pub fn gains(&self) -> Gains {
        match self.preset {
            Preset::Flat => [0; BANDS.len()],
            Preset::Bass => [7, 5, 3, 0, -1, 0, 1, 2, 3, 3],
            Preset::Voices => [-5, -3, 0, 3, 5, 5, 3, 0, -2, -3],
            Preset::Film => [5, 4, 1, 0, 0, 2, 3, 3, 2, 2],
            Preset::Night => [-8, -6, -2, 2, 4, 4, 1, -2, -4, -5],
            Preset::Own => self.own.map(|g| g.clamp(-GAIN_MAX, GAIN_MAX)),
        }
    }

    /// One band moved: the curve on screen becomes the user's own.
    pub fn set_band(&mut self, band: usize, gain: i8) {
        self.own = self.gains();
        if let Some(b) = self.own.get_mut(band) {
            *b = gain.clamp(-GAIN_MAX, GAIN_MAX);
        }
        self.preset = Preset::Own;
        self.on = true;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubColour {
    #[default]
    White,
    Yellow,
    Green,
    Blue,
}

impl SubColour {
    pub const ALL: [SubColour; 4] = [
        SubColour::White,
        SubColour::Yellow,
        SubColour::Green,
        SubColour::Blue,
    ];

    pub fn rgb(self) -> [u8; 3] {
        match self {
            SubColour::White => [255, 255, 255],
            SubColour::Yellow => [255, 226, 122],
            SubColour::Green => [139, 233, 168],
            SubColour::Blue => [155, 216, 255],
        }
    }
}

/// How plain subtitles are drawn (a film's own styled ones keep their style), for every film.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SubStyle {
    pub colour: SubColour,
    /// On a dark box, not outlined.
    pub boxed: bool,
    /// At the top of the picture.
    pub top: bool,
}

/// What an address may start with to be played.
const SCHEMES: [&str; 8] = [
    "https", "http", "rtsp", "rtsps", "rtmp", "rtmps", "mms", "rtp",
];

/// `words` as the address of something to play, if it is one: a known kind of link with a host. An
/// address without a kind ("example.com/live.mp3") is taken as `https`.
pub fn link(words: &str) -> Option<String> {
    let words = words.trim();
    if words.is_empty() || words.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let whole = match words.contains("://") {
        true => words.to_string(),
        false => format!("https://{words}"),
    };
    let (scheme, rest) = whole.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    let known = SCHEMES.contains(&scheme.as_str());
    // ("clip.mp4" typed alone is a file's name, not a host; "localhost:8000/x" is one)
    let hosted = words.contains("://") || rest.contains('/');
    let named = !host.is_empty() && host.chars().any(char::is_alphanumeric);
    (known && hosted && named).then(|| format!("{scheme}://{rest}"))
}

/// `path` is a link the app was asked to play, not a file.
pub fn is_link(path: &Path) -> bool {
    path.to_str().is_some_and(|p| {
        p.split_once("://")
            .is_some_and(|(scheme, _)| SCHEMES.contains(&scheme))
    })
}

/// A link's name on screen: its last part, else its host; never the name or password in it.
pub fn link_name(link: &str) -> String {
    let rest = link.split_once("://").map_or(link, |(_, r)| r);
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let last = path.rsplit('/').find(|p| !p.is_empty());
    let host = host.rsplit('@').next().unwrap_or_default();
    last.unwrap_or(host).to_string()
}

/// Where a link leads (its host), without the name or password in it.
pub fn link_host(link: &str) -> &str {
    let rest = link.split_once("://").map_or(link, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.rsplit('@').next().unwrap_or_default()
}

/// The link is a page with nothing Nyra plays: one of YouTube that is neither a video nor a playlist. Known by
/// its words, so Nyra says so without going online for nothing.
pub fn is_web_page(link: &str) -> bool {
    crate::tube::is_youtube(link) && crate::tube::page(link).is_none()
}

#[cfg(test)]
#[path = "film_tests.rs"]
mod tests;
