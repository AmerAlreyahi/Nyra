// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-ML-4: the grid's hover and its frame cost on 100,000 photos (a file of its own: the allocation
//! count in `motion_lively_perf.rs` is process-wide, and these tests allocate).
//! `cargo test --release -p lucidra-app --test motion_lively_grid -- --ignored --nocapture`.
use std::time::{Duration, Instant};

use iced::advanced::{mouse, renderer};
use iced::{Color, Point, Size};
use iced_runtime::user_interface::{Cache, UserInterface};
use lucidra_core::settings::GridLayout;
mod common;
use common::{catalog, gpu};

/// (best, median) of `n` runs of `f`, in ms.
fn best(n: usize, mut f: impl FnMut()) -> (f64, f64) {
    let mut v: Vec<f64> = (0..n)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    v.sort_by(f64::total_cmp);
    (v[0], v[n / 2])
}

/// AC-ML-4 perf: on a 100,000-photo Timeline, a whole-window frame (build the view, lay it out,
/// record the draw) mid-stagger against at rest, and a pointer moving over the tiles (the
/// `Reactive` hover on every tile: the event and the redraw), best of N, release. Each must stay
/// within 2 ms.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_ml_4_grid_frame_cost_100k() {
    use iced::advanced::clipboard;
    use lucidra_app::app::{Message, State};
    use lucidra_app::library::{Msg, Which};
    let mut r = lucidra_kit::testing::shot::renderer();
    let mut s = State::new(lucidra_core::settings::Settings::default());
    gpu();
    s.library.show(catalog(100_000));
    let size = Size::new(1280.0, 800.0);
    s.window_size = size;
    let _ = s.update(Message::Library(Msg::Scrolled(
        Which::Timeline,
        20_000.0,
        760.0,
        958.0,
    )));
    let style = renderer::Style {
        text_color: Color::WHITE,
    };
    // restarts the entrance: the first tiles on screen are mid-motion at 100 ms
    s.library.stagger.restart(s.now);
    let t0 = s.now;
    let frame_at = |s: &mut State, at: Instant, r: &mut iced::Renderer| {
        gpu();
        s.now = at;
        let mut ui = UserInterface::build(lucidra_app::view::view(s), size, Cache::default(), r);
        ui.draw(r, &iced::Theme::Dark, &style, mouse::Cursor::Unavailable);
    };
    let mid = best(60, || {
        frame_at(&mut s, t0 + Duration::from_millis(100), &mut r)
    });
    let rest = best(60, || frame_at(&mut s, t0 + Duration::from_secs(3), &mut r));
    // hover: the interface kept, the pointer moving over the grid
    s.now = t0 + Duration::from_secs(3);
    let mut ui = UserInterface::build(lucidra_app::view::view(&s), size, Cache::default(), &mut r);
    ui.draw(
        &mut r,
        &iced::Theme::Dark,
        &style,
        mouse::Cursor::Unavailable,
    );
    let mut k = 0.0f32;
    let hover = best(200, || {
        k += 37.0;
        let at = Point::new(300.0 + k % 700.0, 150.0 + k % 500.0);
        let mut out: Vec<Message> = Vec::new();
        let _ = ui.update(
            &[iced::Event::Mouse(mouse::Event::CursorMoved {
                position: at,
            })],
            mouse::Cursor::Available(at),
            &mut r,
            &mut clipboard::Null,
            &mut out,
        );
        ui.draw(
            &mut r,
            &iced::Theme::Dark,
            &style,
            mouse::Cursor::Available(at),
        );
    });
    println!(
        "PERF 100k grid (placeholder tiles), whole window frame, best/median ms: mid-stagger {:.3} / {:.3}; at rest {:.3} / {:.3}; hover (event + draw) {:.3} / {:.3}",
        mid.0, mid.1, rest.0, rest.1, hover.0, hover.1
    );
    drop(ui);
    // reflow: the sidebar toggled, the tiles glide between two layouts (mid-glide frames)
    gpu();
    let _ = s.update(Message::Tick(t0 + Duration::from_secs(3)));
    let _ = s.update(Message::ToggleSidebar);
    assert!(s.reflow.is_some(), "the toggle starts a reflow");
    let t1 = s.now;
    let reflow = best(60, || {
        frame_at(&mut s, t1 + Duration::from_millis(80), &mut r)
    });
    println!(
        "PERF 100k grid, mid-reflow (tiles gliding to new places) whole window frame, best/median ms: {:.3} / {:.3}",
        reflow.0, reflow.1
    );
    if !cfg!(debug_assertions) {
        assert!(
            mid.0 <= 2.0 && hover.0 <= 2.0 && reflow.0 <= 2.0,
            "over the 2 ms budget"
        );
    }
}

