// SPDX-License-Identifier: GPL-3.0-or-later
use lucidra_core::settings;
use lucidra_media::image::anim::{AnimInfo, LoopCount};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::*;
use crate::viewer::{Effects, Go, Key, Msg as ViewerMsg, Viewer, slideshow};

fn hdr() -> Header {
    Header {
        format: Format::Gif,
        width: 16,
        height: 12,
        orientation: Orientation::UPRIGHT,
        file_bytes: 512,
    }
}

fn anim_info(frames: usize) -> AnimInfo {
    AnimInfo {
        width: 16,
        height: 12,
        frame_count: Some(frames),
        loop_count: LoopCount::Infinite,
        format: Format::Gif,
    }
}

fn px(r: u8) -> (u32, u32, Vec<u8>) {
    (16, 12, vec![r; 16 * 12 * 4])
}

fn make_viewer(t0: Instant) -> Viewer {
    let mut vw = Viewer {
        clock: Some(t0),
        ..Viewer::default()
    };
    let files = vec![
        PathBuf::from("/tmp/anim.gif"),
        PathBuf::from("/tmp/still.png"),
    ];
    vw.show_decoded(files.clone(), 0, hdr(), px(10), None);
    vw.show_decoded(files, 1, hdr(), px(20), None);
    vw.index = 0;
    vw
}

#[test]
fn ac_an_2_space_toggles_pause_shift_space_steps_leave_stops_and_return_restarts() {
    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();

    vw.show_animated_frame(
        anim_info(4),
        0,
        px(10),
        Duration::from_millis(50),
        false,
        None,
    );
    vw.anim.push_frame(
        FrameEntry {
            index: 1,
            handle: lucidra_kit::upload::handle(16, 12, px(30).2),
            width: 16,
            height: 12,
            delay: Duration::from_millis(50),
            flipped: false,
            alloc: None,
        },
        t0,
    );
    assert!(vw.animating());

    // Space pauses animation (instead of stepping to next photo)
    let _ = vw.step(ViewerMsg::Key(Key::NextPhoto), &mut s, false, &mut fx);
    assert_eq!(vw.index, 0);
    assert!(vw.anim.paused);
    assert!(!vw.animating());
    assert_eq!(vw.anim.frame_chip_label().as_deref(), Some("1 / 4"));

    // `.` steps one frame forward while paused
    let _ = vw.step(ViewerMsg::Key(Key::NextFrame), &mut s, false, &mut fx);
    assert_eq!(vw.anim.frame_chip_label().as_deref(), Some("2 / 4"));

    // Space resumes
    let _ = vw.step(ViewerMsg::Key(Key::NextPhoto), &mut s, false, &mut fx);
    assert!(!vw.anim.paused);
    assert!(vw.animating());
    assert_eq!(vw.anim.frame_chip_label(), None);

    // Zoom, rotate, flip work while playing without stopping playback
    let _ = vw.step(ViewerMsg::ZoomIn, &mut s, false, &mut fx);
    let _ = vw.step(ViewerMsg::Rotate(true), &mut s, false, &mut fx);
    assert!(vw.animating());

    // Leaving the photo (Go::Next to still.png) stops animation immediately
    let _ = vw.step(ViewerMsg::Go(Go::Next), &mut s, false, &mut fx);
    assert_eq!(vw.index, 1);
    assert!(!vw.anim.active);
    assert!(!vw.animating());

    // Coming back to anim.gif restarts from frame 0 (not frame 1)
    let _ = vw.step(ViewerMsg::Go(Go::Previous), &mut s, false, &mut fx);
    assert_eq!(vw.index, 0);
    assert!(vw.anim.active);
    assert!(!vw.anim.paused);
    assert!(vw.anim.current.is_none() || vw.anim.current.as_ref().unwrap().index == 0);

    // Shift+Space still steps photos when animated
    let _ = vw.step(ViewerMsg::Go(Go::Next), &mut s, false, &mut fx);
    assert_eq!(vw.index, 1);
    let _ = vw.step(ViewerMsg::Key(Key::PreviousPhoto), &mut s, false, &mut fx);
    assert_eq!(vw.index, 0);
}

#[test]
fn ac_an_3_clock_off_when_paused_or_hidden() {
    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    vw.show_animated_frame(
        anim_info(3),
        0,
        px(10),
        Duration::from_millis(50),
        false,
        None,
    );
    assert!(vw.animating());

    // Hidden viewer -> clock off
    vw.shown = false;
    assert!(!vw.animating());
    vw.shown = true;
    assert!(vw.animating());

    // Paused -> clock off
    vw.anim.toggle_pause(t0);
    assert!(!vw.animating());
}

