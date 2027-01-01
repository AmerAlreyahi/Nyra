// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn ac_video_1_video_and_subtitle_files_by_extension() {
    assert!(is_video(Path::new("/m/Film.MKV")));
    assert!(is_video(Path::new("a.mp4")));
    assert!(is_video(Path::new("VTS_01_1.VOB")));
    assert!(is_video(Path::new("old.rmvb")));
    assert!(!is_video(Path::new("a.mp3")));
    assert!(!is_video(Path::new("mkv")));
    assert!(is_subtitle(Path::new("a.en.srt")));
    assert!(!is_subtitle(Path::new("a.mkv")));
    for e in EXTENSIONS {
        assert_ne!(mime(e), "application/octet-stream", "{e}");
    }
}

#[test]
fn ac_video_2_the_render_size_fits_and_never_upscales() {
    assert_eq!(fit((1920, 1080), (1280, 800)), Some((1280, 720)));
    assert_eq!(fit((3840, 2160), (2560, 1600)), Some((2560, 1440)));
    assert_eq!(fit((640, 360), (2560, 1600)), Some((640, 360)));
    assert_eq!(fit((3840, 2160), (0, 0)), Some((1920, 1080)));
    assert_eq!(fit((0, 0), (100, 100)), None);
}

#[test]
fn ac_video_2_frames_swap_without_allocating_and_wake_once() {
    let frames = Frames::new();
    let mut back = Frame::default();
    back.reserve(64, 36);
    let first = back.data.as_ptr();
    assert!(frames.publish(&mut back), "the first frame wakes the app");
    back.reserve(64, 36);
    assert!(
        !frames.publish(&mut back),
        "one wake-up outstanding at a time"
    );
    // the two buffers alternate: the second publish handed the first buffer back
    assert_eq!(back.data.as_ptr(), first);
    let seq = {
        let f = frames.take(0).expect("a frame");
        assert_eq!((f.width, f.height, f.stride), (64, 36, 256));
        f.seq
    };
    assert!(
        frames.take(seq).is_none(),
        "an uploaded frame is not given twice"
    );
    back.reserve(64, 36);
    assert!(
        frames.publish(&mut back),
        "taking a frame allows the next wake-up"
    );
    frames.blank();
    let f = frames.take(seq).unwrap();
    assert_eq!(f.width, 0, "a blank frame draws the stage");
}

/// Review blocker: a Player closed and opened again makes a new engine whose `Frames`
/// starts its `seq` again; the surface must not keep the old film's frame until the new
/// one has published more frames than the old one had.
#[test]
fn blocker_reopen_shows_no_old_frame() {
    let old = Frames::new();
    let mut back = Frame::default();
    let mut seen = Seen::default();
    for _ in 0..100 {
        back.reserve(64, 36);
        old.publish(&mut back);
    }
    assert_eq!(old.take_new(&mut seen).unwrap().width, 64);
    assert!(old.take_new(&mut seen).is_none(), "uploaded once");
    // the next film's engine: its blank front is taken at once (the stage goes black)
    let new = Frames::new();
    let f = new
        .take_new(&mut seen)
        .expect("another Frames is never 'seen'");
    assert_eq!((f.width, f.seq), (0, 0));
    drop(f);
    // and its first frame (seq 1) is newer than nothing
    back.reserve(32, 18);
    new.publish(&mut back);
    assert_eq!(new.take_new(&mut seen).unwrap().width, 32);
}

/// Review: frames mpv renders from the file being replaced must not show after `load()`.
#[test]
fn review_frames_of_the_replaced_file_are_not_published_while_loading() {
    let frames = Frames::new();
    let mut back = Frame::default();
    back.reserve(64, 36);
    frames.publish(&mut back);
    frames.set_video(64, 36);
    let mut seen = Seen::default();
    drop(frames.take_new(&mut seen));
    frames.begin_load();
    assert_eq!(frames.video(), (0, 0), "the old size is forgotten");
    back.reserve(64, 36);
    assert!(!frames.publish(&mut back), "an old frame wakes nobody");
    let f = frames.take_new(&mut seen).expect("the blank");
    assert_eq!(
        f.width, 0,
        "the stage stays black, the old frame is not published"
    );
    drop(f);
    frames.loaded();
    assert_eq!(
        frames.wait(),
        Some(true),
        "loaded: render the current frame again"
    );
    back.reserve(32, 18);
    assert!(frames.publish(&mut back));
    assert_eq!(frames.take_new(&mut seen).unwrap().width, 32);
}

/// Re-review 5: after frames rendered at 2 × 2 while minimised, the first take asks for the
/// current (perhaps paused) frame again at full size.
#[test]
fn rereview5_the_first_take_after_unseen_renders_re_renders() {
    let frames = Frames::new();
    frames.mark_unseen();
    drop(frames.take_new(&mut Seen::default()));
    assert_eq!(frames.wait(), Some(true), "render the current frame again");
    frames.mpv_update();
    assert_eq!(frames.wait(), Some(false), "once only");
}

/// Review nit: leaving 4K fullscreen gives the big buffer back.
#[test]
fn review_frame_buffers_shrink_when_the_size_drops() {
    let mut f = Frame::default();
    f.reserve(3840, 2160);
    f.reserve(640, 360);
    assert!(f.data.capacity() < 3840 * 4 * 2160 / 2);
    assert_eq!(f.data.len(), f.stride * 360);
}

#[test]
fn ac_video_12_hwdec_maps_to_copy_back_or_off() {
    assert_eq!(hwdec_value(true, false), "auto-copy-safe");
    assert_eq!(hwdec_value(true, true), "auto-safe");
    assert_eq!(hwdec_value(false, false), "no");
    assert_eq!(hwdec_value(false, true), "no");
}

