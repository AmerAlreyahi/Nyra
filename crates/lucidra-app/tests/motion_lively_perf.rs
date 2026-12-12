// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-ML-7: the lively motion's cost. (1) The tween / spring / widget maths allocates nothing
//! (counting allocator, 1,000 frames each). (2) A frame of every gallery animation (build the view,
//! lay it out, record the draw), mid-motion against at rest, best of N, release:
//! `cargo test --release -p lucidra-app --test motion_lively_perf -- --ignored --nocapture`.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use iced::advanced::{mouse, renderer};
use iced::{Color, Point, Rectangle, Size};
use iced_runtime::user_interface::{Cache, UserInterface};
use lucidra_app::app::Modal;
use lucidra_app::fades::{Fades, Targets};
use lucidra_kit::anim::{Expand, Glide, Morph, Stagger, Track, gallery};
use lucidra_kit::motion::{self, Move, Moving, Shown, Spring};

struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: forwards to the system allocator unchanged; only counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static A: Counting = Counting;

fn gpu() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    motion::set_reduced(false);
}

fn off() -> Targets {
    Targets {
        viewer: (false, false),
        video: (false, false),
        song: (false, false),
        panel: false,
        modal: Modal::None,
    }
}

/// AC-ML-7: no heap allocation in the maths of a frame, for every motion type.
#[test]
fn ac_ml_7_a_frame_of_every_motion_allocates_nothing() {
    gpu();
    let t0 = Instant::now();
    let ms = |n: u64| t0 + Duration::from_millis(n);
    let mut spring = Spring::at_rest(0.0, t0);
    spring.retarget(1.0, Move::spring(motion::GLIDE), t0);
    let mut shown = Shown::opening(motion::DIALOG, t0);
    let mut glide = Glide::new([0.0, 0.0, 0.0], t0);
    glide.set([100.0, 40.0, 7.0], t0);
    let mut morph = Morph::new(Rectangle::new(Point::ORIGIN, Size::new(10.0, 10.0)), t0);
    morph.to(Rectangle::new(Point::ORIGIN, Size::new(300.0, 200.0)), t0);
    let mut expand = Expand::new(false, t0);
    expand.set(true, t0);
    let mut stagger = Stagger::new();
    stagger.restart(t0);
    let mut track = Track::new(t0);
    track.pointer(true, true, t0);
    let mut fades = Fades::new(off(), t0);
    fades.follow(
        off(),
        Targets {
            modal: Modal::Shortcuts,
            ..off()
        },
        None,
        t0,
    );
    let centre = Point::new(640.0, 400.0);
    let mut sink = 0.0f32;
    let before = ALLOCS.load(Ordering::Relaxed);
    for k in 0..1000u64 {
        let now = ms(k % 400);
        sink += spring.at(now) + spring.velocity(now);
        let p = shown.pose(now, motion::DIALOG_ENTER);
        sink += shown.alpha(now) + p.0 + p.1 + p.2;
        sink += glide.all(now)[1];
        sink += morph.rect(now).width;
        sink += expand.length(now, 120.0);
        sink += f32::from(u8::from(stagger.moving(now)));
        let (h, pr) = track.at(now);
        sink += lucidra_kit::anim::Look::TILE.pose(h, pr).0;
        fades.tick(now);
        let _ = fades.dialog_look(Modal::Shortcuts, centre);
        let _ = fades.moving();
        // (a retarget is the same maths: the spring keeps its position and speed)
        if k % 50 == 0 {
            spring.retarget(
                if k % 100 == 0 { 1.0 } else { 0.0 },
                Move::exit(motion::GLIDE),
                now,
            );
            shown.close(now);
            shown.open(now);
        }
    }
    let n = ALLOCS.load(Ordering::Relaxed) - before;
    assert!(sink.is_finite());
    println!("PERF motion_lively allocations per 1000 frames of every motion type: {n}");
    assert_eq!(n, 0, "the motion maths allocates");
}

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

/// One frame of a cell: build its view, lay it out, record its draw.
fn frame(cell: &gallery::Cell, t0: Instant, after: Duration, r: &mut iced::Renderer) {
    gpu();
    let size = Size::new(150.0, 90.0);
    let mut ui = UserInterface::build(cell.at(t0, after), size, Cache::default(), r);
    let style = renderer::Style {
        text_color: Color::WHITE,
    };
    ui.draw(r, &iced::Theme::Dark, &style, mouse::Cursor::Unavailable);
}

