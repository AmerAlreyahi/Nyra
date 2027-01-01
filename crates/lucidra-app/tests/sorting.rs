// SPDX-License-Identifier: GPL-3.0-or-later
//! The sort button and its menu drawn on their pages (docs/specs/sorting.md "Goldens"), in
//! Daylight, Sapphire and OLED, LTR and RTL. `LUCIDRA_UPDATE_GOLDEN=1` writes them anew.
mod common;

use std::time::{Duration, Instant};

use common::goldens::{SIZE, TODAY, check, fill};
use lucidra_app::app::{Message, State};
use lucidra_app::library::Msg;
use lucidra_app::route::Route;
use lucidra_core::settings::Settings;
use lucidra_core::sorting::{Sort, SortKey, SortPage};
use lucidra_kit::testing::shot;

fn base() -> State {
    sorted(SortKey::Taken)
}

fn sorted(by: SortKey) -> State {
    let mut settings = Settings::default();
    settings.library.timeline_sort = Sort::by(by);
    let mut s = State::new(settings);
    s.window_size = SIZE;
    let mut cat = common::catalog(60);
    for (i, item) in cat.items.iter_mut().enumerate() {
        item.size = 400_000 * (i as u64 % 12 + 1);
    }
    fill(&mut s, cat, false);
    s.library.today = TODAY;
    s
}

fn open(s: &mut State, page: SortPage) {
    let chip = shot::containers(lucidra_app::view::view(s), SIZE, "sort-chip");
    let _ = s.update(Message::SortMenuAt(page, chip.first().copied()));
    assert!(s.ctx.is_some(), "{page:?}: no menu");
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(6)));
}

#[test]
fn ac_so_11_golden_of_the_menu_on_the_timeline() {
    let make = || sorted(SortKey::Size);
    check("sorting", "sort", "menu", make, |s| {
        open(s, SortPage::Timeline)
    });
}

#[test]
fn ac_so_11_golden_of_the_menu_in_a_folder() {
    check("sorting", "sort", "folder", base, |s| {
        let _ = s.update(Message::Go(Route::Folders));
        let _ = s.update(Message::Library(Msg::Select(0)));
        let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
        open(s, SortPage::Folders);
    });
}
