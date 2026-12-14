// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Point;
use lucidra_core::settings::{self, SlideshowTransition};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Error, Format, Header};

use super::Msg as SsMsg;
use crate::viewer::{Done, IDLE, Key, Level, Msg, Slot, Stage, Viewer, zoom};

fn header() -> Header {
    Header {
        width: 400,
        height: 300,
        format: Format::Jpeg,
        orientation: Orientation::default(),
        file_bytes: 1024,
    }
}

fn px(seed: u8) -> (u32, u32, Vec<u8>) {
    (
        4,
        3,
        [seed, seed.wrapping_add(40), seed.wrapping_add(80), 255].repeat(12),
    )
}

fn viewer_with(n: usize, start: usize, now: Instant) -> Viewer {
    let mut v = Viewer {
        clock: Some(now),
        ..Viewer::default()
    };
    let files: Vec<PathBuf> = (0..n)
        .map(|i| PathBuf::from(format!("/p/{i:04}.jpg")))
        .collect();
    for i in 0..n {
        v.show_decoded(files.clone(), i, header(), px((i % 200) as u8 + 10), None);
    }
    v.index = start;
    v
}

#[test]
fn ac_ss_1_start_stop_f5_esc_click_and_close() {
    let t0 = Instant::now();
    let mut v = viewer_with(4, 1, t0);
    let mut s = settings::Viewer::default();

    // Start via F5 from photo 1.
    let _ = v.update(Msg::Key(Key::Slideshow), &mut s, false);
    assert!(v.slideshow.active);
    assert_eq!(v.index, 1);

    // Advance one photo, then Esc stops and leaves Viewer on photo 2.
    let _ = v.update(Msg::Slideshow(SsMsg::Next), &mut s, false);
    assert_eq!(v.index, 2);
    let _ = v.escape(&mut s);
    assert!(!v.slideshow.active);
    assert_eq!(v.index, 2);

    // Start via button (Start), stop via F5 again.
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(v.slideshow.active);
    let _ = v.update(Msg::Key(Key::Slideshow), &mut s, false);
    assert!(!v.slideshow.active);

    // Start, stop via click on photo.
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(v.slideshow.active);
    let _ = v.update(Msg::Click, &mut s, false);
    assert!(!v.slideshow.active);

    // Start, stop via Stop control.
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(v.slideshow.active);
    let _ = v.update(Msg::Slideshow(SsMsg::Stop), &mut s, false);
    assert!(!v.slideshow.active);

    // Leaving the Viewer ends it.
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(v.slideshow.active);
    let _ = v.close();
    assert!(!v.slideshow.active);
}

#[test]
fn ac_ss_2_chrome_fullscreen_restore_controls_idle_and_keys() {
    let t0 = Instant::now();
    let mut v = viewer_with(4, 0, t0);
    let mut s = settings::Viewer::default();
    v.fullscreen = false;
    v.view.set(zoom::Mode::Scale(2.0));

    // Start: chrome hides, fullscreen turns on, photo resets to Fit.
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(v.slideshow.active);
    assert!(v.zen && !v.chrome);
    assert!(v.fullscreen);
    assert_eq!(v.view.mode, zoom::Mode::Fit);
    assert!(!v.slideshow.controls);

    // Pointer movement shows the floating control; Beat after IDLE hides it again.
    let _ = v.update(Msg::Moved(Point::new(100.0, 100.0)), &mut s, false);
    assert!(v.slideshow.controls);
    assert!(v.may_hide(false));
    let _ = v.update(Msg::Beat(t0 + IDLE), &mut s, false);
    assert!(!v.slideshow.controls);

    // Arrow keys step immediately and restart the interval timer (RTL mirrored).
    let gen0 = v.slideshow.timer_gen;
    let _ = v.update(Msg::Key(Key::Right), &mut s, false);
    assert_eq!(v.index, 1);
    assert!(v.slideshow.timer_gen > gen0);
    let _ = v.update(Msg::Key(Key::Left), &mut s, false);
    assert_eq!(v.index, 0);
    // In RTL, Left advances to next.
    let _ = v.update(Msg::Key(Key::Left), &mut s, true);
    assert_eq!(v.index, 1);

    // Space pauses and resumes.
    let _ = v.update(Msg::Key(Key::NextPhoto), &mut s, false);
    assert!(v.slideshow.paused);
    let _ = v.update(Msg::Key(Key::NextPhoto), &mut s, false);
    assert!(!v.slideshow.paused);

    // Stop restores fullscreen to false.
    let _ = v.update(Msg::Slideshow(SsMsg::Stop), &mut s, false);
    assert!(!v.fullscreen);
    assert!(!v.zen && v.chrome);

    // If already fullscreen before start, Stop keeps fullscreen on.
    v.fullscreen = true;
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(v.fullscreen);
    let _ = v.update(Msg::Slideshow(SsMsg::Stop), &mut s, false);
    assert!(v.fullscreen);
}