/// AC-ML-4 (LIST): the width the app expects the grid to have (`content_width`) is the width the
/// view really lays it out at, before and after the sidebar is toggled; mid-glide the view draws
/// the tiles at the new layout's width and, once it ends, the plain grid is back.
#[test]
fn ac_ml_4_the_reflow_ends_on_the_layout_the_view_really_has() {
    use lucidra_app::app::{Message, State};
    use lucidra_app::library::Which;
    use lucidra_app::view::library::grid_width;
    gpu();
    let mut r = lucidra_kit::testing::shot::renderer();
    let mut s = State::new(lucidra_core::settings::Settings::default());
    let size = Size::new(1280.0, 800.0);
    s.window_size = size;
    s.library.show(catalog(300));
    let style = renderer::Style {
        text_color: Color::WHITE,
    };
    let mut draw = |s: &State| {
        let mut ui =
            UserInterface::build(lucidra_app::view::view(s), size, Cache::default(), &mut r);
        ui.draw(
            &mut r,
            &iced::Theme::Dark,
            &style,
            mouse::Cursor::Unavailable,
        );
    };
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    draw(&s);
    let expect = |s: &State| grid_width(s.content_width(), true).floor() as u32;
    assert_eq!(s.library.laid_width(Which::Timeline), Some(expect(&s)));
    let at = s.now;
    gpu();
    let _ = s.update(Message::ToggleSidebar);
    assert!(s.reflow.is_some());
    s.now = at + Duration::from_millis(80);
    draw(&s);
    assert_eq!(
        s.library.laid_width(Which::Timeline),
        Some(expect(&s)),
        "mid-glide: the new width"
    );
    let _ = s.update(Message::Tick(at + Duration::from_secs(5)));
    assert!(s.reflow.is_none());
    draw(&s);
    assert_eq!(
        s.library.laid_width(Which::Timeline),
        Some(expect(&s)),
        "after: the real width"
    );
}

/// AC-ML-4 (HOVER): a tile of the grid answers the pointer: moving onto one wants a frame (it
/// lifts), moving about on the empty room beside it wants none. (The settling and the stop of the
/// frames is `Reactive`'s own test in the kit: the test renderer is the CPU one, where a lift is
/// instant.)
#[test]
fn ac_ml_4_a_tile_answers_the_pointer() {
    use iced::advanced::clipboard;
    use iced_runtime::user_interface::State as Ui;
    use lucidra_app::app::{Message, State};
    gpu();
    let mut r = lucidra_kit::testing::shot::renderer();
    let mut s = State::new(lucidra_core::settings::Settings::default());
    s.library.show(catalog(300));
    let _ = s.update(Message::Library(lucidra_app::library::Msg::Scrolled(
        lucidra_app::library::Which::Timeline,
        0.0,
        760.0,
        958.0,
    )));
    let size = Size::new(1280.0, 800.0);
    let mut ui = UserInterface::build(lucidra_app::view::view(&s), size, Cache::default(), &mut r);
    let mut ask = |at: Point| match ui
        .update(
            &[iced::Event::Mouse(mouse::Event::CursorMoved {
                position: at,
            })],
            mouse::Cursor::Available(at),
            &mut r,
            &mut clipboard::Null,
            &mut Vec::<Message>::new(),
        )
        .0
    {
        Ui::Updated { redraw_request, .. } => redraw_request,
        _ => iced::window::RedrawRequest::Wait,
    };
    // (the first row holds one tile, 313..537 px across; the room beside it is empty)
    let (tile, empty) = (Point::new(400.0, 300.0), Point::new(900.0, 300.0));
    ask(empty);
    assert_eq!(
        ask(Point::new(910.0, 305.0)),
        iced::window::RedrawRequest::Wait,
        "the empty room asks for nothing"
    );
    assert_eq!(
        ask(tile),
        iced::window::RedrawRequest::NextFrame,
        "a tile under the pointer asks for frames"
    );
    // (what the tile does: `Look::TILE`, the view's `.look(..)` of a tile: 4 px up, 1.02 bigger)
    let look = lucidra_kit::anim::Look::TILE;
    assert_eq!(look.pose(1.0, 0.0), (1.02, -4.0), "the tile's hover lift");
}

