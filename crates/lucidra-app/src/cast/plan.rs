// SPDX-License-Identifier: GPL-3.0-or-later
//! Whether a TV takes a film as it is. What the makers say their players take, and no more: a film made again costs
//! this computer work, a film that is refused or stutters costs the evening.
use std::path::PathBuf;

use lucidra_player::mpv::convert::{About, Subs};

/// What is to play on the TV. Another one of these is another way to send it.
#[derive(Debug, Clone, PartialEq)]
pub struct Film {
    pub path: PathBuf,
    pub title: String,
    pub length: f64,
    /// The sound: the film's own by mpv's number, or a file beside it.
    pub sound: Option<i64>,
    pub sound_file: Option<PathBuf>,
    pub sound_delay: f64,
    pub subs: Option<Subs>,
    /// Clockwise quarters on top of the film's own flag.
    pub turns: u8,
}

/// A piece of 4K and HEVC is fine, or only what every Chromecast takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Model {
    /// 4K, HEVC, VP9.
    Large,
    /// The same at 1080p.
    Hd,
    Any,
}

impl Model {
    fn of(name: &str) -> Model {
        let name = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
        match () {
            () if has(&["chromecast hd"]) => Model::Hd,
            () if has(&["chromecast ultra", "google tv"]) => Model::Large,
            () => Model::Any,
        }
    }
}

/// The kind to send `film` as, when the TV takes it as it is.
pub fn as_is(film: &Film, about: &About, model: &str) -> Option<&'static str> {
    let kind = match about.container.as_str() {
        c if c.contains("mp4") => "video/mp4",
        // (FFmpeg has one word for both)
        "mkv" | "matroska" | "webm" | "matroska,webm" => {
            match film
                .path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("webm"))
            {
                true => "video/webm",
                false => "video/x-matroska",
            }
        }
        _ => return None,
    };
    let shown_as_stored = !about.turned && !about.stretched && film.turns == 0;
    (shown_as_stored && picture(about, Model::of(model)) && sound(film, about)).then_some(kind)
}

fn picture(a: &About, model: Model) -> bool {
    let (long, short) = (a.width.max(a.height), a.width.min(a.height));
    let wide = a.width >= a.height;
    let within = |l, s| wide && short > 0 && long <= l && short <= s;
    let hd = within(1920, 1088);
    let calm = a.fps < 31.0;
    let plain = matches!(a.pixels.as_str(), "yuv420p" | "yuvj420p") && !a.hdr;
    match a.codec.as_str() {
        // (60 pictures a second in 1080p is more than the first ones take)
        "h264" => plain && hd && (calm || model != Model::Any || within(1280, 720)),
        "vp8" => plain && hd && calm,
        "hevc" | "vp9" => match model {
            Model::Large => within(4096, 2176),
            Model::Hd => hd,
            Model::Any => false,
        },
        _ => false,
    }
}

