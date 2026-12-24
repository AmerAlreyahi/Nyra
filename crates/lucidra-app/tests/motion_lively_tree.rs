// SPDX-License-Identifier: GPL-3.0-or-later
//! Review R2 (motion-lively part B): a layer over the window that comes and goes (the old frame of a theme change,
//! the drop target) must not change the shape of the widget tree, or every widget's state (a
//! scrolled Settings, the focus) would be reset on each theme change and file drag.
use std::time::{Duration, Instant};

use iced::Size;
use iced::advanced::widget::Tree;
use lucidra_app::app::{Message, State};
use lucidra_core::scale::InterfaceSize;
use lucidra_core::settings::{Settings, ThemeMode};

mod common;
use common::{catalog, gpu};

/// The tree's spine: each node's tag and child count, down the first children. A layer added over
/// the window (a `stack![window, layer]`) puts one more node in it, and so moves every widget's
/// place in the tree; what is in a layer is meant to differ.
fn tree(s: &State) -> Vec<(String, usize)> {
    let view = lucidra_app::view::view(s);
    let mut at = &Tree::new(&view);
    let mut spine = vec![];
    loop {
        spine.push((format!("{:?}", at.tag), at.children.len()));
        match at.children.first() {
            Some(c) => at = c,
            None => return spine,
        }
    }
}

fn settled() -> State {
    gpu();
    let mut s = State::new(Settings::default());
    s.apply();
    s.window_size = Size::new(1280.0, 800.0);
    s.library.show(catalog(50));
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
    s
}

/// A theme change (the old frame) and a file held over the window keep the tree's shape, with a dialog
/// open (its Settings page is what would lose its scroll).
#[test]
fn ac_ml_8_the_old_frame_and_the_drop_target_keep_the_widget_tree() {
    let mut s = settled();
    let rest = tree(&s);
    let _ = s.update(Message::Opened(iced::window::Id::unique()));
    let _ = s.update(Message::Mode(match s.theme().light {
        true => ThemeMode::Dark,
        false => ThemeMode::Light,
    }));
    let ticket = s.look_fade.pending().expect("the old frame is asked for");
    let shot = lucidra_app::look_fade::Shot::new(1, 1, vec![255u8; 4].into(), 1.0);
    let _ = s.update(Message::LookShot(ticket, shot, s.now));
    assert!(s.animating(), "the old frame is fading");
    assert_eq!(tree(&s), rest, "the old frame changes the tree");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(3)));
    assert_eq!(tree(&s), rest, "the gone old frame changes the tree");
    let _ = s.update(Message::InterfaceSize(InterfaceSize::Percent(125)));
    let _ = s.update(Message::DropOver(Some(
        lucidra_platform::dropped::Held::Files("/p/beach.jpg".into(), 1),
    )));
    let _ = s.update(Message::Tick(s.now + Duration::from_millis(60)));
    assert_eq!(tree(&s), rest, "the drop target changes the tree");
    let _ = s.update(Message::DropOver(None));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(3)));
    assert_eq!(tree(&s), rest, "the gone drop target changes the tree");
}

/// AC-ML-5: the floating player coming, leaving as a copy and gone keeps the pages' place in the
/// tree (a layer that came and went would reset the page's scroll), and so does the song stage
/// folding into the pill.
#[test]
fn ac_ml_5_the_floating_player_and_the_folding_stage_keep_the_widget_tree() {
    use lucidra_app::player::Track;
    gpu();
    let mut s = State::new(Settings::default());
    s.apply();
    s.window_size = Size::new(1280.0, 800.0);
    s.library.show(catalog(50));
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
    let rest = tree(&s);
    s.player.queue.add([Track::new("/music/a.flac".into())]);
    s.player.queue.set_current(0);
    let _ = s.update(Message::Tick(Instant::now()));
    assert!(s.animating(), "the widget rises in");
    assert_eq!(tree(&s), rest, "the widget coming changes the tree");
    // (the springs start on the wall clock: a tick well past them settles, no sleeping)
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
    assert!(!s.animating(), "at rest");
    assert_eq!(tree(&s), rest, "the widget at rest changes the tree");
    let _ = s.update(Message::Current(lucidra_app::current::Msg::Press(
        lucidra_kit::float_player::Press::Stop,
    )));
    assert!(s.animating(), "it leaves as a copy");
    assert_eq!(tree(&s), rest, "the leaving copy changes the tree");
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
    assert_eq!(tree(&s), rest, "the gone widget changes the tree");
    // the stage opens and folds: the library keeps its place under the copy
    s.settings.player.stopped = false;
    let _ = s.update(Message::Current(lucidra_app::current::Msg::Toggle));
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
    let _ = s.update(Message::Current(lucidra_app::current::Msg::Collapse));
    assert!(s.animating(), "the stage folds");
    let folding = tree(&s);
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
    assert_eq!(
        tree(&s),
        folding,
        "the folded stage's copy going changes the tree"
    );
}