#[test]
fn ac_ss_3_interval_shuffle_and_loop() {
    let t0 = Instant::now();
    let mut v = viewer_with(3, 2, t0);
    let mut s = settings::Viewer {
        loop_ends: false, // Slideshow still loops even if viewer loop_ends is off.
        ..settings::Viewer::default()
    };

    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    let (timer_gen, dur) = v.slideshow.timer(&s).expect("timer armed");
    assert_eq!(dur, Duration::from_secs(5));

    // Timer fires -> loops from index 2 to 0.
    let _ = v.update(
        Msg::Slideshow(SsMsg::Timer(timer_gen, t0 + dur)),
        &mut s,
        false,
    );
    assert_eq!(v.index, 0);

    // Change interval to 2 s: saved and timer restarted.
    let (_, fx) = v.update(Msg::Slideshow(SsMsg::SetInterval(2)), &mut s, false);
    assert!(fx.save);
    assert_eq!(s.slideshow_interval, 2);
    assert_eq!(v.slideshow.timer(&s).unwrap().1, Duration::from_secs(2));

    // Toggle shuffle: saved and order rebuilt anchored at current photo.
    let (_, fx) = v.update(Msg::Slideshow(SsMsg::ToggleShuffle), &mut s, false);
    assert!(fx.save);
    assert!(s.slideshow_shuffle);
    assert_eq!(v.slideshow.order.current(), Some(0));
}

