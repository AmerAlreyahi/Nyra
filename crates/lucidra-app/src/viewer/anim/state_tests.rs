// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::widget::image::Handle;
use lucidra_media::image::Format;
use lucidra_media::image::anim::{AnimInfo, LoopCount};

use super::*;

fn frame(index: usize, w: u32, h: u32, delay_ms: u64) -> FrameEntry {
    FrameEntry {
        index,
        handle: Handle::from_rgba(w, h, vec![index as u8; (w * h * 4) as usize]),
        width: w,
        height: h,
        delay: Duration::from_millis(delay_ms),
        flipped: false,
        alloc: None,
    }
}

fn info(w: u32, h: u32, frame_count: Option<usize>, loop_count: LoopCount) -> AnimInfo {
    AnimInfo {
        width: w,
        height: h,
        frame_count,
        loop_count,
        format: Format::Gif,
    }
}

#[test]
fn ac_an_1_plays_at_frame_timing_and_respects_finite_loop_count() {
    let t0 = Instant::now();
    let mut anim = AnimState::default();
    anim.start(
        PathBuf::from("a.gif"),
        1,
        info(8, 6, Some(2), LoopCount::Finite(2)),
        t0,
    );
    assert!(anim.is_playing());
    anim.push_frame(frame(0, 8, 6, 50), t0);
    anim.push_frame(frame(1, 8, 6, 80), t0);
    // Second pass frames
    anim.push_frame(frame(0, 8, 6, 50), t0);
    anim.push_frame(frame(1, 8, 6, 80), t0);
    // Third pass frame (should trigger finite loop completion)
    anim.push_frame(frame(0, 8, 6, 50), t0);

    assert_eq!(anim.current.as_ref().unwrap().index, 0);
    assert!(!anim.tick(t0 + Duration::from_millis(49)));
    assert_eq!(anim.current.as_ref().unwrap().index, 0);

    // Advance to frame 1 (pass 1)
    assert!(anim.tick(t0 + Duration::from_millis(50)));
    assert_eq!(anim.current.as_ref().unwrap().index, 1);

    // Advance to frame 0 (pass 2)
    assert!(anim.tick(t0 + Duration::from_millis(130)));
    assert_eq!(anim.current.as_ref().unwrap().index, 0);
    assert_eq!(anim.loops_done, 1);

    // Advance to frame 1 (pass 2)
    assert!(anim.tick(t0 + Duration::from_millis(180)));
    assert_eq!(anim.current.as_ref().unwrap().index, 1);

    // Pass 3 wrap hits LoopCount::Finite(2) -> stops and holds last frame
    assert!(!anim.tick(t0 + Duration::from_millis(260)));
    assert!(anim.finished);
    assert!(!anim.is_playing());
    assert_eq!(anim.current.as_ref().unwrap().index, 1);
}

#[test]
fn ac_an_2_pause_resume_frame_chip_and_step_forward() {
    let t0 = Instant::now();
    let mut anim = AnimState::default();
    anim.start(
        PathBuf::from("b.gif"),
        1,
        info(8, 6, Some(48), LoopCount::Infinite),
        t0,
    );
    anim.push_frame(frame(11, 8, 6, 100), t0);
    anim.push_frame(frame(12, 8, 6, 100), t0);

    // While playing: no frame chip
    assert_eq!(anim.frame_chip_label(), None);

    // Pause: clock stops, chip shows "12 / 48"
    anim.toggle_pause(t0 + Duration::from_millis(20));
    assert!(!anim.is_playing());
    assert_eq!(anim.frame_chip_label().as_deref(), Some("12 / 48"));

    // Stepping forward while paused advances to frame 13 ("13 / 48")
    assert!(anim.step_forward_cached());
    assert_eq!(anim.frame_chip_label().as_deref(), Some("13 / 48"));

    // Resume: chip hides, clock restarts
    anim.toggle_pause(t0 + Duration::from_millis(500));
    assert!(anim.is_playing());
    assert_eq!(anim.frame_chip_label(), None);
}

#[test]
fn ac_an_3_bounded_ring_respects_frame_count_and_64mb_budget() {
    let t0 = Instant::now();
    // 1080p: 1920 * 1080 * 4 = 8,294,400 B -> 8 frames fits in 64 MiB
    let mut hd = AnimState::default();
    hd.start(
        PathBuf::from("hd.gif"),
        1,
        info(1920, 1080, Some(100), LoopCount::Infinite),
        t0,
    );
    assert_eq!(hd.max_frames(), 8);

    // 4K: 3840 * 2160 * 4 = 33,177,600 B -> at most 2 frames in 64 MiB
    let mut uhd = AnimState::default();
    uhd.start(
        PathBuf::from("4k.gif"),
        2,
        info(3840, 2160, Some(100), LoopCount::Infinite),
        t0,
    );
    assert_eq!(uhd.max_frames(), 2);

    // Pushing frames only while ring_room() > 0 never exceeds the cap
    let mut small = AnimState::default();
    small.start(
        PathBuf::from("small.gif"),
        3,
        info(8, 6, Some(100), LoopCount::Infinite),
        t0,
    );
    for i in 0..20 {
        if small.ring_room() > 0 {
            small.push_frame(frame(i, 8, 6, 40), t0);
        }
    }
    assert_eq!(small.in_memory_frames(), MAX_RING_FRAMES);
    assert!(small.peak_bytes <= MAX_RING_BYTES);
}

