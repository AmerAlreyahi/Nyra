// SPDX-License-Identifier: GPL-3.0-or-later
//! Sidebar G2 in the real window (owner 2026-12-15): which groups and rows show, the fold and its
//! memory. Criteria `AC-SB-n` are in `docs/specs/sidebar-g2.md`.
use std::time::{Duration, Instant};

use iced::advanced::{mouse, renderer};
use iced::{Color, Size};
use iced_runtime::user_interface::{Cache, UserInterface};
use lucidra_app::app::{Group, Message, State};
use lucidra_core::settings::Settings;
use lucidra_kit::testing::shot;

mod common;

fn texts(s: &State) -> Vec<String> {
    shot::texts(lucidra_app::view::view(s))
}

/// AC-SB-2: today the app shows Your media (Timeline, Music, Videos) and Collections (Favorites,
/// Folders); Albums, Smart albums and Tidy up stay hidden, and a group with no row has no title.
#[test]
fn ac_sb_2_the_hidden_pages_stay_hidden_and_empty_groups_are_not_drawn() {
    let t = texts(&State::new(Settings::default()));
    for shown in [
        "YOUR MEDIA",
        "COLLECTIONS",
        "Timeline",
        "Music",
        "Videos",
        "Favorites",
        "Folders",
    ] {
        assert!(t.iter().any(|x| x == shown), "{shown}: {t:?}");
    }
    for hidden in [
        "SMART ALBUMS",
        "TIDY UP",
        "Albums",
        "Ultrawide",
        "Duplicates",
        "Wallpapers",
    ] {
        assert!(!t.iter().any(|x| x == hidden), "{hidden}: {t:?}");
    }
    // the old "LIBRARY / MEDIA" lists are gone
    assert!(!t.iter().any(|x| x == "LIBRARY"), "{t:?}");
}

/// AC-SB-3: a folded group shows no rows, and the fold is remembered in the settings.
#[test]
fn ac_sb_3_the_fold_hides_the_rows_and_is_remembered() {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::ToggleGroup(Group::Collections));
    let t = texts(&s);
    assert!(t.iter().any(|x| x == "COLLECTIONS"), "{t:?}");
    assert!(
        !t.iter().any(|x| x == "Favorites" || x == "Folders"),
        "{t:?}"
    );
    assert_eq!(s.settings.sidebar.closed_groups, ["collections"]);
    // a new session reads it back
    let again = State::new(s.settings.clone());
    assert!(!again.group_open(Group::Collections));
    assert!(again.group_open(Group::YourMedia));
}

/// AC-SB-1 (AR strings): the top row says Collapse; in Arabic its own word, and the titles too.
#[test]
fn ac_sb_1_the_collapse_row_and_the_titles_have_arabic_strings() {
    let en = texts(&State::new(Settings::default()));
    assert!(en.iter().any(|x| x == "Collapse"), "{en:?}");
    let mut ar = Settings::default();
    ar.appearance.language = "ar".into();
    let ar = State::new(ar);
    ar.apply();
    // (Arabic text carries a leading right-to-left mark)
    let t: Vec<String> = texts(&ar)
        .iter()
        .map(|x| x.trim_start_matches('\u{200f}').to_string())
        .collect();
    assert!(t.iter().any(|x| x == "طي"), "{t:?}");
    assert!(t.iter().any(|x| x == "وسائطك"), "{t:?}");
}

/// AC-SB-9 (the app): the row's word does not change under the fade: "Collapse" while it moves
/// either way, "Expand" (the rail's tooltip) only once the rail is at rest.
#[test]
fn ac_sb_9_the_toggle_keeps_its_word_while_it_moves() {
    common::gpu();
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::ToggleSidebar);
    let t = texts(&s);
    assert!(t.iter().any(|x| x == "Collapse"), "{t:?}");
    assert!(!t.iter().any(|x| x == "Expand"), "{t:?}");
}

/// AC-SB-8, the cost: one whole-window frame while the sidebar moves (a new width each frame, so
/// nothing is remembered from the last), release:
/// `cargo test --release -p lucidra-app --test sidebar_g2 -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_sb_8_the_cost_of_a_moving_frame() {
    common::gpu();
    let size = Size::new(1280.0, 800.0);
    let mut s = State::new(Settings::default());
    s.window_size = size;
    s.library.show(common::catalog(300));
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
    let mut r = shot::renderer();
    let style = renderer::Style {
        text_color: Color::WHITE,
    };
    let mut times = Vec::new();
    for _ in 0..40 {
        common::gpu();
        let _ = s.update(Message::ToggleSidebar);
        let start = s.now;
        for ms in (8..200).step_by(8) {
            common::gpu();
            s.now = start + Duration::from_millis(ms);
            let t = Instant::now();
            let mut ui =
                UserInterface::build(lucidra_app::view::view(&s), size, Cache::default(), &mut r);
            ui.draw(
                &mut r,
                &iced::Theme::Dark,
                &style,
                mouse::Cursor::Unavailable,
            );
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let _ = s.update(Message::Tick(start + Duration::from_secs(2)));
    }
    times.sort_by(f64::total_cmp);
    println!(
        "PERF sidebar mid-motion whole frame, ms: best {:.3} median {:.3} p95 {:.3} ({} frames)",
        times[0],
        times[times.len() / 2],
        times[times.len() * 95 / 100],
        times.len()
    );
}