/// AC-ML-7: every animation's frame costs at most 2 ms of CPU (release; a debug build is only
/// printed), and a frame mid-motion costs about what one at rest does.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_ml_7_frame_cost_per_animation() {
    let mut r = lucidra_kit::testing::shot::renderer();
    let t0 = Instant::now();
    println!("PERF motion_lively frame (build + layout + record draw), best of 200, ms");
    println!("| animation | mid-motion best / median | at rest best / median |");
    let mut worst = 0.0f64;
    for cell in gallery::cells() {
        let mid = best(200, || {
            frame(&cell, t0, gallery::Phase::Mid.after(), &mut r)
        });
        let end = best(200, || {
            frame(&cell, t0, gallery::Phase::End.after(), &mut r)
        });
        println!(
            "| {} | {:.3} / {:.3} | {:.3} / {:.3} |",
            cell.name.trim(),
            mid.0,
            mid.1,
            end.0,
            end.1
        );
        worst = worst.max(mid.0);
    }
    // all twelve at once: the whole gallery sheet (what a busy screen could ask of one frame)
    let sheet = |phase: gallery::Phase, r: &mut iced::Renderer| {
        gpu();
        let mut ui = UserInterface::build(
            gallery::sheet(phase, t0),
            Size::new(500.0, 440.0),
            Cache::default(),
            r,
        );
        let style = renderer::Style {
            text_color: Color::WHITE,
        };
        ui.draw(r, &iced::Theme::Dark, &style, mouse::Cursor::Unavailable);
    };
    let all_mid = best(100, || sheet(gallery::Phase::Mid, &mut r));
    let all_end = best(100, || sheet(gallery::Phase::End, &mut r));
    println!(
        "| all 12 on one sheet | {:.3} / {:.3} | {:.3} / {:.3} |",
        all_mid.0, all_mid.1, all_end.0, all_end.1
    );
    println!(
        "worst single mid-motion frame: {worst:.3} ms; whole sheet {:.3} ms (budget 2 ms)",
        all_mid.0
    );
    worst = worst.max(all_mid.0);
    if !cfg!(debug_assertions) {
        assert!(worst <= 2.0, "a frame of an animation costs {worst:.3} ms");
    }
}

/// The fader-level micro measurement (the same code runs on the base commit for the
/// before -> after): `Fades::tick` + `dialog_look` + `moving`, p50 of 20,000 frames, ns.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_ml_7_fader_frame_micro() {
    gpu();
    let t0 = Instant::now();
    let mut f = Fades::new(off(), t0);
    f.follow(
        off(),
        Targets {
            modal: Modal::Shortcuts,
            ..off()
        },
        None,
        t0,
    );
    let c = Point::new(640.0, 400.0);
    let mut ns: Vec<u128> = (0..20_000u64)
        .map(|k| {
            let now = t0 + Duration::from_micros(k % 300_000);
            let t = Instant::now();
            f.tick(now);
            let _ = f.dialog_look(Modal::Shortcuts, c);
            let _ = f.moving();
            t.elapsed().as_nanos()
        })
        .collect();
    ns.sort_unstable();
    println!(
        "PERF fader frame p50 {} ns, p99 {} ns",
        ns[ns.len() / 2],
        ns[ns.len() * 99 / 100]
    );
}

/// AC-ML-3 perf: a whole-window frame (build the app's view, lay it out, record the draw) while a
/// page slides, against the same page at rest, best of N, release.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_ml_3_page_switch_frame_cost() {
    use lucidra_app::app::{Message, State};
    use lucidra_app::route::Route;
    let mut r = lucidra_kit::testing::shot::renderer();
    let mut s = State::new(lucidra_core::settings::Settings::default());
    gpu();
    let _ = s.update(Message::Go(Route::Folders));
    let started = s.now;
    let frame_at = |s: &mut State, at: Instant, r: &mut iced::Renderer| {
        gpu();
        s.now = at;
        let mut ui = UserInterface::build(
            lucidra_app::view::view(s),
            Size::new(1280.0, 800.0),
            Cache::default(),
            r,
        );
        let style = renderer::Style {
            text_color: Color::WHITE,
        };
        ui.draw(r, &iced::Theme::Dark, &style, mouse::Cursor::Unavailable);
    };
    let mid = best(100, || {
        frame_at(&mut s, started + Duration::from_millis(100), &mut r)
    });
    let rest = best(100, || {
        frame_at(&mut s, started + Duration::from_secs(3), &mut r)
    });
    println!(
        "PERF page switch, whole window frame, best/median ms: mid-slide {:.3} / {:.3}; at rest {:.3} / {:.3}",
        mid.0, mid.1, rest.0, rest.1
    );
}

/// A catalog of `n` photos (one folder, about 5 a day, newest first).
fn catalog(n: usize) -> lucidra_library::Catalog {
    use lucidra_library::{Catalog, Dir, Item, Kind, db::Root};
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: std::path::PathBuf::from("/pics"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: std::ffi::OsString::new(),
            children: Vec::new(),
            items: Vec::new(),
            total: n as u32,
            bytes: 0,
        }],
        ..Catalog::default()
    };
    let sizes = [(4000, 3000), (3000, 4000), (1920, 1080), (4000, 4000)];
    for i in 0..n {
        let (width, height) = sizes[i % sizes.len()];
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64).to_le_bytes());
        cat.items.push(Item {
            id,
            kind: Kind::Image,
            dir: 0,
            name: std::ffi::OsString::from(format!("IMG_{i:06}.jpg")).into_boxed_os_str(),
            size: 3_000_000,
            width,
            height,
            date: 20_400 * 86_400 - i as i64 * 17_000,
            duration_ms: 0,
        });
        cat.dirs[0].items.push(i as u32);
        cat.timeline.push(i as u32);
    }
    cat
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
    if !cfg!(debug_assertions) {
        assert!(mid.0 <= 2.0 && hover.0 <= 2.0, "over the 2 ms budget");
    }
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
}
