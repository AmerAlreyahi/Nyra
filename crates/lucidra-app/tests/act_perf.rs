// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-ACT-8 timing (docs/specs/activity-and-storage.md "Budgets"): what opening the Activity and
//! Storage cards adds to a frame with a 100,000-item library, and what a progress event costs the
//! model. CPU side only (view build + layout + draw on the tiny-skia renderer): the GPU frame is
//! the owner's manual test. A measurement, not a gate:
//! `cargo test --release -p lucidra-app --test act_perf -- --ignored --nocapture`.
mod common;

use std::time::{Duration, Instant};

use lucidra_app::activity::{Card, Msg};
use lucidra_app::app::{Message, State};
use lucidra_kit::testing::{Direction, ThemeId};
use lucidra_library::Progress;

use common::act::{SIZE, state_in};

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

fn frame(s: &State) -> Duration {
    let t = Instant::now();
    let _ = lucidra_kit::testing::render_rgba(
        || lucidra_app::view::view(s),
        SIZE,
        1.0,
        ThemeId::Sapphire,
        Direction::Ltr,
    );
    t.elapsed()
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_act_8d_opening_a_card_costs_one_frame() {
    let mut s = state_in(false, SIZE, false);
    s.library.show(common::catalog(100_000));
    let rest = median((0..15).map(|_| frame(&s)).collect());
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
    let activity = median((0..15).map(|_| frame(&s)).collect());
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Storage)));
    let storage = median((0..15).map(|_| frame(&s)).collect());
    eprintln!(
        "PERF act frame (100k, CPU render): rest {rest:?}, Activity open {activity:?} (+{:?}), Storage open {storage:?} (+{:?})",
        activity.saturating_sub(rest),
        storage.saturating_sub(rest)
    );
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_act_8b_a_progress_event_is_cheap() {
    use lucidra_app::library::{Inbox, Msg as Lib};
    let mut s = state_in(false, SIZE, false);
    s.library.show(common::catalog(100_000));
    let p = |done| Progress {
        root: 1,
        of: 3,
        done_roots: 1,
        found: 100_000,
        done,
        changed: 0,
        walked: false,
        paused: false,
    };
    let t = Instant::now();
    for i in 0..1000 {
        let _ = s.update(Message::Library(Lib::In(Inbox::Event(
            lucidra_library::Event::Progress(p(i * 100)),
        ))));
    }
    eprintln!(
        "PERF act: 1000 progress events through update: {:?} each",
        t.elapsed() / 1000
    );
}
