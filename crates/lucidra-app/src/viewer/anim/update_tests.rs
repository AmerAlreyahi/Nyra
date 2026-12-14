// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::widget::image::Handle;
use lucidra_core::settings;
use lucidra_media::image::anim::{AnimInfo, LoopCount};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header};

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
            handle: Handle::from_rgba(16, 12, px(30).2),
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
    vw.anim_start(path, anim_info(4));
    assert!(!vw.anim.active);
    assert!(!vw.animating());
}