#[test]
fn ac_ss_4_crossfade_reduced_motion_and_wait_for_decode() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);

    let t0 = Instant::now();
    let mut v = viewer_with(3, 0, t0);
    let mut s = settings::Viewer::default();

    // Fade mode: stepping starts Crossfade (moving mid-way, settled after CROSSFADE).
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(!v.slideshow.fading(t0));
    let t1 = t0 + Duration::from_secs(5);
    v.clock = Some(t1);
    let _ = v.update(Msg::Slideshow(SsMsg::Next), &mut s, false);
    assert!(v.slideshow.fading(t1 + Duration::from_millis(50)));
    assert!(!v.slideshow.fading(t1 + Duration::from_millis(600)));

    // Transition None: instant cut (not fading).
    s.slideshow_transition = SlideshowTransition::None;
    let t2 = t1 + Duration::from_secs(5);
    v.clock = Some(t2);
    let _ = v.update(Msg::Slideshow(SsMsg::Next), &mut s, false);
    assert!(!v.slideshow.fading(t2 + Duration::from_millis(10)));

    // Reduced motion: Fade becomes instant cut.
    s.slideshow_transition = SlideshowTransition::Fade;
    lucidra_kit::motion::set_reduced(true);
    let t3 = t2 + Duration::from_secs(5);
    v.clock = Some(t3);
    let _ = v.update(Msg::Slideshow(SsMsg::Next), &mut s, false);
    assert!(!v.slideshow.fading(t3 + Duration::from_millis(10)));
    lucidra_kit::motion::set_reduced(false);

    // Wait-for-decode: photo 1 is not decoded yet -> stays on photo 0, no timer armed,
    // until Allocated arrives, then switches to photo 1 and arms timer from then.
    let mut v2 = Viewer {
        clock: Some(t0),
        ..Viewer::default()
    };
    let files = vec![PathBuf::from("/p/a.jpg"), PathBuf::from("/p/b.jpg")];
    v2.show_decoded(files.clone(), 0, header(), px(10), None);
    let _ = v2.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    let (timer_gen, _) = v2.slideshow.timer(&s).expect("photo 0 ready");
    let t_fire = t0 + Duration::from_secs(5);
    v2.clock = Some(t_fire);
    let _ = v2.update(
        Msg::Slideshow(SsMsg::Timer(timer_gen, t_fire)),
        &mut s,
        false,
    );
    assert_eq!(
        v2.index, 0,
        "keeps showing outgoing photo while incoming decodes"
    );
    assert_eq!(v2.slideshow.pending.as_ref(), Some(&files[1]));
    assert!(v2.slideshow.timer(&s).is_none(), "timer waits until shown");

    // Incoming photo finishes decoding at t_ready -> switches and arms timer from t_ready.
    let t_ready = t_fire + Duration::from_millis(400);
    v2.clock = Some(t_ready);
    let path_b = files[1].clone();
    let gen_b = v2
        .images
        .peek(&path_b)
        .map(|slot| slot.generation)
        .unwrap_or(1);
    let _ = v2.update(
        Msg::Done(Done::Header(path_b.clone(), gen_b, header())),
        &mut s,
        false,
    );
    let level = Level {
        stage: Stage::Screen,
        handle: iced::widget::image::Handle::from_rgba(4, 3, px(80).2),
        width: 4,
        height: 3,
        flipped: false,
        alloc: None,
        backdrop: None,
    };
    let _ = v2.update(Msg::Allocated(path_b, gen_b, level), &mut s, false);
    assert_eq!(v2.index, 1);
    assert_eq!(v2.slideshow.pending, None);
    assert_eq!(v2.slideshow.armed_at, Some(t_ready));
    assert!(v2.slideshow.timer(&s).is_some());
}

#[test]
fn ac_ss_5_timer_sleep_hold_and_pause_idle() {
    let t0 = Instant::now();
    let mut v = viewer_with(3, 0, t0);
    let mut s = settings::Viewer::default();

    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(v.slideshow.timer(&s).is_some());
    assert_eq!(
        v.slideshow.holding_awake(),
        cfg!(any(windows, target_os = "macos"))
    );
    assert!(!v.slideshow.fading(t0), "no frame clock between steps");

    // Paused: no timer, sleep hold released, no frame clock.
    let _ = v.update(Msg::Slideshow(SsMsg::PauseToggle), &mut s, false);
    assert!(v.slideshow.paused);
    assert!(v.slideshow.timer(&s).is_none());
    assert!(!v.slideshow.holding_awake());

    // Stale timer firing while paused is ignored.
    let stale_gen = v.slideshow.timer_gen;
    let _ = v.update(Msg::Slideshow(SsMsg::Timer(stale_gen, t0)), &mut s, false);
    assert_eq!(v.index, 0);

    // Stop releases sleep hold.
    let _ = v.update(Msg::Slideshow(SsMsg::PauseToggle), &mut s, false);
    let _ = v.update(Msg::Slideshow(SsMsg::Stop), &mut s, false);
    assert!(!v.slideshow.holding_awake());
    assert!(v.slideshow.timer(&s).is_none());
}

