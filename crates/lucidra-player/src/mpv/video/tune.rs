// SPDX-License-Identifier: GPL-3.0-or-later
//! What the Player's menus change while a film plays (docs/specs/player-features.md): the picture, the
//! equaliser, where the sound goes, the subtitles' style, a picture saved. All of it queued to mpv.
//! Written for every libmpv a system may have (0.34 on Ubuntu 22.04, 0.42 with the Windows app): a name
//! an old one does not know only leaves that one setting as it was.

use super::*;
use lucidra_core::film::{BANDS, Gains, Look, Speakers, SubStyle};

/// The reply id of a picture being saved (loads count up from 1).
pub(super) const SAVED: u64 = 1 << 63;
/// The observation id of the list of sound outputs.
pub(super) const DEVICES: u64 = 12;

/// mpv's own formulas for its four picture settings, as FFmpeg's `eq`: the software renderer has none.
pub(super) fn software_look(l: &Look) -> String {
    let part = |v: i8| f64::from(v.clamp(-100, 100)) / 100.0;
    format!(
        "@look:lavfi=[eq=brightness={:.2}:contrast={:.2}:saturation={:.2}:gamma={:.3}]",
        part(l.brightness),
        1.0 + part(l.contrast),
        1.0 + part(l.colour),
        8f64.powf(part(l.gamma)),
    )
}

/// The curve as `firequalizer` reads it, lowered by its highest point: nothing in the film gets louder
/// than it was, so nothing is cut off.
pub(super) fn curve(gains: &Gains) -> String {
    let over = gains.iter().copied().max().unwrap_or(0).max(0);
    let points: Vec<String> = (BANDS.iter().zip(gains))
        .map(|(hz, g)| format!("entry({hz},{})", i16::from(*g) - i16::from(over)))
        .collect();
    points.join(";")
}

fn equaliser(gains: &Gains) -> String {
    // (25 ms of delay, made up for by mpv: enough to tell 60 Hz from 170)
    let curve = curve(gains);
    format!("@eq:lavfi=[firequalizer=delay=0.025:gain_entry='{curve}']")
}

/// The speakers as FFmpeg's `pan`, from two sides whatever the film has (`None`: as it has them).
pub(super) fn speakers(s: Speakers) -> Option<&'static str> {
    Some(match s {
        Speakers::Auto => return None,
        Speakers::Mono => "c0=.5*c0+.5*c1|c1=.5*c0+.5*c1",
        Speakers::Left => "c0=c0|c1=c0",
        Speakers::Right => "c0=c1|c1=c1",
        Speakers::Swap => "c0=c1|c1=c0",
    })
}

/// What a film's sound goes through.
#[derive(Default)]
pub(super) struct Sound {
    /// The equaliser's curve as it is heard, and as mpv's `af` says it.
    now: Option<Gains>,
    set: Option<Gains>,
    speakers: Speakers,
    even: bool,
}

impl Sound {
    /// mpv's `af`: quiet made louder first, then the sides, then the curve (the one filter that moves
    /// while it runs). Empty: no filter at all.
    pub(super) fn filters(&self) -> String {
        let even = self.even.then(|| {
            // (loud scenes come down to 70 %, quiet ones up to 8 times louder: speech comes up, silence stays)
            "@even:lavfi=[dynaudnorm=framelen=250:gausssize=15:peak=0.7:maxgain=8]".to_string()
        });
        let sides = speakers(self.speakers)
            .map(|pan| format!("@sides:lavfi=[aformat=channel_layouts=stereo,pan=stereo|{pan}]"));
        let curve = self.set.as_ref().map(equaliser);
        let all: Vec<String> = [even, sides, curve].into_iter().flatten().collect();
        all.join(",")
    }
}

impl Core {
    pub(super) fn look(&self, look: &Look, smooth: bool) {
        self.set_string(c"video-aspect-override", &cstring(look.shape.ratio()));
        // ("auto": only frames that say they are interlaced; an mpv before 0.38 does not know it, and
        // keeps its "no")
        let smooth = if smooth { c"auto" } else { c"no" };
        self.set_string(c"deinterlace", smooth);
        if self.card.load(Ordering::Relaxed) {
            for (name, v) in [
                (c"brightness", look.brightness),
                (c"contrast", look.contrast),
                (c"saturation", look.colour),
                (c"gamma", look.gamma),
            ] {
                self.set_double(name, f64::from(v.clamp(-100, 100)));
            }
        } else {
            let filter = match look.plain() {
                true => String::new(),
                false => software_look(look),
            };
            self.set_string(c"vf", &cstring(&filter));
        }
    }

