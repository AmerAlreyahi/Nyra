// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-MR-8 / AC-MR-7: the soft animations' per-frame work allocates nothing and the clocks stop
//! at rest. A counting allocator wraps every frame step (the faders' tick and looks, the
//! thumbnails' tick and alpha, the zoom glide's pose) and the test says how many heap
//! allocations a thousand frames made. `cargo test -p lucidra-app --test motion_rest_perf`.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::{Point, Size, Vector};
use lucidra_app::app::Modal;
use lucidra_app::fades::{Fades, Targets};
use lucidra_app::viewer::zoom::{Glide, View};

struct Counting;
// Per thread: the test harness' own threads (the runner waiting on the test, output capture) also
// allocate while a frame loop runs, and a process-wide count blamed the frames for 4 of those on
// ubuntu-22.04. A const-initialised thread-local never allocates, so it is safe inside the allocator.
thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}
fn allocs() -> usize {
    ALLOCS.with(Cell::get)
}

// SAFETY: forwards to the system allocator unchanged; only counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.with(|c| c.set(c.get() + 1));
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static A: Counting = Counting;

fn off(modal: Modal) -> Targets {
    Targets {
        cast: false,
        undo: false,
        viewer: (false, false),
        video: (false, false),
        song: (false, false),
        panel: false,
        info: false,
        modal,
        zoom: false,
        close: false,
    }
}

#[test]
fn ac_mr_8_a_frame_of_each_animation_allocates_nothing() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n: u64| t0 + Duration::from_millis(n);

    // a dialog fading in, then out: the fader's tick and the look the view reads
    let mut f = Fades::new(off(Modal::None), t0);
    f.follow(off(Modal::None), off(Modal::Shortcuts), None, t0);
    assert!(f.moving());
    let c = Point::new(640.0, 400.0);
    let before = allocs();
    for k in 0..1000u64 {
        f.tick(ms(k % 200));
        let _ = f.dialog_look(Modal::Shortcuts, c);
        let _ = f.sub_look(None);
        let _ = f.moving();
    }
    let dialog = allocs() - before;

    // a zoom glide: its pose every frame
    let image = Size::new(4000.0, 3000.0);
    let stage = Size::new(1280.0, 800.0);
    let from = View::default().pose(image, stage, 1.0);
    let mut v = View::default();
    v.zoom_to(1.0, Point::new(900.0, 300.0), image, stage, 1.0);
    let g = Glide::new(from, v.pose(image, stage, 1.0), t0).expect("GPU path, motion on");
    let before = allocs();
    for k in 0..1000u64 {
        let p = g.at(ms(k % 200));
        let _ = View::posed(p).rect(image, stage, 1.0);
        let _ = g.done(ms(k % 200));
    }
    let zoom = allocs() - before;
    let _ = Vector::ZERO;

    // thumbnails fading in: the clock's step and the opacity every tile asks for
    let mut lib = lucidra_app::library::Library::default();
    let mut set = lucidra_core::settings::Library::default();
    let ids: Vec<_> = (0..50u8).map(|i| [i; 32]).collect();
    for id in &ids {
        let px = lucidra_media::image::Rgba {
            width: 4,
            height: 4,
            pixels: vec![9; 64],
        };
        let msg = lucidra_app::library::Msg::In(lucidra_app::library::Inbox::Thumb(
            *id,
            Some(std::sync::Arc::new(px)),
            true,
            900,
        ));
        let _ = lib.update(msg, &mut set);
    }
    assert!(lib.fading());
    let before = allocs();
    for k in 0..1000u64 {
        lib.tick(ms(k % 100));
        for id in &ids {
            let _ = lib.thumb_alpha(id);
        }
    }
    let thumbs = allocs() - before;

    println!(
        "PERF motion_rest allocations per 1000 frames: dialog {dialog}, zoom {zoom}, thumbnails {thumbs}"
    );
    assert_eq!(thumbs, 0, "a thumbnail frame allocates");
    assert_eq!(dialog, 0, "a dialog frame allocates");
    assert_eq!(zoom, 0, "a zoom frame allocates");

    // settled: nothing wants the clock (idle CPU 0)
    f.tick(ms(500));
    assert!(!f.moving());
    f.follow(off(Modal::Shortcuts), off(Modal::None), None, ms(600));
    f.tick(ms(900));
    assert!(!f.moving());
}