#[test]
fn ac_an_5_slideshow_stops_animation_and_shows_first_frame_only() {
    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();

    vw.show_animated_frame(
        anim_info(4),
        0,
        px(10),
        Duration::from_millis(50),
        false,
        None,
    );
    assert!(vw.animating());

    // Starting slideshow stops animation immediately
    let _ = vw.step(
        ViewerMsg::Slideshow(slideshow::Msg::Start),
        &mut s,
        false,
        &mut fx,
    );
    assert!(vw.slideshow.active);
    assert!(!vw.anim.active);
    assert!(!vw.animating());

    // Receiving Done::Animated during slideshow does not start animation
    let path = vw.files[0].clone();
    vw.anim_start(path, anim_info(4), None);
    assert!(!vw.anim.active);
    assert!(!vw.animating());
}

#[test]
fn review_an_1_trash_and_undo_stop_animation_and_photo_checks_path() {
    use crate::view::photo::Photo;
    use crate::viewer::files::{Act, Done as FileDone};

    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();

    let anim_path = vw.files[0].clone();
    vw.show_animated_frame(
        anim_info(4),
        0,
        px(10),
        Duration::from_millis(50),
        false,
        None,
    );
    assert!(vw.anim.active);
    assert_eq!(vw.anim.path.as_ref(), Some(&anim_path));

    // Trashing the animated photo moves to still.png: animation must stop immediately.
    let _ = vw.step(
        ViewerMsg::Files(Act::Done(FileDone::Trashed {
            path: anim_path.clone(),
            result: Ok(()),
        })),
        &mut s,
        false,
        &mut fx,
    );
    assert_eq!(vw.files.len(), 1);
    assert!(
        !vw.anim.active,
        "trashing animated photo must stop animation"
    );
    assert!(!vw.animating());

    // Even if anim.path somehow lagged behind current(), Photo::from_slot must never draw
    // another photo's animation frame over the current photo.
    let still_slot = vw.slot().unwrap();
    let still_handle = still_slot.level.as_ref().unwrap().handle.clone();
    vw.anim.active = true;
    vw.anim.path = Some(anim_path.clone());
    vw.anim.current = Some(FrameEntry {
        index: 0,
        handle: lucidra_kit::upload::handle(16, 12, px(99).2),
        width: 16,
        height: 12,
        delay: Duration::from_millis(50),
        flipped: false,
        alloc: None,
    });
    let photo = Photo::from_slot(&vw, vw.slot().unwrap(), iced::Color::BLACK, false).unwrap();
    assert_eq!(
        photo.handle.unwrap().id(),
        still_handle.id(),
        "Photo::from_slot must check anim.path == current"
    );

    // Undo (restored) moves index back to anim_path: stale animation on another path stops.
    let _ = vw.step(
        ViewerMsg::Files(Act::Done(FileDone::Restored(vec![(
            PathBuf::from("/tmp/other.png"),
            0,
            Ok(()),
        )]))),
        &mut s,
        false,
        &mut fx,
    );
    assert!(
        !vw.anim.active,
        "restoring another photo must stop stale animation"
    );
}