/// A frame (view, layout, draw) of the window `mid` ms into a reflow started at `from_w -> to_w`
/// (the window resized) or by the sidebar (`to_w == 0`), `depth` of the way down 100,000 photos:
/// best of 10, ms.
fn reflow_frame_at_depth(from_w: f32, to_w: f32, layout: GridLayout, depth: f32) -> f64 {
    use lucidra_app::app::{Message, State};
    use lucidra_app::library::{Msg, Which};
    let mut r = lucidra_kit::testing::shot::renderer();
    gpu();
    let mut s = State::new(lucidra_core::settings::Settings::default());
    s.library.show(catalog(100_000));
    s.window_size = Size::new(from_w, 900.0);
    let _ = s.update(Message::Library(Msg::Layout(layout)));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let w0 = lucidra_app::view::library::grid_width(s.content_width(), true).floor();
    let y = s.library.layout(Which::Timeline, w0, layout).height * depth;
    let _ = s.update(Message::Library(Msg::Scrolled(
        Which::Timeline,
        y,
        860.0,
        w0,
    )));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    gpu();
    match to_w > 0.0 {
        true => {
            let _ = s.update(Message::WindowResized(
                iced::window::Id::unique(),
                Size::new(to_w, 900.0),
            ));
        }
        false => {
            let _ = s.update(Message::ToggleSidebar);
        }
    }
    assert!(s.reflow.is_some(), "a reflow started");
    let t1 = s.now;
    let style = renderer::Style {
        text_color: Color::WHITE,
    };
    best(10, || {
        gpu();
        s.now = t1 + Duration::from_millis(80);
        let mut ui = UserInterface::build(
            lucidra_app::view::view(&s),
            s.window_size,
            Cache::default(),
            &mut r,
        );
        ui.draw(
            &mut r,
            &iced::Theme::Dark,
            &style,
            mouse::Cursor::Unavailable,
        );
    })
    .0
}

/// Review R3 / break B2: deep in 100,000 photos a reflow builds only the tiles near the screen in
/// the old layout or the new, not the span between them: every case within 2 ms, best of 10,
/// release (it was 2 to 63 ms). `cargo test --release -p lucidra-app --test motion_lively_grid --
/// --ignored --nocapture reflow_deep`.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_ml_4_reflow_deep_in_100k_stays_within_2_ms() {
    let cases = [
        (1280.0, 0.0, GridLayout::Justified, 0.5, "Ctrl+B"),
        (1280.0, 0.0, GridLayout::Justified, 0.95, "Ctrl+B"),
        (1280.0, 0.0, GridLayout::Square, 0.5, "Ctrl+B"),
        (1280.0, 0.0, GridLayout::Square, 0.95, "Ctrl+B"),
        (900.0, 2560.0, GridLayout::Justified, 0.5, "resize wider"),
        (900.0, 2560.0, GridLayout::Justified, 0.95, "resize wider"),
        (900.0, 2560.0, GridLayout::Square, 0.5, "resize wider"),
        (900.0, 2560.0, GridLayout::Square, 0.95, "resize wider"),
        (2560.0, 900.0, GridLayout::Square, 0.95, "resize narrower"),
        (2560.0, 900.0, GridLayout::Justified, 0.5, "resize narrower"),
    ];
    let mut over = vec![];
    for (from, to, layout, depth, what) in cases {
        let ms = reflow_frame_at_depth(from, to, layout, depth);
        println!(
            "PERF {what} {layout:?} at {:.0}%: mid-reflow frame best {ms:.2} ms",
            depth * 100.0
        );
        if ms > 2.0 {
            over.push(format!("{what} {layout:?} {depth}: {ms:.2} ms"));
        }
    }
    if !cfg!(debug_assertions) {
        assert!(over.is_empty(), "over the 2 ms budget: {over:?}");
    }
}