#[test]
fn ac_ss_6_hostile_single_photo_decode_error_deleted_and_all_failed() {
    let t0 = Instant::now();
    let mut s = settings::Viewer::default();

    // 1 photo: runs without error, no timer armed, stepping does nothing.
    let mut one = viewer_with(1, 0, t0);
    let _ = one.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(one.slideshow.active);
    assert!(one.slideshow.timer(&s).is_none());
    let _ = one.update(Msg::Slideshow(SsMsg::Next), &mut s, false);
    assert_eq!(one.index, 0);

    // Photo 1 fails to decode / deleted mid-show (Error::Missing): skipped, show goes on to 2.
    let mut v = Viewer {
        clock: Some(t0),
        ..Viewer::default()
    };
    let files = vec![
        PathBuf::from("/p/0.jpg"),
        PathBuf::from("/p/1_deleted.jpg"),
        PathBuf::from("/p/2.jpg"),
    ];
    v.show_decoded(files.clone(), 0, header(), px(10), None);
    v.show_decoded(files.clone(), 2, header(), px(90), None);
    v.index = 0;

    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    let (timer_gen, _) = v.slideshow.timer(&s).unwrap();
    // Timer fires -> tries index 1 (not decoded yet -> pending = Some(1)).
    let _ = v.update(Msg::Slideshow(SsMsg::Timer(timer_gen, t0)), &mut s, false);
    assert_eq!(v.slideshow.pending.as_ref(), Some(&files[1]));
    let gen_1 = v
        .images
        .peek(&files[1])
        .map(|sl| sl.generation)
        .unwrap_or(1);
    // Pool reports file deleted (Error::Missing) -> skipped, advances to photo 2!
    let _ = v.update(
        Msg::Done(Done::Failed(
            files[1].clone(),
            gen_1,
            Error::Missing,
            Stage::Screen,
        )),
        &mut s,
        false,
    );
    assert!(v.slideshow.active);
    assert_eq!(v.index, 2);
    assert!(v.slideshow.failed.contains(&files[1]));

    // All photos failing: stops slideshow with error card on the failed slot.
    let bad_files = vec![PathBuf::from("/bad/0.jpg"), PathBuf::from("/bad/1.jpg")];
    let mut bad = Viewer {
        clock: Some(t0),
        shown: true,
        files: bad_files.clone(),
        index: 0,
        ..Viewer::default()
    };
    for p in &bad_files {
        let slot = Slot {
            error: Some(Error::Empty),
            ..Slot::default()
        };
        bad.images.insert(p.clone(), slot, 0);
    }
    let _ = bad.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(!bad.slideshow.active, "stops when all photos fail");
    assert!(bad.slot().is_some_and(|sl| sl.error.is_some()));
}

