// SPDX-License-Identifier: GPL-3.0-or-later
//! What the UI thread pays when the search answer arrives (AC-SR-5): `cargo test --release -p
//! lucidra-app --test search_perf -- --ignored --nocapture`.
mod common;

use std::time::Instant;

use lucidra_app::app::{Message, State};
use lucidra_app::library::{Inbox, Msg};
use lucidra_core::settings::Settings;
use lucidra_library::Event;
use lucidra_library::search::worker::Found;

/// The cost of taking a 100,000-match answer into the state (sectioning included).
#[test]
#[ignore = "measurement: run in release"]
fn ac_sr_5_ui_thread_cost_of_a_100k_answer() {
    let mut s = State::new(Settings::default());
    let mut cat = common::catalog(100_000);
    for (i, it) in cat.items.iter_mut().enumerate() {
        // (dates unrelated to the order the items are stored in, as a real library's are)
        it.date = 1_500_000_000 + (i as i64 * 2_654_435_761 % 280_000_000);
    }
    s.library.show(cat);
    let cat = s.library.catalog.clone().unwrap();
    let mut items: Vec<u32> = (0..100_000).collect();
    items.sort_by_key(|&i| std::cmp::Reverse(cat.items[i as usize].date));
    let (mut ms, mut lay) = (Vec::new(), Vec::new());
    let width = lucidra_app::view::library::grid_width(s.content_width(), true).floor();
    for n in 0..7 {
        let _ = s.update(Message::Search(format!("q{n}")));
        let generation = s.library.hits.generation;
        let found = Found {
            generation,
            items: items.clone(),
            complete: true,
            millis: 1,
            failed: false,
        };
        let t = Instant::now();
        let _ = s.update(Message::Library(Msg::In(Inbox::Event(Event::Found(found)))));
        ms.push(t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        let _ = s.library.layout(
            lucidra_app::library::Which::Search,
            width,
            s.shape_of(Some(lucidra_app::library::Which::Search)),
        );
        lay.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    ms.sort_by(f64::total_cmp);
    lay.sort_by(f64::total_cmp);
    println!(
        "| 100k-match grid layout, first draw | p50 {:.2} ms | max {:.2} ms |",
        lay[3], lay[6]
    );
    println!(
        "| 100k-match answer taken on the UI thread | p50 {:.2} ms | max {:.2} ms |",
        ms[3], ms[6]
    );
}
