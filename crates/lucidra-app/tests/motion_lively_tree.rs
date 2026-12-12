// SPDX-License-Identifier: GPL-3.0-or-later
//! Review R2 (motion-lively part B): a layer over the window that comes and goes (the theme veil,
//! the drop target) must not change the shape of the widget tree, or every widget's state (a
//! scrolled Settings, the focus) would be reset on each theme change and file drag.
use std::time::{Duration, Instant};

use iced::advanced::widget::Tree;
use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_core::scale::InterfaceSize;
use lucidra_core::settings::Settings;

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

/// A theme change (the veil) and a file held over the window keep the tree's shape, with a dialog
/// open (its Settings page is what would lose its scroll).
#[test]
fn ac_ml_8_the_theme_veil_and_the_drop_target_keep_the_widget_tree() {
    let mut s = settled();
    let rest = tree(&s);
    let _ = s.update(Message::InterfaceSize(InterfaceSize::Percent(125)));
    assert!(s.animating(), "the veil is fading");
    assert_eq!(tree(&s), rest, "the veil changes the tree");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(3)));
    assert_eq!(tree(&s), rest, "the settled veil changes the tree");
    let _ = s.update(Message::DropOver(true));
    let _ = s.update(Message::Tick(s.now + Duration::from_millis(60)));
    assert_eq!(tree(&s), rest, "the drop target changes the tree");
    let _ = s.update(Message::DropOver(false));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(3)));
    assert_eq!(tree(&s), rest, "the gone drop target changes the tree");
}