#[test]
fn review_ss_1_thumb_and_preview_refine_live_during_slideshow() {
    use crate::library::Cover;

    let t0 = Instant::now();
    let mut s = settings::Viewer::default();

    // Case A: F5 right after opening from the grid (slot has only Stage::Thumb cover, header = None).
    let files = vec![PathBuf::from("/p/grid0.jpg"), PathBuf::from("/p/grid1.jpg")];
    let mut v = Viewer {
        clock: Some(t0),
        ..Viewer::default()
    };
    let thumb_handle = iced::widget::image::Handle::from_rgba(4, 3, px(20).2);
    let _ = v.open_list(
        files.clone(),
        0,
        iced::Size::new(1280.0, 800.0),
        Some(Cover {
            handle: thumb_handle,
            w: 4,
            h: 3,
        }),
    );
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(v.slideshow.active);
    // Must NOT be empty/blank on the first frame even though header is None.
    assert!(
        v.slideshow.crossfade.value().is_some(),
        "Thumb cover must be drawn, not Photo::empty()"
    );
    // When Screen arrives for photo 0, the live slot upgrades to Screen and stays current.
    let gen0 = v.images.peek(&files[0]).unwrap().generation;
    let screen_handle =
        iced::widget::image::Handle::from_rgba(8, 6, [50u8, 60, 70, 255].repeat(48));
    let _ = v.update(
        Msg::Done(Done::Header(files[0].clone(), gen0, header())),
        &mut s,
        false,
    );
    let _ = v.update(
        Msg::Allocated(
            files[0].clone(),
            gen0,
            Level {
                stage: Stage::Screen,
                handle: screen_handle.clone(),
                width: 8,
                height: 6,
                flipped: false,
                alloc: None,
                backdrop: None,
            },
        ),
        &mut s,
        false,
    );
    assert_eq!(
        v.slot().unwrap().level.as_ref().unwrap().stage,
        Stage::Screen
    );
    assert_eq!(
        v.slideshow.shown_handle(&v),
        Some(&screen_handle),
        "Thumb -> Screen must refine in place"
    );

    // Case B: Stepping to photo 1 when only Preview is ready, then Screen arrives.
    v.show_decoded_at(Stage::Preview, files.clone(), 1, header(), px(90), None);
    v.index = 0;
    let _ = v.update(Msg::Slideshow(SsMsg::Next), &mut s, false);
    assert_eq!(v.index, 1);
    assert_eq!(
        v.slot().unwrap().level.as_ref().unwrap().stage,
        Stage::Preview
    );

    let gen1 = v.images.peek(&files[1]).unwrap().generation;
    let screen1 = iced::widget::image::Handle::from_rgba(8, 6, [120u8, 30, 40, 255].repeat(48));
    let _ = v.update(
        Msg::Allocated(
            files[1].clone(),
            gen1,
            Level {
                stage: Stage::Screen,
                handle: screen1.clone(),
                width: 8,
                height: 6,
                flipped: false,
                alloc: None,
                backdrop: None,
            },
        ),
        &mut s,
        false,
    );
    assert_eq!(
        v.slideshow.shown_handle(&v),
        Some(&screen1),
        "Preview -> Screen must refine in place"
    );
}

#[test]
fn review_ss_2_mouse_back_forward_routes_through_slideshow() {
    use crate::viewer::Go;

    let t0 = Instant::now();
    let mut v = viewer_with(5, 2, t0);
    let mut s = settings::Viewer {
        slideshow_shuffle: true,
        ..settings::Viewer::default()
    };
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    let start_idx = v.index;
    let gen0 = v.slideshow.timer_gen;

    // Mouse Forward (Msg::Go(Go::Next)) advances in slideshow order and restarts timer.
    let _ = v.update(Msg::Go(Go::Next), &mut s, false);
    assert_eq!(
        Some(v.index),
        v.slideshow.order.current(),
        "index and order.pos must stay in sync"
    );
    assert!(v.slideshow.timer_gen > gen0);

    // Mouse Back (Msg::Go(Go::Previous)) steps back in slideshow order to start_idx.
    let _ = v.update(Msg::Go(Go::Previous), &mut s, false);
    assert_eq!(v.index, start_idx);
    assert_eq!(Some(v.index), v.slideshow.order.current());

    // After another Back and Stop, Viewer lands on the exact photo shown.
    let _ = v.update(Msg::Go(Go::Previous), &mut s, false);
    let shown = v.index;
    assert_eq!(Some(shown), v.slideshow.order.current());
    let _ = v.update(Msg::Slideshow(SsMsg::Stop), &mut s, false);
    assert_eq!(v.index, shown);
}

