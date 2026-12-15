// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Instant;

use lucidra_core::settings::Settings;

use super::*;

/// AC-ML-5 HERO (review): the first frame after a viewer, player or stage opens already draws
/// it (fully opaque, a little smaller), never an empty window.
#[test]
fn ac_ml_5_the_first_frame_after_opening_draws_the_page() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let t0 = Instant::now();
    let mut s = State::new(Settings::default());
    s.fades.hero = lucidra_kit::fade::Fader::new(lucidra_kit::motion::HERO, false, t0);
    let _ = s.fades.hero.set(true, t0);
    let (alpha, shift) = hero_look(&s);
    assert!(s.fades.hero.moving(), "it is growing");
    assert_eq!(alpha, 1.0, "drawn at once");
    assert!(
        shift.scale < 1.0 && shift.scale > 0.0,
        "a little smaller: {}",
        shift.scale
    );
    assert!(
        crate::fades::layer(alpha, shift, || -> Element<'_, Message> {
            Space::new().into()
        })
        .is_some(),
        "a layer, not an empty slot"
    );
}

/// AC-SHUF-1: the Up next list draws the rows in the order they play with shuffle on (the songs'
/// titles, top to bottom), and in list order with it off.
#[test]
fn ac_shuf_1_the_up_next_list_shows_the_play_order() {
    const NAMES: [&str; 9] = [
        "Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel", "India",
    ];
    let s = crate::i18n::s();
    let mut pl = crate::player::Player::default();
    pl.queue.seed(5);
    pl.queue.add(
        NAMES
            .iter()
            .map(|n| crate::player::Track::new(format!("/m/{n}.flac").into())),
    );
    pl.queue.play(2);
    // the titles drawn, top to bottom
    let drawn = |pl: &crate::player::Player| -> Vec<String> {
        let size = iced::Size::new(420.0, 900.0);
        let view = player::queue_in_panel(pl, 900.0, Instant::now(), s);
        let mut at = lucidra_kit::testing::shot::texts_at(view, size);
        at.retain(|(_, t)| NAMES.contains(&t.as_str()));
        at.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
        at.into_iter().map(|(_, t)| t).collect()
    };
    assert_eq!(drawn(&pl), NAMES, "off: the list");
    pl.queue.set_shuffle(true);
    let want: Vec<String> = pl.queue.row_items().map(|t| t.title.clone()).collect();
    assert_eq!(want[0], "Charlie", "the playing song leads");
    assert_ne!(want, NAMES[2..], "shuffled");
    assert_eq!(drawn(&pl), want);
}
