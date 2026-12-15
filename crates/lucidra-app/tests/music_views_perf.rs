// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-MV-6: the Music page over a 10,000-song library: what making the groups costs (off the UI
//! thread), and a frame of each view as a frame builds it (one `view` and one layout), at the top
//! and scrolled, with every tile on screen holding its cover. Release build, CPU side:
//! `cargo test --release -p lucidra-app --test music_views_perf -- --ignored --nocapture`.
mod common;

use std::time::Instant;

use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_app::library::{Msg, Music};
use lucidra_app::route::Route;
use lucidra_core::music_view::MusicView;
use lucidra_core::settings::Settings;

use common::music;

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_mv_6_views_over_ten_thousand_songs() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let cat = music::catalog(834, 12);
    let t = Instant::now();
    let idx = lucidra_library::albums::MusicIndex::of(&cat);
    eprintln!(
        "groups of {} songs: {} albums, {} artists, {:.1} ms (on a worker thread)",
        cat.songs.len(),
        idx.albums.len(),
        idx.artists.len(),
        t.elapsed().as_secs_f64() * 1e3
    );
    let mut s = State::new(Settings::default());
    s.window_size = Size::new(1280.0, 800.0);
    music::show(&mut s, 834, 12, |_| true);
    let _ = s.update(Message::Go(Route::Music));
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
    let mut worst = 0.0f64;
    for view in [MusicView::Covers, MusicView::Songs, MusicView::Artists] {
        s.settings.library.music_view = view;
        for (label, y) in [("top", 0.0), ("middle", 30_000.0), ("end", 1e9)] {
            let _ = s.update(Message::Library(Msg::MusicPage(Music::Scrolled(y, 640.0))));
            let _ = s.update(Message::Library(Msg::SongsScrolled(y, 640.0)));
            let ms = (0..30).map(|_| frame(&s)).fold(f64::MAX, f64::min);
            worst = worst.max(ms);
            eprintln!("{view:?}, {label}: {ms:.2} ms a frame");
        }
    }
    eprintln!("worst frame {worst:.2} ms (budget 16 ms)");
    assert!(worst < 16.0);
}