#[test]
fn review_ss_4_no_zoom_pan_or_double_click_during_slideshow() {
    use iced::Vector;

    let t0 = Instant::now();
    let mut v = viewer_with(3, 0, t0);
    let mut s = settings::Viewer::default();
    v.fullscreen = false;
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(v.slideshow.active);
    assert!(v.fullscreen);
    let fit_view = v.view;

    // Wheel, pan, zoom messages, and zoom keys do nothing while slideshow runs.
    let _ = v.update(
        Msg::Wheel {
            notches: 2.0,
            at: Point::new(200.0, 200.0),
        },
        &mut s,
        false,
    );
    let _ = v.update(Msg::Pan(Vector::new(40.0, 40.0)), &mut s, false);
    let _ = v.update(Msg::ZoomIn, &mut s, false);
    let _ = v.update(Msg::Zoom(zoom::Mode::Scale(2.0)), &mut s, false);
    let _ = v.update(Msg::Key(Key::ZoomIn), &mut s, false);
    let _ = v.update(Msg::Key(Key::Actual), &mut s, false);
    assert_eq!(v.view, fit_view, "view stays at Fit during slideshow");
    assert!(v.glide.is_none());

    // Direct DoubleClick while running does not toggle fullscreen.
    let _ = v.update(Msg::DoubleClick, &mut s, false);
    assert!(v.fullscreen);

    // Real double-click sequence: Click stops the slideshow (restoring fullscreen=false),
    // and the trailing UndoClick + DoubleClick must NOT toggle fullscreen back on.
    let _ = v.update(Msg::Click, &mut s, false);
    assert!(!v.slideshow.active);
    assert!(!v.fullscreen);
    let _ = v.update(Msg::UndoClick, &mut s, false);
    let _ = v.update(Msg::DoubleClick, &mut s, false);
    assert!(
        !v.fullscreen,
        "double-click that ended a slideshow must not re-enter fullscreen"
    );
}

#[test]
fn review_ss_10_esc_closes_interval_menu_before_stopping() {
    let t0 = Instant::now();
    let mut v = viewer_with(3, 0, t0);
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    let _ = v.update(Msg::Slideshow(SsMsg::IntervalMenu), &mut s, false);
    assert!(v.slideshow.active && v.slideshow.interval_menu);

    // First Esc closes the interval menu; the slideshow keeps running.
    let _ = v.escape(&mut s);
    assert!(!v.slideshow.interval_menu, "first Esc closes interval menu");
    assert!(v.slideshow.active, "slideshow stays running after menu Esc");

    // Second Esc stops the slideshow.
    let _ = v.escape(&mut s);
    assert!(!v.slideshow.active, "second Esc stops the slideshow");
}

#[test]
fn review2_ss_1_f5_before_listing_and_decode_starts_on_opened_photo() {
    use lucidra_media::image::folder::Siblings;

    let t0 = Instant::now();
    let files = vec![
        PathBuf::from("/p/0000.jpg"),
        PathBuf::from("/p/0001.jpg"),
        PathBuf::from("/p/0002.jpg"),
        PathBuf::from("/p/0003.jpg"),
    ];
    let opened = files[2].clone();
    let mut v = Viewer {
        clock: Some(t0),
        shown: true,
        files: vec![opened.clone()],
        index: 0,
        ..Viewer::default()
    };
    let mut s = settings::Viewer::default();

    // F5 right after opening, before folder listing or first decode arrives.
    let _ = v.update(Msg::Key(Key::Slideshow), &mut s, false);
    assert!(v.slideshow.active);

    // Folder listing arrives: `opened` is now at index 2.
    let opened_gen = v.opened;
    let _ = v.update(
        Msg::Listed(
            opened_gen,
            Ok(Siblings {
                files: files.clone(),
                index: 2,
            }),
        ),
        &mut s,
        false,
    );
    assert_eq!(v.index, 2);

    // Suppose file 0 finishes decoding (e.g. preloaded or stale), then `opened` finishes decoding.
    let gen0 = v
        .images
        .peek(&files[0])
        .map(|sl| sl.generation)
        .unwrap_or(1);
    let _ = v.update(
        Msg::Allocated(
            files[0].clone(),
            gen0,
            Level {
                stage: Stage::Screen,
                handle: iced::widget::image::Handle::from_rgba(4, 3, px(10).2),
                width: 4,
                height: 3,
                flipped: false,
                alloc: None,
                backdrop: None,
            },
        ),
        &mut s,
        false,
    );
    assert_eq!(
        v.index, 2,
        "show must NOT jump to index 0 after Listed moved opened photo to index 2"
    );

    let gen2 = v.images.peek(&opened).map(|sl| sl.generation).unwrap_or(1);
    let _ = v.update(
        Msg::Allocated(
            opened.clone(),
            gen2,
            Level {
                stage: Stage::Screen,
                handle: iced::widget::image::Handle::from_rgba(4, 3, px(80).2),
                width: 4,
                height: 3,
                flipped: false,
                alloc: None,
                backdrop: None,
            },
        ),
        &mut s,
        false,
    );
    assert_eq!(v.index, 2, "show starts on the opened photo");
    assert_eq!(v.slideshow.order.current(), Some(2));
    assert!(v.slideshow.pending.is_none());
    assert!(v.slideshow.timer(&s).is_some());
}