#[test]
fn ac_an_4_truncated_and_midway_error_hold_last_good_frame() {
    let t0 = Instant::now();
    let mut anim = AnimState::default();
    anim.start(
        PathBuf::from("bad.gif"),
        1,
        info(8, 6, None, LoopCount::Infinite),
        t0,
    );
    anim.push_frame(frame(0, 8, 6, 50), t0);
    anim.push_frame(frame(1, 8, 6, 50), t0);
    anim.mark_frame_error();
    assert_eq!(anim.note, Some(AnimNote::FrameError));
    // Still plays frame 1 from ring, then finishes and holds frame 1
    assert!(anim.tick(t0 + Duration::from_millis(50)));
    assert_eq!(anim.current.as_ref().unwrap().index, 1);
    assert!(!anim.tick(t0 + Duration::from_millis(100)));
    assert!(anim.finished);
    assert!(!anim.is_playing());
    assert_eq!(anim.current.as_ref().unwrap().index, 1);
}

#[test]
fn review_an_3_byte_budget_holds_and_oversized_single_frame_stays_still() {
    let t0 = Instant::now();
    // Single 5000 x 5000 RGBA frame = 100 MB > 64 MiB MAX_RING_BYTES: must NOT clamp max_frames to 1.
    let mut huge = AnimState::default();
    huge.start(
        PathBuf::from("huge.gif"),
        1,
        info(5000, 5000, Some(4), LoopCount::Infinite),
        t0,
    );
    assert_eq!(
        huge.max_frames(),
        0,
        "a single frame exceeding 64 MiB must not be allowed in the ring"
    );
}

#[test]
fn review_an_4_late_ticks_preserve_cadence_without_drift_or_burst() {
    let t0 = Instant::now();
    let mut anim = AnimState::default();
    anim.start(
        PathBuf::from("cadence.gif"),
        1,
        info(8, 6, Some(4), LoopCount::Infinite),
        t0,
    );
    for i in 0..4 {
        anim.push_frame(frame(i, 8, 6, 50), t0);
    }
    assert_eq!(anim.next_due, Some(t0 + Duration::from_millis(50)));

    // Tick 1 arrives 12 ms late (at t0 + 62 ms): next_due must be t0 + 100 ms (due + 50 ms),
    // NOT t0 + 112 ms (now + 50 ms), so playback does not drift slow.
    assert!(anim.tick(t0 + Duration::from_millis(62)));
    assert_eq!(
        anim.next_due,
        Some(t0 + Duration::from_millis(100)),
        "late tick must schedule from planned due + delay, not now + delay"
    );

    // Extreme stall (tick arrives 500 ms late at t0 + 600 ms): must not burst; next_due resets to
    // now + delay (t0 + 650 ms).
    assert!(anim.tick(t0 + Duration::from_millis(600)));
    assert_eq!(
        anim.next_due,
        Some(t0 + Duration::from_millis(650)),
        "long stall must catch up without bursting"
    );
}

#[test]
fn review_an_9_step_back_uses_history_without_rewinding() {
    let t0 = Instant::now();
    let mut anim = AnimState::default();
    anim.start(
        PathBuf::from("hist.gif"),
        1,
        info(8, 6, Some(10), LoopCount::Infinite),
        t0,
    );
    for i in 0..5 {
        anim.push_frame(frame(i, 8, 6, 50), t0);
    }
    // Advance from 0 -> 1 -> 2 -> 3
    assert!(anim.tick(t0 + Duration::from_millis(50)));
    assert!(anim.tick(t0 + Duration::from_millis(100)));
    assert!(anim.tick(t0 + Duration::from_millis(150)));
    assert_eq!(anim.current.as_ref().unwrap().index, 3);

    // Pause and step backward twice using cached history (no rewind needed).
    anim.toggle_pause(t0 + Duration::from_millis(160));
    assert!(
        anim.step_backward_cached(),
        "stepping back 1 frame must hit recent history without rewinding"
    );
    assert_eq!(anim.current.as_ref().unwrap().index, 2);
    assert!(anim.step_backward_cached());
    assert_eq!(anim.current.as_ref().unwrap().index, 1);
    // Stepping forward again hits the ring immediately.
    assert!(anim.step_forward_cached());
    assert_eq!(anim.current.as_ref().unwrap().index, 2);
    // Memory stays within MAX_RING_FRAMES and MAX_RING_BYTES.
    assert!(anim.in_memory_frames() <= MAX_RING_FRAMES);
    assert!(anim.in_memory_bytes() <= MAX_RING_BYTES);
}