#[test]
fn review_an_2_in_flight_allocation_reserves_ring_slots_and_never_drops_frames() {
    use lucidra_media::image::testing as img_test;

    let dir = std::env::temp_dir().join(format!("lucidra-review-an-2-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let gif_path = dir.join("12frames.gif");
    let spec: Vec<([u8; 3], u32)> = (0..12).map(|i| ([(i * 20) as u8, 50, 100], 50)).collect();
    let bytes = img_test::animated_gif(16, 12, &spec, Some(1));
    std::fs::write(&gif_path, &bytes).unwrap();

    let t0 = Instant::now();
    let mut vw = Viewer {
        clock: Some(t0),
        shown: true,
        files: vec![gif_path.clone()],
        index: 0,
        ..Viewer::default()
    };
    vw.show_decoded(vec![gif_path.clone()], 0, hdr(), px(10), None);
    let info = AnimInfo {
        width: 16,
        height: 12,
        frame_count: Some(12),
        loop_count: LoopCount::Finite(1),
        format: Format::Gif,
    };
    vw.anim_start(gif_path.clone(), info, None);

    // Simulate the real async pipeline: pool sends 8 frames in one `AnimDone::Frames` batch
    // BEFORE `Msg::Allocated` comes back from iced's GPU uploader.
    let generation = vw.anim.generation;
    let batch: Vec<FrameEntry> = (0..8)
        .map(|i| FrameEntry {
            index: i,
            handle: lucidra_kit::upload::handle(16, 12, px(i as u8).2),
            width: 16,
            height: 12,
            delay: Duration::from_millis(50),
            flipped: false,
            alloc: None,
        })
        .collect();
    let _ = vw.anim_done(AnimDone::Frames {
        path: gif_path.clone(),
        generation,
        frames: batch.clone(),
    });
    // Because 8 frames are in flight to `allocate`, room MUST be 0 and no second batch may start.
    assert_eq!(
        vw.anim.ring_room(),
        0,
        "in-flight allocations must reserve ring slots"
    );
    assert!(
        !vw.anim.decoding,
        "must not start a second decode batch while ring slots are reserved by in-flight allocs"
    );

    // Deliver the single collected `Msg::Allocated` batch: all 8 frames enter with none dropped.
    let _ = vw.anim_msg(Msg::Allocated {
        path: gif_path.clone(),
        generation,
        frames: batch,
        kind: AllocKind::Batch,
    });
    assert_eq!(vw.anim.in_flight_alloc, 0);
    assert_eq!(vw.anim.current.as_ref().unwrap().index, 0);
    let ring_indices: Vec<usize> = vw.anim.ring.iter().map(|f| f.index).collect();
    assert_eq!(ring_indices, vec![1, 2, 3, 4, 5, 6, 7]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn review_an_7_seek_bumps_generation_and_drops_stale_in_flight_frames() {
    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();

    let path = vw.files[0].clone();
    vw.show_animated_frame(
        anim_info(10),
        4,
        px(40),
        Duration::from_millis(50),
        true,
        None,
    );
    let old_gen = vw.anim.generation;

    // Step backward (`,`): triggers seek and must bump `anim.generation`.
    let _ = vw.step(ViewerMsg::Key(Key::PrevFrame), &mut s, false, &mut fx);
    assert_ne!(
        vw.anim.generation, old_gen,
        "seek must bump anim.generation so stale in-flight frames are dropped"
    );

    // Late frame from the cancelled batch carrying `old_gen` must be dropped.
    let stale = FrameEntry {
        index: 7,
        handle: lucidra_kit::upload::handle(16, 12, px(70).2),
        width: 16,
        height: 12,
        delay: Duration::from_millis(50),
        flipped: false,
        alloc: None,
    };
    let _ = vw.anim_msg(Msg::Allocated {
        path,
        generation: old_gen,
        frames: vec![stale],
        kind: AllocKind::Batch,
    });
    assert!(
        vw.anim.ring.is_empty(),
        "stale frame with old generation must not enter the ring"
    );
}

#[test]
fn review_an_8_space_on_finished_animation_steps_to_next_photo() {
    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();

    vw.show_animated_frame(
        anim_info(2),
        1,
        px(20),
        Duration::from_millis(50),
        false,
        None,
    );
    // Mark animation finished (e.g. finite loops completed / truncated / mid-way error).
    vw.anim.mark_truncated();
    assert!(vw.anim.finished);

    // Space must step to the next photo like a still image instead of toggling pause.
    let _ = vw.step(ViewerMsg::Key(Key::NextPhoto), &mut s, false, &mut fx);
    assert_eq!(
        vw.index, 1,
        "Space on a finished animation must step to the next photo"
    );
    assert!(!vw.anim.active);
}

#[test]
fn review_an_15_rename_keeps_animation_and_flip_bumps_generation_without_skipping() {
    use crate::viewer::files::{Act, Done as FileDone};

    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();

    let from = vw.files[0].clone();
    let to = PathBuf::from("/tmp/renamed.gif");
    vw.show_animated_frame(
        anim_info(6),
        2,
        px(20),
        Duration::from_millis(50),
        false,
        None,
    );
    let gen_before_flip = vw.anim.generation;

    // Flip mid-play must cancel/bump generation so unflipped in-flight frames are dropped and
    // upcoming frames resume right after the current frame without skipping.
    let _ = vw.step(ViewerMsg::Flip, &mut s, false, &mut fx);
    assert_ne!(
        vw.anim.generation, gen_before_flip,
        "flip mid-play must bump anim.generation"
    );

    // Renaming the active animated photo must move `anim.path` and keep playback + flip alive.
    let _ = vw.step(
        ViewerMsg::Files(Act::Done(FileDone::Renamed {
            from,
            result: Ok(to.clone()),
            undo: false,
        })),
        &mut s,
        false,
        &mut fx,
    );
    assert!(vw.anim.active, "rename must keep animation active");
    assert_eq!(
        vw.anim.path.as_ref(),
        Some(&to),
        "rename must move anim.path to the new path"
    );
    assert!(vw.turn().flip, "rename must preserve flip state");
}

#[test]
fn review2_an_2_rename_with_batch_in_flight_does_not_stall() {
    use crate::viewer::files::{Act, Done as FileDone};

    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();

    let from = vw.files[0].clone();
    let to = PathBuf::from("/tmp/renamed_in_flight.gif");
    vw.show_animated_frame(
        anim_info(12),
        0,
        px(10),
        Duration::from_millis(50),
        false,
        None,
    );
    let old_gen = vw.anim.generation;
    // Simulate a decode batch in flight carrying the old path.
    vw.anim.decoding = true;
    vw.anim.in_flight_decode = 7;

    let _ = vw.step(
        ViewerMsg::Files(Act::Done(FileDone::Renamed {
            from: from.clone(),
            result: Ok(to.clone()),
            undo: false,
        })),
        &mut s,
        false,
        &mut fx,
    );
    assert_eq!(vw.anim.path.as_ref(), Some(&to));
    assert_eq!(
        vw.anim.generation, old_gen,
        "rename keeps in-flight work alive without bumping generation or rewinding (round-4 item 3c)"
    );

    // In-flight batch carrying the OLD path + SAME generation is re-keyed and accepted!
    let f1 = FrameEntry {
        index: 1,
        handle: lucidra_kit::upload::handle(16, 12, px(20).2),
        width: 16,
        height: 12,
        delay: Duration::from_millis(50),
        flipped: false,
        alloc: None,
    };
    let _ = vw.anim_done(AnimDone::Frames {
        path: from.clone(),
        generation: old_gen,
        frames: vec![f1.clone()],
    });
    let _ = vw.anim_msg(Msg::Allocated {
        path: to,
        generation: old_gen,
        frames: vec![f1],
        kind: AllocKind::Batch,
    });
    let _ = vw.anim_done(AnimDone::BatchDone {
        path: from,
        generation: old_gen,
    });
    assert_eq!(
        vw.anim.ring.len(),
        1,
        "animation must keep receiving frames after rename, not stall"
    );
    assert_eq!(vw.anim.in_flight_alloc, 0);
}

#[test]
fn review2_an_3_viewport_resize_updates_frame_size_and_keeps_ring_under_64mb() {
    use iced::Size;

    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    vw.viewport = Size::new(800.0, 600.0);
    vw.scale = 1.0;
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();

    // 4K animated GIF opened in an 800x600 viewport -> screen-scaled to 960x540 -> max_frames == 8.
    let info_4k = AnimInfo {
        width: 3840,
        height: 2160,
        frame_count: Some(12),
        loop_count: LoopCount::Infinite,
        format: Format::Gif,
    };
    let path = vw.files[0].clone();
    vw.anim_start(path, info_4k, None);
    assert_eq!(vw.anim.max_frames(), 8);
    // Populate 6 small frames (current + 5 in ring).
    for i in 0..6 {
        vw.anim.push_frame(
            FrameEntry {
                index: i,
                handle: lucidra_kit::upload::handle(960, 540, vec![i as u8; 960 * 540 * 4]),
                width: 960,
                height: 540,
                delay: Duration::from_millis(50),
                flipped: false,
                alloc: None,
            },
            t0,
        );
    }
    assert_eq!(vw.anim.in_memory_frames(), 6);

    // Resize viewport to 3840x2160: each 4K frame is 33.17 MB -> max_frames must drop to 2 and
    // ring must shrink so total bytes never exceed 64 MiB.
    let _ = vw.step(
        ViewerMsg::Viewport(Size::new(3840.0, 2160.0)),
        &mut s,
        false,
        &mut fx,
    );
    assert_eq!(vw.anim.frame_size, (3840, 2160));
    assert_eq!(
        vw.anim.max_frames(),
        2,
        "max_frames must recalculate for new 4K viewport"
    );
    assert!(
        vw.anim.in_memory_frames() <= 2,
        "ring must shrink to new max_frames (got {})",
        vw.anim.in_memory_frames()
    );
    assert!(vw.anim.in_memory_bytes() <= super::super::MAX_RING_BYTES);
}

#[test]
fn review2_an_4_single_frame_budget_stays_still_instead_of_freezing() {
    use iced::Size;

    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    // 3200x3200 RGBA = 40.96 MB -> only 1 frame fits in 64 MiB (max_frames == 1).
    vw.viewport = Size::new(3200.0, 3200.0);
    vw.scale = 1.0;
    let info = AnimInfo {
        width: 3200,
        height: 3200,
        frame_count: Some(10),
        loop_count: LoopCount::Infinite,
        format: Format::Gif,
    };
    let path = vw.files[0].clone();
    vw.anim_start(path, info, None);
    assert!(
        !vw.anim.active,
        "when max_frames == 1 (only 1 frame fits in 64 MiB), must stay a still instead of freezing on frame 0"
    );
    assert!(vw.anim_timer().is_none());
}

#[test]
fn review2_an_10_anim_start_refuses_over_budget_frame_and_keeps_still() {
    use crate::view::photo::Photo;
    use iced::Size;

    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    // 5000x5000 screen-sized RGBA frame = 100 MB > 64 MiB budget.
    vw.viewport = Size::new(5000.0, 5000.0);
    vw.scale = 1.0;
    let info = AnimInfo {
        width: 5000,
        height: 5000,
        frame_count: Some(6),
        loop_count: LoopCount::Infinite,
        format: Format::Gif,
    };
    let still_handle = vw.slot().unwrap().level.as_ref().unwrap().handle.clone();
    let path = vw.files[0].clone();
    vw.anim_start(path, info, None);

    assert!(
        !vw.anim.active,
        "anim_start must refuse frames that exceed the 64 MiB ring budget"
    );
    assert!(vw.anim_timer().is_none());
    // First frame stays displayed as a still through Photo::from_slot.
    let photo = Photo::from_slot(&vw, vw.slot().unwrap(), iced::Color::BLACK, false).unwrap();
    assert_eq!(photo.handle.unwrap().id(), still_handle.id());

    // Space behaves like a still and steps to the next photo.
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();
    let _ = vw.step(ViewerMsg::Key(Key::NextPhoto), &mut s, false, &mut fx);
    assert_eq!(vw.index, 1);
}

#[test]
fn review3_an_4_shrinking_viewport_restarts_stopped_oversized_animation() {
    use iced::Size;

    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();

    let path = vw.files[0].clone();
    let info = AnimInfo {
        width: 3500,
        height: 3500,
        frame_count: Some(6),
        loop_count: LoopCount::Infinite,
        format: Format::Gif,
    };
    if let Some(slot) = vw.images.get_mut(&path) {
        slot.anim_info = Some(info);
    }

    // Start in a small viewport (2 frames easily fit in 64 MiB).
    vw.viewport = Size::new(800.0, 600.0);
    vw.scale = 1.0;
    vw.anim_start(path.clone(), info, None);
    assert!(vw.anim.active);

    // Grow viewport to 3500x3500: 1 frame = 49 MB, so < 2 frames fit -> playback stops.
    let _ = vw.step(
        ViewerMsg::Viewport(Size::new(3500.0, 3500.0)),
        &mut s,
        false,
        &mut fx,
    );
    assert!(
        !vw.anim.active,
        "oversized viewport (< 2 frames in 64 MiB) must stop playback"
    );

    // Shrink viewport back to 800x600: `anim_on_room_changed` itself must restart playback
    // when >= 2 frames fit again (without relying on `want()`'s side effect).
    vw.viewport = Size::new(800.0, 600.0);
    vw.anim_on_room_changed();
    assert!(
        vw.anim.active,
        "anim_on_room_changed must restart a stopped oversized animation once >= 2 frames fit"
    );
    assert_eq!(vw.anim.path.as_ref(), Some(&path));
}

#[test]
fn review6_an_4_tick_waits_for_matching_flip_tag_after_flip() {
    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();

    let path = vw.files[0].clone();
    vw.show_animated_frame(
        anim_info(20),
        12,
        px(12),
        Duration::from_millis(50),
        false,
        None,
    );
    // Queue un-mirrored frame 13 in the ring.
    vw.anim.push_frame(
        FrameEntry {
            index: 13,
            handle: lucidra_kit::upload::handle(16, 12, px(13).2),
            width: 16,
            height: 12,
            delay: Duration::from_millis(50),
            flipped: false,
            alloc: None,
        },
        t0,
    );

    // Flip mid-play: ring still holds un-mirrored frame 13 until `AllocKind::Mirror` arrives.
    let _ = vw.step(ViewerMsg::Flip, &mut s, false, &mut fx);
    let generation = vw.anim.generation;

    // Timer fires BEFORE the mirrored replacement arrives: must NOT flash un-mirrored frame 13.
    let t1 = t0 + Duration::from_millis(50);
    vw.clock = Some(t1);
    vw.anim_tick(t1);
    assert_eq!(
        vw.anim.current.as_ref().unwrap().index,
        12,
        "tick must wait for mirrored frame 13 instead of flashing an un-mirrored copy"
    );

    // Deliver the in-memory mirrored replacements for frames 12 & 13.
    let _ = vw.anim_msg(Msg::Allocated {
        path,
        generation,
        frames: vec![
            FrameEntry {
                index: 12,
                handle: lucidra_kit::upload::handle(16, 12, px(12).2),
                width: 16,
                height: 12,
                delay: Duration::from_millis(50),
                flipped: true,
                alloc: None,
            },
            FrameEntry {
                index: 13,
                handle: lucidra_kit::upload::handle(16, 12, px(13).2),
                width: 16,
                height: 12,
                delay: Duration::from_millis(50),
                flipped: true,
                alloc: None,
            },
        ],
        kind: AllocKind::Mirror,
    });
    // Now mirrored frame 13 must advance immediately with `flipped == true`!
    let cur = vw.anim.current.as_ref().unwrap();
    assert_eq!(cur.index, 13);
    assert!(cur.flipped, "shown frame 13 must carry flipped == true");
}

#[test]
fn review6_an_5_step_between_batch_done_and_seek_allocated_still_counts() {
    let t0 = Instant::now();
    let mut vw = make_viewer(t0);
    let mut s = settings::Viewer::default();
    let mut fx = Effects::default();

    let path = vw.files[0].clone();
    vw.show_animated_frame(
        anim_info(16),
        2,
        px(20),
        Duration::from_millis(50),
        true,
        None,
    );

    // Press `.` while paused with empty ring -> starts seek to frame 3.
    let _ = vw.step(ViewerMsg::Key(Key::NextFrame), &mut s, false, &mut fx);
    assert_eq!(vw.anim.pending_seek, Some(3));
    let gen1 = vw.anim.generation;

    // Pool delivers `SeekFrame(3)` + `BatchDone`, BEFORE `Msg::Allocated { kind: Seek }` arrives.
    let f3 = FrameEntry {
        index: 3,
        handle: lucidra_kit::upload::handle(16, 12, px(30).2),
        width: 16,
        height: 12,
        delay: Duration::from_millis(50),
        flipped: false,
        alloc: None,
    };
    let _ = vw.anim_done(AnimDone::SeekFrame {
        path: path.clone(),
        generation: gen1,
        frame: f3,
    });
    let _ = vw.anim_done(AnimDone::BatchDone {
        path: path.clone(),
        generation: gen1,
    });
    assert_eq!(
        vw.anim.pending_seek,
        Some(3),
        "BatchDone must not clear pending_seek before Msg::Allocated(Seek) installs frame 3"
    );

    // Pressing `.` in the window between BatchDone and Msg::Allocated(Seek) must accumulate to 4!
    let _ = vw.step(ViewerMsg::Key(Key::NextFrame), &mut s, false, &mut fx);
    assert_eq!(
        vw.anim.pending_seek,
        Some(4),
        "`.` pressed between BatchDone and Allocated(Seek) must accumulate target to frame 4"
    );

    // Once Allocated(Seek) for frame 4 lands, frame 4 becomes current and pending_seek clears.
    let gen2 = vw.anim.generation;
    let f4 = FrameEntry {
        index: 4,
        handle: lucidra_kit::upload::handle(16, 12, px(40).2),
        width: 16,
        height: 12,
        delay: Duration::from_millis(50),
        flipped: false,
        alloc: None,
    };
    let _ = vw.anim_msg(Msg::Allocated {
        path,
        generation: gen2,
        frames: vec![f4],
        kind: AllocKind::Seek,
    });
    assert_eq!(vw.anim.current.as_ref().unwrap().index, 4);
    assert!(vw.anim.pending_seek.is_none());
}