#[test]
fn review2_ss_3_shuffle_while_pending_keeps_index_and_order_in_sync() {
    use crate::app::{Message, State};
    use lucidra_core::settings::Settings;

    let t0 = Instant::now();
    let files: Vec<PathBuf> = (0..5)
        .map(|i| PathBuf::from(format!("/Photos/P_{i}.jpg")))
        .collect();
    let mut app = State::new(Settings::default());
    app.viewer.clock = Some(t0);
    app.now = t0;
    app.viewer
        .show_decoded(files.clone(), 0, header(), px(10), None);
    app.viewer.index = 0;

    let _ = app.update(Message::Viewer(Msg::Slideshow(SsMsg::Start)));
    let _ = app.update(Message::Viewer(Msg::Slideshow(SsMsg::Next)));
    assert_eq!(app.viewer.index, 0);
    assert_eq!(app.viewer.slideshow.pending.as_ref(), Some(&files[1]));

    // Toggle shuffle from Settings while waiting for photo 1 to decode.
    let _ = app.update(Message::ViewerSlideshowShuffle(true));
    assert_eq!(
        app.viewer.slideshow.order.current(),
        Some(1),
        "order must anchor on pending photo 1, not old index 0"
    );

    // Photo 1 finishes decoding -> index and order.current() match, next step does not repeat 1.
    let gen1 = app
        .viewer
        .images
        .peek(&files[1])
        .map(|sl| sl.generation)
        .unwrap_or(1);
    let _ = app.update(Message::Viewer(Msg::Allocated(
        files[1].clone(),
        gen1,
        Level {
            stage: Stage::Screen,
            handle: iced::widget::image::Handle::from_rgba(4, 3, px(60).2),
            width: 4,
            height: 3,
            flipped: false,
            alloc: None,
            backdrop: None,
        },
    )));
    assert_eq!(app.viewer.index, 1);
    assert_eq!(app.viewer.slideshow.order.current(), Some(1));
    assert_ne!(app.viewer.slideshow.order.peek(1), Some(1));
}

#[test]
fn review2_ss_2_controls_hide_after_idle_with_info_panel_on() {
    use crate::app::{Message, State};
    use lucidra_core::settings::Settings;

    let t0 = Instant::now();
    let mut settings = Settings::default();
    settings.viewer.info = true;
    let mut app = State::new(settings);
    app.viewer.clock = Some(t0);
    app.now = t0;
    let files = vec![PathBuf::from("/p/a.jpg"), PathBuf::from("/p/b.jpg")];
    app.viewer
        .show_decoded(files.clone(), 0, header(), px(10), None);
    app.viewer.show_decoded(files, 1, header(), px(50), None);
    app.viewer.index = 0;

    let _ = app.update(Message::Viewer(Msg::Slideshow(SsMsg::Start)));
    let _ = app.update(Message::Viewer(Msg::Moved(Point::new(200.0, 200.0))));
    assert!(app.viewer.slideshow.controls);

    // Beat after IDLE must hide the floating control even though settings.viewer.info is true.
    let _ = app.update(Message::Viewer(Msg::Beat(t0 + IDLE)));
    assert!(
        !app.viewer.slideshow.controls,
        "slideshow controls must hide after IDLE even when settings.viewer.info is true"
    );
}

