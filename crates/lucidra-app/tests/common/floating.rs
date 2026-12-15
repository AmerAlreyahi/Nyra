// SPDX-License-Identifier: GPL-3.0-or-later
//! The floating player's states the golden and glass tests share: a song playing, a film
//! collapsed into its card, and the entrance run to its end.
use std::path::PathBuf;

use lucidra_app::app::{Message, State};
use lucidra_kit::testing::mock::{self, Scene};

/// A song playing (the design's "Glass Harbour" by Nadia Saleh at 45 %), with its row art.
pub fn song(s: &mut State) {
    use lucidra_app::player::{Msg as P, RowArt, Track};
    use lucidra_player::tags::{Art, Tags};
    let path = PathBuf::from("/music/Low Tide Letters/Glass Harbour.flac");
    let mut t = Track::new(path.clone());
    t.tagged(Tags {
        title: Some("Glass Harbour".into()),
        artist: Some("Nadia Saleh".into()),
        album: Some("Low Tide Letters".into()),
        seconds: Some(248.0),
        year: Some(2025),
        codec: Some("FLAC"),
        bit_depth: Some(24),
        sample_rate: Some(96_000),
        art: Some(Art::Folder("/music/Low Tide Letters/cover.jpg".into())),
        ..Tags::default()
    });
    s.player.queue.add([t]);
    s.player.queue.play(0);
    let _ = s.update(Message::Player(P::Engine(lucidra_player::Event::Started {
        path,
        duration: Some(248.0),
    })));
    s.player.paused = false;
    s.player.position = 112.0;
    let key = "/music/Low Tide Letters/cover.jpg".to_string();
    let row = RowArt {
        row: mock::handle(Scene::Abstract, 80, 80, 24),
        tint: iced::Color::from_rgb(0.2, 0.5, 0.6),
    };
    let stage = mock::handle(Scene::Abstract, 720, 720, 24);
    let _ = s.update(Message::Player(P::Cover(key, Some((row, stage)))));
}

/// A film collapsed into the floating player's card (the design's sunset frame).
pub fn film_in_card(s: &mut State) {
    let v = &mut s.video;
    v.shown = true;
    v.mini = true;
    v.loaded = true;
    v.path = Some(PathBuf::from("/films/The Long Road · S1E3.mkv"));
    v.duration = Some(7112.0);
    v.position = 2530.0;
    v.still = Some(mock::handle(Scene::Sunset, 816, 460, 11));
}

/// The entrances (PANEL, 200 ms) run to their end, as the first frames after them draw.
pub fn settle(s: &mut State) {
    let later = std::time::Instant::now() + std::time::Duration::from_secs(1);
    let _ = s.update(lucidra_app::app::Message::Current(
        lucidra_app::current::Msg::Frame(later),
    ));
}
