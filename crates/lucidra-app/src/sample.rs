// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings › Player without a film (docs/specs/player-features.md AC-PF-13): a few seconds of the sea to hear
//! the equaliser with, and the sound outputs there are. The sea is made here (noise that swells): no file to
//! ship, nobody's recording. It plays through the film engine, so it is what a film will sound like, and
//! ends with the page.
use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use lucidra_core::film::Equaliser;
use lucidra_player::mpv::{self, video::VideoMpv};
use lucidra_player::{VideoEngine, VideoEvent, VideoOptions};

use crate::app::{Message, Modal, SettingsPage, State};

#[derive(Debug, Clone)]
pub enum Msg {
    /// Play, or stop.
    Toggle,
    /// It plays (`None`: it could not) for the press numbered so.
    Started(u64, Option<Playing>),
    Outputs(Vec<(String, String)>),
}

/// The engine that plays it; dropping it stops the sound and removes its file.
#[derive(Clone)]
pub struct Playing(Arc<dyn VideoEngine>, #[allow(dead_code)] Arc<Gone>);

impl std::fmt::Debug for Playing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Playing")
    }
}

struct Gone(PathBuf);

impl Drop for Gone {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A sound output, as Settings lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub name: String,
    pub words: String,
}

impl std::fmt::Display for Output {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.words)
    }
}

#[derive(Default)]
pub struct Sample {
    /// What the page's dropdown lists: the computer's own choice, then the outputs there are.
    pub outputs: Vec<Output>,
    /// The last press; an engine that comes for an older one is dropped.
    press: u64,
    /// Asked for (the engine may still be on its way).
    pub on: bool,
    playing: Option<Playing>,
    /// What the engine was told last: the equaliser, the output, the volume and mute.
    told: Option<Told>,
    /// The outputs were asked for since the page opened.
    asked: bool,
}

type Told = (Equaliser, String, u8, bool);

fn told(s: &State) -> Told {
    let (v, p) = (&s.settings.video, &s.settings.player);
    (
        v.equaliser,
        v.audio_device.clone(),
        p.film_volume(),
        p.muted,
    )
}

impl State {
    fn on_player_page(&self) -> bool {
        self.modal == Modal::Settings(SettingsPage::Player)
    }

    pub(crate) fn sample_msg(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Toggle if self.sample.on => self.sample.stop(),
            Msg::Toggle => {
                self.sample.on = true;
                self.sample.press += 1;
                // (one sound at a time)
                self.player.pause_now();
                let film = match self.video.playing() {
                    true => self.video_msg(crate::video::Msg::PlayPause),
                    false => Task::none(),
                };
                let press = self.sample.press;
                self.sample.told = Some(told(self));
                let mut options = crate::video::options(&self.settings);
                options.card = false;
                let eq = self.settings.video.equaliser;
                let play = Task::perform(
                    crate::jobs::blocking("lucidra-sample", move || start(&options, eq)),
                    move |p| Message::Sample(Msg::Started(press, p.flatten())),
                );
                return Task::batch([film, play]);
            }
            Msg::Started(press, playing) => {
                if press == self.sample.press && self.sample.on {
                    self.sample.on = playing.is_some();
                    self.sample.playing = playing;
                }
            }
            Msg::Outputs(list) => self.video.outputs = list,
        }
        Task::none()
    }

    /// After every message: the sample follows the settings and ends with the page; the page's list of
    /// outputs is read once when it opens.
    pub(crate) fn follow_sample(&mut self) -> Task<Message> {
        if !self.on_player_page() {
            self.sample.asked = false;
            if self.sample.on {
                self.sample.stop();
            }
            return Task::none();
        }
        let own = (String::new(), crate::i18n::s().p_out_system.to_string());
        self.sample.outputs = std::iter::once(&own)
            .chain(&self.video.outputs)
            .map(|(name, words)| Output {
                name: name.clone(),
                words: words.clone(),
            })
            .collect();
        if self.sample.on {
            let now = told(self);
            if let (Some(p), true) = (
                &self.sample.playing,
                self.sample.told.as_ref() != Some(&now),
            ) {
                let (eq, output, volume, muted) = &now;
                p.0.set_equaliser(eq.on.then(|| eq.gains()));
                p.0.set_volume(*volume);
                p.0.set_muted(*muted);
                if self.sample.told.as_ref().is_none_or(|t| t.1 != *output) {
                    p.0.set_audio_device(output);
                }
                self.sample.told = Some(now);
            }
        }
        // (a real run only: tests and goldens touch no sound card)
        if self.sample.asked || !self.real_run() {
            return Task::none();
        }
        self.sample.asked = true;
        Task::perform(
            crate::jobs::blocking("lucidra-outputs", mpv::outputs),
            |list| Message::Sample(Msg::Outputs(list.unwrap_or_default())),
        )
    }
}

impl Sample {
    fn stop(&mut self) {
        self.on = false;
        self.press += 1;
        self.playing = None;
        self.told = None;
    }
}

/// Blocking: writes the sound and starts it, over and over.
fn start(options: &VideoOptions, eq: Equaliser) -> Option<Playing> {
    // (Nyra's own folder, not the shared temporary one, and never through a file somebody put there)
    let dir = lucidra_core::paths::cache_dir()?;
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join(format!("sea-{}.wav", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let mut to = std::fs::File::create_new(&file).ok()?;
    std::io::Write::write_all(&mut to, &sea()).ok()?;
    drop(to);
    let gone = Arc::new(Gone(file.clone()));
    let engine = VideoMpv::new(options, |_: VideoEvent| {}).ok()?;
    engine.set_equaliser(eq.on.then(|| eq.gains()));
    engine.set_loop_file(true);
    engine.load(&file, 0.0, false);
    Some(Playing(Arc::new(engine), gone))
}

const RATE: u32 = 44_100;
/// Two waves of the sea, one after the other.
const WAVE: u32 = 6;

/// Waves coming in, as a WAV file: soft noise, deeper between the waves and brighter as they break.
pub fn sea() -> Vec<u8> {
    let n = RATE * WAVE * 2;
    let mut out = Vec::with_capacity(44 + n as usize * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + n * 2).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    // PCM, one channel
    out.extend_from_slice(&[1, 0, 1, 0]);
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    // two bytes a sample, sixteen bits
    out.extend_from_slice(&[2, 0, 16, 0]);
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(n * 2).to_le_bytes());
    let mut seed = 0x2545_f491u32;
    let (mut deep, mut soft) = (0.0f32, 0.0f32);
    for i in 0..n {
        // xorshift: noise that is the same every time
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
        deep += (noise - deep) * 0.02;
        soft += (noise - soft) * 0.35;
        // 0 where one wave ends and the next begins (so the end meets the start), 1 as it breaks
        let t = (i % (RATE * WAVE)) as f32 / (RATE * WAVE) as f32;
        let swell = (std::f32::consts::PI * t.powf(0.7)).sin().max(0.0);
        let v = deep * (0.9 + 1.6 * swell) + soft * 0.28 * swell * swell;
        out.extend_from_slice(&((v.clamp(-0.95, 0.95) * f32::from(i16::MAX)) as i16).to_le_bytes());
    }
    out
}

#[cfg(test)]
#[path = "sample_tests.rs"]
mod tests;
