// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-ML-7 / AC-ML-5 LIST timing: the song stage with the Up next panel open over a 10,000-song
//! queue (only the visible rows are built), as a frame builds it: one `view` and one layout, at
//! rest and with the rows gliding after a removal. Release build, CPU side:
//! `cargo test --release -p lucidra-app --test queue_perf -- --ignored --nocapture`.
use std::time::Instant;

use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_app::player::Track;
use lucidra_core::settings::Settings;

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_ml_7_a_frame_of_a_ten_thousand_song_queue() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut settings = Settings::default();
    settings.player.panel = true;
    let mut s = State::new(settings);
    s.window_size = Size::new(1280.0, 800.0);
    s.player
        .queue
        .add((0..10_000).map(|i| Track::new(format!("/m/t{i}.flac").into())));
    s.player.queue.set_current(5_000);
    s.current.expanded = true;
    let _ = s.update(Message::Tick(Instant::now()));
    assert!(s.song_expanded() && s.expanded(), "the stage is up");
    s.settings.player.panel = true;
    let _ = s.update(Message::Tick(Instant::now()));
    let mut r = lucidra_kit::testing::shot::renderer();
    let mut frame = |s: &State| -> f64 {
        let t = Instant::now();
        let view = lucidra_app::view::view(s);
        let _ = iced_runtime::user_interface::UserInterface::build(
            view,
            s.window_size,
            iced_runtime::user_interface::Cache::default(),
            &mut r,
        );
        t.elapsed().as_secs_f64() * 1e3
    };
    fn nodes(t: &iced::advanced::widget::Tree) -> usize {
        1 + t.children.iter().map(nodes).sum::<usize>()
    }
    let n = nodes(&iced::advanced::widget::Tree::new(lucidra_app::view::view(
        &s,
    )));
    eprintln!("{n} widgets in the frame");
    let mut best = |s: &State| (0..30).map(|_| frame(s)).fold(f64::MAX, f64::min);
    let rest = best(&s);
    // a row removed: the rows glide for a while
    s.player.focus = Some(5_000);
    let _ = s.update(Message::Player(lucidra_app::player::Msg::Key(
        lucidra_app::player::Key::Remove,
    )));
    let moving = best(&s);
    eprintln!("10k queue frame (view + layout): rest {rest:.2} ms, gliding {moving:.2} ms");
    assert!(rest < 16.0 && moving < 16.0, "{rest} {moving}");
}