#[test]
fn ac_video_2_the_render_wait_wakes_on_resize_and_stops() {
    let frames = Frames::new();
    frames.set_target(100, 50);
    assert_eq!(frames.wait(), Some(true));
    frames.set_target(100, 50); // same size: no wake-up
    frames.mpv_update();
    assert_eq!(frames.wait(), Some(false));
    frames.stop();
    assert_eq!(frames.wait(), None);
}

#[test]
fn ac_vz_6_a_size_or_zoom_renders_at_the_stage_and_fit_as_before() {
    assert_eq!(
        render_size((1920, 1080), (1280, 800), false),
        Some((1280, 720))
    );
    assert_eq!(
        render_size((1920, 1080), (1280, 800), true),
        Some((1280, 800))
    );
    // (stage or film not known yet: the fitted size as ever)
    assert_eq!(render_size((1920, 1080), (0, 0), true), Some((1920, 1080)));
    assert_eq!(render_size((0, 0), (1280, 800), true), None);
    let f = Frames::new();
    assert!(!f.full());
    f.set_full(true);
    assert!(f.full());
}

/// AC-ROT-1: the film's rotation flag is kept as quarter turns (only 90 degree steps), clears with
/// a new load, and swaps the display size; the render size is fitted to the target turned back.
#[test]
fn ac_rot_1_the_rotation_flag_is_quarter_turns_and_swaps_the_display_size() {
    let f = Frames::new();
    f.set_video(1920, 1080);
    for (degrees, turns) in [
        (0, 0),
        (90, 1),
        (180, 2),
        (270, 3),
        (-90, 3),
        (450, 1),
        (45, 0),
    ] {
        f.set_rotate(degrees);
        assert_eq!(f.turns(), turns, "{degrees}");
        assert_eq!(f.display(), turned((1920, 1080), turns));
    }
    f.set_rotate(90);
    assert_eq!(f.display(), (1080, 1920), "portrait");
    f.begin_load();
    assert_eq!(f.turns(), 0, "the next film starts upright");
    // a portrait film in a 1280 x 720 window: rendered sideways at 720 x 405 (its stored shape,
    // turned back from the window), not at 1280 x 720 and not squeezed
    assert_eq!(fit((1920, 1080), turned((1280, 720), 1)), Some((720, 405)));
}

/// AC-ROT-1: a turn wakes the render thread (the picture is rendered again at the new shape).
#[test]
fn ac_rot_1_a_new_rotation_wakes_the_render_thread() {
    let f = Frames::new();
    f.set_video(160, 90);
    assert_eq!(f.wait(), Some(true));
    f.set_rotate(90);
    assert_eq!(f.wait(), Some(true), "resized");
    f.set_rotate(90);
    f.stop();
    assert_eq!(f.wait(), None, "the same turn again wakes nothing");
}

/// AC-PF-22: the user's turn is on top of the film's own, and a new film's flag does not undo it.
#[test]
fn ac_pf_22_a_turn_is_added_to_the_films_own() {
    let f = Frames::new();
    f.set_rotate(90);
    f.turn(1);
    assert_eq!(f.turns(), 2);
    f.turn(3);
    assert_eq!(f.turns(), 0);
    f.begin_load();
    assert_eq!(f.turns(), 3);
    f.turn(0);
    assert_eq!(f.turns(), 0);
}

/// AC-ROT-1: the CPU renderer's copy turns the picture like the shader does: a 2 x 3 frame whose
/// pixels are numbered row by row.
#[test]
fn ac_rot_1_the_cpu_copy_turns_clockwise() {
    let mut f = Frame::default();
    f.reserve(2, 3);
    for y in 0..3usize {
        for x in 0..2usize {
            f.data[y * f.stride + x * 4..][..4].copy_from_slice(&[(y * 2 + x) as u8, 0, 0, 0]);
        }
    }
    let mut rows = |turns: u8| {
        f.turns = turns;
        let mut out = Vec::new();
        let size = f.pack_turned(|px| out.extend(px.chunks(4).map(|p| p[0])));
        (size, out)
    };
    // stored      turned 90 (cw)  180          270 (cw)
    // 0 1         4 2 0           5 4          1 3 5
    // 2 3         5 3 1           3 2          0 2 4
    // 4 5                         1 0
    assert_eq!(rows(0), ((2, 3), vec![0, 1, 2, 3, 4, 5]));
    assert_eq!(rows(1), ((3, 2), vec![4, 2, 0, 5, 3, 1]));
    assert_eq!(rows(2), ((2, 3), vec![5, 4, 3, 2, 1, 0]));
    assert_eq!(rows(3), ((3, 2), vec![1, 3, 5, 0, 2, 4]));
}

/// ADR 0029: the texture drawn into is never the one on screen nor the newest one, however far behind
/// the app is.
#[test]
fn the_card_never_draws_into_a_texture_in_use() {
    let ring = CardRing::new(16, 9, [0; CardRing::LEN], 0);
    let mut shown = ring.next();
    ring.show(shown);
    let mut newest = shown;
    for i in 0..50 {
        let into = ring.next();
        assert!(into != shown && into != newest, "frame {i}");
        newest = into;
        // (the app draws every third frame only)
        if i % 3 == 0 {
            shown = newest;
            ring.show(shown);
        }
    }
}

/// Bytes are asked for once, and the render thread is woken for it.
#[test]
fn a_refused_card_asks_for_the_frame_again_as_bytes() {
    let frames = Frames::new();
    assert!(!frames.reads_back());
    frames.refuse_card();
    assert!(frames.reads_back());
    assert_eq!(frames.wait(), Some(true), "rendered again");
}