    /// `None`: off. A curve that only moves is moved in the running filter (setting `af` again makes a gap
    /// in the sound at every step of a drag).
    pub(super) fn equalise(&self, gains: Option<Gains>) {
        let mut s = self.shared();
        let moved = s.sound.now.is_some() && gains.is_some();
        s.sound.now = gains;
        if let (true, Some(g)) = (moved, &gains) {
            self.command(&[c"af-command", c"eq", c"gain_entry", &cstring(&curve(g))]);
        } else {
            self.filter_sound(&mut s.sound);
        }
    }

    pub(super) fn speakers(&self, to: Speakers) {
        let mut s = self.shared();
        s.sound.speakers = to;
        self.filter_sound(&mut s.sound);
    }

    pub(super) fn even_sound(&self, on: bool) {
        let mut s = self.shared();
        s.sound.even = on;
        self.filter_sound(&mut s.sound);
    }

    /// mpv's `af` from all of it, the curve as it is heard now.
    fn filter_sound(&self, sound: &mut Sound) {
        sound.set = sound.now;
        self.set_string(c"af", &cstring(&sound.filters()));
    }

    /// mpv is about to make its sound filters again (a film, a track): from the curve as it is now.
    pub(super) fn equalise_again(&self) {
        let mut s = self.shared();
        if s.sound.now != s.sound.set {
            self.filter_sound(&mut s.sound);
        }
    }

    pub(super) fn subtitle_style(&self, style: &SubStyle) {
        let [r, g, b] = style.colour.rgb();
        self.set_string(c"sub-color", &cstring(&format!("#{r:02X}{g:02X}{b:02X}")));
        // (the box: mpv before 0.38 draws one whenever its colour can be seen)
        let (border, back) = match style.boxed {
            true => (c"background-box", c"#99000000"),
            false => (c"outline-and-shadow", c"#00000000"),
        };
        self.set_string(c"sub-border-style", border);
        self.set_string(c"sub-back-color", back);
        self.set_string(c"sub-align-y", if style.top { c"top" } else { c"bottom" });
        // (the second subtitle takes the other end)
        let other = if style.top { c"100" } else { c"0" };
        self.set_string(c"secondary-sub-pos", other);
    }

    pub(super) fn save_picture(&self, to: &Path) {
        self.shared().saving = Some(to.to_path_buf());
        // (the film's own frame, whole, without subtitles, as VLC's)
        self.command_with(SAVED, &[c"screenshot-to-file", &path_c(to), c"video"]);
    }

    /// The answer to [`Core::save_picture`].
    pub(super) fn picture_saved(&self, error: c_int, on_event: &dyn Fn(VideoEvent)) {
        let Some(path) = self.shared().saving.take() else {
            return;
        };
        on_event(VideoEvent::PictureSaved(match error < 0 {
            true => Err(self.error_text(error)),
            false => Ok((path, self.frames.turns())),
        }));
    }

    /// The sound outputs, now and whenever one comes or goes ([`VideoEvent::Devices`]).
    pub(super) fn watch_devices(&self) {
        // SAFETY: a live handle, a valid name.
        unsafe {
            (self.lib.observe_property)(
                self.handle,
                DEVICES,
                c"audio-device-list".as_ptr(),
                ffi::FORMAT_NODE,
            )
        };
    }
}

/// mpv's `audio-device-list`: each output's name for mpv and its name for people, without mpv's "auto".
///
/// # Safety
/// `node` must be a node mpv handed over (valid during this call).
pub(in crate::mpv) unsafe fn devices(node: &ffi::mpv_node) -> Vec<(String, String)> {
    // SAFETY: forwarded: every node read here is part of `node`.
    unsafe {
        ffi::node_items(node)
            .iter()
            .filter_map(|d| {
                let of = |k: &CStr| ffi::node_get(d, k).and_then(|n| ffi::node_str(n));
                let name = of(c"name").filter(|n| n != "auto")?;
                let words = of(c"description").filter(|w| !w.trim().is_empty());
                Some((name.clone(), words.unwrap_or(name)))
            })
            .collect()
    }
}
