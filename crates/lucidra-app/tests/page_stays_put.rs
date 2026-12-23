// SPDX-License-Identifier: GPL-3.0-or-later
//! Owner 2026-12-23: opening Activity, Storage, Settings or Search threw the page back to its top.
//! The page keeps its place in the widget tree under every card and dialog, so it keeps its scroll
//! (and every other widget state); and the bars at the window's foot are on glass.
//! `NYRA_PAGE_PNG=<folder>`: writes the GPU renders there.
use std::sync::atomic::Ordering;

use iced::advanced::widget::{Id, Operation, operation::scrollable};
use iced::{Rectangle, Vector};
use iced_runtime::user_interface::{Cache, UserInterface};

mod common;
use common::mock_library::{SIZE, state};
use lucidra_app::activity::{Card, Msg as Act};
use lucidra_app::app::{Message, State};
use lucidra_app::library;
use lucidra_app::select::Msg as Sel;
use lucidra_kit::testing::gpu::{self, Kept};
use lucidra_kit::testing::{Direction, ThemeId};

/// The Timeline's scroll offset in the widget tree.
struct Read(Option<f32>);
impl Operation for Read {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _: Rectangle,
        _: Rectangle,
        translation: Vector,
        _: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        if id == Some(&Id::from(library::TIMELINE_ID)) {
            self.0 = Some(translation.y);
        }
    }
}

fn offset(s: &State, cache: Cache, r: &mut iced::Renderer, to: Option<f32>) -> (Cache, f32) {
    let mut ui = UserInterface::build(lucidra_app::view::view(s), SIZE, cache, r);
    if let Some(y) = to {
        ui.operate(
            r,
            &mut scrollable::scroll_to::<()>(
                Id::from(library::TIMELINE_ID),
                scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            ),
        );
    }
    let mut read = Read(None);
    ui.operate(r, &mut read);
    (
        ui.into_cache(),
        read.0.expect("the Timeline is in the tree"),
    )
}

#[test]
fn owner_2026_12_23_no_card_or_dialog_moves_the_page() {
    lucidra_kit::text::load();
    let card = |c| Message::Activity(Act::Toggle(c));
    for (name, open, close) in [
        ("Activity", card(Card::Activity), card(Card::Activity)),
        ("Storage", card(Card::Storage), card(Card::Storage)),
        ("Settings", Message::OpenSettings, Message::CloseModal),
        ("Search", Message::FocusSearch, Message::CloseModal),
        ("Shortcuts", Message::ToggleShortcuts, Message::CloseModal),
    ] {
        let mut s = state(ThemeId::Sapphire);
        // (the first message settles what the page's own fades start from)
        let _ = s.update(Message::Tick(std::time::Instant::now()));
        let mut r = lucidra_kit::testing::shot::renderer();
        let (cache, at) = offset(&s, Cache::default(), &mut r, Some(500.0));
        assert!(at > 400.0, "scrolled ({at})");
        let _ = s.update(open);
        let (cache, opened) = offset(&s, cache, &mut r, None);
        assert_eq!(opened, at, "{name} opened: the page stays where it was");
        let _ = s.update(close);
        let (cache, closing) = offset(&s, cache, &mut r, None);
        assert_eq!(closing, at, "{name} closing");
        std::thread::sleep(std::time::Duration::from_millis(400));
        let _ = s.update(Message::Tick(std::time::Instant::now()));
        let (_, closed) = offset(&s, cache, &mut r, None);
        assert_eq!(closed, at, "{name} closed");
    }
}

fn save(name: &str, (w, h, px): (u32, u32, &[u8])) {
    if let Some(dir) = std::env::var_os("NYRA_PAGE_PNG") {
        let file = std::path::Path::new(&dir).join(format!("{name}.png"));
        lucidra_kit::testing::write_png(&file, w, h, px).expect("png");
    }
}

#[test]
fn owner_2026_12_23_the_selection_bar_is_glass_and_the_switch_keeps_its_words() {
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        return;
    };
    common::gpu();
    let mut s = state(ThemeId::Sapphire);
    let mut kept = Kept::default();
    let draw = |r: &mut iced::Renderer, s: &State, kept: &mut Kept, name: &str| {
        let (w, h, px, _) = gpu::frame_in(
            r,
            kept,
            || lucidra_app::view::view(s),
            SIZE,
            1.0,
            ThemeId::Sapphire.theme(),
            Direction::Ltr,
        );
        save(name, (w, h, &px));
        px
    };
    let snaps = || lucidra_kit::glass::STATS.snapshots.load(Ordering::Relaxed);
    let _ = s.update(Message::Tick(std::time::Instant::now()));
    // (the thumbnails upload on a thread; the head, compared below, has none)
    for _ in 0..4 {
        let _ = draw(&mut r, &s, &mut kept, "0-rest");
    }
    let rest = draw(&mut r, &s, &mut kept, "0-rest");
    // (the words of the Justified / Square switch: on the GPU iced 0.14.0 clipped them away, which
    // the software renderer's goldens cannot show; vendor/README.md)
    let mut words = 0;
    for y in 80..130usize {
        for x in 1060..1250usize {
            words += usize::from(rest[(y * SIZE.width as usize + x) * 4] > 120);
        }
    }
    assert!(
        words > 100,
        "the layout switch has its words ({words} bright pixels)"
    );
    let before = snaps();
    let _ = s.update(Message::Select(Sel::All));
    let _ = draw(&mut r, &s, &mut kept, "1-selected");
    let _ = draw(&mut r, &s, &mut kept, "1-selected");
    assert!(snaps() > before, "the page behind the bar is frosted");
    let n = snaps();
    let _ = draw(&mut r, &s, &mut kept, "1-selected");
    assert_eq!(snaps(), n, "a still page is captured once");
    let _ = s.update(Message::Select(Sel::Done));
    let after = draw(&mut r, &s, &mut kept, "2-done");
    // (the page head, where the layout switch is)
    let head =
        |px: &[u8]| px[(60 * SIZE.width as usize * 4)..(150 * SIZE.width as usize * 4)].to_vec();
    let differ = head(&rest)
        .iter()
        .zip(head(&after))
        .filter(|(a, b)| a.abs_diff(*b) > 8)
        .count();
    assert_eq!(differ, 0, "the switch is back, words and all");
}
