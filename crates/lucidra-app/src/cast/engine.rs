// SPDX-License-Identifier: GPL-3.0-or-later
//! The engine in the Player's place while its film is on a TV: what moves the film goes there; what chooses its
//! tracks and looks stays with the one here, which holds the film still and says what it has.
use std::path::Path;
use std::sync::{Arc, Mutex};

use lucidra_core::film::{Gains, Look, Speakers, SubStyle};
use lucidra_player::disc::{Key, Pick};
use lucidra_player::video::{Frames, VideoEngine};
use lucidra_player::video_view::View;

use super::{Order, Show};

pub struct OnTv {
    here: Arc<dyn VideoEngine>,
    /// Behind a lock for the sake of its sender alone; no order waits.
    show: Mutex<Show>,
}

impl OnTv {
    pub fn new(here: Arc<dyn VideoEngine>, show: Show) -> OnTv {
        OnTv {
            here,
            show: Mutex::new(show),
        }
    }

    /// The one the film plays on again when it leaves the TV.
    pub fn here(&self) -> Arc<dyn VideoEngine> {
        self.here.clone()
    }

    pub fn order(&self, order: Order) {
        let show = self.show.lock().unwrap_or_else(|e| e.into_inner());
        show.order(order);
    }
}

impl VideoEngine for OnTv {
    fn load_part(&self, path: &Path, pick: Pick, start: f64, paused: bool) {
        self.order(Order::Opening { at: start, paused });
        self.here.load_part(path, pick, start, true);
    }
    fn set_paused(&self, paused: bool) {
        self.order(Order::Pause(paused));
    }
    fn seek(&self, secs: f64, exact: bool) {
        self.order(Order::Seek(secs, exact));
    }
    /// A TV has no step by one picture: it stops there.
    fn frame_step(&self, _forward: bool) {
        self.order(Order::Pause(true));
    }
    fn set_speed(&self, speed: f64) {
        self.order(Order::Speed(speed));
        self.here.set_speed(speed);
    }
    fn set_ab_loop(&self, a: Option<f64>, b: Option<f64>) {
        self.order(Order::Part(a.zip(b)));
    }
    fn set_loop_file(&self, on: bool) {
        self.order(Order::Again(on));
    }
    fn set_volume(&self, percent: u8) {
        self.order(Order::Volume(percent));
    }
    fn set_muted(&self, muted: bool) {
        self.order(Order::Mute(muted));
    }

    fn disc_key(&self, key: Key) {
        self.here.disc_key(key);
    }
    fn set_audio(&self, id: Option<i64>) {
        self.here.set_audio(id);
    }
    fn set_subtitle(&self, id: Option<i64>) {
        self.here.set_subtitle(id);
    }
    fn add_subtitle(&self, path: &Path) {
        self.here.add_subtitle(path);
    }
    fn add_sound(&self, path: &Path) {
        self.here.add_sound(path);
    }
    fn set_speakers(&self, to: Speakers) {
        self.here.set_speakers(to);
    }
    fn set_even_sound(&self, on: bool) {
        self.here.set_even_sound(on);
    }
    fn set_hwdec(&self, on: bool) {
        self.here.set_hwdec(on);
    }
    fn set_subtitle_position(&self, percent: u32) {
        self.here.set_subtitle_position(percent);
    }
    fn set_subtitle_delay(&self, secs: f64) {
        self.here.set_subtitle_delay(secs);
    }
    fn set_subtitle_scale(&self, scale: f64) {
        self.here.set_subtitle_scale(scale);
    }
    fn set_second_subtitle(&self, id: Option<i64>) {
        self.here.set_second_subtitle(id);
    }
    fn set_subtitle_style(&self, style: &SubStyle) {
        self.here.set_subtitle_style(style);
    }
    fn set_look(&self, look: &Look, smooth: bool) {
        self.here.set_look(look, smooth);
    }
    fn set_equaliser(&self, gains: Option<Gains>) {
        self.here.set_equaliser(gains);
    }
    fn set_audio_delay(&self, secs: f64) {
        self.here.set_audio_delay(secs);
    }
    fn set_audio_device(&self, name: &str) {
        self.here.set_audio_device(name);
    }
    fn watch_devices(&self) {
        self.here.watch_devices();
    }
    fn save_picture(&self, to: &Path) {
        self.here.save_picture(to);
    }
    fn record(&self, to: &Path) {
        self.here.record(to);
    }
    fn record_stop(&self) {
        self.here.record_stop();
    }
    fn set_view(&self, view: View) {
        self.here.set_view(view);
    }
    fn want_position(&self, wanted: bool) {
        self.here.want_position(wanted);
    }
    fn stop(&self) {
        self.here.stop();
    }
    fn frames(&self) -> Arc<Frames> {
        self.here.frames()
    }
}
