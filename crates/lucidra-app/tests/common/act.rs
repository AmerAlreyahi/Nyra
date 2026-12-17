// SPDX-License-Identifier: GPL-3.0-or-later
//! What the ACT tests and goldens share: a window with a library, a constructed indexing run, and
//! the places of texts in the drawn view.
#![allow(dead_code)]
use std::time::{Duration, Instant};

use iced::{Rectangle, Size};
use lucidra_app::activity::notices::{Action, Key, New, Severity, What};
use lucidra_app::activity::{Indexing, Run, Stage, StageKind, StageState};
use lucidra_app::app::{Message, State};
use lucidra_core::settings::Settings;
use lucidra_kit::testing::shot;

/// The window's rim as the layout draws it (none on macOS), and the body's top in window px.
pub const RIM: f32 = lucidra_app::view::FRAME_RIM;
pub const TOP: f32 = RIM + 48.0;

pub const SIZE: Size = Size::new(1280.0, 800.0);

pub fn state(rtl: bool, size: Size) -> State {
    state_in(rtl, size, true)
}

/// `maximised` false: the window's 1 px rim is there (the boards' 281 / 1267 numbers).
pub fn state_in(rtl: bool, size: Size, maximised: bool) -> State {
    super::gpu();
    let mut settings = Settings::default();
    settings.window.maximized = maximised;
    settings.appearance.language = if rtl { "ar" } else { "en" }.into();
    let mut s = State::new(settings);
    s.window_size = size;
    super::goldens::fill(&mut s, super::catalog(60), false);
    let _ = lucidra_app::view::view(&s); // applies the language and direction
    s
}

/// A run in progress at `share`, with Files 100 %, Thumbnails, Categories, Faces (the board's).
pub fn run(share: f32, run: Run) -> Indexing {
    let mut i = Indexing::new(Instant::now());
    let stage = |kind, share: f32, state| Stage {
        kind,
        done: (share * 3470.0) as u64,
        total: 3470,
        share,
        state,
    };
    i.stages = vec![
        stage(StageKind::Files, 1.0, StageState::Done),
        stage(StageKind::Thumbnails, 0.84, StageState::Working),
        stage(StageKind::Categories, 0.41, StageState::Working),
        stage(StageKind::Faces, 0.12, StageState::Working),
    ];
    i.folders = (2, 3);
    i.share = share;
    i.run = run;
    i.eta = Some(Duration::from_secs(18 * 60));
    i
}

pub fn set_run(s: &mut State, i: Indexing) {
    s.index_share.set([i.share], s.now);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(3)));
    s.activity.indexing = Some(i);
}

/// Lets every motion finish (an update stamps the real clock: the settled time is after it).
pub fn settle(s: &mut State) {
    let _ = s.update(Message::Tick(
        s.now.max(Instant::now()) + Duration::from_secs(5),
    ));
}

/// A text that is exactly `word` (the first one found, in the order the view draws).
pub fn exact_rect(s: &State, word: &str) -> Option<Rectangle> {
    shot::texts_at(lucidra_app::view::view(s), s.window_size)
        .into_iter()
        .find(|(_, t)| t == word)
        .map(|(r, _)| r)
}

pub fn text_rect(s: &State, word: &str) -> Option<Rectangle> {
    shot::texts_at(lucidra_app::view::view(s), s.window_size)
        .into_iter()
        .find(|(_, t)| t.contains(word))
        .map(|(r, _)| r)
}

/// An open Error notice (indexing stopped, 1,426 files already done).
pub fn error(s: &mut State) {
    s.notify(New {
        what: What::IndexingStopped { done: 1426 },
        severity: Severity::Error,
        key: Some(Key::Indexing),
        action: Some(Action::TryAgain),
        paths: vec![],
    });
}