#[test]
fn review2_ss_5_keyboard_context_menu_blocked_during_slideshow() {
    use crate::app::{Message, State};
    use crate::context;
    use lucidra_core::settings::Settings;

    let t0 = Instant::now();
    let mut app = State::new(Settings::default());
    app.viewer.clock = Some(t0);
    app.now = t0;
    let files = vec![PathBuf::from("/p/a.jpg"), PathBuf::from("/p/b.jpg")];
    app.viewer
        .show_decoded(files.clone(), 0, header(), px(10), None);
    app.viewer.show_decoded(files, 1, header(), px(50), None);
    app.viewer.index = 0;

    let _ = app.update(Message::Viewer(Msg::Slideshow(SsMsg::Start)));
    assert!(app.viewer.slideshow.active);

    // Menu key / Shift+F10 must NOT open a context menu while slideshow is running.
    let _ = app.update(Message::Ctx(context::Msg::KeyOpen));
    assert!(
        app.ctx.is_none(),
        "keyboard context menu must be blocked during slideshow"
    );
}

#[test]
fn review2_ss_6_opening_new_file_mid_show_stops_slideshow() {
    let t0 = Instant::now();
    let mut v = viewer_with(3, 0, t0);
    let mut s = settings::Viewer::default();
    v.fullscreen = false;

    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(v.slideshow.active);
    assert!(v.fullscreen);

    // Another launch / drag-drop opens a new file while the show runs.
    let _ = v.open_list(
        vec![PathBuf::from("/other/new.jpg")],
        0,
        iced::Size::new(1280.0, 800.0),
        None,
    );
    assert!(!v.slideshow.active, "opening a new file must stop the show");
    assert!(!v.slideshow.holding_awake());
    assert!(
        !v.fullscreen,
        "opening a new file mid-show restores pre-show fullscreen state"
    );
    assert!(v.chrome && !v.zen);
}

#[test]
fn merge_ss_trash_rename_undo_keys_do_nothing_during_slideshow() {
    let t0 = Instant::now();
    let mut v = viewer_with(3, 1, t0);
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    assert!(v.slideshow.active);
    let files = v.files.clone();
    for key in [Key::Trash, Key::Rename, Key::Undo] {
        let _ = v.update(Msg::Key(key), &mut s, false);
        assert!(v.slideshow.active, "{key:?} must not stop the show");
        assert!(!v.edits.waiting(), "{key:?} must not start a file job");
        assert!(
            v.edits.renaming.is_none(),
            "{key:?} must not open the name field"
        );
        assert_eq!(v.files, files);
    }
}

#[test]
fn merge_ss_trash_mid_show_rebuilds_the_order_and_drops_a_gone_pending() {
    use crate::viewer::files::{Act, Done as FDone};

    let t0 = Instant::now();
    let mut v = viewer_with(5, 2, t0);
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Slideshow(SsMsg::Start), &mut s, false);
    // a trash started before the show lands during it; the show waits on that very photo
    let gone = v.files[0].clone();
    v.slideshow.pending = Some(gone.clone());
    let _ = v.update(
        Msg::Files(Act::Done(FDone::Trashed {
            path: gone.clone(),
            result: Ok(()),
        })),
        &mut s,
        false,
    );
    assert_eq!(v.files.len(), 4);
    assert!(!v.files.contains(&gone));
    assert_eq!(
        v.slideshow.order.len(),
        4,
        "order is rebuilt for the shorter folder"
    );
    assert_eq!(
        v.slideshow.order.current(),
        Some(v.index),
        "order and index agree"
    );
    assert!(
        v.slideshow.pending.is_none(),
        "a pending photo that is gone is dropped"
    );
    assert!(v.slideshow.active);
}