/// The TV plays the sound the film starts with, and has no way to be told of another.
fn sound(film: &Film, a: &About) -> bool {
    if film.sound_file.is_some() || film.sound_delay.abs() > 0.001 {
        return false;
    }
    let Some(chosen) = film.sound else {
        return a.sounds.is_empty();
    };
    let sure = |s: &&lucidra_player::mpv::convert::Sound| {
        s.id == chosen && (a.sounds.len() == 1 || (s.first && s.id == a.sounds[0].id))
    };
    (a.sounds.iter().find(sure))
        .is_some_and(|s| matches!(s.codec.as_str(), "aac" | "mp3" | "opus" | "vorbis" | "flac"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use lucidra_player::mpv::convert::Sound;

    pub(crate) fn about() -> About {
        About {
            length: 60.0,
            width: 1920,
            height: 1080,
            hdr: false,
            encoders: String::new(),
            container: "mov,mp4,m4a,3gp,3g2,mj2".into(),
            codec: "h264".into(),
            pixels: "yuv420p".into(),
            fps: 24.0,
            turned: false,
            stretched: false,
            sounds: vec![sound_of(1, "aac", true)],
        }
    }

    fn sound_of(id: i64, codec: &str, first: bool) -> Sound {
        Sound {
            id,
            codec: codec.into(),
            first,
        }
    }

    pub(crate) fn film(path: &str) -> Film {
        Film {
            path: path.into(),
            title: "Shoreline".into(),
            length: 60.0,
            sound: Some(1),
            sound_file: None,
            sound_delay: 0.0,
            subs: None,
            turns: 0,
        }
    }

    const OLD: &str = "Chromecast";
    const NEW: &str = "Chromecast with Google TV";

    /// AC-CAST-5: every Chromecast takes H.264 up to 1080p; 4K, HEVC and VP9 go as they are only to the ones known
    /// to take them; what is turned, stretched, 10 bit H.264 or anything older is made again.
    #[test]
    fn ac_cast_5_pictures_sent_as_they_are() {
        let as_it_is = |change: &dyn Fn(&mut About), model: &str| {
            let mut a = about();
            change(&mut a);
            as_is(&film("a.mp4"), &a, model).is_some()
        };
        let both = |change: &dyn Fn(&mut About)| (as_it_is(change, OLD), as_it_is(change, NEW));
        let codec = |name: &'static str| move |a: &mut About| a.codec = name.into();
        assert_eq!(both(&|_| {}), (true, true));
        assert_eq!(both(&codec("vp8")), (true, true));
        assert_eq!(both(&codec("hevc")), (false, true));
        assert_eq!(both(&codec("vp9")), (false, true));
        assert_eq!(both(&codec("av1")), (false, false));
        assert_eq!(both(&codec("mpeg4")), (false, false));
        assert_eq!(both(&|a| a.fps = 59.94), (false, true));
        let large = |a: &mut About| (a.width, a.height, a.codec) = (3840, 2160, "hevc".into());
        assert_eq!(both(&large), (false, true));
        assert!(!as_it_is(&large, "Chromecast HD"));
        assert!(as_it_is(&codec("hevc"), "Chromecast HD"));
        assert!(as_it_is(&large, "Google TV Streamer"));
        assert!(as_it_is(&large, "Chromecast Ultra"));
        assert_eq!(
            both(&|a| (a.width, a.height) = (3840, 2160)),
            (false, false)
        );
        assert_eq!(
            both(&|a| (a.width, a.height) = (1080, 1920)),
            (false, false)
        );
        assert_eq!(both(&|a| a.pixels = "yuv420p10le".into()), (false, false));
        assert_eq!(both(&|a| a.turned = true), (false, false));
        assert_eq!(both(&|a| a.stretched = true), (false, false));
        assert_eq!(both(&|a| a.container = "avi".into()), (false, false));
        assert_eq!(both(&|a| a.width = 0), (false, false));
        let turned = Film {
            turns: 1,
            ..film("a.mp4")
        };
        assert_eq!(as_is(&turned, &about(), NEW), None);
    }

    /// AC-CAST-5: the TV starts with the film's first sound: any other choice, a delay, or a sound it doesn't know
    /// means the film is made again.
    #[test]
    fn ac_cast_5_sounds_sent_as_they_are() {
        let sent = |film: &Film, sounds: &[Sound]| {
            let a = About {
                sounds: sounds.to_vec(),
                ..about()
            };
            as_is(film, &a, NEW).is_some()
        };
        let one = film("a.mkv");
        let two = [sound_of(1, "aac", true), sound_of(2, "aac", false)];
        assert!(sent(&one, &two));
        assert!(sent(&one, &[sound_of(1, "flac", false)]));
        assert!(!sent(&one, &[sound_of(1, "ac3", true)]));
        assert!(!sent(&one, &[sound_of(1, "dts", true)]));
        let second = Film {
            sound: Some(2),
            ..one.clone()
        };
        assert!(!sent(&second, &two));
        // (the film asks for its second: which one a TV starts with is anyone's guess)
        let odd = [sound_of(1, "aac", false), sound_of(2, "aac", true)];
        assert!(!sent(&second, &odd) && !sent(&one, &odd));
        let late = Film {
            sound_delay: 0.1,
            ..one.clone()
        };
        assert!(!sent(&late, &two));
        let dub = Film {
            sound: None,
            sound_file: Some("dub.mp3".into()),
            ..one.clone()
        };
        assert!(!sent(&dub, &two));
        let silent = Film { sound: None, ..one };
        assert!(!sent(&silent, &two) && sent(&silent, &[]));
    }

    #[test]
    fn ac_cast_5_each_file_by_its_name() {
        let kind = |path: &str, container: &str| {
            let a = About {
                container: container.into(),
                ..about()
            };
            as_is(&film(path), &a, OLD)
        };
        assert_eq!(kind("a.mov", "mov,mp4,m4a,3gp,3g2,mj2"), Some("video/mp4"));
        assert_eq!(kind("a.mkv", "mkv"), Some("video/x-matroska"));
        assert_eq!(kind("a.WEBM", "mkv"), Some("video/webm"));
        assert_eq!(kind("a.ts", "mpegts"), None);
    }
}
